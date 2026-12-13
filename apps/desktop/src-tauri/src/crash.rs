//! Crash logs and "Report a problem" (MA-15). Nothing here ever leaves the computer: logs are
//! plain text files the user can read, copy into a report or delete.
//!
//! - A panic hook writes `<app data>/crashes/crash-<time>.log` (the newest [`KEEP`] are kept): time,
//!   Kasnak version and commit, OS, the panic message and place, a backtrace, and the last
//!   [`RECENT_LINES`] warnings / errors of this run (failed IPC calls, MCP start errors, UI errors;
//!   the app keeps no other log). Panics caught inside a command are logged too.
//! - The UI writes its own crashes (error boundary, `window.onerror`, unhandled rejections) through
//!   `crash_report_write`.
//! - The user's name in paths becomes `<user>` before anything is written.
//! - "Closed unexpectedly": the previous run left its session marker behind (see `host.rs`) and did
//!   not announce an expected exit (an update installer closing the app, [`expect_exit`]).
//!   `crash_status` reports it once.

use crate::framing::rfc3339_utc;
use crate::session::{CmdResult, blocking};
use serde::Serialize;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

/// Crash logs kept in the folder (older ones are deleted).
pub const KEEP: usize = 10;
/// Recent warnings / errors kept in memory for the next crash log.
pub const RECENT_LINES: usize = 200;
/// Largest UI error text written (the rest is cut).
const MAX_UI_TEXT: usize = 64 * 1024;
/// Written when Kasnak is about to be closed on purpose without a clean exit (update installer).
const EXPECTED_EXIT: &str = "expected-exit";

static RECENT: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

/// Remember a warning / error line for the next crash log (the last [`RECENT_LINES`]).
pub fn note(line: impl AsRef<str>) {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut recent = RECENT.lock().unwrap_or_else(PoisonError::into_inner);
    if recent.len() >= RECENT_LINES {
        recent.pop_front();
    }
    recent.push_back(format!("{} {}", rfc3339_utc(secs), line.as_ref()));
}

fn recent_lines() -> Vec<String> {
    // try_lock: a panic while `note` holds the lock must not deadlock the panic hook.
    match RECENT.try_lock() {
        Ok(r) => r.iter().cloned().collect(),
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner().iter().cloned().collect(),
        Err(std::sync::TryLockError::WouldBlock) => Vec::new(),
    }
}

/// Where crash logs go and what every log says about this computer.
#[derive(Debug, Clone)]
pub struct CrashLogs {
    dir: PathBuf,
    /// OS name, version and CPU architecture.
    system: String,
    /// The user's names to remove from paths (account name, home folder name).
    names: Vec<String>,
}

impl CrashLogs {
    pub fn new(dir: PathBuf, system: String, mut names: Vec<String>) -> Self {
        names.retain(|n| !n.is_empty());
        names.sort();
        names.dedup();
        // longest first: "Ekrem.PC" (home folder) before "Ekrem" (account)
        names.sort_by_key(|n| std::cmp::Reverse(n.len()));
        CrashLogs { dir, system, names }
    }

