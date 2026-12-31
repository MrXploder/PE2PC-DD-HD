//! Day exterior exposure at upload only. Leave CPU lighting samples and disk caches untouched.
use std::{borrow::Cow, collections::HashMap, sync::LazyLock};

// Peak midtone lift in 8-bit levels. Reference stage2/101/file2, chunk 1 stays unmodified.
const VIEWS: &[(&str, usize, u8)] = &[
    ("stage2/101/file4", 0, 44),
    ("stage2/101/file5", 0, 9),
    ("stage2/101/file6", 0, 34),
    ("stage2/101/file9", 0, 22),
    ("stage2/101/file10", 0, 20),
    ("stage2/101/file11", 0, 22),
    ("stage2/101/file12", 0, 24),
    ("stage2/101/file14", 0, 12),
    ("stage2/201/file2", 1, 5),
    ("stage2/201/file3", 1, 7),
    ("stage2/201/file4", 1, 9),
    ("stage2/201/file5", 1, 6),
    ("stage2/201/file6", 1, 9),
    ("stage2/201/file7", 1, 10),
    ("stage2/201/file9", 0, 40),
    ("stage2/201/file10", 1, 14),
    ("stage2/201/file11", 0, 13),
    ("stage2/201/file12", 0, 8),
    ("stage2/201/file13", 1, 10),
    ("stage2/501/file2", 0, 9),
    ("stage2/501/file3", 0, 9),
    ("stage2/501/file4", 1, 7),
    ("stage2/501/file5", 1, 5),
    ("stage2/1501/file2", 1, 9),
    ("stage2/1501/file3", 1, 9),
    ("stage2/1501/file4", 1, 6),
    ("stage2/1501/file6", 1, 7),
    ("stage2/1501/file7", 0, 10),
    ("stage2/2001/file4", 1, 9),
    ("stage2/2001/file5", 1, 15),
    ("stage2/2001/file6", 1, 8),
    ("stage2/2001/file7", 1, 10),
    ("stage2/2001/file8", 1, 7),
    ("stage2/2001/file9", 1, 11),
    ("stage2/2001/file11", 1, 11),
    ("stage2/2001/file13", 0, 10),
    ("stage2/2001/file14", 1, 12),
    ("stage2/2001/file16", 0, 8),
    ("stage2/2001/file17", 0, 12),
    ("stage2/2001/file19", 1, 10),
    ("stage2/2001/file20", 1, 7),
    ("stage2/2101/file3", 1, 7),
    ("stage2/2101/file4", 1, 16),
    ("stage2/2101/file5", 1, 8),
    ("stage2/2101/file6", 0, 14),
    ("stage2/2101/file7", 0, 12),
    ("stage2/2201/file2", 1, 10),
    ("stage2/2201/file3", 1, 10),
    ("stage2/2201/file4", 0, 5),
    ("stage2/2501/file2", 1, 7),
    ("stage2/2501/file3", 1, 10),
    ("stage2/2501/file4", 1, 11),
    ("stage2/2501/file5", 1, 7),
    ("stage2/2501/file7", 1, 10),
    ("stage2/2601/file2", 1, 16),
    ("stage2/2601/file3", 1, 10),
    ("stage2/2601/file4", 1, 10),
    ("stage2/2601/file5", 1, 15),
    ("stage2/2601/file6", 0, 26),
    ("stage2/2601/file7", 1, 19),
    ("stage2/2901/file2", 1, 10),
    ("stage2/2901/file3", 0, 7),
    ("stage2/2901/file4", 1, 12),
    ("stage2/2901/file5", 1, 17),
    ("stage2/2901/file7", 1, 6),
    ("stage2/2901/file8", 1, 7),
    ("stage2/2901/file9", 1, 7),
    ("stage2/2901/file11", 0, 10),
    ("stage2/2901/file12", 0, 16),
    ("stage2/2901/file13", 0, 8),
    ("stage2/2901/file15", 1, 18),
    ("stage2/2901/file18", 1, 19),
    ("stage2/2901/file19", 1, 10),
    ("stage2/2901/file20", 0, 18),
    ("stage2/2901/file21", 0, 7),
    ("stage2/2901/file22", 0, 13),
];

fn curve(lift: u8) -> [u8; 256] {
    std::array::from_fn(|i| {
        let x = i as f32;
        let t = ((x - 12.) / 108.).min((255. - x) / 110.).clamp(0., 1.);
        (x + f32::from(lift) * t * t * (3. - 2. * t)).round() as u8
    })
}
fn exposure(key: &str, lift: u8) -> [u8; 256] {
    if key != "stage2/201/file9" {
        return curve(lift);
    }
    // Lift the shaded entrance while retaining the hard sun boundary.
    std::array::from_fn(|i| {
        let x = i as f32;
        let t = ((x - 4.) / 68.).min((240. - x) / 168.).clamp(0., 1.);
        (x + f32::from(lift) * t * t * (3. - 2. * t)).round() as u8
    })
}
#[test]
fn doorway_shadows() {
    let lut = exposure("stage2/201/file9", 40);
    assert!(lut.windows(2).all(|w| w[0] <= w[1]));
    assert_eq!((lut[0], lut[72], lut[255]), (0, 112, 255));
    assert!(lut[210] <= 214);
}
static TABLES: LazyLock<HashMap<u64, [u8; 256]>> = LazyLock::new(|| {
    VIEWS
        .iter()
        .filter_map(|&(key, chunk, lift)| Some((crate::mods::camera_id(key, chunk)?, exposure(key, lift))))
        .collect()
});

pub(super) fn table(camera: u64) -> Option<&'static [u8; 256]> {
    TABLES.get(&camera)
}

pub(super) fn grade(camera: u64, rgba: &mut Cow<'_, [u8]>) {
    let Some(table) = TABLES.get(&camera) else { return };
    for pixel in rgba.to_mut().as_chunks_mut::<4>().0 {
        for value in &mut pixel[..3] {
            *value = table[usize::from(*value)];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_exposure() {
        assert_eq!(TABLES.len(), VIEWS.len());
        for &(key, chunk, lift) in VIEWS {
            assert!(key.starts_with("stage2/"));
            let night = key.replace("stage2/", "stage3/");
            assert!(!TABLES.contains_key(&crate::mods::camera_id(&night, chunk).unwrap()));
            let lut = curve(lift);
            assert!(lut.windows(2).all(|w| w[0] <= w[1]));
            assert_eq!((lut[0], lut[12], lut[255]), (0, 12, 255));
        }
        let mut data = Cow::Borrowed(&[128u8, 0, 255, 76][..]);
        grade(crate::mods::camera_id("stage2/101/file2", 1).unwrap(), &mut data);
        assert!(matches!(data, Cow::Borrowed(_)));
        grade(crate::mods::camera_id("stage2/101/file4", 0).unwrap(), &mut data);
        assert_eq!(data.as_ref(), [172, 0, 255, 76]);
    }
}
