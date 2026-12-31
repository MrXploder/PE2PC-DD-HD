//! Generate room masks from their restored background only when a view is
//! requested. The native sprite tables and transparency come from the disc;
//! generated pixels are cached in RAM, independently of texture PNGs.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, mpsc};

use super::{CameraTextureKey, Picture, backgrounds, files, kit, mask_cache};
use mask_cache::Images;

const BUDGET: usize = 192 << 20;
type Request = (usize, String);

/// Shared with the resource audit so it checks the actual runtime cuts.
fn generate(source: &mut dyn crate::disc::Disc, layout: &[files::DiscFile], file: &str) -> Images {
    let sources = files::camera_sources(source, layout, file);
    let mut generated = HashMap::new();
    let (Some(chunks), Some(backgrounds)) = (sources.background_chunks.get(file), sources.backgrounds.get(file)) else {
        return generated;
    };
    for (&chunk, bs) in chunks.iter().zip(backgrounds) {
        let Some(pixels) = files::background_pixels(bs) else { continue };
        let hash = super::screen_hash(320, 240, &pixels);
        let Some(picture) = backgrounds::camera_picture(file, chunk, hash) else { continue };
        let Some(camera) = super::camera_id(file, chunk) else { continue };
        for (key, picture) in kit::camera_pictures(&sources, file, camera, &picture) {
            generated.insert(key, Arc::new(picture));
        }
    }
    generated
}

enum Entry {
    Pending,
    Missing,
    Ready { images: Images, bytes: usize, used: u64 },
}

#[derive(Default)]
struct Cache {
    entries: HashMap<Request, Entry>,
    cameras: HashMap<(usize, u64), Request>,
    clock: u64,
    bytes: usize,
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(Cache::default()));
static REQUESTS: OnceLock<mpsc::Sender<Request>> = OnceLock::new();
static DISC: AtomicUsize = AtomicUsize::new(0);

fn named_views() -> &'static HashSet<String> {
    static VIEWS: OnceLock<HashSet<String>> = OnceLock::new();
    VIEWS.get_or_init(|| {
        backgrounds::background_places()
            .iter()
            .filter_map(|(_, name)| super::camera_place(name).map(|(file, _)| file))
            .collect()
    })
}

pub(super) fn available() -> bool {
    !named_views().is_empty() || backgrounds::has_hashed_backgrounds()
}

pub(super) fn start(discs: &[PathBuf]) {
    if discs.is_empty() || !super::above_console() || !available() {
        return;
    }
    let (sender, receiver) = mpsc::channel();
    if REQUESTS.set(sender).is_err() {
        return;
    }
    let discs = discs.to_vec();
    std::thread::spawn(move || {
        // The directory is read once per disc, without keeping its textures
        // or compressed room backgrounds resident in the 32-bit process.
        let mut layouts: HashMap<usize, Vec<files::DiscFile>> = HashMap::new();
        let disk_cache = mask_cache::active_root(&discs);
        while let Ok((disc, file)) = receiver.recv() {
            let key = (disc, file.clone());
            let started = std::time::Instant::now();
            let cached = disk_cache
                .as_ref()
                .filter(|_| file != "stage2/201/file2")
                .and_then(|root| mask_cache::read(&mask_cache::path(root, disc, &file)).ok());
            let hit = cached.is_some();
            let images = cached.unwrap_or_else(|| {
                (|| {
                    let mut source = crate::disc::open(discs.get(disc)?).ok()?;
                    let layout = layouts.entry(disc).or_insert_with(|| files::layout(source.as_mut()));
                    Some(generate(source.as_mut(), layout, &file))
                })()
                .unwrap_or_default()
            });
            crate::camera_trace::event(format_args!(
                "mask_rgba_cache {file} disc={disc} hit={hit} us={}",
                started.elapsed().as_micros()
            ));
            let mut cache = CACHE.lock().unwrap();
            if images.is_empty() {
                cache.entries.insert(key, Entry::Missing);
                continue;
            }
            let bytes = images.values().map(|p| p.rgba.len()).sum();
            cache.clock += 1;
            let used = cache.clock;
            cache.bytes += bytes;
            crate::camera_trace::event(format_args!(
                "masks {file} count={} bytes={bytes} us={}",
                images.len(),
                started.elapsed().as_micros()
            ));
            for &(_, _, camera) in images.keys() {
                cache.cameras.insert((disc, camera), key.clone());
            }
            if crate::runtime::trace("textures") {
                eprintln!("[textures] generated {} masks for {file}, {} KiB", images.len(), bytes / 1024);
            }
            cache.entries.insert(key.clone(), Entry::Ready { images, bytes, used });
            while cache.bytes > BUDGET {
                let oldest = cache
                    .entries
                    .iter()
                    .filter_map(|(k, entry)| match entry {
                        Entry::Ready { used, .. } if *k != key => Some((k, *used)),
                        _ => None,
                    })
                    .min_by_key(|(_, used)| *used)
                    .map(|(k, _)| k.clone());
                let Some(oldest) = oldest else { break };
                if let Some(Entry::Ready { images, bytes, .. }) = cache.entries.remove(&oldest) {
                    cache.bytes -= bytes;
                    crate::camera_trace::event(format_args!("mask_evict {:?} bytes={bytes}", oldest));
                    for &(_, _, camera) in images.keys() {
                        cache.cameras.remove(&(oldest.0, camera));
                    }
                }
            }
        }
    });
}

