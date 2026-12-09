//! A small log file for bug reports: startup, locks and errors, in
//! `logs\tuck.log` under the app's local data folder. It never contains
//! values or key names (names alone can reveal which services someone
//! uses), so callers pass fixed text or error messages that hold neither.
//!
//! The file is capped at `MAX_BYTES`; when it is full it becomes
//! `tuck.old.log` (replacing the previous one) and a new file starts.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use tuck_core::parse::civil_from_days;

const FILE_NAME: &str = "tuck.log";
const OLD_FILE_NAME: &str = "tuck.old.log";
const MAX_BYTES: u64 = 1024 * 1024;

/// Set once at startup. A global because errors are logged from places
/// with no app state at hand (error conversions, the panic hook); the
/// mutex keeps lines from two threads from interleaving.
static LOG_DIR: OnceLock<Mutex<PathBuf>> = OnceLock::new();

/// Starts logging into `dir` (created if missing) and records panics too.
pub fn init(dir: &Path) {
    let _ = fs::create_dir_all(dir);
    let _ = LOG_DIR.set(Mutex::new(dir.to_path_buf()));
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|at| format!(" at {}:{}", at.file(), at.line()))
            .unwrap_or_default();
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|text| (*text).to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        error(&format!("panic{location}: {message}"));
        default_hook(info);
    }));
}

/// The folder the log is written to, if logging was started.
pub fn dir() -> Option<PathBuf> {
    LOG_DIR.get()?.lock().ok().map(|dir| dir.clone())
}

/// Records normal events (startup, locks).
pub fn info(message: &str) {
    write("INFO", message);
}

/// Records failures. Must not contain values or key names.
pub fn error(message: &str) {
    write("ERROR", message);
}

fn write(level: &str, message: &str) {
    let Some(lock) = LOG_DIR.get() else {
        return;
    };
    let Ok(dir) = lock.lock() else {
        return;
    };
    let path = dir.join(FILE_NAME);
    if fs::metadata(&path).is_ok_and(|meta| meta.len() >= MAX_BYTES) {
        let _ = fs::rename(&path, dir.join(OLD_FILE_NAME));
    }
    // Logging must never break the app, so failures are ignored.
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let line = format!(
            "{} {level} {}\n",
            timestamp(SystemTime::now()),
            one_line(message)
        );
        let _ = file.write_all(line.as_bytes());
    }
}

/// Keeps one entry per line, so the file stays easy to read and grep.
fn one_line(message: &str) -> String {
    message.replace(['\r', '\n'], " ")
}

/// `2026-12-06T09:30:00Z` (UTC; no time-zone crate needed).
fn timestamp(time: SystemTime) -> String {
    let seconds = time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let rest = seconds % 86_400;
    let (year, month, day) =
        civil_from_days(days).map_or((1970, 1, 1), |d| (d.year, d.month, d.day));
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn timestamps_are_utc_iso_dates() {
        assert_eq!(timestamp(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        // 2028-02-29 12:34:56 UTC, a leap day.
        let leap_day = UNIX_EPOCH + Duration::from_secs(1_835_440_496);
        assert_eq!(timestamp(leap_day), "2028-02-29T12:34:56Z");
    }

    #[test]
    fn entries_stay_on_one_line() {
        assert_eq!(one_line("first\r\nsecond"), "first  second");
    }
}
