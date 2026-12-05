// DBox's own log: ~/Library/Logs/DBox/dbox.log, with levels and automatic rotation.
//
//   dlog::info("apprun", "...");  dlog::warn(..);  dlog::error(..);  dlog::debug(..)
//
// Default level: info. Enable debug (e.g. detailed dock.rs logging): DBOX_LOG=debug.
// Rotation: when MAX_BYTES is exceeded, dbox.log -> dbox.1.log -> dbox.2.log (keeping KEEP old copies).
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_BYTES: u64 = 2 * 1024 * 1024;
const KEEP: usize = 2;

#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub enum Level {
    Debug = 0,
    Info = 1,
    Warn = 2,
    Error = 3,
}

impl Level {
    fn tag(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO ",
            Level::Warn => "WARN ",
            Level::Error => "ERROR",
        }
    }
    pub fn parse(s: &str) -> Level {
        match s.to_ascii_lowercase().as_str() {
            "debug" => Level::Debug,
            "warn" | "warning" => Level::Warn,
            "error" => Level::Error,
            _ => Level::Info,
        }
    }
}

static LOCK: Mutex<()> = Mutex::new(());

pub fn dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join("Library/Logs/DBox")
}

pub fn path() -> PathBuf {
    dir().join("dbox.log")
}

fn min_level() -> Level {
    std::env::var("DBOX_LOG").map(|v| Level::parse(&v)).unwrap_or(Level::Info)
}

pub fn enabled(level: Level) -> bool {
    level >= min_level()
}

// Local time via libc localtime_r (available in libSystem, no crate needed).
#[repr(C)]
struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    mday: i32,
    mon: i32,
    year: i32,
    wday: i32,
    yday: i32,
    isdst: i32,
    gmtoff: i64,
    zone: *const i8,
}
extern "C" {
    fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
}

/// Local time in compact form YYYYMMDD-HHMMSS (used for file names, no need to run `date`).
pub fn stamp_compact() -> String {
    let (tm, _) = local_now();
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", tm.year + 1900, tm.mon + 1, tm.mday, tm.hour, tm.min, tm.sec)
}

fn local_now() -> (Tm, u32) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let secs = now.as_secs() as i64;
    let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 0, mon: 0, year: 0, wday: 0, yday: 0, isdst: 0, gmtoff: 0, zone: std::ptr::null() };
    unsafe { localtime_r(&secs, &mut tm) };
    (tm, now.subsec_millis())
}

pub fn timestamp() -> String {
    let (tm, ms) = local_now();
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        tm.year + 1900, tm.mon + 1, tm.mday, tm.hour, tm.min, tm.sec, ms
    )
}

fn rotate_if_needed(p: &PathBuf) {
    let big = std::fs::metadata(p).map(|m| m.len() >= MAX_BYTES).unwrap_or(false);
    if !big {
        return;
    }
    for i in (1..KEEP).rev() {
        let _ = std::fs::rename(dir().join(format!("dbox.{i}.log")), dir().join(format!("dbox.{}.log", i + 1)));
    }
    let _ = std::fs::rename(p, dir().join("dbox.1.log"));
}

pub fn log(level: Level, module: &str, msg: &str) {
    if !enabled(level) {
        return;
    }
    let _g = LOCK.lock();
    let p = path();
    let _ = std::fs::create_dir_all(dir());
    rotate_if_needed(&p);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "{} {} [{}] {}", timestamp(), level.tag(), module, msg);
    }
}

pub fn debug(module: &str, msg: &str) {
    log(Level::Debug, module, msg)
}
pub fn info(module: &str, msg: &str) {
    log(Level::Info, module, msg)
}
pub fn warn(module: &str, msg: &str) {
    log(Level::Warn, module, msg)
}
pub fn error(module: &str, msg: &str) {
    log(Level::Error, module, msg)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dinh_dang_thoi_gian() {
        let t = timestamp();
        // "2026-12-04 10:40:01.123"
        assert_eq!(t.len(), 23, "{t}");
        assert_eq!(&t[4..5], "-");
        assert_eq!(&t[19..20], ".");
    }
}
