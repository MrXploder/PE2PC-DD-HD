//! Backgrounds and full-screen pictures (docs/MODDING.md): a mod's
//! `backgrounds/<hash>.png`, where the hash is `screen_hash` of the
//! 320x240 (or so) image the game sends to the GPU, or
//! `backgrounds/<place>.png` (`place_name`: the disc file and chunk it comes
//! from, the same on any version's discs), found on the discs when the game
//! starts and remembered in `background-places.tsv`. The extract saves each
//! one the discs hold as `dumps/backgrounds/<folder>/<place>.png`. Loaded
//! as their disc file is read (`file_read`), the GPU shows them in place of
//! the game's screen images (runtime/gpu/mod.rs).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use super::{Library, Mod, Picture, enabled, files, indexed_textures, installed, mod_files, textures};

/// Bytes of loaded backgrounds kept (a few rooms' worth at 8x).
const BACKGROUNDS_BUDGET: usize = 320 << 20;

/// Screen hash -> camera ID, but only where every place with that picture
/// names the same camera. Reused backgrounds are deliberately ambiguous.
static BACKGROUND_CAMERAS_BY_HASH: OnceLock<HashMap<u64, Option<u64>>> = OnceLock::new();

/// The last full screen image loaded into the displayed area. A screen that
/// is not one uniquely named room background resolves to no camera.
static CURRENT_SCREEN_HASH: AtomicU64 = AtomicU64::new(0);
static HAS_CURRENT_SCREEN: AtomicBool = AtomicBool::new(false);

/// Stable key for a named camera background (`stageN/<room>/fileN_chunk`).
/// Zero is reserved for an invalid key.
pub fn camera_id(key: &str, chunk: usize) -> Option<u64> {
    let (stage, rest) = key.split_once('/')?;
    if !matches!(stage, "stage1" | "stage2" | "stage3" | "stage4" | "stage5") {
        return None;
    }
    let (room, file) = rest.rsplit_once("/file")?;
    room.parse::<u32>().ok()?;
    file.parse::<u32>().ok()?;
    let id = super::fnv1a(place_name(key, chunk).bytes());
    (id != 0).then_some(id)
}

fn camera_hash_index(hashes: &HashMap<files::Place, Vec<u64>>) -> HashMap<u64, Option<u64>> {
    let mut cameras = HashMap::new();
    for ((key, chunk), screens) in hashes {
        let camera = camera_id(key, *chunk);
        for &screen in screens {
            match cameras.entry(screen) {
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(camera);
                }
                std::collections::hash_map::Entry::Occupied(mut entry) => {
                    if *entry.get() != camera {
                        entry.insert(None);
                    }
                }
            }
        }
    }
    cameras
}

/// Records a full, on-screen image before any mod replaces it. Texture
/// selection later resolves this hash only if it names one camera place.
pub fn note_screen_hash(hash: u64) {
    CURRENT_SCREEN_HASH.store(hash, Ordering::Relaxed);
    HAS_CURRENT_SCREEN.store(true, Ordering::Release);
}

// The mapped view survives animated VRAM restores. Limit the override to
// daytime main street and release it on every room or stage transition.
static STREET_PLATE: AtomicU64 = AtomicU64::new(0);
fn street_plate(stage: u32, area: u32, view: u32, files: &HashMap<String, Vec<u64>>) -> u64 {
    if (stage, area) != (2, 2) {
        return 0;
    }
    match files.get(&format!("stage2/201/file{view}")).map(Vec::as_slice) {
        Some([only]) => *only,
        _ => 0,
    }
}
pub(super) fn bind_model_view(stage: u32, area: u32, view: u32) {
    let plate = BACKGROUNDS_BY_FILE.get().map_or(0, |m| street_plate(stage, area, view, m));
    STREET_PLATE.store(plate, Ordering::Release);
}
fn select_plate(bound: u64, screen: Option<u64>) -> Option<u64> {
    if bound == 0 { screen } else { Some(bound) }
}
pub(crate) fn model_screen_hash() -> Option<u64> {
    let bound = STREET_PLATE.load(Ordering::Acquire);
    let screen = current_screen_hash();
    if let Some(h) = screen
        && camera_for_hash(h).is_some()
    {
        return screen;
    }
    select_plate(bound, screen)
}
#[test]
fn day_overlays_do_not_leak() {
    let base = 0x3219_7109_caab_b05f;
    let files =
        HashMap::from([("stage2/201/file2".to_string(), vec![base]), ("stage2/201/file3".to_string(), vec![1, 2])]);
    let active = street_plate(2, 2, 2, &files);
    for overlay in [0xa7cf_138f_501b_20eb, 0xb055_1676_ace6_8612, 0x5817_564b_7ec7_4d97] {
        assert_eq!(select_plate(active, Some(overlay)), Some(base));
    }
    for (stage, area, view) in [(3, 2, 2), (2, 1, 2), (2, 2, 3), (2, 2, 99)] {
        assert_eq!(select_plate(street_plate(stage, area, view, &files), Some(123)), Some(123));
    }
}

