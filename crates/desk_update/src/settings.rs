//! `updates.json`: the person's updater settings (updates-S03, S10, S11, S15).
//!
//! The file lives in the app's config folder (the caller gives the folder; `desk_platform` knows it). It is written atomically and only when a
//! value changed. A missing or damaged file means the defaults.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::feed::Channel;

pub const FILE_NAME: &str = "updates.json";

/// Seconds between automatic checks: once a day.
pub const CHECK_INTERVAL_SECS: i64 = 86_400;

/// How long "Remind Me Later" keeps an automatic check quiet: a day.
pub const REMIND_AFTER_SECS: i64 = 86_400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    /// "Check for updates automatically".
    pub automatic_checks: bool,
    /// "Download updates automatically" (installed when the app quits).
    pub automatic_downloads: bool,
    pub channel: Channel,
    /// The feed address; `None` is the default feed.
    pub feed_url: Option<String>,
    /// When the last check ran (seconds since 1970, UTC); `None`: never.
    pub last_checked: Option<i64>,
    /// "Skip This Version": the version an automatic check stays quiet about (a manual check still shows it); `None`: none skipped.
    pub skipped_version: Option<String>,
    /// "Remind Me Later": an automatic check stays quiet until this time (seconds since 1970, UTC); `None`: not asked.
    pub remind_after: Option<i64>,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            automatic_checks: true,
            automatic_downloads: true,
            channel: Channel::Stable,
            feed_url: None,
            last_checked: None,
            skipped_version: None,
            remind_after: None,
        }
    }
}

impl UpdateSettings {
    /// Does an automatic check stay quiet about `version` at `now` (updates-S18): the version was skipped, or the person asked to be
    /// reminded later and that time has not come. A manual check never asks this.
    pub fn is_quiet(&self, version: &str, now: i64) -> bool {
        is_quiet(
            self.skipped_version.as_deref(),
            self.remind_after,
            version,
            now,
        )
    }

    /// The first run after the hand-over from the Swift app (updates-S15): the person's two Sparkle switches carry over.
    pub fn seeded_from_sparkle(
        automatic_checks: Option<bool>,
        automatic_downloads: Option<bool>,
    ) -> Self {
        let defaults = Self::default();
        Self {
            automatic_checks: automatic_checks.unwrap_or(defaults.automatic_checks),
            automatic_downloads: automatic_downloads.unwrap_or(defaults.automatic_downloads),
            ..defaults
        }
    }
}

/// The rule of [`UpdateSettings::is_quiet`] on its two values (the fake client uses it too).
pub fn is_quiet(
    skipped_version: Option<&str>,
    remind_after: Option<i64>,
    version: &str,
    now: i64,
) -> bool {
    skipped_version == Some(version) || remind_after.is_some_and(|until| now < until)
}

/// The file of a settings folder.
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn in_dir(dir: &Path) -> Self {
        Self {
            path: dir.join(FILE_NAME),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn exists(&self) -> bool {
        self.path.exists()
    }

    /// The settings, or the defaults when the file is missing or damaged.
    pub fn load(&self) -> UpdateSettings {
        fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Write `settings` unless the file already holds exactly them. Returns whether it wrote.
    pub fn save(&self, settings: &UpdateSettings) -> io::Result<bool> {
        if self.exists() && self.load() == *settings {
            return Ok(false);
        }
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_vec_pretty(settings).map_err(io::Error::other)?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, &self.path)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_updr_01_settings_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::in_dir(dir.path());
        // missing: the defaults, and loading writes nothing
        assert_eq!(store.load(), UpdateSettings::default());
        assert!(!store.exists());
        assert!(
            UpdateSettings::default().automatic_checks
                && UpdateSettings::default().automatic_downloads
        );
        // a first save writes; the same values again write nothing
        let mut settings = UpdateSettings::default();
        assert!(store.save(&settings).unwrap());
        let written = fs::metadata(store.path()).unwrap().modified().unwrap();
        assert!(!store.save(&settings).unwrap());
        assert_eq!(
            fs::metadata(store.path()).unwrap().modified().unwrap(),
            written
        );
        // a change writes and round-trips
        settings.channel = Channel::Beta;
        settings.automatic_downloads = false;
        settings.feed_url = Some("http://127.0.0.1:9".into());
        settings.last_checked = Some(1_800_000_000);
        assert!(store.save(&settings).unwrap());
        assert_eq!(store.load(), settings);
        assert!(
            !dir.path().join("updates.json.tmp").exists(),
            "the temp file is renamed away"
        );
        // a damaged file falls back to the defaults; a file with only some keys keeps the rest at their defaults
        fs::write(store.path(), "{ not json").unwrap();
        assert_eq!(store.load(), UpdateSettings::default());
        fs::write(store.path(), r#"{"automatic_checks": false}"#).unwrap();
        let partial = store.load();
        assert!(!partial.automatic_checks && partial.automatic_downloads);
    }

    #[test]
    fn case_updr_22_skip_and_remind_decide_when_an_automatic_check_is_quiet() {
        let mut s = UpdateSettings::default();
        assert!(
            !s.is_quiet("0.3.2", 1_000),
            "nothing skipped, nothing asked"
        );
        s.skipped_version = Some("0.3.2".into());
        assert!(s.is_quiet("0.3.2", 1_000));
        assert!(
            !s.is_quiet("0.3.3", 1_000),
            "a newer version is not the skipped one"
        );
        s.skipped_version = None;
        s.remind_after = Some(1_000 + REMIND_AFTER_SECS);
        assert!(s.is_quiet("0.3.2", 1_000 + REMIND_AFTER_SECS - 1));
        assert!(
            !s.is_quiet("0.3.2", 1_000 + REMIND_AFTER_SECS),
            "after the day it speaks again"
        );
        // both are written and read back, and an old file without them reads as none
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::in_dir(dir.path());
        s.skipped_version = Some("0.3.4".into());
        store.save(&s).unwrap();
        assert_eq!(store.load(), s);
        fs::write(store.path(), r#"{"automatic_checks": true}"#).unwrap();
        let old = store.load();
        assert!(old.skipped_version.is_none() && old.remind_after.is_none());
    }

    #[test]
    fn case_updr_16_seed_from_sparkle() {
        let seeded = UpdateSettings::seeded_from_sparkle(Some(false), None);
        assert!(!seeded.automatic_checks);
        assert!(
            seeded.automatic_downloads,
            "an unknown Sparkle value keeps the default"
        );
        assert_eq!(
            UpdateSettings::seeded_from_sparkle(None, None),
            UpdateSettings::default()
        );
        // a later run never seeds: an existing file wins
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::in_dir(dir.path());
        store.save(&seeded).unwrap();
        assert!(store.exists());
        assert_eq!(store.load(), seeded);
    }
}
