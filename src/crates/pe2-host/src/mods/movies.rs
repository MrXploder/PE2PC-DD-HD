//! Movies: a mod's video file shown instead of one of the game's FMVs.
//!
//! The game streams its movies (STR) from the disc frame by frame
//! (runtime/stream.rs), each frame numbered from 1. A movie is known by the
//! hash of its first frame's data; a mod's `movies/<hash>.mp4` (H.264
//! without B-frames, and AAC sound) plays instead: its pictures are shown
//! in place of the game's 24-bit ones, at the time the game's frame number
//! gives, and its sound, if it has a sound track, replaces the movie's XA
//! sound (without one, the game's plays: a movie of other pictures on the
//! same sound, such as another release's). The game plays its
//! own movie as ever underneath (its timing, skipping and ending stay as
//! they are).
//!
//! Movies may begin with the same frame (a black one): such a movie is
//! known by its hash and its frame limit (how many frames it plays, which
//! the game tells before it streams, `pc_movie_frames`), a mod's
//! `movies/<hash>-<frames>.mp4`, which wins over `<hash>.mp4`.
//!
//! A room's backdrop movie may be taken up at any frame (where Aya is), or
//! follow another of the room's without a first frame: a frame is then
//! known by where it lies on the disc, in the movies the discs list
//! (`start_discs`).
//!
//! The extract saves each movie of the discs (`extract`): the movie itself
//! as `dumps/movies/<hash>.str` (its sectors as on the disc, which video
//! tools read), its pictures as `<hash>.mp4` (a mod's movie as it is, on
//! the game's sound), a picture of it as `<hash>.png`, its sound as
//! `<hash>.wav` and what it is (frames, frame rate, length, size, where it is) as
//! `<hash>.txt`; `<hash>-<frames>` for movies beginning with the same frame.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Write the movie trace to a dedicated file even if Steam/Proton detached
/// the console. Keep writes separate from the game's stderr pipe.
pub fn diagnostic(args: std::fmt::Arguments<'_>) {
    crate::camera_trace::event(args);
    if !crate::runtime::trace("movies") {
        return;
    }
    use std::io::Write;
    static LOG: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    let began = BEGAN.get_or_init(Instant::now);
    let log =
        LOG.get_or_init(|| Mutex::new(std::fs::File::create(crate::paths::user_file("movies-diagnostic.log")).ok()));
    if let Some(file) = log.lock().unwrap().as_mut() {
        let _ = writeln!(file, "{:>10} ms {args}", began.elapsed().as_millis());
    }
}

/// The game's movies play at 15 frames a second, a few at 30: which, is
/// told by how fast frames come.
const GAME_FPS: f64 = 15.0;

/// The frame rate of a movie that reached frame `number` `elapsed` seconds
/// after its first.
fn game_fps(number: u32, elapsed: f64) -> f64 {
    if number > 15 && f64::from(number - 1) / elapsed.max(0.001) > 22.0 { 30.0 } else { GAME_FPS }
}
/// A movie has ended when the game shows no more 24-bit pictures (or a
/// new one begins); frames that stop coming for this long end it too, in
/// case. Reading the disc can hold the frames up for a while (a slow
/// drive): the movie goes on when they come again.
const ENDED: Duration = Duration::from_secs(5);
/// Frames held up for this long are logged.
const HELD_UP: Duration = Duration::from_millis(300);
/// Decoded pictures kept ready ahead of the one shown.
const AHEAD: usize = 4;
const RATE: u32 = 44_100;
/// A backdrop picture this many frames from the one the game draws still
/// serves (it is being decoded), rather than the game's own: as Aya walks,
/// the picture follows a few frames behind.
const BACKDROP_NEAR: u32 = 8;
/// A bounded wait for the replacement of a newly requested backdrop frame.
const BACKDROP_WAIT: Duration = Duration::from_millis(250);
const TEXTURE_WAIT: Duration = Duration::from_millis(80);
/// Keep the requested and following pictures ready before the next movement.
const BACKDROP_AHEAD: u32 = 4;
const BACKDROP_CACHE: usize = 12;

/// A picture of a mod's movie: 0RGB pixels, row by row.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
    /// When in the movie it shows, in seconds.
    time: f64,
}

/// A mod's movie playing: where its pictures and sound come from.
struct Playing {
    hash: u64,
    /// The game's frame number and when it was handed out, and when the
    /// first was.
    number: u32,
    at: Instant,
    began: Instant,
    /// The frame it began at: 1, or one the game took it up at.
    first: u32,
    pictures: Receiver<Picture>,
    shown: Option<Arc<Picture>>,
    next: Option<Picture>,
    sound: Arc<Mutex<Sound>>,
    /// The mod's movie has a sound track, played instead of the game's.
    own_sound: bool,
    stop: Arc<AtomicBool>,
    /// The game has shown its 24-bit pictures (the movie) since it began.
    shown_24bit: bool,
    /// Its frame rate, once told 30 (frames held up later slow the count,
    /// not the movie).
    fps: f64,
    path: PathBuf,
    /// When the game draws it as a room's backdrop (`backdrop_playing`).
    backdrop: Option<Backdrop>,
    paired_backdrop: bool,
    room_backdrop: bool,
    /// Pictures carried over when a declared reverse pair changes direction.
    backdrop_seed: Option<BackdropReady>,
}

/// The frame (from 0) the game asks of a room's backdrop movie. The decoder
/// retains the movie's native restored resolution; the card scales it.
#[derive(Clone, Copy, PartialEq)]
struct Wanted {
    frame: u32,
}

/// A mod's movie the game draws as a room's backdrop (15-bit, under the
/// characters), which it streams as Aya walks, back and forth: its pictures
/// are decoded on demand, on a thread of their own (`decode_backdrop`).
#[derive(Clone)]
struct Backdrop {
    wanted: Arc<(Mutex<Option<Wanted>>, Condvar)>,
    ready: Arc<(Mutex<BackdropReady>, Condvar)>,
}

/// A backdrop picture made: its frame, and it.
type Made = (u32, Arc<super::Picture>);

#[derive(Clone, Default)]
struct BackdropReady {
    size: Option<(usize, usize)>,
    made: VecDeque<Made>,
    failed: bool,
}

impl BackdropReady {
    fn picture(&self, wanted: Wanted, near: bool) -> Option<Made> {
        self.made
            .iter()
            .filter(|(frame, _)| {
                let distance = frame.abs_diff(wanted.frame);
                distance == 0 || (near && distance <= BACKDROP_NEAR)
            })
            .min_by_key(|(frame, _)| (frame.abs_diff(wanted.frame), *frame > wanted.frame))
            .map(|(frame, picture)| (*frame, picture.clone()))
    }

