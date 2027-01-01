unsafe extern "C" {
    fn pc_call_words(addr: u32, args: *const u32, count: usize) -> u32;
}

pub fn call_psx(addr: u32, args: &[u32]) -> u32 {
    unsafe { pc_call_words(addr, args.as_ptr(), args.len()) }
}
