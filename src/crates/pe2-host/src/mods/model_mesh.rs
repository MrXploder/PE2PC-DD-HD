use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use serde::Deserialize;

use super::models::{in_ram, word};
use super::{Picture, decode_png};

pub struct Bone {
    pub rotation: [[f32; 3]; 3],
    pub translation: [f32; 3],
    pub parent: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
    pub parts: [u8; 4],
    pub weights: [f32; 4],
}

#[path = "model_surface.rs"]
mod model_surface;

pub struct Mesh {
    surface: model_surface::Surface,
    pub phase2: bool,
    pub day_profile: Vec<u8>,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub inverse_bind: Vec<[[f32; 4]; 3]>,
    pub texture: Picture,
    pub normal_map: Option<Picture>,
    pub material_map: Option<Picture>,
    pub normal_scale: f32,
    pub source: PathBuf,
    pub joint_nodes: Vec<(usize, usize)>,
    pub axes: [f32; 3],
    pub scale: f32,
    pub parents: Vec<usize>,
    pub rest: Vec<[f32; 3]>,
}

type V3 = [f64; 3];
type M3 = [[f64; 3]; 3];
type M4 = [[f64; 4]; 4];

const AXES: [V3; 4] = [[1.0, 1.0, 1.0], [1.0, -1.0, -1.0], [-1.0, 1.0, -1.0], [-1.0, -1.0, 1.0]];

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Gltf {
    nodes: Vec<Node>,
    skins: Vec<Skin>,
    meshes: Vec<GltfMesh>,
    materials: Vec<Material>,
    textures: Vec<Texture>,
    images: Vec<Image>,
    accessors: Vec<Accessor>,
    buffer_views: Vec<BufferView>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Node {
    name: Option<String>,
    children: Vec<usize>,
    matrix: Option<[f64; 16]>,
    translation: Option<[f64; 3]>,
    rotation: Option<[f64; 4]>,
    scale: Option<[f64; 3]>,
    mesh: Option<usize>,
    skin: Option<usize>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Skin {
    joints: Vec<usize>,
    inverse_bind_matrices: Option<usize>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct GltfMesh {
    primitives: Vec<Primitive>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Primitive {
    attributes: HashMap<String, usize>,
    indices: Option<usize>,
    material: Option<usize>,
    mode: Option<u32>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Material {
    double_sided: bool,
    pbr_metallic_roughness: Option<Pbr>,
    normal_texture: Option<NormalTextureRef>,
    extras: Option<serde_json::Value>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct NormalTextureRef {
    index: usize,
    scale: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Pbr {
    base_color_texture: Option<TextureRef>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TextureRef {
    index: usize,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Texture {
    source: Option<usize>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Image {
    buffer_view: Option<usize>,
    mime_type: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Accessor {
    buffer_view: Option<usize>,
    byte_offset: usize,
    component_type: u32,
    normalized: bool,
    count: usize,
    #[serde(rename = "type")]
    kind: String,
    sparse: Option<serde_json::Value>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct BufferView {
    byte_offset: usize,
    byte_length: usize,
    byte_stride: Option<usize>,
}

struct Data {
    values: Vec<f64>,
    comps: usize,
    ctype: u32,
    normalized: bool,
}

struct Association {
    parts: Vec<usize>,
    axes: V3,
    scale: f64,
    error: f64,
    named: bool,
}

fn item<'a, T>(list: &'a [T], index: usize, what: &str) -> Result<&'a T, String> {
    list.get(index).ok_or_else(|| format!("{what} {index} out of range"))
}

fn split_glb(glb: &[u8]) -> Result<(&[u8], &[u8]), String> {
    if glb.len() < 12 || &glb[0..4] != b"glTF" {
        return Err("not a GLB file".to_string());
    }
    let version = u32::from_le_bytes([glb[4], glb[5], glb[6], glb[7]]);
    if version != 2 {
        return Err(format!("GLB version {version} not supported"));
    }
    let mut json: Option<&[u8]> = None;
    let mut bin: &[u8] = &[];
    let mut at = 12usize;
    while at + 8 <= glb.len() {
        let len = u32::from_le_bytes([glb[at], glb[at + 1], glb[at + 2], glb[at + 3]]) as usize;
        let kind = u32::from_le_bytes([glb[at + 4], glb[at + 5], glb[at + 6], glb[at + 7]]);
        let end = (at + 8).checked_add(len).filter(|&e| e <= glb.len()).ok_or("GLB chunk out of range")?;
        let data = &glb[at + 8..end];
        match kind {
            0x4E4F_534A if json.is_none() => json = Some(data),
            0x004E_4942 if bin.is_empty() => bin = data,
            _ => {}
        }
        at = end.checked_add(3).ok_or("GLB chunk out of range")? & !3;
    }
    Ok((json.ok_or("GLB without JSON chunk")?, bin))
}

fn component_size(ctype: u32) -> Result<usize, String> {
    match ctype {
        5120 | 5121 => Ok(1),
        5122 | 5123 => Ok(2),
        5125 | 5126 => Ok(4),
        _ => Err(format!("component type {ctype} not supported")),
    }
}

fn component(ctype: u32, b: &[u8]) -> f64 {
    match ctype {
        5120 => f64::from(b[0] as i8),
        5121 => f64::from(b[0]),
        5122 => f64::from(i16::from_le_bytes([b[0], b[1]])),
        5123 => f64::from(u16::from_le_bytes([b[0], b[1]])),
        5125 => f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        _ => f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
    }
}

fn view_bytes<'a>(g: &Gltf, bin: &'a [u8], index: usize) -> Result<(&'a [u8], Option<usize>), String> {
    let view = item(&g.buffer_views, index, "bufferView")?;
    let end = view.byte_offset.checked_add(view.byte_length).ok_or("bufferView out of range")?;
    let bytes = bin.get(view.byte_offset..end).ok_or("bufferView out of range")?;
    Ok((bytes, view.byte_stride))
}

fn read(g: &Gltf, bin: &[u8], index: usize) -> Result<Data, String> {
    let acc = item(&g.accessors, index, "accessor")?;
    if acc.sparse.is_some() {
        return Err(format!("accessor {index}: sparse not supported"));
    }
    let comps = match acc.kind.as_str() {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" | "MAT2" => 4,
        "MAT3" => 9,
        "MAT4" => 16,
        other => return Err(format!("accessor {index}: type {other} not supported")),
    };
    let size = component_size(acc.component_type)?;
    let elem = comps * size;
    let view = acc.buffer_view.ok_or_else(|| format!("accessor {index}: no bufferView"))?;
    let (bytes, stride) = view_bytes(g, bin, view)?;
    let stride = stride.unwrap_or(elem);
    if stride < elem {
        return Err(format!("accessor {index}: stride too small"));
    }
    if acc.count > 0 {
        let last = (acc.count - 1)
            .checked_mul(stride)
            .and_then(|o| o.checked_add(acc.byte_offset))
            .and_then(|o| o.checked_add(elem))
            .ok_or_else(|| format!("accessor {index}: out of range"))?;
        if last > bytes.len() {
            return Err(format!("accessor {index}: out of range"));
        }
    }
    let mut values = Vec::with_capacity(acc.count * comps);
    for i in 0..acc.count {
        let start = acc.byte_offset + i * stride;
        let chunk = &bytes[start..start + elem];
        for c in 0..comps {
            values.push(component(acc.component_type, &chunk[c * size..(c + 1) * size]));
        }
    }
    Ok(Data { values, comps, ctype: acc.component_type, normalized: acc.normalized })
}

impl Data {
    fn count(&self) -> usize {
        self.values.len() / self.comps
    }

    fn unit(&self, what: &str) -> Result<Vec<f64>, String> {
        match (self.ctype, self.normalized) {
            (5126, _) => Ok(self.values.clone()),
            (5121, true) => Ok(self.values.iter().map(|v| v / 255.0).collect()),
            (5123, true) => Ok(self.values.iter().map(|v| v / 65535.0).collect()),
            _ => Err(format!("{what}: component type {} not supported", self.ctype)),
        }
    }
}

fn identity() -> M4 {
    [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]
}

fn mul4(a: &M4, b: &M4) -> M4 {
    let mut r = [[0.0; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            for k in 0..4 {
                r[i][j] += a[i][k] * b[k][j];
            }
        }
    }
    r
}

fn from_columns(m: &[f64]) -> M4 {
    let mut r = [[0.0; 4]; 4];
    for c in 0..4 {
        for row in 0..4 {
            r[row][c] = m[c * 4 + row];
        }
    }
    r
}

fn local(node: &Node) -> Result<M4, String> {
    if let Some(m) = &node.matrix {
        return Ok(from_columns(m));
    }
    let t = node.translation.unwrap_or([0.0; 3]);
    let s = node.scale.unwrap_or([1.0; 3]);
    let [x, y, z, w] = node.rotation.unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let norm = (x * x + y * y + z * z + w * w).sqrt();
    if norm.is_nan() || norm <= 0.0 {
        return Err("node with zero quaternion".to_string());
    }
    let (x, y, z, w) = (x / norm, y / norm, z / norm, w / norm);
    let r: M3 = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let mut m = identity();
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] = r[i][j] * s[j];
        }
        m[i][3] = t[i];
    }
    Ok(m)
}

fn node_worlds(nodes: &[Node]) -> Result<Vec<M4>, String> {
    let mut parent: Vec<Option<usize>> = vec![None; nodes.len()];
    for (i, node) in nodes.iter().enumerate() {
        for &c in &node.children {
            let slot = parent.get_mut(c).ok_or("node child out of range")?;
            if slot.is_some() {
                return Err(format!("node {c} has several parents"));
            }
            *slot = Some(i);
        }
    }
    let locals = nodes.iter().map(local).collect::<Result<Vec<M4>, String>>()?;
    (0..nodes.len())
        .map(|i| {
            let mut m = locals[i];
            let mut cur = i;
            let mut steps = 0;
            while let Some(p) = parent[cur] {
                m = mul4(&locals[p], &m);
                cur = p;
                steps += 1;
                if steps > nodes.len() {
                    return Err("node hierarchy with a cycle".to_string());
                }
            }
            Ok(m)
        })
        .collect()
}

fn rest_worlds(bones: &[Bone]) -> Result<Vec<(M3, V3)>, String> {
    let n = bones.len();
    let mut out: Vec<Option<(M3, V3)>> = vec![None; n];
    for start in 0..n {
        let mut chain: Vec<usize> = Vec::new();
        let mut cur = start;
        loop {
            if out[cur].is_some() {
                break;
            }
            if chain.len() > n {
                return Err("skeleton with a cycle".to_string());
            }
            chain.push(cur);
            let p = bones[cur].parent;
            if p >= n {
                return Err(format!("part {cur}: parent {p} out of range"));
            }
            if p == cur {
                break;
            }
            cur = p;
        }
        while let Some(i) = chain.pop() {
            let bone = &bones[i];
            let rot: M3 = bone.rotation.map(|row| row.map(f64::from));
            let t: V3 = bone.translation.map(f64::from);
            if bone.parent == i {
                out[i] = Some((rot, t));
                continue;
            }
            let Some((pr, pt)) = out[bone.parent] else {
                return Err(format!("part {i}: parent without rest pose"));
            };
            let mut r = [[0.0; 3]; 3];
            let mut tt = pt;
            for a in 0..3 {
                for b in 0..3 {
                    for k in 0..3 {
                        r[a][b] += pr[a][k] * rot[k][b];
                    }
                    tt[a] += pr[a][b] * t[b];
                }
            }
            out[i] = Some((r, tt));
        }
    }
    out.into_iter().map(|o| o.ok_or_else(|| "skeleton without rest pose".to_string())).collect()
}

fn scaled(d: &V3, g: &V3) -> V3 {
    [d[0] * g[0], d[1] * g[1], d[2] * g[2]]
}

fn dist(a: &V3, b: &V3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn fit(g: &[V3], p: &[V3]) -> Option<(V3, f64, f64)> {
    let den: f64 = g.iter().map(|v| v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sum();
    if den.is_nan() || den <= 0.0 {
        return None;
    }
    let mut best: Option<(V3, f64, f64)> = None;
    for d in AXES {
        let num: f64 = g
            .iter()
            .zip(p)
            .map(|(a, b)| {
                let r = scaled(&d, a);
                r[0] * b[0] + r[1] * b[1] + r[2] * b[2]
            })
            .sum();
        let s = num / den;
        if s.is_nan() || s <= 0.0 {
            continue;
        }
        let err = g.iter().zip(p).map(|(a, b)| dist(&scaled(&d, a).map(|x| x * s), b)).fold(0.0, f64::max);
        if best.is_none_or(|(_, _, e)| err < e) {
            best = Some((d, s, err));
        }
    }
    best
}

fn nearest(g: &[V3], d: &V3, s: f64, parts: &[V3]) -> (Vec<usize>, f64) {
    let mut worst: f64 = 0.0;
    let mut idx = Vec::with_capacity(g.len());
    for v in g {
        let q = scaled(d, v).map(|x| x * s);
        let mut best = (0usize, f64::INFINITY);
        for (i, p) in parts.iter().enumerate() {
            let e = dist(&q, p);
            if e < best.1 {
                best = (i, e);
            }
        }
        worst = worst.max(best.1);
        idx.push(best.0);
    }
    (idx, worst)
}

fn associate(names: &[Option<&str>], g: &[V3], parts: &[V3]) -> Result<Association, String> {
    let numbers: Option<Vec<usize>> = names
        .iter()
        .map(|n| {
            let digits = n.as_ref()?.strip_prefix("part_")?;
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            digits.parse::<usize>().ok()
        })
        .collect();
    if let Some(numbers) = numbers {
        let mut seen = HashSet::new();
        for &n in &numbers {
            if n >= parts.len() {
                return Err(format!("part_{n:02} out of range"));
            }
            if !seen.insert(n) {
                return Err(format!("part_{n:02} repeated"));
            }
        }
        let p: Vec<V3> = numbers.iter().map(|&n| parts[n]).collect();
        let (axes, scale, error) = fit(g, &p).ok_or("no axes and scale fit the joints")?;
        if error > 2.0 {
            return Err(format!("joint positions differ from the skeleton by {error:.3}"));
        }
        return Ok(Association { parts: numbers, axes, scale, error, named: true });
    }
    let mut best: Option<Association> = None;
    let mut best_error = f64::INFINITY;
    for d in AXES {
        for start in [1.0, 1000.0] {
            let (first, _) = nearest(g, &d, start, parts);
            let matched: Vec<V3> = first.iter().map(|&i| parts[i]).collect();
            let den: f64 = g.iter().map(|v| v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sum();
            let num: f64 = g
                .iter()
                .zip(&matched)
                .map(|(a, b)| {
                    let r = scaled(&d, a);
                    r[0] * b[0] + r[1] * b[1] + r[2] * b[2]
                })
                .sum();
            let mut scales = vec![start];
            if den > 0.0 && num > 0.0 {
                scales.push(num / den);
            }
            for scale in scales {
                let (idx, error) = nearest(g, &d, scale, parts);
                best_error = best_error.min(error);
                let distinct = idx.iter().collect::<HashSet<_>>().len() == idx.len();
                if distinct && idx.len() == parts.len() && error <= 2.0 && best.as_ref().is_none_or(|b| error < b.error)
                {
                    best = Some(Association { parts: idx, axes: d, scale, error, named: false });
                }
            }
        }
    }
    best.ok_or_else(|| {
        format!(
            "no joint-to-part match by position (best error {best_error:.3}; {} joints, {} parts)",
            g.len(),
            parts.len()
        )
    })
}

fn rotation_of(m: &M4) -> M3 {
    let mut r = [[0.0; 3]; 3];
    for c in 0..3 {
        let len = (m[0][c].powi(2) + m[1][c].powi(2) + m[2][c].powi(2)).sqrt();
        for row in 0..3 {
            r[row][c] = if len > 0.0 { m[row][c] / len } else { 0.0 };
        }
    }
    r
}

fn apply(m: &M4, v: &V3, w: f64) -> V3 {
    let mut r = [0.0; 3];
    for i in 0..3 {
        r[i] = m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2] + m[i][3] * w;
    }
    r
}

fn attribute(g: &Gltf, bin: &[u8], prim: &Primitive, name: &str) -> Result<Data, String> {
    let index = prim.attributes.get(name).ok_or_else(|| format!("primitive without {name}"))?;
    read(g, bin, *index)
}

fn png_texture(g: &Gltf, bin: &[u8], texture_index: usize, alpha: bool) -> Result<Picture, String> {
    let source = item(&g.textures, texture_index, "texture")?.source.ok_or("texture without source")?;
    let image = item(&g.images, source, "image")?;
    if image.mime_type.as_deref().is_some_and(|m| m != "image/png") {
        return Err("only PNG textures are supported".to_string());
    }
    let (png, _) = view_bytes(g, bin, image.buffer_view.ok_or("image without bufferView")?)?;
    decode_png(png, alpha)
}

fn tangents(pos: &[f64], nor: &[f64], uvs: &[f64], indices: &[u32]) -> Vec<f64> {
    let n = pos.len() / 3;
    let mut along_u = vec![[0.0f64; 3]; n];
    let mut along_v = vec![[0.0f64; 3]; n];
    for tri in indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| i as usize);
        let e1: V3 = [0, 1, 2].map(|k| pos[b * 3 + k] - pos[a * 3 + k]);
        let e2: V3 = [0, 1, 2].map(|k| pos[c * 3 + k] - pos[a * 3 + k]);
        let (du1, dv1) = (uvs[b * 2] - uvs[a * 2], uvs[b * 2 + 1] - uvs[a * 2 + 1]);
        let (du2, dv2) = (uvs[c * 2] - uvs[a * 2], uvs[c * 2 + 1] - uvs[a * 2 + 1]);
        let det = du1 * dv2 - du2 * dv1;
        if det.abs() < 1e-12 {
            continue;
        }
        let u: V3 = [0, 1, 2].map(|k| (e1[k] * dv2 - e2[k] * dv1) / det);
        let v: V3 = [0, 1, 2].map(|k| (e2[k] * du1 - e1[k] * du2) / det);
        for i in [a, b, c] {
            for k in 0..3 {
                along_u[i][k] += u[k];
                along_v[i][k] += v[k];
            }
        }
    }
    along_u
        .iter()
        .zip(&along_v)
        .zip(nor.as_chunks::<3>().0)
        .flat_map(|((u, v), nn)| {
            let d = nn[0] * u[0] + nn[1] * u[1] + nn[2] * u[2];
            let t: V3 = [0, 1, 2].map(|k| u[k] - nn[k] * d);
            let len = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
            let t = if len > 1e-12 { t.map(|x| x / len) } else { [0.0; 3] };
            let cross = [nn[1] * t[2] - nn[2] * t[1], nn[2] * t[0] - nn[0] * t[2], nn[0] * t[1] - nn[1] * t[0]];
            let up = cross[0] * v[0] + cross[1] * v[1] + cross[2] * v[2];
            [t[0], t[1], t[2], if up > 0.0 { -1.0 } else { 1.0 }]
        })
        .collect()
}

pub fn parse(glb: &[u8], bones: &[Bone]) -> Result<(Mesh, String), String> {
    let (json, bin) = split_glb(glb)?;
    let g: Gltf = serde_json::from_slice(json).map_err(|e| format!("JSON: {e}"))?;
    if bones.is_empty() || bones.len() > 256 {
        return Err(format!("skeleton with {} parts", bones.len()));
    }

    let mesh_nodes: Vec<&Node> = g.nodes.iter().filter(|n| n.mesh.is_some()).collect();
    let [node] = mesh_nodes.as_slice() else {
        return Err(format!("{} nodes with a mesh, expected 1", mesh_nodes.len()));
    };
    let skin = item(&g.skins, node.skin.ok_or("mesh node without skin")?, "skin")?;
    let gltf_mesh = item(&g.meshes, node.mesh.unwrap_or(usize::MAX), "mesh")?;
    let worlds = node_worlds(&g.nodes)?;

    let rest = rest_worlds(bones)?;
    let part_positions: Vec<V3> = rest.iter().map(|(_, t)| *t).collect();

    let joint_worlds: Vec<M4> =
        skin.joints.iter().map(|&j| item(&worlds, j, "joint node").copied()).collect::<Result<_, _>>()?;
    let joint_names: Vec<Option<&str>> = skin
        .joints
        .iter()
        .map(|&j| item(&g.nodes, j, "joint node").map(|n| n.name.as_deref()))
        .collect::<Result<_, _>>()?;
    let joint_positions: Vec<V3> = joint_worlds.iter().map(|m| [m[0][3], m[1][3], m[2][3]]).collect();

    let assoc = associate(&joint_names, &joint_positions, &part_positions)?;
    let d = assoc.axes;

    for (j, &p) in assoc.parts.iter().enumerate() {
        let r = rotation_of(&joint_worlds[j]);
        let target = rest[p].0;
        for a in 0..3 {
            for b in 0..3 {
                if (r[a][b] * d[a] * d[b] - target[a][b]).abs() > 1e-3 {
                    return Err(format!("part {p}: rest rotation differs from the skeleton"));
                }
            }
        }
    }

    let ibms: Vec<M4> = match skin.inverse_bind_matrices {
        Some(i) => {
            let data = read(&g, bin, i)?;
            if data.comps != 16 || data.ctype != 5126 || data.count() != skin.joints.len() {
                return Err("inverseBindMatrices do not match the joints".to_string());
            }
            data.values.as_chunks::<16>().0.iter().map(|m| from_columns(m)).collect()
        }
        None => vec![identity(); skin.joints.len()],
    };
    let skin_matrices: Vec<M4> = joint_worlds.iter().zip(&ibms).map(|(w, i)| mul4(w, i)).collect();

    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut max_dropped: f64 = 0.0;
    let mut textures: HashSet<usize> = HashSet::new();
    let mut normal_maps: HashSet<Option<usize>> = HashSet::new();
    let mut material_maps: HashSet<Option<usize>> = HashSet::new();
    let mut all_tangents = true;
    let mut generated_tangents = false;
    let mut normal_scale: Option<f64> = None;
    let mut double_sided = false;
    if gltf_mesh.primitives.is_empty() {
        return Err("mesh without primitives".to_string());
    }
    for prim in &gltf_mesh.primitives {
        if prim.mode.unwrap_or(4) != 4 {
            return Err("only triangle lists are supported".to_string());
        }
        let material = item(&g.materials, prim.material.ok_or("primitive without material")?, "material")?;
        let texture = material
            .pbr_metallic_roughness
            .as_ref()
            .and_then(|p| p.base_color_texture.as_ref())
            .ok_or("material without base colour texture")?;
        textures.insert(texture.index);
        double_sided |= material.double_sided;
        normal_maps.insert(material.normal_texture.as_ref().map(|t| t.index));
        material_maps.insert(
            material
                .extras
                .as_ref()
                .and_then(|e| e.get("pe2MaterialMap"))
                .and_then(|t| t.get("index"))
                .and_then(|i| i.as_u64())
                .map(|i| i as usize),
        );
        if normal_scale.is_none() {
            normal_scale = material.normal_texture.as_ref().map(|t| t.scale.unwrap_or(1.0));
        }
        let pos = attribute(&g, bin, prim, "POSITION")?;
        let nor = attribute(&g, bin, prim, "NORMAL")?;
        let tex = attribute(&g, bin, prim, "TEXCOORD_0")?;
        if pos.comps != 3 || pos.ctype != 5126 || nor.comps != 3 || nor.ctype != 5126 || tex.comps != 2 {
            return Err("POSITION, NORMAL or TEXCOORD_0 with an unexpected format".to_string());
        }
        let n = pos.count();
        if nor.count() != n || tex.count() != n {
            return Err("attributes with different counts".to_string());
        }
        let uvs = tex.unit("TEXCOORD_0")?;
        let local_indices: Vec<u32> = match prim.indices {
            Some(i) => {
                let data = read(&g, bin, i)?;
                if data.comps != 1 || !matches!(data.ctype, 5121 | 5123 | 5125) {
                    return Err("indices with an unexpected format".to_string());
                }
                data.values.iter().map(|&v| v as u32).collect()
            }
            None => (0..u32::try_from(n).map_err(|_| "too many vertices")?).collect(),
        };
        if !local_indices.len().is_multiple_of(3) {
            return Err("index count is not a multiple of 3".to_string());
        }
        if let Some(i) = local_indices.iter().find(|&&i| i as usize >= n) {
            return Err(format!("index {i} out of range"));
        }
        let tan = if prim.attributes.contains_key("TANGENT") {
            let t = attribute(&g, bin, prim, "TANGENT")?;
            if t.comps != 4 || t.ctype != 5126 || t.count() != n {
                return Err("TANGENT with an unexpected format".to_string());
            }
            Some(t.values)
        } else if material.normal_texture.is_some() {
            generated_tangents = true;
            Some(tangents(&pos.values, &nor.values, &uvs, &local_indices))
        } else {
            None
        };
        all_tangents &= tan.is_some();
        let mut sets: Vec<(Data, Vec<f64>)> = Vec::new();
        for k in 0.. {
            let jn = format!("JOINTS_{k}");
            let wn = format!("WEIGHTS_{k}");
            match (prim.attributes.contains_key(&jn), prim.attributes.contains_key(&wn)) {
                (false, false) => break,
                (true, true) => {}
                _ => return Err(format!("{jn} and {wn} do not come together")),
            }
            let joints = attribute(&g, bin, prim, &jn)?;
            let weights = attribute(&g, bin, prim, &wn)?;
            if joints.comps != 4 || weights.comps != 4 || joints.count() != n || weights.count() != n {
                return Err(format!("{jn} or {wn} with an unexpected format"));
            }
            if joints.ctype != 5121 && joints.ctype != 5123 {
                return Err(format!("{jn}: component type {} not supported", joints.ctype));
            }
            sets.push((joints, weights.unit(&wn)?));
        }
        if sets.is_empty() {
            return Err("primitive without JOINTS_0".to_string());
        }

        let base = u32::try_from(vertices.len()).map_err(|_| "too many vertices")?;
        for v in 0..n {
            let mut influences: Vec<(usize, f64)> = Vec::new();
            for (joints, weights) in &sets {
                for c in 0..4 {
                    let w = weights[v * 4 + c];
                    if w > 0.0 {
                        let j = joints.values[v * 4 + c] as usize;
                        if j >= skin.joints.len() {
                            return Err(format!("vertex {v}: joint {j} out of range"));
                        }
                        influences.push((j, w));
                    }
                }
            }
            let total: f64 = influences.iter().map(|(_, w)| w).sum();
            if total.is_nan() || total <= 0.0 {
                return Err(format!("vertex {v}: weights add up to zero"));
            }
            let p0: V3 = [pos.values[v * 3], pos.values[v * 3 + 1], pos.values[v * 3 + 2]];
            let n0: V3 = [nor.values[v * 3], nor.values[v * 3 + 1], nor.values[v * 3 + 2]];
            let mut p = [0.0; 3];
            let mut nn = [0.0; 3];
            let mut tt = [0.0; 3];
            let t0: V3 = tan.as_ref().map_or([0.0; 3], |t| [t[v * 4], t[v * 4 + 1], t[v * 4 + 2]]);
            let tw = tan.as_ref().map_or(0.0, |t| t[v * 4 + 3]);
            for &(j, w) in &influences {
                let q = apply(&skin_matrices[j], &p0, 1.0);
                let r = apply(&skin_matrices[j], &n0, 0.0);
                let s = apply(&skin_matrices[j], &t0, 0.0);
                for a in 0..3 {
                    p[a] += w / total * q[a];
                    nn[a] += w / total * r[a];
                    tt[a] += w / total * s[a];
                }
            }
            influences.sort_by(|a, b| b.1.total_cmp(&a.1));
            let kept: f64 = influences.iter().take(4).map(|(_, w)| w).sum();
            max_dropped = max_dropped.max((total - kept) / total);
            let mut parts = [0u8; 4];
            let mut weights = [0f32; 4];
            for (slot, &(j, w)) in influences.iter().take(4).enumerate() {
                parts[slot] = u8::try_from(assoc.parts[j]).map_err(|_| "part index above 255")?;
                weights[slot] = (w / kept) as f32;
            }
            let position = scaled(&d, &p).map(|x| (x * assoc.scale) as f32);
            let len = (nn[0] * nn[0] + nn[1] * nn[1] + nn[2] * nn[2]).sqrt();
            let normal = scaled(&d, &nn).map(|x| if len > 0.0 { (x / len) as f32 } else { 0.0 });
            let tlen = (tt[0] * tt[0] + tt[1] * tt[1] + tt[2] * tt[2]).sqrt();
            let tangent_xyz = scaled(&d, &tt).map(|x| if tlen > 0.0 { (x / tlen) as f32 } else { 0.0 });
            let tangent = if tan.is_some() {
                [tangent_xyz[0], tangent_xyz[1], tangent_xyz[2], if tw < 0.0 { -1.0 } else { 1.0 }]
            } else {
                [0.0; 4]
            };
            let uv = [uvs[v * 2] as f32, uvs[v * 2 + 1] as f32];
            vertices.push(Vertex { position, normal, tangent, uv, parts, weights });
        }
        indices.extend(local_indices.iter().map(|&i| base + i));
    }

    let texture_index = match textures.iter().collect::<Vec<_>>().as_slice() {
        [one] => **one,
        _ => return Err("primitives use different textures".to_string()),
    };
    let texture = png_texture(&g, bin, texture_index, true)?;
    let maps: Vec<Option<usize>> = normal_maps.iter().copied().collect();
    let (normal_map, note) = match maps.as_slice() {
        [Some(i)] if all_tangents => {
            let map = png_texture(&g, bin, *i, false)?;
            let generated = if generated_tangents { ", tangents generated" } else { "" };
            let note = format!("normal map {}x{}{generated}", map.width, map.height);
            (Some(map), note)
        }
        [Some(_)] => (None, "normal map ignored: no TANGENT".to_string()),
        [None] => (None, "no normal map".to_string()),
        _ => (None, "normal map ignored: primitives differ".to_string()),
    };
    let kinds: Vec<Option<usize>> = material_maps.iter().copied().collect();
    let (material_map, material_note) = match kinds.as_slice() {
        [Some(i)] => {
            let map = png_texture(&g, bin, *i, false)?;
            let note = format!(", material map {}x{}", map.width, map.height);
            (Some(map), note)
        }
        [None] => (None, String::new()),
        _ => (None, ", material map ignored: primitives differ".to_string()),
    };

    let inverse_bind: Vec<[[f32; 4]; 3]> = rest
        .iter()
        .map(|(r, t)| {
            let mut m = [[0f32; 4]; 3];
            for a in 0..3 {
                for b in 0..3 {
                    m[a][b] = r[b][a] as f32;
                }
                m[a][3] = -(r[0][a] * t[0] + r[1][a] * t[1] + r[2][a] * t[2]) as f32;
            }
            m
        })
        .collect();

    let summary = format!(
        "{} vertices, {} triangles, {} parts, {}, axes ({},{},{}), scale {:.3}, bone error {:.3}, \
         dropped weight {:.1}%, texture {}x{}, double-sided material: {double_sided}, {note}{material_note}",
        vertices.len(),
        indices.len() / 3,
        bones.len(),
        if assoc.named { "joints by name" } else { "joints by position" },
        d[0] as i32,
        d[1] as i32,
        d[2] as i32,
        assoc.scale,
        assoc.error,
        max_dropped * 100.0,
        texture.width,
        texture.height
    );
    let joint_nodes: Vec<(usize, usize)> = skin.joints.iter().copied().zip(assoc.parts.iter().copied()).collect();
    let mesh = Mesh {
        surface: Default::default(),
        phase2: false,
        day_profile: if g.meshes.len() == 1
            && g.meshes[0].primitives.len() == 1
            && g.meshes[0].primitives[0].attributes.contains_key("_DAY_SURFACE")
        {
            let profile = attribute(&g, bin, &g.meshes[0].primitives[0], "_DAY_SURFACE")?;
            if profile.comps != 2
                || profile.values.len() != vertices.len() * 2
                || !profile.values.iter().all(|v| (0.0..=1.0).contains(v))
            {
                return Err("invalid day surface".into());
            }
            profile
                .values
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[rough, shade]| (rough * 15.).round() as u8 | (((shade * 25.).min(15.).round() as u8) << 4))
                .collect()
        } else {
            Vec::new()
        },
        vertices,
        indices,
        inverse_bind,
        texture,
        normal_map,
        material_map,
        normal_scale: normal_scale.unwrap_or(1.0) as f32,
        source: PathBuf::new(),
        joint_nodes,
        axes: d.map(|x| x as f32),
        scale: assoc.scale as f32,
        parents: Vec::new(),
        rest: Vec::new(),
    };
    Ok((mesh, summary))
}

static REQUESTED: LazyLock<Mutex<HashSet<u64>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
static MESHES: LazyLock<Mutex<HashMap<u64, Arc<Mesh>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn mesh(key: u64) -> Option<Arc<Mesh>> {
    MESHES.lock().unwrap().get(&key).cloned()
}

fn find(key: u64) -> Option<PathBuf> {
    super::installed()
        .into_iter()
        .filter(|m| m.enabled)
        .map(|m| m.dir.join("models").join(format!("{key:016x}.glb")))
        .find(|p| p.is_file())
}

fn read_bones(source: u32) -> Result<Vec<Bone>, String> {
    let parts = word(source + 0x0C);
    let skeleton = word(source + 0x1C);
    if parts == 0 || parts > 256 || !in_ram(skeleton, parts * 0x24) {
        return Err("skeleton not in RAM".to_string());
    }
    (0..parts)
        .map(|p| {
            let base = skeleton + p * 0x24;
            let half = |e: u32| (word(base + e / 2 * 4) >> (e % 2 * 16)) as u16 as i16;
            let mut rotation = [[0f32; 3]; 3];
            for e in 0..9u32 {
                rotation[(e / 3) as usize][(e % 3) as usize] = f32::from(half(e)) / 4096.0;
            }
            let translation = [0x14u32, 0x18, 0x1C].map(|o| word(base + o) as i32 as f32);
            Ok(Bone { rotation, translation, parent: word(base + 0x20) as usize })
        })
        .collect()
}

pub(super) fn request(key: u64, source: u32) {
    if !super::enabled() || std::env::var("PE2_MODELS").is_ok_and(|v| v.trim() == "0") {
        return;
    }
    if !REQUESTED.lock().unwrap().insert(key) {
        return;
    }
    let Some(path) = find(key) else {
        if crate::runtime::trace("models") {
            eprintln!("[models] {key:016x}: no models/{key:016x}.glb in the mods");
        }
        return;
    };
    let bones = match read_bones(source) {
        Ok(bones) => bones,
        Err(e) => {
            eprintln!("[models] {}: {e}", path.display());
            return;
        }
    };
    std::thread::spawn(move || {
        let result = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|bytes| {
            let (mut mesh, summary) = parse(&bytes, &bones)?;
            let mode = std::env::var("PE2_MODEL_SHADING").unwrap_or_default();
            if !matches!(mode.trim(), "legacy" | "phase1")
                && std::env::var("PE2_MODEL_DEPTH").is_ok_and(|s| s.trim() == "1")
                && std::env::var("PE2_MODEL_LIGHT").is_ok_and(|s| s.trim() == "pixel")
            {
                model_surface::prepare(&mut mesh, &bytes);
            }
            Ok((mesh, summary))
        });
        match result {
            Ok((mut mesh, summary)) => {
                mesh.source = path.clone();
                mesh.parents = bones.iter().map(|b| b.parent).collect();
                mesh.rest = bones.iter().map(|b| b.translation).collect();
                MESHES.lock().unwrap().insert(key, Arc::new(mesh));
                eprintln!("[models] loaded {key:016x} {}: {summary}", path.display());
            }
            Err(e) => eprintln!("[models] {}: {e}", path.display()),
        }
    });
}

pub struct MeshVertex {
    pub surface: [u8; 3],
    pub day: u8,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub u: f32,
    pub v: f32,
    pub color: [u8; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
}

#[derive(Default)]
pub struct PoseStats {
    pub total: u32,
    pub drawn: u32,
    pub back: u32,
    pub near: u32,
    pub large: u32,
    pub colour: (u8, u8),
}

pub struct MeshDraw {
    pub owner_coords: u32,
    pub contacts: Vec<[f32; 4]>,
    pub screen: Option<u64>,
    pub key: u64,
    pub mesh: Arc<Mesh>,
    pub vertices: Vec<MeshVertex>,
    pub bounds: [f32; 4],
    pub stats: PoseStats,
    pub vlr: [[f32; 3]; 3],
    pub lcm: [[f32; 3]; 3],
    pub bk: [f32; 3],
}

static MARKERS: LazyLock<Mutex<HashMap<u32, MeshDraw>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static PENDING: AtomicUsize = AtomicUsize::new(0);

// Only suppress a child of the specific replacement queued for drawing.
// A loaded mesh alone does not imply that its original was replaced.
pub(super) fn covers_hand(parent: u32) -> bool {
    MARKERS.lock().unwrap().values().any(|draw| draw.covers_hand(parent))
}

impl MeshDraw {
    pub(super) fn covers_hand(&self, parent: u32) -> bool {
        self.key == 0xbb45_5a4f_a4b6_bf73
            && self.mesh.phase2
            && !self.vertices.is_empty()
            && self.owner_coords != 0
            && parent
                .checked_sub(self.owner_coords)
                .is_some_and(|off| off.is_multiple_of(0x50) && (off / 0x50) < self.mesh.inverse_bind.len() as u32)
    }
}

pub fn put_marker(addr: u32, draw: MeshDraw) {
    static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let mut markers = MARKERS.lock().unwrap();
    if markers.len() >= 256 {
        if !WARNED.swap(true, Ordering::Relaxed) {
            eprintln!("[models] {} mesh markers never reached the screen; dropped", markers.len());
        }
        markers.clear();
    }
    markers.insert(addr, draw);
    PENDING.store(markers.len(), Ordering::Release);
}

pub fn take_marker(addr: u32) -> Option<MeshDraw> {
    if PENDING.load(Ordering::Acquire) == 0 {
        return None;
    }
    let mut markers = MARKERS.lock().unwrap();
    let draw = markers.remove(&addr);
    PENDING.store(markers.len(), Ordering::Release);
    draw
}

struct Projected {
    view: [f32; 3],
    normal: [f32; 3],
    tangent: [f32; 4],
    screen: [f32; 2],
    color: [u8; 3],
    valid: bool,
}

fn rotate(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[allow(clippy::too_many_arguments)]
pub fn pose(
    key: u64,
    mesh: &Arc<Mesh>,
    parts: &[([[f32; 3]; 3], [f32; 3])],
    h: f32,
    ofx: f32,
    ofy: f32,
    vlr: [[f32; 3]; 3],
    lcm: [[f32; 3]; 3],
    bk: [f32; 3],
) -> Option<(MeshDraw, f32)> {
    if parts.is_empty() || parts.len() != mesh.inverse_bind.len() {
        return None;
    }
    if mesh.vertices.iter().any(|v| v.parts.iter().zip(&v.weights).any(|(&p, &w)| w > 0.0 && p as usize >= parts.len()))
    {
        return None;
    }
    let projected: Vec<Projected> = mesh
        .vertices
        .iter()
        .map(|v| {
            let mut view = [0f32; 3];
            let mut normal = [0f32; 3];
            let mut tangent = [0f32; 3];
            for k in 0..4 {
                let w = v.weights[k];
                if w <= 0.0 {
                    continue;
                }
                let p = v.parts[k] as usize;
                let ib = &mesh.inverse_bind[p];
                let (r, t) = &parts[p];
                let local = [
                    ib[0][0] * v.position[0] + ib[0][1] * v.position[1] + ib[0][2] * v.position[2] + ib[0][3],
                    ib[1][0] * v.position[0] + ib[1][1] * v.position[1] + ib[1][2] * v.position[2] + ib[1][3],
                    ib[2][0] * v.position[0] + ib[2][1] * v.position[1] + ib[2][2] * v.position[2] + ib[2][3],
                ];
                let n_local = [
                    ib[0][0] * v.normal[0] + ib[0][1] * v.normal[1] + ib[0][2] * v.normal[2],
                    ib[1][0] * v.normal[0] + ib[1][1] * v.normal[1] + ib[1][2] * v.normal[2],
                    ib[2][0] * v.normal[0] + ib[2][1] * v.normal[1] + ib[2][2] * v.normal[2],
                ];
                let t_local = [
                    ib[0][0] * v.tangent[0] + ib[0][1] * v.tangent[1] + ib[0][2] * v.tangent[2],
                    ib[1][0] * v.tangent[0] + ib[1][1] * v.tangent[1] + ib[1][2] * v.tangent[2],
                    ib[2][0] * v.tangent[0] + ib[2][1] * v.tangent[1] + ib[2][2] * v.tangent[2],
                ];
                let moved = rotate(r, local);
                let turned = rotate(r, n_local);
                let tilted = rotate(r, t_local);
                for a in 0..3 {
                    view[a] += w * (moved[a] + t[a]);
                    normal[a] += w * turned[a];
                    tangent[a] += w * tilted[a];
                }
            }
            let len = dot(normal, normal).sqrt();
            if len > 0.0 {
                normal = normal.map(|c| c / len);
            }
            let tlen = dot(tangent, tangent).sqrt();
            if tlen > 0.0 {
                tangent = tangent.map(|c| c / tlen);
            }
            let tangent = [tangent[0], tangent[1], tangent[2], v.tangent[3]];
            let intensity = rotate(&vlr, normal).map(|i| i.max(0.0));
            let light = rotate(&lcm, intensity);
            let color = [0, 1, 2].map(|c| (128.0 * (bk[c] + light[c])).clamp(0.0, 255.0) as u8);
            let valid = 2.0 * view[2] > h;
            let screen = if valid { [ofx + h * view[0] / view[2], ofy + h * view[1] / view[2]] } else { [0.0; 2] };
            Projected { view, normal, tangent, screen, color, valid }
        })
        .collect();

    let mut triangles: Vec<(f32, [usize; 3])> = Vec::new();
    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let mut stats = PoseStats { colour: (255, 0), ..PoseStats::default() };
    for tri in mesh.indices.as_chunks::<3>().0 {
        stats.total += 1;
        let idx = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        let vs = idx.map(|i| projected.get(i)).into_iter().collect::<Option<Vec<_>>>()?;
        if vs.iter().any(|v| !v.valid) {
            stats.near += 1;
            continue;
        }
        let xs = vs.iter().map(|v| v.screen[0]);
        let ys = vs.iter().map(|v| v.screen[1]);
        let (x0, x1) = (xs.clone().fold(f32::MAX, f32::min), xs.fold(f32::MIN, f32::max));
        let (y0, y1) = (ys.clone().fold(f32::MAX, f32::min), ys.fold(f32::MIN, f32::max));
        if x1 - x0 > 1023.0 || y1 - y0 > 511.0 {
            stats.large += 1;
            continue;
        }
        let n = [0, 1, 2].map(|a| vs[0].normal[a] + vs[1].normal[a] + vs[2].normal[a]);
        let p = [0, 1, 2].map(|a| vs[0].view[a] + vs[1].view[a] + vs[2].view[a]);
        if dot(n, p) >= 0.0 {
            stats.back += 1;
            continue;
        }
        for v in &vs {
            let (lo, hi) = (v.color.iter().copied().min().unwrap_or(0), v.color.iter().copied().max().unwrap_or(0));
            stats.colour = (stats.colour.0.min(lo), stats.colour.1.max(hi));
        }
        bounds = [bounds[0].min(x0), bounds[1].min(y0), bounds[2].max(x1), bounds[3].max(y1)];
        triangles.push((vs[0].view[2] + vs[1].view[2] + vs[2].view[2], idx));
    }
    triangles.sort_by(|a, b| b.0.total_cmp(&a.0));
    stats.drawn = triangles.len() as u32;
    if triangles.is_empty() {
        bounds = [0.0; 4];
        stats.colour = (0, 0);
    }
    let mut vertices = Vec::with_capacity(triangles.len() * 3);
    for (_, idx) in &triangles {
        for &i in idx {
            let pv = &projected[i];
            let src = &mesh.vertices[i];
            vertices.push(MeshVertex {
                x: pv.screen[0],
                y: pv.screen[1],
                z: pv.view[2],
                u: src.uv[0],
                v: src.uv[1],
                color: pv.color,
                surface: mesh.surface.attributes.get(i).copied().unwrap_or_default(),
                day: mesh.day_profile.get(i).copied().unwrap_or(0),
                normal: pv.normal,
                tangent: pv.tangent,
            });
        }
    }
    let depth = parts.iter().map(|(_, t)| t[2]).sum::<f32>() / parts.len() as f32;
    let contacts = mesh.surface.contacts(&projected, h);
    let screen = super::backgrounds::model_screen_hash();
    Some((
        MeshDraw {
            owner_coords: 0,
            contacts,
            screen,
            key,
            mesh: Arc::clone(mesh),
            vertices,
            bounds,
            stats,
            vlr,
            lcm,
            bk,
        },
        depth,
    ))
}