    fn closest(&self, wanted: Wanted) -> Option<Made> {
        self.made
            .iter()
            .min_by_key(|(frame, _)| frame.abs_diff(wanted.frame))
            .map(|(frame, picture)| (*frame, picture.clone()))
    }

    fn insert(&mut self, frame: u32, picture: Arc<super::Picture>) {
        self.made.retain(|(f, _)| *f != frame);
        self.made.push_back((frame, picture));
        if self.made.len() > BACKDROP_CACHE {
            self.made.pop_front();
        }
    }
}

/// A mod can declare two files as exact reverse sequences in movies/reverse-pairs.tsv
/// (two movie stems and their common frame count). Only matching files from the
/// same mod share their decoded pictures.
fn reverse_pair_count(first: &Path, second: &Path) -> Option<u32> {
    let dir = first.parent()?;
    if second.parent()? != dir {
        return None;
    }
    let a = first.file_stem()?.to_str()?;
    let b = second.file_stem()?.to_str()?;
    let pairs = std::fs::read_to_string(dir.join("reverse-pairs.tsv")).ok()?;
    for line in pairs.lines() {
        let mut fields = line.split_whitespace();
        let (Some(x), Some(y), Some(count)) = (fields.next(), fields.next(), fields.next()) else { continue };
        if ((x == a && y == b) || (x == b && y == a)) && fields.next().is_none() {
            return count.parse::<u32>().ok().filter(|n| *n > 0);
        }
    }
    None
}

/// Declared reverse sequences are known to be room backdrops before MDEC starts.
fn is_paired_backdrop(path: &Path) -> bool {
    let Some(dir) = path.parent() else { return false };
    let Some(stem) = path.file_stem().and_then(|name| name.to_str()) else { return false };
    let Ok(pairs) = std::fs::read_to_string(dir.join("reverse-pairs.tsv")) else { return false };
    pairs.lines().any(|line| {
        let mut fields = line.split_whitespace();
        let (Some(a), Some(b), Some(count)) = (fields.next(), fields.next(), fields.next()) else { return false };
        (stem == a || stem == b) && count.parse::<u32>().is_ok_and(|n| n > 0) && fields.next().is_none()
    })
}

fn backdrop_seed(previous: &Playing, next_path: &PathBuf) -> Option<BackdropReady> {
    let reverse = if &previous.path == next_path { None } else { Some(reverse_pair_count(&previous.path, next_path)?) };
    let (ready, _) = &*previous.backdrop.as_ref()?.ready;
    let ready = ready.lock().unwrap();
    let mut seed = BackdropReady { size: ready.size, ..Default::default() };
    for (frame, picture) in &ready.made {
        let frame = match reverse {
            Some(count) if *frame < count => count - 1 - *frame,
            Some(_) => continue,
            None => *frame,
        };
        seed.insert(frame, picture.clone());
    }
    (!seed.made.is_empty()).then_some(seed)
}

fn stop_playing(state: &mut State) -> Option<Playing> {
    let previous = state.playing.take();
    if let Some(p) = &previous {
        p.stop.store(true, Ordering::Relaxed);
        if let Some(b) = &p.backdrop {
            let ready = b.ready.0.lock().unwrap();
            if !ready.made.is_empty() {
                state.saved.retain(|(path, _)| *path != p.path);
                state.saved.push_back((p.path.clone(), ready.clone()));
                // Retain recently visited views without spending the 32-bit
                // game's whole address space on decoded frames.
                while state.saved.iter().flat_map(|(_, r)| &r.made).map(|(_, p)| p.rgba.len()).sum::<usize>()
                    > (96 << 20)
                {
                    state.saved.pop_front();
                }
            }
        }
    }
    previous
}

fn cached_backdrop(state: &mut State, previous: Option<&Playing>, path: &PathBuf) -> Option<BackdropReady> {
    let cached =
        state.saved.iter().position(|(p, _)| p == path).and_then(|i| state.saved.remove(i)).map(|(_, ready)| ready);
    previous.and_then(|p| backdrop_seed(p, path)).or(cached)
}

/// A movie's sound as decoded so far, at 44.1 kHz, and what was played.
#[derive(Default)]
struct Sound {
    samples: Vec<(i16, i16)>,
    played: usize,
}

#[derive(Default)]
struct State {
    playing: Option<Playing>,
    saved: VecDeque<(PathBuf, BackdropReady)>,
    /// The mod's file of the movie shown full screen that ended last, until
    /// another begins: the frames the game still streams after a movie it
    /// skipped do not take it up again.
    ended: Option<PathBuf>,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(Default::default)
}

/// Replacement stream requested by the game, including the current source frame.
pub fn report_movie() -> Option<(u64, u32, String)> {
    let s = state().lock().unwrap();
    s.playing
        .as_ref()
        .map(|p| (p.hash, p.number, p.path.file_name().unwrap_or_default().to_string_lossy().into_owned()))
}

/// The frame limit of the movie about to stream, as the game tells it
/// (0: not told).
static FRAMES: AtomicU32 = AtomicU32::new(0);
static ROOM_MOVIE: AtomicBool = AtomicBool::new(false);

/// A frame was taken from the stream since the game last began loading one
/// into VRAM (`new_backdrop_frame`).
static TAKEN: AtomicBool = AtomicBool::new(false);

/// Whether the picture the game begins loading now is a movie frame it
/// just took from the stream: not a still picture loaded the same way
/// while a backdrop movie, its frames stopped, still counts as playing.
pub fn new_backdrop_frame() -> bool {
    TAKEN.swap(false, Ordering::Relaxed)
}

/// The game is about to stream a movie `frame_limit` frames long.
#[unsafe(no_mangle)]
pub extern "C" fn pc_movie_frames(frame_limit: u32, room_movie: i32) {
    FRAMES.store(frame_limit, Ordering::Relaxed);
    ROOM_MOVIE.store(room_movie != 0, Ordering::Relaxed);
    diagnostic(format_args!("stream frame limit={frame_limit}"));
}

/// A movie's file name (without its extension): its hash, and its frame
/// limit when movies begin with the same frame.
fn movie_name(hash: u64, frames: Option<u32>) -> String {
    match frames {
        Some(frames) => format!("{hash:016x}-{frames}"),
        None => format!("{hash:016x}"),
    }
}

