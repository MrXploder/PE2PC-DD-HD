//! Address translation only. Callers own bounds, aliasing and the lifetime of the mapping.
#[cfg(target_pointer_width = "64")]
unsafe extern "C" {
    #[link_name = "pc_ptr"]
    fn translate(addr: u32) -> *mut u8;
    fn pc_try_addr(ptr: *const u8, out: *mut u32) -> i32;
    fn pc_span(addr: u32, len: usize, alignment: usize, optional: i32) -> *mut u8;
}

#[inline]
pub(crate) fn pc_ptr(addr: u32) -> *mut u8 {
    #[cfg(target_pointer_width = "32")]
    return addr as *mut u8;
    #[cfg(target_pointer_width = "64")]
    unsafe {
        translate(addr)
    }
}

#[cfg(target_pointer_width = "32")]
pub(crate) fn pc_addr(ptr: *const u8) -> Option<u32> {
    Some(ptr as u32)
}

#[cfg(target_pointer_width = "64")]
pub(crate) fn pc_addr(ptr: *const u8) -> Option<u32> {
    let mut addr = 0;
    // The C side compares addresses without reading the pointed-to object.
    (unsafe { pc_try_addr(ptr, &mut addr) } != 0).then_some(addr)
}

#[cfg(target_pointer_width = "64")]
pub(crate) fn span(addr: u32, len: usize, alignment: usize, optional: bool) -> Option<std::ptr::NonNull<u8>> {
    std::ptr::NonNull::new(unsafe { pc_span(addr, len, alignment, optional.into()) })
}