pub fn current_screen_hash() -> Option<u64> {
    HAS_CURRENT_SCREEN.load(Ordering::Acquire).then(|| CURRENT_SCREEN_HASH.load(Ordering::Relaxed))
}

pub fn current_camera_id() -> Option<u64> {
    camera_for_hash(current_screen_hash()?)
}

static DAY_CAMERAS: OnceLock<std::collections::HashSet<u64>> = OnceLock::new();

pub(crate) fn day_camera(hash: u64) -> Option<u64> {
    let camera = camera_for_hash(hash)?;
    DAY_CAMERAS.get()?.contains(&camera).then_some(camera)
}

pub(crate) fn camera_for_hash(hash: u64) -> Option<u64> {
    BACKGROUND_CAMERAS_BY_HASH.get()?.get(&hash).copied().flatten()
}

// A separate restoration keeps the original authoring PNG and its disk
// cache reversible. Both the visible plate and foreground cuts use it.
fn load_plate(path: &Path) -> Result<Picture, String> {
    if path.ends_with("pe2dd/backgrounds/stage2_201_file2_1.png")
        && let Some(root) = path.parent().and_then(Path::parent)
    {
        let restored = root.join("restored/stage2_201_file2_1.png");
        if restored.is_file() {
            match super::read_png(&restored, false) {
                Ok(pic) if (pic.width, pic.height) == (2560, 1920) => {
                    eprintln!("pe2: restored street plate 2560x1920");
                    return Ok(pic);
                }
                _ => eprintln!("pe2: invalid street plate, using base"),
            }
        }
    }
    super::rgba_cache::load(path, false)
}
#[test]
fn restored_street_plate() {
    let Ok(path) = std::env::var("PE2_TEST_STREET") else { return };
    let path = Path::new(&path);
    let restored = load_plate(path).unwrap();
    let old = super::read_png(path, false).unwrap();
    assert_eq!((restored.width, restored.height), (2560, 1920));
    assert_ne!(restored.rgba.get(900000..902000), old.rgba.get(900000..902000));
}

fn backgrounds() -> &'static Library<u64> {
    static INDEX: OnceLock<Library<u64>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let library = Library::scan(
            "backgrounds",
            ".png",
            |s| match background_name(s)? {
                BackgroundName::Hash(hash) => Some(hash),
                BackgroundName::Place(..) => None,
            },
            load_plate,
            BACKGROUNDS_BUDGET,
        );
        if enabled() {
            let mods: Vec<Mod> = installed().into_iter().filter(|m| m.enabled).collect();
            for m in &mods {
                let version = m.version.as_deref().map(|v| format!(" {v}")).unwrap_or_default();
                let author = m.author.as_deref().map(|a| format!(" by {a}")).unwrap_or_default();
                let about = m.description.as_deref().map(|d| format!(": {d}")).unwrap_or_default();
                eprintln!("pe2: mod: {}{version}{author}{about}", m.name);
            }
            if !mods.is_empty() {
                eprintln!(
                    "pe2: mods: {} on, {} backgrounds ({} by place), {} textures, {} indexed textures",
                    mods.len(),
                    library.files.len() + background_places().len(),
                    background_places().len(),
                    textures().files.len(),
                    indexed_textures().files.len()
                );
            }
        }
        library
    })
}

