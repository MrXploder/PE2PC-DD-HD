use crate::irq;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn pcgte_save(out: *mut u32);
    fn pcgte_restore(input: *const u32);
    fn pilot_reset(playing: i32) -> u32;
    fn pilot_blank() -> u32;
    fn pilot_spin(word: *mut u32, mode: i32) -> u32;
}

static LATENCY: Mutex<Vec<u128>> = Mutex::new(Vec::new());
static ORDER: AtomicU32 = AtomicU32::new(0);

#[path = "../crates/pe2-host/src/runtime/field.rs"]
mod field;

#[unsafe(no_mangle)]
extern "C" fn pilot_start_blanks() {
    schedule_blank(Instant::now() + field::FIELD, 1);
}

fn schedule_blank(at: Instant, tick: u32) {
    irq::schedule(
        at,
        Box::new(move || {
            let now = Instant::now();
            LATENCY.lock().unwrap().push(now.duration_since(at).as_nanos());
            if tick < 34 {
                schedule_blank(field::next(at, now), tick + 1);
            }
            assert_eq!(
                unsafe { pilot_blank() },
                match tick {
                    1..=32 => 1,
                    33 => 2,
                    _ => 4,
                }
            );
        }),
    );
}

pub fn exercise() {
    irq::start();
    let owner = std::thread::current().id();
    let before = std::array::from_fn::<_, 64, _>(|i| i as u32 + 1);
    unsafe { pcgte_restore(before.as_ptr()) };
    let at = Instant::now();
    for (index, due) in [(2, at), (1, at - Duration::from_millis(1)), (3, at)] {
        irq::schedule(
            due,
            Box::new(move || {
                assert_eq!(owner, std::thread::current().id());
                assert!(irq::in_handler());
                assert_eq!(ORDER.fetch_add(1, Ordering::SeqCst) + 1, index);
                unsafe { pcgte_restore([0; 64].as_ptr()) };
                irq::pc_irq_poll();
                assert_eq!(ORDER.load(Ordering::SeqCst), index);
            }),
        );
    }
    let g = irq::guard();
    irq::pc_irq_poll();
    assert_eq!(ORDER.load(Ordering::SeqCst), 0);
    drop(g);
    assert!(!irq::set_game_masked(true));
    irq::pc_irq_poll();
    assert_eq!(ORDER.load(Ordering::SeqCst), 0);
    assert!(irq::set_game_masked(false));
    irq::set_paused(true);
    let resume = std::thread::spawn(|| {
        irq::pc_irq_poll();
        std::thread::sleep(Duration::from_millis(3));
        assert_eq!(ORDER.load(Ordering::SeqCst), 0);
        irq::set_paused(false);
    });
    irq::pc_irq_poll();
    resume.join().unwrap();
    assert_eq!(ORDER.load(Ordering::SeqCst), 3);
    let mut after = [0; 64];
    unsafe { pcgte_save(after.as_mut_ptr()) };
    assert_eq!(before, after);
    let outer = irq::guard();
    std::mem::forget(irq::guard());
    irq::schedule(
        Instant::now(),
        Box::new(|| {
            assert!(irq::diagnostic_state().3);
            ORDER.store(4, Ordering::SeqCst);
        }),
    );
    irq::wait_until(|| ORDER.load(Ordering::SeqCst) == 4);
    assert_eq!(irq::diagnostic_state().0, 2);
    drop(irq::Guard::forgotten());
    drop(outer);
    let started = Instant::now();
    irq::schedule(
        started + Duration::from_millis(1),
        Box::new(|| {
            ORDER.store(5, Ordering::SeqCst);
        }),
    );
    irq::pc_console_cpu_time(338_688);
    assert!(started.elapsed() >= Duration::from_millis(10));
    assert_eq!(ORDER.load(Ordering::SeqCst), 5);
    for mode in 0..3 {
        let mut word = 0;
        let address = std::ptr::addr_of_mut!(word) as usize;
        let due = Instant::now() + Duration::from_millis(if mode == 0 { 0 } else { 2 });
        irq::schedule(due, Box::new(move || unsafe { (address as *mut u32).write(9) }));
        assert_eq!(unsafe { pilot_spin(&raw mut word, mode) }, 9);
    }
    assert_eq!(unsafe { pilot_reset(0) }, 0);
    assert_eq!(unsafe { pilot_reset(1) }, 34);
    let mut latency = LATENCY.lock().unwrap();
    latency.sort_unstable();
    assert_eq!(latency.len(), 34);
    println!("irq OK 34 blanks latency_ns median={} max={}", (latency[16] + latency[17]) / 2, latency[33]);
}
