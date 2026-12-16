// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The updater of the app: `desk_update` over this computer's config folder. Settings' "Check for updates" and the daily check use it.
//!
//! The feed address is a setting (`updates.json`, kept by `desk_update`); `COLIMA_DESK_UPDATE_FEED` sets it for a run and keeps it (an
//! https address, a loopback address or a folder on this computer: a local feed). Nothing here reaches the network by itself: the
//! engine is behind [`BackendFactory`], and a copy that is not an installed package cannot update and says why.

use crate::env::AppEnv;
use desk_update::{
    velopack_factory, BackendFactory, FeedKey, LiveUpdates, Updater, UpdaterConfig, Updates,
};
use std::sync::Arc;

/// How often the app asks whether an automatic check is due (the updater itself decides: once a day).
pub const ASK_EVERY: std::time::Duration = std::time::Duration::from_secs(3600);

pub fn build(env: &AppEnv, factory: BackendFactory) -> Arc<dyn Updates> {
    let version = desk_ui::about::app_version();
    let config = UpdaterConfig {
        settings_dir: env.config_dir.clone(),
        app_version: version.to_string(),
        // Only an optimised build is a release copy; a development build never reaches the public feed.
        is_release_copy: !cfg!(debug_assertions),
        key: FeedKey::release(),
        sparkle_seed: sparkle_seed(env),
        clock: UpdaterConfig::system_clock(),
    };
    let mut updater = Updater::new(config, factory);
    if let Some(feed) = env.var("COLIMA_DESK_UPDATE_FEED") {
        // A bad address is refused in words and the saved one stays.
        if let Err(e) = updater.set_feed_address(feed) {
            eprintln!("colima_desk: COLIMA_DESK_UPDATE_FEED: {}", e.message);
        }
    }
    Arc::new(LiveUpdates::new(updater))
}

/// The Swift app's preferences file (its bundle id is the Rust app's), read only, never written.
pub const SWIFT_PREFERENCES: &str = "Library/Preferences/cx.castle.colima-desk.app.plist";

/// The Swift app's two Sparkle switches (`SUEnableAutomaticChecks`, `SUAutomaticallyUpdate`), so a person who turned automatic checks or
/// downloads off keeps them off after the hand-over (updates-S15; the updater uses them only when it has no `updates.json` yet). The Mac
/// only, read with `plutil` from the preferences file of the run's HOME; elsewhere, or with no file, nothing.
fn sparkle_seed(env: &AppEnv) -> Option<(Option<bool>, Option<bool>)> {
    if std::env::consts::OS != "macos" {
        return None;
    }
    let file = env.home.join(SWIFT_PREFERENCES);
    if !file.is_file() {
        return None;
    }
    let read = |key: &str| {
        let out = std::process::Command::new("/usr/bin/plutil")
            .args(["-extract", key, "raw", "-o", "-"])
            .arg(&file)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| sparkle_bool(&String::from_utf8_lossy(&out.stdout)))
            .flatten()
    };
    Some((
        read("SUEnableAutomaticChecks"),
        read("SUAutomaticallyUpdate"),
    ))
}

/// `plutil -extract <key> raw` prints a boolean as `true`/`false` (an integer as `1`/`0`).
fn sparkle_bool(raw: &str) -> Option<bool> {
    match raw.trim() {
        "true" | "1" | "YES" => Some(true),
        "false" | "0" | "NO" => Some(false),
        _ => None,
    }
}

