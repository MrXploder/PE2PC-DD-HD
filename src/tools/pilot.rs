const WINDOW: u64 = 1 << 32;

extern "C" {
    fn width() -> i32;
    fn reserve_window(base: *mut u64) -> i32;
    fn release_window(base: u64) -> i32;
    fn probe_page(address: u64) -> i32;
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
    assert_eq!(unsafe { release_window(base) }, 0);
    assert_eq!(unsafe { probe_page(base) }, 0);
}
