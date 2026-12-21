//! Minimal diagnostic log to a file under the app-data dir, so failures are
//! visible even on a Windows GUI-subsystem build (which has no attached
//! console — `eprintln!` goes nowhere there). Added for issue #3 (Windows
//! toast notifications not appearing).
//!
//! - Windows: `%LOCALAPPDATA%\Zeph\logs\zeph.log`
//! - Linux:   `$XDG_DATA_HOME/Zeph/logs/zeph.log` (or `~/.local/share/...`)
//!
//! Truncated once per launch via [`init`], appended thereafter, so it stays
//! bounded to a single session. Best-effort: never panics. It records control
//! flow and error codes only — never message titles or bodies (no PII).

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

/// The page can reach `log`, so a session's log is capped instead of growing
/// until the disk is full.
const MAX_LOG_BYTES: u64 = 1024 * 1024;
const MAX_LINE_CHARS: usize = 500;

/// Serializes writes across the per-account notification threads.
static LOCK: Mutex<()> = Mutex::new(());

/// Starts the line the panic hook writes; report.rs looks for it in the
/// previous run's log. Page lines start with `js:`, so the page cannot fake it.
pub const PANIC_MARK: &str = "PANIC:";

fn log_path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    } // Unit fixtures must never pollute the installed app's log.
    if cfg!(debug_assertions) && std::env::var("ZEPH_SMOKE").as_deref() == Ok("1") {
        return std::env::var_os("ZEPH_SMOKE_REPORT")
            .map(PathBuf::from)
            .map(|p| p.with_extension("log"));
    }
    #[cfg(windows)]
    let base: Option<PathBuf> = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base: Option<PathBuf> = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));

    let dir = base?.join("Zeph").join("logs");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("zeph.log"))
}

/// This run's log and the previous run's copy.
pub fn paths() -> Option<(PathBuf, PathBuf)> {
    let p = log_path()?;
    let previous = p.with_file_name(format!(
        "{}.previous.log",
        p.file_stem().unwrap_or_default().to_string_lossy()
    ));
    Some((p, previous))
}

/// Write panics to the log before the process ends (release builds abort on
/// panic, so this line is the only trace a crash leaves). Keeps the default
/// hook's output.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = format!("{PANIC_MARK} {info}").replace('\n', " | ");
        // try_lock: a panic inside `log` itself must not wait for its own lock.
        if let (Some(p), Ok(_g)) = (log_path(), LOCK.try_lock()) {
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&p)
            {
                let _ = writeln!(
                    f,
                    "[{}] {}",
                    now(),
                    msg.chars().take(MAX_LINE_CHARS).collect::<String>()
                );
            }
        }
        previous(info);
    }));
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Start a fresh log for this launch (truncate). Best-effort.
pub fn init() {
    if let Some(p) = log_path() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Keep the preceding run: a forced termination must not erase the
        // last control-flow evidence as soon as the user opens the app again.
        if let (true, Some((_, previous))) = (p.exists(), paths()) {
            let _ = std::fs::copy(&p, previous);
        }
        let _ = std::fs::File::create(&p);
    }
    log("=== session start ===");
}

/// Append one line. Best-effort: silently does nothing if the path or write
/// fails, and never panics (mutex poison is recovered).
pub fn log(msg: &str) {
    let Some(p) = log_path() else { return };
    let ts = now();
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if std::fs::metadata(&p).is_ok_and(|m| m.len() >= MAX_LOG_BYTES) {
        return;
    }
    let msg: String = msg.chars().take(MAX_LINE_CHARS).collect();
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&p)
    {
        let _ = writeln!(f, "[{ts}] {msg}");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn unit_fixtures_never_use_the_installed_log() {
        assert!(super::log_path().is_none());
    }
}
