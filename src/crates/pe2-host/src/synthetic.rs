use serde_json::{Value, json};
use std::cell::RefCell;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

pub(crate) static HARDWARE: Mutex<()> = Mutex::new(());

struct Log {
    output: File,
    timing: Option<File>,
    path: PathBuf,
    seq: usize,
}

thread_local! {
    static LOG: RefCell<Option<Log>> = const { RefCell::new(None) };
}

pub(crate) struct Case;

pub(crate) fn case(name: &str) -> Case {
    if let Some(dir) = std::env::var_os("PE2_CASE_DIR") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut output = File::create_new(dir.join(format!("{name}.jsonl"))).unwrap();
        let header = json!({
            "type":"case", "version":1, "name":name, "revision":env!("PE2_COMMIT"),
            "architecture":if cfg!(target_arch = "x86") { "i686" } else { std::env::consts::ARCH },
            "config":{}, "seed":0x504532, "inputs":[name]
        });
        writeln!(output, "{header}").unwrap();
        let path = dir.join(format!("{name}.timing.jsonl"));
        LOG.with_borrow_mut(|log| *log = Some(Log { output, timing: None, path, seq: 0 }));
    }
    Case
}

pub(crate) fn record(name: &str, values: &[(&str, u64)]) {
    LOG.with_borrow_mut(|log| {
        let Some(log) = log else { return };
        log.seq += 1;
        let mut fields = serde_json::Map::new();
        for &(key, value) in values {
            let field = if key.ends_with("address") { Value::String(format!("0x{value:08x}")) } else { value.into() };
            fields.insert(key.into(), field);
        }
        let row = json!({"type":"state", "seq":log.seq, "name":name, "fields":fields});
        writeln!(log.output, "{row}").unwrap();
    });
}

pub(crate) fn timing(name: &str, nanos: u64) {
    LOG.with_borrow_mut(|log| {
        let Some(log) = log else { return };
        let file = log.timing.get_or_insert_with(|| File::create_new(&log.path).unwrap());
        let row = json!({"seq":log.seq, "name":name, "ns":nanos});
        writeln!(file, "{row}").unwrap();
    });
}

impl Drop for Case {
    fn drop(&mut self) {
        if let Some(mut log) = LOG.take() {
            let mut end = json!({"type":"end", "count":log.seq, "status":"ok"});
            if std::thread::panicking() {
                end["status"] = "fail".into();
                end["reason"] = "falló la prueba".into();
                let _ = writeln!(log.output, "{end}");
            } else {
                writeln!(log.output, "{end}").unwrap();
            }
        }
    }
}

#[link(name = "pe2tests", kind = "static")]
unsafe extern "C" {
    fn pc_test_gte() -> i32;
    fn pcgte_save(words: *mut u32);
}

#[test]
fn gte() {
    let _case = case("gte");
    let _hardware = HARDWARE.lock().unwrap();
    let result = unsafe { pc_test_gte() };
    record("gte", &[("result", result as u64)]);
    assert_eq!(result, 0);
    let mut registers = [0u32; 64];
    unsafe { pcgte_save(registers.as_mut_ptr()) };
    for (index, value) in registers.into_iter().enumerate() {
        record("register", &[("index", index as u64), ("value", value.into())]);
    }
}
