//! Host executable: owns the window, renderer, audio, input and the virtual
//! PSX runtime, and drives the decompiled game code (linked as a C static
//! library, see build.rs).

mod camera_trace;
mod codefix;
mod config;
mod controls;
mod disc;
mod discord;
mod gamepad;
mod gfx;
mod icon;
mod launcher;
mod logfile;
mod mods;
mod paths;
mod pause_menu;
mod present;
mod runtime;
mod settings;
mod splash;
#[cfg(test)]
mod synthetic;
mod video;
mod xinput;

use std::path::PathBuf;
use std::process::ExitCode;

mod ffi {
    unsafe extern "C" {
        pub fn pc_boot_load(exe: *const u8, size: usize) -> i32;
        pub fn pc_boot_run() -> i32;
        pub fn pc_libtest(spec: *const std::ffi::c_char) -> i32;
    }
}

const USAGE: &str = "usage: pe2 [disc 1 image] [disc 2 image]\n\
                     Images are your own USA disc dumps, as .cue or .chd (or the\n\
                     Brazilian Portuguese fan translation's).\n\
                     Without arguments, the launcher opens; with --play, pe2.toml's [discs]\n\
                     disc1 and disc2 are played. --extract [parts] [images] saves the discs'\n\
                     contents to dumps/ in the data folder, for making mods: all of them, or\n\
                     the parts named, separated by commas (files, backgrounds, textures,\n\
                     music, movies, texts).\n\
                     --indexed-check <file.idx.png>... checks indexed texture replacements;\n\
                     --indexed-scale <file.idx.png> <factor> <folder> enlarges one, each\n\
                     texel repeated (its values stay the same palette indices);\n\
                     --indexed-from-upscale <picture or folder> <folder> turns enlarged\n\
                     colour previews (dumps/textures/<name>.png made larger, by an AI\n\
                     upscaler say) into indexed replacements.\n\
                     --pieces-from-backgrounds <mod folder> [images] cuts the rooms' pieces\n\
                     drawn over backgrounds from the mod's enlarged backgrounds;\n\
                     --upscale-prepare <work folder> [extract folder] puts there the\n\
                     textures to enlarge, and --upscale-finish <work folder> <mod folder>\n\
                     makes the enlarged ones the mod's textures; --mod-check <mod folder>\n\
                     <out folder> shows the mod's textures and backgrounds next to the\n\
                     game's, with what PE2PC would refuse.";

/// Started from Explorer, the process is alone on a console of its own:
/// let it go, so no empty console window stays behind the game. Started
/// from a terminal, the console is shared and keeps the logs.
fn drop_own_console() {
    use windows_sys::Win32::System::Console::{FreeConsole, GetConsoleProcessList};
    let mut ids = [0u32; 2];
    // SAFETY: a two-entry buffer for the list.
    unsafe {
        if GetConsoleProcessList(ids.as_mut_ptr(), ids.len() as u32) == 1 {
            FreeConsole();
        }
    }
}

/// Whether the process has a console (for the game the launcher starts).
pub fn has_console() -> bool {
    // SAFETY: plain query.
    unsafe { !windows_sys::Win32::System::Console::GetConsoleWindow().is_null() }
}

/// `--indexed-check` and `--indexed-scale` (mods/indexed.rs): answers the
/// exit code, or None for other arguments.
fn indexed_tool(args: &[PathBuf]) -> Option<ExitCode> {
    use mods::indexed;
    match args.first()?.to_str()? {
        "--indexed-check" if args.len() > 1 => {
            let mut failed = false;
            for path in &args[1..] {
                let stem = path.file_name().and_then(|n| n.to_str()).unwrap_or("").trim_end_matches(".idx.png");
                let sheet = stem.rsplit_once('-').map_or(stem, |n| n.0);
                match indexed::read(path) {
                    Ok(t) => println!(
                        "{}: ok, sheet {sheet}, {}-bit, {}x{} texels, {}x{} ({}x)",
                        path.display(),
                        [4, 8][t.depth as usize],
                        t.native.0,
                        t.native.1,
                        t.size.0,
                        t.size.1,
                        t.scale()
                    ),
                    Err(e) => {
                        println!("{}: {e}", path.display());
                        failed = true;
                    }
                }
            }
            Some(if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS })
        }
        "--indexed-scale" if args.len() == 4 => {
            let factor = args[2].to_str().and_then(|f| f.parse::<u32>().ok());
            let result = indexed::read(&args[1]).and_then(|t| match factor {
                Some(f) => indexed::upscale(&t, f),
                None => Err(format!("{} is no whole factor", args[2].display())),
            });
            // The input's sheet name (its hash or its place), kept.
            let stem = args[1].file_name().and_then(|n| n.to_str()).unwrap_or("").trim_end_matches(".idx.png");
            let name = stem.rsplit_once('-').map_or(stem, |n| n.0).to_string();
            match result.and_then(|t| indexed::write_named(&args[3], &name, &t, None)) {
                Ok(out) => {
                    println!("{}", out.display());
                    Some(ExitCode::SUCCESS)
                }
                Err(e) => {
                    eprintln!("pe2: {}: {e}", args[1].display());
                    Some(ExitCode::FAILURE)
                }
            }
        }
        "--indexed-from-upscale" if args.len() == 3 => {
            let (done, failed) = from_upscale(&args[1], &args[2]);
            println!("{done} indexed replacements written in {}, {failed} failed", args[2].display());
            Some(if failed > 0 || done == 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS })
        }
        "--indexed-check" | "--indexed-scale" | "--indexed-from-upscale" => {
            eprintln!("{USAGE}");
            Some(ExitCode::FAILURE)
        }
        _ => None,
    }
}

