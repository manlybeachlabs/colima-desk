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
            format!("The settings file {} could not be read: {e}", path.display()),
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
