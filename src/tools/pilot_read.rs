use crate::{
    disc, irq, memory,
    runtime::{cdrom, scan_images},
};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::time::Instant;

const LOAD: u32 = 0x801f0000;
const ENTRY: u32 = LOAD + 20;
const RESULT: u32 = LOAD + 64;
static TRACE: AtomicU32 = AtomicU32::new(0);
static ORDER: AtomicU32 = AtomicU32::new(0);

unsafe extern "C" {
    fn pc_lookup_call(address: u32, signature: *const std::ffi::c_char) -> Option<extern "C" fn()>;
    fn pilot_install_ready();
    fn pilot_dispatch(entry: *mut u32, value: u32) -> u32;
    fn pcgte_save(out: *mut u32);
    fn pcgte_restore(input: *const u32);
}

fn bytes(id: u8) -> [u8; 32] {
    let mut data = [id; 32];
    data[20..25].fill(0);
    data
}

struct Sectors;

impl disc::Disc for Sectors {
    fn tracks(&self) -> &[disc::Track] {
        &[]
    }
    fn total_sectors(&self) -> u32 {
        2
    }
    fn read_sector(&mut self, lba: u32, out: &mut disc::RawSector) -> disc::Result<()> {
        let offset = lba as usize * 16;
        out[24..40].copy_from_slice(&bytes(2)[offset..offset + 16]);
        Ok(())
    }
}

fn installed() -> bool {
    unsafe { pc_lookup_call(ENTRY, c"u32_u32".as_ptr()).is_some() }
}

#[unsafe(no_mangle)]
extern "C" fn pilot_ready(status: u8, ptr: *mut u8) {
    assert!(irq::in_handler());
    assert_eq!(memory::pc_addr(ptr), Some(RESULT));
    let trace = TRACE.load(SeqCst);
    let index = match trace {
        0 => 0,
        9 => 1,
        0x91 => 2,
        _ => panic!("extra CD callback"),
    };
    assert_eq!(status, if index == 2 { 4 } else { 1 });
    assert_eq!(unsafe { ptr.cast::<[u8; 8]>().read() }, [if index == 2 { 2 } else { 34 }, 0, 0, 0, 0, 0, 0, 0]);
    TRACE.store((trace << 4) | (u32::from(installed()) << 3) | u32::from(status), SeqCst);
    if index < 2 {
        assert_eq!(cdrom::pcrt_CdGetSector(memory::pc_ptr(LOAD + index * 16), 4), 1);
    }
    let mut expected = bytes(2);
    if index == 0 {
        expected[16..].copy_from_slice(&bytes(1)[16..]);
    }
    assert_eq!(unsafe { memory::pc_ptr(LOAD | 0x20000000).cast::<[u8; 32]>().read() }, expected);
}

pub fn exercise() -> Vec<String> {
    let mut rows = Vec::new();
    let mut record = |name: &str, fields: String| {
        rows.push(format!(r#"{{"type":"state","seq":{},"name":"{name}","fields":{{{fields}}}}}"#, rows.len() + 1));
    };
    let data = memory::span(LOAD, 32, 4, false).unwrap().as_ptr().cast::<[u8; 32]>();
    let entry = memory::pc_ptr(RESULT + 8).cast::<u32>();
    unsafe {
        data.write(bytes(1));
        entry.write(ENTRY);
        pilot_install_ready();
    }
    scan_images();
    let initial = unsafe { pilot_dispatch(entry, 0) };
    assert_eq!(initial, 1);
    record(
        "module",
        format!(r#""address":"0x{ENTRY:08x}","id":1,"length":32,"installed":1,"argument":0,"result":{initial}"#),
    );
    assert!(!cdrom::bind_result(0x801ffffc));
    assert!(cdrom::bind_result(RESULT));
    cdrom::start(vec![Box::new(Sectors)]);
    cdrom::pcrt_CdReadyCallback(LOAD + 48);
    TRACE.store(0, SeqCst);
    ORDER.store(0, SeqCst);
    let start = irq::DELIVERED.load(SeqCst);
    let expected: [u32; 64] = std::array::from_fn(|i| 0x504532 + i as u32);
    let mut saved = [0; 64];
    unsafe {
        pcgte_save(saved.as_mut_ptr());
        pcgte_restore(expected.as_ptr());
    }
    let hold = irq::guard();
    irq::set_game_masked(true);
    let due = Instant::now();
    for i in 1..=3 {
        irq::schedule(
            due,
            Box::new(move || {
                assert!(irq::in_handler());
                ORDER.store(ORDER.load(SeqCst) * 16 + i, SeqCst);
                unsafe { pcgte_restore([u32::MAX; 64].as_ptr()) };
            }),
        );
    }
    assert_eq!(cdrom::pcrt_CdControlF(6, std::ptr::null()), 1);
    let polls = |ready| {
        for _ in 0..8 {
            assert_eq!(cdrom::pcrt_CdReady(1, std::ptr::null_mut()), ready);
            assert_eq!(cdrom::pcrt_CdSync(1, std::ptr::null_mut()), 2);
        }
    };
    polls(0);
    assert!(irq::diagnostic_state().1);
    assert_eq!(irq::DELIVERED.load(SeqCst), start);
    record("masked", r#""pending":1,"delivered":0,"polls":8"#.into());
    irq::set_paused(true);
    irq::set_game_masked(false);
    let resume = std::thread::spawn(move || {
        while !irq::diagnostic_state().3 {
            std::thread::yield_now();
        }
        assert!(irq::PAUSED.load(SeqCst));
        assert_eq!(irq::DELIVERED.load(SeqCst), start);
        irq::set_paused(false);
    });
    irq::wait_until(|| irq::DELIVERED.load(SeqCst) - start >= 7);
    resume.join().unwrap();
    let result = unsafe { pilot_dispatch(entry, 0) };
    assert_eq!(result, u32::MAX);
    assert_eq!(unsafe { entry.read() }, ENTRY);
    record("paused", r#""paused":1,"enabled":0,"delivered":0"#.into());
    let order = ORDER.load(SeqCst);
    assert_eq!(order, 0x123);
    for shift in [8, 4, 0] {
        record("delivery", format!(r#""order":{}"#, (order >> shift) & 15));
    }
    let mut after = [0; 64];
    unsafe {
        pcgte_save(after.as_mut_ptr());
        pcgte_restore(saved.as_ptr());
    }
    assert_eq!(after, expected);
    for (i, value) in after.iter().enumerate() {
        record("gte", format!(r#""register":{i},"value":{value}"#));
    }
    polls(4);
    let trace = TRACE.load(SeqCst);
    let delivered = irq::DELIVERED.load(SeqCst) - start;
    assert_eq!((trace, delivered), (0x91c, 7));
    record("read", format!(r#""callbacks":3,"trace":{trace},"delivered":{delivered},"result":{result},"polls":8"#));
    drop(hold);
    assert!(unsafe { pc_lookup_call(ENTRY, c"v".as_ptr()).is_none() });
    for offset in [31, 0] {
        unsafe {
            data.write(bytes(2));
        }
        scan_images();
        assert!(installed());
        unsafe {
            memory::pc_ptr(LOAD + offset).write(0xff);
        }
        scan_images();
        assert!(!installed(), "stale destination after corrupt byte {offset}");
    }
    rows
}
