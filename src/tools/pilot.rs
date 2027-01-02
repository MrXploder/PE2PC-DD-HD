#[path = "../crates/pe2-host/src/disc/sector.rs"]
pub mod disc;
#[path = "pilot_drive.rs"]
pub mod runtime;
use runtime::mods;
mod pilot_read;

#[path = "../crates/pe2-host/src/runtime/cooperative.rs"]
mod irq;
mod pilot_irq;

mod controls {
    pub fn fast_loading() -> bool {
        false
    }
}

const WINDOW: u64 = 1 << 32;

#[path = "../crates/pe2-host/src/runtime/memory.rs"]
mod memory;
use memory::{pc_addr, pc_ptr, span};

#[path = "../crates/pe2-host/src/mods/tmd_source.rs"]
mod tmd_source;

#[path = "../crates/pe2-host/src/runtime/calls.rs"]
mod calls;

unsafe extern "C" {
    fn pilot_image(stage: i32);
    fn pilot_port();
    fn pilot_queue(entry: *mut std::ffi::c_void, cancelled: i32) -> i32;
    fn map_window(base: u64) -> i32;
    fn pc_bind_window(base: usize) -> i32;
    fn pilot_store(address: u32, target: u32) -> u32;
    fn pilot_load(address: u32) -> u32;
    fn width() -> i32;
    fn reserve_window(base: *mut u64) -> i32;
    fn release_window(base: u64) -> i32;
    fn probe_page(address: u64) -> i32;
    fn pilot_tmd_reset(start: u32, end: u32);
    fn pilot_tmd_create(source: u32, flags: i32) -> u32;
    fn pilot_tmd_alloc(model: u32) -> i32;
    fn pilot_tmd_free(model: u32);
    fn pilot_tmd_created() -> u32;
    fn pilot_tmd_last_size() -> u32;
    fn pilot_tmd_last_aux() -> u32;
    fn pilot_tmd_freed() -> u32;
    fn pilot_tmd_calls() -> u32;
}

const RAM: u32 = 0x8000_0000;
const MIRROR: u32 = 0xa000_0000;
const SPAD: u32 = 0x1f80_0000;
const PORT_CODE: u32 = 0x8080_0000;
const PORT_DATA: u32 = 0x8081_0000;
const PORT_DATA_SIZE: u32 = 0x7f_0000;

fn exercise(base: u64, other: u64) -> Vec<u32> {
    assert_eq!(unsafe { pc_bind_window(base as usize + 1) }, 0);
    assert_eq!(unsafe { pc_bind_window(base as usize) }, 1);
    assert_eq!(unsafe { pc_bind_window(other as usize) }, 0);
    assert_eq!(pc_addr(std::ptr::null()), Some(0));
    assert_eq!(pc_addr(&0u8), None);
    assert_eq!(pc_addr((other + RAM as u64) as *const u8), None);
    assert!(span(0, 1, 1, true).is_none());
    assert!(span(0, 1, 1, false).is_some());
    assert!(span(0xffff, 2, 1, false).is_some());
    assert!(span(u32::MAX, 2, 1, false).is_none());
    for addr in [0, RAM, MIRROR, SPAD, u32::MAX] {
        assert_eq!(pc_ptr(addr) as u64, base + addr as u64);
        assert_eq!(pc_addr(pc_ptr(addr)), Some(addr));
    }
    for (addr, ok) in [
        (PORT_DATA, true),
        (PORT_DATA + PORT_DATA_SIZE - 1, true),
        (PORT_DATA + PORT_DATA_SIZE, false),
        (PORT_DATA - 1, false),
        (RAM + 0x20_0000, false),
        (PORT_CODE + 4, false),
    ] {
        assert_eq!(span(addr, 1, 1, false).is_some(), ok);
    }
    assert!(span(PORT_DATA, PORT_DATA_SIZE as usize, 1, false).is_some());
    assert!(span(PORT_DATA, PORT_DATA_SIZE as usize + 1, 1, false).is_none());
    for start in [0, RAM, MIRROR, SPAD] {
        let size = if start == SPAD { 1024 } else { 0x20_0000 };
        let last = start + size - 1;
        assert_eq!(span(start, size as usize, 4, false).unwrap().as_ptr(), pc_ptr(start));
        for (addr, len, align) in [
            (start, 0, 1),
            (start, usize::MAX, 1),
            (start, 1, 0),
            (start, 1, 3),
            (start + 1, 4, 4),
            (last, 2, 1),
            (last + 1, 1, 1),
        ] {
            assert!(span(addr, len, align, false).is_none());
        }
        let end = span(last, 1, 1, false).unwrap();
        unsafe { end.as_ptr().write_volatile(0x5a) };
        assert_eq!(unsafe { pc_ptr(last).read_volatile() }, 0x5a);
    }

    // Both reservations start empty and remain independent. Compare original words only.
    assert_eq!(unsafe { pilot_load(0) }, 0);
    let mut words = Vec::new();
    for offset in [0, 0xfffc, 0x10000, 0x1f_fffc] {
        let target = MIRROR + offset;
        assert_eq!(unsafe { pilot_store(RAM + offset, target) }, RAM + offset);
        let word = unsafe { pc_ptr(offset).cast::<u32>().read_volatile() };
        assert_eq!(word, target);
        words.push(word);
        unsafe { pc_ptr(target).cast::<u32>().write_volatile(!word) };
        assert_eq!(unsafe { pilot_load(offset) }, !word);
        assert_eq!(unsafe { pilot_load(RAM + offset) }, !word);
    }
    assert_eq!(unsafe { pilot_store(SPAD, 0) }, SPAD);
    assert_eq!(unsafe { pilot_load(SPAD) }, 0);
    assert_eq!(unsafe { pilot_load(0) }, !MIRROR);
    let stale = pc_ptr(RAM);
    assert_eq!(unsafe { pc_bind_window(0) }, 1);
    assert!(pc_ptr(RAM).is_null());
    assert_eq!(pc_addr(stale), None);
    words
}

