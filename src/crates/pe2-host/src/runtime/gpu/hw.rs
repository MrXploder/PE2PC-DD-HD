//! The renderer, on the graphics card: the VRAM drawn with wgpu into a
//! texture `scale` times its size, which holds the whole VRAM as the
//! console would (everything the game draws, loads, fills and copies).
//!
//! Operations are recorded in order (draws as vertices, uploads as data,
//! copies) and run on the card at each `flush`. Textures and CLUTs are
//! sampled, in the shader, from a copy of the CPU's VRAM (vram.rs: what the
//! game sent from the CPU): it is sent again before a primitive samples an
//! area the CPU's VRAM changed since the last copy, and before the CPU's
//! VRAM changes an area that recorded primitives sample, so each primitive
//! sees the VRAM as it was when the game drew it.
//!
//! What only the card drew is tracked by 16x16 tiles: `stale`, where the
//! CPU's VRAM lacks it, and `hires`, where the card has it finer than the
//! CPU's VRAM can. The CPU's VRAM gets the card's pixels back (`sync`, one
//! console pixel per `scale` x `scale` block) when the game reads an area
//! (StoreImage) or uses one as a 4 or 8-bit texture or as a palette;
//! 15-bit textures in `hires` areas are sampled from the card itself, at
//! its resolution (a copy of the area in the scratch texture, as it was
//! when the primitive was drawn). The mask bit is kept in the alpha
//! channel.
//!
//! With frame interpolation, everything run for a frame is also kept, so
//! the frame can be drawn again with its model vertices moved (interp.rs):
//! the operations, and the native VRAM sent before each flush, so that the
//! drawing again samples textures as each part of the frame did (the game
//! may load other glyphs into the same place between two lines of text).
//!
//! The game never tests the mask bit when drawing (it only sets it): the
//! card sets it, and does not test it.

use std::sync::atomic::{AtomicU64, Ordering};

use super::ground;
use super::interp;
use super::textures;
use super::vram::{DrawState, Shading, VRAM_HEIGHT, VRAM_WIDTH, Vertex as NativeVertex, Vram};
use crate::gfx::Gfx;

/// The key a screen image read back is kept by among the pictures: not
/// its hash, which a mod's picture of the same image is known by (the game
/// reads back screens that are a background as it is).
fn kept_key(hash: u64) -> u64 {
    hash.rotate_left(17) ^ 0x6B65_7074_5F73_6372
}

/// PE2_TRACE=cpu: flushes, and native VRAM halfwords sent to the card.
pub static FLUSHES: AtomicU64 = AtomicU64::new(0);
pub static VRAM_SENT: AtomicU64 = AtomicU64::new(0);
/// PE2_TRACE=cpu: console pixels read back from the card.
pub static SYNCED: AtomicU64 = AtomicU64::new(0);
/// PE2_TRACE=cpu: draw calls, render passes and vertices sent.
pub static DRAWS: AtomicU64 = AtomicU64::new(0);
pub static PASSES: AtomicU64 = AtomicU64::new(0);
pub static VERTICES: AtomicU64 = AtomicU64::new(0);

const SHADER: &str = r#"
struct Uniforms { size: vec2<f32>, scale: f32, _pad: f32 };
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var vram: texture_2d<u32>;
@group(0) @binding(2) var<storage, read> uploads: array<u32>;
@group(0) @binding(3) var scratch: texture_2d<f32>;
// Mods' textures (atlas.rs): the layers they are packed in, and per
// texture its place (x | y << 16), size (w | h << 16), layer, and the
// texels it replaces (w | h << 16).
@group(1) @binding(0) var atlas: texture_2d_array<f32>;
@group(1) @binding(1) var<storage, read> atlas_table: array<vec4<u32>>;
// Pages primitives draw: per page column, the texture replacing its sheet
// (table index + 1, 0: none), then the VRAM row the sheet's top is at.
@group(1) @binding(2) var<storage, read> atlas_pages: array<vec4<u32>>;
// Indexed replacements' values (a table entry's layer with bit 31 set):
// palette indices, read as stored and looked up in the primitive's CLUT.
@group(1) @binding(3) var atlas_indices: texture_2d_array<u32>;

struct In {
    @location(0) pos: vec2<f32>,
    @location(1) color: u32,
    @location(2) uv: vec2<f32>,
    @location(3) mode: u32,
    @location(4) clut: u32,
    @location(5) window: u32,
    @location(6) w: f32,
    @location(7) limits: u32,
    @location(8) repl: u32,
};
struct Out {
    @builtin(position) pos: vec4<f32>,
    // Perspective-correct with the vertices' depths in w; with w = 1 (no
    // depths), plain linear interpolation as on the console.
    @location(0) color: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) mode: u32,
    @location(3) @interpolate(flat) clut: u32,
    @location(4) @interpolate(flat) window: u32,
    @location(5) @interpolate(flat) limits: u32,
    @location(6) @interpolate(flat) repl: u32,
    @location(7) normal: vec3<f32>,
    @location(8) tangent: vec4<f32>,
    @location(9) profile: vec2<f32>,
};

@vertex
fn vs(i: In) -> Out {
    return project(i, 0.0);
}

@vertex
fn vs_depth(i: In) -> Out {
    return project(i, 1.0);
}

fn project(i: In, z: f32) -> Out {
    var o: Out;
    // Pixel (x, y) is covered when its integer position is inside, as in
    // the console's GPU: shift by half a pixel to the card's centres.
    let p = (i.pos + vec2<f32>(0.5, 0.5)) / u.size * 2.0 - 1.0;
    let w = select(1.0, i.w, i.w > 0.0);
    o.pos = vec4<f32>(p.x * w, -p.y * w, z, w);
    o.color = vec3<f32>(f32(i.color & 0xFFu), f32((i.color >> 8u) & 0xFFu), f32((i.color >> 16u) & 0xFFu));
    o.profile = vec2<f32>(f32((i.color >> 24u) & 15u) / 15.0, f32(i.color >> 28u) / 25.0);
    o.uv = i.uv;
    o.mode = i.mode;
    o.clut = i.clut;
    o.window = i.window;
    o.limits = i.limits;
    o.repl = i.repl;
    let lit = ((i.mode >> 26u) & 3u) == 3u && ((i.mode >> 28u) & 1u) != 0u;
    let tsign = select(1.0, -1.0, ((i.limits >> 30u) & 1u) != 0u);
    o.normal = select(vec3<f32>(0.0), unpack_unit(i.window), lit);
    o.tangent = select(vec4<f32>(0.0), vec4<f32>(unpack_unit(i.limits), tsign), lit);
    return o;
}

fn unpack_unit(p: u32) -> vec3<f32> {
    let q = vec3<i32>(i32(p << 22u) >> 22u, i32(p << 12u) >> 22u, i32(p << 2u) >> 22u);
    return vec3<f32>(q) / 511.0;
}

fn vram_at(x: u32, y: u32) -> u32 {
    return textureLoad(vram, vec2<u32>(x & 1023u, y & 511u), 0).r;
}

// Procedural special ability effects. The game supplies the projected quad,
// animation phase and ordering-table depth; the shader supplies the detail.
fn fx_hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}
fn fx_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(mix(fx_hash(i), fx_hash(i + vec2<f32>(1.0, 0.0)), s.x),
        mix(fx_hash(i + vec2<f32>(0.0, 1.0)), fx_hash(i + vec2<f32>(1.0, 1.0)), s.x), s.y);
}
fn fx_halo(d: f32, width: f32) -> f32 {
    return exp(-abs(d) / width);
}
fn fx_fire_color(v: f32) -> vec3<f32> {
    let heat = clamp(v, 0.0, 1.0);
    let red = vec3<f32>(1.0, 0.13, 0.015);
    let gold = vec3<f32>(1.0, 0.64, 0.14);
    let white = vec3<f32>(1.0, 0.95, 0.76);
    return mix(mix(red, gold, smoothstep(0.15, 0.55, heat)), white, smoothstep(0.58, 1.0, heat));
}
fn modern_pe_color(o: Out) -> vec3<f32> {
    let kind = o.repl & 255u;
    let phase = (o.repl >> 8u) & 65535u;
    let t = f32(phase & 255u) * 0.14;
    let variant = f32(phase >> 8u);
    let p = o.uv * 2.0 - 1.0;
    let r = length(p);
    if (kind == 1u || kind == 2u) {
        // Turbulent incandescent body, a soft peripheral glow and fine sparks.
        let flow = p * 3.6 + vec2<f32>(t * 0.28, -t * 0.64);
        let noise = fx_noise(flow) * 0.58 + fx_noise(flow * 2.2 + 3.7) * 0.27
            + fx_noise(flow * 5.3 - 7.4) * 0.15;
        let edge = r + 0.48 * (noise - 0.4);
        let body = (1.0 - smoothstep(0.32, 0.83, edge)) * (0.35 + 0.83 * noise);
        let core = 1.0 - smoothstep(0.06, 0.43, r + 0.18 * (noise - 0.5));
        let halo = fx_halo(r, 0.34) * (1.0 - smoothstep(0.72, 0.99, r));
        let spark_uv = p * 8.0 + vec2<f32>(0.0, t * 0.7);
        let spark_cell = floor(spark_uv);
        let spark = (1.0 - smoothstep(0.025, 0.15, length(fract(spark_uv) - 0.5)))
            * smoothstep(0.77, 0.96, fx_hash(spark_cell)) * (1.0 - smoothstep(0.62, 0.95, r));
        let strength = select(1.0, max(0.16, 0.73 - variant * 0.042), kind == 2u);
        return (fx_fire_color(body + core * 0.5) * body * 0.72
            + vec3<f32>(1.0, 0.88, 0.57) * core * 0.55
            + vec3<f32>(1.0, 0.19, 0.025) * halo * 0.7
            + vec3<f32>(1.0, 0.68, 0.21) * spark) * strength;
    }
    if (kind == 3u) {
        // The jet's two rings already follow the projectile in world space.
        let flow = vec2<f32>(o.uv.x * 4.0 + variant * 0.7, o.uv.y * 6.0 - t * 1.4);
        let n = fx_noise(flow) * 0.65 + fx_noise(flow * 2.4) * 0.35;
        let filament = pow(max(0.0, n), 3.0);
        let mask = smoothstep(0.0, 0.12, o.uv.y) * (1.0 - smoothstep(0.58, 1.0, o.uv.y));
        return fx_fire_color(n) * filament * mask * 0.78;
    }
    if (kind == 4u) {
        // Fine, branching blue-white arcs riding the expanding band.
        let x = o.uv.x + variant * 0.13;
        let y = o.uv.y;
        let jag = 0.47 + (fx_noise(vec2<f32>(x * 8.0, t * 1.7)) - 0.5) * 0.53
            + (fx_noise(vec2<f32>(x * 28.0, t * 3.0 + 2.0)) - 0.5) * 0.15;
        let branch = jag + 0.17 * sin(x * 17.0 + t * 1.6);
        let d = y - jag;
        let core = fx_halo(d, 0.014);
        let gl = fx_halo(d, 0.075);
        let secondary = fx_halo(y - branch, 0.016) * (0.3 + 0.7 * sin(x * 15.0 + t) * sin(x * 15.0 + t));
        let envelope = smoothstep(0.0, 0.13, y) * (1.0 - smoothstep(0.82, 1.0, y));
        return (vec3<f32>(0.05, 0.29, 1.0) * gl * 0.36 + vec3<f32>(0.38, 0.83, 1.0) * secondary * 0.54
            + vec3<f32>(0.83, 0.96, 1.0) * core * 0.82) * envelope * clamp(o.color.r / 128.0, 0.0, 1.5);
    }
    if (kind == 5u) {
        // Small yellow-white motes, close to the original luminous particles.
        let core = exp(-r * r / 0.035);
        let halo = exp(-r * r / 0.17) * (1.0 - smoothstep(0.60, 0.92, r));
        return vec3<f32>(1.0, 0.85, 0.32) * halo * 0.34
            + vec3<f32>(1.0, 0.98, 0.82) * core * 0.45;
    }
    // A soft, narrow golden filament connecting each mote to Aya.
    let line = p.y + sin(p.x * 8.0 + t) * 0.045;
    let fade = 1.0 - smoothstep(0.35, 1.0, abs(p.x));
    return (vec3<f32>(1.0, 0.76, 0.22) * fx_halo(line, 0.15) * 0.13
        + vec3<f32>(1.0, 0.94, 0.64) * fx_halo(line, 0.035) * 0.31) * fade;
}

// A continuous sample of an original effect's palette and animated cell.
// Keep both PSX semi-transparency passes and make transparent edges gradual
// in the blended pass. No neighbouring sprite cells can bleed into this one.
fn fx_original_sample(o: Out) -> vec4<f32> {
    let lo = limits_lo(o.limits);
    let hi = limits_hi(o.limits);
    let uv = vec2<f32>(lo) + clamp(o.uv, vec2<f32>(0.0), vec2<f32>(1.0)) * vec2<f32>(hi - lo + vec2<i32>(1));
    let point = uv - vec2<f32>(0.5);
    let origin = vec2<i32>(floor(point));
    let f = fract(point);
    let pass_ = (o.mode >> 24u) & 3u;
    var sum = vec3<f32>(0.0);
    var coverage = 0.0;
    var mask = 0u;
    for (var k = 0u; k < 4u; k++) {
        let delta = vec2<i32>(i32(k & 1u), i32(k >> 1u));
        let at = clamp(origin + delta, lo, hi);
        let weight = select(1.0 - f.x, f.x, delta.x == 1) * select(1.0 - f.y, f.y, delta.y == 1);
        let word = texel(o.mode, o.clut, o.window, at.x, at.y);
        let bit = (word >> 15u) & 1u;
        if (word != 0u && !((pass_ == 1u && bit == 1u) || (pass_ == 2u && bit == 0u))) {
            sum += texel_rgb(word) * weight / 255.0;
            coverage += weight;
            mask = mask | bit;
        }
    }
    if (coverage < 0.001 || (pass_ != 2u && coverage < 0.5)) { discard; }
    if (pass_ != 2u) { sum /= coverage; }
    if (((o.mode >> 23u) & 1u) == 0u) { sum *= o.color / 128.0; }
    return vec4<f32>(sum, f32(mask | ((o.mode >> 30u) & 1u)));
}

// For the remaining nine powers the original colour, silhouette, fade and
// animation stay the foundation. Add fine procedural variation within them.
fn modern_textured_pe(o: Out) -> vec4<f32> {
    let source = fx_original_sample(o);
    let kind = o.repl & 255u;
    let phase = (o.repl >> 8u) & 65535u;
    let t = f32(phase & 255u) * 0.11;
    let variant = f32(phase >> 8u);
    let uv = o.uv;
    let p = uv * 2.0 - 1.0;
    let r = length(p);
    var detail = 1.0;
    if (kind == 7u || kind == 8u) {
        // Combustion's flame cells and Inferno's rising fan bands: turbulent
        // filaments, drawn only inside the original fire.
        let flow = uv * vec2<f32>(5.0, 9.0) + vec2<f32>(variant * 0.12, t * 1.25);
        let eddies = fx_noise(flow) * 0.7 + fx_noise(flow * 2.3 + 4.2) * 0.3;
        let filaments = pow(0.5 + 0.5 * sin((uv.x + eddies * 0.17) * 36.0 + t), 4.0);
        detail = 0.87 + eddies * 0.24 + filaments * 0.12;
    } else if (kind == 9u) {
        // Necrosis retains its independent bright and subtractive mist layers.
        let flow = p * 3.1 + vec2<f32>(t * 0.21, -t * 0.17);
        let density = fx_noise(flow) * 0.65 + fx_noise(flow * 2.4 + 7.1) * 0.35;
        detail = 0.83 + density * 0.36;
    } else if (kind == 10u || kind == 11u) {
        // Apobiosis' shards and connecting streaks gain a fine inner streak.
        let ridge = fx_halo(p.y + sin(p.x * 8.0 + t) * 0.13, 0.09);
        let mote = fx_halo(r, 0.28);
        detail = 0.95 + 0.20 * select(ridge, mote, kind == 10u);
    } else if (kind == 12u || kind == 13u || kind == 14u || kind == 18u) {
        // Metabolism, Healing, Lifedrain and Energy Shot particles remain
        // small. Their palettes and lifetime supply the original colour/fade.
        let core = exp(-r * r / 0.12);
        let pulse = 0.5 + 0.5 * sin(t * 2.1 + p.x * 3.0 + p.y * 2.0);
        detail = 0.91 + 0.17 * core + 0.08 * pulse;
    } else if (kind == 15u || kind == 17u) {
        // Energy Shot and Energy Ball's expanding bands retain their separate
        // magenta/green vertex colours. Thin moving filaments refine the cells.
        let x = uv.x + variant * 0.11;
        let center = 0.5 + 0.22 * sin(x * 15.0 - t) + 0.08 * sin(x * 45.0 + t * 2.0);
        let filament = fx_halo(uv.y - center, 0.045);
        detail = 0.91 + 0.24 * filament;
    } else if (kind == 16u) {
        // Energy Ball: a softly churning interior, within its original sphere.
        let noise = fx_noise(p * 5.0 + vec2<f32>(t * 0.4, -t * 0.7));
        let core = exp(-r * r / 0.27);
        detail = 0.91 + 0.17 * noise + 0.10 * core;
    }
    return vec4<f32>(clamp(source.rgb * detail, vec3<f32>(0.0), vec3<f32>(1.0)), source.a);
}

