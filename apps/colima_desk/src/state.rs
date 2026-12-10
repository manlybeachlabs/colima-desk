// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! What the app remembers between runs that is not a setting the person edits: the target they last used (the first run's choice, and
//! every later switch of the target chip). `state.json` in the config folder, written whole beside itself and renamed into place.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "state.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedState {
    /// The id of the target the pages showed last (`colima/default`, `docker/ssh://prod-1`).
    pub last_target: Option<String>,
}

fn path(config_dir: &Path) -> PathBuf {
    config_dir.join(FILE_NAME)
}

/// A missing or unreadable file is a fresh start: this is a convenience, never a reason not to open.
pub fn load(config_dir: &Path) -> SavedState {
    std::fs::read_to_string(path(config_dir))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save(config_dir: &Path, state: &SavedState) -> std::io::Result<()> {
    std::fs::create_dir_all(config_dir)?;
    let tmp = config_dir.join(format!(".{FILE_NAME}.tmp"));
    std::fs::write(
        &tmp,
        serde_json::to_string_pretty(state).expect("plain data"),
    )?;
    std::fs::rename(tmp, path(config_dir))
}

/// Keeps `target` as the last one used (no write when it is the one already kept).
pub fn remember_target(config_dir: &Path, target: &str) {
    let mut state = load(config_dir);
    if state.last_target.as_deref() == Some(target) {
        return;
    }
    state.last_target = Some(target.to_string());
    let _ = save(config_dir, &state);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_wire_30_the_last_target_is_kept_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()), SavedState::default());
        remember_target(dir.path(), "colima/work");
        assert_eq!(load(dir.path()).last_target.as_deref(), Some("colima/work"));
        remember_target(dir.path(), "docker/ssh://prod-1");
        assert_eq!(
            load(dir.path()).last_target.as_deref(),
            Some("docker/ssh://prod-1")
        );
    }

    #[test]
    fn case_wire_31_a_damaged_file_is_a_fresh_start() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE_NAME), "{ not json").unwrap();
        assert_eq!(load(dir.path()), SavedState::default());
    }
}
