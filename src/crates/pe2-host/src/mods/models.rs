use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, OnceLock};

use crate::runtime::memory::pc_ptr;
use crate::runtime::trace;

unsafe extern "C" {
    fn pcgte_read_ctrl(reg: u32) -> u32;
}

struct Model {
    key: u64,
    parts: u32,
    vertices: u32,
}

static OBJECTS: LazyLock<Mutex<HashMap<u32, Model>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static DRAWN: LazyLock<Mutex<HashSet<u64>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
static STATUS: LazyLock<Mutex<HashMap<u64, (String, u32)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static DUMPED: LazyLock<Mutex<HashSet<(u64, u32)>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
type ScreenLights = HashSet<(Option<u64>, Vec<i32>)>;
static LIGHTS: LazyLock<Mutex<HashMap<u64, ScreenLights>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub(super) fn word(addr: u32) -> u32 {
    unsafe { pc_ptr(addr).cast::<u32>().read() }
}

pub(super) fn in_ram(addr: u32, len: u32) -> bool {
    addr >= 0x8000_0000 && addr.checked_add(len).is_some_and(|end| end <= 0x8020_0000)
}

fn bytes(addr: u32, len: u32) -> &'static [u8] {
    unsafe { std::slice::from_raw_parts(pc_ptr(addr), len as usize) }
}

fn identify(source: u32) -> Option<Model> {
    if !in_ram(source, 0x24) {
        return None;
    }
    let parts = word(source + 0x0C);
    let counts = word(source + 0x10);
    let verts = word(source + 0x14);
    let skeleton = word(source + 0x1C);
    if parts > 256 || !in_ram(skeleton, parts * 0x24) {
        return None;
    }
    let vertices = if counts == 0 || verts == 0 {
        0
    } else if in_ram(counts, parts * 4) {
        (0..parts).try_fold(0u32, |n, i| n.checked_add(word(counts + i * 4)))?
    } else {
        return None;
    };
    if vertices > 1 << 16 || !in_ram(verts, vertices * 8) {
        return None;
    }
    let key = super::fnv1a(
        parts
            .to_le_bytes()
            .into_iter()
            .chain(bytes(skeleton, parts * 0x24).iter().copied())
            .chain(bytes(verts, vertices * 8).iter().copied()),
    );
    Some(Model { key, parts, vertices })
}

#[unsafe(no_mangle)]
pub extern "C" fn pc_model_created(object: u32) {
    // A suspended allocator can block both interrupt delivery and presentation.
    let _irq = crate::runtime::irq::guard();
    if !in_ram(object, 0x34) {
        return;
    }
    let source = word(object + 0x10);
    let mut objects = OBJECTS.lock().unwrap();
    match identify(source) {
        Some(model) => {
            if trace("models") {
                eprintln!(
                    "[models] created 0x{object:08X} key {:016x} parts {} vertices {}",
                    model.key, model.parts, model.vertices
                );
            }
            super::model_mesh::request(model.key, source);
            objects.insert(object, model);
        }
        None => {
            objects.remove(&object);
            if trace("models") {
                eprintln!("[models] created 0x{object:08X} from 0x{source:08X}: not identified");
            }
        }
    }
}

