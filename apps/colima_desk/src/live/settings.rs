// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Settings client: the settings file of the config folder, start at login through the desktop, and the updater behind General >
//! Updates. A file that does not exist is the defaults; a file that is not valid is said in words and left alone.

use async_trait::async_trait;
use desk_model::*;
use desk_platform::host::StartAtLogin;
use desk_update::{UpdateState, UpdateStatus, Updates};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const FILE_NAME: &str = "settings.json";

pub struct AppSettings {
    path: PathBuf,
    autostart: Arc<dyn StartAtLogin>,
    updates: Option<Arc<dyn Updates>>,
}

impl AppSettings {
    pub fn new(
        config_dir: &Path,
        autostart: Arc<dyn StartAtLogin>,
        updates: Option<Arc<dyn Updates>>,
    ) -> Self {
        Self {
            path: config_dir.join(FILE_NAME),
            autostart,
            updates,
        }
    }

    /// The saved settings, read now (used at the start too, to decide on the first run).
    pub fn read(config_dir: &Path) -> DeskResult<DeskSettings> {
        read_file(&config_dir.join(FILE_NAME))
    }
}

fn read_file(path: &Path) -> DeskResult<DeskSettings> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| {
            DeskError::new(
                ErrorCode::InvalidInput,
                format!("The settings file {} is not valid: {e}", path.display()),
            )
            .with_recovery("Fix or remove the file, then open Settings again")
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(DeskSettings::default()),
        Err(e) => Err(DeskError::new(
            ErrorCode::Unknown,
            format!(
                "The settings file {} could not be read: {e}",
                path.display()
            ),
        )),
    }
}

/// Writes the whole file beside itself and renames it into place, so a crash never leaves half a file.
fn write_file(path: &Path, settings: &DeskSettings) -> DeskResult<()> {
    let failed = |e: std::io::Error| {
        DeskError::new(
            ErrorCode::Unknown,
            format!("The settings could not be saved to {}: {e}", path.display()),
        )
    };
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(failed)?;
    let tmp = dir.join(format!(".{FILE_NAME}.tmp"));
    let text = serde_json::to_string_pretty(settings).expect("settings are plain data");
    let mut file = std::fs::File::create(&tmp).map_err(failed)?;
    file.write_all(text.as_bytes()).map_err(failed)?;
    file.sync_all().map_err(failed)?;
    std::fs::rename(&tmp, path).map_err(failed)
}

fn info_of(status: &UpdateStatus) -> UpdatesInfo {
    UpdatesInfo {
        can_update: status.can_update,
        reason: status.reason.clone(),
        automatic_checks: status.automatic_checks,
        automatic_downloads: status.automatic_downloads,
        last_checked: status.last_checked,
        available_version: match &status.state {
            UpdateState::Available(r) | UpdateState::Ready(r) | UpdateState::Applying(r) => {
                Some(r.version.clone())
            }
            UpdateState::Downloading { release, .. } => Some(release.version.clone()),
            _ => None,
        },
        feed_url: status.feed_url.clone(),
    }
}

fn from_update_error(e: desk_update::UpdateError) -> DeskError {
    let error = DeskError::new(ErrorCode::Unknown, e.message);
    match e.recovery {
        Some(hint) => error.with_recovery(hint),
        None => error,
    }
}

#[async_trait]
impl Settings for AppSettings {
    async fn load(&self) -> DeskResult<DeskSettings> {
        let mut settings = read_file(&self.path)?;
        // The system knows best whether the entry is there (the person may have turned it off in the desktop's own settings).
        if let Some(on) = self.autostart.is_enabled() {
            settings.launch_at_login = on;
        }
        Ok(settings)
    }

    async fn save(&self, settings: DeskSettings) -> DeskResult<()> {
        write_file(&self.path, &settings)
    }

    async fn launch_at_login(&self) -> DeskResult<bool> {
        Ok(match self.autostart.is_enabled() {
            Some(on) => on,
            None => read_file(&self.path)?.launch_at_login,
        })
    }

    async fn set_launch_at_login(&self, on: bool) -> DeskResult<()> {
        self.autostart.set_enabled(on).map_err(|sentence| {
            DeskError::new(ErrorCode::Unknown, sentence)
                .with_recovery("Start at login can also be set in your desktop's settings")
        })
    }

    async fn updates(&self) -> DeskResult<Option<UpdatesInfo>> {
        Ok(match &self.updates {
            Some(u) => Some(info_of(&u.status().await)),
            None => None,
        })
    }

    async fn check_for_updates(&self) -> DeskResult<UpdateCheck> {
        let Some(updates) = &self.updates else {
            return Ok(UpdateCheck::UpToDate);
        };
        Ok(match updates.check().await {
            Ok(status) => match &status.state {
                UpdateState::Available(r) | UpdateState::Ready(r) => UpdateCheck::Available {
                    version: r.version.clone(),
                },
                UpdateState::Downloading { release, .. } => UpdateCheck::Available {
                    version: release.version.clone(),
                },
                UpdateState::Failed(e) => UpdateCheck::Failed(e.message.clone()),
                _ => UpdateCheck::UpToDate,
            },
            Err(e) => UpdateCheck::Failed(e.message),
        })
    }

