//! Full-resolution framebuffer captures and vertically cropped backgrounds.
use super::{Gpu, Rect, pcrt_StoreImage, screen_negative, with_gpu};
use crate::mods::{self, Picture};
use std::sync::Arc;

const WIDTH: i32 = 320;
const HEIGHT: i32 = 240;
const STRIP_WIDTH: usize = 16;
const FRAME_PIXELS: usize = (WIDTH * HEIGHT) as usize;

#[derive(Clone, Copy)]
pub(super) struct ScreenCrop {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub source_y: i32,
    pub full_height: i32,
}

impl ScreenCrop {
    fn shifted(framebuffer_y: i32, offset: i32) -> Option<Self> {
        if !(0..VRAM_HEIGHT_LIMIT).contains(&framebuffer_y) || !(-8..=8).contains(&offset) {
            return None;
        }
        if framebuffer_y + HEIGHT > VRAM_HEIGHT_LIMIT {
            return None;
        }
        Some(Self {
            x: 0,
            y: framebuffer_y + offset.max(0),
            width: WIDTH,
            height: HEIGHT - offset.abs(),
            source_y: (-offset).max(0),
            full_height: HEIGHT,
        })
    }

    fn pixels(self, frame: &[u16]) -> &[u16] {
        let start = (self.source_y * self.width) as usize;
        &frame[start..start + (self.width * self.height) as usize]
    }
}
const VRAM_HEIGHT_LIMIT: i32 = super::VRAM_HEIGHT as i32;

/// The most recent explicitly captured strip-layout frame. The workspace is
/// shared with image decoders, so always verify its current content before use.
#[derive(Clone, Copy)]
pub(super) struct StripCapture {
    workspace: usize,
    original: u64,
    negative: u64,
}

fn to_rows(strips: &[u16], rows: &mut [u16]) {
    let width = WIDTH as usize;
    let height = HEIGHT as usize;
    for (column, strip) in strips.chunks_exact(STRIP_WIDTH * height).enumerate() {
        for (row, src) in strip.as_chunks::<STRIP_WIDTH>().0.iter().enumerate() {
            let start = row * width + column * STRIP_WIDTH;
            rows[start..start + STRIP_WIDTH].copy_from_slice(src);
        }
    }
}

fn to_strips(rows: &[u16], strips: &mut [u16]) {
    let width = WIDTH as usize;
    let height = HEIGHT as usize;
    for (column, strip) in strips.chunks_exact_mut(STRIP_WIDTH * height).enumerate() {
        for (row, dest) in strip.as_chunks_mut::<STRIP_WIDTH>().0.iter_mut().enumerate() {
            let start = row * width + column * STRIP_WIDTH;
            dest.copy_from_slice(&rows[start..start + STRIP_WIDTH]);
        }
    }
}

/// One full StoreImage keeps the rendered HD screen. The game receives exactly
/// the same RGB555 values and twenty 16x240 columns as its original calls.
#[unsafe(no_mangle)]
pub extern "C" fn pc_store_screen_strips(framebuffer_y: i32, workspace: *mut u16) {
    let _irq = super::irq::guard();
    let mut rows = vec![0; FRAME_PIXELS];
    let rect = Rect::new(0, framebuffer_y as i16, WIDTH as i16, HEIGHT as i16);
    pcrt_StoreImage(&rect, rows.as_mut_ptr());
    // SAFETY: the C capture task owns the entire 320x240 image workspace.
    let strips = unsafe { std::slice::from_raw_parts_mut(workspace, FRAME_PIXELS) };
    to_strips(&rows, strips);
    let original = mods::screen_hash(WIDTH, HEIGHT, &rows);
    rows.iter_mut().for_each(|px| *px = screen_negative(*px));
    let negative = mods::screen_hash(WIDTH, HEIGHT, &rows);
    with_gpu(|g| g.strip_capture = Some(StripCapture { workspace: workspace as usize, original, negative }));
    crate::camera_trace::event(format_args!("screenfx capture_strips hash={original:016x} scale={}", super::scale()));
}

