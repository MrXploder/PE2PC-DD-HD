use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use serde_json::{Value, json};

use super::model_mesh::Mesh;
use super::models::word;

type Pose = ([[f32; 3]; 3], [f32; 3]);

enum State {
    Recording { object: u32, start: Instant, samples: Vec<(f32, Vec<Pose>)> },
    Done,
}

static STATES: Mutex<Option<HashMap<u64, State>>> = Mutex::new(None);

fn seconds() -> f32 {
    static SECONDS: OnceLock<f32> = OnceLock::new();
    *SECONDS.get_or_init(|| {
        std::env::var("PE2_MODEL_RECORD")
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|s| *s > 0.0 && s.is_finite())
            .unwrap_or(0.0)
    })
}

pub fn frame(key: u64, object: u32, mesh: &Arc<Mesh>, coords: u32, count: u32) {
    let limit = seconds();
    if limit <= 0.0 {
        return;
    }
    let finished = {
        let mut guard = STATES.lock().unwrap();
        let states = guard.get_or_insert_with(HashMap::new);
        let state = states.entry(key).or_insert_with(|| {
            eprintln!("[models] recording {key:016x} for {limit} s");
            State::Recording { object, start: Instant::now(), samples: Vec::new() }
        });
        let State::Recording { object: owner, start, samples } = state else {
            return;
        };
        if *owner != object {
            return;
        }
        let parts: Vec<Pose> = (0..count)
            .map(|p| {
                let base = coords + p * 0x50;
                let half = |e: u32| (word(base + 0x04 + e / 2 * 4) >> (e % 2 * 16)) as u16 as i16;
                let mut rotation = [[0f32; 3]; 3];
                for e in 0..9u32 {
                    rotation[(e / 3) as usize][(e % 3) as usize] = f32::from(half(e)) / 4096.0;
                }
                let translation = [0x18u32, 0x1C, 0x20].map(|o| word(base + o) as i32 as f32);
                (rotation, translation)
            })
            .collect();
        let t = start.elapsed().as_secs_f32();
        samples.push((t, parts));
        if t >= limit {
            let taken = std::mem::take(samples);
            *state = State::Done;
            Some(taken)
        } else {
            None
        }
    };
    let Some(samples) = finished else {
        return;
    };
    let mesh = Arc::clone(mesh);
    std::thread::spawn(move || {
        let frames = samples.len();
        let length = samples.last().map_or(0.0, |s| s.0);
        match write(key, &mesh, &samples) {
            Ok(path) => {
                eprintln!("[models] recorded {frames} frames ({length:.2} s) of {key:016x}: {}", path.display())
            }
            Err(e) => eprintln!("[models] recording {key:016x}: {e}"),
        }
    });
}

fn split(glb: &[u8]) -> Result<(&[u8], &[u8]), String> {
    if glb.len() < 12 || &glb[0..4] != b"glTF" {
        return Err("not a GLB file".to_string());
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
        at = (end + 3) & !3;
    }
    Ok((json.ok_or("GLB without JSON chunk")?, bin))
}

fn pad(bin: &mut Vec<u8>) {
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
}

fn list<'a>(root: &'a mut Value, key: &str) -> Result<&'a mut Vec<Value>, String> {
    root.as_object_mut()
        .ok_or_else(|| "JSON root is not an object".to_string())?
        .entry(key)
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| format!("{key} is not an array"))
}

fn add(
    root: &mut Value,
    bin: &mut Vec<u8>,
    values: &[f32],
    kind: &str,
    extra: Option<(Value, Value)>,
) -> Result<usize, String> {
    pad(bin);
    let offset = bin.len();
    for v in values {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let comps = match kind {
        "SCALAR" => 1,
        "VEC3" => 3,
        _ => 4,
    };
    list(root, "bufferViews")?.push(json!({ "buffer": 0, "byteOffset": offset, "byteLength": values.len() * 4 }));
    let view = list(root, "bufferViews")?.len() - 1;
    let mut accessor = json!({
        "bufferView": view,
        "componentType": 5126,
        "count": values.len() / comps,
        "type": kind,
    });
    if let Some((min, max)) = extra {
        accessor["min"] = min;
        accessor["max"] = max;
    }
    let accessors = list(root, "accessors")?;
    accessors.push(accessor);
    Ok(accessors.len() - 1)
}

type M3 = [[f64; 3]; 3];

fn quaternion(r: &M3) -> [f64; 4] {
    let trace = r[0][0] + r[1][1] + r[2][2];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [(r[2][1] - r[1][2]) / s, (r[0][2] - r[2][0]) / s, (r[1][0] - r[0][1]) / s, 0.25 * s]
    } else if r[0][0] > r[1][1] && r[0][0] > r[2][2] {
        let s = (1.0 + r[0][0] - r[1][1] - r[2][2]).sqrt() * 2.0;
        [0.25 * s, (r[0][1] + r[1][0]) / s, (r[0][2] + r[2][0]) / s, (r[2][1] - r[1][2]) / s]
    } else if r[1][1] > r[2][2] {
        let s = (1.0 + r[1][1] - r[0][0] - r[2][2]).sqrt() * 2.0;
        [(r[0][1] + r[1][0]) / s, 0.25 * s, (r[1][2] + r[2][1]) / s, (r[0][2] - r[2][0]) / s]
    } else {
        let s = (1.0 + r[2][2] - r[0][0] - r[1][1]).sqrt() * 2.0;
        [(r[0][2] + r[2][0]) / s, (r[1][2] + r[2][1]) / s, 0.25 * s, (r[1][0] - r[0][1]) / s]
    };
    let len = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    if len > 0.0 { q.map(|x| x / len) } else { [0.0, 0.0, 0.0, 1.0] }
}