fn atlas_bilinear(entry: u32, uv: vec2<f32>) -> vec4<f32> {
    let d = atlas_table[entry - 1u];
    let origin = vec2<i32>(i32(d.x & 0xFFFFu), i32(d.x >> 16u));
    let size = vec2<i32>(i32(max(d.y & 0xFFFFu, 1u)), i32(max(d.y >> 16u, 1u)));
    let layer = i32(d.z & 0x3FFFFFFFu);
    let p = fract(uv) * vec2<f32>(size) - vec2<f32>(0.5);
    let at0 = vec2<i32>(floor(p));
    let f = p - floor(p);
    let hi = size - vec2<i32>(1);
    let t00 = textureLoad(atlas, origin + clamp(at0, vec2<i32>(0), hi), layer, 0);
    let t10 = textureLoad(atlas, origin + clamp(at0 + vec2<i32>(1, 0), vec2<i32>(0), hi), layer, 0);
    let t01 = textureLoad(atlas, origin + clamp(at0 + vec2<i32>(0, 1), vec2<i32>(0), hi), layer, 0);
    let t11 = textureLoad(atlas, origin + clamp(at0 + vec2<i32>(1, 1), vec2<i32>(0), hi), layer, 0);
    return mix(mix(t00, t10, f.x), mix(t01, t11, f.x), f.y);
}

fn param(p: u32, k: u32) -> f32 {
    return bitcast<f32>(uploads[p + k]);
}

fn param3(p: u32, k: u32) -> vec3<f32> {
    return vec3<f32>(param(p, k), param(p, k + 1u), param(p, k + 2u));
}

fn mesh_light(o: Out, albedo: vec3<f32>) -> vec3<f32> {
    var n = normalize(o.normal);
    let normal_map = o.repl >> 16u;
    let t = o.tangent.xyz - n * dot(n, o.tangent.xyz);
    if (normal_map != 0u && dot(t, t) > 1e-12) {
        let tn = normalize(t);
        let b = cross(n, tn) * o.tangent.w;
        var m = atlas_bilinear(normal_map, o.uv).xyz * 2.0 - 1.0;
        m = vec3<f32>(m.xy * param(o.clut, 21u), m.z);
        n = normalize(tn * m.x + b * m.y + n * m.z);
    }
    let p = o.clut;
    let materials = u32(param(p, 22u));
    var kind = vec2<f32>(0.0);
    if (materials != 0u) {
        kind = atlas_bilinear(materials, o.uv).rg;
    }
    let skin = kind.x;
    let hair = kind.y;
    // Wrap the diffuse response slightly around the terminator. Fill comes
    // from the active lights, so black fades and unlit scenes stay black.
    let l0 = param3(p, 0u);
    let l1 = param3(p, 3u);
    let l2 = param3(p, 6u);
    let strength = vec3<f32>(length(l0), length(l1), length(l2));
    let ndotl = vec3<f32>(dot(l0, n), dot(l1, n), dot(l2, n));
    let shading = param(p, 23u);
    let modern = materials != 0u && shading > 0.5;
    let scene = modern && shading > 1.5;
    let influence = select(0.0, 1.0 - o.color.b / 255.0, scene);
    let leg = influence * skin * o.color.g / 255.0;
    var i = 0.055 * strength + 0.945 * max((ndotl + 0.15 * strength) / 1.15, vec3<f32>(0.0));
    let edge = max(vec3<f32>(1.0) - abs(ndotl) / max(0.45 * strength, vec3<f32>(1e-4)), vec3<f32>(0.0));
    var scatter = skin * edge * edge * strength;
    if (modern) {
        // Smooth positive cosine plus a diffuse bounce estimate from each
        // active light. Preserve light colour, magnitude and black fades.
        let cosine = ndotl / max(strength, vec3<f32>(1e-5));
        let width = 0.16 + 0.12 * skin;
        let diffuse = 0.5 * (cosine + sqrt(cosine * cosine + vec3<f32>(width * width)));
        let bounce = 0.085 + 0.055 * skin - 0.037 * leg;
        i = strength * (bounce + (1.0 - bounce) * diffuse / (0.5 + 0.5 * sqrt(1.0 + width * width)));
        // Keep the warm terminator subtle in scenes with a strong red key.
        scatter = 0.32 * skin * strength * (1.0 - smoothstep(vec3<f32>(0.0), vec3<f32>(0.48), abs(cosine)));
    }
    let c = param3(p, 18u) + vec3<f32>(
        dot(param3(p, 9u), i + 0.12 * scatter),
        dot(param3(p, 12u), i + 0.035 * scatter),
        dot(param3(p, 15u), i + 0.01 * scatter)
    );

    // Roll off highlights after modulation, using one gain for all channels
    // to keep the colour of bright skin and hair instead of clipping to white.
    let light = max(c, vec3<f32>(0.0));
    let neutral = dot(light, vec3<f32>(0.2126, 0.7152, 0.0722));
    var rgb = albedo * mix(light, vec3<f32>(neutral), 0.12) * vec3<f32>(0.98, 1.0, 1.035);
    if (modern) {
        // Compress excessive skin contrast without changing the base texture.
        let gain = 1.0 / (1.0 + (0.42 - 0.09 * leg) * max(neutral - 1.0, 0.0));
        let soft = mix(light, vec3<f32>(neutral), 0.42) * gain;
        rgb = mix(rgb, albedo * soft, skin);
    }
    if (modern || skin + hair > 0.0) {
        let view = vec3<f32>(0.0, 0.0, -1.0);
        let facing = clamp(dot(n, view), 0.0, 1.0);
        let weights = vec3<f32>(0.2126, 0.7152, 0.0722);
        let key = l0 * dot(vec3<f32>(param(p, 9u), param(p, 12u), param(p, 15u)), weights)
                + l1 * dot(vec3<f32>(param(p, 10u), param(p, 13u), param(p, 16u)), weights)
                + l2 * dot(vec3<f32>(param(p, 11u), param(p, 14u), param(p, 17u)), weights);
        let key_len = length(key);
        let h = view + key / max(key_len, 0.0001);
        let halfway = h / max(length(h), 0.0001);
        let spec = clamp(dot(n, halfway), 0.0, 1.0);
        var gloss = 0.0;
        if (modern) {
            // Perceptual roughness drives the width of a bounded Blinn lobe.
            // Unclassified surfaces get a broad, weak matte reflection.
            let day = shading > 3.5 && influence > 0.5;
            let roughness = select(mix(mix(0.88, 0.58, skin), 0.43, hair),
                mix(clamp(o.profile.x, 0.32, 0.95), 0.36, hair), day);
            let a = roughness * roughness;
            let exponent = 2.0 / (a * a) - 2.0;
            let reflectance = select(mix(mix(0.012, 0.033, skin), 0.17, hair),
                mix(0.025 + 0.18 * (1.0-roughness), 0.24, hair), day);
            let lit_side = smoothstep(0.0, 0.25, dot(n, key) / max(key_len, 0.0001));
            gloss = reflectance * pow(spec, exponent) * lit_side;
        } else {
            gloss = hair * 0.28 * pow(spec, 18.0) + skin * 0.05 * pow(spec, 16.0);
        }
        rgb += vec3<f32>(1.0, 0.97, 0.92) * gloss * min(min(neutral, 1.0), key_len) * smoothstep(0.0, 0.3, facing);
    }
    if (scene) {
        // Two hemispheres in view space (positive Y down). The light
        // budget comes from the live colour matrix, so fades remain black.
        let amount = param(p, 27u) * influence;
        let down = smoothstep(-0.8, 0.8, n.y);
        let ground = param3(p, 24u);
        let sky = vec3<f32>(0.63, 0.84, 1.23);
        let tint = mix(sky, ground, down);
        let budget = clamp(dot(strength, param3(p, 12u)) * 0.45 + param(p, 19u), 0.0, 1.0);
        let indirect = albedo * tint * budget * (0.44 - 0.18 * down);
        let rim = pow(1.0 - clamp(-n.z, 0.0, 1.0), 3.0) * (1.0 - down);
        let occlusion = o.color.r / 255.0;
        let shaded = (rgb * 0.72 + indirect + sky * rim * budget * 0.115) * (1.0 - 0.52 * occlusion);
        // Shared exposure changes at the edge of a cast shadow. Retain
        // the existing hand/waist material response and avoid a bright seam.
        rgb = mix(rgb, shaded, amount) * param3(p, 28u);
        if (shading > 2.5 && amount > 0.0) {
            // Grazing surfaces and creases receive less direct light. Keep
            // the fine grain anchored in UV space through camera movement.
            let facing = clamp(-n.z, 0.0, 1.0);
            let side = 1.0 - smoothstep(0.05, 0.92, facing);
            let form = 1.0 - side * (0.075 + 0.17 * leg) - 0.23 * occlusion;
            let reflected = albedo * (ground - vec3<f32>(1.0)) * budget * (0.10 + 0.22 * down);
            let body = max(rgb * form + reflected, vec3<f32>(0.0));
            let y = dot(body, vec3<f32>(0.213, 0.715, 0.072));
            let cell = floor(o.uv * 768.0);
            let noise = fract(52.982 * fract(dot(cell, vec2<f32>(0.06711, 0.00584)))) - 0.5;
            let finish = mix(body, vec3<f32>(y), 0.085) * (0.98 + 0.036 * noise);
            rgb = mix(rgb, finish, min(amount, 1.0));
            if (shading > 3.5) {
                let upper = param3(p, 31u);
                let distant = param(p, 34u);
                let keyDay = normalize(vec3<f32>(0.65, -0.76, -0.48));
                let wrap = smoothstep(-0.45, 0.90, dot(n, keyDay));
                let sun = clamp(param(p, 35u), 0.0, 1.0);
                let crease = min(0.68, (0.55 + 0.24 * leg) * occlusion + 1.32 * o.profile.y);
                let sculptCloth = mix(0.88, 0.69 + 0.47 * wrap, sun) * (1.0 - crease) * (1.0 - 0.19 * side * leg);
                let sculptSkin = (0.69 + 0.47 * wrap) * (1.0 - 0.42 * occlusion) *
                                 (1.0 - o.profile.y) * (1.0 - 0.16 * side * leg);
                let sculpt = mix(sculptCloth, sculptSkin, skin);
                let fill = mix(upper, ground, down);
                let cloth = smoothstep(0.64, 0.89, o.profile.x) * (1.0-skin);
                let weave = sin(o.uv.x * 3180.0) * sin(o.uv.y * 1600.0);
                let relief = (0.034 * weave * cloth + noise * 0.044) * (1.0-distant);
                let diffuseDay = body * (sculpt + relief) + albedo * budget * fill * (0.09 + 0.08 * down);
                // Original v2 skin response, including the warm terminator in shade.
                let warmth = vec3<f32>(0.065,0.018,0.006) * skin * side * budget;
                let air = (0.035 + 0.115 * distant) * budget;
                let result = mix(diffuseDay + warmth, upper * y, air + 0.08);
                rgb = mix(rgb, result, min(amount, 1.0));
            }
        }
    }
    let peak = max(rgb.r, max(rgb.g, rgb.b));
    let knee = 0.68;
    let excess = max(peak - knee, 0.0);
    let mapped = knee + excess * (1.0 - knee) / (1.0 - knee + excess);
    return rgb * (mapped / max(peak, knee));
}

fn mesh_rgb(o: Out, albedo: vec3<f32>) -> vec3<f32> {
    if (((o.mode >> 28u) & 1u) != 0u) {
        return mesh_light(o, albedo);
    }
    return min(floor(albedo * 255.0) * floor(o.color) / 128.0, vec3<f32>(255.0)) / 255.0;
}

// Filter the alpha cutout and albedo together in texture space.
fn mesh_sample(o:Out)->vec4<f32>{
    let id=o.repl & 0xFFFFu;
    let base=atlas_bilinear(id,o.uv);
    if (((o.mode >> 28u) & 1u) == 0u || param(o.clut,23u)<3.5 || o.color.b>127.0) { return base; }
    let stepUV=vec2<f32>(1.0/2048.0,1.0/1024.0)*(0.52+1.65*param(o.clut,34u));
    let dx=vec2<f32>(stepUV.x,0.0);
    let dy=vec2<f32>(0.0,stepUV.y);
    let taps=atlas_bilinear(id,o.uv+dx)+atlas_bilinear(id,o.uv-dx)+atlas_bilinear(id,o.uv+dy)+atlas_bilinear(id,o.uv-dy);
    return 0.36*base+0.16*taps;
}

@fragment
fn fs_edge(o: Out) -> @location(0) vec4<f32> {
    let s = mesh_sample(o);
    if (s.a >= 0.5 || s.a < 0.004) {
        discard;
    }
    return vec4<f32>(mesh_rgb(o, s.rgb), 2.0 * s.a);
}

// mode: bits 0-9 texture page x, 10-18 page y, 19 a 15-bit texture read
// from the scratch texture (the card's own pixels), 20-21 depth, 22
// textured, 23 raw texture, 24-25 pass (0 all texels, 1 those without bit
// 15, 2 those with it), 26-27 kind (0 primitive, 1 upload, 2 copy), 28
// bilinear filtering (a copy: the game's grey negative of it), 29 texel
// clamping (limits: the polygon's u, v minimum and maximum, a byte each),
// 30 set the mask bit. Alpha is the mask bit written.
// Four mask bytes per word, 64 samples per row.
fn silhouette(p: u32, xy: vec2<i32>) -> f32 {
    let q = vec2<u32>(clamp(xy, vec2<i32>(0), vec2<i32>(63, 95)));
    let v = uploads[p + q.y * 16u + (q.x >> 2u)];
    return f32((v >> ((q.x & 3u) * 8u)) & 255u) / 255.0;
}

