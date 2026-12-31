//! Local, per-disc and per-view copies of the runtime-generated masks.
//! The complete view (including an empty result) is stored as one file.
use std::{
    collections::HashMap,
    fs,
    io::{self, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use super::{CameraTextureKey, Picture};

pub(super) type Images = HashMap<CameraTextureKey, Arc<Picture>>;
const MAGIC: &[u8; 8] = b"PE2MASK1";

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn read_u32(input: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0; 4];
    input.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_u64(input: &mut impl Read) -> io::Result<u64> {
    let mut bytes = [0; 8];
    input.read_exact(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}

pub(super) fn path(root: &Path, disc: usize, view: &str) -> PathBuf {
    root.join(disc.to_string()).join(view).with_extension("rgba")
}

pub(super) fn read(file: &Path) -> io::Result<Images> {
    let mut input = BufReader::new(fs::File::open(file)?);
    let mut magic = [0; 8];
    input.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(invalid());
    }
    let count = read_u32(&mut input)?;
    if count > 1024 {
        return Err(invalid());
    }
    let mut images = HashMap::new();
    let mut remaining = input.get_ref().metadata()?.len().checked_sub(12).ok_or_else(invalid)?;
    for _ in 0..count {
        let key = (read_u64(&mut input)?, read_u64(&mut input)?, read_u64(&mut input)?);
        let width = read_u32(&mut input)?;
        let height = read_u32(&mut input)?;
        if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
            return Err(invalid());
        }
        let bytes = (width * height * 4) as usize;
        remaining = remaining.checked_sub(32 + bytes as u64).ok_or_else(invalid)?;
        let mut rgba = vec![0; bytes];
        input.read_exact(&mut rgba)?;
        if images.insert(key, Arc::new(Picture { width, height, rgba })).is_some() {
            return Err(invalid());
        }
    }
    if remaining != 0 {
        return Err(invalid());
    }
    Ok(images)
}

pub(super) fn write_checked(file: &Path, images: &Images) -> io::Result<()> {
    fs::create_dir_all(file.parent().unwrap())?;
    let temp = file.with_extension("tmp");
    let mut output = BufWriter::new(fs::File::create(&temp)?);
    output.write_all(MAGIC)?;
    output.write_all(&(images.len() as u32).to_le_bytes())?;
    let mut keys: Vec<_> = images.keys().copied().collect();
    keys.sort_unstable();
    for (sheet, palette, camera) in keys {
        let p = &images[&(sheet, palette, camera)];
        for key in [sheet, palette, camera] {
            output.write_all(&key.to_le_bytes())?;
        }
        output.write_all(&p.width.to_le_bytes())?;
        output.write_all(&p.height.to_le_bytes())?;
        output.write_all(&p.rgba)?;
    }
    output.flush()?;
    drop(output);
    let reread = read(&temp)?;
    if reread.len() != images.len()
        || !images.iter().all(|(key, p)| {
            reread.get(key).is_some_and(|q| p.width == q.width && p.height == q.height && p.rgba == q.rgba)
        })
    {
        return Err(invalid());
    }
    fs::rename(temp, file)?;
    Ok(())
}

// A cache belongs to the two disc images and the local, single PE2DD mod.
// Changes to background membership or source copies invalidate it globally.
// Only metadata is consulted once when opening the cache.
pub(super) fn signature(discs: &[PathBuf]) -> Option<String> {
    let home = crate::paths::user_dir();
    let mod_root = home.join("mods").join("pe2dd");
    let active: Vec<_> = super::installed().into_iter().filter(|m| m.enabled).collect();
    if !super::enabled() || active.len() != 1 || active[0].dir != mod_root {
        return None;
    }
    let mut entries = Vec::new();
    for (png, _) in super::mod_files("backgrounds", ".png") {
        let relative = png.strip_prefix(&mod_root).ok()?;
        let rgba = home.join("pe2dd-rgba").join(relative).with_extension("rgba");
        let stamp = |path: &Path| -> Option<String> {
            let meta = fs::metadata(path).ok()?;
            let modified = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
            Some(format!("{}:{}", meta.len(), modified.as_nanos()))
        };
        entries.push(format!("{} {} {}", relative.display(), stamp(&png)?, stamp(&rgba).unwrap_or_default()));
    }
    entries.sort_unstable();
    let hash = super::fnv1a(entries.join("\n").bytes());
    Some(format!("PE2MASK1\n{}\n{hash:016x}\n", super::backgrounds::discs_signature(discs)))
}

pub(super) fn active_root(discs: &[PathBuf]) -> Option<PathBuf> {
    let root = crate::paths::user_dir().join("pe2dd-masks-rgba");
    let found = fs::read_to_string(root.join("signature.txt")).ok()?;
    (found == signature(discs)?).then_some(root)
}