/// (Movie hash, frame limit if named) -> the mod's file for it.
fn index() -> &'static HashMap<(u64, Option<u32>), PathBuf> {
    static INDEX: OnceLock<HashMap<(u64, Option<u32>), PathBuf>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut out = HashMap::new();
        if !super::enabled() {
            return out;
        }
        for m in super::installed().into_iter().filter(|m| m.enabled).rev() {
            let Ok(entries) = std::fs::read_dir(m.dir.join("movies")) else { continue };
            for e in entries.flatten() {
                let path = e.path();
                let key = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|_| path.extension().is_some_and(|x| x.eq_ignore_ascii_case("mp4")))
                    .and_then(|s| {
                        let (hash, frames) = s.split_once('-').map_or((s, None), |(h, f)| (h, Some(f)));
                        let frames = match frames {
                            Some(f) => Some(f.parse::<u32>().ok()?),
                            None => None,
                        };
                        Some((u64::from_str_radix(hash, 16).ok()?, frames))
                    });
                if let Some(key) = key {
                    out.insert(key, path);
                }
            }
        }
        if !out.is_empty() {
            eprintln!("pe2: mods: {} movies", out.len());
        }
        diagnostic(format_args!("movie index {} files, scale {}", out.len(), crate::runtime::gpu::scale()));
        for ((hash, frames), path) in &out {
            if is_paired_backdrop(path) {
                diagnostic(format_args!("paired file {}: {}", movie_name(*hash, *frames), path.display()));
            }
        }
        out
    })
}

/// The mod's file for the movie of `hash` and frame limit `frames`.
fn mod_file(hash: u64, frames: u32) -> Option<&'static PathBuf> {
    index().get(&(hash, Some(frames))).or_else(|| index().get(&(hash, None)))
}

/// A movie a disc lists: where it begins, and its hash and frame limit.
type Listed = (u32, (u64, u32));

/// The movies each disc lists (`start_discs`), by where they begin.
static ON_DISCS: OnceLock<Vec<Vec<Listed>>> = OnceLock::new();

/// When the game starts, while mods have movies: on a thread, where on
/// `discs` each movie they list begins and its first frame's hash.
pub fn start_discs(discs: &[PathBuf]) {
    if index().is_empty() {
        return;
    }
    let discs = discs.to_vec();
    std::thread::spawn(move || {
        let listed: Vec<Vec<Listed>> = discs
            .iter()
            .map(|image| {
                let mut disc = match crate::disc::open(image) {
                    Ok(d) => d,
                    Err(e) => {
                        eprintln!("pe2: mods: {}: {e}", image.display());
                        return Vec::new();
                    }
                };
                let mut out: Vec<Listed> = Vec::new();
                for m in super::files::movies(disc.as_mut()) {
                    if out.iter().any(|(lba, _)| *lba == m.lba) {
                        continue;
                    }
                    // its first frame only
                    let first = super::files::DiscMovie { frame_limit: 1, listed: String::new(), ..m };
                    if let Some(movie) = read_movie(disc.as_mut(), &first) {
                        out.push((m.lba, (movie.hash, m.frame_limit)));
                    }
                }
                out.sort_unstable_by_key(|(lba, _)| *lba);
                out
            })
            .collect();
        for (disc, movies) in listed.iter().enumerate() {
            diagnostic(format_args!("disc {disc}: {} movies indexed", movies.len()));
            for (lba, (hash, frames)) in movies {
                if mod_file(*hash, *frames).is_some_and(|path| is_paired_backdrop(path)) {
                    diagnostic(format_args!(
                        "paired disc entry disc={disc} lba={lba} movie={}",
                        movie_name(*hash, Some(*frames))
                    ));
                }
            }
        }
        let _ = ON_DISCS.set(listed);
    });
}

/// The movie (hash, frame limit) sector `place.1` of disc `place.0` is
/// in: the last listed to begin at or before it.
fn movie_at(place: (usize, u32)) -> Option<&'static (u64, u32)> {
    let movies = ON_DISCS.get()?.get(place.0)?;
    let i = movies.partition_point(|(lba, _)| *lba <= place.1);
    Some(&movies.get(i.checked_sub(1)?)?.1)
}

/// The game took frame `number` of the movie streaming, `data` (its
/// sectors' payload) to decode; its first sector was sector `place.1` of
/// disc `place.0`.
pub fn frame(number: u32, data: &[u8], place: (usize, u32), dimensions: (u32, u32)) {
    if index().is_empty() {
        return;
    }
    TAKEN.store(true, Ordering::Relaxed);
    let mut s = state().lock().unwrap();
    let now = Instant::now();
    if crate::runtime::trace("movies") {
        let listed = movie_at(place).map(|(hash, count)| movie_name(*hash, Some(*count)));
        let current = s.playing.as_ref().map(|p| (format!("{:016x}", p.hash), p.number));
        diagnostic(format_args!(
            "stream frame={number} disc={} lba={} native={}x{} listed={listed:?} current={current:?}",
            place.0, place.1, dimensions.0, dimensions.1
        ));
    }
    if number == 1 {
        let hash = super::fnv1a(data.iter().copied());
        let frames = FRAMES.swap(0, Ordering::Relaxed);
        let path = mod_file(hash, frames);
        if let Some(p) = s.playing.as_mut()
            && p.room_backdrop
            && !p.own_sound
            && path == Some(&p.path)
        {
            p.number = 1;
            p.at = now;
            if let Some(b) = &p.backdrop {
                *b.wanted.0.lock().unwrap() = Some(Wanted { frame: 0 });
                b.wanted.1.notify_one();
            }
            return;
        }
        let previous = stop_playing(&mut s);
        s.ended = None;
        if crate::runtime::trace("movies") {
            eprintln!("[movies] movie {} begins", movie_name(hash, Some(frames)));
        }
        diagnostic(format_args!(
            "stream begins {} replacement={}",
            movie_name(hash, Some(frames)),
            mod_file(hash, frames).is_some()
        ));
        if let Some(path) = path {
            let seed = cached_backdrop(&mut s, previous.as_ref(), path);
            s.playing = start(hash, path.clone(), 1, seed, dimensions);
        }
        return;
    }
    // A movie taken up at another frame: the one there on the disc.
    if let Some(&(hash, frames)) = movie_at(place) {
        let path = mod_file(hash, frames);
        if s.playing.as_ref().map(|p| &p.path) != path && s.ended.as_ref() != path {
            let previous = stop_playing(&mut s);
            if crate::runtime::trace("movies") {
                eprintln!("[movies] movie {} taken up at frame {number}", movie_name(hash, Some(frames)));
            }
            diagnostic(format_args!(
                "stream seek {} frame={number} replacement={}",
                movie_name(hash, Some(frames)),
                path.is_some()
            ));
            s.playing = path.and_then(|path| {
                let seed = cached_backdrop(&mut s, previous.as_ref(), path);
                start(hash, path.clone(), number, seed, dimensions)
            });
            return;
        }
    }
    if let Some(p) = s.playing.as_mut() {
        let held = now - p.at;
        if held >= HELD_UP || number != p.number + 1 {
            eprintln!(
                "pe2: mods: movie {:016x}: frame {number} after frame {}, {} ms later",
                p.hash,
                p.number,
                held.as_millis()
            );
        }
        p.number = number;
        p.at = now;
        // The game has taken the frame, before MDEC and GPU column uploads.
        // Wake the decoder immediately using the last requested output size.
        if let Some(b) = &p.backdrop {
            let (asked, ring) = &*b.wanted;
            let mut request = asked.lock().unwrap();
            if let Some(w) = request.as_mut() {
                let frame = number.saturating_sub(1);
                if w.frame != frame {
                    w.frame = frame;
                    ring.notify_one();
                }
            }
        }
    }
}

