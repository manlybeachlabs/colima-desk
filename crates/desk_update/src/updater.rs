//! The updater's state machine: who may update, when a check is due, the check, the download, the install, and the settings that go with
//! them. Blocking and plain: the async client ([`crate::client`]) runs it on a worker thread.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::backend::{BackendFailure, Release, UpdateBackend};
use crate::error::{UpdateError, UpdateResult};
use crate::feed::{Channel, FeedKey, FeedLocation};
use crate::settings::{SettingsStore, UpdateSettings, CHECK_INTERVAL_SECS, REMIND_AFTER_SECS};
use crate::words;

/// Where the updater is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    /// A newer release exists; its notes are in the release.
    Available(Release),
    Downloading {
        release: Release,
        percent: u8,
    },
    /// Downloaded: "Install Update" applies it now, quitting applies it too (when automatic downloads are on).
    Ready(Release),
    /// The applier runs; the app is about to quit.
    Applying(Release),
    Failed(UpdateError),
}

impl UpdateState {
    pub fn release(&self) -> Option<&Release> {
        match self {
            UpdateState::Available(r) | UpdateState::Ready(r) | UpdateState::Applying(r) => Some(r),
            UpdateState::Downloading { release, .. } => Some(release),
            _ => None,
        }
    }

    fn is_busy(&self) -> bool {
        matches!(
            self,
            UpdateState::Checking | UpdateState::Downloading { .. } | UpdateState::Applying(_)
        )
    }
}

/// Everything the pages show (Settings > General > Updates, the menus, the About page).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateStatus {
    /// This copy updates itself.
    pub can_update: bool,
    /// Why it does not (a sentence without a trailing period); `None` when it does.
    pub reason: Option<String>,
    pub automatic_checks: bool,
    pub automatic_downloads: bool,
    pub channel: Channel,
    /// The feed address as shown; empty is the default feed.
    pub feed_url: String,
    /// Seconds since 1970 (UTC); `None`: never.
    pub last_checked: Option<i64>,
    /// "0.3.0".
    pub current_version: String,
    pub state: UpdateState,
    /// "Skip This Version": the version an automatic check stays quiet about (updates-S18).
    pub skipped_version: Option<String>,
    /// "Remind Me Later": an automatic check stays quiet until this time (seconds since 1970, UTC).
    pub remind_after: Option<i64>,
    /// The release in `state` is one an automatic check must not announce (skipped, or reminded later and not yet due), worked out when the
    /// status was made. A manual check ignores it.
    pub quiet: bool,
    /// Installing needs the system's admin password (a `.deb` or `.rpm` copy that is not root: pkexec runs the package manager). The
    /// window says so on "Ready to Install" (updates-S19).
    pub needs_admin: bool,
}

/// Builds the engine for a feed. `None` key: no signature is required (a test feed only). An `Err(NotInstalled)` makes this a copy that
/// cannot update.
pub type BackendFactory = Arc<
    dyn Fn(&FeedLocation, Option<&FeedKey>) -> Result<Box<dyn UpdateBackend>, BackendFailure>
        + Send
        + Sync,
>;

pub struct UpdaterConfig {
    /// The app's config folder: `updates.json` lives in it.
    pub settings_dir: PathBuf,
    /// The running app's version, for display when there is no installed engine.
    pub app_version: String,
    /// The release build (the real bundle id); a test copy never reaches the public feed (updates-S05, S08).
    pub is_release_copy: bool,
    /// The key feed files are checked with: `FeedKey::release()` in the app, a test key in the tests.
    pub key: FeedKey,
    /// The two Sparkle switches, read once by the Mac bridge, used only when `updates.json` does not exist yet (updates-S15).
    pub sparkle_seed: Option<(Option<bool>, Option<bool>)>,
    /// Now, in seconds since 1970 (UTC).
    pub clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    /// Is there a beta feed to read? `false` for 0.3.1: the feed address (`releases/latest/download`) is never a pre-release, so a
    /// stored `beta` channel is read as stable (updates-S10). The code path stays for a later release that hosts a beta feed.
    pub beta_channel: bool,
}

