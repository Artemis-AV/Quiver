//! The log: what the app and the engine report, kept in the data folder as
//! quiver.log (the run before is quiver.old.log), with every
//! panic, its thread and where it happened. Times are UTC.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

struct FileLog {
    file: Mutex<File>,
    debug: bool,
}

/// Our own crates may log at debug level (when asked for); everything else,
/// Tauri and its web view included, at info and above.
fn ours(target: &str) -> bool {
    target.starts_with("studio") || target.starts_with("quiver") || target == "panic" || target == "crash"
}

impl log::Log for FileLog {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info || (self.debug && ours(m.target()) && m.level() <= log::Level::Debug)
    }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let line = format!("{} {:5} {}: {}\n", stamp(), r.level(), r.target(), r.args());
        if let Ok(mut f) = self.file.lock() {
            let _ = f.write_all(line.as_bytes());
            let _ = f.flush();
        }
    }

    fn flush(&self) {
        if let Ok(mut f) = self.file.lock() {
            let _ = f.flush();
        }
    }
}

static PATH: OnceLock<PathBuf> = OnceLock::new();

/// Where the log is, once `init` has run.
pub fn path() -> Option<&'static Path> {
    PATH.get().map(|p| p.as_path())
}

/// Start logging to `file` (QUIVER_DEBUG=1 adds our debug lines) and
/// log panics. `on_panic` hears about each panic too, with its message (the
/// Windows app shows one on the main thread in a message box).
pub fn init(file: &Path, version: &str, on_panic: Option<fn(&str, bool)>) {
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Keep the run before; start this one fresh.
    if file.exists() {
        let _ = std::fs::rename(file, file.with_extension("old.log"));
    }
    let Ok(f) = OpenOptions::new().create(true).append(true).open(file) else { return };
    let debug = ["QUIVER_DEBUG", "OVERLAY_STUDIO_DEBUG"]
        .iter()
        .any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty() && v != "0"));
    let logger: &'static FileLog = Box::leak(Box::new(FileLog { file: Mutex::new(f), debug }));
    if log::set_logger(logger).is_err() {
        return;
    }
    log::set_max_level(if debug { log::LevelFilter::Debug } else { log::LevelFilter::Info });
    let _ = PATH.set(file.to_path_buf());
    log::info!(target: "quiver", "Quiver {version} on {} {}", std::env::consts::OS, std::env::consts::ARCH);

    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed").to_string();
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(no message)".into());
        let place = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let trace = std::backtrace::Backtrace::force_capture();
        log::error!(target: "panic", "thread '{name}' panicked at {place}: {message}\n{trace}");
        log::logger().flush();
        if let Some(cb) = on_panic {
            cb(&format!("{message} ({place})"), name == "main");
        }
        previous(info);
    }));
}

/// Now in UTC, like 2026-12-05 05:12:01.123.
fn stamp() -> String {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs();
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    let (y, m, day) = civil(days);
    format!("{y:04}-{m:02}-{day:02} {:02}:{:02}:{:02}.{:03}", rem / 3600, rem / 60 % 60, rem % 60, d.subsec_millis())
}

/// Now in UTC as a folder name, like 2026-12-05 05-12-01 (they sort by time).
pub fn folder_stamp() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    let (y, m, day) = civil(days);
    format!("{y:04}-{m:02}-{day:02} {:02}-{:02}-{:02}", rem / 3600, rem / 60 % 60, rem % 60)
}

/// Days since 1970-01-01 to a calendar date (Howard Hinnant's algorithm).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::civil;

    #[test]
    fn dates_from_days() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(11_016), (2000, 2, 29));
        assert_eq!(civil(20_792), (2026, 12, 5));
    }
}
