//! GPU smoke check for each of the tagged special ability drawing paths.
use super::{DrawState, Gpu, read_card_region, with_gpu};

const COUNT: u32 = 18;
const CELL: u32 = 32;
const BASE: u8 = 64;

/// Draws a small indexed texture and palette, then runs the same FT4 packets
/// the powers emit. This tests the real tag decoder, shaders, and blend passes.
pub fn check() -> Result<(), String> {
    if super::scale() != 8 || super::pc_modern_pe_enabled() == 0 {
        return Err("set PE2_SCALE=8 and PE2_MODERN_PE=1".into());
    }
    super::start();
    with_gpu(|g| {
        g.state = DrawState { area_x2: 319, area_y2: 239, ..Default::default() };
        let mut sheet = Vec::new();
        for y in 0..CELL {
            for x in (0..CELL).step_by(4) {
                let mut word = 0u16;
                for k in 0..4 {
                    let dx = (x + k) as i32 - 16;
                    let dy = y as i32 - 16;
                    let dist = ((dx * dx + dy * dy) as f32).sqrt();
                    let index = (16.0 - dist).clamp(0.0, 15.0) as u16;
                    word |= index << (k * 4);
                }
                sheet.push(word);
            }
        }
        let mut palette = vec![0u16];
        for i in 1..16u16 {
            palette.push(0x8000 | (i * 2) | (i << 5) | ((i / 2) << 10));
        }
        g.load_image(512, 0, 8, 32, sheet.into_iter());
        g.load_image(256, 480, 16, 1, palette.into_iter());
        g.hw.fill(0, 0, 320, 240, u32::from(BASE) * 0x010101);
        for kind in 1..=COUNT {
            draw_effect(g, kind);
        }
        g.hw.flush(&g.vram);
        let scale = super::scale() as u32;
        for kind in 1..=COUNT {
            let (x, y) = effect_pos(kind);
            let pixels = read_card_region(&g.hw.target, (x * scale, y * scale, CELL * scale, CELL * scale))
                .ok_or("GPU effect readback failed")?;
            let mut changed = 0;
            let mut brighter = 0;
            let mut darker = 0;
            for pixel in pixels.as_chunks::<3>().0 {
                changed += usize::from(pixel.iter().any(|&c| c != BASE));
                brighter += usize::from(pixel.iter().any(|&c| c > BASE));
                darker += usize::from(pixel.iter().any(|&c| c < BASE));
            }
            if changed == 0 || (kind == 9 && darker == 0) || (kind != 9 && brighter == 0) {
                return Err(format!("effect {kind}: no expected blend ({changed} altered pixels)"));
            }
            if kind >= 7 && pixels[..3] != [BASE; 3] {
                return Err(format!("effect {kind}: transparent corner changed"));
            }
            eprintln!("pe effects check: kind={kind} changed={changed} brighter={brighter} darker={darker}");
        }
        Ok(())
    })
}

fn effect_pos(kind: u32) -> (u32, u32) {
    (8 + (kind - 1) % 6 * 50, 8 + (kind - 1) / 6 * 70)
}

fn draw_effect(g: &mut Gpu, kind: u32) {
    let (x, y) = effect_pos(kind);
    let xy = |x, y| x | (y << 16);
    let clut = (256 / 16) | (480 << 6);
    let tpage = 8 | (if kind == 9 { 2 } else { 1 } << 5) | 0xF000;
    let code = if kind.is_multiple_of(2) { 0x2E } else { 0x2F };
    let phase = 23 | (2 << 8);
    let words = [
        (code << 24) | 0x808080,
        xy(x, y),
        clut << 16,
        xy(x + CELL, y),
        (tpage << 16) | (CELL - 1),
        xy(x, y + CELL),
        ((0xE200 | kind) << 16) | ((CELL - 1) << 8),
        xy(x + CELL, y + CELL),
        (phase << 16) | ((CELL - 1) << 8) | (CELL - 1),
    ];
    g.polygon(&words);
}
