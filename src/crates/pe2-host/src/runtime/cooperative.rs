use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

include!("scheduled.rs");

unsafe extern "C" {
    fn pcgte_save(out: *mut u32);
    fn pcgte_restore(input: *const u32);
}

struct Queue {
    events: BinaryHeap<Reverse<Scheduled>>,
    seq: u64,
}

static OWNER: OnceLock<Thread> = OnceLock::new();
static QUEUE: Mutex<Queue> = Mutex::new(Queue { events: BinaryHeap::new(), seq: 0 });
static DEPTH: AtomicU32 = AtomicU32::new(0);
static MASKED: AtomicBool = AtomicBool::new(false);
static HANDLING: AtomicBool = AtomicBool::new(false);
static WAITING: AtomicBool = AtomicBool::new(false);
pub static PAUSED: AtomicBool = AtomicBool::new(false);
pub static DELIVERED: AtomicU64 = AtomicU64::new(0);
pub static BLOCKED_NS: AtomicU64 = AtomicU64::new(0);
pub static HANDLER_NS: AtomicU64 = AtomicU64::new(0);

pub fn start() {
    OWNER.set(thread::current()).expect("interrupts already started");
}

fn on_owner() -> bool {
    OWNER.get().is_some_and(|owner| owner.id() == thread::current().id())
}

pub fn schedule(at: Instant, handler: Handler) {
    let owner = OWNER.get().expect("interrupts not started");
    let mut q = QUEUE.lock().unwrap();
    let seq = q.seq;
    q.seq += 1;
    let earliest = q.events.peek().is_none_or(|Reverse(event)| at < event.at);
    q.events.push(Reverse(Scheduled { at, seq, handler }));
    drop(q);
    if earliest {
        owner.unpark();
    }
}

pub struct Guard(());

pub fn guard() -> Guard {
    DEPTH.fetch_add(1, Ordering::SeqCst);
    Guard(())
}

impl Guard {
    pub fn forgotten() -> Guard {
        Guard(())
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        DEPTH.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn set_game_masked(masked: bool) -> bool {
    MASKED.swap(masked, Ordering::SeqCst)
}

pub fn in_handler() -> bool {
    HANDLING.load(Ordering::SeqCst)
}

pub fn set_paused(on: bool) {
    if let Some(owner) = OWNER.get() {
        PAUSED.store(on, Ordering::SeqCst);
        owner.unpark();
    }
}

fn next() -> Option<Instant> {
    QUEUE.lock().unwrap().events.peek().map(|Reverse(event)| event.at)
}

pub fn diagnostic_state() -> (u32, bool, bool, bool, bool, bool) {
    (
        DEPTH.load(Ordering::SeqCst),
        next().is_some_and(|at| at <= Instant::now()),
        in_handler(),
        WAITING.load(Ordering::SeqCst),
        MASKED.load(Ordering::SeqCst),
        PAUSED.load(Ordering::SeqCst),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn pc_irq_poll() {
    if !on_owner() || in_handler() || DEPTH.load(Ordering::SeqCst) != 0 {
        return;
    }
    loop {
        while PAUSED.load(Ordering::SeqCst) {
            thread::park();
        }
        if MASKED.load(Ordering::SeqCst) {
            return;
        }
        let event = {
            let mut q = QUEUE.lock().unwrap();
            if q.events.peek().is_none_or(|Reverse(event)| event.at > Instant::now()) {
                return;
            }
            HANDLING.store(true, Ordering::SeqCst);
            if PAUSED.load(Ordering::SeqCst) {
                HANDLING.store(false, Ordering::SeqCst);
                continue;
            }
            q.events.pop().unwrap().0
        };
        let started = Instant::now();
        BLOCKED_NS.fetch_add(started.duration_since(event.at).as_nanos() as u64, Ordering::Relaxed);
        let mut registers = [0; 64];
        unsafe { pcgte_save(registers.as_mut_ptr()) };
        (event.handler)();
        unsafe { pcgte_restore(registers.as_ptr()) };
        HANDLER_NS.fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
        DELIVERED.fetch_add(1, Ordering::Relaxed);
        HANDLING.store(false, Ordering::SeqCst);
        if DEPTH.load(Ordering::SeqCst) != 0 {
            return;
        }
    }
}

pub fn wait_until(cond: impl FnMut() -> bool) {
    wait(cond, None);
}

fn wait(mut cond: impl FnMut() -> bool, until: Option<Instant>) {
    if in_handler() || !on_owner() {
        return;
    }
    while !cond() {
        let saved = DEPTH.swap(0, Ordering::SeqCst);
        WAITING.store(true, Ordering::SeqCst);
        pc_irq_poll();
        WAITING.store(false, Ordering::SeqCst);
        DEPTH.fetch_add(saved, Ordering::SeqCst);
        if cond() {
            return;
        }
        let now = Instant::now();
        let limit = until.map_or(Duration::from_millis(2), |at| at.saturating_duration_since(now));
        let delay = next()
            .filter(|_| !MASKED.load(Ordering::SeqCst))
            .map_or(limit, |at| at.saturating_duration_since(now).min(limit));
        thread::park_timeout(delay);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn pc_console_cpu_time(cycles: u32) {
    if cycles == 0 || !on_owner() || in_handler() || crate::controls::fast_loading() {
        return;
    }
    let until = Instant::now() + Duration::from_nanos(u64::from(cycles) * 1_000_000_000 / 33_868_800);
    wait(|| Instant::now() >= until, Some(until));
}
