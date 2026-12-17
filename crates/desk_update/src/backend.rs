//! The updater's engine behind one small trait, so the state machine ([`crate::Updater`]) is tested without a real install, and the real
//! one ([`VelopackBackend`]) is tested against a local feed.

use std::path::Path;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use velopack::locator::{self, LocationContext, VelopackLocator, VelopackLocatorConfig};
use velopack::sources::UpdateSource;
use velopack::{
    Error, UpdateCheck, UpdateInfo, UpdateManager, UpdateOptions, VelopackAsset, VelopackAssetFeed,
};

use crate::error::{UpdateError, UpdateErrorCode};
use crate::feed::Channel;
use crate::source::{
    SignedFeedSource, MARK_BAD_ENTRY, MARK_BAD_SIGNATURE, MARK_FEED_MISSING, MARK_UNSIGNED,
};

/// A release in the feed that is newer than the installed one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// The release notes as the packer got them (Markdown; may be empty).
    pub notes_markdown: String,
    /// The same, rendered (HTML; may be empty).
    pub notes_html: String,
    /// The size of the full package in bytes.
    pub size: u64,
}

impl Release {
    fn of_asset(asset: &VelopackAsset) -> Self {
        Self {
            version: asset.Version.clone(),
            notes_markdown: asset.NotesMarkdown.clone(),
            notes_html: asset.NotesHtml.clone(),
            size: asset.Size,
        }
    }
}

/// Why a backend step failed, before it is put into words ([`BackendFailure::into_error`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendFailure {
    /// This copy is not an installed Velopack app (the text says why; it is for the log, not for the person).
    NotInstalled(String),
    Unreachable(String),
    FeedMissing,
    /// The feed file has no signature, or the wrong one.
    Unverified,
    /// A package does not match its size or checksum; the partial file was deleted.
    Damaged,
    DiskFull,
    ApplyFailed(String),
    /// The person cancelled the admin password prompt of a `.deb`/`.rpm` install: nothing was installed, the app keeps running.
    Declined,
    /// A `.deb`/`.rpm` install needs `pkexec` and this computer has none.
    NoPkexec,
    Other(String),
}

impl BackendFailure {
    pub fn into_error(self) -> UpdateError {
        match self {
            BackendFailure::NotInstalled(_) => {
                UpdateError::updates_off(crate::words::CANNOT_UPDATE)
            }
            BackendFailure::Unreachable(_) => UpdateError::unreachable(),
            BackendFailure::FeedMissing => UpdateError::feed_missing(),
            BackendFailure::Unverified => UpdateError::unverified(),
            BackendFailure::Damaged => UpdateError::damaged(),
            BackendFailure::DiskFull => UpdateError::disk_full(),
            BackendFailure::ApplyFailed(_) => UpdateError::apply_failed(),
            BackendFailure::Declined => UpdateError::new(
                UpdateErrorCode::CommandFailed,
                "The update was not installed",
            )
            .with_recovery(
                "Colima Desk keeps running as it was. Press Install Update to try again",
            ),
            BackendFailure::NoPkexec => UpdateError::new(
                UpdateErrorCode::CommandFailed,
                "The update could not be installed",
            )
            .with_recovery("Download it from the releases page"),
            BackendFailure::Other(detail) => UpdateError::other(&detail),
        }
    }
}

/// What the updater needs from the thing that really updates.
pub trait UpdateBackend: Send + Sync {
    /// The installed version, as the package manifest writes it ("0.3.0-a").
    fn current_version(&self) -> String;
    /// Read the feed of `channel`. `Ok(None)`: nothing newer.
    fn check(&self, channel: Channel) -> Result<Option<Release>, BackendFailure>;
    /// Download `release` (a no-op when it is on disk), telling `progress` 0 to 100.
    fn download(&self, release: &Release, progress: &dyn Fn(u8)) -> Result<(), BackendFailure>;
    /// A downloaded release that is not installed yet.
    fn pending(&self) -> Option<Release>;
    /// Start the applier for the downloaded `release`. It waits for this process to exit, replaces the app, and relaunches it when
    /// `restart` is set. Returns once the applier runs: the caller quits the app right after.
    fn apply(&self, release: &Release, restart: bool) -> Result<(), BackendFailure>;
}

struct ArcSource(Arc<SignedFeedSource>);

impl UpdateSource for ArcSource {
    fn get_release_feed(
        &self,
        channel: &str,
        app: &velopack::bundle::Manifest,
        staged_user_id: &str,
    ) -> Result<VelopackAssetFeed, Error> {
        self.0.get_release_feed(channel, app, staged_user_id)
    }

    fn download_release_entry(
        &self,
        asset: &VelopackAsset,
        local_file: &Path,
        progress: Option<mpsc::Sender<i16>>,
    ) -> Result<(), Error> {
        self.0.download_release_entry(asset, local_file, progress)
    }
}

/// The real engine: the `velopack` crate over a [`SignedFeedSource`].
pub struct VelopackBackend {
    source: Arc<SignedFeedSource>,
    explicit_locator: Option<VelopackLocatorConfig>,
    locator: VelopackLocator,
    last_check: Mutex<Option<UpdateInfo>>,
}

impl VelopackBackend {
    /// Find the installed app from the running executable (`Contents/MacOS/UpdateMac` in a `.app`; `usr/bin/UpdateNix` in an AppImage).
    /// A copy that is not installed that way (cargo run, the tests, a .deb) fails with [`BackendFailure::NotInstalled`].
    pub fn detect(source: SignedFeedSource) -> Result<Self, BackendFailure> {
        let locator = locator::auto_locate_app_manifest(LocationContext::FromCurrentExe)
            .map_err(not_installed)?;
        Ok(Self::build(source, None, locator))
    }