/// Starts playing a mod's movie at frame `first`: its pictures and sound
/// decoded on threads of their own.
fn start(
    hash: u64,
    path: PathBuf,
    first: u32,
    backdrop_seed: Option<BackdropReady>,
    dimensions: (u32, u32),
) -> Option<Playing> {
    let (send, pictures) = sync_channel(AHEAD);
    let stop = Arc::new(AtomicBool::new(false));
    let sound = Arc::new(Mutex::new(Sound::default()));
    let paired_backdrop = is_paired_backdrop(&path);
    let room_backdrop = paired_backdrop || ROOM_MOVIE.load(Ordering::Relaxed);
    if !room_backdrop {
        let (path, stop) = (path.clone(), stop.clone());
        std::thread::spawn(move || {
            if let Err(e) = decode_video(&path, &send, &stop) {
                eprintln!("pe2: mods: {}: {e}", path.display());
            }
        });
    }
    let own_sound = has_sound(&path);
    if own_sound {
        let (path, stop, sound) = (path.clone(), stop.clone(), sound.clone());
        std::thread::spawn(move || {
            if let Err(e) = decode_sound(&path, &sound, &stop) {
                eprintln!("pe2: mods: {}: sound: {e}", path.display());
            }
        });
    }
    diagnostic(format_args!(
        "start {hash:016x} frame={first} paired={paired_backdrop} seed={} path={}",
        backdrop_seed.as_ref().map_or(0, |seed| seed.made.len()),
        path.display()
    ));
    eprintln!("pe2: mods: movie {hash:016x} from {}", path.display());
    let now = Instant::now();
    let mut playing = Playing {
        hash,
        number: first,
        at: now,
        began: now,
        first,
        pictures,
        shown: None,
        next: None,
        sound,
        own_sound,
        stop,
        shown_24bit: false,
        fps: GAME_FPS,
        path,
        backdrop: None,
        paired_backdrop,
        room_backdrop,
        backdrop_seed,
    };
    if room_backdrop && dimensions.0 > 0 && dimensions.1 > 0 {
        // The declared room movie starts decoding as soon as the stream hands
        // out the frame, rather than waiting for the first GPU column.
        let wanted = Wanted { frame: first.saturating_sub(1) };
        begin_backdrop(&mut playing, Some(wanted));
    }
    Some(playing)
}

/// The picture to show now, while a mod's movie plays (else None).
pub fn picture() -> Option<Arc<Picture>> {
    let mut s = state().lock().unwrap();
    let p = s.playing.as_mut()?;
    p.fps = p.fps.max(game_fps(p.number + 1 - p.first, (p.at - p.began).as_secs_f64()));
    let frame = 1.0 / p.fps;
    let now = f64::from(p.number - 1) * frame + p.at.elapsed().as_secs_f64().min(frame);
    loop {
        if p.next.is_none() {
            p.next = p.pictures.try_recv().ok();
        }
        match &p.next {
            Some(n) if n.time <= now => p.shown = p.next.take().map(Arc::new),
            _ => break,
        }
    }
    p.shown.clone()
}

/// Whether the current stream still owns the frame being presented again.
pub fn backdrop_matches(hash: u64, number: u32) -> bool {
    state()
        .lock()
        .unwrap()
        .playing
        .as_ref()
        .is_some_and(|p| p.backdrop.is_some() && (p.hash, p.number) == (hash, number))
}

/// While a mod's movie plays as a room's backdrop: its hash, the game's
/// frame number and its size. Allow the decoder to open the track before
/// the game draws the first column, without waiting indefinitely on errors.
pub fn backdrop_playing(wait: bool) -> Option<(u64, u32, (usize, usize))> {
    let mut s = state().lock().unwrap();
    let p = s.playing.as_mut()?;
    if p.backdrop.is_none() {
        begin_backdrop(p, None);
    }
    let (ready, changed) = &*p.backdrop.as_ref()?.ready;
    let mut ready = ready.lock().unwrap();
    if wait && ready.size.is_none() && !ready.failed {
        let timeout = if p.room_backdrop && !p.paired_backdrop { TEXTURE_WAIT } else { BACKDROP_WAIT };
        ready = changed.wait_timeout_while(ready, timeout, |r| r.size.is_none() && !r.failed).unwrap().0;
    }
    Some((p.hash, p.number, ready.size?))
}

fn begin_backdrop(p: &mut Playing, wanted: Option<Wanted>) {
    let backdrop = Backdrop {
        wanted: Arc::new((Mutex::new(wanted), Condvar::new())),
        ready: Arc::new((Mutex::new(p.backdrop_seed.take().unwrap_or_default()), Condvar::new())),
    };
    let (path, stop, shared) = (p.path.clone(), p.stop.clone(), backdrop.clone());
    std::thread::spawn(move || {
        if let Err(e) = decode_backdrop(&path, &shared, &stop) {
            eprintln!("pe2: mods: {}: {e}", path.display());
            diagnostic(format_args!("backdrop decode failed {}: {e}", path.display()));
            let (ready, changed) = &*shared.ready;
            ready.lock().unwrap().failed = true;
            changed.notify_all();
        }
    });
    p.backdrop = Some(backdrop);
}

/// Request the frame the game is about to load. At the first column wait
/// briefly only if no nearby HD replacement is cached. Use the cached
/// picture immediately, then update it on a later blank if necessary.
pub fn backdrop_picture(wait: bool) -> Option<Made> {
    let s = state().lock().unwrap();
    let p = s.playing.as_ref()?;
    let b = p.backdrop.as_ref()?;
    let wanted = Wanted { frame: p.number.saturating_sub(1) };
    let (asked, ring) = &*b.wanted;
    let mut request = asked.lock().unwrap();
    let new_request = *request != Some(wanted);
    if new_request {
        *request = Some(wanted);
        ring.notify_one();
    }
    drop(request);
    let (ready, changed) = &*b.ready;
    let mut ready = ready.lock().unwrap();
    if wait
        && !ready.failed
        && ready.picture(wanted, true).is_none()
        && (!p.room_backdrop || ready.closest(wanted).is_none())
    {
        let timeout = if p.room_backdrop && !p.paired_backdrop { TEXTURE_WAIT } else { BACKDROP_WAIT };
        ready = changed
            .wait_timeout_while(ready, timeout, |r| {
                !r.failed && r.picture(wanted, true).is_none() && (!p.room_backdrop || r.closest(wanted).is_none())
            })
            .unwrap()
            .0;
    }
    ready.picture(wanted, wait).or_else(|| {
        // Keep showing the nearest restored frame when the decoder is late.
        // A slow seek must not put an original column back on screen.
        if wait && p.room_backdrop { ready.closest(wanted) } else { None }
    })
}

