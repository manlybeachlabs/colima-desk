//! `connections.json`: the stored connections, one file for the app and `cdesk`.
//!
//! ```json
//! { "version": 1, "connections": [ { "name": "prod-1", "kind": "docker", "endpoint": {…}, "group": null, "tags": ["prod"], "favourite": true } ] }
//! ```
//!
//! * No secrets: a TLS key passphrase or a pasted token goes to the system's secret store (`desk_platform::secrets`).
//! * Writes are atomic: the new text goes to a temporary file beside it, is flushed, and replaces the old file by a rename, so a crash
//!   or a second process never sees half a file.
//! * Every call reads the file again, so a connection added by `cdesk` shows up in the app and the other way round.
//! * The schema version is `1`. A file without a version, or a bare list (the first drafts), is migrated on the next write. A file
//!   from a newer version is refused, never overwritten.
//! * A file that is not valid JSON is refused with a plain error and left alone.

use desk_model::{Connection, DeskError, DeskResult, ErrorCode, TargetId};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The schema version this build writes.
pub const SCHEMA_VERSION: u32 = 1;
/// The file name inside the app's config folder.
pub const FILE_NAME: &str = "connections.json";

#[derive(Serialize, Deserialize)]
struct FileV1 {
    version: u32,
    #[serde(default)]
    connections: Vec<Connection>,
}

pub struct ConnectionStore {
    path: PathBuf,
    /// Serialises read-modify-write inside this process (another process can still interleave, the rename keeps the file whole).
    lock: Mutex<()>,
}

impl ConnectionStore {
    /// The store of `<config_dir>/connections.json`. Nothing is read or created until the first call.
    pub fn new(config_dir: &Path) -> Self {
        Self::at(config_dir.join(FILE_NAME))
    }

    pub fn at(path: PathBuf) -> Self {
        Self {
            path,
            lock: Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Every stored connection, in the order they were added. A missing file is an empty list.
    pub fn list(&self) -> DeskResult<Vec<Connection>> {
        let _guard = self.lock.lock().unwrap();
        self.read()
    }

    pub fn get(&self, id: &TargetId) -> DeskResult<Option<Connection>> {
        Ok(self.list()?.into_iter().find(|c| &c.id() == id))
    }

    /// Stores a connection; an id that exists already is an error.
    pub fn add(&self, connection: Connection) -> DeskResult<TargetId> {
        let _guard = self.lock.lock().unwrap();
        validate(&connection)?;
        let mut all = self.read()?;
        let id = connection.id();
        if all.iter().any(|c| c.id() == id) {
            return Err(DeskError::new(
                ErrorCode::InvalidInput,
                format!("{} is already in your connections", connection.name),
            )
            .with_recovery("Choose another connection, or remove the old one first"));
        }
        all.push(connection);
        self.write(&all)?;
        Ok(id)
    }

    /// Replaces the stored entry with the same id (name, group, tags, favourite). An unknown id is `TargetNotFound`.
    pub fn update(&self, connection: Connection) -> DeskResult<()> {
        let _guard = self.lock.lock().unwrap();
        validate(&connection)?;
        let mut all = self.read()?;
        let id = connection.id();
        let slot = all
            .iter_mut()
            .find(|c| c.id() == id)
            .ok_or_else(|| DeskError::target_not_found(&id))?;
        *slot = connection;
        self.write(&all)
    }

    pub fn remove(&self, id: &TargetId) -> DeskResult<()> {
        let _guard = self.lock.lock().unwrap();
        let mut all = self.read()?;
        let before = all.len();
        all.retain(|c| &c.id() != id);
        if all.len() == before {
            return Err(DeskError::target_not_found(id));
        }
        self.write(&all)
    }

    fn read(&self) -> DeskResult<Vec<Connection>> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(io_error("read", &self.path, &e)),
        };
        if text.trim().is_empty() {
            return Ok(vec![]);
        }
        let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| self.corrupt(&e))?;
        migrate(value).map_err(|e| match e {
            Migration::Newer(v) => DeskError::new(
                ErrorCode::InvalidInput,
                format!(
                    "{} was written by a newer Colima Desk (format {v})",
                    FILE_NAME
                ),
            )
            .with_recovery("Update Colima Desk; the file was left as it is"),
            Migration::Bad(e) => self.corrupt(&e),
        })
    }

    fn corrupt(&self, e: &dyn std::fmt::Display) -> DeskError {
        DeskError::new(
            ErrorCode::InvalidInput,
            format!("{} cannot be read ({e})", FILE_NAME),
        )
        .with_recovery(format!(
            "Fix or move {}; the file was left as it is",
            self.path.display()
        ))
    }

    fn write(&self, all: &[Connection]) -> DeskResult<()> {
        let file = FileV1 {
            version: SCHEMA_VERSION,
            connections: all.to_vec(),
        };
        let text = serde_json::to_string_pretty(&file).expect("connections serialise");
        write_atomic(&self.path, (text + "\n").as_bytes())
    }
}

enum Migration {
    Newer(u64),
    Bad(String),
}

/// Reads any known version into the current list.
fn migrate(value: serde_json::Value) -> Result<Vec<Connection>, Migration> {
    let bad = |e: serde_json::Error| Migration::Bad(e.to_string());
    match value {
        // Version 0: a bare list of connections.
        serde_json::Value::Array(_) => serde_json::from_value(value).map_err(bad),
        serde_json::Value::Object(ref map) => {
            let version = map.get("version").and_then(|v| v.as_u64()).unwrap_or(0);
            if version > SCHEMA_VERSION as u64 {
                return Err(Migration::Newer(version));
            }
            // Version 0 object without a version key, or version 1: same `connections` list.
            let list = map
                .get("connections")
                .cloned()
                .unwrap_or(serde_json::Value::Array(vec![]));
            serde_json::from_value(list).map_err(bad)
        }
        _ => Err(Migration::Bad("expected an object".into())),
    }
}

fn validate(c: &Connection) -> DeskResult<()> {
    if c.name.trim().is_empty() {
        return Err(DeskError::invalid_input("A connection needs a name")
            .with_recovery("Type a name, for example the host's name"));
    }
    Ok(())
}

fn io_error(what: &str, path: &Path, e: &std::io::Error) -> DeskError {
    let code = if e.kind() == std::io::ErrorKind::PermissionDenied {
        ErrorCode::PermissionDenied
    } else {
        ErrorCode::Unknown
    };
    DeskError::new(code, format!("Cannot {what} {} ({e})", path.display()))
}

/// Writes `bytes` to `path` so that readers see the old file or the new one, never a mix.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> DeskResult<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| io_error("create", dir, &e))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let result = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(io_error("write", path, &e));
    }
    Ok(())
}