fn dump_mode() -> Option<bool> {
    static MODE: OnceLock<Option<bool>> = OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("PE2_MODEL_DUMP").as_deref() {
        Ok("1") => Some(false),
        Ok("pose") => Some(true),
        _ => None,
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn pc_model_drawn(object: u32) {
    // A suspended allocator can block both interrupt delivery and presentation.
    let _irq = crate::runtime::irq::guard();
    let dump = dump_mode();
    let tracing = trace("models");
    if dump.is_none() && !tracing {
        return;
    }
    let objects = OBJECTS.lock().unwrap();
    let Some(model) = objects.get(&object) else {
        return;
    };
    let palette = word(object + 0x24) & 0xFFFF;
    if let Some(pose) = dump.filter(|_| DUMPED.lock().unwrap().insert((model.key, palette))) {
        super::model_dump::dump(object, model.key, palette, pose);
    }
    if tracing && DRAWN.lock().unwrap().insert(model.key) {
        eprintln!(
            "[models] drawn key {:016x} parts {} vertices {} (0x{object:08X})",
            model.key, model.parts, model.vertices
        );
    }
}

fn half(base: u32, e: u32) -> f32 {
    f32::from((word(base + e / 2 * 4) >> (e % 2 * 16)) as u16 as i16)
}

fn matrix(base: u32) -> [[f32; 3]; 3] {
    let mut m = [[0f32; 3]; 3];
    for e in 0..9u32 {
        m[(e / 3) as usize][(e % 3) as usize] = half(base, e) / 4096.0;
    }
    m
}

fn report(key: u64, status: &str, detail: impl FnOnce() -> String) {
    if !trace("models") {
        return;
    }
    let mut all = STATUS.lock().unwrap();
    let (last, changes) = all.entry(key).or_insert_with(|| (String::new(), 0));
    if last == status {
        return;
    }
    *last = status.to_string();
    *changes += 1;
    match *changes {
        1..=20 => eprintln!("[models] {key:016x}: {status}{}", detail()),
        21 => eprintln!("[models] {key:016x}: changes too often, no longer logged"),
        _ => {}
    }
}

fn lights(key: u64, vlr: &[[f32; 3]; 3], lcm: &[[f32; 3]; 3], bk: &[f32; 3]) {
    if !trace("models") {
        return;
    }
    let screen = super::backgrounds::current_screen_hash();
    let values = vlr.iter().chain(lcm).flatten().chain(bk).map(|v| (v * 4096.0).round() as i32).collect();
    let mut all = LIGHTS.lock().unwrap();
    let seen = all.entry(key).or_default();
    let count = seen.len();
    if count > 64 || !seen.insert((screen, values)) {
        return;
    }
    if count == 64 {
        eprintln!("[models] {key:016x}: lights change too often, no longer logged");
        return;
    }
    let screen = screen.map_or_else(|| "unknown".to_string(), |h| format!("{h:016x}"));
    eprintln!("[models] {key:016x}: lights on screen {screen}, LLM {vlr:.3?}, LCM {lcm:.3?}, BK {bk:.3?}");
}

fn skipped(key: u64, reason: &str) -> i32 {
    report(key, &format!("mesh not drawn ({reason})"), String::new);
    -1
}

#[unsafe(no_mangle)]
pub extern "C" fn pc_model_mesh(object: u32, ws: u32, packet: u32) -> i32 {
    // A suspended allocator can block both interrupt delivery and presentation.
    let _irq = crate::runtime::irq::guard();
    if !in_ram(object, 0x34) {
        return -1;
    }
    let Some(key) = OBJECTS.lock().unwrap().get(&object).map(|m| m.key) else {
        return -1;
    };
    // These two single-part hand attachments have their own streams. The
    // separate weapon must still draw. GfxCoord.parent is at +0x4c.
    if is_hand(key) && word(object + 0x30) == 1 && super::model_mesh::mesh(key).is_none() {
        let coords = word(object + 8);
        if coords.is_multiple_of(4) && in_ram(coords, 0x50) {
            let parent = word(coords + 0x4c);
            if super::model_mesh::covers_hand(parent) {
                report(key, "hand drawn by replacement", String::new);
                return -2;
            }
            report(key, "original hand retained", String::new);
        }
    }
    let Some(mesh) = super::model_mesh::mesh(key) else {
        return -1;
    };
    let scratchpad = ws >= 0x1F80_0000 && ws.checked_add(0x64).is_some_and(|end| end <= 0x1F80_0400);
    if !scratchpad && !in_ram(ws, 0x64) {
        return skipped(key, "workspace outside RAM and scratchpad");
    }
    let flags = word(object + 0x0C) & 0xFFFF;
    if flags & 0x02 != 0 {
        return skipped(key, "semi-transparent");
    }
    if !super::wants_textures() {
        return skipped(key, "no texture atlas at this scale");
    }
    let count = word(object + 0x30);
    let coords = word(object + 0x08);
    if count as usize != mesh.inverse_bind.len() || count == 0 || count > 256 || !in_ram(coords, count * 0x50) {
        return skipped(key, "parts do not match");
    }
    super::model_record::frame(key, object, &mesh, coords, count);
    let parts: Vec<([[f32; 3]; 3], [f32; 3])> = (0..count)
        .map(|p| {
            let base = coords + p * 0x50 + 0x24;
            (matrix(base), [0x14u32, 0x18, 0x1C].map(|o| word(base + o) as i32 as f32))
        })
        .collect();
    let ctrl = |reg: u32| unsafe { pcgte_read_ctrl(reg) };
    let packed = |first: u32| -> [i16; 10] {
        let mut out = [0i16; 10];
        for i in 0..5u32 {
            let w = ctrl(first + i);
            out[i as usize * 2] = w as u16 as i16;
            out[i as usize * 2 + 1] = (w >> 16) as u16 as i16;
        }
        out
    };
    let lc = packed(16);
    let lcm = [0, 1, 2].map(|r| [0, 1, 2].map(|c| f32::from(lc[r * 3 + c]) / 4096.0));
    let bk = [13u32, 14, 15].map(|r| ctrl(r) as i32 as f32 / 4096.0);
    let h = (ctrl(26) & 0xFFFF) as f32;
    let ofx = ctrl(24) as i32 as f32 / 65536.0;
    let ofy = ctrl(25) as i32 as f32 / 65536.0;
    let zsf3 = ctrl(29) as i32;
    let vlr = matrix(ws + 0x50);
    lights(key, &vlr, &lcm, &bk);
    let Some((mut draw, depth)) = super::model_mesh::pose(key, &mesh, &parts, h, ofx, ofy, vlr, lcm, bk) else {
        return skipped(key, "pose failed");
    };
    let otz = ((i64::from(zsf3) * 3 * depth as i64) >> 12).clamp(0, 0xFFFF);
    let st = &draw.stats;
    let status = if st.drawn > 0 { "mesh drawn" } else { "mesh drawn, no triangle visible" };
    report(key, status, || {
        format!(
            ": {}/{} triangles ({} facing away, {} too near, {} too large), flags 0x{flags:04X}, \
             otz {otz}, depth {depth:.0}, screen ({:.0},{:.0})-({:.0},{:.0}), H {h}, \
             centre ({ofx:.1},{ofy:.1}), colour {}..{}, background light ({:.2},{:.2},{:.2})",
            st.drawn,
            st.total,
            st.back,
            st.near,
            st.large,
            draw.bounds[0],
            draw.bounds[1],
            draw.bounds[2],
            draw.bounds[3],
            st.colour.0,
            st.colour.1,
            bk[0],
            bk[1],
            bk[2]
        )
    });
    draw.owner_coords = coords;
    super::model_mesh::put_marker(packet & 0xFF_FFFF, draw);
    otz as i32
}

fn is_hand(key: u64) -> bool {
    matches!(key, 0x928c_7b01_4bc7_1885 | 0xada7_b0f4_c1d6_4c89)
}

#[test]
fn hand_filter_excludes_weapon_and_body() {
    assert!(is_hand(0x928c7b014bc71885) && is_hand(0xada7b0f4c1d64c89));
    assert!(!is_hand(0xb719772e2db0fbd4) && !is_hand(0xbb455a4fa4b6bf73));
}

#[test]
fn tmd_source_layout_and_bounds() {
    unsafe extern "C" {
        fn pc_test_tmd_source(data: *const u32, fields: *mut u32);
    }

    let _case = crate::synthetic::case("tmd_source");
    let _hardware = crate::synthetic::HARDWARE.lock().unwrap();
    crate::runtime::memory_cases::init_test_memory();
    const SOURCE: u32 = 0x801E_1000;
    const COUNTS: u32 = 0x801E_1100;
    const VERTS: u32 = 0x801E_1200;
    const SKELETON: u32 = 0x801E_1300;
    let fields = [1, 0x400, 0x80, 2, COUNTS, VERTS, 0x801E_1400, SKELETON, 0x801E_1500];
    let counts = [1u32, 2];
    let vertices = [0x504532u32, 3, 4, 5, 6, 7];
    let mut bones = [0u32; 18];
    bones[0] = 0x1000;
    bones[9] = 0x0800;
    unsafe {
        for (address, data) in
            [(SOURCE, &fields[..]), (COUNTS, &counts[..]), (VERTS, &vertices[..]), (SKELETON, &bones[..])]
        {
            std::ptr::copy_nonoverlapping(data.as_ptr(), pc_ptr(address).cast::<u32>(), data.len());
        }
    }
    let expected = super::fnv1a([2u32].into_iter().chain(bones).chain(vertices).flat_map(u32::to_le_bytes));
    for data in [fields.as_ptr(), pc_ptr(SOURCE).cast::<u32>()] {
        let mut read = [0; 9];
        unsafe { pc_test_tmd_source(data, read.as_mut_ptr()) };
        assert_eq!(read, fields);
        let rust: [u32; 9] = std::array::from_fn(|i| word(SOURCE + 4 * i as u32));
        assert_eq!(read, rust);
        let model = identify(SOURCE).expect("valid TmdSource");
        assert_eq!((model.parts, model.vertices, model.key), (2, 3, expected));
        crate::synthetic::record(
            "tmd_source",
            &[
                ("address", SOURCE.into()),
                ("handlers_resolved", read[0].into()),
                ("buffer_half_bytes", read[1].into()),
                ("pre_xform_region_bytes", read[2].into()),
                ("parts", model.parts.into()),
                ("counts_address", read[4].into()),
                ("verts_address", read[5].into()),
                ("normals_address", read[6].into()),
                ("skeleton_address", read[7].into()),
                ("stream_address", read[8].into()),
                ("vertices", model.vertices.into()),
                ("key", model.key),
            ],
        );
    }
    for address in [0, 0x7FFF_FFFC, 0x801F_FFE0, 0x8020_0000, 0xFFFF_FFFC] {
        assert!(identify(address).is_none(), "invalid TmdSource at {address:#010x}");
    }
    for (offset, value) in [(0x0C, 257), (0x10, 0x801F_FFFC), (0x14, 0x801F_FFF0), (0x1C, 0x801F_FFC0)] {
        let field = pc_ptr(SOURCE + offset).cast::<u32>();
        let original = unsafe { field.replace(value) };
        assert!(identify(SOURCE).is_none(), "invalid TmdSource + {offset:#x} = {value:#010x}");
        unsafe { field.write(original) };
    }
    assert_eq!(identify(SOURCE).unwrap().key, expected);
}