/// Once a vertical blank, `movie` when the game shows 24-bit pictures: a
/// movie has ended once it shows others again (or its frames stopped
/// coming for long).
pub fn tick(movie: bool) {
    let mut s = state().lock().unwrap();
    let Some(p) = s.playing.as_mut() else { return };
    p.shown_24bit |= movie;
    // A room movie is deliberately paused when the player stops walking.
    // Keep its decoder and cached pictures alive until another stream starts.
    let stalled = !p.room_backdrop && p.at.elapsed() > ENDED;
    if (p.shown_24bit && !movie) || stalled {
        p.stop.store(true, Ordering::Relaxed);
        if stalled {
            eprintln!(
                "pe2: mods: movie {:016x}: no frame for {} s after frame {}, ended",
                p.hash,
                ENDED.as_secs(),
                p.number
            );
        } else if crate::runtime::trace("movies") {
            eprintln!("[movies] movie {:016x} ends", p.hash);
        }
        // a movie shown full screen that ended (or was skipped); a room's
        // backdrop held up stays one to take up when Aya moves again
        s.ended = s.playing.take().filter(|_| !stalled).map(|p| p.path);
    }
}

/// Whether the movie's own sound (XA) is to be left out: a mod's plays.
pub fn mutes_xa() -> bool {
    state().lock().unwrap().playing.as_ref().is_some_and(|p| p.own_sound)
}

/// Adds the playing movie's sound to `out` (the SPU's next `frames`
/// samples of mods' sound).
pub fn mix(out: &mut VecDeque<(i16, i16)>, frames: usize) {
    let s = state().lock().unwrap();
    let Some(p) = s.playing.as_ref().filter(|p| p.own_sound) else { return };
    let mut sound = p.sound.lock().unwrap();
    while out.len() < frames {
        out.push_back((0, 0));
    }
    let start = sound.played;
    for (k, o) in out.iter_mut().take(frames).enumerate() {
        let (l, r) = sound.samples.get(start + k).copied().unwrap_or((0, 0));
        *o = (o.0.saturating_add(l), o.1.saturating_add(r));
    }
    sound.played = (start + frames).min(sound.samples.len().max(start));
}

/// STR sectors: their magic, and the payload after their header.
const STR_MAGIC: u32 = 0x8001_0160;
const STR_HEADER: usize = 32;
const STR_PAYLOAD: usize = 2016;

/// Saves each movie the discs' streaming lists list under `out` (see the
/// module's comment): its frames read from the disc as the game streams
/// them, its hash that of its first frame's data as the game takes it.
/// Answers how many movies.
pub fn extract(discs: &mut [Box<dyn crate::disc::Disc>], out: &std::path::Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(out)?;
    std::thread::scope(|scope| extract_in(scope, discs, out))
}

/// `extract`, each movie's `.mp4` encoded on a thread of its own (a few at
/// once: each holds its movie's frames).
fn extract_in<'s>(
    scope: &'s std::thread::Scope<'s, '_>,
    discs: &mut [Box<dyn crate::disc::Disc>],
    out: &'s std::path::Path,
) -> std::io::Result<usize> {
    let most = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let mut encoding: VecDeque<std::thread::ScopedJoinHandle<'s, std::io::Result<()>>> = VecDeque::new();
    let finish = |h: std::thread::ScopedJoinHandle<'s, std::io::Result<()>>| {
        h.join().unwrap_or_else(|_| Err(std::io::Error::other("a movie's encoding panicked")))
    };
    // hash -> the frame limits of the movies saved with it
    let mut saved: HashMap<u64, Vec<u32>> = HashMap::new();
    for disc in discs.iter_mut() {
        let listed = super::files::movies(disc.as_mut());
        if crate::runtime::trace("movies") {
            eprintln!("[movies] {} listed", listed.len());
        }
        let mut starts = std::collections::HashSet::new();
        for m in listed {
            if !starts.insert(m.lba) {
                continue;
            }
            let Some(movie) = read_movie(disc.as_mut(), &m) else {
                if crate::runtime::trace("movies") {
                    eprintln!("[movies] {} at sector {}: no first frame", m.listed, m.lba);
                }
                continue;
            };
            let limits = saved.entry(movie.hash).or_default();
            if limits.contains(&m.frame_limit) {
                continue;
            }
            // another movie beginning with the same frame: both are named
            // by their frame limits
            if let [first] = limits[..] {
                // its .mp4 written first
                while let Some(h) = encoding.pop_front() {
                    finish(h)?;
                }
                let (from, to) = (movie_name(movie.hash, None), movie_name(movie.hash, Some(first)));
                for ext in ["str", "txt", "mp4", "png", "wav"] {
                    let from = out.join(format!("{from}.{ext}"));
                    if from.is_file() {
                        std::fs::rename(from, out.join(format!("{to}.{ext}")))?;
                    }
                }
            }
            let name = movie_name(movie.hash, (!limits.is_empty()).then_some(m.frame_limit));
            limits.push(m.frame_limit);
            let fps = save_movie(&movie, &m, &name, out)?;
            if encoding.len() == most
                && let Some(h) = encoding.pop_front()
            {
                finish(h)?;
            }
            let path = out.join(format!("{name}.mp4"));
            encoding.push_back(scope.spawn(move || write_mp4(&movie.bitstreams, fps, &path)));
        }
    }
    for h in encoding {
        finish(h)?;
    }
    Ok(saved.values().map(Vec::len).sum())
}

/// A movie read from the disc: its hash, frames, sectors spanned, each
/// frame's size and bitstream, a picture and its sound.
struct DiscMovieRead {
    hash: u64,
    frames: u32,
    sectors: u32,
    bitstreams: Vec<(usize, usize, Vec<u8>)>,
    picture: Option<(usize, usize, Vec<u8>)>,
    sound: Vec<(i16, i16)>,
    /// Its sectors as on the disc (2352 bytes each, video and XA sound
    /// interleaved): an STR file.
    raw: Vec<u8>,
}