@fragment
fn fs(o: Out) -> @location(0) vec4<f32> {
    let kind = (o.mode >> 26u) & 3u;
    // A polygon's texel as the console takes it: the coordinate at the
    // console pixel's integer position, rounded to the nearest (plus half a
    // texel, then truncated), so a quad squeezing 7 texels into 8 pixels (a
    // menu's separator) shows them where the console does. Its fixed point
    // lands exactly on whole numbers where floating point can fall just
    // short and take the texel before (icons and frames, a texel a pixel,
    // shifted by one): a little more than half a texel. Above the console's
    // resolution, the same about each pixel's centre: the interpolation runs
    // at this pixel's top-left (vs), so step to half a console pixel before
    // its centre.
    let to_console = 0.5 - 0.5 * u.scale;
    let console_uv = o.uv + (dpdx(o.uv) + dpdy(o.uv)) * to_console + vec2<f32>(0.5 + 1.0 / 512.0);
    let uv = select(o.uv, console_uv, ((o.mode >> 29u) & 1u) != 0u);
    if ((o.mode & 0x80000000u) != 0u) {
        if ((o.repl & 255u) <= 6u) {
            return vec4<f32>(clamp(modern_pe_color(o), vec3<f32>(0.0), vec3<f32>(1.0)), 0.0);
        }
        return modern_textured_pe(o);
    }
    if (kind == 1u) {
        // Upload: clut = first halfword in `uploads`, window = row width,
        // limits = rows; bit 28: smoothed (bicubic) rather than blocks.
        let n = vec2<u32>(floor(o.uv));
        let index = o.clut + n.y * o.window + n.x;
        let word = uploads[index >> 1u];
        let px = (word >> ((index & 1u) * 16u)) & 0xFFFFu;
        let mask = f32(px >> 15u);
        if (((o.mode >> 28u) & 1u) != 0u) {
            return vec4<f32>(upload_bicubic(o.clut, o.window, o.limits, o.uv), mask);
        }
        return vec4<f32>(rgb15(px), mask);
    }
    if (kind == 3u) {
        if ((o.mode & 0x40000000u) != 0u) {
            let xy = o.uv * vec2<f32>(64.0, 96.0) - vec2<f32>(0.5);
            let at = vec2<i32>(floor(xy));
            let f = fract(xy);
            let a = mix(silhouette(o.clut, at), silhouette(o.clut, at + vec2<i32>(1,0)), f.x);
            let b = mix(silhouette(o.clut, at + vec2<i32>(0,1)), silhouette(o.clut, at + vec2<i32>(1,1)), f.x);
            return vec4<f32>(0.0, 0.0, 0.0, mix(a,b,f.y) * (o.color.r / 255.0) * (1.0 - 0.35 * o.uv.y));
        }
        if ((o.mode & 0x20000000u) != 0u) {
            let r2 = dot(o.uv, o.uv);
            let fade = max(1.0 - r2, 0.0);
            let opacity = fade * fade * (0.32 + 0.30 * exp(-10.0 * r2));
            return vec4<f32>(0.0, 0.0, 0.0, opacity * o.color.r / 255.0);
        }
        let s = mesh_sample(o);
        if (s.a < 0.5) {
            discard;
        }
        return vec4<f32>(mesh_rgb(o, s.rgb), 0.0);
    }
    if (kind == 2u) {
        let c = textureLoad(scratch, vec2<u32>(floor(o.uv)), 0);
        if (((o.mode >> 28u) & 1u) != 0u) {
            // As the game's screen negative: 31 - (3R + 4G + B) / 8 in
            // 5-bit colour, grey (shared/screen_negative_filter.inc.c).
            let v = c.rgb * 255.0 / 8.0;
            let grey = 31.0 - floor((3.0 * v.r + 4.0 * v.g + v.b) / 8.0);
            return vec4<f32>(vec3<f32>(max(grey, 0.0) * 8.0 / 255.0), 0.0);
        }
        return c;
    }
    var c = floor(o.color);
    var written_mask = (o.mode >> 30u) & 1u;
    let from_layer = ((o.mode >> 19u) & 1u) != 0u && ((o.mode >> 20u) & 3u) >= 2u;
    if (((o.mode >> 22u) & 1u) != 0u) {
        var t: u32;
        var tc: vec3<f32>;
        // A mod's texture for the sheet this texel is of, if any (repl:
        // the page's index + 1 in atlas_pages).
        var texture = 0u;
        var sheet_texel = vec2<f32>(0.0);
        if (o.repl != 0u) {
            let per = 4u >> ((o.mode >> 20u) & 3u);
            let width = f32(64u * per);
            // The texel the game reads (the polygon's clamp, the texture
            // window), and where in it this pixel is: the finer texels of a
            // larger replacement keep the game's texel coordinates.
            let at = texel_at(uv, o.mode, o.limits);
            let within = clamp(uv - floor(uv), vec2<f32>(0.0), vec2<f32>(0.999));
            let page_uv = vec2<f32>(windowed(o.window, at)) + within;
            let column = min(u32(page_uv.x / width), 3u);
            texture = atlas_pages[(o.repl - 1u) * 2u][column];
            let top = atlas_pages[(o.repl - 1u) * 2u + 1u][column];
            sheet_texel = vec2<f32>(page_uv.x - f32(column) * width, f32((o.mode >> 10u) & 511u) + page_uv.y - f32(top));
        }
        let d = atlas_table[max(texture, 1u) - 1u];
        let texels = vec2<f32>(f32(d.w & 0xFFFFu), f32(d.w >> 16u));
        let size = vec2<u32>(max(d.y & 0xFFFFu, 1u), max(d.y >> 16u, 1u));
        let q = min(vec2<u32>(max(sheet_texel / texels * vec2<f32>(size), vec2<f32>(0.0))), size - vec2<u32>(1u));
        let place = vec2<u32>(d.x & 0xFFFFu, d.x >> 16u) + q;
        if (texture != 0u && (d.z & 0x80000000u) != 0u) {
            // An indexed replacement: its value is the texel's palette
            // index, looked up in the CLUT the game set for this
            // primitive, as the console looks the game's own up (colour 0
            // transparent, the colour's bit 15 its mask bit).
            let depth = (o.mode >> 20u) & 3u;
            let index = textureLoad(atlas_indices, place, d.z & 0x7FFFFFFFu, 0).r & select(0xFFu, 0xFu, depth == 0u);
            t = vram_at((o.clut & 1023u) + index, (o.clut >> 10u) & 511u);
            if (t == 0u) {
                discard;
            }
            tc = texel_rgb(t);
        } else if (texture != 0u) {
            // Its colours and transparency are drawn; the game's own texel
            // still decides the mask bit.
            let generated = (d.z & 0x40000000u) != 0u;
            let s = textureLoad(atlas, place, d.z & 0x3FFFFFFFu, 0);
            let at = texel_at(uv, o.mode, o.limits);
            t = texel(o.mode, o.clut, o.window, at.x, at.y);
            let raw = ((o.mode >> 23u) & 1u) != 0u;
            let blended = ((o.mode >> 24u) & 3u) != 0u;
            if (generated && (s.a < 0.5 || blended || (!raw && any(c != vec3<f32>(128.0))))) {
                if (t == 0u) { discard; }
                tc = texel_rgb(t);
            } else {
                if (s.a < 0.5 || (generated && t == 0u)) { discard; }
                tc = floor(s.rgb * 255.0);
            }
        } else if (((o.mode >> 28u) & 1u) != 0u && !from_layer) {
            // Bilinear: the four texels around the sample point, kept inside
            // the polygon's own texture rectangle (`limits`, so neighbours
            // in the texture page do not bleed in). Transparent texels
            // (value 0) weigh nothing: colour is premultiplied by coverage,
            // and a pixel less than half covered is not drawn.
            let lo = limits_lo(o.limits);
            let hi = limits_hi(o.limits);
            let p = uv - vec2<f32>(0.5, 0.5);
            let base = vec2<i32>(floor(p));
            let f = p - floor(p);
            var sum = vec3<f32>(0.0);
            var cover = 0.0;
            var best = 0.0;
            t = 0u;
            for (var k = 0u; k < 4u; k++) {
                let d = vec2<i32>(i32(k & 1u), i32(k >> 1u));
                let at = clamp(base + d, lo, hi);
                let w = select(1.0 - f.x, f.x, d.x == 1) * select(1.0 - f.y, f.y, d.y == 1);
                let s = texel(o.mode, o.clut, o.window, at.x, at.y);
                if (s != 0u) {
                    sum += w * texel_rgb(s);
                    cover += w;
                    // The heaviest opaque texel decides the mask bit.
                    if (w > best) {
                        best = w;
                        t = s;
                    }
                }
            }
            if (cover < 0.5) {
                discard;
            }
            tc = sum / cover;
        } else {
            let at = texel_at(uv, o.mode, o.limits);
            if (from_layer) {
                // The card's pixel under this point of the texel: finer
                // than the console's.
                let w = windowed(o.window, at);
                let base = vec2<f32>(f32(((o.mode & 1023u) + w.x) & 1023u), f32((((o.mode >> 10u) & 511u) + w.y) & 511u));
                let within = clamp(uv - floor(uv), vec2<f32>(0.0), vec2<f32>(0.999));
                let s = textureLoad(scratch, vec2<u32>((base + within) * u.scale), 0);
                t = word15(s);
                tc = floor(s.rgb * 255.0);
            } else {
                t = texel(o.mode, o.clut, o.window, at.x, at.y);
                tc = texel_rgb(t);
            }
            if (t == 0u) {
                discard;
            }
        }
        let pass_ = (o.mode >> 24u) & 3u;
        let mask = (t >> 15u) & 1u;
        if ((pass_ == 1u && mask == 1u) || (pass_ == 2u && mask == 0u)) {
            discard;
        }
        written_mask = written_mask | mask;
        if (((o.mode >> 23u) & 1u) != 0u) {
            c = tc;
        } else {
            c = floor(tc * c / 128.0);
        }
    }
    return vec4<f32>(min(c, vec3<f32>(255.0)) / 255.0, f32(written_mask));
}

// A pixel of the card as the console's 15-bit value (5 bits a channel,
// the mask bit from alpha).
fn word15(s: vec4<f32>) -> u32 {
    let c = vec3<u32>(s.rgb * 255.0 + 0.5) >> vec3<u32>(3u);
    return c.r | (c.g << 5u) | (c.b << 10u) | select(0u, 0x8000u, s.a > 0.5);
}

// The polygon's texel rectangle (limits: u, v minimum and maximum, a byte
// each), its lower and upper corners.
fn limits_lo(limits: u32) -> vec2<i32> {
    return vec2<i32>(i32(limits & 0xFFu), i32((limits >> 8u) & 0xFFu));
}

fn limits_hi(limits: u32) -> vec2<i32> {
    return vec2<i32>(i32((limits >> 16u) & 0xFFu), i32((limits >> 24u) & 0xFFu));
}

// The texel at `uv`, kept inside the polygon's rectangle when mode bit 29
// asks for it.
fn texel_at(uv: vec2<f32>, mode: u32, limits: u32) -> vec2<i32> {
    let at = vec2<i32>(floor(uv));
    if (((mode >> 29u) & 1u) != 0u) {
        return clamp(at, limits_lo(limits), limits_hi(limits));
    }
    return at;
}

// Texel coordinates (u, v) through the texture window.
fn windowed(window: u32, at: vec2<i32>) -> vec2<u32> {
    let mx = window & 31u;
    let my = (window >> 5u) & 31u;
    let ox = (window >> 10u) & 31u;
    let oy = (window >> 15u) & 31u;
    return vec2<u32>(
        ((u32(at.x) & ~(mx * 8u)) | ((ox & mx) * 8u)) & 0xFFu,
        ((u32(at.y) & ~(my * 8u)) | ((oy & my) * 8u)) & 0xFFu,
    );
}

// The 15-bit texel at (u, v) of the primitive's texture page, through its
// texture window and CLUT.
fn texel(mode: u32, clut: u32, window: u32, u_in: i32, v_in: i32) -> u32 {
    let w = windowed(window, vec2<i32>(u_in, v_in));
    let tu = w.x;
    let tv = w.y;
    let px = mode & 1023u;
    let py = (mode >> 10u) & 511u;
    let depth = (mode >> 20u) & 3u;
    let cx = clut & 1023u;
    let cy = (clut >> 10u) & 511u;
    if (depth == 0u) {
        let word = vram_at(px + tu / 4u, py + tv);
        return vram_at(cx + ((word >> ((tu & 3u) * 4u)) & 0xFu), cy);
    }
    if (depth == 1u) {
        let word = vram_at(px + tu / 2u, py + tv);
        return vram_at(cx + ((word >> ((tu & 1u) * 8u)) & 0xFFu), cy);
    }
    if (((mode >> 19u) & 1u) != 0u) {
        let at = vec2<f32>(f32((px + tu) & 1023u), f32((py + tv) & 511u));
        return word15(textureLoad(scratch, vec2<u32>(at * u.scale), 0));
    }
    return vram_at(px + tu, py + tv);
}

// Pixel (x, y) of an upload `w` x `h` starting at halfword `first`, the
// nearest one inside it.
fn upload_px(first: u32, w: u32, h: u32, x: i32, y: i32) -> vec3<f32> {
    let cx = u32(clamp(x, 0, i32(w) - 1));
    let cy = u32(clamp(y, 0, i32(h) - 1));
    let index = first + cy * w + cx;
    let word = uploads[index >> 1u];
    return rgb15((word >> ((index & 1u) * 16u)) & 0xFFFFu);
}

// Catmull-Rom weights of the four pixels around a sample `t` past the
// second one: sharp, and exact at the pixels themselves.
fn catmull_rom(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return vec4<f32>(
        -0.5 * t3 + t2 - 0.5 * t,
        1.5 * t3 - 2.5 * t2 + 1.0,
        -1.5 * t3 + 2.0 * t2 + 0.5 * t,
        0.5 * t3 - 0.5 * t2,
    );
}