/// What a background's file name says: the hash of the picture the game
/// shows, or where the picture is on the discs (`place_name`).
#[derive(Debug, PartialEq)]
enum BackgroundName {
    Hash(u64),
    Place(String, usize),
}

/// The name of the background at chunk `chunk` of the disc file `key`:
/// `stage1/1001/file2` chunk 3 is `stage1_1001_file2_3`.
pub fn place_name(key: &str, chunk: usize) -> String {
    format!("{}_{chunk}", key.replace('/', "_"))
}

fn background_name(stem: &str) -> Option<BackgroundName> {
    if stem.len() == 16
        && let Ok(hash) = u64::from_str_radix(stem, 16)
    {
        return Some(BackgroundName::Hash(hash));
    }
    let (key, chunk) = stem.rsplit_once('_')?;
    let key = key.replace('_', "/");
    if !(key.starts_with("stage") && key.contains("/file")) {
        return None;
    }
    Some(BackgroundName::Place(key, chunk.parse().ok()?))
}

/// The mods' backgrounds named by place, lowest priority first.
pub(crate) fn background_places() -> &'static [(PathBuf, String)] {
    static PLACES: OnceLock<Vec<(PathBuf, String)>> = OnceLock::new();
    PLACES.get_or_init(|| {
        mod_files("backgrounds", ".png")
            .into_iter()
            .filter(|(_, stem)| matches!(background_name(stem), Some(BackgroundName::Place(..))))
            .collect()
    })
}

/// Match the same winning background as the screen renderer, even before
/// the disc's background-place index is ready.
pub(super) fn camera_picture(key: &str, chunk: usize, hash: u64) -> Option<Arc<Picture>> {
    static PATHS: OnceLock<HashMap<String, (usize, PathBuf)>> = OnceLock::new();
    let paths = PATHS.get_or_init(|| {
        mod_files("backgrounds", ".png")
            .into_iter()
            .enumerate()
            .map(|(rank, (path, stem))| (stem.to_ascii_lowercase(), (rank, path)))
            .collect()
    });
    let (_, path) = [paths.get(&place_name(key, chunk)), paths.get(&format!("{hash:016x}"))]
        .into_iter()
        .flatten()
        .max_by_key(|(rank, _)| *rank)?;
    let library = backgrounds();
    if library.resolved.get().unwrap_or(&library.files).get(&hash) == Some(path)
        && let Some(picture) = library.wait(hash, std::time::Duration::from_secs(2))
    {
        return Some(picture);
    }
    load_plate(path).ok().map(Arc::new)
}

pub(super) fn has_hashed_backgrounds() -> bool {
    !backgrounds().files.is_empty()
}