impl UpdaterConfig {
    pub fn system_clock() -> Arc<dyn Fn() -> i64 + Send + Sync> {
        Arc::new(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0)
        })
    }
}

type Listener = Arc<dyn Fn(&UpdateStatus) + Send + Sync>;

pub struct Updater {
    config: UpdaterConfig,
    factory: BackendFactory,
    store: SettingsStore,
    settings: UpdateSettings,
    backend: Option<Box<dyn UpdateBackend>>,
    off_reason: Option<String>,
    state: UpdateState,
    /// The release the last check found (kept after a failed download, so Try Again works).
    candidate: Option<Release>,
    listener: Option<Listener>,
    /// Set from outside while a download runs (Cancel in the window): the download's result is then dropped.
    cancel: Arc<AtomicBool>,
    /// The feed named for this run only (`COLIMA_DESK_UPDATE_FEED`): used instead of the saved one and never written to `updates.json`
    /// (updates-S11).
    feed_override: Option<FeedLocation>,
}

impl Updater {
    pub fn new(config: UpdaterConfig, factory: BackendFactory) -> Self {
        let store = SettingsStore::in_dir(&config.settings_dir);
        let mut updater = Updater {
            settings: store.load(),
            store,
            factory,
            backend: None,
            off_reason: None,
            state: UpdateState::Idle,
            candidate: None,
            listener: None,
            cancel: Arc::new(AtomicBool::new(false)),
            feed_override: None,
            config,
        };
        updater.rebuild_backend();
        if updater.backend.is_some() {
            if !updater.store.exists() {
                if let Some((checks, downloads)) = updater.config.sparkle_seed {
                    updater.settings = UpdateSettings::seeded_from_sparkle(checks, downloads);
                    let _ = updater.store.save(&updater.settings);
                }
            }
            updater.refresh_pending();
        }
        updater
    }

    /// The flag that cancels the download that is running (the client sets it without waiting for the updater's lock).
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    /// Be told after every change of the status (called on the thread that changed it).
    pub fn set_listener(&mut self, listener: Listener) {
        self.listener = Some(listener);
    }

    fn notify(&self) {
        if let Some(listener) = &self.listener {
            listener(&self.status());
        }
    }

    fn set_state(&mut self, state: UpdateState) {
        self.state = state;
        self.notify();
    }

    /// The channel that is read: the saved one, except that a stored `beta` is stable while there is no beta feed.
    fn channel(&self) -> Channel {
        if self.config.beta_channel {
            self.settings.channel
        } else {
            Channel::Stable
        }
    }

    /// The feed of this run: the one named for this run only, else the one the settings name; a hand-edited bad address falls back to
    /// the default feed.
    fn location(&self) -> FeedLocation {
        if let Some(location) = &self.feed_override {
            return location.clone();
        }
        self.settings
            .feed_url
            .as_deref()
            .and_then(|text| FeedLocation::parse(text).ok())
            .unwrap_or_else(FeedLocation::default_feed)
    }

    /// Decide who may update (updates-S05) and build the engine.
    fn rebuild_backend(&mut self) {
        self.backend = None;
        self.off_reason = None;
        let location = self.location();
        let real_key = (!self.config.key.is_placeholder()).then(|| self.config.key.clone());
        // A feed on this computer may be unsigned when the copy carries no real key (the tests); any other feed needs the real key.
        let key_for_source = if location.is_local() {
            real_key.clone()
        } else if self.config.is_release_copy {
            match &real_key {
                Some(key) => Some(key.clone()),
                None => {
                    self.off_reason = Some(words::NO_KEY.to_string());
                    return;
                }
            }
        } else {
            self.off_reason = Some(words::TEST_COPY.to_string());
            return;
        };
        match (self.factory)(&location, key_for_source.as_ref()) {
            Ok(backend) => self.backend = Some(backend),
            Err(BackendFailure::NoSafeFolder(_)) => {
                self.off_reason = Some(words::NO_SAFE_FOLDER.to_string())
            }
            Err(_) => self.off_reason = Some(words::CANNOT_UPDATE.to_string()),
        }
    }

