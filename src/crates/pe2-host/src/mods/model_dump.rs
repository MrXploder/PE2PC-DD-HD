use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use super::models::{in_ram, word};
use crate::runtime::gpu::read_vram;
use crate::runtime::gpu::vram::Vram;

type M = [[f32; 4]; 4];
type Uv = ([(u8, u8); 4], u16, u16);

#[derive(Clone, Copy, PartialEq)]
struct Mat {
    tex: Option<(u16, u16)>,
    color: u32,
    blend: bool,
}

#[derive(Clone, Copy)]
struct Corner {
    pos: [f32; 3],
    nor: [f32; 3],
    uv: [f32; 2],
    joint: u8,
}

struct Scene {
    locals: Vec<M>,
    worlds: Vec<M>,
    parents: Vec<Option<usize>>,
    mats: Vec<Mat>,
    textures: Vec<Option<Vec<u8>>>,
    prims: Vec<Vec<Corner>>,
    faces: u32,
    skipped: String,
}

#[derive(Default)]
struct Blob {
    data: Vec<u8>,
    views: Vec<String>,
    accessors: Vec<String>,
}

enum Nm {
    None,
    Corner(u32),
    Half(u32),
    Word(u32),
}

struct Walk<'a> {
    worlds: &'a [M],
    verts: u32,
    normals: u32,
    ranges: Vec<u32>,
    tpage_off: u16,
    clut_off: u16,
    mats: Vec<Mat>,
    prims: Vec<Vec<Corner>>,
    faces: u32,
}

fn half(addr: u32) -> u16 {
    unsafe { crate::runtime::memory::pc_ptr(addr).cast::<u16>().read_unaligned() }
}

fn ref_index(r: u32) -> u32 {
    (r & 0xFFF8) >> 3
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len < 1e-6 { [0.0; 3] } else { [v[0] / len, v[1] / len, v[2] / len] }
}

fn mul(a: &M, b: &M) -> M {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum()))
}

fn invert(m: &M) -> Result<M, String> {
    let a = [[m[0][0], m[0][1], m[0][2]], [m[1][0], m[1][1], m[1][2]], [m[2][0], m[2][1], m[2][2]]];
    let c = [cross(a[1], a[2]), cross(a[2], a[0]), cross(a[0], a[1])];
    let det = a[0][0] * c[0][0] + a[0][1] * c[0][1] + a[0][2] * c[0][2];
    if det.abs() < 1e-12 {
        return Err("singular part matrix".to_string());
    }
    let mut inv: M = std::array::from_fn(|r| {
        std::array::from_fn(|k| {
            if r < 3 && k < 3 {
                c[k][r] / det
            } else if r == 3 && k == 3 {
                1.0
            } else {
                0.0
            }
        })
    });
    for row in inv.iter_mut().take(3) {
        row[3] = -(0..3).map(|k| row[k] * m[k][3]).sum::<f32>();
    }
    Ok(inv)
}

fn column_major(m: &M) -> [f32; 16] {
    std::array::from_fn(|i| m[i % 4][i / 4])
}

fn nums(v: &[f32]) -> String {
    v.iter().map(|f| f.to_string()).collect::<Vec<_>>().join(",")
}

