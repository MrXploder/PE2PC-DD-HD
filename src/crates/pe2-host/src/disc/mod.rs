//! Reading the player's discs: raw 2352-byte sectors from BIN/CUE or CHD
//! images, and files through ISO 9660.

mod chd;
mod cue;
pub mod iso9660;

mod sector;

pub use sector::*;
use std::path::Path;

/// Opens a `.cue` or `.chd` image.
pub fn open(path: &Path) -> Result<Box<dyn Disc>> {
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("cue") => Ok(Box::new(cue::CueDisc::open(path)?)),
        Some("chd") => Ok(Box::new(chd::ChdDisc::open(path)?)),
        _ => Err(DiscError::Format(format!("{}: unsupported image (use a .cue or .chd)", path.display()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msf_round_trip() {
        assert_eq!(lba_to_bcd_msf(0), [0x00, 0x02, 0x00]);
        assert_eq!(lba_to_bcd_msf(16), [0x00, 0x02, 0x16]);
        assert_eq!(bcd_msf_to_lba([0x00, 0x02, 0x16]), 16);
        for lba in [0, 1, 74, 75, 4499, 4500, 333_000] {
            assert_eq!(bcd_msf_to_lba(lba_to_bcd_msf(lba)), lba);
        }
    }
}
