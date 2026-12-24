use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, OnceLock};

use crate::runtime::trace;

struct Model {
    key: u64,
    parts: u32,
    vertices: u32,
}

static OBJECTS: LazyLock<Mutex<HashMap<u32, Model>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static DRAWN: LazyLock<Mutex<HashSet<u64>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
static DUMPED: LazyLock<Mutex<HashSet<(u64, u32)>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

pub(super) fn word(addr: u32) -> u32 {
    unsafe { (addr as usize as *const u32).read() }
}

pub(super) fn in_ram(addr: u32, len: u32) -> bool {
    addr >= 0x8000_0000 && addr.checked_add(len).is_some_and(|end| end <= 0x8020_0000)
}

fn bytes(addr: u32, len: u32) -> &'static [u8] {
    unsafe { std::slice::from_raw_parts(addr as usize as *const u8, len as usize) }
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