    /// Write one crash log (`kind`: "panic", "UI error"), then keep only the newest [`KEEP`].
    pub fn write(&self, kind: &str, what: &str) -> std::io::Result<PathBuf> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        self.write_at(now, kind, what, &recent_lines())
    }

    fn write_at(&self, now: Duration, kind: &str, what: &str, recent: &[String]) -> std::io::Result<PathBuf> {
        fs::create_dir_all(&self.dir)?;
        let text =
            scrub(&format_log(kind, &rfc3339_utc(now.as_secs()), &self.system, what, recent), &self.names);
        // Names sort by time; a taken name moves on by a nanosecond.
        let stamp = rfc3339_utc(now.as_secs()).replace(':', "");
        let mut nanos = u64::from(now.subsec_nanos());
        let path = loop {
            let p = self.dir.join(format!("crash-{stamp}-{nanos:010}.log"));
            match fs::OpenOptions::new().write(true).create_new(true).open(&p) {
                Ok(mut f) => {
                    std::io::Write::write_all(&mut f, text.as_bytes())?;
                    break p;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => nanos += 1,
                Err(e) => return Err(e),
            }
        };
        for old in self.logs().into_iter().rev().skip(KEEP) {
            let _ = fs::remove_file(old);
        }
        Ok(path)
    }

    /// Crash log files, oldest first.
    fn logs(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = fs::read_dir(&self.dir)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.starts_with("crash-") && n.ends_with(".log"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.sort();
        out
    }

    /// The newest crash log and its text.
    pub fn latest(&self) -> Option<(PathBuf, String)> {
        let path = self.logs().pop()?;
        let text = fs::read_to_string(&path).ok()?;
        Some((path, text))
    }
}

/// The text of a crash log.
pub fn format_log(kind: &str, time: &str, system: &str, what: &str, recent: &[String]) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "Kasnak crash log");
    let _ = writeln!(s, "Kind: {kind}");
    let _ = writeln!(s, "Time: {time}");
    let _ = writeln!(
        s,
        "Kasnak: {} (commit {})",
        env!("CARGO_PKG_VERSION"),
        option_env!("KASNAK_COMMIT").unwrap_or("dev")
    );
    let _ = writeln!(s, "System: {system}");
    let _ = writeln!(s, "\n--- What happened\n{}", what.trim_end());
    let _ = writeln!(s, "\n--- Recent warnings and errors ({})", recent.len());
    for line in recent {
        let _ = writeln!(s, "{line}");
    }
    s
}

/// Replace the user's names in paths (`C:\Users\Ekrem\…`, `/home/ekrem/…`) with `<user>`: a name
/// counts at the start of a path component (after `\` or `/`, ASCII case ignored) when no letter
/// or digit follows. Pass longer names first.
pub fn scrub(text: &str, names: &[String]) -> String {
    let mut out = text.to_string();
    for name in names.iter().filter(|n| !n.is_empty()) {
        let (src, n) = (out.as_bytes(), name.as_bytes());
        let mut next = String::with_capacity(out.len());
        let (mut i, mut copied) = (0, 0);
        while i + n.len() <= src.len() {
            let after = src.get(i + n.len()).copied();
            let hit = i > 0
                && matches!(src[i - 1], b'\\' | b'/')
                && src[i..i + n.len()].eq_ignore_ascii_case(n)
                && after.is_none_or(|b| b.is_ascii() && !b.is_ascii_alphanumeric());
            if hit {
                next.push_str(&out[copied..i]);
                next.push_str("<user>");
                i += n.len();
                copied = i;
            } else {
                i += 1;
            }
        }
        next.push_str(&out[copied..]);
        out = next;
    }
    out
}

/// The panic text: message and place, thread, backtrace.
fn panic_text(info: &std::panic::PanicHookInfo<'_>) -> String {
    let thread = std::thread::current();
    let backtrace = std::backtrace::Backtrace::force_capture();
    let trace = match backtrace.status() {
        std::backtrace::BacktraceStatus::Captured => backtrace.to_string(),
        _ => "not available".to_string(),
    };
    format!("{info}\nThread: {}\n\n--- Backtrace\n{trace}", thread.name().unwrap_or("unnamed"))
}

/// Managed state: the logs plus "the last run closed unexpectedly" (handed out once).
pub struct CrashState {
    pub logs: CrashLogs,
    unclean: AtomicBool,
}

/// Set up the crash folder and the panic hook (first thing at startup).
pub fn install(app: &AppHandle) -> Result<CrashState, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("crashes");
    // A folder that can't be made only loses the logs (each write tries again).
    let _ = fs::create_dir_all(&dir);
    let mut names: Vec<String> = ["USERNAME", "USER"].iter().filter_map(|k| std::env::var(k).ok()).collect();
    names.extend(
        app.path().home_dir().ok().and_then(|h| h.file_name().map(|n| n.to_string_lossy().into_owned())),
    );
    let logs = CrashLogs::new(dir, system(), names);
    let hook_logs = logs.clone();
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = hook_logs.write("panic", &panic_text(info));
        previous(info);
    }));
    Ok(CrashState { logs, unclean: AtomicBool::new(false) })
}