    /// An app whose folders are given (the update tests; also an app started from a place the executable lookup does not know).
    pub fn with_locator(
        source: SignedFeedSource,
        config: VelopackLocatorConfig,
    ) -> Result<Self, BackendFailure> {
        let locator = VelopackLocator::new(&config).map_err(not_installed)?;
        Ok(Self::build(source, Some(config), locator))
    }

    fn build(
        source: SignedFeedSource,
        explicit_locator: Option<VelopackLocatorConfig>,
        locator: VelopackLocator,
    ) -> Self {
        Self {
            source: Arc::new(source),
            explicit_locator,
            locator,
            last_check: Mutex::new(None),
        }
    }

    fn manager(&self, channel: Channel) -> Result<UpdateManager, BackendFailure> {
        let options = UpdateOptions {
            // Never downgrade: a beta that is newer than the newest stable stays (updates-S10).
            AllowVersionDowngrade: false,
            ExplicitChannel: Some(channel.velopack_name()),
            ..Default::default()
        };
        UpdateManager::new_boxed(
            Box::new(ArcSource(self.source.clone())),
            Some(options),
            self.explicit_locator.clone(),
        )
        .map_err(failure_of)
    }

    fn clean_partials(&self) {
        let dir = self.locator.get_packages_dir();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                if entry.path().extension().is_some_and(|e| e == "partial") {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}

fn not_installed(e: Error) -> BackendFailure {
    BackendFailure::NotInstalled(e.to_string())
}

/// Velopack's error, in the updater's words.
pub(crate) fn failure_of(error: Error) -> BackendFailure {
    match &error {
        Error::NotInstalled(_) => BackendFailure::NotInstalled(error.to_string()),
        Error::Network(_) => BackendFailure::Unreachable(error.to_string()),
        Error::ChecksumInvalid(..) | Error::SizeInvalid(..) => BackendFailure::Damaged,
        Error::InvalidPackage(_) | Error::Zip(_) => BackendFailure::Damaged,
        Error::Io(e) if e.kind() == std::io::ErrorKind::StorageFull => BackendFailure::DiskFull,
        Error::Io(e) if e.kind() == std::io::ErrorKind::NotFound => {
            BackendFailure::Other(error.to_string())
        }
        Error::Json(_) | Error::Semver(_) => {
            BackendFailure::Other("the update list could not be read".to_string())
        }
        Error::Other(text) if text.starts_with(MARK_FEED_MISSING) => BackendFailure::FeedMissing,
        Error::Other(text)
            if text.starts_with(MARK_UNSIGNED) || text.starts_with(MARK_BAD_SIGNATURE) =>
        {
            BackendFailure::Unverified
        }
        Error::Other(text) if text.starts_with(MARK_BAD_ENTRY) => BackendFailure::Unverified,
        _ => BackendFailure::Other(error.to_string()),
    }
}

impl UpdateBackend for VelopackBackend {
    fn current_version(&self) -> String {
        self.locator.get_manifest_version_full_string()
    }

    fn check(&self, channel: Channel) -> Result<Option<Release>, BackendFailure> {
        let manager = self.manager(channel)?;
        match manager.check_for_updates().map_err(failure_of)? {
            UpdateCheck::UpdateAvailable(info) => {
                let release = Release::of_asset(&info.TargetFullRelease);
                *self.last_check.lock().unwrap() = Some(*info);
                Ok(Some(release))
            }
            UpdateCheck::NoUpdateAvailable | UpdateCheck::RemoteIsEmpty => {
                *self.last_check.lock().unwrap() = None;
                Ok(None)
            }
        }
    }

    fn download(&self, release: &Release, progress: &dyn Fn(u8)) -> Result<(), BackendFailure> {
        let info = self
            .last_check
            .lock()
            .unwrap()
            .clone()
            .filter(|info| info.TargetFullRelease.Version == release.version)
            .ok_or_else(|| {
                BackendFailure::Other("this update was not found by the last check".to_string())
            })?;
        let manager = self.manager(Channel::Stable)?;
        let (tx, rx) = mpsc::channel::<i16>();
        let result = std::thread::scope(|scope| {
            let manager = &manager;
            let info = &info;
            let worker = scope.spawn(move || manager.download_updates(info, Some(tx)));
            for percent in rx {
                progress(percent.clamp(0, 100) as u8);
            }
            worker.join()
        });
        match result {
            Ok(Ok(())) => {
                progress(100);
                Ok(())
            }
            Ok(Err(e)) => {
                let failure = failure_of(e);
                if failure == BackendFailure::Damaged {
                    self.clean_partials();
                }
                Err(failure)
            }
            Err(_) => Err(BackendFailure::Other(
                "the download stopped unexpectedly".to_string(),
            )),
        }
    }

    fn pending(&self) -> Option<Release> {
        let manager = self.manager(Channel::Stable).ok()?;
        manager
            .get_update_pending_restart()
            .as_ref()
            .map(Release::of_asset)
    }

    fn apply(&self, release: &Release, restart: bool) -> Result<(), BackendFailure> {
        let manager = self.manager(Channel::Stable)?;
        let asset = manager
            .get_update_pending_restart()
            .filter(|asset| asset.Version == release.version)
            .ok_or_else(|| {
                BackendFailure::ApplyFailed("the downloaded package is gone".to_string())
            })?;
        manager
            .wait_exit_then_apply_updates(&asset, false, restart, Vec::<String>::new())
            .map_err(|e| BackendFailure::ApplyFailed(e.to_string()))
    }
}