    fn refresh_pending(&mut self) {
        if let Some(release) = self.backend.as_ref().and_then(|b| b.pending()) {
            self.state = UpdateState::Ready(release);
        }
    }

    pub fn can_update(&self) -> bool {
        self.backend.is_some()
    }

    pub fn status(&self) -> UpdateStatus {
        let now = (self.config.clock)();
        UpdateStatus {
            quiet: self
                .state
                .release()
                .is_some_and(|r| self.settings.is_quiet(&r.version, now)),
            skipped_version: self.settings.skipped_version.clone(),
            remind_after: self.settings.remind_after,
            needs_admin: self.backend.as_ref().is_some_and(|b| b.needs_admin()),
            can_update: self.backend.is_some(),
            reason: self.off_reason.clone(),
            automatic_checks: self.settings.automatic_checks && self.backend.is_some(),
            automatic_downloads: self.settings.automatic_downloads && self.backend.is_some(),
            channel: self.channel(),
            feed_url: self.feed_text(),
            last_checked: self.settings.last_checked,
            current_version: self
                .backend
                .as_ref()
                .map(|b| b.current_version())
                .unwrap_or_else(|| self.config.app_version.clone()),
            state: self.state.clone(),
        }
    }

    /// The feed address as shown: the one of this run, else the saved one; empty is the default feed.
    fn feed_text(&self) -> String {
        match &self.feed_override {
            Some(location) => location.display(),
            None => self.settings.feed_url.clone().unwrap_or_default(),
        }
    }

    /// Is an automatic check due now (updates-S04)?
    pub fn due(&self) -> bool {
        if self.backend.is_none() || !self.settings.automatic_checks || self.state.is_busy() {
            return false;
        }
        let now = (self.config.clock)();
        match self.settings.last_checked {
            None => true,
            Some(last) => now - last >= CHECK_INTERVAL_SECS || last > now + 60,
        }
    }

    fn off_error(&self) -> UpdateError {
        UpdateError::updates_off(self.off_reason.as_deref().unwrap_or(words::CANNOT_UPDATE))
    }

    fn fail(&mut self, failure: BackendFailure) -> UpdateError {
        let error = failure.into_error();
        self.set_state(UpdateState::Failed(error.clone()));
        error
    }

    fn save(&mut self) {
        // A failed write only loses a setting until the next change; the updater keeps working.
        let _ = self.store.save(&self.settings);
    }

    /// Check for Updates… (updates-S01). Starts the download when automatic downloads are on and a release was found.
    pub fn check(&mut self) -> UpdateResult<UpdateStatus> {
        self.run_check(false)
    }

    /// The automatic check (updates-S04): as [`Updater::check`], but a release that is skipped or reminded later (updates-S18) is not
    /// downloaded ahead of time: the person said they do not want it now.
    pub fn check_automatic(&mut self) -> UpdateResult<UpdateStatus> {
        self.run_check(true)
    }

    fn run_check(&mut self, automatic: bool) -> UpdateResult<UpdateStatus> {
        if self.backend.is_none() {
            return Err(self.off_error());
        }
        if matches!(
            self.state,
            UpdateState::Downloading { .. } | UpdateState::Applying(_)
        ) {
            // Already past the check: it runs or is about to apply.
            return Ok(self.status());
        }
        // A ready update stays offered while the feed is read again: a newer release replaces it (updates-S09).
        let ready = match &self.state {
            UpdateState::Ready(release) => Some(release.clone()),
            _ => None,
        };
        if ready.is_none() {
            self.set_state(UpdateState::Checking);
        }
        let channel = self.channel();
        let result = self.backend.as_ref().expect("checked above").check(channel);
        match result {
            Ok(found) => {
                self.settings.last_checked = Some((self.config.clock)());
                self.save();
                match (found, ready) {
                    // nothing newer than the ready one (the same release, or the feed has none): it stays ready
                    (Some(release), Some(ready)) if release.version == ready.version => {}
                    (None, Some(_)) => {}
                    (Some(release), ready) => {
                        if let Some(old) = ready {
                            // the waiting package is dropped: a newer release is offered in its place
                            self.backend.as_ref().expect("checked above").discard(&old);
                        }
                        let quiet = automatic
                            && self
                                .settings
                                .is_quiet(&release.version, (self.config.clock)());
                        self.set_state(UpdateState::Available(release));
                        if self.settings.automatic_downloads && !quiet {
                            self.download()?;
                        }
                    }
                    (None, None) => self.set_state(UpdateState::UpToDate),
                }
                Ok(self.status())
            }
            // a ready update stays ready when the feed cannot be read just now
            Err(_) if ready.is_some() => Ok(self.status()),
            Err(failure) => Err(self.fail(failure)),
        }
    }

