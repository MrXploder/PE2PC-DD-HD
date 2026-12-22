use std::{io::Write, sync::{OnceLock,mpsc},time::{Duration,Instant}};
static LOG: OnceLock<(Instant,mpsc::SyncSender<(u128,String)>)> = OnceLock::new();
pub fn start() {
    let Some(home) = std::env::var_os("PE2_HOME") else { return };
    let path = std::path::PathBuf::from(home).join("camaras-8x.log");
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) else { return };
    let _ = writeln!(file,"SESSION {:?} elapsed_us",std::time::SystemTime::now());
    let (tx,rx) = mpsc::sync_channel::<(u128,String)>(8192);
    let origin = Instant::now();
    if std::thread::Builder::new().name("camera-log".into()).spawn(move || {
        let mut out = std::io::BufWriter::new(&mut file);
        let mut last = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok((t,s)) => { let _ = writeln!(out,"{t} {s}"); }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                _ => {}
            }
            if last.elapsed().as_millis() >= 100 {
                let _ = out.flush();
                last = Instant::now();
            }
        }
    }).is_ok() { let _ = LOG.set((origin,tx)); }
}
pub fn event(args: std::fmt::Arguments<'_>) {
    if let Some((start,tx)) = LOG.get() {
        let _ = tx.try_send((start.elapsed().as_micros(),args.to_string()));
    }
}
