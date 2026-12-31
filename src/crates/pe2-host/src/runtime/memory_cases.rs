use std::sync::OnceLock;

use super::mips;
use crate::synthetic::record;

const RAM: u32 = 0x8000_0000;
const KSEG1: u32 = 0xA000_0000;
const SCRATCHPAD: u32 = 0x1F80_0000;
const RAM_SIZE: u32 = 0x20_0000;
const SCRATCHPAD_SIZE: u32 = 0x400;

unsafe extern "C" {
    fn pc_memory_init() -> i32;
    fn pc_test_memory_write(address: u32, length: u32, optional: i32, value: u8) -> i32;
}

pub(crate) fn init_test_memory() {
    static STATUS: OnceLock<i32> = OnceLock::new();
    assert_eq!(*STATUS.get_or_init(|| unsafe { pc_memory_init() }), 0, "pc_memory_init");
}

fn resolve(address: u32, length: u32, optional: bool) -> Option<u32> {
    if length == 0 || (optional && address == 0) {
        return None;
    }
    let end = address.checked_add(length)?;
    for base in [0, RAM, KSEG1] {
        if address >= base && end <= base + RAM_SIZE {
            return Some(RAM + (address - base));
        }
    }
    (address >= SCRATCHPAD && end <= SCRATCHPAD + SCRATCHPAD_SIZE).then_some(address)
}

fn check(address: u32, length: u32, optional: bool, value: u8, expected: Option<u32>) {
    let resolved = resolve(address, length, optional);
    assert_eq!(resolved, expected, "Rust: {address:#010x} + {length:#x}, optional={optional}");
    let status = unsafe { pc_test_memory_write(address, length, optional.into(), value) };
    assert_eq!(status != 0, expected.is_some(), "C: {address:#010x} + {length:#x}, optional={optional}");
    if let Some(start) = resolved {
        for offset in [0, length - 1] {
            let canonical = (start + offset) as *mut u8;
            let alias = mips::host(address + offset).unwrap();
            let pointer = if status == 2 { canonical } else { alias };
            if address + offset < 0x10000 || address >= KSEG1 {
                assert_eq!(alias, canonical, "unexpected mirror at {address:#010x} + {offset:#x}");
            }
            unsafe {
                assert_eq!(canonical.read_volatile(), value, "C write at {address:#010x} + {offset:#x}");
                canonical.write_volatile(!value);
                assert_eq!(pointer.read_volatile(), !value, "Rust read at {address:#010x} + {offset:#x}");
                canonical.write_volatile(value);
            }
        }
    }
    record(
        "memory",
        &[
            ("address", address.into()),
            ("length", length.into()),
            ("optional", optional.into()),
            ("valid", expected.is_some().into()),
            ("value", value.into()),
            ("_mapped", (status == 1).into()),
        ],
    );
}

#[test]
fn ram_mirrors_scratchpad_and_bounds() {
    let _case = crate::synthetic::case("memory");
    let _hardware = crate::synthetic::HARDWARE.lock().unwrap();
    init_test_memory();
    let mut seed = 0x504532u32;
    for base in [0, RAM, KSEG1, SCRATCHPAD] {
        let (canonical, size) = if base == SCRATCHPAD { (SCRATCHPAD, SCRATCHPAD_SIZE) } else { (RAM, RAM_SIZE) };
        for offset in [0, 1, size - 1] {
            check(base + offset, 1, false, seed as u8, Some(canonical + offset));
        }
        for _ in 0..16 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let offset = seed % size.min(0x1E0000);
            check(base + offset, 1, false, (seed >> 24) as u8, Some(canonical + offset));
        }
        check(base, size, false, 0xA5, Some(canonical));
        check(base, size + 1, false, 0x5A, None);
        check(base + size - 1, 2, false, 0x5A, None);
        check(base + size, 1, false, 0x5A, None);
        check(base, u32::MAX, false, 0x5A, None);
        assert_eq!(unsafe { (canonical as *const u8).read_volatile() }, 0xA5);
        assert_eq!(unsafe { ((canonical + size - 1) as *const u8).read_volatile() }, 0xA5);
    }
    check(0xFFFF, 2, false, 0x13, Some(RAM + 0xFFFF));
    check(0x10000, 1, true, 0x77, Some(RAM + 0x10000));
    check(0, 1, false, 0x42, Some(RAM));
    check(0, 1, true, 0x99, None);
    check(u32::MAX, 2, false, 0x99, None);
    assert_eq!(unsafe { (RAM as *const u8).read_volatile() }, 0x42);
}