fn put(address: u32, value: u32) {
    unsafe { pc_ptr(address).cast::<u32>().write_volatile(value) };
}

fn get(address: u32) -> u32 {
    unsafe { pilot_load(address) }
}

fn tmd_case(base: u64) -> Vec<u32> {
    const SOURCE: u32 = 0x8010_0000;
    const SKELETON: u32 = 0x8010_0100;
    const COUNTS: u32 = 0x8010_0200;
    const VERTS: u32 = 0x8010_0300;
    const NORMALS: u32 = 0x8010_0400;
    const STREAM: u32 = 0x8010_0500;
    const SESSION: u32 = 0x8011_0000;
    const HEAP: u32 = 0x8014_0000;
    const SESSION_SLOT: u32 = 0x8005_ed64;
    const VIEW_COORD: u32 = 0x8007_0f10;
    const LIGHT: u32 = 0x8007_40a0;
    const COLOR: u32 = 0x8007_4080;
    const CURSOR: u32 = SPAD + 0x3fc;
    const PARENTS: [u32; 3] = [1, 1, 0];

    assert_eq!(unsafe { pc_bind_window(base as usize) }, 1);
    unsafe { pilot_tmd_reset(HEAP, HEAP + 0x4_0000) };
    put(SESSION_SLOT, SESSION);
    put(CURSOR, CURSOR);
    for (word, value) in
        [(0, 0), (1, 0x40), (2, 0x10), (3, 3), (4, COUNTS), (5, VERTS), (6, NORMALS), (7, SKELETON), (8, STREAM)]
    {
        put(SOURCE + word * 4, value);
    }
    for part in 0..3u32 {
        for word in 0..8 {
            put(SKELETON + part * 0x24 + word * 4, (part + 1) << 28 | 0x100 + word);
        }
        put(SKELETON + part * 0x24 + 0x20, PARENTS[part as usize]);
        put(COUNTS + part * 4, part + 1);
    }
    put(STREAM, 0xffff_ffff);

    let object = unsafe { pilot_tmd_create(SOURCE, 1) };
    assert_eq!(object, HEAP);
    assert_eq!(unsafe { pilot_tmd_calls() }, 1);
    assert_eq!(unsafe { pilot_tmd_last_size() }, 0x34 + 3 * 0x50);
    assert_eq!(unsafe { pilot_tmd_last_aux() }, 0);
    assert_eq!(unsafe { pilot_tmd_created() }, object);
    assert_eq!(get(SOURCE), 1);
    let coords = object + 0x34;
    assert_eq!(get(object + 8), coords);
    assert_eq!(get(object + 0xc), 0x84);
    assert_eq!(get(object + 0x10), SOURCE);
    assert_eq!(get(object + 0x14), 0x40 << 16);
    assert_eq!(get(object + 0x18), 0);
    assert_eq!(get(object + 0x1c), LIGHT);
    assert_eq!(get(object + 0x20), COLOR);
    assert_eq!(get(object + 0x30), 3);

    let shared = tmd_source::read(SOURCE, get);
    assert_eq!((shared.parts, shared.counts, shared.verts, shared.skeleton), (3, COUNTS, VERTS, SKELETON));
    let mut words = vec![object, coords, get(object + 0xc), get(object + 0x14)];
    for part in 0..3u32 {
        let coord = coords + part * 0x50;
        assert_eq!(get(coord), 0);
        for word in 0..8 {
            let copied = get(coord + 4 + word * 4);
            assert_eq!(copied, get(shared.skeleton + part * 0x24 + word * 4));
            words.push(copied);
        }
        let parent = get(coord + 0x4c);
        let index = get(shared.skeleton + part * 0x24 + 0x20);
        assert_eq!(parent, if index == part { VIEW_COORD } else { coords + index * 0x50 });
        words.push(parent);
    }
    assert_eq!(get(coords + 0x4c + 0x50), VIEW_COORD);

    assert_eq!(unsafe { pilot_tmd_alloc(object) }, 1);
    assert_eq!(unsafe { pilot_tmd_calls() }, 2);
    assert_eq!(unsafe { pilot_tmd_last_size() }, 0x80);
    assert_eq!(unsafe { pilot_tmd_last_aux() }, 1);
    let buffer = get(object + 0x18);
    assert_eq!(buffer, (object + 0x34 + 3 * 0x50 + 15) & !15);
    assert_eq!(get(object + 0x14), 0x40 << 16);
    assert_eq!(get(CURSOR), CURSOR);
    assert_eq!(unsafe { pilot_tmd_alloc(object) }, 0);
    assert_eq!(unsafe { pilot_tmd_calls() }, 2);
    unsafe { pilot_tmd_free(object) };
    assert_eq!(unsafe { pilot_tmd_freed() }, buffer);
    assert_eq!(get(object + 0x18), 0);
    words.push(buffer);
    assert_eq!(unsafe { pc_bind_window(0) }, 1);
    words
}

