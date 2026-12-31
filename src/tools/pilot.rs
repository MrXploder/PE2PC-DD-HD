const WINDOW: u64 = 1 << 32;

#[path = "../crates/pe2-host/src/runtime/memory.rs"]
mod memory;
use memory::{pc_addr, pc_ptr, span};

unsafe extern "C" {
    fn map_window(base: u64) -> i32;
    fn pc_bind_window(base: usize) -> i32;
    fn pilot_store(address: u32, target: u32) -> u32;
    fn pilot_load(address: u32) -> u32;
    fn width() -> i32;
    fn reserve_window(base: *mut u64) -> i32;
    fn release_window(base: u64) -> i32;
    fn probe_page(address: u64) -> i32;
}

const RAM: u32 = 0x8000_0000;
const MIRROR: u32 = 0xa000_0000;
const SPAD: u32 = 0x1f80_0000;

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
    for start in [base, other] {
        assert_eq!(unsafe { release_window(start) }, 0);
        assert_eq!(unsafe { probe_page(start) }, 0);
    }
    println!("memory OK {base:#x} {other:#x}");
}
