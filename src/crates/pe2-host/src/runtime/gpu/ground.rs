//! Screen-space lighting for a painted floor. Sample the clean plate, never
//! the composite (the model and its own shadow would bias the next frame).
use crate::mods::{Picture, model_mesh::MeshDraw};

const CAR: u64 = 0xc72c_84df_128b_c960;
const CAR_OVERLAY: u64 = 0xd8e0_0db5_afac_7cfc;
const PHONE: u64 = 0x71d8_6d76_9965_986a;
const STREET: u64 = 0x68c4_db64_fb59_14d5;

fn plate(hash: u64) -> u64 {
    if hash == CAR_OVERLAY { CAR } else { hash }
}

#[derive(Clone, Copy)]
pub(super) struct Light {
    pub gain: [f32; 3],
    pub bounce: Option<[f32; 3]>,
    pub sky: [f32; 3],
    pub direction: [f32; 2],
    pub sun: f32,
    pub opacity: f32,
}

impl Light {
    pub const NEUTRAL: Self =
        Self { sky: [1.; 3], bounce: None, gain: [1.; 3], direction: [0.; 2], sun: 0., opacity: 0. };
}

fn smooth(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// A small, weighted footprint averages texture detail, with a minimum
// width for distant feet. Coordinates are relative to the active draw area.
fn sample(pic: &Picture, foot: [f32; 4], lut: Option<&[u8; 256]>) -> Option<(f32, [f32; 3])> {
    let mut rgb = [0.; 3];
    let [x, y, rx, ry] = foot;
    if !(0.0..320.).contains(&x) || !(0.0..240.).contains(&y) || pic.width == 0 || pic.height == 0 {
        return None;
    }
    let mut sum = 0.;
    let mut weight = 0.;
    for j in -4i32..=4 {
        for i in -5i32..=5 {
            let u = x + i as f32 * rx.clamp(3.5, 10.) * 0.32;
            let v = y + j as f32 * ry.clamp(1.8, 5.) * 0.36;
            let px = ((u / 320.) * pic.width as f32) as usize;
            let py = ((v / 240.) * pic.height as f32) as usize;
            if px >= pic.width as usize || py >= pic.height as usize || u < 0. || v < 0. {
                continue;
            }
            let at = 4 * (py * pic.width as usize + px);
            let mut c: [u8; 3] = pic.rgba.get(at..at + 3)?.try_into().ok()?;
            if let Some(table) = lut {
                c = c.map(|v| table[v as usize]);
            }
            let w = ((6 - i.abs()) * (5 - j.abs())) as f32;
            sum += w * (0.213 * f32::from(c[0]) + 0.715 * f32::from(c[1]) + 0.072 * f32::from(c[2]));
            for k in 0..3 {
                rgb[k] += w * f32::from(c[k]);
            }
            weight += w;
        }
    }
    (weight > 0.).then(|| (sum / weight, rgb.map(|v| v / weight)))
}

fn lighting(hash: u64, luma: f32, key_x: f32) -> Light {
    // Screen space: +Y down. The first exterior uses the car and fence
    // shadows as direction references. Other views use a weaker estimate.
    let (low, high, direction, shade, lit, opacity) = match plate(hash) {
        CAR => (65., 151., [-0.62, 0.31], 0.53, 1.13, 0.38),
        PHONE => (54., 119., [-0.45, 0.13], 0.65, 1.06, 0.27),
        STREET => (50., 115., [-0.51, 0.17], 0.64, 1.08, 0.31),
        _ => (48., 155., [-0.42 * key_x.clamp(-1., 1.), 0.18], 0.81, 1.04, 0.19),
    };
    let sun = smooth((luma - low) / (high - low));
    let value = shade + (lit - shade) * sun;
    let gain = [value * (0.91 + 0.12 * sun), value, value * (1.13 - 0.19 * sun)];
    Light { sky: [1.; 3], bounce: None, gain, direction, sun, opacity: opacity * sun }
}

// Desaturate noisy floor colours and suppress chroma in deep shadows.
fn reflected(rgb: [f32; 3], luma: f32) -> [f32; 3] {
    rgb.map(|v| (1. + 0.68 * (v - luma) / (luma + 28.)).clamp(0.74, 1.26))
}

const PORCH: u64 = 0xbb8e_c573_a364_8fce;

// Left edge of the roof shadow along the walkway, in 320x240 plate space.
// A bright tile or doormat cannot raise direct sun above this envelope.
fn cover(x: f32, y: f32) -> f32 {
    let d = (y - 160.).clamp(0., 80.);
    let edge = 161. - 0.10 * d - 0.0071 * d * d;
    smooth((x - edge + 6.) / 12.)
}

const COURT: u64 = 0xc5d6_3cf5_f3de_541a;
const ENTRY: u64 = 0x7247_b2fe_2564_bb26;

fn daylight_response(light: &mut Light, roof: f32, hash: u64) {
    light.sun *= 1. - 0.94 * roof;
    light.opacity *= 1. - roof;
    let sun = light.sun;
    let level = light.gain[1];
    let value = level * (1. - roof) + roof * (0.48 + 0.12 * level);
    light.gain = [value * (0.91 + 0.12 * sun), value, value * (1.13 - 0.19 * sun)];
    if hash == ENTRY {
        // Sand and sunlit plaster return warm diffuse light into this recess.
        // Never increase the direct component or its projected shadow.
        let shade = 1. - smooth(sun);
        for (gain, fill) in light.gain.iter_mut().zip([0.155, 0.087, 0.015]) {
            *gain += shade * fill;
        }
    }
}

#[derive(Default)]
pub(super) struct Adaptation {
    last: Option<(u64, std::time::Instant, Light)>,
}
impl Adaptation {
    pub(super) fn apply(&mut self, camera: Option<u64>, mut next: Light, now: std::time::Instant) -> Light {
        let (Some(id), Some(mut tint)) = (camera, next.bounce) else {
            self.last = None;
            return next;
        };
        if let Some((prev, at, old)) = self.last
            && (prev == id || matches!((prev, id), (COURT, ENTRY) | (ENTRY, COURT)))
            && let Some(before) = old.bounce
        {
            let dt = now.saturating_duration_since(at).as_secs_f32();
            if dt < 0.35 {
                let tau = if next.sun < old.sun { 0.085 } else { 0.155 };
                // Let the eye adapt more slowly than the moving cast shadow.
                let ambient =
                    if matches!(id, COURT | ENTRY) { 1. - (-dt / 0.30).exp() } else { 1. - (-dt / tau).exp() };
                let a = 1. - (-dt / tau).exp();
                let blend = |x: f32, y: f32| x + (y - x) * a;
                next.sun = blend(old.sun, next.sun);
                next.opacity = blend(old.opacity, next.opacity);
                for k in 0..3 {
                    next.gain[k] = old.gain[k] + (next.gain[k] - old.gain[k]) * ambient;
                    tint[k] = before[k] + (tint[k] - before[k]) * ambient;
                }
                next.bounce = Some(tint);
            }
        }
        self.last = Some((id, now, next));
        next
    }
}

pub(super) fn at_feet(draw: &MeshDraw, origin: [f32; 2]) -> Light {
    let Some(hash) = draw.screen else { return Light::NEUTRAL };
    let Some(pic) = crate::mods::backgrounds::resident(plate(hash)) else { return Light::NEUTRAL };
    let mut sum = 0.;
    let camera = crate::mods::backgrounds::day_camera(plate(hash));
    let lut = camera.and_then(super::daylight::table);
    let mut color = [0.; 3];
    let mut count = 0;
    let mut roof = 0.;
    for &[x, y, rx, ry] in &draw.contacts {
        if let Some((v, rgb)) = sample(&pic, [x + origin[0], y + origin[1], rx, ry], lut) {
            for k in 0..3 {
                color[k] += rgb[k];
            }
            sum += v;
            if hash == PORCH {
                roof += cover(x + origin[0], y + origin[1]);
            }
            count += 1;
        }
    }
    if count == 0 {
        return Light::NEUTRAL;
    }
    let luma = sum / count as f32;
    let mut light = lighting(hash, luma, draw.vlr[0][0]);
    if camera.is_some() {
        // Relocate the shadow thresholds to the displayed exposure too.
        let corrected = match plate(hash) {
            PHONE => Some((65., 151.)),
            STREET => Some((63., 155.)),
            _ => None,
        };
        if let Some((low, high)) = corrected {
            let (old_low, old_high) = if hash == PHONE { (54., 119.) } else { (50., 115.) };
            light = lighting(hash, old_low + (luma - low) * (old_high - old_low) / (high - low), draw.vlr[0][0]);
        }
        let floor = reflected(color.map(|v| v / count as f32), luma);
        light.bounce = Some(floor.map(|v| 1. + 1.55 * (v - 1.)));
        // Estimate the upper hemisphere and side fill from the clean plate.
        let mut upper = [0.; 3];
        let mut energy = 0.;
        for x in [48., 160., 272.] {
            if let Some((y, rgb)) = sample(&pic, [x, 39., 10., 5.], lut) {
                energy += y;
                for k in 0..3 {
                    upper[k] += rgb[k];
                }
            }
        }
        light.sky = reflected(upper, energy);
        if hash == 0x3219_7109_caab_b05f {
            light.direction = [-0.61, 0.12];
        }
        light.opacity = (light.opacity * 1.38 + 0.095 * light.sun).min(0.54);
        daylight_response(&mut light, roof / count as f32, hash);
    }
    light
}

// Rasterize the union once, so overlapping triangles never darken the
// floor twice. A row is one u64, with a two-texel transparent border.
const H: usize = 96;
fn fill(rows: &mut [u64; H], tri: [[f32; 2]; 3]) {
    let [mut a, mut b, mut c] = tri;
    if a[1] > b[1] {
        std::mem::swap(&mut a, &mut b);
    }
    if b[1] > c[1] {
        std::mem::swap(&mut b, &mut c);
    }
    if a[1] > b[1] {
        std::mem::swap(&mut a, &mut b);
    }
    let start = (a[1] - 0.5).ceil() as usize;
    let end = ((c[1] - 0.5).ceil() as usize).min(H);
    if start >= end {
        return;
    }
    for (j, row) in rows[start..end].iter_mut().enumerate() {
        let y = (start + j) as f32 + 0.5;
        let cross = |p: [f32; 2], q: [f32; 2]| p[0] + (y - p[1]) * (q[0] - p[0]) / (q[1] - p[1]).max(1e-6);
        let x = cross(a, c);
        let z = if y < b[1] { cross(a, b) } else { cross(b, c) };
        let lo = x.min(z).floor().clamp(1., 62.) as u32;
        let hi = x.max(z).ceil().clamp(2., 63.) as u32;
        *row |= (1u64 << hi) - (1u64 << lo);
    }
}

pub(super) struct Cast {
    pub origin: [f32; 2],
    pub width: f32,
    pub ray: [f32; 2],
    pub mask: Vec<u16>,
}

pub(super) fn cast(draw: &MeshDraw, light: Light) -> Option<Cast> {
    let [left, top, right, bottom] = draw.bounds;
    let height = bottom - top;
    if light.opacity < 0.012 || draw.contacts.is_empty() || !(8.0..400.).contains(&height) || right - left < 1.0 {
        return None;
    }
    let base = draw.contacts.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
    if (base - bottom).abs() > 0.12 * height {
        return None;
    }
    let width = (right - left) * 1.15;
    let origin = [(left + right - width) * 0.5, base];
    let ray = light.direction.map(|d| d * height);
    let mut rows = [0u64; H];
    for tri in draw.vertices.as_chunks::<3>().0 {
        fill(&mut rows, tri.each_ref().map(|v| [(v.x - origin[0]) * 64. / width, 2. + (bottom - v.y) * 92. / height]));
    }
    // Box penumbra widens with distance from the contact point.
    let mut mask = Vec::with_capacity(64 * H / 2);
    for y in 0..H {
        let r = 1 + y / 32;
        let mut line = [0u8; 64];
        for (x, v) in line.iter_mut().enumerate() {
            let bits = (u64::MAX << x.saturating_sub(r)) & (u64::MAX >> (63 - x).saturating_sub(r));
            let count: u32 =
                rows[y.saturating_sub(r)..(y + r + 1).min(H)].iter().map(|row| (row & bits).count_ones()).sum();
            *v = (255 * count / ((2 * r + 1).pow(2) as u32)) as u8;
        }
        for pair in line.as_chunks::<2>().0 {
            mask.push(u16::from_le_bytes(*pair));
        }
    }
    Some(Cast { origin, width, ray, mask })
}

#[cfg(test)]
pub(crate) fn check_pose_shadow(draw: &MeshDraw) {
    let dark = lighting(CAR, 55., 0.);
    assert!(cast(draw, dark).is_none());
    let sun = lighting(CAR, 162., 0.);
    let c = cast(draw, sun).expect("lit pose must cast");
    assert_eq!(c.mask.len(), 64 * H / 2);
    let coverage = c.mask.iter().flat_map(|w| w.to_le_bytes()).filter(|&v| v > 80).count();
    assert!((200..5700).contains(&coverage));
    let foot = draw.contacts.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
    assert_eq!(c.origin[1], foot);
    assert!(c.ray[0] < 0. && c.ray[1] > 0.);
    assert!(c.mask.contains(&0xffff));
    println!("lit silhouette {coverage}/6144 texels, ray {:?}, no extra cast in shade", c.ray);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn entry_fill_preserves_shadow_and_original_sun() {
        let mut shade = lighting(ENTRY, 30., 0.);
        let mut sun = lighting(COURT, 190., 0.);
        let original = sun.gain;
        daylight_response(&mut sun, 0., COURT);
        assert_eq!(original, sun.gain);
        daylight_response(&mut shade, 0., ENTRY);
        assert_eq!((shade.sun, shade.opacity), (0., 0.));
        assert!(shade.gain[0] > 0.88 && shade.gain[1] > 0.88);
        let mut f = Adaptation::default();
        let t = std::time::Instant::now();
        sun.bounce = Some([1.; 3]);
        shade.bounce = Some([1.; 3]);
        f.apply(Some(COURT), sun, t);
        let transition = f.apply(Some(ENTRY), shade, t + std::time::Duration::from_millis(100));
        assert!(transition.gain[1] > 0.98 && transition.sun < 0.35);
        assert_eq!(f.apply(Some(PORCH), shade, t + std::time::Duration::from_millis(130)).gain, shade.gain);
    }
    #[test]
    fn porch_rejects_bright_tiles() {
        assert_eq!(cover(197., 192.), 1.);
        assert_eq!(cover(123., 181.), 0.);
        let mut bright = lighting(PORCH, 200., 1.);
        daylight_response(&mut bright, cover(197., 192.), PORCH);
        assert!(bright.sun < 0.07 && bright.opacity == 0. && bright.gain[1] < 0.61);
        assert!(bright.gain[2] > bright.gain[0]);
        let Ok(path) = std::env::var("PE2_TEST_PORCH") else { return };
        let pic = crate::mods::read_png(std::path::Path::new(&path), false).unwrap();
        let lut = super::super::daylight::table(crate::mods::camera_id("stage2/201/file7", 1).unwrap()).unwrap();
        for (x, y, covered) in [(197., 192., true), (120., 172., false)] {
            let (luma, _) = sample(&pic, [x, y, 4., 2.], Some(lut)).unwrap();
            let mut l = lighting(PORCH, luma, 1.);
            let before = l.sun;
            daylight_response(&mut l, cover(x, y), PORCH);
            println!("porch ({x},{y}) luma={luma:.1} sun={before:.3}->{:.3} gain={:?}", l.sun, l.gain);
            if covered {
                assert!(l.sun <= 0.061 && l.opacity == 0.);
            } else {
                assert!(l.sun > 0.85 && l.gain[0] > l.gain[2]);
            }
        }
    }
    #[test]
    fn exposure_follows_motion_and_resets_on_cut() {
        let mut filter = Adaptation::default();
        let t = std::time::Instant::now();
        let mut sun = lighting(CAR, 180., 0.);
        sun.bounce = Some([1.; 3]);
        let mut shade = lighting(CAR, 30., 0.);
        shade.bounce = Some([0.9; 3]);
        filter.apply(Some(CAR), sun, t);
        let later = t + std::time::Duration::from_millis(33);
        let mid = filter.apply(Some(CAR), shade, later);
        assert!(mid.sun > 0.5 && mid.sun < 0.9 && mid.opacity < sun.opacity);
        assert_eq!(filter.apply(Some(PORCH), shade, later).sun, 0.);
        assert_eq!(filter.apply(Some(123), Light::NEUTRAL, later).gain, [1.; 3]);
        assert_eq!(filter.apply(Some(PORCH), sun, later).sun, 1.);
    }
    #[test]
    fn car_shadow_and_sun() {
        assert_eq!(plate(CAR_OVERLAY), CAR);
        let shadow = lighting(CAR, 55., 0.);
        let sun = lighting(CAR_OVERLAY, 162., 0.);
        assert!(shadow.gain[1] < sun.gain[1] * 0.55);
        assert_eq!(shadow.opacity, 0.);
        assert!(sun.direction[0] < 0. && sun.direction[1] > 0.);
        let mut prev = 0.;
        for i in 0..256 {
            let v = lighting(CAR, i as f32, 0.).sun;
            assert!(v >= prev && v - prev < 0.02);
            prev = v;
        }
    }
    #[test]
    fn floor_matches_display_and_preserves_night() {
        let pic = Picture { width: 1, height: 1, rgba: vec![140, 110, 80, 255] };
        let read = |stage: &str| {
            sample(&pic, [160., 120., 4., 2.], super::super::daylight::table(crate::mods::camera_id(stage, 0).unwrap()))
                .unwrap()
        };
        let (y, c) = read("stage2/101/file6");
        let (raw, original) = read("stage3/101/file6");
        assert_eq!(original, [140., 110., 80.]);
        assert!(y > raw + 25.);
        let tint = reflected(c, y);
        assert!(tint[0] > 1. && tint[2] < 1.);
        assert_eq!(reflected([0.; 3], 0.), [1.; 3]);
        assert_eq!(Light::NEUTRAL.bounce, None);
    }
    #[test]
    fn silhouette_union_is_idempotent() {
        let mut rows = [0; H];
        let t = [[8., 8.], [56., 8.], [32., 86.]];
        fill(&mut rows, t);
        let original = rows;
        fill(&mut rows, t);
        assert_eq!(rows, original);
        assert_ne!(rows[20], 0);
        assert_eq!(rows[90], 0);
    }
    #[test]
    fn measured_car_positions() {
        let Ok(path) = std::env::var("PE2_TEST_FLOOR") else { return };
        let pic = crate::mods::read_png(std::path::Path::new(&path), false).unwrap();
        for (x, y, in_sun) in [(236., 169., false), (198., 205., true)] {
            let luma = sample(&pic, [x * 320. / 440., y * 240. / 330., 3., 1.5], None).unwrap().0;
            let light = lighting(CAR, luma, 0.);
            println!(
                "floor {x},{y} luma {luma:.1} sun {:.2} gain {:?} opacity {:.2}",
                light.sun, light.gain, light.opacity
            );
            assert!(if in_sun { light.sun > 0.9 } else { light.sun < 0.1 });
        }
        assert!(sample(&pic, [-1., 30., 3., 2.], None).is_none());
    }
}
