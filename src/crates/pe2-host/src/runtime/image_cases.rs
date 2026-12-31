use std::ffi::c_char;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use super::{call_psx, memory_cases, mips, pc_thunk_at};
use crate::synthetic::{HARDWARE, case, record};

pub(super) const LOAD: u32 = 0x801F_0000;
const ENTRY: u32 = LOAD + 20;
pub(super) const CALLBACK: u32 = LOAD + 48;
const SIZE: usize = 32;
type Native = extern "C" fn(u32, u32, u32, u32) -> u32;

#[repr(C)]
struct Thunk {
    address: u32,
    native: Native,
}

#[repr(C)]
struct Image {
    name: *const c_char,
    thunks: *const Thunk,
    count: u32,
    load: u32,
    size: u32,
    code_size: u32,
    prefix_hash: u64,
    full_hash: u64,
    text_start: u32,
    text_hash: u64,
    text_prefix_hash: u64,
}

#[repr(C)]
struct Slot {
    load: u32,
    installed: i32,
    head: u64,
    gone: i32,
    gone_head: u64,
}

unsafe extern "C" {
    fn pc_scan_image_slot(slot: *mut Slot, images: *const Image, count: u32) -> i32;
    fn pc_install_image_thunks(image: *const Image) -> i32;
    fn pc_clear_thunks(start: u32, size: u32);
}

static SLOT: Mutex<Option<Slot>> = Mutex::new(None);

extern "C" fn first(value: u32, _: u32, _: u32, _: u32) -> u32 {
    value.wrapping_add(1)
}

extern "C" fn second(value: u32, _: u32, _: u32, _: u32) -> u32 {
    value.wrapping_sub(1)
}

pub(super) fn bytes(id: u8) -> [u8; SIZE] {
    let mut data = [id; SIZE];
    data[20..25].fill(0);
    data
}

fn hash(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf29ce484222325, |h, &byte| (h ^ u64::from(byte)).wrapping_mul(0x100000001b3))
}

fn image(name: &'static std::ffi::CStr, thunk: &Thunk, id: u8) -> Image {
    let data = bytes(id);
    Image {
        name: name.as_ptr(),
        thunks: thunk,
        count: 1,
        load: LOAD,
        size: SIZE as u32,
        code_size: SIZE as u32,
        prefix_hash: hash(&data[..16]),
        full_hash: hash(&data),
        text_start: 0,
        text_hash: 0,
        text_prefix_hash: 0,
    }
}

pub(super) fn scan_if_active() -> bool {
    let mut state = SLOT.lock().unwrap();
    let Some(slot) = state.as_mut() else { return false };
    let a = Thunk { address: ENTRY, native: first };
    let b = Thunk { address: ENTRY, native: second };
    let images = [image(c"synthetic-a", &a, 1), image(c"synthetic-b", &b, 2)];
    unsafe { pc_scan_image_slot(slot, images.as_ptr(), images.len() as u32) };
    true
}

pub(super) struct Modules;

impl Modules {
    pub(super) fn start() -> Self {
        memory_cases::init_test_memory();
        *SLOT.lock().unwrap() = Some(Slot { load: LOAD, installed: -1, head: 0, gone: -1, gone_head: 0 });
        Self
    }

    pub(super) fn install_callback(&self, native: Native) {
        let thunk = Thunk { address: CALLBACK, native };
        let callback = Image { load: CALLBACK, size: 8, code_size: 8, ..image(c"synthetic-cd", &thunk, 0) };
        assert_eq!(unsafe { pc_install_image_thunks(&callback) }, 1);
    }
}

impl Drop for Modules {
    fn drop(&mut self) {
        *SLOT.lock().unwrap() = None;
        unsafe { pc_clear_thunks(LOAD, 64) };
    }
}

pub(super) fn installed() -> bool {
    unsafe { pc_thunk_at(ENTRY) != 0 }
}

pub(super) fn dispatch(id: u8, value: u32) -> u32 {
    assert_eq!(installed(), id != 0, "thunk at {ENTRY:#010x}, module {id}");
    if id == 0 {
        return 0;
    }
    let before = mips::CUR_PC.load(Ordering::Relaxed);
    let result = call_psx(ENTRY, &[value]);
    assert_eq!(mips::CUR_PC.load(Ordering::Relaxed), before, "unexpected interpreter");
    let expected = if id == 1 { value.wrapping_add(1) } else { value.wrapping_sub(1) };
    assert_eq!(result, expected, "module {id}, value {value:#010x}");
    result
}

pub(super) fn load(id: u8, length: usize, value: u32) {
    let data = bytes(id);
    unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), super::memory::pc_ptr(LOAD), length) };
    super::scan_images();
    let active = if length == SIZE { id } else { 0 };
    let result = dispatch(active, value);
    super::scan_images();
    assert_eq!(installed(), active != 0);
    record(
        "module",
        &[
            ("address", ENTRY.into()),
            ("id", id.into()),
            ("length", length as u64),
            ("installed", active.into()),
            ("argument", value.into()),
            ("result", result.into()),
        ],
    );
}

#[test]
fn synthetic_module_switches() {
    let _case = case("modules");
    let _hardware = HARDWARE.lock().unwrap();
    let _modules = Modules::start();
    for (id, length, value) in
        [(1, SIZE, u32::MAX), (1, SIZE, 0), (2, SIZE, 0), (0, SIZE, 0), (1, SIZE, 1), (2, 16, 1), (2, SIZE, 1)]
    {
        load(id, length, value);
    }
    let mut seed = 0x504532u32;
    let mut active = 2;
    for _ in 0..64 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let id = (seed % 3) as u8;
        if id != 0 && id != active && seed & 0x100 != 0 {
            load(id, 16, seed);
        }
        load(id, SIZE, seed);
        active = id;
    }
}
