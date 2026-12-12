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

    /// Makes sure the folder is there (Show Logs on an app that has logged nothing yet shows an empty folder, not an error).
    pub fn ensure_folder(&self) -> &Path {
        let _ = std::fs::create_dir_all(&self.folder);
        &self.folder
    }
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
}
