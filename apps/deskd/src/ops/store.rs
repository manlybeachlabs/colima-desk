//! The state file of each operation: `<folder>/<id>.json`, written whole (to a temporary name, then renamed), so a reader never sees half a
//! file. A cancel request is the empty file `<id>.cancel`, which the process that runs the operation looks for. Cases: `CASE-OPS-01`, `-02`.

use chrono::Duration;
use desk_model::{DeskOperation, Timestamp};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The format of the file; a file of another number is skipped.
pub const FORMAT: u32 = 1;

/// What is in one state file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpRecord {
    pub format: u32,
    pub op: DeskOperation,
    /// The last time the owner wrote the file (a heartbeat while the operation runs).
    pub updated: Timestamp,
    /// Which process runs it.
    pub owner: String,
}

/// The folder of state files.
#[derive(Debug, Clone)]
pub struct OpStore {
    dir: PathBuf,
}

/// An id is the file name: only letters, digits, `-` and `_` (the app sends ids back to cancel, so it must not name a path).
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl OpStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn json(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    fn cancel_mark(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.cancel"))
    }

    pub fn write(&self, record: &OpRecord) -> io::Result<()> {
        if !valid_id(&record.op.id) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the operation id is not a plain name",
            ));
        }
        fs::create_dir_all(&self.dir)?;
        let temporary = self.dir.join(format!("{}.json.tmp", record.op.id));
        fs::write(&temporary, serde_json::to_vec(record)?)?;
        fs::rename(&temporary, self.json(&record.op.id))
    }

    pub fn read(&self, id: &str) -> Option<OpRecord> {
        if !valid_id(id) {
            return None;
        }
        let record: OpRecord = serde_json::from_slice(&fs::read(self.json(id)).ok()?).ok()?;
        (record.format == FORMAT).then_some(record)
    }

    /// Every readable record, oldest start first. A damaged file or one of another format is left out.
    pub fn read_all(&self) -> Vec<OpRecord> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut records: Vec<OpRecord> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                let id = name.strip_suffix(".json")?;
                self.read(id)
            })
            .collect();
        records.sort_by(|a, b| (a.op.started, &a.op.id).cmp(&(b.op.started, &b.op.id)));
        records
    }

    pub fn remove(&self, id: &str) {
        if valid_id(id) {
            let _ = fs::remove_file(self.json(id));
            let _ = fs::remove_file(self.cancel_mark(id));
        }
    }

    pub fn remove_cancel_mark(&self, id: &str) {
        if valid_id(id) {
            let _ = fs::remove_file(self.cancel_mark(id));
        }
    }

    pub fn request_cancel(&self, id: &str) -> io::Result<()> {
        if !valid_id(id) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad id"));
        }
        fs::create_dir_all(&self.dir)?;
        fs::write(self.cancel_mark(id), b"")
    }

    pub fn cancel_requested(&self, id: &str) -> bool {
        valid_id(id) && self.cancel_mark(id).exists()
    }

    /// Removes the records of operations that ended, or whose owner is long gone, more than `keep` ago; and cancel marks and temporary
    /// files with no record. Returns how many records went.
    pub fn cleanup(&self, now: Timestamp, keep: Duration) -> usize {
        let mut removed = 0;
        for record in self.read_all() {
            // a record not touched for `keep` is over, whatever it says: its owner would have written it
            if now - record.updated > keep {
                self.remove(&record.op.id);
                removed += 1;
            }
        }
        if let Ok(entries) = fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let orphan = name
                    .strip_suffix(".cancel")
                    .is_some_and(|id| !self.json(id).exists())
                    || name.ends_with(".json.tmp") && old_file(&entry.path(), now, keep);
                if orphan {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        removed
    }
}

fn old_file(path: &Path, now: Timestamp, keep: Duration) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .map(|m| now - Timestamp::from(m) > keep)
        .unwrap_or(false)
}