pub(super) fn file_read(disc: usize, file: &str) {
    DISC.store(disc, Ordering::Relaxed);
    request(file);
}

fn candidate(file: &str) -> bool {
    super::camera_id(file, 0).is_some()
        && file.rsplit_once("/file").and_then(|(_, n)| n.parse::<u32>().ok()).is_some_and(|n| n > 0)
        && (named_views().contains(file) || backgrounds::has_hashed_backgrounds())
}

/// Build with the same generator and source selection as the runtime.
pub(crate) fn build_rgba(discs: &[PathBuf], out: &std::path::Path) -> Result<(), String> {
    let signature = mask_cache::signature(discs).ok_or("Enable only the PE2DD mod")?;
    if out.exists() {
        return Err("Output directory already exists".into());
    }
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).min(4);
    for (disc, image) in discs.iter().enumerate() {
        let layout = files::layout(crate::disc::open(image).map_err(|e| e.to_string())?.as_mut());
        let views: Vec<_> = layout.iter().filter(|f| candidate(&f.key)).map(|f| f.key.as_str()).collect();
        println!("Disc {}: {} candidate views", disc + 1, views.len());
        let counts = std::thread::scope(|scope| {
            let jobs: Vec<_> = views
                .chunks(views.len().div_ceil(workers).max(1))
                .map(|chunk| {
                    let layout = &layout;
                    scope.spawn(move || -> Result<(usize, usize, u64), String> {
                        let mut source = crate::disc::open(image).map_err(|e| e.to_string())?;
                        let mut total = (0, 0, 0);
                        for &view in chunk {
                            let images = generate(source.as_mut(), layout, view);
                            let file = mask_cache::path(out, disc, view);
                            mask_cache::write_checked(&file, &images).map_err(|e| format!("{view}: {e}"))?;
                            let bytes = images.values().map(|p| p.rgba.len() as u64).sum::<u64>();
                            println!("verified disc={} view={view} count={} bytes={bytes}", disc + 1, images.len());
                            total.0 += 1;
                            total.1 += images.len();
                            total.2 += bytes;
                        }
                        Ok(total)
                    })
                })
                .collect();
            jobs.into_iter()
                .map(|job| job.join().map_err(|_| "mask worker failed".to_string())?)
                .collect::<Result<Vec<_>, String>>()
        })?;
        let total = counts.into_iter().fold((0, 0, 0), |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2));
        println!("Disc {}: verified {} views, {} masks, {} bytes", disc + 1, total.0, total.1, total.2);
    }
    if mask_cache::signature(discs).as_ref() != Some(&signature) {
        return Err("Backgrounds or discs changed during building".into());
    }
    std::fs::write(out.join("signature.txt"), signature).map_err(|e| e.to_string())?;
    Ok(())
}

