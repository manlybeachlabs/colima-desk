//! The activity log: what was done on remote targets, where, when and how it ended. One JSON object per line in `activity.jsonl`,
//! append-only (a line is added with one write, so `cdesk` and the app can both append), capped at [`DEFAULT_CAP`] lines: when the
//! file grows a quarter past the cap it is rewritten (atomically) with the newest lines only.
//!
//! A line that cannot be read (a torn write after a crash) is skipped, never an error.

use super::store::write_atomic;
use desk_model::{ActivityEntry, DeskError, DeskResult, ErrorCode};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const FILE_NAME: &str = "activity.jsonl";
/// How many entries are kept.
pub const DEFAULT_CAP: usize = 1000;

pub struct ActivityLog {
    path: PathBuf,
    cap: usize,
    /// Lines in the file as far as this process knows (`None` until the first append counts them).
    lines: Mutex<Option<usize>>,
}

impl ActivityLog {
    pub fn new(config_dir: &Path) -> Self {
        Self::with_cap(config_dir.join(FILE_NAME), DEFAULT_CAP)
    }

    pub fn with_cap(path: PathBuf, cap: usize) -> Self {
        Self {
            path,
            cap: cap.max(1),
            lines: Mutex::new(None),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Adds one entry at the end.
    pub fn record(&self, entry: &ActivityEntry) -> DeskResult<()> {
        let mut count = self.lines.lock().unwrap();
        let mut line = serde_json::to_string(entry).expect("entries serialise");
        line.push('\n');
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| io(&self.path, &e))?;
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| io(&self.path, &e))?;
        file.write_all(line.as_bytes())
            .map_err(|e| io(&self.path, &e))?;
        drop(file);
        let known = match *count {
            Some(n) => n + 1,
            None => self.read_lines().len(),
        };
        *count = Some(known);
        if known > self.cap + (self.cap / 4).max(1) {
            let all = self.read_lines();
            let keep = &all[all.len().saturating_sub(self.cap)..];
            let mut text = keep.join("\n");
            text.push('\n');
            write_atomic(&self.path, text.as_bytes())?;
            *count = Some(keep.len());
        }
        Ok(())
    }

    /// The newest `limit` entries, newest first (at most the cap).
    pub fn read(&self, limit: usize) -> Vec<ActivityEntry> {
        let _guard = self.lines.lock().unwrap();
        self.read_lines()
            .iter()
            .rev()
            .filter_map(|l| serde_json::from_str::<ActivityEntry>(l).ok())
            .take(limit)
            .collect()
    }

    fn read_lines(&self) -> Vec<String> {
        std::fs::read_to_string(&self.path)
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(str::to_string)
            .collect()
    }
}

fn io(path: &Path, e: &std::io::Error) -> DeskError {
    DeskError::new(
        ErrorCode::Unknown,
        format!("Cannot write the activity log {} ({e})", path.display()),
    )
}