/// Finds on the discs the pictures of the backgrounds mods name by place,
/// then lets them be used. What was found before is kept in
/// `background-places.tsv` in the data folder, so with the same discs only
/// places not looked up yet are read (on a thread: a few seconds for a
/// whole translation's, while the title shows, when only those named by
/// hash are used).
pub(super) fn resolve_background_places(discs: &[PathBuf]) {
    if discs.is_empty() {
        return;
    }
    let since = std::time::Instant::now();
    let mut wanted: std::collections::HashSet<files::Place> = background_places()
        .iter()
        .filter_map(|(_, stem)| match background_name(stem)? {
            BackgroundName::Place(key, chunk) => Some((key, chunk)),
            BackgroundName::Hash(_) => None,
        })
        .collect();
    wanted.extend(super::camera_background_places());
    if wanted.is_empty() {
        return;
    }
    let cache = crate::paths::user_file("background-places.tsv");
    let signature = discs_signature(discs);
    let mut known = read_places(&cache, &signature);
    known.retain(|place, _| wanted.contains(place));
    let missing: std::collections::HashSet<files::Place> =
        wanted.iter().filter(|p| !known.contains_key(*p)).cloned().collect();
    if missing.is_empty() {
        use_background_places(&wanted, &known, since);
        return;
    }
    let discs = discs.to_vec();
    std::thread::spawn(move || {
        // Each disc on a thread of its own.
        let found: Vec<_> = std::thread::scope(|scope| {
            let jobs: Vec<_> =
                discs.iter().map(|image| scope.spawn(|| files::background_hashes(image, &missing))).collect();
            jobs.into_iter()
                .zip(&discs)
                .filter_map(|(job, image)| match job.join() {
                    Ok(Ok(found)) => Some(found),
                    Ok(Err(e)) => {
                        eprintln!("pe2: mods: {}: {e}", image.display());
                        None
                    }
                    Err(_) => None,
                })
                .flatten()
                .collect()
        });
        // Looked up: those not found too (no background there).
        for place in &missing {
            known.entry(place.clone()).or_default();
        }
        // A place on both discs is there twice, most often the same picture.
        for (place, hash) in found {
            let hashes = known.entry(place).or_default();
            if !hashes.contains(&hash) {
                hashes.push(hash);
            }
        }
        use_background_places(&wanted, &known, since);
        if let Err(e) = write_places(&cache, &signature, &known) {
            eprintln!("pe2: mods: {}: {e}", cache.display());
        }
    });
}

/// Where each place's pictures are now known: the backgrounds named by place
/// are used from here on, with those named by hash.
fn use_background_places(
    wanted: &std::collections::HashSet<files::Place>,
    hashes: &HashMap<files::Place, Vec<u64>>,
    since: std::time::Instant,
) {
    let camera_hashes = camera_hash_index(hashes);
    let _ = DAY_CAMERAS.set(
        hashes
            .keys()
            .filter(|(key, _)| key.starts_with("stage2/"))
            .filter_map(|(key, chunk)| camera_id(key, *chunk))
            .collect(),
    );
    let _ = BACKGROUND_CAMERAS_BY_HASH.set(camera_hashes);
    let mut by_file: HashMap<String, Vec<u64>> = HashMap::new();
    for (place, found) in hashes {
        by_file.entry(place.0.clone()).or_default().extend(found);
    }
    let _ = BACKGROUNDS_BY_FILE.set(by_file);
    // All of them again in priority order, those named by hash too.
    let mut files = HashMap::new();
    for (path, stem) in mod_files("backgrounds", ".png") {
        match background_name(&stem) {
            Some(BackgroundName::Hash(hash)) => {
                files.insert(hash, path);
            }
            Some(BackgroundName::Place(key, chunk)) => {
                for &hash in hashes.get(&(key, chunk)).into_iter().flatten() {
                    files.insert(hash, path.clone());
                }
            }
            None => {}
        }
    }
    let missing = wanted.iter().filter(|p| hashes.get(*p).is_none_or(Vec::is_empty)).count();
    let not = if missing > 0 { format!(", {missing} not (no background there)") } else { String::new() };
    eprintln!(
        "pe2: mods: {} backgrounds by place found on the discs in {:.1} s{not}",
        wanted.len() - missing,
        since.elapsed().as_secs_f32()
    );
    let _ = backgrounds().resolved.set(files);
}