fn write(key: u64, mesh: &Mesh, samples: &[(f32, Vec<Pose>)]) -> Result<PathBuf, String> {
    if samples.is_empty() {
        return Err("no samples".to_string());
    }
    if mesh.parents.is_empty() || mesh.rest.len() != mesh.parents.len() {
        return Err("mesh without skeleton data".to_string());
    }
    let glb = std::fs::read(&mesh.source).map_err(|e| format!("{}: {e}", mesh.source.display()))?;
    let (json_bytes, bin_bytes) = split(&glb)?;
    let mut root: Value = serde_json::from_slice(json_bytes).map_err(|e| format!("JSON: {e}"))?;
    let mut bin = bin_bytes.to_vec();

    let times: Vec<f32> = samples.iter().map(|s| s.0).collect();
    let first = times[0];
    let last = times[times.len() - 1];
    let time_accessor = add(&mut root, &mut bin, &times, "SCALAR", Some((json!([first]), json!([last]))))?;

    let d = mesh.axes.map(f64::from);
    let scale = f64::from(mesh.scale);
    let mut sampler_list: Vec<Value> = Vec::new();
    let mut channels: Vec<Value> = Vec::new();
    for &(node, part) in &mesh.joint_nodes {
        let root_part = *mesh.parents.get(part).ok_or_else(|| format!("part {part} out of range"))? == part;
        let rest = mesh.rest[part].map(f64::from);
        let mut translations: Vec<f32> = Vec::with_capacity(samples.len() * 3);
        let mut rotations: Vec<f32> = Vec::with_capacity(samples.len() * 4);
        let mut previous: Option<[f64; 4]> = None;
        let base = samples[0].1.get(part).ok_or_else(|| format!("part {part} not recorded"))?;
        let r0: M3 = base.0.map(|row| row.map(f64::from));
        let t0 = base.1.map(f64::from);
        for (_, parts) in samples {
            let (rf, tf) = parts.get(part).ok_or_else(|| format!("part {part} not recorded"))?;
            let r: M3 = rf.map(|row| row.map(f64::from));
            let t = tf.map(f64::from);
            let (r, t) = if root_part {
                let mut rr = [[0.0; 3]; 3];
                let mut tt = [0.0; 3];
                for a in 0..3 {
                    for b in 0..3 {
                        for k in 0..3 {
                            rr[a][b] += r0[k][a] * r[k][b];
                        }
                        tt[a] += r0[b][a] * (t[b] - t0[b]);
                    }
                    tt[a] += rest[a];
                }
                (rr, tt)
            } else {
                (r, t)
            };
            let mut g = [[0.0; 3]; 3];
            for a in 0..3 {
                for b in 0..3 {
                    g[a][b] = d[a] * r[a][b] * d[b];
                }
            }
            let mut q = quaternion(&g);
            if let Some(p) = previous {
                if p.iter().zip(&q).map(|(a, b)| a * b).sum::<f64>() < 0.0 {
                    q = q.map(|x| -x);
                }
            }
            previous = Some(q);
            rotations.extend(q.map(|x| x as f32));
            translations.extend((0..3).map(|a| (d[a] * t[a] / scale) as f32));
        }
        let t_acc = add(&mut root, &mut bin, &translations, "VEC3", None)?;
        let r_acc = add(&mut root, &mut bin, &rotations, "VEC4", None)?;
        for (acc, path) in [(t_acc, "translation"), (r_acc, "rotation")] {
            sampler_list.push(json!({ "input": time_accessor, "interpolation": "LINEAR", "output": acc }));
            channels.push(json!({ "sampler": sampler_list.len() - 1, "target": { "node": node, "path": path } }));
        }
    }
    pad(&mut bin);

    let buffers = list(&mut root, "buffers")?;
    let buffer = buffers.first_mut().ok_or("GLB without buffers")?;
    buffer["byteLength"] = json!(bin.len());
    list(&mut root, "animations")?
        .push(json!({ "name": "recorded", "samplers": sampler_list, "channels": channels }));

    let mut json_out = serde_json::to_vec(&root).map_err(|e| e.to_string())?;
    while json_out.len() % 4 != 0 {
        json_out.push(b' ');
    }
    let total = 12 + 8 + json_out.len() + 8 + bin.len();
    let total = u32::try_from(total).map_err(|_| "GLB too large".to_string())?;
    let mut out: Vec<u8> = Vec::with_capacity(total as usize);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&(json_out.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&json_out);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&bin);

    let dir = crate::paths::user_dir().join("dumps").join("models");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{key:016x}-recorded.glb"));
    let tmp = path.with_extension("glb.tmp");
    std::fs::write(&tmp, out).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(path)
}
