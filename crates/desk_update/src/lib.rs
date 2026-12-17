//! `desk_update`: self-update. The update feed, Velopack on Linux (AppImage) and the Mac (`.app`), the hand-over from the Sparkle feed.
//!
//! The spec is `docs/spec-updates.md`; the cases are `docs/test-cases-updates.md` (`case_updr_*`). Layout:
//!
//! - `client`: the trait [`Updates`] the pages call, and [`LiveUpdates`] over the state machine
//! - `updater`: [`Updater`], the state machine (who may update, when a check is due, check, download, install, settings)
//! - `backend`: the engine behind a trait; [`VelopackBackend`] is the real one (the `velopack` crate)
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
pub mod updater;
pub mod words;

pub use backend::{BackendFailure, Release, UpdateBackend, VelopackBackend};
pub use client::{LiveUpdates, Updates};
pub use error::{UpdateError, UpdateErrorCode, UpdateResult};
pub use fake::FakeUpdates;
pub use feed::{Channel, FeedKey, FeedLocation, DEFAULT_FEED_URL, FEED_PUBLIC_KEY_BASE64};
pub use settings::{SettingsStore, UpdateSettings, CHECK_INTERVAL_SECS, REMIND_AFTER_SECS};
pub use source::SignedFeedSource;
pub use updater::{BackendFactory, UpdateState, UpdateStatus, Updater, UpdaterConfig};

/// The factory the app uses: the real engine, found from the running executable. A copy that is not an installed Velopack app fails with
/// `NotInstalled`, which makes [`Updater`] report "This copy of Colima Desk does not update itself".
pub fn velopack_factory(app_version: &str) -> BackendFactory {
    let app_version = app_version.to_string();
    std::sync::Arc::new(move |location, key| {
        let source = SignedFeedSource::new(location.clone(), key.cloned(), &app_version);
        VelopackBackend::detect(source).map(|backend| Box::new(backend) as Box<dyn UpdateBackend>)
    })
}