// An upload sampled bicubically at `uv` (in its pixels), its edges
// extended: pre-rendered backgrounds enlarged smoothly instead of in blocks.
fn upload_bicubic(first: u32, w: u32, h: u32, uv: vec2<f32>) -> vec3<f32> {
    let p = uv - vec2<f32>(0.5, 0.5);
    let base = vec2<i32>(floor(p));
    let f = p - floor(p);
    let wx = catmull_rom(f.x);
    let wy = catmull_rom(f.y);
    var sum = vec3<f32>(0.0);
    for (var j = 0; j < 4; j++) {
        var row = vec3<f32>(0.0);
        for (var i = 0; i < 4; i++) {
            row += wx[i] * upload_px(first, w, h, base.x + i - 1, base.y + j - 1);
        }
        sum += wy[j] * row;
    }
    return clamp(sum, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn texel_rgb(t: u32) -> vec3<f32> {
    return vec3<f32>(f32((t & 31u) << 3u), f32(((t >> 5u) & 31u) << 3u), f32(((t >> 10u) & 31u) << 3u));
}

fn rgb15(px: u32) -> vec3<f32> {
    return vec3<f32>(f32((px & 31u) << 3u), f32(((px >> 5u) & 31u) << 3u), f32(((px >> 10u) & 31u) << 3u)) / 255.0;
}
"#;

/// The card's pixels read back as the console's: one per `scale` x
/// `scale` block, its top-left one (where the console samples coverage).
const DOWN_SHADER: &str = r#"
struct Uniforms { size: vec2<f32>, scale: f32, _pad: f32 };
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var card: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(card, vec2<u32>(floor(pos.xy)) * u32(u.scale), 0);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GpuVertex {
    pos: [f32; 2],
    color: u32,
    uv: [f32; 2],
    mode: u32,
    clut: u32,
    window: u32,
    /// Depth for perspective-correct interpolation (0: none).
    w: f32,
    /// Bilinear filtering: the polygon's texture rectangle (u0, v0, u1, v1).
    limits: u32,
    /// Mods' textures: the page's index + 1 in the atlas's page table (0:
    /// none).
    repl: u32,
}

fn pack_unit(v: [f32; 3], negative: bool) -> u32 {
    let q = |c: f32| ((c.clamp(-1.0, 1.0) * 511.0).round() as i32 & 1023) as u32;
    q(v[0]) | q(v[1]) << 10 | q(v[2]) << 20 | u32::from(negative) << 30
}

const FILTER_BILINEAR: u32 = 1 << 28;
const UV_CLAMP: u32 = 1 << 29;
/// A 15-bit texture sampled from the card's pixels (in the scratch texture).
const FROM_CARD: u32 = 1 << 19;
const SET_MASK: u32 = 1 << 30;

/// Whether 3D polygons' textures are filtered: PE2_TEXTURE_FILTER, else the
/// setting (pe2.toml's [video] texture_filter, "nearest", the default, or
/// "bilinear"; the pause menu's Options). Only 3D polygons are: sprites and
/// the interface's polygons (text, menus) never are.
fn bilinear() -> bool {
    static FORCED: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    FORCED
        .get_or_init(|| std::env::var("PE2_TEXTURE_FILTER").ok().map(|v| v.trim() == "bilinear"))
        .unwrap_or_else(|| crate::settings::word(crate::settings::Id::TextureFilter) == "bilinear")
}

/// Whether image transfers (the pre-rendered backgrounds, full-screen
/// pictures) are enlarged smoothly: PE2_BACKGROUND_FILTER, else the setting
/// (pe2.toml's [video] background_filter, "nearest", the default: blocks
/// of whole console pixels, or "bicubic"; the pause menu's Options).
fn smooth_uploads() -> bool {
    static FORCED: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    FORCED
        .get_or_init(|| std::env::var("PE2_BACKGROUND_FILTER").ok().map(|v| v.trim() == "bicubic"))
        .unwrap_or_else(|| crate::settings::word(crate::settings::Id::BackgroundFilter) == "bicubic")
}

fn ambient_strength(value: Option<&str>) -> f32 {
    value.and_then(|s| s.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(1.0).clamp(0.0, 1.0)
}

fn pixel_light() -> bool {
    std::env::var("PE2_MODEL_LIGHT").is_ok_and(|v| v.trim() == "pixel")
}

fn mesh_depth() -> bool {
    std::env::var("PE2_MODEL_DEPTH").is_ok_and(|v| v.trim() == "1")
}

fn soft_edges() -> bool {
    !std::env::var("PE2_MODEL_EDGES").is_ok_and(|v| v.trim() == "hard")
}

/// Smaller transfers stay in blocks: bits of interface, not pictures.
const SMOOTH_UPLOAD_MIN: i32 = 64;

const KIND_UPLOAD: u32 = 1 << 26;
/// The atlas key's palette for indexed replacements, less the depth (no
/// palette's hash).
const INDEXED_KEY: u64 = u64::MAX;
const UPLOAD_SMOOTH: u32 = 1 << 28;
const KIND_COPY: u32 = 2 << 26;
const KIND_MESH: u32 = 3 << 26;
const MESH_LIT: u32 = 1 << 28;
/// A copy drawn as the game's grey screen negative of what it copies.
const COPY_NEGATIVE: u32 = 1 << 28;

/// Fixed-function blending for the four semi-transparency modes, or none.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Blend {
    None,
    Average,
    Add,
    Subtract,
    AddQuarter,
    Contact,
}

impl Blend {
    fn index(self) -> usize {
        self as usize
    }

    fn constant(self) -> f64 {
        match self {
            Blend::Average => 0.5,
            Blend::AddQuarter => 0.25,
            _ => 1.0,
        }
    }

    fn state(self) -> Option<wgpu::BlendState> {
        use wgpu::{BlendComponent, BlendFactor as F, BlendOperation as Op};
        let color = match self {
            Blend::None => return None,
            Blend::Contact => {
                return Some(wgpu::BlendState {
                    color: BlendComponent { src_factor: F::Zero, dst_factor: F::OneMinusSrcAlpha, operation: Op::Add },
                    alpha: BlendComponent { src_factor: F::Zero, dst_factor: F::One, operation: Op::Add },
                });
            }
            Blend::Average => BlendComponent { src_factor: F::Constant, dst_factor: F::Constant, operation: Op::Add },
            Blend::Add => BlendComponent { src_factor: F::One, dst_factor: F::One, operation: Op::Add },
            Blend::Subtract => {
                BlendComponent { src_factor: F::One, dst_factor: F::One, operation: Op::ReverseSubtract }
            }
            Blend::AddQuarter => BlendComponent { src_factor: F::Constant, dst_factor: F::One, operation: Op::Add },
        };
        Some(wgpu::BlendState { color, alpha: BlendComponent::REPLACE })
    }
}

/// A recorded operation.
#[derive(Clone, Copy)]
enum Op {
    /// Vertices `first..first + count` with one blend mode and scissor.
    Draw {
        blend: Blend,
        scissor: [u32; 4],
        first: u32,
        count: u32,
    },
    /// Copies a rectangle of the target to the same place in the scratch
    /// texture (for a VRAM-to-VRAM copy drawn by the next Draw).
    ToScratch {
        x: u32,
        y: u32,
        w: u32,
        h: u32,
    },
    /// Copies a mod's picture (by its screen image's hash) to (x, y).
    Picture {
        hash: u64,
        x: u32,
        y: u32,
    },
    /// Copies a picture to (x, y) of the scratch texture (for the Draw
    /// after it).
    PictureToScratch {
        hash: u64,
        x: u32,
        y: u32,
    },
    /// Copies a cropped part of a full HD picture, optionally to scratch for the negative shader.
    PictureRegion {
        hash: u64,
        source_y: u32,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        to_scratch: bool,
    },
    Mesh {
        scissor: [u32; 4],
        first: u32,
        count: u32,
    },
}

/// A native VRAM rectangle, inclusive.
#[derive(Clone, Copy)]
struct Area {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

impl Area {
    const EMPTY: Area = Area { x0: i32::MAX, y0: i32::MAX, x1: i32::MIN, y1: i32::MIN };

    fn new(x: i32, y: i32, w: i32, h: i32) -> Area {
        Area { x0: x, y0: y, x1: x + w - 1, y1: y + h - 1 }
    }

    fn union(self, o: Area) -> Area {
        Area { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }

    fn hits(self, o: Area) -> bool {
        self.x0 <= o.x1 && o.x0 <= self.x1 && self.y0 <= o.y1 && o.y0 <= self.y1
    }

    fn contains(self, o: Area) -> bool {
        self.x0 <= o.x0 && o.x1 <= self.x1 && self.y0 <= o.y0 && o.y1 <= self.y1
    }
}

/// A few rectangles: texture pages and CLUTs lie far apart, and one
/// bounding box of them would cover the framebuffers too.
#[derive(Default)]
struct Areas(Vec<Area>);

impl Areas {
    const MAX: usize = 32;

    fn add(&mut self, a: Area) {
        if a.x0 > a.x1 || a.y0 > a.y1 || self.0.iter().any(|b| b.contains(a)) {
            return;
        }
        self.0.retain(|b| !a.contains(*b));
        if self.0.len() == Self::MAX {
            // Too many: merge everything (correct, if coarse).
            let all = self.0.iter().fold(a, |u, b| u.union(*b));
            self.0.clear();
            self.0.push(all);
        } else {
            self.0.push(a);
        }
    }

    /// Adds `a` to a set that must not claim more than was added (what the
    /// scratch texture holds): when full, it forgets the others instead.
    fn add_exact(&mut self, a: Area) {
        if self.0.len() == Self::MAX {
            self.0.clear();
        }
        self.add(a);
    }

    fn hits(&self, a: Area) -> bool {
        self.0.iter().any(|b| b.hits(a))
    }

    fn covers(&self, a: Area) -> bool {
        self.0.iter().any(|b| b.contains(a))
    }

    fn remove_hits(&mut self, a: Area) {
        self.0.retain(|b| !b.hits(a));
    }

    fn bounds(&self) -> Area {
        self.0.iter().fold(Area::EMPTY, |u, b| u.union(*b))
    }

    fn clear(&mut self) {
        self.0.clear();
    }
}

/// 16x16 tiles of the VRAM, one bit each (a row of 64 tiles per word).
#[derive(Clone, Default)]
struct Tiles([u64; VRAM_HEIGHT / 16]);

impl Tiles {
    /// The tiles `a` touches, clipped to the VRAM: rows, and the column
    /// mask.
    fn touched(a: Area) -> Option<(std::ops::RangeInclusive<usize>, u64)> {
        let (x0, y0) = (a.x0.max(0), a.y0.max(0));
        let (x1, y1) = (a.x1.min(VRAM_WIDTH as i32 - 1), a.y1.min(VRAM_HEIGHT as i32 - 1));
        if x0 > x1 || y0 > y1 {
            return None;
        }
        Some(((y0 >> 4) as usize..=(y1 >> 4) as usize, columns(x0 >> 4, x1 >> 4)))
    }

    fn mark(&mut self, a: Area) {
        if let Some((rows, mask)) = Self::touched(a) {
            for r in rows {
                self.0[r] |= mask;
            }
        }
    }

    fn hits(&self, a: Area) -> bool {
        Self::touched(a).is_some_and(|(rows, mask)| rows.into_iter().any(|r| self.0[r] & mask != 0))
    }

    /// The tiles set in the tile rows `a` touches, as one rectangle of
    /// whole tiles (None: none set).
    fn bounds_in_rows(&self, a: Area) -> Option<Area> {
        let (rows, _) = Self::touched(a)?;
        let (r0, r1) = (*rows.start(), *rows.end());
        let mask = self.0[r0..=r1].iter().fold(0u64, |m, r| m | r);
        if mask == 0 {
            return None;
        }
        let (c0, c1) = (mask.trailing_zeros() as i32, 63 - mask.leading_zeros() as i32);
        Some(Area { x0: c0 * 16, y0: r0 as i32 * 16, x1: c1 * 16 + 15, y1: r1 as i32 * 16 + 15 })
    }

    fn get(&self, x: i32, y: i32) -> bool {
        self.0[(y as usize >> 4) % self.0.len()] >> ((x as u32 >> 4) & 63) & 1 != 0
    }

    /// Clears the tiles `a` covers whole.
    fn clear_covered(&mut self, a: Area) {
        let (x0, y0) = ((a.x0.max(0) + 15) >> 4, (a.y0.max(0) + 15) >> 4);
        let (x1, y1) = ((a.x1.min(VRAM_WIDTH as i32 - 1) + 1) >> 4, (a.y1.min(VRAM_HEIGHT as i32 - 1) + 1) >> 4);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let mask = columns(x0, x1 - 1);
        for row in &mut self.0[y0 as usize..y1 as usize] {
            *row &= !mask;
        }
    }
}

/// Tile columns `c0..=c1` as a mask.
fn columns(c0: i32, c1: i32) -> u64 {
    let n = (c1 - c0 + 1) as u32;
    if n >= 64 { u64::MAX } else { ((1u64 << n) - 1) << c0 }
}

/// Native VRAM sent to the card: x, y, width, height and the halfwords.
struct VramUpdate {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    rows: Vec<u16>,
}

/// Work run on the card in one flush, kept to draw the frame again.
pub struct Chunk {
    /// The native VRAM the flush sent first.
    vram: Option<VramUpdate>,
    ops: Vec<Op>,
    vertices: Vec<GpuVertex>,
    /// Each vertex's key (Vertex::key; 0: none).
    keys: Vec<u32>,
    uploads: Vec<u16>,
}

/// The positions of a frame's keyed vertices, in this layer's pixels.
pub fn positions(frame: &[Chunk]) -> std::collections::HashMap<u32, [f32; 2]> {
    let mut out = std::collections::HashMap::new();
    for c in frame {
        for (v, &k) in c.vertices.iter().zip(&c.keys) {
            if k != 0 {
                out.entry(k).or_insert(v.pos);
            }
        }
    }
    out
}

pub struct Hw {
    gfx: &'static Gfx,
    pub scale: i32,
    width: u32,
    height: u32,
    pub target: wgpu::Texture,
    scratch: wgpu::Texture,
    vram: wgpu::Texture,
    uniforms: wgpu::Buffer,
    vertex_buffer: Option<wgpu::Buffer>,
    upload_buffer: wgpu::Buffer,
    bind: wgpu::BindGroup,
    layout: wgpu::BindGroupLayout,
    pipelines: Vec<wgpu::RenderPipeline>,
    mesh_pipeline: Option<wgpu::RenderPipeline>,
    mesh_edges: Option<wgpu::RenderPipeline>,
    mesh_depth: Option<wgpu::Texture>,
    mesh_light: bool,
    material_shading: bool,
    ambient_strength: f32,
    adaptation: ground::Adaptation,
    last_sun: Option<(Option<u64>, u8)>,
    position_light: bool,
    vertices: Vec<GpuVertex>,
    keys: Vec<u32>,
    uploads: Vec<u16>,
    ops: Vec<Op>,
    /// The flushes of the frame being drawn, when frames are kept.
    frame: Option<Vec<Chunk>>,
    /// Where frames are drawn again (created when first needed).
    pub between: Option<wgpu::Texture>,
    /// The framebuffer the next frame is drawn into, as the last frame left
    /// it (where it is in the layer): what the next frame starts from.
    before: Option<(wgpu::Texture, interp::Region)>,
    /// Mods' pictures at this layer's scale, by screen image hash, with
    /// when each was last used (the least recent go beyond PICTURES_KEPT).
    pictures: std::collections::HashMap<u64, (wgpu::Texture, u64)>,
    pictures_used: u64,
    movie_blitter: Option<wgpu::util::TextureBlitter>,
    /// The native VRAM copy as the last frame left it, and the copy frames
    /// are drawn again with (rebuilt from it flush by flush), with its bind
    /// group.
    vram_before: Option<wgpu::Texture>,
    vram_replay: Option<(wgpu::Texture, wgpu::BindGroup)>,
    /// Native VRAM written since the last copy sent to the card, and the
    /// native VRAM recorded primitives sample.
    dirty: Areas,
    sampled: Areas,
    /// What only the card drew (see the top of this file), and the areas
    /// the scratch texture holds a copy of the card's pixels of, for
    /// primitives sampling them.
    stale: Tiles,
    hires: Tiles,
    snapped: Areas,
    /// Reading the card back: the downscaling pass and what it draws into.
    down: (wgpu::RenderPipeline, wgpu::BindGroup, wgpu::Texture),
    /// Mods' textures: what primitives draw from, and the replacements on
    /// the card.
    tracker: super::textures::Tracker,
    atlas: super::atlas::Atlas,
}

impl Hw {
    pub fn new(gfx: &'static Gfx, scale: i32) -> Hw {
        let device = &gfx.device;
        let (width, height) = (VRAM_WIDTH as u32 * scale as u32, VRAM_HEIGHT as u32 * scale as u32);
        let texture = |label, w, h, format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        use wgpu::TextureUsages as U;
        let target = texture(
            "hw target",
            width,
            height,
            wgpu::TextureFormat::Rgba8Unorm,
            U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC | U::COPY_DST,
        );
        let scratch =
            texture("hw scratch", width, height, wgpu::TextureFormat::Rgba8Unorm, U::TEXTURE_BINDING | U::COPY_DST);
        let vram = texture(
            "hw vram",
            VRAM_WIDTH as u32,
            VRAM_HEIGHT as u32,
            wgpu::TextureFormat::R16Uint,
            U::TEXTURE_BINDING | U::COPY_DST | U::COPY_SRC,
        );
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hw uniforms"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let u: [f32; 4] = [width as f32, height as f32, scale as f32, 0.0];
        gfx.queue.write_buffer(&uniforms, 0, bytes(&u));
        let upload_buffer = Self::make_upload_buffer(device, 1 << 20);

        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::VERTEX,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("hw"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    3,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hw"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let atlas = super::atlas::Atlas::new(gfx, crate::mods::wants_textures());
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("hw"),
            bind_group_layouts: &[Some(&layout), Some(&atlas.layout)],
            ..Default::default()
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32, 2 => Float32x2, 3 => Uint32, 4 => Uint32, 5 => Uint32, 6 => Float32, 7 => Uint32, 8 => Uint32];
        let pipeline = |vs: &str, fs: &str, blend: Option<wgpu::BlendState>, depth: Option<wgpu::DepthStencilState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("hw"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<GpuVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &attributes,
                    })],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: depth,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipelines = [Blend::None, Blend::Average, Blend::Add, Blend::Subtract, Blend::AddQuarter, Blend::Contact]
            .iter()
            .map(|b| pipeline("vs", "fs", b.state(), None))
            .collect();
        let mesh_pipeline = mesh_depth().then(|| {
            let depth = wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            };
            pipeline("vs_depth", "fs", None, Some(depth))
        });
        let mesh_edges = (mesh_depth() && soft_edges()).then(|| {
            use wgpu::{BlendComponent, BlendFactor as F, BlendOperation as Op};
            let depth = wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            };
            let blend = wgpu::BlendState {
                color: BlendComponent { src_factor: F::SrcAlpha, dst_factor: F::OneMinusSrcAlpha, operation: Op::Add },
                alpha: BlendComponent { src_factor: F::Zero, dst_factor: F::OneMinusSrcAlpha, operation: Op::Add },
            };
            pipeline("vs_depth", "fs_edge", Some(blend), Some(depth))
        });
        let bind = Self::make_bind(device, &layout, &uniforms, &vram, &upload_buffer, &scratch);
        let down = Self::make_down(device, &uniforms, &target);
        Hw {
            gfx,
            scale,
            width,
            height,
            target,
            scratch,
            vram,
            uniforms,
            vertex_buffer: None,
            upload_buffer,
            bind,
            layout,
            pipelines,
            mesh_pipeline,
            mesh_edges,
            mesh_depth: None,
            mesh_light: pixel_light(),
            adaptation: Default::default(),
            last_sun: None,
            position_light: !std::env::var("PE2_GROUND_LIGHT").is_ok_and(|s| s.trim() == "0"),
            ambient_strength: ambient_strength(std::env::var("PE2_AMBIENT").ok().as_deref()),
            material_shading: !std::env::var("PE2_MODEL_SHADING").is_ok_and(|v| v.trim() == "legacy"),
            vertices: Vec::new(),
            keys: Vec::new(),
            uploads: Vec::new(),
            ops: Vec::new(),
            frame: None,
            between: None,
            before: None,
            pictures: std::collections::HashMap::new(),
            pictures_used: 0,
            movie_blitter: None,
            vram_before: None,
            vram_replay: None,
            dirty: Areas(vec![Area::new(0, 0, VRAM_WIDTH as i32, VRAM_HEIGHT as i32)]),
            sampled: Areas::default(),
            stale: Tiles::default(),
            hires: Tiles::default(),
            snapped: Areas::default(),
            down,
            tracker: Default::default(),
            atlas,
        }
    }

    /// The pass reading the card back at the console's resolution.
    fn make_down(
        device: &wgpu::Device,
        uniforms: &wgpu::Buffer,
        target: &wgpu::Texture,
    ) -> (wgpu::RenderPipeline, wgpu::BindGroup, wgpu::Texture) {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hw down"),
            source: wgpu::ShaderSource::Wgsl(DOWN_SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hw down"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hw down"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&target.create_view(&Default::default())),
                },
            ],
        });
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hw down"),
            size: wgpu::Extent3d { width: VRAM_WIDTH as u32, height: VRAM_HEIGHT as u32, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        (pipeline, bind, texture)
    }

    fn make_upload_buffer(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hw uploads"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn make_bind(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniforms: &wgpu::Buffer,
        vram: &wgpu::Texture,
        uploads: &wgpu::Buffer,
        scratch: &wgpu::Texture,
    ) -> wgpu::BindGroup {
        let vram_view = vram.create_view(&Default::default());
        let scratch_view = scratch.create_view(&Default::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hw"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&vram_view) },
                wgpu::BindGroupEntry { binding: 2, resource: uploads.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&scratch_view) },
            ],
        })
    }

    // ---- ordering with the CPU's VRAM -----------------------------------

    /// Before the CPU's VRAM changes `x, y, w, h`: recorded primitives that
    /// sample it must run first.
    pub fn before_cpu_write(&mut self, vram: &Vram, x: i32, y: i32, w: i32, h: i32) {
        if self.sampled.hits(Area::new(x, y, w, h)) {
            self.flush(vram);
        }
    }

    /// After the CPU's VRAM changed `x, y, w, h` (the same is recorded for
    /// the card): it has what the card will draw there.
    pub fn after_cpu_write(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let a = Area::new(x, y, w, h);
        self.dirty.add(a);
        self.stale.clear_covered(a);
        self.hires.clear_covered(a);
        self.snapped.remove_hits(a);
        if crate::mods::wants_textures() {
            self.tracker.write(x, y, w, h);
        }
    }

    fn mesh_textures(
        &mut self,
        key: u64,
        texture: &crate::mods::Picture,
        normal_map: Option<&crate::mods::Picture>,
        material_map: Option<&crate::mods::Picture>,
    ) -> Option<(u32, u32, u32)> {
        let mut place = |k: super::atlas::TextureAtlasKey, p: &crate::mods::Picture| match self.atlas.index(k) {
            Some(i) => Some(i),
            None => self.atlas.add(k, p, p.width as i32, p.height as i32),
        };
        let color = place(super::atlas::TextureAtlasKey::Model(key), texture)?;
        let relief = match normal_map {
            Some(p) => place(super::atlas::TextureAtlasKey::ModelNormal(key), p)?,
            None => 0,
        };
        let materials = match material_map {
            Some(p) => place(super::atlas::TextureAtlasKey::ModelMaterial(key), p)?,
            None => 0,
        };
        Some((color, relief, materials))
    }

    pub fn mesh(
        &mut self,
        vram: &mut Vram,
        st: &DrawState,
        draw: &crate::mods::model_mesh::MeshDraw,
        offset: (f32, f32),
    ) {
        let key = draw.key;
        let texture = &draw.mesh.texture;
        let vertices = &draw.vertices;
        let normal_map = if self.mesh_light { draw.mesh.normal_map.as_ref() } else { None };
        let material_map = if self.mesh_light { draw.mesh.material_map.as_ref() } else { None };
        let (w, h) = (texture.width as i32, texture.height as i32);
        let added = self.atlas.index(super::atlas::TextureAtlasKey::Model(key)).is_none();
        let mut placed = self.mesh_textures(key, texture, normal_map, material_map);
        if placed.is_none() {
            self.flush(vram);
            self.atlas.clear();
            placed = self.mesh_textures(key, texture, normal_map, material_map);
            if crate::runtime::trace("models") {
                eprintln!("[models] {key:016x}: texture atlas full, started over");
            }
        }
        if added && crate::runtime::trace("models") {
            match placed {
                Some((i, 0, _)) => eprintln!("[models] {key:016x}: texture {w}x{h} in atlas entry {i}"),
                Some((i, n, m)) => {
                    eprintln!(
                        "[models] {key:016x}: texture {w}x{h} in atlas entry {i}, normal map entry {n}, material map entry {m}"
                    )
                }
                None => eprintln!("[models] {key:016x}: texture {w}x{h} does not fit the atlas"),
            }
        }
        let Some((index, relief, materials)) = placed else {
            static WARNED: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());
            let mut warned = WARNED.lock().unwrap();
            if !warned.contains(&key) {
                warned.push(key);
                eprintln!("[models] no atlas room for {key:016x}");
            }
            return;
        };
        if self.too_much() {
            self.flush(vram);
        }
        let s = self.scale as f32;
        let lit = self.mesh_light;
        let scene = lit && draw.mesh.phase2 && materials != 0 && self.mesh_pipeline.is_some();
        let ground = if scene && self.position_light {
            ground::at_feet(draw, [offset.0 - st.area_x1 as f32, offset.1 - st.area_y1 as f32])
        } else {
            ground::Light::NEUTRAL
        };
        let ground = if draw.mesh.phase2 {
            self.adaptation.apply(draw.screen, ground, std::time::Instant::now())
        } else {
            ground
        };
        let v2 = ground.bounce.is_some() && !draw.mesh.day_profile.is_empty();
        let distance = (1. - (draw.bounds[3] - draw.bounds[1]) / 155.).clamp(0., 1.);
        let floor_tint = ground.bounce.unwrap_or(match draw.screen {
            Some(0x71d8_6d76_9965_986a) => [1.42_f32, 0.97, 0.56],
            _ => [1.10, 1.0, 0.87],
        });
        let mut params = 0u32;
        if lit {
            if self.uploads.len() % 2 == 1 {
                self.uploads.push(0);
            }
            params = (self.uploads.len() / 2) as u32;
            let material_entry = materials as f32;
            let shading = if v2 {
                4.0_f32
            } else if ground.bounce.is_some() {
                3.0_f32
            } else if scene {
                2.0_f32
            } else if self.material_shading {
                1.0
            } else {
                0.0
            };
            let values = draw
                .vlr
                .iter()
                .flatten()
                .chain(draw.lcm.iter().flatten())
                .chain(draw.bk.iter())
                .chain(std::iter::once(&draw.mesh.normal_scale))
                .chain(std::iter::once(&material_entry))
                .chain(std::iter::once(&shading))
                .chain(floor_tint.iter())
                .chain(std::iter::once(&self.ambient_strength))
                .chain(ground.gain.iter())
                .chain(ground.sky.iter())
                .chain(std::iter::once(&distance))
                .chain(std::iter::once(&ground.sun));
            for value in values {
                let bits = value.to_bits();
                self.uploads.push(bits as u16);
                self.uploads.push((bits >> 16) as u16);
            }
        }
        let verts: Vec<GpuVertex> = vertices
            .iter()
            .map(|v| {
                let base = GpuVertex {
                    pos: [(v.x + offset.0) * s, (v.y + offset.1) * s],
                    color: rgb(i32::from(v.color[0]), i32::from(v.color[1]), i32::from(v.color[2])),
                    uv: [v.u, v.v],
                    mode: KIND_MESH,
                    w: v.z,
                    repl: index,
                    ..Default::default()
                };
                if !lit {
                    return base;
                }
                GpuVertex {
                    color: if scene {
                        u32::from_le_bytes([v.surface[0], v.surface[1], v.surface[2], if v2 { v.day } else { 0 }])
                    } else {
                        base.color
                    },
                    mode: KIND_MESH | MESH_LIT,
                    clut: params,
                    window: pack_unit(v.normal, false),
                    limits: pack_unit([v.tangent[0], v.tangent[1], v.tangent[2]], v.tangent[3] < 0.0),
                    repl: index | relief << 16,
                    ..base
                }
            })
            .collect();
        let scissor = self.scissor(st);
        let depth = self.mesh_pipeline.is_some();
        let edges = self.mesh_edges.is_some();
        if scene && !verts.is_empty() {
            let cast = ground::cast(draw, ground);
            if crate::runtime::trace("models") {
                let bucket = (draw.screen, (ground.sun * 4.).round() as u8);
                if self.last_sun != Some(bucket) {
                    self.last_sun = Some(bucket);
                    eprintln!(
                        "[models] {key:016x}: ground light screen {:016x} sun {:.2} gain {:.2?} cast {}",
                        draw.screen.unwrap_or(0),
                        ground.sun,
                        ground.gain,
                        cast.is_some()
                    );
                }
            }
            if let Some(cast) = cast {
                if self.uploads.len() % 2 == 1 {
                    self.uploads.push(0);
                }
                let first = (self.uploads.len() / 2) as u32;
                self.uploads.extend_from_slice(&cast.mask);
                let quad = cast_quad(&cast, first, offset, s, ground.opacity);
                self.floor_shadow(st, scissor, &quad);
            }
            // Run before the depth pass. The blend preserves the VRAM mask.
            let bottom = draw.bounds[3];
            for &[x, y, rx, ry] in &draw.contacts {
                let opacity = (1.0 - ((bottom - y) / ry - 0.45).max(0.0) * 0.32).clamp(0.0, 1.0);
                if opacity <= 0.0 {
                    continue;
                }
                // Keep the dark core at the sole, with a wider penumbra on the floor.
                let quad = contact_quad(
                    [(x + offset.0) * s, (y + offset.1 + 0.20 * ry) * s],
                    [rx * s * 1.85, ry * s * 2.10],
                    opacity,
                );
                self.floor_shadow(st, scissor, &quad);
                if ground.bounce.is_some() {
                    // Occlusion is strongest right under a planted sole.
                    let core = contact_quad(
                        [(x + offset.0) * s, (y + offset.1 + 0.08 * ry) * s],
                        [rx * s * 1.08, ry * s * 0.92],
                        0.58 * opacity * opacity,
                    );
                    self.floor_shadow(st, scissor, &core);
                }
            }
        }
        if crate::runtime::trace("models") {
            static RENDERED: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());
            let mut rendered = RENDERED.lock().unwrap();
            if !rendered.contains(&key) {
                rendered.push(key);
                eprintln!(
                    "[models] {key:016x}: on screen, {} triangles, draw offset ({},{}), clip {scissor:?} at scale {s}, depth buffer {depth}, soft edges {edges}, light {}, normal map {}, material map {}, phase2 {scene}, contacts {}, ambient {}",
                    verts.len() / 3,
                    offset.0,
                    offset.1,
                    if lit { "pixel" } else { "vertex" },
                    relief != 0,
                    materials != 0,
                    draw.contacts.len(),
                    self.ambient_strength
                );
            }
        }
        if !depth {
            self.push_draw(Blend::None, scissor, &verts, &[]);
            return;
        }
        let first = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&verts);
        self.keys.resize(self.vertices.len(), 0);
        self.ops.push(Op::Mesh { scissor, first, count: verts.len() as u32 });
    }

    // The cast can extend well outside the model bounds tracked by Gpu::mesh.
    fn floor_shadow(&mut self, st: &DrawState, scissor: [u32; 4], quad: &[GpuVertex; 6]) {
        let s = self.scale as f32;
        let mut lo = [f32::MAX; 2];
        let mut hi = [f32::MIN; 2];
        for v in quad {
            for k in 0..2 {
                lo[k] = lo[k].min(v.pos[k] / s);
                hi[k] = hi[k].max(v.pos[k] / s);
            }
        }
        let (x, y, w, h) =
            super::clip_area(st, lo[0].floor() as i32, lo[1].floor() as i32, hi[0].ceil() as i32, hi[1].ceil() as i32);
        if w > 0 && h > 0 {
            self.push_draw(Blend::Contact, scissor, quad, &[]);
            self.drew(x, y, w, h);
        }
    }

    /// A primitive recorded for the card changes `x, y, w, h`, which the
    /// CPU's VRAM does not get.
    pub fn drew(&mut self, x: i32, y: i32, w: i32, h: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let a = Area::new(x, y, w, h);
        self.stale.mark(a);
        self.hires.mark(a);
        self.snapped.remove_hits(a);
        if crate::mods::wants_textures() {
            self.tracker.write(x, y, w, h);
        }
    }

    /// A VRAM-to-VRAM copy (after `after_cpu_write` of its destination):
    /// what only the card had in the source, it has in the destination.
    pub fn copied(&mut self, sx: i32, sy: i32, dx: i32, dy: i32, w: i32, h: i32) {
        let (from, to) = (Area::new(sx, sy, w, h), Area::new(dx, dy, w, h));
        if self.stale.hits(from) {
            self.stale.mark(to);
        }
        if self.hires.hits(from) {
            self.hires.mark(to);
        }
    }

    /// The card shows `x, y, w, h` finer than the CPU's VRAM has it (a
    /// mod's picture, a screen kept at this resolution), though the CPU's
    /// VRAM has the game's own pixels.
    fn finer(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.hires.mark(Area::new(x, y, w, h));
    }

    /// Gives the CPU's VRAM the card's pixels in `x, y, w, h` where only
    /// the card has them (one per `scale` x `scale` block): the game reads
    /// them, or uses them as indexed texels or palettes.
    pub fn sync(&mut self, vram: &mut Vram, x: i32, y: i32, w: i32, h: i32) {
        let a =
            Area::new(x.max(0), y.max(0), w.min(VRAM_WIDTH as i32 - x.max(0)), h.min(VRAM_HEIGHT as i32 - y.max(0)));
        if a.x1 < a.x0 || a.y1 < a.y0 || !self.stale.hits(a) {
            return;
        }
        // Everything only the card has in these rows, at once: the game
        // reads a picture back in narrow strips (a screen effect reads 20 a
        // frame), and each read waits for the card.
        let Some(a) = self.stale.bounds_in_rows(a) else { return };
        self.flush(vram);
        let Some(pixels) = self.read_down(a) else { return };
        let w = (a.x1 - a.x0 + 1) as usize;
        for (i, &px) in pixels.iter().enumerate() {
            let (px_x, px_y) = (a.x0 + (i % w) as i32, a.y0 + (i / w) as i32);
            if self.stale.get(px_x, px_y) {
                vram.set(px_x, px_y, px);
            }
        }
        SYNCED.fetch_add(pixels.len() as u64, Ordering::Relaxed);
        self.stale.clear_covered(a);
        self.dirty.add(a);
        if crate::mods::wants_textures() {
            self.tracker.write(a.x0, a.y0, a.x1 - a.x0 + 1, a.y1 - a.y0 + 1);
        }
    }

    /// The card's pixels in `a`, at the console's resolution (waits for
    /// the card).
    fn read_down(&self, a: Area) -> Option<Vec<u16>> {
        let gfx = self.gfx;
        let (x, y, w, h) = (a.x0 as u32, a.y0 as u32, (a.x1 - a.x0 + 1) as u32, (a.y1 - a.y0 + 1) as u32);
        let (pipeline, bind, texture) = &self.down;
        let row = (w * 4).next_multiple_of(256);
        let buffer = gfx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hw read back"),
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gfx.device.create_command_encoder(&Default::default());
        {
            let view = texture.create_view(&Default::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hw down"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.set_scissor_rect(x, y, w, h);
            pass.draw(0..3, 0..1);
        }
        encoder.copy_texture_to_buffer(
            origin_at(texture, x, y),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        gfx.queue.submit([encoder.finish()]);
        buffer.map_async(wgpu::MapMode::Read, .., |_| {});
        gfx.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).ok()?;
        let data = buffer.get_mapped_range(..).ok()?;
        let mut out = Vec::with_capacity((w * h) as usize);
        for line in data.chunks(row as usize).take(h as usize) {
            out.extend(line[..w as usize * 4].as_chunks::<4>().0.iter().map(|p| {
                let c = |v: u8| u16::from(v >> 3);
                c(p[0]) | (c(p[1]) << 5) | (c(p[2]) << 10) | if p[3] >= 128 { 0x8000 } else { 0 }
            }));
        }
        Some(out)
    }

    /// The mods' textures a textured primitive with texel rectangle `uv`
    /// draws instead of its sheets, as its vertices' `repl` (0: none).
    fn color_texture(
        &mut self,
        vram: &Vram,
        key: super::atlas::TextureAtlasKey,
        picture: &crate::mods::Picture,
        width: i32,
        height: i32,
        depth: u32,
    ) -> Option<u32> {
        if !crate::mods::texture_dimensions_match(picture.width, picture.height, width, height) {
            static WARNED: std::sync::Mutex<Option<std::collections::HashSet<super::atlas::TextureAtlasKey>>> =
                std::sync::Mutex::new(None);
            if WARNED.lock().unwrap().get_or_insert_with(Default::default).insert(key) {
                eprintln!(
                    "pe2: mods: ignored texture {key:?}: {}x{} does not match {}x{} sheet ({}-bit); check extraction depth",
                    picture.width,
                    picture.height,
                    width,
                    height,
                    [4, 8, 15][depth as usize]
                );
            }
            return None;
        }
        if let Some(i) = self.atlas.index(key) {
            return Some(i);
        }
        match self.atlas.add(key, picture, width, height) {
            Some(i) => Some(i),
            None => {
                self.flush(vram);
                self.atlas.clear();
                self.atlas.add(key, picture, width, height)
            }
        }
    }

    fn replacement(
        &mut self,
        vram: &mut Vram,
        st: &DrawState,
        sh: &Shading,
        uv: (i32, i32, i32, i32),
        sprite: bool,
    ) -> u32 {
        if !sh.textured || !(crate::mods::wants_textures() || crate::mods::capfont::active()) {
            return 0;
        }
        if sprite && st.tex_depth < 2 && sh.raw_texture && !sh.semi_transparent {
            // Camera matching compares native words, including partial writes.
            let per = if st.tex_depth == 0 { 4 } else { 2 };
            let (u0, v0, u1, v1) = (uv.0.clamp(0, 255), uv.1.clamp(0, 255), uv.2.clamp(0, 255), uv.3.clamp(0, 255));
            self.sync(vram, st.tex_x + u0 / per, st.tex_y + v0, u1 / per - u0 / per + 1, v1 - v0 + 1);
            self.sync(vram, sh.clut_x, sh.clut_y, if st.tex_depth == 0 { 16 } else { 256 }, 1);
        }
        let Some(f) = self.tracker.find(vram, st, sh, uv, sprite) else { return 0 };
        // The catalog its sheets were found in (a fuller one may have come since).
        let catalog = crate::mods::sheets::catalog().filter(|(g, _)| *g == f.generation).map(|(_, c)| c);
        let per = [4, 2, 1][f.depth as usize];
        let mut page = [0u32; 8];
        for part in &f.parts {
            if part.sheet & textures::HOSTED != 0 {
                if let Some(i) = self.hosted(vram, part.sheet & !textures::HOSTED, f.depth) {
                    page[part.column] = i;
                    page[4 + part.column] = part.top as u32;
                }
                continue;
            }
            let Some(sheet) = catalog.as_ref().and_then(|c| c.sheets.get(part.sheet as usize)) else { continue };
            let (width, height) = (64 * per, sheet.rows.len() as i32);
            // An indexed replacement of the sheet (whatever its palette),
            // else this palette's picture of it, else the one for any.
            let mut texture = self.indexed(vram, sheet.hash, f.depth, (width as u32, height as u32));
            if texture.is_some() {
                textures::report_replacement(|| {
                    format!("replacement indexed sheet {:016x} depth {}", sheet.hash, f.depth)
                });
            }
            if texture.is_none()
                && let crate::mods::ReplacementTextures::Ready(candidates) =
                    crate::mods::replacement_textures(sheet.hash, f.palette)
            {
                for (key, picture) in candidates {
                    let atlas_key = match key {
                        crate::mods::ReplacementTextureKey::Camera(key) => super::atlas::TextureAtlasKey::Camera(key),
                        crate::mods::ReplacementTextureKey::GeneratedCamera(key, disc) => {
                            super::atlas::TextureAtlasKey::GeneratedCamera(key, disc)
                        }
                        crate::mods::ReplacementTextureKey::Palette(key) => super::atlas::TextureAtlasKey::Palette(key),
                    };
                    texture = self.color_texture(vram, atlas_key, &picture, width, height, f.depth);
                    if texture.is_some() {
                        textures::report_replacement(|| match key {
                            crate::mods::ReplacementTextureKey::Camera((sheet, palette, camera)) => {
                                format!("replacement camera {camera:016x} sheet {sheet:016x} palette {palette:016x}")
                            }
                            crate::mods::ReplacementTextureKey::GeneratedCamera((sheet, palette, camera), disc) => {
                                format!(
                                    "replacement generated camera {camera:016x} sheet {sheet:016x} palette {palette:016x} disc {disc}"
                                )
                            }
                            crate::mods::ReplacementTextureKey::Palette((sheet, palette)) => {
                                format!("replacement palette sheet {sheet:016x} palette {palette:016x}")
                            }
                        });
                        break;
                    }
                }
            }
            if let Some(i) = texture {
                page[part.column] = i;
                page[4 + part.column] = part.top as u32;
            }
        }
        if page[..4].iter().all(|&i| i == 0) {
            return 0;
        }
        self.atlas.page(page).unwrap_or(0)
    }

    /// The atlas entry (index + 1) of the indexed replacement of `sheet`, if
    /// a mod has one that fits how the game draws it: at `depth` (0: 4
    /// bits, 1: 8), `native` texels.
    fn indexed(&mut self, vram: &Vram, sheet: u64, depth: u32, native: (u32, u32)) -> Option<u32> {
        if depth > 1 {
            return None;
        }
        let (replacement, from_mod) = crate::mods::indexed_texture(sheet, depth)?;
        if replacement.depth != depth || replacement.native != native {
            static WARNED: std::sync::Mutex<Option<std::collections::HashSet<u64>>> = std::sync::Mutex::new(None);
            if WARNED.lock().unwrap().get_or_insert_with(Default::default).insert(sheet) {
                eprintln!(
                    "pe2: mods: ignored indexed texture {sheet:016x}: {}-bit {}x{}, but the game draws it {}-bit {}x{}",
                    [4, 8][replacement.depth as usize],
                    replacement.native.0,
                    replacement.native.1,
                    [4, 8][depth as usize],
                    native.0,
                    native.1
                );
            }
            return None;
        }
        self.atlas_indexed(vram, &replacement, !from_mod)
    }

    /// The atlas entry (index + 1) of hosted texture `id` (textures.rs
    /// `host`), drawn at `depth` (only 4 bits are hosted).
    fn hosted(&mut self, vram: &Vram, id: u32, depth: u32) -> Option<u32> {
        let replacement = textures::hosted(id)?;
        if depth != replacement.depth {
            return None;
        }
        self.atlas_indexed(vram, &replacement, false)
    }

    /// The atlas entry (index + 1) of `replacement`, added if not there yet;
    /// `built_in` when redrawn from the built-in fonts (a mod's replacement
    /// of the same sheet, loaded later, has a key of its own and wins).
    fn atlas_indexed(
        &mut self,
        vram: &Vram,
        replacement: &crate::mods::indexed::Indexed,
        built_in: bool,
    ) -> Option<u32> {
        // Its own key: one replacement serves every palette.
        let key = (replacement.sheet, INDEXED_KEY - u64::from(replacement.depth) - if built_in { 2 } else { 0 });
        if let Some(i) = self.atlas.index(super::atlas::TextureAtlasKey::Indexed(key)) {
            return Some(i);
        }
        match self.atlas.add_indexed(key, replacement) {
            Some(i) => Some(i),
            None => {
                // Full: what was recorded runs with the textures it uses,
                // then the atlas starts over.
                self.flush(vram);
                self.atlas.clear();
                self.atlas.add_indexed(key, replacement)
            }
        }
    }

    /// A textured primitive samples `page` and `clut`: they must be
    /// current. True when its 15-bit texels are the card's own pixels. `uv`:
    /// the texel rectangle it reads (u0, v0, u1, v1, inclusive), if known.
    fn sample(&mut self, vram: &mut Vram, st: &DrawState, sh: &Shading, uv: Option<(i32, i32, i32, i32)>) -> bool {
        let page_w = match st.tex_depth {
            0 => 64,
            1 => 128,
            _ => 256,
        };
        let page = Area::new(st.tex_x, st.tex_y, page_w, 256);
        let clut_w = if st.tex_depth == 0 { 16 } else { 256 };
        let clut = Area::new(sh.clut_x, sh.clut_y, clut_w, 1);
        if st.tex_depth < 2 {
            self.sync(vram, st.tex_x, st.tex_y, page_w, 256);
            self.sync(vram, sh.clut_x, sh.clut_y, clut_w, 1);
        }
        if self.dirty.hits(page) || (st.tex_depth < 2 && self.dirty.hits(clut)) {
            self.flush(vram);
        }
        self.sampled.add(page);
        if st.tex_depth < 2 {
            self.sampled.add(clut);
            return false;
        }
        // What it reads: its own texel rectangle, unless a texture window
        // folds its coordinates (then the whole page).
        let read = match uv {
            Some((u0, v0, u1, v1)) if st.win_mask_x == 0 && st.win_mask_y == 0 => {
                let (u0, v0) = (u0.clamp(0, 255), v0.clamp(0, 255));
                let (u1, v1) = (u1.clamp(u0, 255), v1.clamp(v0, 255));
                Area::new(st.tex_x + u0, st.tex_y + v0, u1 - u0 + 1, v1 - v0 + 1)
            }
            _ => page,
        };
        if !self.hires.hits(read) {
            return false;
        }
        // The card's pixels as they are now, for this primitive: only what
        // it reads (a screen effect draws hundreds of strips a frame, each
        // reading the screen where the one before drew).
        if !self.snapped.covers(read) {
            let s = self.scale;
            let (x0, y0) = ((read.x0 * s).min(self.width as i32), (read.y0 * s).min(self.height as i32));
            let (x1, y1) = (((read.x1 + 1) * s).min(self.width as i32), ((read.y1 + 1) * s).min(self.height as i32));
            if x1 > x0 && y1 > y0 {
                self.ops.push(Op::ToScratch { x: x0 as u32, y: y0 as u32, w: (x1 - x0) as u32, h: (y1 - y0) as u32 });
            }
            self.snapped.add_exact(read);
        }
        true
    }

    // ---- recording ----------------------------------------------------------

    /// Recorded work beyond this runs at once (the card's buffers have
    /// size limits, and nothing is gained by waiting).
    const PENDING_LIMIT: usize = 8 << 20;

    fn too_much(&self) -> bool {
        self.uploads.len() * 2 + self.vertices.len() * std::mem::size_of::<GpuVertex>() > Self::PENDING_LIMIT
    }

    /// Records vertices drawn with one blend mode and scissor; `keys`, when
    /// not empty, has each vertex's key.
    fn push_draw(&mut self, blend: Blend, scissor: [u32; 4], verts: &[GpuVertex], keys: &[u32]) {
        let first = self.vertices.len() as u32;
        self.vertices.extend_from_slice(verts);
        if keys.len() == verts.len() {
            self.keys.extend_from_slice(keys);
        } else {
            self.keys.resize(self.vertices.len(), 0);
        }
        if let Some(Op::Draw { blend: b, scissor: s, count, .. }) = self.ops.last_mut()
            && *b == blend
            && *s == scissor
        {
            *count += verts.len() as u32;
            return;
        }
        self.ops.push(Op::Draw { blend, scissor, first, count: verts.len() as u32 });
    }

    fn full(&self) -> [u32; 4] {
        [0, 0, self.width, self.height]
    }

    /// The drawing area as a scissor rectangle.
    fn scissor(&self, st: &DrawState) -> [u32; 4] {
        let s = self.scale;
        let x0 = (st.area_x1 * s).clamp(0, self.width as i32);
        let y0 = (st.area_y1 * s).clamp(0, self.height as i32);
        let x1 = ((st.area_x2 + 1) * s).clamp(x0, self.width as i32);
        let y1 = ((st.area_y2 + 1) * s).clamp(y0, self.height as i32);
        [x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32]
    }

    /// A rectangle in this layer's pixels as two triangles; `uv` at its
    /// top-left and bottom-right corners.
    fn quad(x0: f32, y0: f32, x1: f32, y1: f32, u0: [f32; 2], u1: [f32; 2], template: GpuVertex) -> [GpuVertex; 6] {
        let v = |x, y, u, v| GpuVertex { pos: [x, y], uv: [u, v], ..template };
        let (a, b, c, d) =
            (v(x0, y0, u0[0], u0[1]), v(x1, y0, u1[0], u0[1]), v(x0, y1, u0[0], u1[1]), v(x1, y1, u1[0], u1[1]));
        [a, b, c, b, d, c]
    }

    /// The vertex fields a primitive's shading selects.
    fn template(&self, st: &DrawState, sh: &Shading, pass: u32) -> GpuVertex {
        let mut mode = 0;
        if sh.textured {
            mode = (st.tex_x as u32 & 1023)
                | ((st.tex_y as u32 & 511) << 10)
                | ((st.tex_depth & 3) << 20)
                | (1 << 22)
                | (u32::from(sh.raw_texture) << 23)
                | (pass << 24);
        }
        if st.set_mask {
            mode |= SET_MASK;
        }
        GpuVertex {
            mode,
            clut: (sh.clut_x as u32 & 1023) | ((sh.clut_y as u32 & 511) << 10),
            window: (st.win_mask_x as u32 & 31)
                | ((st.win_mask_y as u32 & 31) << 5)
                | ((st.win_off_x as u32 & 31) << 10)
                | ((st.win_off_y as u32 & 31) << 15),
            ..Default::default()
        }
    }

    fn semi_blend(st: &DrawState) -> Blend {
        match st.semi_mode {
            0 => Blend::Average,
            1 => Blend::Add,
            2 => Blend::Subtract,
            _ => Blend::AddQuarter,
        }
    }

    /// Records a shaded primitive: textured semi-transparent ones in two
    /// passes, since only texels with bit 15 set are blended.
    fn shaded(
        &mut self,
        vram: &mut Vram,
        st: &DrawState,
        sh: &Shading,
        uv: Option<(i32, i32, i32, i32)>,
        keys: &[u32],
        make: impl Fn(GpuVertex) -> Vec<GpuVertex>,
    ) {
        if self.too_much() {
            self.flush(vram);
        }
        let from_card = sh.textured && self.sample(vram, st, sh, uv);
        let template = |pass| {
            let t = self.template(st, sh, pass);
            GpuVertex { mode: t.mode | if from_card { FROM_CARD } else { 0 }, ..t }
        };
        let (t0, t1, t2) = (template(0), template(1), template(2));
        let scissor = self.scissor(st);
        if !sh.semi_transparent {
            let verts = make(t0);
            self.push_draw(Blend::None, scissor, &verts, keys);
        } else if !sh.textured {
            let verts = make(t0);
            self.push_draw(Self::semi_blend(st), scissor, &verts, keys);
        } else {
            // sample() has synchronized the indexed palette. Pass 1 discards
            // zero and every entry with bit 15 set, even with bilinear sampling.
            let skip_opaque = sh.modern_effect & 255 == 8
                && st.tex_depth < 2
                && (0..if st.tex_depth == 0 { 16 } else { 256 }).all(|i| {
                    let word = vram.get(sh.clut_x + i, sh.clut_y);
                    word == 0 || word & 0x8000 != 0
                });
            if sh.modern_effect & 255 == 8 {
                crate::camera_trace::fire(skip_opaque);
            }
            if !skip_opaque {
                let opaque = make(t1);
                self.push_draw(Blend::None, scissor, &opaque, keys);
            }
            let blended = make(t2);
            self.push_draw(Self::semi_blend(st), scissor, &blended, keys);
        }
    }

    pub fn triangle(&mut self, vram: &mut Vram, st: &DrawState, sh: &Shading, v: [NativeVertex; 3]) {
        // The GPU skips polygons larger than 1023x511.
        let (min_x, max_x) = (v[0].x.min(v[1].x).min(v[2].x), v[0].x.max(v[1].x).max(v[2].x));
        let (min_y, max_y) = (v[0].y.min(v[1].y).min(v[2].y), v[0].y.max(v[1].y).max(v[2].y));
        if max_x - min_x > 1023 || max_y - min_y > 511 {
            return;
        }
        let s = self.scale as f32;
        let gouraud = sh.gouraud;
        // Texels are kept inside the polygon's own rectangle (see
        // Shading::uv_limits), and filtered when asked: 3D polygons only,
        // known by the projection's exact positions or depths. The
        // interface's (a menu bar's middle, a window's frame) stay sharp,
        // as sprites do: filtered, their one-texel edges blur.
        let projected = v.iter().any(|q| q.exact.is_some() || q.w > 0.0);
        let (filter, limits) = match sh.uv_limits {
            Some((u0, v0, u1, v1)) if sh.textured => {
                let byte = |n: i32| n.clamp(0, 255) as u32;
                let flags = UV_CLAMP | if bilinear() && projected { FILTER_BILINEAR } else { 0 };
                (flags, byte(u0) | (byte(v0) << 8) | (byte(u1) << 16) | (byte(v1) << 24))
            }
            _ => (0, 0),
        };
        let keys = v.map(|q| q.key);
        if sh.modern_effect != 0 {
            let (u0, v0, u1, v1) = sh.uv_limits.unwrap_or((0, 0, 0, 0));
            let uv =
                |u, v| [(u - u0) as f32 / (u1 + 1 - u0).max(1) as f32, (v - v0) as f32 / (v1 + 1 - v0).max(1) as f32];
            let make = |template: GpuVertex| {
                v.map(|q| {
                    let (x, y) = q.exact.unwrap_or((q.x as f32, q.y as f32));
                    GpuVertex {
                        pos: [x * s, y * s],
                        color: rgb(q.r, q.g, q.b),
                        uv: uv(q.u, q.v),
                        mode: template.mode | (1 << 31),
                        limits,
                        repl: sh.modern_effect,
                        w: if v.iter().all(|p| p.w > 0.0) { q.w } else { 0.0 },
                        ..template
                    }
                })
            };
            if (sh.modern_effect & 255) <= 6 {
                if self.too_much() {
                    self.flush(vram);
                }
                // The already approved procedural fire, plasma and antibody particles.
                let verts = make(GpuVertex::default());
                self.push_draw(Blend::Add, self.scissor(st), &verts, &keys);
            } else {
                // Keep the original palette, modulation and blend, including Necrosis' subtractive pass.
                self.shaded(vram, st, sh, sh.uv_limits, &keys, |template| make(template).to_vec());
            }
            return;
        }
        let repl = match sh.uv_limits {
            Some(uv) => self.replacement(vram, st, sh, uv, false),
            None => 0,
        };
        self.shaded(vram, st, sh, sh.uv_limits, &keys, |t| {
            v.iter()
                .map(|q| {
                    let c = if gouraud { q } else { &v[0] };
                    let (x, y) = q.exact.unwrap_or((q.x as f32, q.y as f32));
                    GpuVertex {
                        pos: [x * s, y * s],
                        color: rgb(c.r, c.g, c.b),
                        uv: [q.u as f32, q.v as f32],
                        w: if v.iter().all(|p| p.w > 0.0) { q.w } else { 0.0 },
                        mode: t.mode | filter,
                        limits,
                        repl,
                        ..t
                    }
                })
                .collect()
        });
    }

    /// A sprite: each texel covers `scale` x `scale` pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn rectangle(
        &mut self,
        vram: &mut Vram,
        st: &DrawState,
        sh: &Shading,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        color: (i32, i32, i32),
        u: i32,
        v: i32,
    ) {
        if w <= 0 || h <= 0 {
            return;
        }
        let s = self.scale as f32;
        // Texel coordinates at the corners: with a flip, counting down from
        // just below the next texel keeps whole texels per native pixel.
        const EDGE: f32 = 1.0 / 4096.0;
        let (u0, u1) = if st.rect_flip_x {
            (u as f32 + 1.0 - EDGE, (u - w) as f32 + 1.0 - EDGE)
        } else {
            (u as f32, (u + w) as f32)
        };
        let (v0, v1) = if st.rect_flip_y {
            (v as f32 + 1.0 - EDGE, (v - h) as f32 + 1.0 - EDGE)
        } else {
            (v as f32, (v + h) as f32)
        };
        let (x0, y0, x1, y1) = (x as f32 * s, y as f32 * s, (x + w) as f32 * s, (y + h) as f32 * s);
        // The quad's far edges sit on pixel boundaries: pull them in by a
        // half pixel so the last row and column are covered exactly once.
        let c = rgb(color.0, color.1, color.2);
        let uv = (
            if st.rect_flip_x { u - w + 1 } else { u },
            if st.rect_flip_y { v - h + 1 } else { v },
            if st.rect_flip_x { u } else { u + w - 1 },
            if st.rect_flip_y { v } else { v + h - 1 },
        );
        let repl = self.replacement(vram, st, sh, uv, true);
        self.shaded(vram, st, sh, Some(uv), &[], |t| {
            Self::quad(x0, y0, x1 - 0.0, y1 - 0.0, [u0, v0], [u1, v1], GpuVertex { color: c, repl, ..t })
                .iter()
                .map(|q| GpuVertex { pos: [q.pos[0] - 0.5, q.pos[1] - 0.5], ..*q })
                .collect()
        });
    }

    /// A line: the console's pixels, each a `scale` x `scale` block.
    pub fn line(&mut self, vram: &mut Vram, st: &DrawState, sh: &Shading, a: NativeVertex, b: NativeVertex) {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        if dx.abs() > 1023 || dy.abs() > 511 {
            return;
        }
        let steps = dx.abs().max(dy.abs());
        let s = self.scale as f32;
        let gouraud = sh.gouraud;
        self.shaded(vram, st, sh, None, &[], |t| {
            let mut out = Vec::with_capacity(6 * (steps as usize + 1));
            for i in 0..=steps {
                let lerp = |p: i32, q: i32| if steps == 0 { p } else { p + (q - p) * i / steps };
                let (x, y) = (lerp(a.x, b.x) as f32 * s, lerp(a.y, b.y) as f32 * s);
                let c = if gouraud { rgb(lerp(a.r, b.r), lerp(a.g, b.g), lerp(a.b, b.b)) } else { rgb(a.r, a.g, a.b) };
                for q in Self::quad(
                    x - 0.5,
                    y - 0.5,
                    x + s - 0.5,
                    y + s - 0.5,
                    [0.0; 2],
                    [0.0; 2],
                    GpuVertex { color: c, ..t },
                ) {
                    out.push(q);
                }
            }
            out
        });
    }

    /// GP0(02h) fill, with the native command's coordinate rounding.
    pub fn fill_command(&mut self, x: i32, y: i32, w: i32, h: i32, rgb24: u32) {
        let w = ((w & 0x3FF) + 0xF) & !0xF;
        self.fill(x & 0x3F0, y & 0x1FF, w, h & 0x1FF, rgb24);
    }

    /// A rectangle of native pixels set to one colour (ClearImage).
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, rgb24: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let s = self.scale as f32;
        let c = rgb((rgb24 & 0xFF) as i32, ((rgb24 >> 8) & 0xFF) as i32, ((rgb24 >> 16) & 0xFF) as i32);
        let verts = Self::quad(
            x as f32 * s - 0.5,
            y as f32 * s - 0.5,
            (x + w) as f32 * s - 0.5,
            (y + h) as f32 * s - 0.5,
            [0.0; 2],
            [0.0; 2],
            GpuVertex { color: c, ..Default::default() },
        );
        let full = self.full();
        self.push_draw(Blend::None, full, &verts, &[]);
    }

    /// An image transfer of `w` x `h` native pixels (the native VRAM
    /// already has them: `vram` is only for flushing early).
    pub fn upload_rect(&mut self, vram: &Vram, x: i32, y: i32, w: i32, h: i32, pixels: &[u16]) {
        if w <= 0 || h <= 0 {
            return;
        }
        if crate::mods::wants_textures() {
            self.tracker.upload(x, y, w, h, pixels);
        }
        if self.too_much() {
            self.flush(vram);
        }
        let n = (w * h) as usize;
        let first = self.uploads.len() as u32;
        self.uploads.extend_from_slice(&pixels[..n.min(pixels.len())]);
        self.uploads.resize(first as usize + n, 0);
        let s = self.scale as f32;
        let smooth = smooth_uploads() && w >= SMOOTH_UPLOAD_MIN && h >= SMOOTH_UPLOAD_MIN;
        let template = GpuVertex {
            mode: KIND_UPLOAD | if smooth { UPLOAD_SMOOTH } else { 0 },
            clut: first,
            window: w as u32,
            limits: h as u32,
            ..Default::default()
        };
        let verts = Self::quad(
            x as f32 * s - 0.5,
            y as f32 * s - 0.5,
            (x + w) as f32 * s - 0.5,
            (y + h) as f32 * s - 0.5,
            [0.0, 0.0],
            [w as f32, h as f32],
            template,
        );
        let full = self.full();
        self.push_draw(Blend::None, full, &verts, &[]);
    }

    /// A screen image (`w` x `h` native pixels at x, y) shown as a mod's
    /// `picture` instead, enlarged or reduced to this layer's scale (the
    /// native VRAM has the game's own: `vram` is only for flushing early).
    #[allow(clippy::too_many_arguments)]
    pub fn upload_picture(
        &mut self,
        vram: &Vram,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        hash: u64,
        picture: &crate::mods::Picture,
    ) {
        let Some((px, py, pw, ph)) = self.screen_rect(x, y, w, h) else { return };
        if self.too_much() {
            self.flush(vram);
        }
        self.finer(x, y, w, h);
        let started = std::time::Instant::now();
        let upload = self.cache_picture(hash, pw, ph, picture);
        self.show_picture(hash, px, py);
        crate::camera_trace::event(format_args!(
            "picture {hash:016x} upload={upload} us={}",
            started.elapsed().as_micros()
        ));
    }

    /// Keeps a mod's entire picture at the layer's resolution, for whole and cropped uploads.
    fn cache_picture(&mut self, hash: u64, pw: u32, ph: u32, picture: &crate::mods::Picture) -> bool {
        let upload = !self.pictures.contains_key(&hash);
        if upload {
            let texture = self.picture_texture(pw, ph);
            let mut rgba: std::borrow::Cow<'_, [u8]> = if (picture.width, picture.height) == (pw, ph) {
                std::borrow::Cow::Borrowed(&picture.rgba)
            } else {
                std::borrow::Cow::Owned(crate::mods::resize(picture, pw, ph))
            };
            if let Some(camera) = crate::mods::backgrounds::camera_for_hash(hash) {
                super::daylight::grade(camera, &mut rgba);
            }
            let rgba = rgba.as_ref();
            self.gfx.queue.write_texture(
                texture.as_image_copy(),
                rgba,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pw * 4), rows_per_image: Some(ph) },
                wgpu::Extent3d { width: pw, height: ph, depth_or_array_layers: 1 },
            );
            if hash == crate::present::STREET {
                crate::present::remember_street(&texture);
            }
            self.keep_picture(hash, texture);
        }
        upload
    }

    /// A screen picture shifted by the game: cache it at its full size, then
    /// copy only the source rows that survive the native crop.
    pub(super) fn upload_picture_cropped(
        &mut self,
        vram: &Vram,
        region: super::ScreenCrop,
        hash: u64,
        picture: &crate::mods::Picture,
        pixels: &[u16],
    ) -> bool {
        let full_w = (region.width * self.scale) as u32;
        let full_h = (region.full_height * self.scale) as u32;
        self.cache_picture(hash, full_w, full_h, picture);
        self.load_picture_region(vram, region, hash, pixels, false)
    }

    pub(super) fn has_screen_picture(&self, hash: u64, w: i32, h: i32) -> bool {
        self.pictures
            .get(&hash)
            .is_some_and(|(t, _)| t.width() == (w * self.scale) as u32 && t.height() == (h * self.scale) as u32)
    }

    pub(super) fn has_kept_screen(&self, hash: u64, w: i32, h: i32) -> bool {
        self.has_screen_picture(kept_key(hash), w, h)
    }

    pub(super) fn load_cached_cropped(
        &mut self,
        vram: &Vram,
        region: super::ScreenCrop,
        pixels: &[u16],
        hash: u64,
    ) -> bool {
        self.load_picture_region(vram, region, hash, pixels, false)
    }

    pub(super) fn load_kept_cropped(
        &mut self,
        vram: &Vram,
        region: super::ScreenCrop,
        pixels: &[u16],
        hash: u64,
        negative: bool,
    ) -> bool {
        self.load_picture_region(vram, region, kept_key(hash), pixels, negative)
    }

    fn load_picture_region(
        &mut self,
        vram: &Vram,
        region: super::ScreenCrop,
        hash: u64,
        pixels: &[u16],
        negative: bool,
    ) -> bool {
        let super::ScreenCrop { x, y, width: w, height: h, source_y, full_height } = region;
        let Some((px, py, pw, ph)) = self.screen_rect(x, y, w, h) else { return false };
        let source_y = (source_y * self.scale) as u32;
        if !self.pictures.get(&hash).is_some_and(|(t, _)| {
            t.width() == pw && t.height() == (full_height * self.scale) as u32 && source_y + ph <= t.height()
        }) {
            return false;
        }
        if crate::mods::wants_textures() {
            self.tracker.upload(x, y, w, h, pixels);
        }
        if self.too_much() {
            self.flush(vram);
        }
        self.finer(x, y, w, h);
        self.pictures_used += 1;
        if let Some(entry) = self.pictures.get_mut(&hash) {
            entry.1 = self.pictures_used;
        }
        self.ops.push(Op::PictureRegion { hash, source_y, x: px, y: py, w: pw, h: ph, to_scratch: negative });
        if negative {
            self.snapped.remove_hits(Area::new(x, y, w, h));
            self.draw_negative_region(px, py, pw, ph);
        }
        true
    }

    /// A video frame is decoded at the restored file's resolution. Scale it
    /// on the card once, avoiding a large CPU resize and upload every frame.
    #[allow(clippy::too_many_arguments)]
    pub fn upload_movie_picture(
        &mut self,
        vram: &Vram,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        hash: u64,
        picture: &crate::mods::Picture,
    ) {
        let Some((px, py, pw, ph)) = self.screen_rect(x, y, w, h) else { return };
        if self.too_much() {
            self.flush(vram);
        }
        self.finer(x, y, w, h);
        self.snapped.remove_hits(Area::new(x, y, w, h));
        if !self.pictures.contains_key(&hash) {
            let texture = self.picture_texture(pw, ph);
            if (picture.width, picture.height) == (pw, ph) {
                self.gfx.queue.write_texture(
                    texture.as_image_copy(),
                    &picture.rgba,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pw * 4), rows_per_image: Some(ph) },
                    texture.size(),
                );
            } else {
                let device = &self.gfx.device;
                let source = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("movie frame"),
                    size: wgpu::Extent3d { width: picture.width, height: picture.height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                self.gfx.queue.write_texture(
                    source.as_image_copy(),
                    &picture.rgba,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(picture.width * 4),
                        rows_per_image: Some(picture.height),
                    },
                    source.size(),
                );
                let blitter = self.movie_blitter.get_or_insert_with(|| {
                    wgpu::util::TextureBlitterBuilder::new(device, wgpu::TextureFormat::Rgba8Unorm)
                        .sample_type(wgpu::FilterMode::Linear)
                        .build()
                });
                let mut encoder =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("movie scale") });
                blitter.copy(
                    device,
                    &mut encoder,
                    &source.create_view(&Default::default()),
                    &texture.create_view(&Default::default()),
                );
                self.gfx.queue.submit([encoder.finish()]);
            }
            self.keep_picture(hash, texture);
        }
        self.show_picture(hash, px, py);
    }

    /// The game read the screen image at `x, y, w, h` back (StoreImage), to
    /// load it again later (the frozen picture behind its menus): this
    /// layer keeps it as it has it, by the hash of what was read.
    pub fn keep_screen(&mut self, vram: &Vram, x: i32, y: i32, w: i32, h: i32, hash: u64) {
        let Some((px, py, pw, ph)) = self.screen_rect(x, y, w, h) else { return };
        // What was recorded first, so the layer holds what the game read.
        self.flush(vram);
        let texture = self.picture_texture(pw, ph);
        let mut encoder =
            self.gfx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("hw keep") });
        encoder.copy_texture_to_texture(
            origin_at(&self.target, px, py),
            texture.as_image_copy(),
            wgpu::Extent3d { width: pw, height: ph, depth_or_array_layers: 1 },
        );
        self.gfx.queue.submit([encoder.finish()]);
        self.keep_picture(kept_key(hash), texture);
    }

    /// A screen image the game loads (`hash` of its pixels) that this layer
    /// kept when the game read it back: drawn as kept. False when not kept.
    #[allow(clippy::too_many_arguments)]
    pub fn load_kept(&mut self, vram: &Vram, x: i32, y: i32, w: i32, h: i32, pixels: &[u16], hash: u64) -> bool {
        let Some((px, py, pw, ph)) = self.screen_rect(x, y, w, h) else { return false };
        match self.pictures.get(&kept_key(hash)) {
            Some((t, _)) if t.width() == pw && t.height() == ph => {}
            _ => return false,
        }
        if crate::mods::wants_textures() {
            self.tracker.upload(x, y, w, h, pixels);
        }
        if self.too_much() {
            self.flush(vram);
        }
        self.finer(x, y, w, h);
        self.show_picture(kept_key(hash), px, py);
        true
    }

    /// A screen image the game loads that is its grey negative (the screen
    /// negative effect) of one this layer kept when the game read it back
    /// (`hash`, of what was read): drawn so from the kept one. False when
    /// not kept.
    #[allow(clippy::too_many_arguments)]
    pub fn load_kept_negative(
        &mut self,
        vram: &Vram,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        pixels: &[u16],
        hash: u64,
    ) -> bool {
        let Some((px, py, pw, ph)) = self.screen_rect(x, y, w, h) else { return false };
        let key = kept_key(hash);
        match self.pictures.get(&key) {
            Some((t, _)) if t.width() == pw && t.height() == ph => {}
            _ => return false,
        }
        if crate::mods::wants_textures() {
            self.tracker.upload(x, y, w, h, pixels);
        }
        if self.too_much() {
            self.flush(vram);
        }
        self.finer(x, y, w, h);
        // The scratch texture gets the picture, not the card's pixels.
        self.snapped.remove_hits(Area::new(x, y, w, h));
        self.pictures_used += 1;
        if let Some(entry) = self.pictures.get_mut(&key) {
            entry.1 = self.pictures_used;
        }
        self.ops.push(Op::PictureToScratch { hash: key, x: px, y: py });
        self.draw_negative_region(px, py, pw, ph);
        true
    }

    /// Draws the prepared scratch region with the original negative shader.
    fn draw_negative_region(&mut self, px: u32, py: u32, pw: u32, ph: u32) {
        let (x0, y0) = (px as f32 - 0.5, py as f32 - 0.5);
        let verts = Self::quad(
            x0,
            y0,
            x0 + pw as f32,
            y0 + ph as f32,
            [px as f32, py as f32],
            [(px + pw) as f32, (py + ph) as f32],
            GpuVertex { mode: KIND_COPY | COPY_NEGATIVE, ..Default::default() },
        );
        let full = self.full();
        let first = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&verts);
        self.keys.resize(self.vertices.len(), 0);
        // Never merged with a previous draw: the scratch copy comes between.
        self.ops.push(Op::Draw { blend: Blend::None, scissor: full, first, count: 6 });
    }

    /// `x, y, w, h` of the VRAM in this layer's texels, if inside it.
    fn screen_rect(&self, x: i32, y: i32, w: i32, h: i32) -> Option<(u32, u32, u32, u32)> {
        let s = self.scale;
        let (px, py) = ((x * s).max(0) as u32, (y * s).max(0) as u32);
        let (pw, ph) = ((w * s) as u32, (h * s) as u32);
        (w > 0 && h > 0 && px + pw <= self.width && py + ph <= self.height).then_some((px, py, pw, ph))
    }

    fn picture_texture(&self, w: u32, h: u32) -> wgpu::Texture {
        self.gfx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hw picture"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
    }

    /// Keeps `texture` as the picture of `hash` (the least recently shown
    /// go beyond PICTURES_KEPT).
    fn keep_picture(&mut self, hash: u64, texture: wgpu::Texture) {
        const PICTURES_KEPT: usize = 24;
        if !self.pictures.contains_key(&hash)
            && self.pictures.len() >= PICTURES_KEPT
            && let Some(oldest) = self.pictures.iter().min_by_key(|(_, e)| e.1).map(|(k, _)| *k)
        {
            self.pictures.remove(&oldest);
            crate::camera_trace::event(format_args!("gpu_evict {oldest:016x}"));
        }
        self.pictures_used += 1;
        self.pictures.insert(hash, (texture, self.pictures_used));
    }

    fn show_picture(&mut self, hash: u64, px: u32, py: u32) {
        self.pictures_used += 1;
        if let Some(entry) = self.pictures.get_mut(&hash) {
            entry.1 = self.pictures_used;
        }
        self.ops.push(Op::Picture { hash, x: px, y: py });
    }

    /// A VRAM-to-VRAM copy (no wrapping at the VRAM's edges).
    pub fn copy(&mut self, sx: i32, sy: i32, dx: i32, dy: i32, w: i32, h: i32) {
        let s = self.scale;
        let clip = |p: i32, len: i32, max: i32| (p.clamp(0, max), (p + len).clamp(0, max));
        let (sx0, sx1) = clip(sx * s, w * s, self.width as i32);
        let (sy0, sy1) = clip(sy * s, h * s, self.height as i32);
        if sx1 <= sx0 || sy1 <= sy0 {
            return;
        }
        self.ops.push(Op::ToScratch { x: sx0 as u32, y: sy0 as u32, w: (sx1 - sx0) as u32, h: (sy1 - sy0) as u32 });
        let (cw, ch) = ((sx1 - sx0) as f32, (sy1 - sy0) as f32);
        let (x0, y0) = ((dx * s) as f32 - 0.5, (dy * s) as f32 - 0.5);
        let verts = Self::quad(
            x0,
            y0,
            x0 + cw,
            y0 + ch,
            [sx0 as f32, sy0 as f32],
            [sx1 as f32, sy1 as f32],
            GpuVertex { mode: KIND_COPY, ..Default::default() },
        );
        let full = self.full();
        let first = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&verts);
        self.keys.resize(self.vertices.len(), 0);
        // Never merged with a previous draw: the scratch copy comes between.
        self.ops.push(Op::Draw { blend: Blend::None, scissor: full, first, count: 6 });
    }

    // ---- running --------------------------------------------------------------

    /// Runs everything recorded on the card.
    pub fn flush(&mut self, vram: &Vram) {
        let gfx = self.gfx;
        // The part of the native VRAM that changed since the last copy.
        let d = self.dirty.bounds();
        let (x0, y0) = (d.x0.max(0), d.y0.max(0));
        let (x1, y1) = (d.x1.min(VRAM_WIDTH as i32 - 1), d.y1.min(VRAM_HEIGHT as i32 - 1));
        let mut sent = None;
        if x0 <= x1 && y0 <= y1 {
            let (w, h) = ((x1 - x0 + 1) as usize, (y1 - y0 + 1) as usize);
            let mut rows = Vec::with_capacity(w * h);
            for y in y0 as usize..=y1 as usize {
                rows.extend_from_slice(&vram.pixels[y * VRAM_WIDTH + x0 as usize..][..w]);
            }
            let update = VramUpdate { x: x0 as u32, y: y0 as u32, w: w as u32, h: h as u32, rows };
            write_vram(gfx, &self.vram, &update);
            VRAM_SENT.fetch_add((w * h) as u64, Ordering::Relaxed);
            sent = Some(update);
        }
        self.dirty.clear();
        self.sampled.clear();
        self.snapped.clear();
        if self.ops.is_empty() {
            // Kept even without work: later flushes of the frame sample it.
            if let (Some(frame), Some(update)) = (self.frame.as_mut(), sent) {
                frame.push(Chunk {
                    vram: Some(update),
                    ops: Vec::new(),
                    vertices: Vec::new(),
                    keys: Vec::new(),
                    uploads: Vec::new(),
                });
            }
            return;
        }
        FLUSHES.fetch_add(1, Ordering::Relaxed);
        let target = self.target.clone();
        let (ops, vertices, mut uploads) =
            (std::mem::take(&mut self.ops), std::mem::take(&mut self.vertices), std::mem::take(&mut self.uploads));
        let keys = std::mem::take(&mut self.keys);
        // Whole words for the shader's storage buffer.
        if uploads.len() % 2 == 1 {
            uploads.push(0);
        }
        self.run(&ops, &vertices, &uploads, &target, false);
        match self.frame.as_mut() {
            Some(frame) => frame.push(Chunk { vram: sent, ops, vertices, keys, uploads }),
            None => {
                // Keep the allocations.
                (self.ops, self.vertices, self.uploads, self.keys) = (ops, vertices, uploads, keys);
                self.ops.clear();
                self.vertices.clear();
                self.uploads.clear();
                self.keys.clear();
            }
        }
    }

    /// Runs recorded operations on the card, drawing into `into`, with
    /// textures from the CPU's VRAM copy (`replay`: the one frames are drawn
    /// again with). Copies read what is being drawn (`into`): a frame drawn
    /// again reads the screen it draws as it goes (the water refracting it
    /// row by row), not the finished frame. Outside that screen, which
    /// `into` does not keep, they read the layer.
    fn run(&mut self, ops: &[Op], vertices: &[GpuVertex], uploads: &[u16], into: &wgpu::Texture, replay: bool) {
        let gfx = self.gfx;
        let device = &gfx.device;
        let vbytes = bytes(vertices);
        if self.vertex_buffer.as_ref().is_none_or(|b| b.size() < vbytes.len() as u64) {
            self.vertex_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("hw vertices"),
                size: (vbytes.len() as u64).next_power_of_two().max(1 << 16),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        let vertex_buffer = self.vertex_buffer.as_ref().unwrap();
        gfx.queue.write_buffer(vertex_buffer, 0, vbytes);
        if !uploads.is_empty() {
            let ubytes = bytes(uploads);
            if self.upload_buffer.size() < ubytes.len() as u64 {
                self.upload_buffer = Self::make_upload_buffer(device, (ubytes.len() as u64).next_power_of_two());
                self.bind = Self::make_bind(
                    device, &self.layout, &self.uniforms, &self.vram, &self.upload_buffer, &self.scratch,
                );
                if let Some((texture, bind)) = self.vram_replay.as_mut() {
                    *bind = Self::make_bind(
                        device, &self.layout, &self.uniforms, texture, &self.upload_buffer, &self.scratch,
                    );
                }
            }
            gfx.queue.write_buffer(&self.upload_buffer, 0, ubytes);
        }

        if self.mesh_depth.is_none() && ops.iter().any(|op| matches!(op, Op::Mesh { .. })) {
            self.mesh_depth = Some(device.create_texture(&wgpu::TextureDescriptor {
                label: Some("hw mesh depth"),
                size: self.target.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            }));
        }
        let depth_view = self.mesh_depth.as_ref().map(|t| t.create_view(&Default::default()));
        let vertex_buffer = self.vertex_buffer.as_ref().unwrap();
        let view = into.create_view(&Default::default());
        let bind = match (&self.vram_replay, replay) {
            (Some((_, bind)), true) => bind,
            _ => &self.bind,
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut i = 0;
        while i < ops.len() {
            if let Op::Mesh { scissor, first, count } = ops[i] {
                i += 1;
                let (Some(pipeline), Some(depth_view)) = (&self.mesh_pipeline, &depth_view) else { continue };
                if scissor[2] == 0 || scissor[3] == 0 {
                    continue;
                }
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hw mesh"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(0.0),
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                pass.set_pipeline(pipeline);
                pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                pass.set_bind_group(0, bind, &[]);
                pass.set_bind_group(1, &self.atlas.bind, &[]);
                pass.set_scissor_rect(scissor[0], scissor[1], scissor[2], scissor[3]);
                pass.draw(first..first + count, 0..1);
                PASSES.fetch_add(1, Ordering::Relaxed);
                DRAWS.fetch_add(1, Ordering::Relaxed);
                VERTICES.fetch_add(u64::from(count), Ordering::Relaxed);
                if let Some(edges) = &self.mesh_edges {
                    pass.set_pipeline(edges);
                    pass.draw(first..first + count, 0..1);
                    DRAWS.fetch_add(1, Ordering::Relaxed);
                    VERTICES.fetch_add(u64::from(count), Ordering::Relaxed);
                }
                continue;
            }
            if let Op::ToScratch { x, y, w, h } = ops[i] {
                let on_screen = match (&self.before, replay) {
                    (Some((_, (rx, ry, rw, rh))), true) => x >= *rx && y >= *ry && x + w <= rx + rw && y + h <= ry + rh,
                    _ => true,
                };
                let from = if on_screen { into } else { &self.target };
                encoder.copy_texture_to_texture(
                    origin_at(from, x, y),
                    origin_at(&self.scratch, x, y),
                    wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                );
                i += 1;
                continue;
            }
            if let Op::PictureToScratch { hash, x, y } = ops[i] {
                if let Some((picture, _)) = self.pictures.get(&hash) {
                    encoder.copy_texture_to_texture(
                        picture.as_image_copy(),
                        origin_at(&self.scratch, x, y),
                        picture.size(),
                    );
                }
                i += 1;
                continue;
            }
            if let Op::Picture { hash, x, y } = ops[i] {
                if let Some((picture, _)) = self.pictures.get(&hash) {
                    encoder.copy_texture_to_texture(picture.as_image_copy(), origin_at(into, x, y), picture.size());
                }
                i += 1;
                continue;
            }
            if let Op::PictureRegion { hash, source_y, x, y, w, h, to_scratch } = ops[i] {
                if let Some((picture, _)) = self.pictures.get(&hash) {
                    let destination = if to_scratch { &self.scratch } else { into };
                    encoder.copy_texture_to_texture(
                        origin_at(picture, 0, source_y),
                        origin_at(destination, x, y),
                        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    );
                }
                i += 1;
                continue;
            }
            // A render pass over the run of draws up to the next copy.
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hw"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.set_bind_group(0, bind, &[]);
            pass.set_bind_group(1, &self.atlas.bind, &[]);
            PASSES.fetch_add(1, Ordering::Relaxed);
            // State is set only when it changes (draws mostly share it).
            let (mut blend_now, mut scissor_now) = (None, None);
            while let Some(Op::Draw { blend, scissor, first, count }) = ops.get(i) {
                if scissor[2] > 0 && scissor[3] > 0 {
                    DRAWS.fetch_add(1, Ordering::Relaxed);
                    VERTICES.fetch_add(u64::from(*count), Ordering::Relaxed);
                    if blend_now != Some(*blend) {
                        pass.set_pipeline(&self.pipelines[blend.index()]);
                        let k = blend.constant();
                        pass.set_blend_constant(wgpu::Color { r: k, g: k, b: k, a: k });
                        blend_now = Some(*blend);
                    }
                    if scissor_now != Some(*scissor) {
                        pass.set_scissor_rect(scissor[0], scissor[1], scissor[2], scissor[3]);
                        scissor_now = Some(*scissor);
                    }
                    pass.draw(*first..*first + *count, 0..1);
                }
                i += 1;
            }
        }
        gfx.queue.submit([encoder.finish()]);
    }

    // ---- frames in between ------------------------------------------------

    /// Keeps what each frame runs, from now on (see `take_frame`).
    pub fn keep_frames(&mut self) {
        self.frame.get_or_insert_with(Vec::new);
    }

    /// What was run since the last call (flush first).
    pub fn take_frame(&mut self) -> Vec<Chunk> {
        self.frame.as_mut().map(std::mem::take).unwrap_or_default()
    }

    /// A texture the size of the layer.
    fn layer_texture(&self, label: &str, usage: wgpu::TextureUsages) -> wgpu::Texture {
        self.gfx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: self.target.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage,
            view_formats: &[],
        })
    }

    /// Copies a region of one layer-sized texture to the same place in
    /// another (clipped to the layer).
    fn copy_region(&self, from: &wgpu::Texture, to: &wgpu::Texture, (x, y, w, h): interp::Region) {
        let (w, h) = (w.min(self.width.saturating_sub(x)), h.min(self.height.saturating_sub(y)));
        if w == 0 || h == 0 {
            return;
        }
        let mut encoder = self.gfx.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(
            origin_at(from, x, y),
            origin_at(to, x, y),
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.gfx.queue.submit([encoder.finish()]);
    }

    /// Keeps `region` of the layer, where the next frame is drawn, as that
    /// frame starts from it (flush first).
    pub fn keep_before(&mut self, region: interp::Region) {
        let texture = match self.before.take() {
            Some((t, _)) => t,
            None => self.layer_texture("hw before", wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST),
        };
        self.copy_region(&self.target, &texture, region);
        self.before = Some((texture, region));
    }

    /// Keeps the native VRAM copy as the next frame starts from it (flush
    /// first).
    pub fn keep_vram(&mut self) {
        let texture = self.vram_before.get_or_insert_with(|| {
            self.gfx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("hw vram before"),
                size: self.vram.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R16Uint,
                usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        });
        let mut encoder = self.gfx.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(self.vram.as_image_copy(), texture.as_image_copy(), self.vram.size());
        self.gfx.queue.submit([encoder.finish()]);
    }

    /// The texture frames are drawn again with, set to the native VRAM as
    /// the last frame left it.
    fn start_vram_replay(&mut self) {
        if self.vram_replay.is_none() {
            let texture = self.gfx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("hw vram replay"),
                size: self.vram.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R16Uint,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let bind = Self::make_bind(
                &self.gfx.device, &self.layout, &self.uniforms, &texture, &self.upload_buffer, &self.scratch,
            );
            self.vram_replay = Some((texture, bind));
        }
        let (texture, _) = self.vram_replay.as_ref().unwrap();
        // Without a copy yet (the first frame), the current VRAM.
        let from = self.vram_before.as_ref().unwrap_or(&self.vram);
        let mut encoder = self.gfx.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(from.as_image_copy(), texture.as_image_copy(), self.vram.size());
        self.gfx.queue.submit([encoder.finish()]);
    }

    /// Draws `frame` again into `between`, its keyed vertices `t` of the
    /// way from their positions in `before` (0, relative to `origin`) to
    /// their own (1). A vertex that moved further than `limit` pixels is
    /// left where it is: the camera cut away.
    pub fn draw_between(
        &mut self,
        frame: &[Chunk],
        before: &std::collections::HashMap<u32, [f32; 2]>,
        origin: [f32; 2],
        t: f32,
        limit: f32,
    ) {
        if self.between.is_none() {
            use wgpu::TextureUsages as U;
            self.between = Some(self.layer_texture("hw between", U::RENDER_ATTACHMENT | U::COPY_SRC | U::COPY_DST));
        }
        let into = self.between.clone().unwrap();
        // Start from what the frame started from (effects blend over it),
        // with the textures as they were then.
        if let Some((before, region)) = self.before.as_ref() {
            self.copy_region(before, &into, *region);
        }
        self.start_vram_replay();
        for c in frame {
            if let (Some(update), Some((texture, _))) = (&c.vram, &self.vram_replay) {
                write_vram(self.gfx, texture, update);
            }
            if c.ops.is_empty() {
                continue;
            }
            let pos: Vec<[f32; 2]> = c.vertices.iter().map(|v| v.pos).collect();
            let ways = ways_back(&pos, &c.keys, before, origin, limit);
            let mut vertices = c.vertices.clone();
            for (v, w) in vertices.iter_mut().zip(&ways) {
                v.pos = [v.pos[0] + w[0] * (1.0 - t), v.pos[1] + w[1] * (1.0 - t)];
            }
            self.run(&c.ops, &vertices, &c.uploads, &into, true);
        }
    }
}