pub(super) fn request(file: &str) {
    let Some(sender) = REQUESTS.get() else { return };
    if !candidate(file) {
        return;
    }
    let key = (DISC.load(Ordering::Relaxed), file.to_owned());
    let mut cache = CACHE.lock().unwrap();
    cache.clock += 1;
    let used = cache.clock;
    match cache.entries.get_mut(&key) {
        Some(Entry::Ready { used: last, .. }) => *last = used,
        Some(_) => (),
        None => {
            cache.entries.insert(key.clone(), Entry::Pending);
            if sender.send(key.clone()).is_err() {
                cache.entries.insert(key, Entry::Missing);
            }
        }
    }
}

/// For backgrounds named by hash, the chunk is only known after reading the
/// view. A file with more than one background still uses the screen hash.
pub(super) fn camera_for_file(file: &str) -> Option<u64> {
    let cache = CACHE.lock().unwrap();
    let key = (DISC.load(Ordering::Relaxed), file.to_owned());
    let Entry::Ready { images, .. } = cache.entries.get(&key)? else { return None };
    let mut cameras = images.keys().map(|&(_, _, camera)| camera);
    let first = cameras.next()?;
    cameras.all(|camera| camera == first).then_some(first)
}

pub(super) fn get(key: CameraTextureKey) -> Option<(usize, Arc<Picture>)> {
    let disc = DISC.load(Ordering::Relaxed);
    let cache = CACHE.lock().unwrap();
    let file = cache.cameras.get(&(disc, key.2))?;
    let Entry::Ready { images, .. } = cache.entries.get(file)? else { return None };
    images.get(&key).cloned().map(|picture| (disc, picture))
}

/// Sheets available for the current disc, camera and palette.
pub(super) fn sheets_for_camera(camera: u64, palette: u64) -> Vec<u64> {
    let disc = DISC.load(Ordering::Relaxed);
    let cache = CACHE.lock().unwrap();
    let Some(file) = cache.cameras.get(&(disc, camera)) else { return Vec::new() };
    let Some(Entry::Ready { images, .. }) = cache.entries.get(file) else { return Vec::new() };
    images.keys().filter_map(|&(sheet, p, c)| (p == palette && c == camera).then_some(sheet)).collect()
}