enum Source {
    Picture { hash: u64, picture: Option<Arc<Picture>>, changed: Vec<(i32, i32, i32, i32)> },
    Kept { hash: u64, negative: bool },
}

/// Called only for a shifted background or a strip-layout upload. Returning
/// zero leaves the original transfers in charge of unknown/unrestored images.
#[unsafe(no_mangle)]
pub extern "C" fn pc_upload_effect_background(frame: *const u16, framebuffer_y: i32, offset: i32, strips: i32) -> i32 {
    if super::scale() == 1 {
        return 0;
    }
    let Some(region) = ScreenCrop::shifted(framebuffer_y, offset) else {
        return 0;
    };
    let _irq = super::irq::guard();
    with_gpu(|g| {
        if g.display.rgb24 {
            return 0;
        }
        let capture = g.strip_capture.filter(|c| strips != 0 && c.workspace == frame as usize);
        if offset == 0 && capture.is_none() {
            return 0;
        }
        // SAFETY: displayUploadBackgroundImage supplies a complete image workspace.
        let frame = unsafe { std::slice::from_raw_parts(frame, FRAME_PIXELS) };
        let mut rows;
        let full = if strips != 0 {
            rows = vec![0; FRAME_PIXELS];
            to_rows(frame, &mut rows);
            &rows[..]
        } else {
            frame
        };
        let full_hash = mods::screen_hash(WIDTH, HEIGHT, full);
        let captured = capture.and_then(|c| {
            (full_hash == c.original || full_hash == c.negative)
                .then_some(Source::Kept { hash: c.original, negative: full_hash == c.negative })
        });
        if capture.is_some() && captured.is_none() {
            g.strip_capture = None;
        }
        let source = captured.or_else(|| {
            if offset == 0 {
                return None;
            }
            shifted_source(g, framebuffer_y, full_hash, full)
        });
        let Some(source) = source else {
            return 0;
        };
        if let Source::Kept { hash, .. } = source
            && !g.hw.has_kept_screen(hash, WIDTH, HEIGHT)
        {
            return 0;
        }
        let cropped = region.pixels(full);
        let ScreenCrop { x, y, width: w, height: h, source_y, .. } = region;
        g.pre(x, y, w, h);
        g.vram.write_rect(x, y, w, h, cropped);
        g.post(x, y, w, h);
        let (shown, kind) = match source {
            Source::Picture { hash, picture, changed } => {
                let ok = if let Some(picture) = picture {
                    g.hw.upload_picture_cropped(&g.vram, region, hash, &picture, cropped)
                } else {
                    g.hw.load_cached_cropped(&g.vram, region, cropped, hash)
                };
                if ok {
                    mods::note_screen_hash(full_hash);
                    for (tx, ty, tw, th) in changed {
                        let top = ty.max(source_y);
                        let bottom = (ty + th).min(source_y + h);
                        if bottom <= top {
                            continue;
                        }
                        let tile: Vec<u16> = (top..bottom)
                            .flat_map(|row| full[(row * w + tx) as usize..(row * w + tx + tw) as usize].iter().copied())
                            .collect();
                        g.hw.upload_rect(&g.vram, x + tx, y + top - source_y, tw, bottom - top, &tile);
                    }
                }
                (ok, "background")
            }
            Source::Kept { hash, negative } => {
                let ok = g.hw.load_kept_cropped(&g.vram, region, cropped, hash, negative);
                (ok, if negative { "negative" } else { "capture" })
            }
        };
        if !shown {
            return 0;
        }
        // The replacement owns this draw-buffer region, as a normal static load does.
        g.screen_columns = None;
        if g.movie_columns.is_some_and(|c| x < c.x + c.width && c.x < x + w && y < c.y + c.height && c.y < y + h) {
            g.movie_columns = None;
            g.staged_movie = None;
        }
        g.awaiting.retain(|a| {
            let (ax, ay, aw, ah) = a.rect;
            !(x < ax + aw && ax < x + w && y < ay + ah && ay < y + h)
        });
        if strips == 0 {
            g.note_backdrop(w, h, || cropped.to_vec());
        }
        crate::camera_trace::event(format_args!(
            "screenfx {kind} offset={offset} strips={strips} hd=true {}x{} source_y={source_y} hash={full_hash:016x}",
            w * super::scale(),
            h * super::scale()
        ));
        1
    })
}