fn read_movie(disc: &mut dyn crate::disc::Disc, m: &super::files::DiscMovie) -> Option<DiscMovieRead> {
    let mut raw = [0u8; crate::disc::RAW_SECTOR_SIZE];
    let mut xa = crate::runtime::spu::xa::XaDecoder::default();
    let (mut hash, mut last, mut sectors) = (None, 0u32, 0u32);
    let mut frame: (u32, u16, Vec<u8>, u64) = (0, 0, Vec::new(), 0);
    let mut picture = None;
    let mut bitstreams = Vec::new();
    let mut sound = Vec::new();
    let mut channel = None;
    let limit = if m.frame_limit > 0 { m.frame_limit } else { u32::MAX };
    let mut idle = 0;
    // Its sectors, kept up to the last that is its own.
    let (mut sectors_raw, mut kept) = (Vec::new(), 0);
    for lba in m.lba.. {
        if disc.read_sector(lba, &mut raw).is_err() || idle > 64 {
            break;
        }
        sectors += 1;
        sectors_raw.extend_from_slice(&raw);
        let (file, chan, submode) = (raw[16], raw[17], raw[18]);
        if submode & 0x04 != 0 {
            // Its sound: the first XA file and channel met.
            if *channel.get_or_insert((file, chan)) == (file, chan) {
                sound.extend(xa.decode_sector(&raw));
                kept = sectors_raw.len();
            }
            continue;
        }
        let user = &raw[24..24 + 2048];
        let word = |at: usize| u32::from_le_bytes([user[at], user[at + 1], user[at + 2], user[at + 3]]);
        if word(0) != STR_MAGIC {
            idle += 1;
            continue;
        }
        idle = 0;
        let (index, count, number) =
            (u16::from_le_bytes([user[4], user[5]]), u16::from_le_bytes([user[6], user[7]]), word(8));
        // Another movie's frames, or this one's end.
        if number < last || number > limit || (last == 0 && number != 1) {
            break;
        }
        kept = sectors_raw.len();
        if number != frame.0 {
            frame = (number, count, vec![0; usize::from(count) * STR_PAYLOAD], 0);
        }
        if index < count {
            let at = usize::from(index) * STR_PAYLOAD;
            frame.2[at..at + STR_PAYLOAD].copy_from_slice(&user[STR_HEADER..STR_HEADER + STR_PAYLOAD]);
            frame.3 |= 1 << index;
        }
        if frame.3.count_ones() == u32::from(frame.1) {
            last = number;
            if number == 1 {
                hash = Some(super::fnv1a(frame.2.iter().copied()));
            }
            let (w, h) = (
                usize::from(u16::from_le_bytes([user[0x10], user[0x11]])),
                usize::from(u16::from_le_bytes([user[0x12], user[0x13]])),
            );
            // Its picture: the first that is not dark (or three seconds in).
            if picture.is_none()
                && let Some(rgb) = super::files::movie_frame(&frame.2, w, h)
            {
                let mean = rgb.iter().map(|&b| u64::from(b)).sum::<u64>() / rgb.len().max(1) as u64;
                if mean >= 24 || number >= 45 {
                    picture = Some((w, h, rgb));
                }
            }
            bitstreams.push((w, h, frame.2.clone()));
            frame.3 = 0;
        }
    }
    sectors_raw.truncate(kept);
    Some(DiscMovieRead { hash: hash?, frames: last, sectors, bitstreams, picture, sound, raw: sectors_raw })
}

