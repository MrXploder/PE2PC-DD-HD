//! Optional rest-pose occlusion, inner waist and projected sole contacts.
use super::{Mesh, Projected, Vertex, dot};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Surface {
    pub attributes: Vec<[u8; 3]>,
    soles: [Vec<usize>; 2],
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] - b[i])
}

// Approximate the solid angle of nearby faces once on the loader thread.
// A spatial grid limits the query to a 90 mm neighbourhood.
fn occlusion(vertices: &[Vertex], indices: &[u32]) -> Vec<u8> {
    const R: f32 = 90.0;
    let cell = |p: [f32; 3]| p.map(|v| (v / R).floor() as i32);
    let mut grid = HashMap::new();
    for tri in indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| vertices[i as usize].position);
        let center = [0, 1, 2].map(|i| (a[i] + b[i] + c[i]) / 3.0);
        let u = sub(b, a);
        let v = sub(c, a);
        let area = 0.5 * (dot(u, u) * dot(v, v) - dot(u, v).powi(2)).max(0.0).sqrt();
        grid.entry(cell(center)).or_insert_with(Vec::new).push((center, area));
    }
    vertices
        .iter()
        .map(|v| {
            let [x, y, z] = cell(v.position);
            let mut sum = 0.0;
            for i in x - 1..=x + 1 {
                for j in y - 1..=y + 1 {
                    for k in z - 1..=z + 1 {
                        let Some(bin) = grid.get(&[i, j, k]) else { continue };
                        for &(center, area) in bin {
                            let d = sub(center, v.position);
                            let d2 = dot(d, d);
                            let height = dot(d, v.normal) - 2.0;
                            if d2 < R * R && height > 0.0 {
                                sum += (height / d2.sqrt()) * area / (area + d2) * (1.0 - d2 / (R * R)).powi(2);
                            }
                        }
                    }
                }
            }
            (255.0 * sum / (sum + 2.5)) as u8
        })
        .collect()
}

pub(super) fn prepare(mesh: &mut Mesh, bytes: &[u8]) {
    if mesh.material_map.is_none()
        || mesh.axes != [-1.0, -1.0, 1.0]
        || (mesh.scale - 1000.0).abs() > 0.1
        || !matches!(super::super::fnv1a(bytes.iter().copied()), 0xab6c_0a69_283b_11f0 | 0x3817_8d35_05d3_4451)
    {
        return;
    }
    let mut surface = Surface::default();
    let ao = occlusion(&mesh.vertices, &mesh.indices);
    let leg_parts = [13, 14, 16, 17].map(|i: usize| mesh.joint_nodes[i].1);
    let hands = [8, 12].map(|i: usize| mesh.joint_nodes[i].1);
    let feet = [15, 18].map(|i: usize| mesh.joint_nodes[i].1);
    for (i, v) in mesh.vertices.iter().enumerate() {
        let leg: f32 =
            v.parts.iter().zip(v.weights).filter(|(p, _)| leg_parts.contains(&(**p as usize))).map(|(_, w)| w).sum();
        // B masks the phase-one look on the original belt and the skinned hands.
        let [x, y, _] = v.position;
        let waist = x.abs() < 160. && (-1090.0..-965.0).contains(&y);
        let hand = v.parts.iter().zip(v.weights).any(|(&p, w)| hands.contains(&(p as usize)) && w > 0.02);
        let protected = if waist || hand { 255 } else { 0 };
        surface.attributes.push([ao[i], (255.0 * leg.clamp(0., 1.)) as u8, protected]);
        if v.position[1] > -20.0
            && let Some(side) = feet.iter().position(|&p| p == v.parts[0] as usize)
        {
            surface.soles[side].push(i);
        }
    }
    mesh.phase2 = true;
    mesh.surface = surface;
}

impl Surface {
    pub(super) fn contacts(&self, projected: &[Projected], h: f32) -> Vec<[f32; 4]> {
        let mut contacts = Vec::new();
        for sole in &self.soles {
            if sole.is_empty() || sole.iter().any(|&i| !projected[i].valid) {
                continue;
            }
            let mut left = f32::MAX;
            let mut right = f32::MIN;
            let mut bottom = f32::MIN;
            let mut depth = 0.0;
            for &i in sole {
                let v = &projected[i];
                left = left.min(v.screen[0]);
                right = right.max(v.screen[0]);
                bottom = bottom.max(v.screen[1]);
                depth += v.view[2];
            }
            let scale = h * sole.len() as f32 / depth;
            let radius = ((right - left) * 0.68).max(75.0 * scale);
            if (0.5..60.0).contains(&radius) {
                contacts.push([(left + right) * 0.5, bottom - 7.0 * scale, radius, 31.0 * scale]);
            }
        }
        contacts
    }
}