/// How far back toward the last frame each vertex of a chunk goes (all the
/// way: the frame in between takes 1 - t of it), its vertices' positions
/// `pos` and `keys` in triangles. A keyed vertex the last frame had goes
/// back to where it was there (unless further than `limit`: a cut). One it
/// had not belongs to polygons just come into view, as the thin ones
/// filling a model's joints do turn by turn: it goes back as the vertices
/// it shares triangles with do, on average, so its polygons move with the
/// model instead of stretching from where those were to where it is.
fn ways_back(
    pos: &[[f32; 2]],
    keys: &[u32],
    before: &std::collections::HashMap<u32, [f32; 2]>,
    origin: [f32; 2],
    limit: f32,
) -> Vec<[f32; 2]> {
    #[derive(Clone, Copy)]
    enum Way {
        Known([f32; 2]),
        Stays,
        Unknown,
    }
    let mut ways: Vec<Way> = pos
        .iter()
        .zip(keys)
        .map(|(p, &k)| match before.get(&k) {
            _ if k == 0 => Way::Stays,
            Some(q) => {
                let d = [q[0] + origin[0] - p[0], q[1] + origin[1] - p[1]];
                if d[0].abs() <= limit && d[1].abs() <= limit { Way::Known(d) } else { Way::Stays }
            }
            None => Way::Unknown,
        })
        .collect();
    // Twice: a polygon all of whose vertices are new may share one with a
    // polygon the first round settled.
    for _ in 0..2 {
        let mut sums: std::collections::HashMap<u32, ([f32; 2], f32)> = std::collections::HashMap::new();
        for (tri, tri_keys) in ways.as_chunks::<3>().0.iter().zip(keys.as_chunks::<3>().0) {
            let known: Vec<[f32; 2]> =
                tri.iter().filter_map(|w| if let Way::Known(d) = w { Some(*d) } else { None }).collect();
            if known.is_empty() || known.len() == 3 {
                continue;
            }
            let n = known.len() as f32;
            let mean = [known.iter().map(|d| d[0]).sum::<f32>() / n, known.iter().map(|d| d[1]).sum::<f32>() / n];
            for (w, &k) in tri.iter().zip(tri_keys) {
                if matches!(w, Way::Unknown) {
                    let e = sums.entry(k).or_insert(([0.0; 2], 0.0));
                    e.0 = [e.0[0] + mean[0], e.0[1] + mean[1]];
                    e.1 += 1.0;
                }
            }
        }
        if sums.is_empty() {
            break;
        }
        for (w, k) in ways.iter_mut().zip(keys) {
            if let (Way::Unknown, Some((s, n))) = (*w, sums.get(k)) {
                *w = Way::Known([s[0] / n, s[1] / n]);
            }
        }
    }
    ways.into_iter().map(|w| if let Way::Known(d) = w { d } else { [0.0; 2] }).collect()
}