/// Saves `movie` but its `.mp4`; answers its frame rate.
fn save_movie(
    movie: &DiscMovieRead,
    m: &super::files::DiscMovie,
    name: &str,
    out: &std::path::Path,
) -> std::io::Result<f64> {
    std::fs::write(out.join(format!("{name}.str")), &movie.raw)?;
    // The disc streams 150 sectors a second (double speed).
    let fps = f64::from(movie.frames) * 150.0 / f64::from(movie.sectors.max(1));
    let fps = if fps > 22.0 { 30.0 } else { GAME_FPS };
    let text = format!(
        "frames = {}\nframes_per_second = {fps}\nseconds = {:.2}\nwidth = {}\nheight = {}\nlisted = \"{}\"\n",
        movie.frames,
        f64::from(movie.frames) / fps,
        m.width,
        m.height,
        m.listed
    );
    std::fs::write(out.join(format!("{name}.txt")), text)?;
    if let Some((w, h, rgb)) = &movie.picture {
        let file = std::io::BufWriter::new(std::fs::File::create(out.join(format!("{name}.png")))?);
        let mut enc = png::Encoder::new(file, *w as u32, *h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().and_then(|mut wr| wr.write_image_data(rgb)).map_err(std::io::Error::other)?;
    }
    if !movie.sound.is_empty() {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(out.join(format!("{name}.wav")), spec).map_err(std::io::Error::other)?;
        for &(l, r) in &movie.sound {
            w.write_sample(l).and_then(|()| w.write_sample(r)).map_err(std::io::Error::other)?;
        }
        w.finalize().map_err(std::io::Error::other)?;
    }
    Ok(fps)
}

/// Writes a movie's frames as a mod's movie: H.264 (without B-frames), no
/// sound, `fps` frames a second, each frame the size of the first (a frame
/// that does not decode shows the one before).
fn write_mp4(bitstreams: &[(usize, usize, Vec<u8>)], fps: f64, path: &std::path::Path) -> std::io::Result<()> {
    use openh264::encoder::{Encoder, EncoderConfig, FrameRate, QpRange, RateControlMode};
    use openh264::formats::{RgbSliceU8, YUVBuffer};
    let error = |e: &dyn std::fmt::Display| std::io::Error::other(format!("{}: {e}", path.display()));
    let Some(&(width, height, _)) = bitstreams.first() else { return Ok(()) };
    let config = EncoderConfig::new()
        .rate_control_mode(RateControlMode::Off)
        .qp(QpRange::new(MP4_QP, MP4_QP))
        .max_frame_rate(FrameRate::from_hz(fps as f32))
        .skip_frames(false);
    let api = openh264::OpenH264API::from_source();
    let mut encoder = Encoder::with_api_config(api, config).map_err(|e| error(&e))?;
    let (mut sps, mut pps, mut samples) = (Vec::new(), Vec::new(), Vec::new());
    let mut rgb = vec![0u8; width * height * 3];
    for (w, h, bs) in bitstreams {
        if let Some(decoded) = super::files::movie_frame(bs, *w, *h).filter(|_| (*w, *h) == (width, height)) {
            rgb = decoded;
        }
        let yuv = YUVBuffer::from_rgb8_source(RgbSliceU8::new(&rgb, (width, height)));
        let encoded = encoder.encode(&yuv).map_err(|e| error(&e))?;
        // Its units, length-prefixed; the parameter sets go in the track's
        // configuration.
        let (mut sample, mut sync) = (Vec::new(), false);
        for layer in (0..encoded.num_layers()).filter_map(|i| encoded.layer(i)) {
            for unit in (0..layer.nal_count()).filter_map(|i| layer.nal_unit(i)) {
                let unit =
                    unit.strip_prefix(&[0, 0, 0, 1][..]).or_else(|| unit.strip_prefix(&[0, 0, 1][..])).unwrap_or(unit);
                match unit.first().map(|b| b & 0x1F) {
                    Some(7) => sps = unit.to_vec(),
                    Some(8) => pps = unit.to_vec(),
                    Some(kind) => {
                        sync |= kind == 5;
                        sample.extend_from_slice(&(unit.len() as u32).to_be_bytes());
                        sample.extend_from_slice(unit);
                    }
                    None => {}
                }
            }
        }
        samples.push((sample, sync));
    }
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let config = mp4::Mp4Config {
        major_brand: str::parse("isom").map_err(|e| error(&e))?,
        minor_version: 512,
        compatible_brands: ["isom", "iso2", "avc1", "mp41"].iter().filter_map(|b| str::parse(b).ok()).collect(),
        timescale: 1000,
    };
    let mut mp4 = mp4::Mp4Writer::write_start(file, &config).map_err(|e| error(&e))?;
    let avc = mp4::AvcConfig { width: width as u16, height: height as u16, seq_param_set: sps, pic_param_set: pps };
    let track = mp4::TrackConfig {
        track_type: mp4::TrackType::Video,
        timescale: fps as u32,
        language: "und".to_string(),
        media_conf: mp4::MediaConfig::AvcConfig(avc),
    };
    mp4.add_track(&track).map_err(|e| error(&e))?;
    for (k, (bytes, is_sync)) in samples.into_iter().enumerate() {
        let sample = mp4::Mp4Sample {
            start_time: k as u64,
            duration: 1,
            rendering_offset: 0,
            is_sync,
            bytes: mp4::Bytes::from(bytes),
        };
        mp4.write_sample(1, &sample).map_err(|e| error(&e))?;
    }
    mp4.write_end().map_err(|e| error(&e))
}

/// The quantizer of the movies written as mods' (`write_mp4`): fine enough
/// to look as the disc's.
const MP4_QP: u8 = 18;

/// Whether a mod's movie has a sound track.
fn has_sound(path: &PathBuf) -> bool {
    let read = || {
        let file = std::fs::File::open(path).ok()?;
        let size = file.metadata().ok()?.len();
        let mp4 = mp4::Mp4Reader::read_header(std::io::BufReader::new(file), size).ok()?;
        Some(mp4.tracks().values().any(|t| t.track_type().is_ok_and(|k| k == mp4::TrackType::Audio)))
    };
    read().unwrap_or(false)
}

/// A mod's movie's video track (H.264 in MP4, without B-frames).
struct Track {
    mp4: mp4::Mp4Reader<std::io::BufReader<std::fs::File>>,
    id: u32,
    scale: f64,
    count: u32,
    size: (usize, usize),
    /// Its parameter sets, as start-coded units: before the first sample a
    /// decoder takes.
    head: Vec<u8>,
}

impl Track {
    fn open(path: &PathBuf) -> Result<Track, String> {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let len = file.metadata().map_err(|e| e.to_string())?.len();
        let mp4 = mp4::Mp4Reader::read_header(std::io::BufReader::new(file), len).map_err(|e| e.to_string())?;
        let track = mp4
            .tracks()
            .values()
            .find(|t| t.track_type().is_ok_and(|k| k == mp4::TrackType::Video))
            .ok_or("no video track")?;
        let (id, scale) = (track.track_id(), f64::from(track.timescale().max(1)));
        let size = (usize::from(track.width()), usize::from(track.height()));
        let mut head = Vec::new();
        for unit in [track.sequence_parameter_set(), track.picture_parameter_set()] {
            head.extend_from_slice(&[0, 0, 0, 1]);
            head.extend_from_slice(unit.map_err(|e| e.to_string())?);
        }
        let count = mp4.sample_count(id).map_err(|e| e.to_string())?;
        Ok(Track { mp4, id, scale, count, size, head })
    }

    /// Sample `i` (from 1): its units, start-coded, added to `nal`; its
    /// time in seconds and whether it is a key frame.
    fn sample(&mut self, i: u32, nal: &mut Vec<u8>) -> Result<Option<(f64, bool)>, String> {
        let Some(sample) = self.mp4.read_sample(self.id, i).map_err(|e| e.to_string())? else { return Ok(None) };
        // Length-prefixed units to start codes.
        let b = &sample.bytes[..];
        let mut at = 0;
        while at + 4 <= b.len() {
            let n = u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize;
            let unit = b.get(at + 4..at + 4 + n).ok_or("a broken sample")?;
            nal.extend_from_slice(&[0, 0, 0, 1]);
            nal.extend_from_slice(unit);
            at += 4 + n;
        }
        let time = (sample.start_time as f64 + f64::from(sample.rendering_offset)) / self.scale;
        Ok(Some((time, sample.is_sync)))
    }
}

/// A decoded picture as RGB bytes, and its size.
fn rgb_of(yuv: &openh264::decoder::DecodedYUV) -> (usize, usize, Vec<u8>) {
    use openh264::formats::YUVSource;
    let (width, height) = yuv.dimensions();
    let mut rgb = vec![0u8; width * height * 3];
    yuv.write_rgb8(&mut rgb);
    (width, height, rgb)
}

fn decode_error(i: u32, e: impl std::fmt::Display) -> String {
    format!("frame {i}: {e} (B-frames are not supported: encode with -bf 0)")
}

/// Decodes the video track, sending each picture with its time.
fn decode_video(path: &PathBuf, send: &SyncSender<Picture>, stop: &AtomicBool) -> Result<(), String> {
    let mut track = Track::open(path)?;
    let mut decoder = openh264::decoder::Decoder::new().map_err(|e| e.to_string())?;
    let mut nal = track.head.clone();
    for i in 1..=track.count {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let Some((time, _)) = track.sample(i, &mut nal)? else { continue };
        let decoded = decoder.decode(&nal);
        nal.clear();
        let yuv = match decoded {
            Ok(Some(yuv)) => yuv,
            Ok(None) => continue,
            Err(e) => return Err(decode_error(i, e)),
        };
        let (width, height, rgb) = rgb_of(&yuv);
        let pixels = rgb
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| (u32::from(p[0]) << 16) | (u32::from(p[1]) << 8) | u32::from(p[2]))
            .collect();
        if send.send(Picture { width, height, pixels, time }).is_err() {
            break;
        }
    }
    Ok(())
}