fn shifted_source(g: &Gpu, framebuffer_y: i32, hash: u64, full: &[u16]) -> Option<Source> {
    if let Some(picture) = picture_source(g, hash) {
        return Some(Source::Picture { hash, picture, changed: Vec::new() });
    }
    if g.hw.has_kept_screen(hash, WIDTH, HEIGHT) {
        return Some(Source::Kept { hash, negative: false });
    }
    if let Some((original, _)) = g
        .read_back
        .iter()
        .rev()
        .find(|(original, old)| g.hw.has_kept_screen(*original, WIDTH, HEIGHT) && super::is_negative_of(old, full))
    {
        return Some(Source::Kept { hash: *original, negative: true });
    }
    // Preserve the same small, native redraws the normal whole-frame loader does.
    let last = g.shown.iter().find(|s| s.rect == (0, framebuffer_y, WIDTH, HEIGHT))?;
    let picture = picture_source(g, last.hash)?;
    Some(Source::Picture { hash: last.hash, picture, changed: last.changed(full)? })
}

/// A picture already on the GPU can be cropped even if its CPU cache entry was evicted.
fn picture_source(g: &Gpu, hash: u64) -> Option<Option<Arc<Picture>>> {
    if g.hw.has_screen_picture(hash, WIDTH, HEIGHT) { Some(None) } else { mods::background(hash).map(Some) }
}

/// The test uses these same transfer functions with a synthetic picture.
/// It verifies every RGB pixel of the actual GPU target, including detail
/// between native texels, with both buffer offsets and a negative strip capture.
fn check_rgb(g: &mut Gpu, crop: ScreenCrop, picture: &Picture, negative: bool) -> Result<(), String> {
    let scale = super::scale() as u32;
    let w = crop.width as u32 * scale;
    let h = crop.height as u32 * scale;
    let source_y = crop.source_y as u32 * scale;
    g.hw.flush(&g.vram);
    let got = super::read_card_region(&g.hw.target, (crop.x as u32 * scale, crop.y as u32 * scale, w, h))
        .ok_or("GPU readback failed")?;
    for (i, actual) in got.as_chunks::<3>().0.iter().enumerate() {
        let i = i + (source_y * w) as usize;
        let expected = &picture.rgba[i * 4..i * 4 + 3];
        let gray = if negative {
            Some(
                (31 - ((3 * u16::from(expected[0]) / 8 + 4 * u16::from(expected[1]) / 8 + u16::from(expected[2]) / 8)
                    / 8)) as u8
                    * 8,
            )
        } else {
            None
        };
        let matches = gray.map_or_else(|| actual == expected, |v| *actual == [v; 3]);
        if !matches {
            return Err(format!("HD pixel {i}: expected {expected:?} negative={gray:?}, got {actual:?}"));
        }
    }
    eprintln!(
        "screenfx check: {}x{} source_y={} negative={negative} verified {} RGB pixels",
        w,
        h,
        crop.source_y,
        w * h
    );
    Ok(())
}