fn queue_case(base: u64) {
    assert_eq!(unsafe { pc_bind_window(base as usize) }, 1);
    let addr = 0x80004000;
    let entry = pc_ptr(addr).cast();
    let poll = 0x8017d5d0;
    for (i, value) in [0, 123, poll, poll + 8, poll + 16].into_iter().enumerate() {
        put(addr + i as u32 * 4, value);
    }
    unsafe { pilot_port() };
    unsafe { pilot_image(0) };
    assert_eq!(unsafe { pilot_queue(entry, 0) }, 0);
    assert_eq!(unsafe { pilot_queue(entry, 0) }, -7);
    assert_eq!(unsafe { pilot_queue(entry, 1) }, 0);
    put(addr + 12, 0);
    put(addr + 16, 0);
    assert_eq!(unsafe { pilot_queue(entry, 0) }, -7);
    assert_eq!(unsafe { pilot_queue(entry, 1) }, 0);
    assert_eq!(calls::call_psx(poll + 16, &[addr]), 0);
    assert_eq!(calls::call_psx(poll + 8, &[]), 0);
    unsafe { pilot_image(1) };
    unsafe { pilot_image(2) };
    assert_eq!(unsafe { pilot_queue(entry, 0) }, 42);
    assert_eq!(calls::call_psx(poll, &[addr]), 42);
    assert_eq!(get(addr + 8), poll);
    assert_eq!(unsafe { pc_bind_window(0) }, 1);
}

fn main() {
    assert_eq!(unsafe { width() } as usize, std::mem::size_of::<usize>());
    assert_eq!(std::mem::size_of::<usize>(), 8);
    for address in [0, 0x10000, 0x80000000, WINDOW - 0x4000] {
        let result = unsafe { probe_page(address) };
        println!("low {address:#x} -> {result}");
        assert_eq!(result, 1); // KERN_INVALID_ADDRESS
    }
    let mut base = 0;
    assert_eq!(unsafe { reserve_window(&mut base) }, 0);
    println!("window {base:#x} size {WINDOW:#x}");
    assert!(base >= WINDOW && base % WINDOW == 0);
    for offset in [0, WINDOW / 2, WINDOW - 0x4000] {
        assert_eq!(unsafe { probe_page(base + offset) }, 3); // KERN_NO_SPACE
    }
    let mut other = 0;
    assert_eq!(unsafe { reserve_window(&mut other) }, 0);
    assert_ne!(base, other);
    for start in [base, other] {
        assert_eq!(unsafe { map_window(start) }, 0);
    }
    assert_eq!(exercise(base, other), exercise(other, base));
    assert_eq!(tmd_case(base), tmd_case(other));
    pilot_irq::exercise();
    queue_case(base);
    queue_case(other);
    println!("queue OK");
    let mut reference = None;
    for start in [base, other] {
        assert_eq!(unsafe { pc_bind_window(start as usize) }, 1);
        let rows = pilot_read::exercise();
        assert_eq!(reference.get_or_insert_with(|| rows.clone()), &rows);
        assert_eq!(unsafe { pc_bind_window(0) }, 1);
    }
    for start in [base, other] {
        assert_eq!(unsafe { release_window(start) }, 0);
        assert_eq!(unsafe { probe_page(start) }, 0);
    }
    let rows = reference.unwrap();
    if let Some(path) = std::env::args_os().nth(1) {
        use std::io::Write;
        let mut file = std::fs::File::create_new(path).unwrap();
        writeln!(file, r#"{{"type":"case","version":1,"name":"irq","revision":"{}","architecture":"aarch64","config":{{}},"seed":{},"inputs":["irq"]}}"#, option_env!("PE2_COMMIT").unwrap_or("local"), 0x504532).unwrap();
        for row in &rows {
            writeln!(file, "{row}").unwrap();
        }
        writeln!(file, r#"{{"type":"end","count":{},"status":"ok"}}"#, rows.len()).unwrap();
    }
    println!("irq read OK {} states", rows.len());
    println!("tmd OK");
    println!("memory OK {base:#x} {other:#x}");
}