/// Decodes the pictures a room's backdrop movie is asked for (`Backdrop`):
/// each from the key frame at or before it, or on from the last one decoded
/// when that is closer; the last asked for wins.
fn decode_backdrop(path: &PathBuf, backdrop: &Backdrop, stop: &AtomicBool) -> Result<(), String> {
    let mut track = Track::open(path)?;
    let (ready, changed) = &*backdrop.ready;
    ready.lock().unwrap().size = Some(track.size);
    changed.notify_all();
    let mut decoder: Option<openh264::decoder::Decoder> = None;
    // the last sample decoded (from 1), and the last picture made
    let (mut at, mut done) = (0, None);
    let mut nal = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        let wanted = {
            let (asked, ring) = &*backdrop.wanted;
            let mut asked = asked.lock().unwrap();
            while (asked.is_none() || *asked == done) && !stop.load(Ordering::Relaxed) {
                asked = ring.wait_timeout(asked, Duration::from_millis(100)).unwrap().0;
            }
            *asked
        };
        let Some(w) = wanted else { continue };
        let first = (w.frame + 1).clamp(1, track.count.max(1));
        let last = first.saturating_add(BACKDROP_AHEAD).min(track.count);
        for target in first..=last {
            if stop.load(Ordering::Relaxed) || *backdrop.wanted.0.lock().unwrap() != Some(w) {
                break;
            }
            let next = Wanted { frame: target - 1 };
            if ready.lock().unwrap().picture(next, false).is_some() {
                continue;
            }
            // the next picture follows; another goes on from the key frame
            // before it, unless the last one decoded is closer
            if decoder.is_none() || target != at + 1 {
                let mut key = target;
                while key > 1 && !track.sample(key, &mut Vec::new())?.is_some_and(|(_, sync)| sync) {
                    key -= 1;
                }
                if decoder.is_none() || target <= at || key > at {
                    decoder = Some(openh264::decoder::Decoder::new().map_err(|e| e.to_string())?);
                    (at, nal) = (key - 1, track.head.clone());
                }
            }
            let Some(d) = decoder.as_mut() else { continue };
            for i in at + 1..=target {
                if stop.load(Ordering::Relaxed) {
                    return Ok(());
                }
                if track.sample(i, &mut nal)?.is_none() {
                    continue;
                }
                let decoded = d.decode(&nal).map_err(|e| decode_error(i, e))?;
                nal.clear();
                at = i;
                if let (true, Some(yuv)) = (i == target, decoded) {
                    let decoded_at = Instant::now();
                    use openh264::formats::YUVSource;
                    let (width, height) = yuv.dimensions();
                    let mut rgba = vec![0u8; width * height * 4];
                    yuv.write_rgba8(&mut rgba);
                    let picture = super::Picture { width: width as u32, height: height as u32, rgba };
                    ready.lock().unwrap().insert(target - 1, Arc::new(picture));
                    changed.notify_all();
                    diagnostic(format_args!(
                        "decoded {} frame={target} size={}x{} convert={}ms",
                        path.file_name().unwrap_or_default().to_string_lossy(),
                        width,
                        height,
                        decoded_at.elapsed().as_millis()
                    ));
                }
            }
        }
        done = wanted;
    }
    Ok(())
}

/// Measures a cold request using the exact decoder used by room movies.
pub(crate) fn check_backdrop_seeks(path: &PathBuf, frames: &[u32]) -> Result<(), String> {
    for &frame in frames {
        let wanted = Wanted { frame: frame.checked_sub(1).ok_or("frame numbers start at 1")? };
        let backdrop = Backdrop {
            wanted: Arc::new((Mutex::new(Some(wanted)), Condvar::new())),
            ready: Arc::new((Mutex::new(BackdropReady::default()), Condvar::new())),
        };
        let stop = AtomicBool::new(false);
        let started = Instant::now();
        std::thread::scope(|scope| {
            let job = scope.spawn(|| {
                let result = decode_backdrop(path, &backdrop, &stop);
                if result.is_err() {
                    backdrop.ready.0.lock().unwrap().failed = true;
                    backdrop.ready.1.notify_all();
                }
                result
            });
            let (ready, _) = backdrop
                .ready
                .1
                .wait_timeout_while(backdrop.ready.0.lock().unwrap(), Duration::from_secs(15), |r| {
                    !r.failed && r.picture(wanted, false).is_none()
                })
                .unwrap();
            let made = ready.picture(wanted, false).is_some();
            drop(ready);
            println!("{} frame={frame} exact={made} seek={}ms", path.display(), started.elapsed().as_millis());
            stop.store(true, Ordering::Relaxed);
            backdrop.wanted.1.notify_one();
            job.join().map_err(|_| "backdrop decoder panicked".to_string())??;
            made.then_some(()).ok_or_else(|| format!("frame {frame} was not decoded"))
        })?;
    }
    Ok(())
}

/// Decodes the sound track into `sound`, at 44.1 kHz stereo, as it goes.
fn decode_sound(path: &PathBuf, sound: &Mutex<Sound>, stop: &AtomicBool) -> Result<(), String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp4");
    let probed = symphonia::default::get_probe()
        .format(&hint, stream, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| e.to_string())?;
    let mut format = probed.format;
    let Some(track) = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL) else {
        return Ok(());
    };
    let (id, rate) = (track.id, track.codec_params.sample_rate.unwrap_or(RATE));
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| e.to_string())?;
    // Linear resampling to 44.1 kHz, carried across packets.
    let step = f64::from(rate) / f64::from(RATE);
    let (mut phase, mut last) = (0.0f64, (0i16, 0i16));
    while let Ok(packet) = format.next_packet() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if packet.track_id() != id {
            continue;
        }
        let Ok(decoded) = decoder.decode(&packet) else { continue };
        let channels = decoded.spec().channels.count().max(1);
        let mut buf = SampleBuffer::<i16>::new(decoded.capacity() as u64, *decoded.spec());
        buf.copy_interleaved_ref(decoded);
        let frames: Vec<(i16, i16)> = buf
            .samples()
            .chunks_exact(channels)
            .map(|f| if channels == 1 { (f[0], f[0]) } else { (f[0], f[1]) })
            .collect();
        let mut out = Vec::with_capacity((frames.len() as f64 / step) as usize + 1);
        while phase < frames.len() as f64 {
            let i = phase as usize;
            let t = (phase - i as f64) as f32;
            let a = if i == 0 { last } else { frames[i - 1] };
            let b = frames[i];
            let mixed = |x: i16, y: i16| (f32::from(x) * (1.0 - t) + f32::from(y) * t) as i16;
            out.push((mixed(a.0, b.0), mixed(a.1, b.1)));
            phase += step;
        }
        phase -= frames.len() as f64;
        if let Some(&l) = frames.last() {
            last = l;
        }
        sound.lock().unwrap().samples.extend(out);
    }
    Ok(())
}