    /// Download the release found by the last check (updates-S09).
    pub fn download(&mut self) -> UpdateResult<UpdateStatus> {
        if self.backend.is_none() {
            return Err(self.off_error());
        }
        let release = match &self.state {
            UpdateState::Available(r) => r.clone(),
            UpdateState::Failed(_) => self.candidate.clone().ok_or_else(UpdateError::not_ready)?,
            UpdateState::Ready(_) => return Ok(self.status()),
            _ => return Err(UpdateError::not_ready()),
        };
        self.candidate = Some(release.clone());
        self.cancel.store(false, Ordering::SeqCst);
        self.state = UpdateState::Downloading {
            release: release.clone(),
            percent: 0,
        };
        self.notify();
        let snapshot = std::sync::Mutex::new(self.status());
        let listener = self.listener.clone();
        let cancelled = self.cancel.clone();
        let report = move |percent: u8| {
            if cancelled.load(Ordering::SeqCst) {
                return;
            }
            let mut snapshot = snapshot.lock().unwrap();
            if let (Some(listener), UpdateState::Downloading { percent: p, .. }) =
                (&listener, &mut snapshot.state)
            {
                *p = percent;
                listener(&snapshot);
            }
        };
        let result =
            self.backend
                .as_ref()
                .expect("checked above")
                .download(&release, &report, &self.cancel);
        // Cancel (updates-S19): the engine stopped the transfer and deleted its partial file (or finished just before it was asked);
        // either way the person gave up on it and the update is offered again.
        let asked = self.cancel.swap(false, Ordering::SeqCst);
        if asked || result == Err(BackendFailure::Cancelled) {
            if result.is_ok() {
                // it finished in the same moment: it does not wait for a later start
                self.backend
                    .as_ref()
                    .expect("checked above")
                    .discard(&release);
            }
            self.set_state(UpdateState::Available(release));
            return Ok(self.status());
        }
        match result {
            Ok(()) => {
                self.set_state(UpdateState::Ready(release));
                Ok(self.status())
            }
            Err(failure) => Err(self.fail(failure)),
        }
    }

    /// Install Update (updates-S09): download first if needed, then start the applier, which waits for this process to exit and
    /// relaunches the new version. The caller quits the app when this returns `Ok`.
    pub fn install_and_restart(&mut self) -> UpdateResult<()> {
        self.apply(true)
    }

    /// Called when the app quits: applies a downloaded update without relaunching, when "Download updates automatically" is on.
    /// Returns whether it started the applier.
    pub fn apply_on_quit(&mut self) -> UpdateResult<bool> {
        if self.backend.is_none() || !self.settings.automatic_downloads {
            return Ok(false);
        }
        match self.state {
            UpdateState::Ready(_) => self.apply(false).map(|()| true),
            _ => Ok(false),
        }
    }

    fn apply(&mut self, restart: bool) -> UpdateResult<()> {
        if self.backend.is_none() {
            return Err(self.off_error());
        }
        if matches!(self.state, UpdateState::Available(_)) {
            self.download()?;
        }
        let release = match &self.state {
            UpdateState::Ready(r) => r.clone(),
            _ => return Err(UpdateError::not_ready()),
        };
        let result = self
            .backend
            .as_ref()
            .expect("checked above")
            .apply(&release, restart);
        match result {
            Ok(()) => {
                self.set_state(UpdateState::Applying(release));
                Ok(())
            }
            Err(failure) => Err(self.fail(failure)),
        }
    }