// Optional local integration check. The GLB stays outside the test binary.
#[cfg(test)]
mod tests {
    use super::super::{Bone, Gltf, node_worlds, parse, pose, split_glb};
    use super::*;
    use std::sync::Arc;

    #[test]
    fn nearby_surfaces_occlude_only_the_front_hemisphere() {
        let vertex = |position| Vertex {
            position,
            normal: [0., 0., 1.],
            tangent: [0.; 4],
            uv: [0.; 2],
            parts: [0; 4],
            weights: [1., 0., 0., 0.],
        };
        let mut v = [[0., 0., 0.], [-10., -10., 15.], [10., -10., 15.], [0., 10., 15.]].map(vertex);
        assert!(occlusion(&v, &[1, 2, 3])[0] > 0);
        v[0].normal[2] = -1.;
        assert_eq!(occlusion(&v, &[1, 2, 3])[0], 0);
    }

    #[test]
    fn local_surface_pose() {
        let Ok(path) = std::env::var("PE2_TEST_SURFACE_GLB") else { return };
        let bytes = std::fs::read(path).unwrap();
        let g: Gltf = serde_json::from_slice(split_glb(&bytes).unwrap().0).unwrap();
        let worlds = node_worlds(&g.nodes).unwrap();
        let d = [-1.0, -1.0, 1.0];
        let bones: Vec<_> = g.skins[0]
            .joints
            .iter()
            .enumerate()
            .map(|(i, &j)| {
                let m = worlds[j];
                Bone {
                    parent: i,
                    translation: [0, 1, 2].map(|a| (m[a][3] * d[a] * 1000.) as f32),
                    rotation: [0, 1, 2].map(|a| [0, 1, 2].map(|b| (m[a][b] * d[a] * d[b]) as f32)),
                }
            })
            .collect();
        let (mut mesh, _) = parse(&bytes, &bones).unwrap();
        let n = mesh.vertices.len();
        if super::super::super::fnv1a(bytes.iter().copied()) == 0x3817_8d35_05d3_4451 {
            assert_eq!(mesh.day_profile.len(), n);
            assert!(mesh.day_profile.iter().any(|b| b >> 4 > 3));
            assert!(mesh.day_profile.iter().any(|b| b & 15 < 7));
        }
        let original = mesh.indices.clone();
        prepare(&mut mesh, &[]);
        assert_eq!(mesh.vertices.len(), n);
        prepare(&mut mesh, &bytes);
        assert_eq!(mesh.vertices.len(), n);
        assert_eq!(mesh.surface.attributes.len(), n);
        assert_eq!(mesh.indices, original);
        for hand in [8, 12] {
            let part = mesh.joint_nodes[hand].1;
            let mut count = 0;
            for (v, a) in mesh.vertices.iter().zip(&mesh.surface.attributes) {
                if v.parts[0] as usize == part {
                    count += 1;
                    assert_eq!(a[2], 255);
                }
            }
            assert!(count > 150);
        }
        assert!(mesh.surface.soles.iter().all(|s| s.len() > 30));
        assert!(mesh.surface.attributes[..n].iter().any(|a| a[0] > 60));
        assert!(mesh.surface.attributes.iter().any(|a| a[1] > 240));
        let mesh = Arc::new(mesh);
        let identity = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
        for z in [2500., 5000.] {
            let parts: Vec<_> = bones
                .iter()
                .map(|b| {
                    let mut t = b.translation;
                    t[2] += z;
                    (b.rotation, t)
                })
                .collect();
            let (mut draw, _) =
                pose(0xbb455a4fa4b6bf73, &mesh, &parts, 256., 0., 0., identity, identity, [0.; 3]).unwrap();
            assert_eq!(draw.contacts.len(), 2);
            assert!(draw.contacts.iter().flatten().all(|x| x.is_finite()));
            assert!(draw.contacts.iter().all(|p| p[2] > p[3] && p[3] > 0.));
            assert!(!draw.covers_hand(0));
            draw.owner_coords = 0x80090000;
            assert!(draw.covers_hand(draw.owner_coords + 8 * 0x50));
            assert!(!draw.covers_hand(draw.owner_coords + 19 * 0x50));
            assert!(!draw.covers_hand(draw.owner_coords + 1));
            assert_eq!(draw.stats.total, 13320);
            crate::runtime::gpu::ground::check_pose_shadow(&draw);
            println!("phase2 {n} vertices, z={z}, contacts {:?}", draw.contacts);
        }
    }
}