/// The disc images as the places' cache was made from: their paths, sizes
/// and times of change.
pub(super) fn discs_signature(discs: &[PathBuf]) -> String {
    discs
        .iter()
        .map(|d| {
            let meta = std::fs::metadata(d).ok();
            let size = meta.as_ref().map_or(0, std::fs::Metadata::len);
            let time = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |t| t.as_secs());
            format!("{} {size} {time}", d.display())
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// The places' cache: `# discs <signature>`, then a line for each place
/// looked up, `<file key> <chunk> <hashes>` (none when there was no
/// background there). Empty when made from other discs.
fn read_places(cache: &Path, signature: &str) -> HashMap<files::Place, Vec<u64>> {
    let Ok(text) = std::fs::read_to_string(cache) else { return HashMap::new() };
    let mut lines = text.lines();
    if lines.next() != Some(&format!("# discs {signature}")) {
        return HashMap::new();
    }
    lines
        .filter_map(|line| {
            let mut parts = line.split(' ');
            let key = parts.next()?.to_string();
            let chunk = parts.next()?.parse().ok()?;
            let hashes = parts.map(|h| u64::from_str_radix(h, 16)).collect::<Result<_, _>>().ok()?;
            Some(((key, chunk), hashes))
        })
        .collect()
}

fn write_places(cache: &Path, signature: &str, places: &HashMap<files::Place, Vec<u64>>) -> std::io::Result<()> {
    let mut lines: Vec<String> = places
        .iter()
        .map(|((key, chunk), hashes)| {
            std::iter::once(format!("{key} {chunk}"))
                .chain(hashes.iter().map(|h| format!("{h:016x}")))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    lines.sort();
    std::fs::write(cache, format!("# discs {signature}\n{}\n", lines.join("\n")))
}

/// Disc file -> the screen images of its backgrounds that mods name by
/// place (found when the game starts).
static BACKGROUNDS_BY_FILE: OnceLock<HashMap<String, Vec<u64>>> = OnceLock::new();

/// The drive starts reading the disc file `key`: the mods' backgrounds of
/// its pictures start loading, to be ready when the game shows them.
pub fn file_read(key: &str) {
    let Some(hashes) = BACKGROUNDS_BY_FILE.get().and_then(|m| m.get(key)) else { return };
    for &hash in hashes {
        backgrounds().get(hash);
    }
}

/// Whether a mod has a background for the screen image `hash` (loaded or
/// not).
pub fn has_background(hash: u64) -> bool {
    let library = backgrounds();
    library.resolved.get().unwrap_or(&library.files).contains_key(&hash)
}

/// Read only an already decoded plate. Never wait for disk or start a load
/// from the model pass, and leave the cache replacement order alone.
pub(crate) fn resident(hash: u64) -> Option<Arc<Picture>> {
    let loaded = backgrounds().loaded.lock().unwrap();
    match loaded.get(&hash) {
        Some(super::Slot::Ready(p, _)) => Some(Arc::clone(p)),
        _ => None,
    }
}

/// The background a mod supplies for the screen image `hash`, once loaded
/// (see Library::get).
pub fn background(hash: u64) -> Option<Arc<Picture>> {
    backgrounds().get(hash)
}

/// The same, waiting up to `limit` for it to load.
pub fn background_wait(hash: u64, limit: std::time::Duration) -> Option<Arc<Picture>> {
    backgrounds().wait(hash, limit)
}

/// Whether anything here wants screen images: mods with backgrounds (named
/// by hash or by place).
pub fn wants_screens() -> bool {
    !backgrounds().files.is_empty() || !background_places().is_empty() || !super::camera_texture_places().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Backgrounds are named by hash or by place.
    #[test]
    fn background_names() {
        assert_eq!(place_name("stage1/1001/file2", 3), "stage1_1001_file2_3");
        assert_eq!(background_name("stage1_1001_file2_3"), Some(BackgroundName::Place("stage1/1001/file2".into(), 3)));
        assert_eq!(background_name("stage0_file120_0"), Some(BackgroundName::Place("stage0/file120".into(), 0)));
        assert_eq!(background_name("00000000deadbeef"), Some(BackgroundName::Hash(0xDEAD_BEEF)));
        assert_eq!(background_name("my_picture_1"), None);
        assert_eq!(background_name("stage1_1001_file2"), None);
    }

    #[test]
    fn repeated_screen_hash_disables_camera_attribution() {
        let mut hashes = HashMap::new();
        hashes.insert(("stage1/601/file10".into(), 1), vec![0x1234]);
        hashes.insert(("stage1/601/file11".into(), 1), vec![0x1234]);
        hashes.insert(("stage1/601/file10".into(), 2), vec![0x5678]);
        let index = camera_hash_index(&hashes);
        assert_eq!(index.get(&0x1234), Some(&None));
        assert_eq!(index.get(&0x5678), Some(&camera_id("stage1/601/file10", 2)));
    }
}