/// Offline diagnostic: hash every listed named camera background on each
/// disc with the same decoder and hash function the runtime uses.
fn camera_hash_tool(args: &[PathBuf]) -> Option<ExitCode> {
    if args.first()?.as_os_str() != "--camera-hash-check" {
        return None;
    }
    if args.len() < 3 {
        eprintln!("pe2: --camera-hash-check <places.tsv> <disc image> [disc image]");
        return Some(ExitCode::FAILURE);
    }
    let text = match std::fs::read_to_string(&args[1]) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("pe2: {}: {error}", args[1].display());
            return Some(ExitCode::FAILURE);
        }
    };
    let places: std::collections::HashSet<mods::files::Place> = text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let (key, chunk) = line.split_once('\t').or_else(|| line.split_once(' '))?;
            Some((key.to_string(), chunk.parse().ok()?))
        })
        .collect();
    if places.is_empty() {
        eprintln!("pe2: {}: no camera places", args[1].display());
        return Some(ExitCode::FAILURE);
    }
    let mut failed = false;
    for disc in &args[2..] {
        match mods::files::background_hashes(disc, &places) {
            Ok(mut found) => {
                found.sort_by(|a, b| a.0.cmp(&b.0));
                println!("# disc {} ({}/{})", disc.display(), found.len(), places.len());
                for ((key, chunk), hash) in found {
                    println!("{key}\t{chunk}\t{hash:016x}");
                }
            }
            Err(error) => {
                eprintln!("pe2: {}: {error}", disc.display());
                failed = true;
            }
        }
    }
    Some(if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

/// Offline runtime fixture for the shared Security Room sheets. Starts only
/// the disc/mod resolvers, switches the real camera context 10 -> 11 -> 10,
/// and checks a different screen falls back to the global texture.
fn camera_runtime_tool(args: &[PathBuf]) -> Option<ExitCode> {
    let dynamic_only = args.first()?.as_os_str() == "--dynamic-masks-check";
    if !dynamic_only && args.first()?.as_os_str() != "--camera-runtime-check" {
        return None;
    }
    if args.len() != 6 {
        eprintln!("pe2: --camera-runtime-check <disc1> <disc2> <file10 hash> <file11 hash> <other screen hash>");
        return Some(ExitCode::FAILURE);
    }
    let parse = |p: &PathBuf| p.to_str().and_then(|s| u64::from_str_radix(s, 16).ok());
    let (Some(hash10), Some(hash11), Some(hash_other)) = (parse(&args[3]), parse(&args[4]), parse(&args[5])) else {
        eprintln!("pe2: camera screen hashes must be 16 hexadecimal digits");
        return Some(ExitCode::FAILURE);
    };
    let places = [("stage1/601/file10", 1usize), ("stage1/601/file11", 1usize)];
    let cameras = places.map(|(key, chunk)| mods::camera_id(key, chunk).expect("valid camera place"));
    mods::start(&args[1..3]);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(180);
    let catalog = loop {
        if let Some((_, catalog)) = mods::sheets::catalog()
            && catalog.complete
        {
            break catalog;
        }
        if std::time::Instant::now() >= until {
            eprintln!("pe2: camera runtime check timed out waiting for the disc sheet catalog");
            return Some(ExitCode::FAILURE);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let origins = ["stage1/601/file10/0#0", "stage1/601/file10/0#1"];
    let Some(sheets) = origins.map(|origin| catalog.at(origin)).into_iter().collect::<Option<Vec<_>>>() else {
        eprintln!("pe2: camera runtime check: shared Security Room sheets are missing from the disc catalog");
        return Some(ExitCode::FAILURE);
    };
    let palette = 0x2032_f62e_8a4f_03fd;
    let mut observed = Vec::new();
    let mut cached = Vec::new();
    let mut camera_load_pending = 0usize;
    for camera_index in [0usize, 1, 0] {
        mods::note_screen_hash(if camera_index == 0 { hash10 } else { hash11 });
        if dynamic_only {
            mods::note_screen_hash(0);
            mods::pc_bind_view_ot(0x1000 as *const u32, 1, 6, [10, 11][camera_index]);
            mods::begin_view_ot(0x1000);
        }
        while !dynamic_only && mods::current_camera_id() != Some(cameras[camera_index]) {
            if std::time::Instant::now() >= until {
                eprintln!(
                    "pe2: camera runtime check timed out resolving screen hash for file{}",
                    [10, 11][camera_index]
                );
                return Some(ExitCode::FAILURE);
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let mut row = Vec::new();
        for sheet in &sheets {
            let (selected, picture) = loop {
                match mods::replacement_textures(*sheet, palette) {
                    mods::ReplacementTextures::Ready(mut candidates) => {
                        if !candidates.is_empty()
                            && (!dynamic_only
                                || matches!(candidates[0].0, mods::ReplacementTextureKey::GeneratedCamera(..)))
                        {
                            break candidates.remove(0);
                        }
                    }
                    mods::ReplacementTextures::Missing if !dynamic_only => {
                        eprintln!("pe2: camera runtime check: no variant for sheet {sheet:016x}");
                        return Some(ExitCode::FAILURE);
                    }
                    mods::ReplacementTextures::Missing => (),
                    mods::ReplacementTextures::Pending => camera_load_pending += 1,
                }
                if std::time::Instant::now() >= until {
                    eprintln!(
                        "pe2: camera runtime check timed out loading file{} sheet {sheet:016x}",
                        [10, 11][camera_index]
                    );
                    return Some(ExitCode::FAILURE);
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            };
            let expected = (*sheet, palette, cameras[camera_index]);
            if !matches!(selected, mods::ReplacementTextureKey::Camera(key) | mods::ReplacementTextureKey::GeneratedCamera(key, _) if key == expected)
            {
                eprintln!(
                    "pe2: camera runtime check selected {selected:?} for file{}; active camera {:?}, expected {:016x}",
                    [10, 11][camera_index],
                    mods::current_camera_id(),
                    cameras[camera_index]
                );
                return Some(ExitCode::FAILURE);
            }
            let digest = picture.rgba.iter().fold(0xCBF2_9CE4_8422_2325u64, |hash, byte| {
                (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01B3)
            });
            row.push(digest);
            if dynamic_only {
                if picture.width != 1024
                    || picture.height != 2048
                    || !picture.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 255)
                {
                    eprintln!("pe2: dynamic camera mask has unexpected dimensions or no restored texels");
                    return Some(ExitCode::FAILURE);
                }
                if observed.is_empty() {
                    cached.push(picture.clone());
                }
                if observed.len() == 2 && !std::sync::Arc::ptr_eq(&cached[row.len() - 1], &picture) {
                    eprintln!("pe2: dynamic camera mask was not reused from memory");
                    return Some(ExitCode::FAILURE);
                }
            }
            println!(
                "file{} sheet {sheet:016x}: {selected:?}, {}x{}, RGBA hash {:016x}",
                [10, 11][camera_index],
                picture.width,
                picture.height,
                row.last().unwrap()
            );
        }
        observed.push(row);
        if dynamic_only {
            mods::end_view_ot();
        }
    }
    if observed[0] != observed[2] || observed[0] == observed[1] {
        eprintln!("pe2: camera runtime check: camera selection did not switch and restore both sheet variants");
        return Some(ExitCode::FAILURE);
    }
    println!("camera switch 10 -> 11 -> 10: selected both distinct variants and restored file10");
    if dynamic_only {
        println!("generated both cameras from their backgrounds; returning to file10 reused both cached pictures");
        return Some(ExitCode::SUCCESS);
    }
    if camera_load_pending > 0 {
        println!(
            "camera variants were pending during {camera_load_pending} lookup(s); the selector did not fall back globally while they loaded"
        );
    }
    mods::note_screen_hash(hash_other);
    let expected_other = mods::camera_id("stage1/601/file9", 1).expect("valid camera place");
    if mods::current_camera_id() != Some(expected_other) {
        eprintln!("pe2: camera runtime check: unrelated screen hash did not resolve to file9");
        return Some(ExitCode::FAILURE);
    }
    println!("file9 hash maps to file9 camera context, with no file10/file11 variant");
    for sheet in &sheets {
        loop {
            match mods::replacement_textures(*sheet, palette) {
                mods::ReplacementTextures::Ready(candidates) => {
                    if let Some((mods::ReplacementTextureKey::Palette(key), picture)) =
                        candidates.into_iter().find(|(key, _)| matches!(*key, mods::ReplacementTextureKey::Palette(_)))
                    {
                        println!(
                            "unrelated screen sheet {sheet:016x}: global fallback {key:?}, {}x{}",
                            picture.width, picture.height
                        );
                        break;
                    }
                    eprintln!("pe2: camera runtime check: unrelated screen selected no global fallback");
                    return Some(ExitCode::FAILURE);
                }
                mods::ReplacementTextures::Missing => {
                    eprintln!("pe2: camera runtime check: unrelated screen has no global fallback");
                    return Some(ExitCode::FAILURE);
                }
                mods::ReplacementTextures::Pending => {
                    if std::time::Instant::now() >= until {
                        eprintln!("pe2: camera runtime check timed out loading global fallback for sheet {sheet:016x}");
                        return Some(ExitCode::FAILURE);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
            }
        }
    }
    // A menu or composed framebuffer may overwrite the screen hash before
    // the room OT is drawn. Its mapped view must still select its own mask.
    let ot = 0x1000usize;
    for (file, camera) in [(10, cameras[0]), (11, cameras[1])] {
        println!("checking mapped OT for file{file}");
        mods::pc_bind_view_ot(ot as *const u32, 1, 6, file);
        mods::begin_view_ot(ot);
        for sheet in &sheets {
            let expected = (*sheet, palette, camera);
            match mods::replacement_textures(*sheet, palette) {
                mods::ReplacementTextures::Ready(candidates) if candidates.first().is_some_and(|(key, _)| matches!(*key, mods::ReplacementTextureKey::Camera(key) | mods::ReplacementTextureKey::GeneratedCamera(key, _) if key == expected)) => (),
                _ => {
                    println!("pe2: camera runtime check: mapped OT selected the wrong mask for file{file}");
                    return Some(ExitCode::FAILURE);
                }
            }
        }
        mods::end_view_ot();
    }
    mods::clear_view_ot(ot - 4, 2);
    // File9 may itself now have a camera variant. Use an unknown screen to
    // check that no camera from the cleared table survives.
    mods::note_screen_hash(0);
    mods::begin_view_ot(ot);
    let global = matches!(mods::replacement_textures(sheets[0], palette), mods::ReplacementTextures::Ready(candidates) if matches!(candidates.first(), Some((mods::ReplacementTextureKey::Palette(_), _))));
    mods::end_view_ot();
    if !global {
        eprintln!("pe2: camera runtime check: clearing an OT did not remove its view binding");
        return Some(ExitCode::FAILURE);
    }
    println!("mapped OT selects file10/file11 masks despite unrelated screen hash; clearing restores global fallback");
    Some(ExitCode::SUCCESS)
}

/// `--indexed-from-upscale`: each enlarged picture at `source` (a picture,
/// or a folder of them) made an indexed replacement in `out`. A picture
/// named as a ramp picture of `dumps/textures-ramp/` (`<sheet>-<4|8>bit.png`)
/// is read against that ramp; one named as a colour preview of
/// `dumps/textures/` (`<sheet>.png`, `<sheet>-<palette>.png`) against that
/// preview, at its depth (its width: 256 4-bit, 128 8-bit). The sheet's
/// indices come from `dumps/textures-indexed/`. Pictures in folders inside
/// `source` (the extract's: characters/aya...) are made in the same folders
/// inside `out`. One replacement per sheet and depth: the first picture of
/// it wins. Answers how many were written and how many failed.
fn from_upscale(source: &std::path::Path, out: &std::path::Path) -> (usize, usize) {
    use mods::indexed;
    let dumps = paths::user_dir().join("dumps");
    let mut pictures: Vec<PathBuf> =
        if source.is_dir() { mods::files_under(source) } else { vec![source.to_path_buf()] };
    // The colour previews, in whatever folder the extract filed them.
    let previews: std::collections::HashMap<String, PathBuf> = mods::files_under(&dumps.join("textures"))
        .into_iter()
        .filter_map(|p| Some((p.file_stem()?.to_str()?.to_string(), p)))
        .collect();
    pictures.retain(|p| {
        p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png"))
            && !p.to_string_lossy().to_ascii_lowercase().ends_with(".idx.png")
    });
    pictures.sort();
    let (mut done, mut failed) = (0, 0);
    let mut sheets = std::collections::HashSet::new();
    for picture in pictures {
        let Some(name) = picture.file_stem().and_then(|s| s.to_str()) else { continue };
        let result = (|| -> Result<Option<PathBuf>, String> {
            // The sheet's name (its place, or its hash) and its extract.
            let read_native = |sheet: &str, depth: u32| {
                indexed::read(
                    &dumps.join("textures-indexed").join(format!("{}.idx.png", indexed::stem_named(sheet, depth))),
                )
            };
            // A ramp picture's colours are its sheet's indices' greys; a
            // colour preview's are read from it.
            let sheet = match indexed::parse_stem(name) {
                Some(_) => name.rsplit_once('-').map_or(name, |n| n.0),
                None => name.split('-').next().unwrap_or(""),
            };
            if mods::parse_sheet_name(sheet).is_none() {
                return Err("not named as a sheet (<sheet>-<4|8>bit.png, <sheet>.png or <sheet>-<palette>.png)".into());
            }
            let (native, preview) = match indexed::parse_stem(name) {
                Some((_, depth)) => {
                    let native = read_native(sheet, depth)?;
                    let ramp = indexed::ramp(&native);
                    (native, ramp)
                }
                None => {
                    let preview = previews
                        .get(name)
                        .ok_or("no preview of it in dumps/textures (extract first)".to_string())
                        .and_then(|p| mods::read_png(p, true).map_err(|e| format!("{}: {e}", p.display())))?;
                    let depth = match preview.width {
                        256 => 0,
                        128 => 1,
                        w => return Err(format!("its preview is {w} wide: not a 4- or 8-bit sheet")),
                    };
                    (read_native(sheet, depth)?, preview.rgba)
                }
            };
            let key = (native.sheet, native.depth);
            if sheets.contains(&key) {
                return Ok(None);
            }
            let upscaled = mods::read_png(&picture, true)?;
            let made = indexed::from_upscale(
                &native,
                &indexed::Rgba { width: native.size.0, height: native.size.1, pixels: &preview },
                &indexed::Rgba { width: upscaled.width, height: upscaled.height, pixels: &upscaled.rgba },
            )?;
            sheets.insert(key);
            let folder = picture.parent().and_then(|p| p.strip_prefix(source).ok()).unwrap_or(std::path::Path::new(""));
            indexed::write_named(&out.join(folder), sheet, &made, Some(&format!("from the enlarged {name}.png")))
                .map(Some)
        })();
        match result {
            Ok(Some(path)) => {
                done += 1;
                println!("{}", path.display());
            }
            Ok(None) => println!("{}: skipped, its sheet is already done", picture.display()),
            Err(e) => {
                failed += 1;
                println!("{}: {e}", picture.display());
            }
        }
    }
    (done, failed)
}

/// `--pieces-from-backgrounds <mod folder> [images]` (mods/kit.rs): the
/// rooms' pieces cut from the mod's enlarged backgrounds, with the discs
/// given, else pe2.toml's.
fn pieces_tool(args: &[PathBuf]) -> ExitCode {
    let Some(mod_dir) = args.first() else {
        eprintln!("pe2: --pieces-from-backgrounds <mod folder> [disc 1 image] [disc 2 image]");
        return ExitCode::FAILURE;
    };
    let mut images = args[1..].to_vec();
    if images.is_empty() {
        let discs = &config::get().discs;
        images.extend(discs.disc1.iter().chain(discs.disc2.iter()).cloned());
    }
    if images.is_empty() {
        eprintln!("pe2: no disc images: give them, or set them in Setup");
        return ExitCode::FAILURE;
    }
    match mods::kit::pieces_from_backgrounds(&images, mod_dir) {
        Ok(report) => {
            for path in &report.written {
                println!("{}", path.display());
            }
            for why in &report.refused {
                println!("not used: {why}");
            }
            for path in &report.kept {
                println!("kept (already there): {}", path.display());
            }
            println!(
                "{} sheets of rooms' pieces written from {} backgrounds, {} kept",
                report.written.len(),
                report.backgrounds,
                report.kept.len()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("pe2: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The camera-aware counterpart to `--pieces-from-backgrounds`.
fn camera_pieces_tool(args: &[PathBuf]) -> ExitCode {
    if args.len() < 3 {
        eprintln!("pe2: --camera-pieces-from-backgrounds <background mod> <out mod> <disc image> [disc image]");
        return ExitCode::FAILURE;
    }
    match mods::kit::camera_pieces_from_backgrounds(&args[2..], &args[0], &args[1]) {
        Ok(report) => {
            let failed = !report.refused.is_empty();
            println!(
                "{} camera/palette sheets written from {} backgrounds, {} refused",
                report.written.len(),
                report.backgrounds,
                report.refused.len()
            );
            for path in report.written {
                println!("{}", path.display());
            }
            for refusal in report.refused {
                eprintln!("pe2: {refusal}");
            }
            if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
        }
        Err(error) => {
            eprintln!("pe2: {error}");
            ExitCode::FAILURE
        }
    }
}

/// `--upscale-prepare <work folder> [extract folder]` and
/// `--upscale-finish <work folder> <mod folder>` (mods/kit.rs), with the
/// extract in the data folder's dumps/: the exit code, or None for other
/// arguments.
fn upscale_tool(args: &[PathBuf]) -> Option<ExitCode> {
    let dumps = paths::user_dir().join("dumps");
    let result = match (args.first()?.to_str()?, args.len()) {
        ("--upscale-prepare", 2 | 3) => {
            let only = args.get(2).and_then(|o| o.to_str()).map(|o| o.trim_matches(['/', '\\']).replace('\\', "/"));
            mods::kit::prepare(&dumps, &args[1], only.as_deref())
        }
        ("--upscale-finish", 3) => mods::kit::finish(&dumps, &args[1], &args[2]),
        ("--mod-check", 3) => mods::kit::check(&dumps, &args[1], &args[2]),
        ("--upscale-prepare" | "--upscale-finish" | "--mod-check", _) => {
            eprintln!(
                "pe2: --upscale-prepare <work folder> [extract folder] | --upscale-finish <work folder> <mod folder> | --mod-check <mod folder> <out folder>"
            );
            return Some(ExitCode::FAILURE);
        }
        _ => return None,
    };
    Some(match result {
        Ok(report) => {
            for path in &report.written {
                println!("{}", path.display());
            }
            for why in &report.refused {
                println!("not made: {why}");
            }
            println!("{} written, {} not", report.written.len(), report.refused.len());
            if report.refused.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Err(e) => {
            eprintln!("pe2: {e}");
            ExitCode::FAILURE
        }
    })
}

/// What is wrong with the disc images, if one is not the original USA
/// disc it is given as: another game's, the other disc, or one that
/// cannot be read. In the launcher's language (English or Portuguese).
fn wrong_disc(images: &[PathBuf], discs: &mut [Box<dyn disc::Disc>]) -> Option<String> {
    let language = config::get().general.language.clone().unwrap_or_default();
    let text = WRONG_DISC.iter().find(|t| t.0 == language).unwrap_or(&WRONG_DISC[0]);
    for (n, (image, d)) in images.iter().zip(discs.iter_mut()).enumerate() {
        let file = image.file_name().map_or_else(|| image.display().to_string(), |f| f.to_string_lossy().into_owned());
        let what = match disc::iso9660::boot_executable(d.as_mut()) {
            Ok((name, _)) => match disc::iso9660::pe2_disc(&name) {
                Some(k) if k == n => continue,
                Some(k) => text.2.replace("{k}", &(k + 1).to_string()),
                None => text.3.replace("{exe}", &name),
            },
            Err(e) => text.4.replace("{error}", &e.to_string()),
        };
        let head = text.1.replace("{n}", &(n + 1).to_string()).replace("{file}", &file);
        return Some(format!("{head}: {what}. {}", text.5));
    }
    None
}

/// `wrong_disc`'s message in each of the launcher's languages: its code;
/// disc {n} ({file}) is not the game's; it is disc {k}; another game's
/// ({exe}); unreadable ({error}); what to do.
const WRONG_DISC: [(&str, &str, &str, &str, &str, &str); 6] = [
    (
        "en",
        "Disc {n} ({file}) is not the original USA disc {n}",
        "it is disc {k}",
        "it is another game's ({exe})",
        "it cannot be read ({error})",
        "Choose your USA disc images in PE2PC's launcher (Settings), or in the launcher you start it from.",
    ),
    (
        "pt",
        "O disco {n} ({file}) não é o disco {n} original (USA)",
        "é o disco {k}",
        "é de outro jogo ({exe})",
        "não pôde ser lido ({error})",
        "Escolha as imagens dos discos USA no launcher do PE2PC (Configurações), ou no launcher de onde você o inicia.",
    ),
    (
        "fr",
        "Le disque {n} ({file}) n'est pas le disque {n} USA d'origine",
        "c'est le disque {k}",
        "c'est celui d'un autre jeu ({exe})",
        "il ne peut pas être lu ({error})",
        "Choisissez les images des disques USA dans le launcher de PE2PC (Réglages), ou dans le launcher depuis lequel vous le lancez.",
    ),
    (
        "es",
        "El disco {n} ({file}) no es el disco {n} USA original",
        "es el disco {k}",
        "es de otro juego ({exe})",
        "no se puede leer ({error})",
        "Elige las imágenes de los discos USA en el launcher de PE2PC (Ajustes), o en el launcher desde el que lo inicias.",
    ),
    (
        "de",
        "Disc {n} ({file}) ist nicht die originale USA-Disc {n}",
        "sie ist Disc {k}",
        "sie gehört zu einem anderen Spiel ({exe})",
        "sie kann nicht gelesen werden ({error})",
        "Wähle die USA-Disc-Images im Launcher von PE2PC (Einstellungen) oder in dem Launcher, mit dem du es startest.",
    ),
    (
        "it",
        "Il disco {n} ({file}) non è il disco {n} USA originale",
        "è il disco {k}",
        "è di un altro gioco ({exe})",
        "non può essere letto ({error})",
        "Scegli le immagini dei dischi USA nel launcher di PE2PC (Impostazioni), o nel launcher da cui lo avvii.",
    ),
];

/// Shows `text` in a message box (the game has no window yet).
fn show_error(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW};
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (text, caption) = (wide(text), wide("PE2PC"));
    // SAFETY: valid NUL-terminated strings, no owner window.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), MB_OK | MB_ICONERROR | MB_SETFOREGROUND)
    };
}

fn main() -> ExitCode {
    camera_trace::start();
    drop_own_console();
    logfile::start();
    let mut images: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if images.len() == 1 && images[0].as_os_str() == "--pe-effects-check" {
        let result = runtime::gpu::check_pe_effects();
        if let Err(error) = &result {
            eprintln!("pe effects check: {error}");
        }
        logfile::drain();
        return if result.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    if images.len() == 1 && images[0].as_os_str() == "--screen-effects-check" {
        let result = runtime::gpu::check_screen_effects();
        if let Err(error) = &result {
            eprintln!("screenfx check: {error}");
        }
        logfile::drain();
        return if result.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    if images.len() == 3 && images[0].as_os_str() == "--build-rgba-cache" {
        return match mods::rgba_cache::build(&images[1], &images[2]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("cache: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if images.len() >= 3 && images[0].as_os_str() == "--build-mask-rgba-cache" {
        return match mods::dynamic_masks::build_rgba(&images[2..], &images[1]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("mask cache: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(code) = indexed_tool(&images) {
        return code;
    }
    if let Some(code) = camera_hash_tool(&images) {
        return code;
    }
    if let Some(code) = camera_runtime_tool(&images) {
        logfile::drain();
        return code;
    }
    if images.first().is_some_and(|arg| arg == "--backdrop-seek-check") {
        let frames = images.iter().skip(2).map(|p| p.to_string_lossy().parse::<u32>()).collect::<Result<Vec<_>, _>>();
        match (images.get(1), frames) {
            (Some(path), Ok(frames)) if !frames.is_empty() => {
                if let Err(error) = mods::movies::check_backdrop_seeks(path, &frames) {
                    eprintln!("pe2: backdrop seek check: {error}");
                    logfile::drain();
                    return ExitCode::FAILURE;
                }
                return ExitCode::SUCCESS;
            }
            _ => return ExitCode::FAILURE,
        }
    }
    if images.first().is_some_and(|arg| arg == "--dynamic-masks-audit") {
        if images.len() < 4 {
            eprintln!("pe2: --dynamic-masks-audit <report.tsv> <disc1> <disc2>");
            logfile::drain();
            return ExitCode::FAILURE;
        }
        let result = mods::dynamic_masks::audit(&images[2..], &images[1]);
        if let Err(error) = result {
            eprintln!("pe2: mask audit: {error}");
            logfile::drain();
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }
    if images.first().is_some_and(|a| a.as_os_str() == "--pieces-from-backgrounds") {
        return pieces_tool(&images[1..]);
    }
    if images.first().is_some_and(|a| a.as_os_str() == "--camera-pieces-from-backgrounds") {
        return camera_pieces_tool(&images[1..]);
    }
    if let Some(code) = upscale_tool(&images) {
        return code;
    }
    // `--extract [parts] [images]`: all parts unless named (files.rs Parts).
    let extract = images.first().is_some_and(|a| a.as_os_str() == "--extract");
    let mut parts = mods::files::Parts::ALL;
    if extract {
        images.remove(0);
        if let Some(named) = images.first().and_then(|a| a.to_str()).filter(|a| !a.contains(['.', '/', '\\'])) {
            let Some(named) = mods::files::Parts::parse(named) else {
                eprintln!("pe2: --extract {named}: parts are all, {}", mods::files::Parts::NAMES);
                return ExitCode::FAILURE;
            };
            parts = named;
            images.remove(0);
        }
    }
    // No arguments: the launcher, except for the unattended and test runs
    // the PE2_* variables drive. It plays with `--play`.
    let unattended =
        ["PE2_INPUT", "PE2_REPLAY", "PE2_LIBTEST", "PE2_SELFTEST"].iter().any(|v| std::env::var_os(v).is_some());
    if images.is_empty() && !unattended && !extract {
        return launcher::run();
    }
    if images.len() == 1 && images[0].as_os_str() == "--play" {
        images.clear();
    }
    eprintln!("pe2: PE2PC {} ({})", env!("CARGO_PKG_VERSION"), env!("PE2_COMMIT"));
    eprintln!("pe2: data folder: {}", paths::user_dir().display());
    if images.is_empty() {
        let discs = &config::get().discs;
        images.extend(discs.disc1.iter().chain(discs.disc2.iter()).cloned());
    }
    if images.is_empty() || images.len() > 2 {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    }

    let mut discs = Vec::new();
    for image in &images {
        match disc::open(image) {
            Ok(d) => discs.push(d),
            Err(err) => {
                eprintln!("pe2: {}: {err}", image.display());
                return ExitCode::FAILURE;
            }
        }
    }
    for (n, (image, d)) in images.iter().zip(&discs).enumerate() {
        let tracks = d.tracks().len();
        eprintln!(
            "pe2: disc {}: {} ({tracks} track{}, {} sectors)",
            n + 1,
            image.file_name().map_or_else(|| image.display().to_string(), |f| f.to_string_lossy().into_owned()),
            if tracks == 1 { "" } else { "s" },
            d.total_sectors()
        );
    }
    // Another game's disc, or the discs swapped, would run code that is not
    // there: say so instead (the launcher checks them too, other launchers
    // do not).
    let tests = ["PE2_LIBTEST", "PE2_SELFTEST"].iter().any(|v| std::env::var_os(v).is_some());
    if !extract
        && !tests
        && let Some(problem) = wrong_disc(&images, &mut discs)
    {
        eprintln!("pe2: {problem}");
        if !unattended {
            show_error(&problem);
        }
        return ExitCode::FAILURE;
    }
    let disc1 = &mut discs[0];
    let (exe_name, exe) = match disc::iso9660::boot_executable(disc1.as_mut()) {
        Ok(found) => found,
        Err(err) => {
            eprintln!("pe2: {}: {err}", images[0].display());
            return ExitCode::FAILURE;
        }
    };

    // SAFETY: `exe` outlives the call, which copies it into PSX memory.
    let status = unsafe { ffi::pc_boot_load(exe.as_ptr(), exe.len()) };
    if status != 0 {
        let reason = match status {
            -1 => "could not map PSX memory at 0x80000000 / 0x1F800000",
            -2 => "not a valid PS-X EXE",
            -3 => "no thunk table for the main image",
            _ => "unknown error",
        };
        eprintln!("pe2: boot failed ({status}): {reason}");
        return ExitCode::FAILURE;
    }
    // A translation's changes to the code, in the data (codefix.rs).
    codefix::apply(&exe);
    // The extract runs the game's sound code for its songs (music.rs).
    if extract {
        let out = paths::user_file("dumps");
        return match mods::files::extract(&mut discs, &out, parts) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("pe2: extract: {}: {e}", out.display());
                ExitCode::FAILURE
            }
        };
    }
    if let Ok(spec) = std::env::var("PE2_LIBTEST") {
        let spec = std::ffi::CString::new(spec).unwrap_or_default();
        // SAFETY: the executable is loaded; `spec` is NUL-terminated.
        let failures = unsafe { ffi::pc_libtest(spec.as_ptr()) };
        return if failures == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    if std::env::var_os("PE2_SELFTEST").is_some() {
        let failures = runtime::selftest::run(runtime::library_address);
        return if failures == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    // The disc's executable supplies the game's data (tables, text, initial
    // values) at its PlayStation addresses; its MIPS code is never run.
    eprintln!("pe2: game data: {exe_name} from disc 1 ({} KB), loaded into PlayStation memory", exe.len() / 1024);
    eprintln!("pe2: game code: native, starting the game");
    mods::start(&images);
    runtime::replay::start();
    runtime::start(discs);
    video::start();
    gamepad::start();
    discord::start();
    // The PE2PC screen first (splash.rs).
    splash::wait();

    // SAFETY: memory and thunks are set up by pc_boot_load.
    let ret = unsafe { ffi::pc_boot_run() };
    eprintln!("pe2: main() returned {ret}");
    ExitCode::SUCCESS
}