/// The real engine (Velopack), found from the running executable.
pub fn real(env: &AppEnv) -> Arc<dyn Updates> {
    build(env, velopack_factory(desk_ui::about::app_version()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_updr_21_the_swift_apps_sparkle_switches_read_as_booleans() {
        assert_eq!(sparkle_bool("true\n"), Some(true));
        assert_eq!(sparkle_bool("false"), Some(false));
        assert_eq!(sparkle_bool("1"), Some(true));
        assert_eq!(sparkle_bool("0"), Some(false));
        assert_eq!(sparkle_bool(""), None);
        assert_eq!(sparkle_bool("maybe"), None);
    }
    use desk_update::{BackendFailure, Channel, FeedLocation, Release, UpdateBackend, UpdateState};
    use std::path::PathBuf;

    /// A backend over a feed folder: reads `releases.<channel>.json` the way the real feed lays it out and finds the newest `Version`
    /// above the installed one. No network, no package: a folder in a temporary place.
    struct FolderFeed {
        dir: PathBuf,
        installed: String,
    }

    impl UpdateBackend for FolderFeed {
        fn current_version(&self) -> String {
            self.installed.clone()
        }
        fn check(&self, channel: Channel) -> Result<Option<Release>, BackendFailure> {
            let file = self.dir.join(format!("releases.{}.json", channel.as_str()));
            let text = std::fs::read_to_string(&file).map_err(|_| BackendFailure::FeedMissing)?;
            let doc: serde_json::Value =
                serde_json::from_str(&text).map_err(|_| BackendFailure::Unverified)?;
            let newest = doc["Assets"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a["Version"].as_str())
                .filter(|v| *v > self.installed.as_str())
                .max();
            Ok(newest.map(|v| Release {
                version: v.to_string(),
                notes_markdown: String::new(),
                notes_html: String::new(),
                size: 0,
            }))
        }
        fn download(&self, _r: &Release, _p: &dyn Fn(u8)) -> Result<(), BackendFailure> {
            Ok(())
        }
        fn pending(&self) -> Option<Release> {
            None
        }
        fn apply(&self, _r: &Release, _restart: bool) -> Result<(), BackendFailure> {
            Ok(())
        }
    }

    fn app_env(dir: &std::path::Path, feed: &std::path::Path) -> AppEnv {
        AppEnv::from_vars(
            [
                ("HOME", dir.join("home")),
                ("XDG_CONFIG_HOME", dir.join("config")),
                ("COLIMA_DESK_UPDATE_FEED", feed.to_path_buf()),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string_lossy().to_string()))
            .collect(),
        )
        .unwrap()
    }

    fn factory() -> BackendFactory {
        Arc::new(|location, _key| match location {
            FeedLocation::Dir(dir) => Ok(Box::new(FolderFeed {
                dir: dir.clone(),
                installed: "0.3.0".into(),
            }) as Box<dyn UpdateBackend>),
            _ => Err(BackendFailure::NotInstalled("a test".into())),
        })
    }

    #[test]
    fn case_wire_60_a_check_against_a_local_feed_finds_the_newer_version() {
        let dir = tempfile::tempdir().unwrap();
        let feed = dir.path().join("feed");
        std::fs::create_dir_all(&feed).unwrap();
        std::fs::write(
            feed.join("releases.stable.json"),
            r#"{"Assets":[{"Version":"0.3.0"},{"Version":"0.3.1"}]}"#,
        )
        .unwrap();
        let updates = build(&app_env(dir.path(), &feed), factory());
        let status = futures_lite::future::block_on(updates.check()).unwrap();
        // Automatic downloads are on by default, so a found update is downloaded at once (the stand-in engine has nothing to fetch).
        let found = status.state.release().map(|r| r.version.clone());
        assert_eq!(found.as_deref(), Some("0.3.1"), "{:?}", status.state);
        // The feed address is a setting: it was kept in updates.json.
        let saved =
            std::fs::read_to_string(dir.path().join("config/colima-desk/updates.json")).unwrap();
        assert!(saved.contains("feed"), "{saved}");
    }

    #[test]
    fn case_wire_61_a_feed_with_nothing_newer_says_up_to_date() {
        let dir = tempfile::tempdir().unwrap();
        let feed = dir.path().join("feed");
        std::fs::create_dir_all(&feed).unwrap();
        std::fs::write(
            feed.join("releases.stable.json"),
            r#"{"Assets":[{"Version":"0.3.0"}]}"#,
        )
        .unwrap();
        let updates = build(&app_env(dir.path(), &feed), factory());
        let status = futures_lite::future::block_on(updates.check()).unwrap();
        assert!(matches!(status.state, UpdateState::UpToDate));
    }

    #[test]
    fn case_wire_62_an_unreadable_feed_is_said_in_words_not_a_crash() {
        let dir = tempfile::tempdir().unwrap();
        let feed = dir.path().join("feed");
        std::fs::create_dir_all(&feed).unwrap();
        let updates = build(&app_env(dir.path(), &feed), factory());
        let result = futures_lite::future::block_on(updates.check());
        assert!(result.is_err(), "{result:?}");
    }
}