fn read_matrix(addr: u32) -> M {
    let mut m = [[0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    for r in 0..3u32 {
        for c in 0..3u32 {
            m[r as usize][c as usize] = f32::from(half(addr + (r * 3 + c) * 2) as i16) / 4096.0;
        }
        m[r as usize][3] = word(addr + 20 + r * 4) as i32 as f32;
    }
    m
}

fn color15(c: u16) -> [u8; 4] {
    let ch = |x: u16| ((u32::from(x & 31) * 255) / 31) as u8;
    [ch(c), ch(c >> 5), ch(c >> 10), if c == 0 { 0 } else { 255 }]
}

fn texel(vram: &Vram, tpage: u16, clut: u16, u: i32, v: i32) -> [u8; 4] {
    let px = i32::from(tpage & 0xF) * 64;
    let py = i32::from((tpage >> 4) & 1) * 256;
    let cx = i32::from(clut & 0x3F) * 16;
    let cy = i32::from((clut >> 6) & 0x1FF);
    match (tpage >> 7) & 3 {
        0 => {
            let w = vram.get(px + u / 4, py + v);
            color15(vram.get(cx + i32::from((w >> ((u % 4) * 4)) & 0xF), cy))
        }
        1 => {
            let w = vram.get(px + u / 2, py + v);
            color15(vram.get(cx + i32::from((w >> ((u % 2) * 8)) & 0xFF), cy))
        }
        _ => color15(vram.get(px + u, py + v)),
    }
}

fn decode_texture(vram: &Vram, tpage: u16, clut: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(256 * 256 * 4);
    for v in 0..256 {
        for u in 0..256 {
            out.extend_from_slice(&texel(vram, tpage, clut, u, v));
        }
    }
    out
}

fn pack(corners: &[Corner], f: impl Fn(&Corner) -> Vec<f32>) -> Vec<u8> {
    corners.iter().flat_map(f).flat_map(|v| v.to_le_bytes()).collect()
}

fn encode_png(rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, 256, 256);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

fn layout(base: u32) -> Option<(usize, Nm, bool, u32)> {
    Some(match base {
        0x38 | 0x4038 => (3, Nm::Corner(3), true, 3),
        0x18 => (3, Nm::Half(3), true, 2),
        0x30 => (3, Nm::Corner(3), true, 4),
        0x130 => (3, Nm::Corner(3), true, 6),
        0x78 | 0x4078 => (4, Nm::Corner(4), true, 4),
        0x58 => (4, Nm::Word(2), true, 3),
        0x70 => (4, Nm::Corner(4), true, 5),
        0x170 => (4, Nm::Corner(4), true, 8),
        0x154 => (4, Nm::None, true, 6),
        0x1C => (3, Nm::None, true, 2),
        0x5C => (4, Nm::None, true, 2),
        0x120 => (3, Nm::Corner(3), false, 3),
        0x160 => (4, Nm::Corner(4), false, 4),
        0x04 => (3, Nm::None, false, 2),
        0x44 => (4, Nm::None, false, 2),
        0x20 => (3, Nm::Corner(3), false, 3),
        0x00 => (3, Nm::Half(3), false, 2),
        0x60 => (4, Nm::Corner(4), false, 4),
        0x40 => (4, Nm::Word(2), false, 3),
        _ => return None,
    })
}

fn pre_layout(base: u32) -> Option<(usize, u32, u32, bool)> {
    Some(match base {
        0x39 | 0x31 | 0x131 => (3, 40, 12, true),
        0x79 | 0x71 | 0x171 => (4, 52, 12, true),
        0x21 | 0x121 => (3, 28, 8, false),
        0x61 | 0x161 => (4, 36, 8, false),
        0x05 => (3, 20, 4, false),
        0x45 => (4, 24, 4, false),
        _ => return None,
    })
}

fn material(uv: Option<&Uv>, rgb: u32, blend: bool) -> Mat {
    match uv {
        Some((_, clut, tpage)) => Mat { tex: Some((tpage & 0x1FF, *clut)), color: 0xFF_FFFF, blend },
        None => Mat { tex: None, color: rgb, blend },
    }
}

impl Walk<'_> {
    fn part_of(&self, vertex: u32, group: usize) -> usize {
        self.ranges.iter().position(|&end| vertex < end).unwrap_or(group)
    }

    fn uvs(&self, base: u32) -> Uv {
        let (w0, w1, w2) = (word(base), word(base + 4), word(base + 8));
        let uv = [
            ((w0 & 0xFF) as u8, ((w0 >> 8) & 0xFF) as u8),
            ((w1 & 0xFF) as u8, ((w1 >> 8) & 0xFF) as u8),
            ((w2 & 0xFF) as u8, ((w2 >> 8) & 0xFF) as u8),
            (((w2 >> 16) & 0xFF) as u8, ((w2 >> 24) & 0xFF) as u8),
        ];
        let tpage = ((w1 >> 16) as u16).wrapping_add(self.tpage_off);
        let clut = ((w0 >> 16) as u16).wrapping_add(self.clut_off);
        (uv, clut, tpage)
    }

    fn corner(&self, part: usize, vertex: u32, normal: Option<u32>) -> Option<Corner> {
        if self.ranges.last().is_some_and(|&limit| vertex >= limit) {
            return None;
        }
        let va = self.verts.checked_add(vertex * 8)?;
        if !in_ram(va, 8) {
            return None;
        }
        let w = &self.worlds[part];
        let v = [f32::from(half(va) as i16), f32::from(half(va + 2) as i16), f32::from(half(va + 4) as i16)];
        let pos = [0, 1, 2].map(|r| w[r][0] * v[0] + w[r][1] * v[1] + w[r][2] * v[2] + w[r][3]);
        let nor = normal
            .and_then(|n| {
                let na = self.normals.checked_add(n * 8)?;
                in_ram(na, 8).then(|| {
                    let n = [
                        f32::from(half(na) as i16) / 4096.0,
                        f32::from(half(na + 2) as i16) / 4096.0,
                        f32::from(half(na + 4) as i16) / 4096.0,
                    ];
                    normalize([0, 1, 2].map(|r| w[r][0] * n[0] + w[r][1] * n[1] + w[r][2] * n[2]))
                })
            })
            .unwrap_or([0.0; 3]);
        Some(Corner { pos, nor, uv: [0.0, 0.0], joint: part as u8 })
    }

    fn face(&mut self, mat: Mat, mut corners: Vec<Corner>) {
        let geometric = normalize(cross(sub(corners[2].pos, corners[0].pos), sub(corners[1].pos, corners[0].pos)));
        let geometric = if geometric == [0.0; 3] { [0.0, 0.0, 1.0] } else { geometric };
        for c in corners.iter_mut().filter(|c| c.nor == [0.0; 3]) {
            c.nor = geometric;
        }
        let index = match self.mats.iter().position(|m| *m == mat) {
            Some(i) => i,
            None => {
                self.mats.push(mat);
                self.prims.push(Vec::new());
                self.mats.len() - 1
            }
        };
        let order: &[usize] = if corners.len() == 4 { &[0, 2, 1, 1, 2, 3] } else { &[0, 2, 1] };
        self.prims[index].extend(order.iter().map(|&k| corners[k]));
        self.faces += 1;
    }

    fn direct(&mut self, shape: &(usize, Nm, bool, u32), e: u32, part: usize, semi: bool) {
        let (n, nm, textured, w) = shape;
        let uv = textured.then(|| self.uvs(e + 4 * w));
        let mut corners = Vec::with_capacity(*n);
        for k in 0..*n as u32 {
            let normal = match nm {
                Nm::None => None,
                Nm::Corner(s) => Some(u32::from(half(e + 2 * (s + k)))),
                Nm::Half(s) => Some(u32::from(half(e + 2 * s))),
                Nm::Word(s) => Some(word(e + 4 * s)),
            };
            let vertex = ref_index(u32::from(half(e + 2 * k)));
            let Some(mut c) = self.corner(part, vertex, normal.map(ref_index)) else {
                return;
            };
            if let Some((uvs, _, _)) = &uv {
                let (u, v) = uvs[k as usize];
                c.uv = [(f32::from(u) + 0.5) / 256.0, (f32::from(v) + 0.5) / 256.0];
            }
            corners.push(c);
        }
        let rgb = if *textured { 0 } else { word(e + 4 * w) & 0xFF_FFFF };
        self.face(material(uv.as_ref(), rgb, semi), corners);
    }

    fn pre_elem(
        &mut self,
        e: u32,
        cursor: u32,
        shape: (usize, u32, bool),
        semi: bool,
        group: usize,
        map: &HashMap<u32, (usize, u32, Option<u32>)>,
    ) {
        let (n, step, textured) = shape;
        let uv = textured.then(|| self.uvs(e + 8));
        let mut corners = Vec::with_capacity(n);
        for k in 0..n as u32 {
            let (part, vertex, normal) = match map.get(&(cursor + 8 + step * k)) {
                Some(&found) => found,
                None => {
                    let vertex = u32::from(half(e + 2 * k)) >> 2;
                    (self.part_of(vertex, group), vertex, None)
                }
            };
            let Some(mut c) = self.corner(part, vertex, normal) else {
                return;
            };
            if let Some((uvs, _, _)) = &uv {
                let (u, v) = uvs[k as usize];
                c.uv = [(f32::from(u) + 0.5) / 256.0, (f32::from(v) + 0.5) / 256.0];
            }
            corners.push(c);
        }
        let rgb = if textured { 0 } else { word(e + 8) & 0xFF_FFFF };
        self.face(material(uv.as_ref(), rgb, semi), corners);
    }

    fn stream(&mut self, stream: u32, parts: usize, skipped: &mut BTreeMap<u32, u32>) -> Result<(), String> {
        let mut pos = stream;
        let mut group = 0usize;
        let mut records = 0u32;
        let mut map: HashMap<u32, (usize, u32, Option<u32>)> = HashMap::new();
        let mut cursor = 0u32;
        let mut pre_ok = true;
        loop {
            if records > 4096 || pos.wrapping_sub(stream) > 4 << 20 {
                return Err("stream too long".to_string());
            }
            if !in_ram(pos, 4) {
                return Err("stream outside RAM".to_string());
            }
            let op = word(pos);
            pos += 4;
            if op == 0xFFFF_FFFF {
                break;
            }
            if op == 0xFFFF_FFFE {
                group += 1;
                continue;
            }
            records += 1;
            if !in_ram(pos, 8) {
                return Err("stream outside RAM".to_string());
            }
            let header = word(pos + 4);
            pos += 8;
            let count = header >> 16;
            let stride = header & 0xFFFF;
            let len = u64::from(count) * u64::from(stride) * 4;
            if len > 0x20_0000 || !in_ram(pos, len as u32) {
                return Err("record outside RAM".to_string());
            }
            let payload = pos;
            pos += len as u32;
            let part = group.min(parts - 1);
            let semi = op & 2 != 0;
            let base = op & !(0x2 | 0x8000 | 0x1_0000 | 0x2_0000);
            let elements = (0..count).map(|i| payload + i * stride * 4);
            if matches!(base, 0xC8 | 0x40C8 | 0xC0 | 0xC4) {
                for e in elements {
                    let vertex = ref_index(u32::from(half(e)));
                    let normal = ref_index(u32::from(half(e + 2)));
                    match base {
                        0xC8 => _ = map.insert(word(e + 4) & 0xFFFF, (part, vertex, Some(normal))),
                        0x40C8 => {
                            map.insert(u32::from(half(e + 4)) + 4, (part, vertex, Some(normal)));
                            map.insert(u32::from(half(e + 6)) + 4, (part, vertex, Some(normal)));
                        }
                        0xC0 => _ = map.insert(word(e + 8) & 0xFFFF, (part, vertex, Some(normal))),
                        _ => _ = map.insert(u32::from(half(e + 2)), (part, vertex, None)),
                    }
                }
                continue;
            }
            let layered = base & 0x4000 != 0;
            if let Some((n, size, step, textured)) = pre_layout(base & !0x4000) {
                if layered && !matches!(base, 0x4039 | 0x4079) {
                    pre_ok = false;
                }
                if !pre_ok {
                    *skipped.entry(op).or_insert(0) += 1;
                    continue;
                }
                let skip = if layered { size } else { 0 };
                for e in elements {
                    self.pre_elem(e, cursor + skip, (n, step, textured), semi, part, &map);
                    cursor += size + skip;
                }
                continue;
            }
            if op & 1 != 0 {
                pre_ok = false;
                *skipped.entry(op).or_insert(0) += 1;
                continue;
            }
            let shape = match layout(base) {
                Some(shape) => shape,
                None => {
                    *skipped.entry(op).or_insert(0) += 1;
                    continue;
                }
            };
            for e in elements {
                self.direct(&shape, e, part, semi);
            }
        }
        Ok(())
    }
}

impl Blob {
    fn view(&mut self, data: &[u8], target: Option<u32>) -> usize {
        while !self.data.len().is_multiple_of(4) {
            self.data.push(0);
        }
        let offset = self.data.len();
        self.data.extend_from_slice(data);
        let target = target.map_or(String::new(), |t| format!(r#","target":{t}"#));
        self.views.push(format!(r#"{{"buffer":0,"byteOffset":{offset},"byteLength":{}{target}}}"#, data.len()));
        self.views.len() - 1
    }

    fn accessor(&mut self, data: &[u8], target: Option<u32>, shape: (u32, usize, &str), bounds: &str) -> usize {
        let (component, count, kind) = shape;
        let view = self.view(data, target);
        self.accessors.push(format!(
            r#"{{"bufferView":{view},"componentType":{component},"count":{count},"type":"{kind}"{bounds}}}"#
        ));
        self.accessors.len() - 1
    }
}

fn container(json: &str, bin: &[u8]) -> Vec<u8> {
    let mut json = json.as_bytes().to_vec();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let mut bin = bin.to_vec();
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let total = 12 + 8 + json.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&json);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&bin);
    out
}

fn build(scene: &Scene) -> Result<Vec<u8>, String> {
    let parts = scene.locals.len();
    let mut blob = Blob::default();
    let mut materials = Vec::new();
    let mut textures = Vec::new();
    let mut images = Vec::new();
    for (mat, rgba) in scene.mats.iter().zip(&scene.textures) {
        let base = match rgba {
            Some(rgba) => {
                let png = encode_png(rgba)?;
                let view = blob.view(&png, None);
                images.push(format!(r#"{{"bufferView":{view},"mimeType":"image/png"}}"#));
                textures.push(format!(r#"{{"sampler":0,"source":{}}}"#, images.len() - 1));
                format!(r#""baseColorTexture":{{"index":{}}}"#, textures.len() - 1)
            }
            None => {
                let c = |shift: u32| f32::from(((mat.color >> shift) & 0xFF) as u8) / 255.0;
                format!(r#""baseColorFactor":[{},{},{},1]"#, c(0), c(8), c(16))
            }
        };
        let alpha = if mat.blend {
            r#","alphaMode":"BLEND""#
        } else if mat.tex.is_some() {
            r#","alphaMode":"MASK","alphaCutoff":0.5"#
        } else {
            ""
        };
        materials.push(format!(
            r#"{{"pbrMetallicRoughness":{{{base},"metallicFactor":0,"roughnessFactor":1}}{alpha},"doubleSided":true}}"#
        ));
    }

    let mut primitives = Vec::new();
    for (material, corners) in scene.prims.iter().enumerate() {
        let mut min = [f32::MAX; 3];
        let mut max = [f32::MIN; 3];
        for c in corners {
            min = std::array::from_fn(|k| min[k].min(c.pos[k]));
            max = std::array::from_fn(|k| max[k].max(c.pos[k]));
        }
        let count = corners.len();
        let bounds = format!(r#","min":[{}],"max":[{}]"#, nums(&min), nums(&max));
        let position = blob.accessor(&pack(corners, |c| c.pos.to_vec()), Some(34962), (5126, count, "VEC3"), &bounds);
        let normal = blob.accessor(&pack(corners, |c| c.nor.to_vec()), Some(34962), (5126, count, "VEC3"), "");
        let uv = blob.accessor(&pack(corners, |c| c.uv.to_vec()), Some(34962), (5126, count, "VEC2"), "");
        let joints: Vec<u8> = corners.iter().flat_map(|c| [c.joint, 0, 0, 0]).collect();
        let joints = blob.accessor(&joints, Some(34962), (5121, count, "VEC4"), "");
        let weights = pack(corners, |_| vec![1.0, 0.0, 0.0, 0.0]);
        let weights = blob.accessor(&weights, Some(34962), (5126, count, "VEC4"), "");
        let indices: Vec<u8> = (0..count as u32).flat_map(u32::to_le_bytes).collect();
        let indices = blob.accessor(&indices, Some(34963), (5125, count, "SCALAR"), "");
        primitives.push(format!(
            r#"{{"attributes":{{"POSITION":{position},"NORMAL":{normal},"TEXCOORD_0":{uv},"JOINTS_0":{joints},"WEIGHTS_0":{weights}}},"indices":{indices},"material":{material}}}"#
        ));
    }

    let mut inverse = Vec::with_capacity(parts * 16);
    for world in &scene.worlds {
        inverse.extend_from_slice(&column_major(&invert(world)?));
    }
    let inverse_bytes: Vec<u8> = inverse.iter().flat_map(|f| f.to_le_bytes()).collect();
    let ibm = blob.accessor(&inverse_bytes, None, (5126, parts, "MAT4"), "");
    while blob.data.len() % 4 != 0 {
        blob.data.push(0);
    }

    let mut nodes = Vec::new();
    let roots: Vec<String> = (0..parts).filter(|&p| scene.parents[p].is_none()).map(|p| (p + 1).to_string()).collect();
    nodes.push(format!(
        r#"{{"name":"psx_axes","matrix":[1,0,0,0,0,-1,0,0,0,0,-1,0,0,0,0,1],"children":[{}]}}"#,
        roots.join(",")
    ));
    for p in 0..parts {
        let children: Vec<String> =
            (0..parts).filter(|&c| scene.parents[c] == Some(p)).map(|c| (c + 1).to_string()).collect();
        let children =
            if children.is_empty() { String::new() } else { format!(r#","children":[{}]"#, children.join(",")) };
        nodes.push(format!(
            r#"{{"name":"part_{p:02}","matrix":[{}]{children}}}"#,
            nums(&column_major(&scene.locals[p]))
        ));
    }
    nodes.push(r#"{"name":"mesh","mesh":0,"skin":0}"#.to_string());
    let joints: Vec<String> = (1..=parts).map(|n| n.to_string()).collect();

    let mut json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0,{}]}}],"nodes":[{}],"meshes":[{{"primitives":[{}]}}],"skins":[{{"inverseBindMatrices":{ibm},"joints":[{}]}}],"materials":[{}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{}],"accessors":[{}]"#,
        parts + 1,
        nodes.join(","),
        primitives.join(","),
        joints.join(","),
        materials.join(","),
        blob.data.len(),
        blob.views.join(","),
        blob.accessors.join(",")
    );
    if !images.is_empty() {
        json.push_str(&format!(
            r#","samplers":[{{"magFilter":9728,"minFilter":9728,"wrapS":33071,"wrapT":33071}}],"textures":[{}],"images":[{}]"#,
            textures.join(","),
            images.join(",")
        ));
    }
    json.push('}');
    Ok(container(&json, &blob.data))
}

fn collect(object: u32, pose: bool) -> Result<Scene, String> {
    if !in_ram(object, 0x34) {
        return Err("object outside RAM".to_string());
    }
    let source = word(object + 0x10);
    if !in_ram(source, 0x24) {
        return Err("source outside RAM".to_string());
    }
    let parts = word(source + 0x0C);
    if parts == 0 || parts > 256 {
        return Err(format!("unsupported part count {parts}"));
    }
    let counts = word(source + 0x10);
    let verts = word(source + 0x14);
    let normals = word(source + 0x18);
    let skeleton = word(source + 0x1C);
    let stream = word(source + 0x20);
    if !in_ram(skeleton, parts * 0x24) {
        return Err("skeleton outside RAM".to_string());
    }
    let coords = word(object + 4);
    if pose && !in_ram(coords, parts * 0x50) {
        return Err("coordinates outside RAM".to_string());
    }
    if verts == 0 || !in_ram(verts, 8) {
        return Err("no vertices".to_string());
    }
    let n = parts as usize;
    let mut locals = Vec::with_capacity(n);
    let mut parents = Vec::with_capacity(n);
    for i in 0..parts {
        let bone = skeleton + i * 0x24;
        locals.push(read_matrix(if pose { coords + i * 0x50 + 4 } else { bone }));
        let parent = word(bone + 0x20) as i32;
        parents.push((parent >= 0 && (parent as u32) < parts && parent as u32 != i).then_some(parent as usize));
    }
    let mut worlds: Vec<Option<M>> = vec![None; n];
    for _ in 0..=n {
        for i in 0..n {
            if worlds[i].is_some() {
                continue;
            }
            match parents[i] {
                None => worlds[i] = Some(locals[i]),
                Some(p) => {
                    if let Some(w) = worlds[p] {
                        worlds[i] = Some(mul(&w, &locals[i]));
                    }
                }
            }
        }
    }
    let worlds: Vec<M> = worlds.into_iter().collect::<Option<_>>().ok_or_else(|| "cyclic skeleton".to_string())?;

    let mut ranges = Vec::new();
    if counts != 0 && in_ram(counts, parts * 4) {
        let mut total = 0u32;
        for i in 0..parts {
            total = total.checked_add(word(counts + i * 4)).ok_or_else(|| "vertex count overflow".to_string())?;
            ranges.push(total);
        }
        if !in_ram(verts, total * 8) {
            return Err("vertices outside RAM".to_string());
        }
    }

    let mut walk = Walk {
        worlds: &worlds,
        verts,
        normals,
        ranges,
        tpage_off: i16::from(word(object + 0x24) as u8 as i8) as u16,
        clut_off: (i16::from((word(object + 0x24) >> 8) as u8 as i8) * 64) as u16,
        mats: Vec::new(),
        prims: Vec::new(),
        faces: 0,
    };
    let mut skipped = BTreeMap::new();
    walk.stream(stream, n, &mut skipped)?;
    if walk.faces == 0 {
        return Err("no faces decoded".to_string());
    }
    let textures = read_vram(|vram| {
        walk.mats.iter().map(|m| m.tex.map(|(tpage, clut)| decode_texture(vram, tpage, clut))).collect::<Vec<_>>()
    })
    .unwrap_or_else(|| walk.mats.iter().map(|_| None).collect());
    let skipped = skipped.iter().map(|(op, n)| format!("{op:X}x{n}")).collect::<Vec<_>>().join(" ");
    let (mats, prims, faces) = (walk.mats, walk.prims, walk.faces);
    Ok(Scene { locals, worlds, parents, mats, textures, prims, faces, skipped })
}

fn write(path: &Path, scene: &Scene) -> Result<(), String> {
    let glb = build(scene)?;
    let dir = path.parent().ok_or_else(|| "path without folder".to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("glb.tmp");
    std::fs::write(&tmp, glb).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

pub fn dump(object: u32, key: u64, palette: u32, pose: bool) {
    let name = if palette == 0 { format!("{key:016x}.glb") } else { format!("{key:016x}-{palette:04x}.glb") };
    let path = crate::paths::user_dir().join("dumps").join("models").join(name);
    match collect(object, pose) {
        Ok(scene) => {
            std::thread::spawn(move || match write(&path, &scene) {
                Ok(()) => {
                    let skipped =
                        if scene.skipped.is_empty() { String::new() } else { format!(" skipped {}", scene.skipped) };
                    eprintln!(
                        "[models] dumped {} parts {} faces {} materials {}{skipped}",
                        path.display(),
                        scene.locals.len(),
                        scene.faces,
                        scene.mats.len()
                    );
                }
                Err(e) => eprintln!("[models] dump of {} failed: {e}", path.display()),
            });
        }
        Err(e) => eprintln!("[models] dump of {key:016x} failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texel_4bit_uses_clut() {
        let mut vram = Vram::default();
        vram.set(65, 2, 0x0030);
        vram.set(19, 1, 0x7C00);
        assert_eq!(texel(&vram, 1, 0x0041, 5, 2), [0, 0, 255, 255]);
    }

    #[test]
    fn container_is_aligned() {
        let glb = container("{}", &[1, 2, 3]);
        let total = u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize;
        let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let bin_at = 20 + json_len;
        let bin_len = u32::from_le_bytes(glb[bin_at..bin_at + 4].try_into().unwrap()) as usize;
        assert_eq!(total, glb.len());
        assert_eq!(total % 4, 0);
        assert_eq!(json_len % 4, 0);
        assert_eq!(bin_len % 4, 0);
        assert_eq!(bin_at + 8 + bin_len, total);
    }
}
