// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The app's own log (Help > Show Logs): `colima-desk.log` in a folder the app picks (the Mac: `~/Library/Logs/Colima Desk` as the Swift app; elsewhere `<config>/logs`). One line per thing that ended: the app
//! starting, a background job done or failed. Lines hold the app's words (a job's title and reason), never a secret. The file is cut to a
//! fresh one when it passes [`LIMIT`] (the old one is kept as `colima-desk.log.1`), so it never grows without end.

use gpui::{App, Global};
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// The file's name inside the log folder.
pub const FILE: &str = "colima-desk.log";

/// A log file passes this many bytes: it is moved aside and a new one starts.
pub const LIMIT: u64 = 1 << 20;

/// The log folder of the app, shared by its windows (`provide`).
#[derive(Clone)]
pub struct AppLog {
    folder: PathBuf,
}

impl Global for AppLog {}

impl AppLog {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Adds one line with the time, local with its offset ("2026-12-12T08:15:00+07:00 Pull nginx:latest: done"). A log that cannot be
    /// written never fails what it describes.
    pub fn append(&self, text: &str) {
        let stamp = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
        self.append_at(&stamp, text);
    }

    pub fn append_at(&self, stamp: &str, text: &str) {
        let _ = self.write(&format!("{stamp} {}\n", text.replace('\n', " ")));
    }

    fn write(&self, line: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.folder)?;
        let file = self.folder.join(FILE);
        if std::fs::metadata(&file).is_ok_and(|m| m.len() > LIMIT) {
            std::fs::rename(&file, self.folder.join(format!("{FILE}.1")))?;
        }
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)?;
        f.write_all(line.as_bytes())
    }

    /// The crash entry: "<time> Colima Desk <version> crashed: <what>" and then the backtrace, each line indented by two spaces.
    pub fn append_panic(&self, what: &str, backtrace: &str) {
        let stamp = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
        self.append_panic_at(&stamp, what, backtrace);
    }

    pub fn append_panic_at(&self, stamp: &str, what: &str, backtrace: &str) {
        let mut text = format!(
            "{stamp} Colima Desk {} crashed: {}\n",
            crate::about::app_version(),
            what.replace('\n', " ")
        );
        for line in backtrace.lines().filter(|l| !l.trim().is_empty()) {
            text.push_str("  ");
            text.push_str(line);
            text.push('\n');
        }
        let _ = self.write(&text);
    }

    /// Makes sure the folder is there (Show Logs on an app that has logged nothing yet shows an empty folder, not an error).
    pub fn ensure_folder(&self) -> &Path {
        let _ = std::fs::create_dir_all(&self.folder);
        &self.folder
    }
}

/// A panic (a bug in the app) writes its message, where it happened and the backtrace to the log before the app ends, then says the
/// same on stderr as Rust always does: an app started from the Dock or the desktop menu leaves a trace a person can send. The words
/// are the app's own (a panic message never holds a secret the app was given). Call once, at start.
pub fn install_panic_hook(log: AppLog) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log.append_panic(
            &panic_text(info),
            &std::backtrace::Backtrace::force_capture().to_string(),
        );
        previous(info);
    }));
}

/// "<message> at <file>:<line>:<column> (thread <name>)".
fn panic_text(info: &std::panic::PanicHookInfo<'_>) -> String {
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".into());
    let place = info
        .location()
        .map(|l| format!(" at {}:{}:{}", l.file(), l.line(), l.column()))
        .unwrap_or_default();
    let thread = std::thread::current();
    format!(
        "{message}{place} (thread {})",
        thread.name().unwrap_or("unnamed")
    )
}

/// Makes the log reachable by [`log`] and [`reveal`] from any window. The app calls it once, at start.
pub fn provide(log: AppLog, cx: &mut App) {
    cx.set_global(log);
}

/// Adds a line to the app's log, when the app has one.
pub fn log(cx: &App, text: &str) {
    if let Some(l) = cx.try_global::<AppLog>() {
        l.append(text);
    }
}

/// Help > Show Logs: the log folder in the file manager (Finder on the Mac).
pub fn reveal(cx: &mut App) {
    if let Some(l) = cx.try_global::<AppLog>() {
        let folder = l.ensure_folder().to_path_buf();
        cx.reveal_path(&folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("desk-applog-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn case_mac_12_a_line_has_the_time_and_the_words_on_one_line() {
        let dir = temp("line");
        let log = AppLog::new(dir.join("logs"));
        log.append_at("2026-12-12T08:15:00+07:00", "Pull nginx:latest: done");
        log.append_at(
            "2026-12-12T08:16:00+07:00",
            "Create web: failed\n(no space)",
        );
        let text = std::fs::read_to_string(dir.join("logs").join(FILE)).unwrap();
        assert_eq!(
            text,
            "2026-12-12T08:15:00+07:00 Pull nginx:latest: done\n2026-12-12T08:16:00+07:00 Create web: failed (no space)\n"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn case_mac_13_a_log_over_the_limit_is_moved_aside_and_a_new_one_starts() {
        let dir = temp("limit");
        let log = AppLog::new(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE), vec![b'x'; LIMIT as usize + 1]).unwrap();
        log.append_at("t", "fresh");
        assert_eq!(
            std::fs::read_to_string(dir.join(FILE)).unwrap(),
            "t fresh\n"
        );
        assert_eq!(
            std::fs::metadata(dir.join(format!("{FILE}.1")))
                .unwrap()
                .len(),
            LIMIT + 1
        );
        // Show Logs on a log that has nothing yet: the folder is made.
        let empty = AppLog::new(dir.join("none-yet"));
        assert!(empty.ensure_folder().is_dir());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn case_mac_18_a_crash_entry_has_the_version_the_message_and_the_backtrace_indented() {
        let dir = temp("panic");
        let log = AppLog::new(&dir);
        log.append_at("t", "started");
        log.append_panic_at(
            "2026-12-16T10:00:00+07:00",
            "index out of bounds\nsecond line at src/x.rs:1:2 (thread main)",
            "   0: colima_desk::boom\n\n   1: std::rt::lang_start\n",
        );
        let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
        assert_eq!(
            text,
            format!(
                "t started\n2026-12-16T10:00:00+07:00 Colima Desk {} crashed: index out of bounds second line at src/x.rs:1:2 (thread main)\n     0: colima_desk::boom\n     1: std::rt::lang_start\n",
                crate::about::app_version()
            )
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
