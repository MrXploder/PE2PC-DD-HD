use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use crate::runtime::trace;

struct Model {
    key: u64,
    parts: u32,
    vertices: u32,
}

static OBJECTS: LazyLock<Mutex<HashMap<u32, Model>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static DRAWN: LazyLock<Mutex<HashSet<u64>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

fn word(addr: u32) -> u32 {
    unsafe { (addr as usize as *const u32).read() }
}

fn bytes(addr: u32, len: u32) -> &'static [u8] {
    unsafe { std::slice::from_raw_parts(addr as usize as *const u8, len as usize) }
}

fn identify(source: u32) -> Option<Model> {
    let parts = word(source + 0x0C);
    let counts = word(source + 0x10);
    let verts = word(source + 0x14);
    let skeleton = word(source + 0x1C);
    if parts > 256 || skeleton == 0 {
        return None;
    }
    let vertices = if counts == 0 || verts == 0 {
        0
    } else {
        (0..parts).try_fold(0u32, |n, i| n.checked_add(word(counts + i * 4)))?
    };
    if vertices > 1 << 16 {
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
    if object == 0 {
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

#[unsafe(no_mangle)]
pub extern "C" fn pc_model_drawn(object: u32) {
    if !trace("models") {
        return;
    }
    let objects = OBJECTS.lock().unwrap();
    let Some(model) = objects.get(&object) else {
        return;
    };
    if DRAWN.lock().unwrap().insert(model.key) {
        eprintln!(
            "[models] drawn key {:016x} parts {} vertices {} (0x{object:08X})",
            model.key, model.parts, model.vertices
        );
    }
}