/// Where a copy reads or writes `texture`: from (x, y).
fn origin_at(texture: &wgpu::Texture, x: u32, y: u32) -> wgpu::TexelCopyTextureInfo<'_> {
    wgpu::TexelCopyTextureInfo {
        texture,
        mip_level: 0,
        origin: wgpu::Origin3d { x, y, z: 0 },
        aspect: wgpu::TextureAspect::All,
    }
}

/// Sends native VRAM halfwords to a VRAM-sized texture.
fn write_vram(gfx: &Gfx, texture: &wgpu::Texture, u: &VramUpdate) {
    gfx.queue.write_texture(
        origin_at(texture, u.x, u.y),
        bytes(&u.rows),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(u.w * 2), rows_per_image: Some(u.h) },
        wgpu::Extent3d { width: u.w, height: u.h, depth_or_array_layers: 1 },
    );
}

fn cast_quad(cast: &ground::Cast, first: u32, offset: (f32, f32), scale: f32, opacity: f32) -> [GpuVertex; 6] {
    [[0., 0.], [1., 0.], [0., 1.], [0., 1.], [1., 0.], [1., 1.]].map(|[u, v]| GpuVertex {
        pos: [
            (cast.origin[0] + offset.0 + u * cast.width + v * cast.ray[0]) * scale,
            (cast.origin[1] + offset.1 + v * cast.ray[1]) * scale,
        ],
        uv: [u, v],
        mode: KIND_MESH | (1 << 30),
        clut: first,
        color: (255.0 * opacity) as u32,
        w: 1.,
        ..Default::default()
    })
}