pub fn check() -> Result<(), String> {
    if super::scale() != 8 {
        return Err("set PE2_SCALE=8 for the screen effects check".into());
    }
    super::start();
    let (w, h) = ((WIDTH * 8) as u32, (HEIGHT * 8) as u32);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            rgba.extend_from_slice(&[
                (((x + y / 11 + x / 128) % 16) * 16) as u8,
                (((y + x / 13 + y / 19) % 16) * 16) as u8,
                8,
                255,
            ]);
        }
    }
    let pic = Picture { width: w, height: h, rgba };
    let native: Vec<u16> = pic
        .rgba
        .chunks_exact(w as usize * 4)
        .step_by(8)
        .flat_map(|row| {
            row.as_chunks::<4>()
                .0
                .iter()
                .step_by(8)
                .map(|px| u16::from(px[0] >> 3) | (u16::from(px[1] >> 3) << 5) | (u16::from(px[2] >> 3) << 10))
        })
        .collect();
    let hash = mods::screen_hash(WIDTH, HEIGHT, &native);
    // Exercise a cold mod upload too, when the check's isolated synthetic mod is present.
    if mods::has_background(hash) {
        mods::background_wait(hash, std::time::Duration::from_secs(5)).ok_or("test background not loaded")?;
        if pc_upload_effect_background(native.as_ptr(), 272, 8, 0) != 1 {
            return Err("uncached mod background crop failed".into());
        }
        with_gpu(|g| check_rgb(g, ScreenCrop::shifted(272, 8).unwrap(), &pic, false))?;
    }
    with_gpu(|g| {
        g.vram.write_rect(0, 0, WIDTH, HEIGHT, &native);
        g.hw.upload_picture(&g.vram, 0, 0, WIDTH, HEIGHT, hash, &pic);
        g.hw.flush(&g.vram);
    });
    for offset in [-8, -1, 1, 8] {
        let crop = ScreenCrop::shifted(272, offset).unwrap();
        if pc_upload_effect_background(native.as_ptr(), 272, offset, 0) != 1 {
            return Err(format!("cropped background upload failed for offset {offset}"));
        }
        with_gpu(|g| {
            let mut actual = vec![0; (crop.width * crop.height) as usize];
            g.vram.read_rect(crop.x, crop.y, crop.width, crop.height, &mut actual);
            if actual != crop.pixels(&native) {
                return Err("native background crop differs".into());
            }
            check_rgb(g, crop, &pic, false)
        })?;
    }
    let mut strips = vec![0; FRAME_PIXELS];
    pc_store_screen_strips(0, strips.as_mut_ptr());
    let mut rows = vec![0; FRAME_PIXELS];
    to_rows(&strips, &mut rows);
    if rows != native {
        return Err("strip capture changed the native pixels".into());
    }
    if pc_upload_effect_background(strips.as_ptr(), 272, 0, 1) != 1 {
        return Err("unfiltered strip capture could not be restored".into());
    }
    with_gpu(|g| check_rgb(g, ScreenCrop::shifted(272, 0).unwrap(), &pic, false))?;
    strips.iter_mut().for_each(|px| *px = screen_negative(*px));
    to_rows(&strips, &mut rows);
    for offset in [0, -8, -1, 1, 8] {
        if pc_upload_effect_background(strips.as_ptr(), 272, offset, 1) != 1 {
            return Err(format!("negative strip upload failed for offset {offset}"));
        }
        let crop = ScreenCrop::shifted(272, offset).unwrap();
        with_gpu(|g| {
            let mut actual = vec![0; (crop.width * crop.height) as usize];
            g.vram.read_rect(crop.x, crop.y, crop.width, crop.height, &mut actual);
            if actual != crop.pixels(&rows) {
                return Err("native negative crop differs".into());
            }
            check_rgb(g, crop, &pic, true)
        })?;
    }
    strips[0] ^= 1;
    if pc_upload_effect_background(strips.as_ptr(), 272, 0, 1) != 0 {
        return Err("reused strip workspace was incorrectly treated as a frozen image".into());
    }
    eprintln!("screenfx check: native strip layout and invalidation verified");
    Ok(())
}
