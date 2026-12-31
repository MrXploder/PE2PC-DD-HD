use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::{
    io::Write,
    sync::{OnceLock, mpsc},
    time::{Duration, Instant},
};
static PRESENT: AtomicU32 = AtomicU32::new(0);
static LATCH: AtomicU32 = AtomicU32::new(0);
static STEP: AtomicU32 = AtomicU32::new(0);
static MENU: AtomicU32 = AtomicU32::new(0);
static SLOT: AtomicU32 = AtomicU32::new(0);
static ITEM: AtomicU32 = AtomicU32::new(0);
static PAD: AtomicU32 = AtomicU32::new(0);
static CHANGES: AtomicU32 = AtomicU32::new(0);
static FIRE: AtomicU32 = AtomicU32::new(0);
static SKIP: AtomicU32 = AtomicU32::new(0);
static DROPPED: AtomicU32 = AtomicU32::new(0);

pub fn stage(n: u32) {
    STEP.store(n, Relaxed);
}
pub fn presented() {
    stage(0);
    PRESENT.fetch_add(1, Relaxed);
}
pub fn latched() {
    LATCH.fetch_add(1, Relaxed);
}
pub fn pad(held: u16) {
    if PAD.swap(held as u32, Relaxed) != held as u32 {
        CHANGES.fetch_add(1, Relaxed);
    }
}
pub fn fire(skip: bool) {
    FIRE.fetch_add(1, Relaxed);
    if skip {
        SKIP.fetch_add(1, Relaxed);
    }
}

// No allocations or locks on the interrupted game thread.
#[unsafe(no_mangle)]
pub extern "C" fn pc_item_diag(step: i32, slot: i32, item: i32) {
    if slot >= 0 {
        SLOT.store(slot as u32, Relaxed);
    }
    if step == 3 || step == 1 {
        ITEM.store(item as u32, Relaxed);
    }
    MENU.store(step as u32, Relaxed);
}

fn start_monitor(home: &std::ffi::OsStr) {
    use crate::runtime::irq;
    let path = std::path::PathBuf::from(home).join("diagnostico.log");
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) else {
        eprintln!("pe2: cannot open diagnostic log");
        return;
    };
    let _ = writeln!(
        file,
        "SESSION unix_ms={} pid={} render=0:done,1:front,2:acquire,3:submit,4:present menu=0:closed,1:open,2:input,3:armor,4:weapon,5:backdrop,6:ready,7:queue,8:queued",
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis(),
        std::process::id()
    );
    let _ = std::thread::Builder::new().name("diagnostic".into()).spawn(move || {
        let origin = Instant::now();
        let mut last = origin;
        let mut progress = origin;
        let mut previous = 0;
        let mut warning = false;
        let mut line = Vec::with_capacity(1024);
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let now = Instant::now();
            let frames = PRESENT.load(Relaxed);
            let delta = frames.wrapping_sub(previous);
            previous = frames;
            let (guard,pending,handler,waiting,masked,paused) = irq::diagnostic_state();
            if delta != 0 || frames == 0 || paused { progress = now; }
            let stall = now.duration_since(progress).as_millis();
            let stuck = stall >= 1500;
            let tag = match (warning,stuck) {
                (false,true) => "STALL", (true,false) => "RESUME", _ => "sample"
            };
            warning = stuck;
            line.clear();
            let _ = writeln!(line, "{}ms {tag} dt={} frames={delta} idle_ms={stall} render={} latch={} irq={} guard={guard} pending={pending} handler={handler} waiting={waiting} masked={masked} paused={paused} menu={} slot={} item={} pad={:04x} changes={} fire_tri={} skipped={} dropped={}",
                now.duration_since(origin).as_millis(), now.duration_since(last).as_millis(),
                STEP.load(Relaxed), LATCH.load(Relaxed), irq::DELIVERED.load(Relaxed),
                MENU.load(Relaxed), SLOT.load(Relaxed), ITEM.load(Relaxed), PAD.load(Relaxed),
                CHANGES.load(Relaxed), FIRE.swap(0,Relaxed), SKIP.swap(0,Relaxed), DROPPED.load(Relaxed));
            if file.write_all(&line).is_err() { break; }
            last = now;
        }
    });
}

static LOG: OnceLock<(Instant, mpsc::SyncSender<(u128, String)>)> = OnceLock::new();
pub fn start() {
    let Some(home) = std::env::var_os("PE2_HOME") else { return };
    start_monitor(&home);
    let path = std::path::PathBuf::from(home).join("camaras-8x.log");
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) else { return };
    let _ = writeln!(file, "SESSION {:?} elapsed_us", std::time::SystemTime::now());
    let (tx, rx) = mpsc::sync_channel::<(u128, String)>(8192);
    let origin = Instant::now();
    if std::thread::Builder::new()
        .name("camera-log".into())
        .spawn(move || {
            let mut out = std::io::BufWriter::new(&mut file);
            let mut last = Instant::now();
            loop {
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok((t, s)) => {
                        let _ = writeln!(out, "{t} {s}");
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    _ => {}
                }
                if last.elapsed().as_millis() >= 100 {
                    let _ = out.flush();
                    last = Instant::now();
                }
            }
        })
        .is_ok()
    {
        let _ = LOG.set((origin, tx));
    }
}
pub fn event(args: std::fmt::Arguments<'_>) {
    if let Some((start, tx)) = LOG.get()
        && tx.try_send((start.elapsed().as_micros(), args.to_string())).is_err()
    {
        DROPPED.fetch_add(1, Relaxed);
    }
}