/// Compare the installed masks with the actual per-disc runtime generator.
/// Keep any variant whose source cannot be identified or reproduced exactly.
pub(crate) fn audit(discs: &[PathBuf], report: &std::path::Path) -> Result<(), String> {
    use super::{SheetName, sheets};
    use std::collections::BTreeMap;
    use std::io::Write;

    struct Mask {
        path: PathBuf,
        sheet: u64,
        palette: u64,
        camera: Option<u64>,
        file: Option<String>,
    }
    let mut catalog = sheets::Catalog::default();
    let mut occurrences: HashMap<u64, HashSet<(usize, String)>> = HashMap::new();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(4);
    for (disc, image) in discs.iter().enumerate() {
        let sources = files::catalog_sources(&files::dialogue_sources_of(image, threads)?);
        for (file, pictures) in &sources.pictures {
            for column in pictures.iter().flat_map(|p| super::dialogue::picture(p)) {
                if !column.rows.is_empty() {
                    occurrences.entry(sheets::sheet_hash(&column.rows)).or_default().insert((disc, file.clone()));
                }
            }
        }
        catalog.extend(sheets::Catalog::new(&sources));
        println!("Catalogued disc {}", disc + 1);
    }

    let mut masks = Vec::new();
    for (path, stem) in super::mod_files("textures-by-camera", ".png") {
        let Some((sheet, palette, camera)) = super::camera_texture_file_name(&stem) else { continue };
        let Some((file, _)) = stem.rsplit_once('-').and_then(|(_, name)| super::camera_place(name)) else { continue };
        let Some(sheet) = super::resolve_sheet(&sheet, &catalog) else { continue };
        masks.push(Mask { path, sheet, palette, camera: Some(camera), file: Some(file) });
    }
    for (path, stem) in super::mod_files("textures", ".png") {
        let Some((sheet, palette)) = super::texture_file_name(&stem) else { continue };
        if !matches!(&sheet, SheetName::Place(name) if name.starts_with("stage") && !name.starts_with("stage0")) {
            continue;
        }
        let Some(sheet) = super::resolve_sheet(&sheet, &catalog) else { continue };
        masks.push(Mask { path, sheet, palette, camera: None, file: None });
    }
    let mut checks = vec![(0usize, 0usize, 0usize); masks.len()]; // tested, generated, exact
    for (disc, image) in discs.iter().enumerate() {
        let layout = files::layout(crate::disc::open(image).map_err(|e| e.to_string())?.as_mut());
        let present: HashSet<&str> = layout.iter().map(|f| f.key.as_str()).collect();
        let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (i, mask) in masks.iter().enumerate() {
            if let Some(file) = &mask.file {
                if present.contains(file.as_str()) {
                    groups.entry(file).or_default().push(i);
                }
            } else {
                for (d, file) in occurrences.get(&mask.sheet).into_iter().flatten() {
                    if *d == disc {
                        groups.entry(file).or_default().push(i);
                    }
                }
            }
        }
        let groups: Vec<_> = groups.into_iter().collect();
        let per = groups.len().div_ceil(threads).max(1);
        let done = AtomicUsize::new(0);
        let results = std::thread::scope(|scope| {
            let jobs: Vec<_> = groups
                .chunks(per)
                .map(|group| {
                    let (layout, masks, done) = (&layout, &masks, &done);
                    let total = groups.len();
                    scope.spawn(move || -> Result<Vec<(usize, bool, bool)>, String> {
                        let mut source = crate::disc::open(image).map_err(|e| e.to_string())?;
                        let mut results = Vec::new();
                        for (file, indices) in group {
                            let generated = generate(source.as_mut(), layout, file);
                            for &i in indices {
                                let mask = &masks[i];
                                let variants: Vec<_> = generated
                                    .iter()
                                    .filter(|(key, _)| {
                                        key.0 == mask.sheet
                                            && (mask.palette == 0 || key.1 == mask.palette)
                                            && mask.camera.is_none_or(|camera| key.2 == camera)
                                    })
                                    .map(|(_, picture)| picture)
                                    .collect();
                                let exact = !variants.is_empty()
                                    && super::read_png(&mask.path, true).is_ok_and(|old| {
                                        variants.iter().all(|p| {
                                            old.width == p.width && old.height == p.height && old.rgba == p.rgba
                                        })
                                    });
                                results.push((i, !variants.is_empty(), exact));
                            }
                            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                            if n % 50 == 0 || n == total {
                                println!("Disc {}: {n}/{total} views checked", disc + 1);
                            }
                        }
                        Ok(results)
                    })
                })
                .collect();
            jobs.into_iter()
                .map(|job| job.join().map_err(|_| "audit reader failed".to_string())?)
                .collect::<Result<Vec<_>, String>>()
        })?;
        for (i, generated, exact) in results.into_iter().flatten() {
            checks[i].0 += 1;
            checks[i].1 += usize::from(generated);
            checks[i].2 += usize::from(exact);
        }
    }
    let mut output = std::io::BufWriter::new(std::fs::File::create(report).map_err(|e| e.to_string())?);
    writeln!(output, "tested\tgenerated\texact\tpath").map_err(|e| e.to_string())?;
    for (mask, (tested, generated, exact)) in masks.iter().zip(checks) {
        writeln!(output, "{tested}\t{generated}\t{exact}\t{}", mask.path.display()).map_err(|e| e.to_string())?;
    }
    output.flush().map_err(|e| e.to_string())?;
    println!("Audited {} masks", masks.len());
    Ok(())
}