    async fn set_updates(
        &self,
        automatic_checks: bool,
        automatic_downloads: bool,
    ) -> DeskResult<()> {
        let Some(updates) = &self.updates else {
            return Ok(());
        };
        updates
            .set_automatic_checks(automatic_checks)
            .await
            .map_err(from_update_error)?;
        updates
            .set_automatic_downloads(automatic_downloads)
            .await
            .map_err(from_update_error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_platform::host::{Desktop, Options};
    use desk_update::FakeUpdates;
    use futures_lite::future::block_on;

    fn settings(dir: &Path, desktop: &Desktop, updates: Option<Arc<dyn Updates>>) -> AppSettings {
        AppSettings::new(&dir.join("cfg"), desktop.autostart.clone(), updates)
    }

    #[test]
    fn case_wire_100_a_missing_file_is_the_defaults_and_a_save_is_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let s = settings(dir.path(), &Desktop::unsupported(), None);
        let defaults = block_on(s.load()).unwrap();
        assert_eq!(defaults, DeskSettings::default());
        let mut changed = defaults;
        changed.first_run_done = true;
        changed.refresh_seconds = 9.0;
        block_on(s.save(changed.clone())).unwrap();
        assert_eq!(block_on(s.load()).unwrap(), changed);
        assert_eq!(AppSettings::read(&dir.path().join("cfg")).unwrap(), changed);
    }

    #[test]
    fn case_wire_101_a_file_that_is_not_valid_is_said_in_words_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("cfg");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(cfg.join(FILE_NAME), "{ nope").unwrap();
        let s = settings(dir.path(), &Desktop::unsupported(), None);
        let e = block_on(s.load()).unwrap_err();
        assert!(e.message.contains("is not valid"), "{}", e.message);
        assert_eq!(
            std::fs::read_to_string(cfg.join(FILE_NAME)).unwrap(),
            "{ nope"
        );
    }

    /// Start at login on and off, in a temporary config folder: the entry of the desktop's autostart folder appears and goes (Linux), or
    /// the system says in one sentence that it has no such service (a system without one yet).
    #[test]
    fn case_wire_102_start_at_login_turns_on_and_off_in_a_temp_config() {
        let dir = tempfile::tempdir().unwrap();
        let config_home = dir.path().join("xdg");
        let desktop = Desktop::current(Options {
            command: vec!["/opt/colima-desk/Colima Desk".into()],
            config_home: Some(config_home.clone()),
            ..Options::default()
        });
        let s = settings(dir.path(), &desktop, None);
        let entry = config_home.join("autostart/colima-desk.desktop");
        if desktop.autostart.is_enabled().is_none() {
            let e = block_on(s.set_launch_at_login(true)).unwrap_err();
            assert!(!e.message.is_empty());
            return;
        }
        assert!(!block_on(s.launch_at_login()).unwrap());
        block_on(s.set_launch_at_login(true)).unwrap();
        assert!(entry.exists(), "{}", entry.display());
        let text = std::fs::read_to_string(&entry).unwrap();
        assert!(
            text.contains("Exec=\"/opt/colima-desk/Colima Desk\""),
            "{text}"
        );
        assert!(block_on(s.launch_at_login()).unwrap());
        assert!(block_on(s.load()).unwrap().launch_at_login);
        block_on(s.set_launch_at_login(false)).unwrap();
        assert!(!entry.exists());
        assert!(!block_on(s.launch_at_login()).unwrap());
    }

    #[test]
    fn case_wire_103_check_for_updates_reports_what_the_updater_found() {
        let dir = tempfile::tempdir().unwrap();
        let d = Desktop::unsupported();
        let found = settings(dir.path(), &d, Some(Arc::new(FakeUpdates::available())));
        assert_eq!(
            block_on(found.check_for_updates()).unwrap(),
            UpdateCheck::Available {
                version: "0.3.1".into()
            }
        );
        let same = settings(dir.path(), &d, Some(Arc::new(FakeUpdates::up_to_date())));
        assert_eq!(
            block_on(same.check_for_updates()).unwrap(),
            UpdateCheck::UpToDate
        );
        let off = settings(dir.path(), &d, Some(Arc::new(FakeUpdates::off())));
        assert!(matches!(
            block_on(off.check_for_updates()).unwrap(),
            UpdateCheck::Failed(_)
        ));
        let info = block_on(off.updates()).unwrap().unwrap();
        assert!(!info.can_update && info.reason.is_some());
    }

    #[test]
    fn case_wire_104_the_two_switches_reach_the_updater_and_a_world_with_no_updater_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let d = Desktop::unsupported();
        let updates = Arc::new(FakeUpdates::up_to_date());
        let s = settings(dir.path(), &d, Some(updates.clone()));
        block_on(s.set_updates(false, true)).unwrap();
        let info = block_on(s.updates()).unwrap().unwrap();
        assert!(!info.automatic_checks && info.automatic_downloads);
        let none = settings(dir.path(), &d, None);
        assert_eq!(block_on(none.updates()).unwrap(), None);
    }
}
