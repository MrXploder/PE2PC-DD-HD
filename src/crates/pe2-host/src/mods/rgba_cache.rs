// Disk cache for the active PE2DD mod only. Keep PNGs authoritative for authoring tools.
use super::{Picture, read_png};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
    time::Instant,
};

fn cached(file: &Path) -> io::Result<Picture> {
    let mut input = fs::File::open(file)?;
    let mut header = [0; 8];
    input.read_exact(&mut header)?;
    let width = u32::from_le_bytes(header[..4].try_into().unwrap());
    let height = u32::from_le_bytes(header[4..].try_into().unwrap());
    if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut rgba = vec![0; (width * height * 4) as usize];
    input.read_exact(&mut rgba)?;
    Ok(Picture { width, height, rgba })
}

pub(super) fn load(path: &Path, alpha: bool) -> Result<Picture, String> {
    let home = crate::paths::user_dir();
    if let Ok(relative) = path.strip_prefix(home.join("mods").join("pe2dd")) {
        let start = Instant::now();
        let result = cached(&home.join("pe2dd-rgba").join(relative).with_extension("rgba"));
        crate::camera_trace::event(format_args!(
            "rgba_cache {} hit={} us={}",
            relative.display(),
            result.is_ok(),
            start.elapsed().as_micros()
        ));
        if let Ok(pic) = result {
            return Ok(pic);
        }
    }
    read_png(path, alpha)
}

fn generate(path: &Path, file: &Path, alpha: bool) -> io::Result<()> {
    let pic = read_png(path, alpha).map_err(io::Error::other)?;
    fs::create_dir_all(file.parent().unwrap())?;
    let tmp = file.with_extension("rgba.tmp");
    let mut output = fs::File::create(&tmp)?;
    output.write_all(&pic.width.to_le_bytes())?;
    output.write_all(&pic.height.to_le_bytes())?;
    output.write_all(&pic.rgba)?;
    drop(output);
    let check = cached(&tmp)?;
    if (check.width, check.height, check.rgba) != (pic.width, pic.height, pic.rgba) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    fs::rename(tmp, file)?;
    println!("verified {}", path.display());
    Ok(())
}

// Accept a complete mod or a staging tree containing only changed PNGs.
pub(crate) fn build(src: &Path, dir: &Path) -> io::Result<()> {
    let mut jobs = Vec::new();
    for category in ["backgrounds", "textures", "textures-by-camera"] {
        for path in super::files_under(&src.join(category)) {
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
                let file = dir.join(path.strip_prefix(src).unwrap()).with_extension("rgba");
                jobs.push((path, file, category != "backgrounds"));
            }
        }
    }
    if jobs.is_empty() {
        return Err(io::ErrorKind::NotFound.into());
    }
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for i in 0..4 {
            let jobs = &jobs;
            workers.push(scope.spawn(move || -> io::Result<()> {
                for (path, file, alpha) in jobs.iter().skip(i).step_by(4) {
                    generate(path, file, *alpha).map_err(|e| io::Error::other(format!("{}: {e}", path.display())))?;
                }
                Ok(())
            }));
        }
        for worker in workers {
            worker.join().unwrap()?;
        }
        Ok(())
    })
}