fn contact_quad(center: [f32; 2], radii: [f32; 2], opacity: f32) -> [GpuVertex; 6] {
    [[-1., -1.], [1., -1.], [-1., 1.], [-1., 1.], [1., -1.], [1., 1.]].map(|uv| GpuVertex {
        pos: [center[0] + radii[0] * uv[0], center[1] + radii[1] * uv[1]],
        uv,
        mode: KIND_MESH | (1 << 29),
        color: (255.0 * opacity) as u32,
        w: 1.0,
        ..Default::default()
    })
}

fn rgb(r: i32, g: i32, b: i32) -> u32 {
    (r.clamp(0, 255) as u32) | ((g.clamp(0, 255) as u32) << 8) | ((b.clamp(0, 255) as u32) << 16)
}

fn bytes<T: Copy>(v: &[T]) -> &[u8] {
    // SAFETY: plain-old-data slices (u16, u32, f32, GpuVertex: repr(C),
    // no padding) viewed as bytes.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), std::mem::size_of_val(v)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Past its size, a set of areas merges them (it may claim more), but
    /// the exact set (what the scratch texture holds) never claims an area
    /// that was not added.
    #[test]
    fn exact_areas_never_claim_more() {
        let (mut coarse, mut exact) = (Areas::default(), Areas::default());
        let strip = |i: i32| Area::new(448 + 4 * i, 256 + 2 * i, 2, 2);
        for i in 0..40 {
            coarse.add(strip(i));
            exact.add_exact(strip(i));
        }
        let between = Area::new(450, 256, 2, 2);
        assert!(coarse.covers(between));
        assert!(!exact.covers(between));
        assert!(exact.covers(strip(39)));
    }

    #[test]
    fn ambient_comparison_levels() {
        assert_eq!(ambient_strength(None), 1.0);
        assert_eq!(ambient_strength(Some("0.5")), 0.5);
        assert_eq!(ambient_strength(Some("NaN")), 1.0);
        assert_eq!(ambient_strength(Some("-1")), 0.0);
    }

    #[test]
    fn contacts_preserve_mask_and_use_local_uv() {
        let q = contact_quad([20., 30.], [8., 3.], 1.);
        assert_eq!(q[0].pos, [12., 27.]);
        assert_eq!(q[5].pos, [28., 33.]);
        assert_eq!(q[0].uv, [-1., -1.]);
        assert_eq!(q[0].color, 255);
        let state = Blend::Contact.state().unwrap();
        assert_eq!(state.alpha.dst_factor, wgpu::BlendFactor::One);
        assert_eq!(state.color.dst_factor, wgpu::BlendFactor::OneMinusSrcAlpha);
    }

    /// The shaders parse and validate (the card only reports otherwise
    /// when the game starts).
    #[test]
    fn shaders_are_valid() {
        use wgpu::naga::valid::{Capabilities, ValidationFlags, Validator};
        for (name, source) in [("SHADER", SHADER), ("DOWN_SHADER", DOWN_SHADER)] {
            let module = wgpu::naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{name}: {e}"));
            Validator::new(ValidationFlags::all(), Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        }
    }

    /// A vertex the last frame had goes back to where it was; a new one goes
    /// back with the vertices of its triangles; a cut and an unkeyed vertex
    /// stay.
    #[test]
    fn new_vertices_go_back_with_their_polygons() {
        let before = std::collections::HashMap::from([(1, [0.0, 0.0]), (2, [10.0, 0.0]), (5, [0.0, 0.0])]);
        // Triangle (1, 2, 3): 3 is new. Triangle (3, 4, 1): 4 is new too.
        // Triangle (5, 0, 6): 5 moved too far (a cut), 0 has no key.
        let pos = [
            [4.0, 2.0],
            [14.0, 2.0],
            [9.0, 7.0],
            [9.0, 7.0],
            [5.0, 9.0],
            [4.0, 2.0],
            [500.0, 0.0],
            [1.0, 1.0],
            [2.0, 2.0],
        ];
        let keys = [1, 2, 3, 3, 4, 1, 5, 0, 6];
        let ways = ways_back(&pos, &keys, &before, [0.0; 2], 32.0);
        assert_eq!(ways[0], [-4.0, -2.0]);
        assert_eq!(ways[2], [-4.0, -2.0]);
        assert_eq!(ways[4], [-4.0, -2.0]);
        assert_eq!(&ways[6..], &[[0.0; 2]; 3]);
    }
}