    // ---- settings (each is one change; a change writes updates.json, the same value writes nothing) ----

    /// Skip This Version (updates-S18): automatic checks stay quiet about `version`; a manual check still shows it.
    pub fn skip_version(&mut self, version: &str) -> UpdateResult<UpdateStatus> {
        let version = version.to_string();
        self.change(move |s| s.skipped_version = Some(version))
    }

    /// Remind Me Later (updates-S18): automatic checks stay quiet for a day.
    pub fn remind_later(&mut self) -> UpdateResult<UpdateStatus> {
        let until = (self.config.clock)() + REMIND_AFTER_SECS;
        self.change(move |s| s.remind_after = Some(until))
    }

    pub fn set_automatic_checks(&mut self, on: bool) -> UpdateResult<UpdateStatus> {
        self.change(|s| s.automatic_checks = on)
    }

    pub fn set_automatic_downloads(&mut self, on: bool) -> UpdateResult<UpdateStatus> {
        self.change(|s| s.automatic_downloads = on)
    }

    /// Switch the channel (updates-S10). The next check reads the new channel's feed; a found update of the old one is dropped.
    pub fn set_channel(&mut self, channel: Channel) -> UpdateResult<UpdateStatus> {
        let changed = self.channel() != channel;
        let status = self.change(|s| s.channel = channel)?;
        if changed && !self.state.is_busy() && !matches!(self.state, UpdateState::Ready(_)) {
            self.candidate = None;
            self.set_state(UpdateState::Idle);
            return Ok(self.status());
        }
        Ok(status)
    }

    /// Set the feed address (updates-S11); an empty text means the default feed. A refused address changes nothing.
    pub fn set_feed_address(&mut self, text: &str) -> UpdateResult<UpdateStatus> {
        let trimmed = text.trim();
        let new = if trimmed.is_empty() {
            None
        } else {
            Some(
                FeedLocation::parse(trimmed)
                    .map_err(|why| UpdateError::bad_feed_address(&why))?
                    .display(),
            )
        };
        if self.settings.feed_url == new && self.feed_override.is_none() {
            return Ok(self.status());
        }
        let was = self.settings.clone();
        let was_override = self.feed_override.take();
        self.settings.feed_url = new;
        self.rebuild_backend();
        if self.backend.is_none() {
            // the new feed makes this copy unable to update (a test copy on the public feed): keep the old one
            self.settings = was;
            self.feed_override = was_override;
            let error = self.off_error();
            self.rebuild_backend();
            return Err(error);
        }
        self.candidate = None;
        self.state = UpdateState::Idle;
        self.save();
        self.notify();
        Ok(self.status())
    }

    /// Use this feed for this run only (`COLIMA_DESK_UPDATE_FEED`, updates-S11): the address is checked as in
    /// [`Updater::set_feed_address`], but it is never written to `updates.json`, so the saved address and the next start are what they
    /// were. A refused address changes nothing.
    pub fn set_run_feed(&mut self, text: &str) -> UpdateResult<UpdateStatus> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Ok(self.status());
        }
        let location =
            FeedLocation::parse(trimmed).map_err(|why| UpdateError::bad_feed_address(&why))?;
        let was = self.feed_override.replace(location);
        self.rebuild_backend();
        if self.backend.is_none() {
            self.feed_override = was;
            let error = self.off_error();
            self.rebuild_backend();
            return Err(error);
        }
        self.candidate = None;
        self.state = UpdateState::Idle;
        self.refresh_pending();
        self.notify();
        Ok(self.status())
    }

    fn change(&mut self, edit: impl FnOnce(&mut UpdateSettings)) -> UpdateResult<UpdateStatus> {
        if self.backend.is_none() {
            return Err(self.off_error());
        }
        let before = self.settings.clone();
        edit(&mut self.settings);
        if self.settings != before {
            self.save();
            self.notify();
        }
        Ok(self.status())
    }
}