impl CrashState {
    /// `unclean`: the previous run left its session marker (from `HostState`). An announced
    /// expected exit (update) does not count; the announcement is used up either way.
    pub fn set_last_exit(&self, unclean: bool) {
        let marker = self.logs.dir.join(EXPECTED_EXIT);
        let expected = marker.exists();
        let _ = fs::remove_file(marker);
        self.unclean.store(unclean && !expected, Ordering::Relaxed);
    }
}

/// Kasnak is about to be closed on purpose without a clean exit (the update installer): the next
/// start must not say it closed unexpectedly.
pub fn expect_exit(app: &AppHandle, expected: bool) {
    if let Some(state) = app.try_state::<CrashState>() {
        let marker = state.logs.dir.join(EXPECTED_EXIT);
        let _ = if expected { fs::write(marker, b"") } else { fs::remove_file(marker) };
    }
}

/// OS name and version plus the CPU architecture, e.g. "Windows 11 10.0.26100 (x86_64)".
fn system() -> String {
    format!("{} ({})", os_version(), std::env::consts::ARCH)
}

#[cfg(windows)]
fn os_version() -> String {
    let v = windows_version::OsVersion::current();
    let name = match (v.major, v.build) {
        (10, b) if b >= 22_000 => "Windows 11",
        (10, _) => "Windows 10",
        _ => "Windows",
    };
    format!("{name} {}.{}.{}", v.major, v.minor, v.build)
}

#[cfg(target_os = "macos")]
fn os_version() -> String {
    let plist = fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist").unwrap_or_default();
    let version = plist
        .split("<key>ProductVersion</key>")
        .nth(1)
        .and_then(|rest| rest.split("<string>").nth(1))
        .and_then(|rest| rest.split("</string>").next())
        .unwrap_or("unknown");
    format!("macOS {version}")
}

#[cfg(all(unix, not(target_os = "macos")))]
fn os_version() -> String {
    let release = fs::read_to_string("/etc/os-release").unwrap_or_default();
    release
        .lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim_matches('"').to_string())
        .unwrap_or_else(|| "Linux".to_string())
}

// ----- commands --------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashLogInfo {
    name: String,
    path: String,
    text: String,
}

/// `CrashApi.status()` of the TypeScript contract.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashStatus {
    os: String,
    folder: String,
    latest: Option<CrashLogInfo>,
    unclean_exit: bool,
}

/// Write a crash log for a UI error (`CrashApi.write`): the UI's error text, cut to 64 KB.
#[tauri::command]
pub async fn crash_report_write(app: AppHandle, text: String) -> CmdResult<()> {
    blocking("crash_report_write", move || {
        let mut cut = text.len().min(MAX_UI_TEXT);
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        let first = text.lines().next().unwrap_or_default().chars().take(200).collect::<String>();
        let result = app.state::<CrashState>().logs.write("UI error", &text[..cut]);
        note(format!("UI error: {first}"));
        result.map(|_| ()).map_err(|e| format!("cannot write the crash log: {e}"))
    })
    .await
}

