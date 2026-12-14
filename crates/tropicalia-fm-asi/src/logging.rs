//! `tropicalia-fm.log` next to the plugin. Appends, one line per event, with a millisecond clock since load.
//! Never panics: a log that cannot be written is silently skipped (the game must not be affected).

use std::io::Write;
use std::sync::Mutex;
use std::time::Instant;

pub const FILE_NAME: &str = "tropicalia-fm.log";

static LOCK: Mutex<Option<Instant>> = Mutex::new(None);

fn write(level: &str, msg: &str) {
    let Ok(mut t0) = LOCK.lock() else { return };
    let start = *t0.get_or_insert_with(Instant::now);
    let path = crate::win::module_dir().join(FILE_NAME);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{:>10.3} {level:<5} {msg}", start.elapsed().as_secs_f64());
    }
}

pub fn info(msg: &str) {
    write("INFO", msg);
}

pub fn warn(msg: &str) {
    write("WARN", msg);
}
