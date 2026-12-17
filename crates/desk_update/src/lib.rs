//! `desk_update`: self-update. The update feed, Velopack on Linux (AppImage) and the Mac (`.app`), the hand-over from the Sparkle feed.
//!
//! The spec is `docs/spec-updates.md`; the cases are `docs/test-cases-updates.md` (`case_updr_*`). Layout:
//!
//! - `client`: the trait [`Updates`] the pages call, and [`LiveUpdates`] over the state machine
//! - `updater`: [`Updater`], the state machine (who may update, when a check is due, check, download, install, settings)
//! - `backend`: the engine behind a trait; [`VelopackBackend`] is the real one (the `velopack` crate)
//! - `system_package`: the engine of a `.deb` or `.rpm` copy (a signed package list, the package file, `pkexec apt-get`/`dnf`)
//! - `source`: the signed feed Velopack reads through (https, 127.0.0.1 or a folder)
//! - `feed`: channels, the feed address rules, the Ed25519 feed signature
//! - `settings`: the file `updates.json`
//! - `handover`: the item that hands the Swift app's Sparkle users over to the Rust Mac app
//! - `fake`: in-process fakes for the pages and the tests
//!
//! Executor-neutral (threads and `async-channel`, no tokio); rustls only; no per-OS code (the Mac and Linux differences live inside the
//! `velopack` crate). Nothing here reads Docker, Kubernetes or Colima state.

pub mod backend;
pub mod client;
pub mod error;
pub mod fake;
pub mod feed;
pub mod handover;
pub mod settings;
pub mod source;
pub mod system_package;
pub mod updater;
pub mod words;

pub use backend::{BackendFailure, Release, UpdateBackend, VelopackBackend};
pub use client::{LiveUpdates, Updates};
pub use error::{UpdateError, UpdateErrorCode, UpdateResult};
pub use fake::FakeUpdates;
pub use feed::{Channel, FeedKey, FeedLocation, DEFAULT_FEED_URL, FEED_PUBLIC_KEY_BASE64};
pub use settings::{SettingsStore, UpdateSettings, CHECK_INTERVAL_SECS, REMIND_AFTER_SECS};
pub use source::{CancelFlag, SignedFeedSource};
pub use system_package::{SystemInstall, SystemPackageBackend};
pub use updater::{BackendFactory, UpdateState, UpdateStatus, Updater, UpdaterConfig};

/// Velopack's start hook (updates-S31): the first thing `main` calls, before the window toolkit starts. In a copy that Velopack
/// installed it finishes the work of an install or an update (the app relaunched by an update starts as usual); in any other copy
/// (cargo run, the tests, a `.deb` or `.rpm`) it finds nothing to do and returns at once, and the app starts exactly as it would
/// without it.
///
/// A package that was downloaded and waits is applied here only when "Download updates automatically" is on in `updates.json` (the
/// folder `settings_dir`); see [`applies_waiting_update_at_start`] (updates-S32). With the switch off, Velopack's own habit of applying
/// every waiting package at the next start would install, without asking, an update the person put off with Remind Me Later or Later.
pub fn start_hook(settings_dir: Option<&std::path::Path>) {
    start_hook_with(settings_dir, velopack::VelopackApp::build());
}

/// [`start_hook`] over a given Velopack app (the tests give it a locator and arguments of their own).
pub fn start_hook_with(settings_dir: Option<&std::path::Path>, app: velopack::VelopackApp<'_>) {
    let settings = settings_dir.map(|dir| SettingsStore::in_dir(dir).load());
    let apply = settings
        .as_ref()
        .is_some_and(applies_waiting_update_at_start);
    app.set_auto_apply_on_startup(apply).run();
}

/// The rule of updates-S32: a downloaded update that waits is applied at the next start only when the person chose automatic
/// installs ("Download updates automatically", whose help line says "Installed when Colima Desk quits"). That is Sparkle's rule too: it
/// installs a downloaded update on quit when automatic installs are on and asks otherwise, and a person who pressed Remind Me Later or
/// Later has said "not now", which a start-up install in silence would break. With the switch off a waiting update is shown as
/// "Ready to Install" at the next check, and nothing is installed until the person presses Install and Relaunch.
pub fn applies_waiting_update_at_start(settings: &UpdateSettings) -> bool {
    settings.automatic_downloads
}

/// The factory the app uses. A copy that Velopack installed (the Mac `.app`, the Linux AppImage) gets the Velopack engine, found from the
/// running executable; a `.deb` or `.rpm` copy (the package's `install-kind` file, and this is the program it installed) gets the signed
/// package list ([`SystemPackageBackend`]); any other copy fails with `NotInstalled`, which makes [`Updater`] report "This copy of
/// Colima Desk does not update itself".
///
/// `COLIMA_DESK_UPDATE_TEST_KEY` (a base64 public key) replaces the release key for a feed on this computer only ([`feed::effective_key`]).
pub fn velopack_factory(app_version: &str) -> BackendFactory {
    let app_version = app_version.to_string();
    std::sync::Arc::new(move |location, key| {
        let test_key = std::env::var(feed::TEST_KEY_ENV).ok();
        let key = feed::effective_key(location, key, test_key.as_deref());
        let source = SignedFeedSource::new(location.clone(), key.clone(), &app_version);
        match VelopackBackend::detect(source) {
            Ok(backend) => Ok(Box::new(backend) as Box<dyn UpdateBackend>),
            Err(not_installed) => {
                let source = SignedFeedSource::new(location.clone(), key.clone(), &app_version);
                SystemPackageBackend::detect(source, key, &app_version, &SystemInstall::real())
                    .map(|backend| Box::new(backend) as Box<dyn UpdateBackend>)
                    .map_err(|_| not_installed)
            }
        }
    })
}