/// The system, the crash folder, the newest crash log, and "closed unexpectedly last time"
/// (true once per crash).
#[tauri::command]
pub async fn crash_status(app: AppHandle) -> CmdResult<CrashStatus> {
    blocking("crash_status", move || {
        let state = app.state::<CrashState>();
        let latest = state.logs.latest().map(|(path, text)| CrashLogInfo {
            name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            path: path.display().to_string(),
            text,
        });
        Ok(CrashStatus {
            os: state.logs.system.clone(),
            folder: state.logs.dir.display().to_string(),
            latest,
            unclean_exit: state.unclean.swap(false, Ordering::Relaxed),
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kasnak-crash-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn keeps_the_newest_ten_logs() {
        let d = temp_dir("rotate");
        let logs = CrashLogs::new(d.clone(), "TestOS (x86_64)".into(), vec![]);
        for i in 0..12u64 {
            // two logs in the same instant get distinct, ordered names
            let at = Duration::from_secs(1_765_600_000 + i / 2);
            logs.write_at(at, "panic", &format!("crash number {i}"), &[]).unwrap();
        }
        let files = logs.logs();
        assert_eq!(files.len(), KEEP);
        let texts: Vec<String> = files.iter().map(|p| fs::read_to_string(p).unwrap()).collect();
        assert!(texts[0].contains("crash number 2"), "the two oldest are gone");
        assert!(texts.iter().all(|t| !t.contains("crash number 0\n") && !t.contains("crash number 1\n")));
        assert!(logs.latest().unwrap().1.contains("crash number 11"));
        fs::write(d.join("notes.txt"), b"not a log").unwrap();
        assert_eq!(logs.logs().len(), KEEP, "other files are left alone");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn scrubs_the_user_name_in_paths_only() {
        let names = ["Ekrem", "gül", "Ekrem.PC", "", "Ekrem"].map(String::from).to_vec();
        let names = CrashLogs::new(PathBuf::new(), String::new(), names).names;
        assert_eq!(names, ["Ekrem.PC", "Ekrem", "gül"], "longest first, no blanks or doubles");
        let text = r"C:\Users\Ekrem\AppData\x.kas /home/ekrem/x C:\\Users\\EKREM\\y C:\Users\Ekremx\z Ekrem said /Users/gül/a.kas /tmp/gül C:\Users\Ekrem.PC\d";
        assert_eq!(
            scrub(text, &names),
            r"C:\Users\<user>\AppData\x.kas /home/<user>/x C:\\Users\\<user>\\y C:\Users\Ekremx\z Ekrem said /Users/<user>/a.kas /tmp/<user> C:\Users\<user>\d"
        );
        assert_eq!(scrub("no names here", &[String::new()]), "no names here");
    }

    #[test]
    fn log_format_has_every_section() {
        let d = temp_dir("format");
        let logs = CrashLogs::new(d.clone(), "Windows 11 10.0.26100 (x86_64)".into(), vec!["Ekrem".into()]);
        let recent =
            vec!["2026-12-13T10:00:00Z open_file failed: cannot open C:\\Users\\Ekrem\\a.kas".to_string()];
        let path = logs
            .write_at(Duration::from_secs(1_765_620_000), "panic", "panicked at src/x.rs:1:2:\nboom", &recent)
            .unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("crash-2025-12-13T100000Z-") && name.ends_with(".log"), "{name}");
        let text = fs::read_to_string(&path).unwrap();
        let expected_head = format!(
            "Kasnak crash log\nKind: panic\nTime: 2025-12-13T10:00:00Z\nKasnak: {} (commit {})\nSystem: Windows 11 10.0.26100 (x86_64)\n\n--- What happened\npanicked at src/x.rs:1:2:\nboom\n\n--- Recent warnings and errors (1)\n",
            env!("CARGO_PKG_VERSION"),
            option_env!("KASNAK_COMMIT").unwrap_or("dev"),
        );
        assert!(text.starts_with(&expected_head), "{text}");
        assert!(text.contains(r"cannot open C:\Users\<user>\a.kas"), "recent lines are scrubbed too");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn recent_lines_keep_the_last_two_hundred() {
        for i in 0..RECENT_LINES + 5 {
            note(format!("line {i}"));
        }
        let lines = recent_lines();
        assert_eq!(lines.len(), RECENT_LINES);
        assert!(lines.last().unwrap().ends_with(&format!("line {}", RECENT_LINES + 4)));
    }

    #[test]
    fn an_update_exit_is_not_a_crash() {
        let d = temp_dir("expected");
        fs::create_dir_all(&d).unwrap();
        let state = CrashState {
            logs: CrashLogs::new(d.clone(), String::new(), vec![]),
            unclean: AtomicBool::new(false),
        };
        fs::write(d.join(EXPECTED_EXIT), b"").unwrap();
        state.set_last_exit(true);
        assert!(!state.unclean.load(Ordering::Relaxed));
        assert!(!d.join(EXPECTED_EXIT).exists(), "used up");
        state.set_last_exit(true);
        assert!(state.unclean.load(Ordering::Relaxed));
        let _ = fs::remove_dir_all(&d);
    }
}
