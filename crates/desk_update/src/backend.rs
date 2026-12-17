//! The updater's engine behind one small trait, so the state machine ([`crate::Updater`]) is tested without a real install, and the real
//! one ([`VelopackBackend`]) is tested against a local feed.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use velopack::locator::{self, LocationContext, VelopackLocator, VelopackLocatorConfig};
use velopack::sources::UpdateSource;
use velopack::{
    Error, UpdateCheck, UpdateInfo, UpdateManager, UpdateOptions, VelopackAsset, VelopackAssetFeed,
};

use crate::error::{UpdateError, UpdateErrorCode};
use crate::feed::Channel;
use crate::private_dir;
use crate::source::{
    CancelFlag, SignedFeed, SignedFeedSource, MARK_BAD_ENTRY, MARK_BAD_SIGNATURE, MARK_CANCELLED,
    MARK_FEED_MISSING, MARK_UNSIGNED,
};
use crate::waiting::{self, Pin, Trust};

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
    /// There is no folder for downloaded packages that only this user can write in (none can be made, or the one there belongs to
    /// somebody else or is open to others): updates are off, and the text says why (updates-S33).
    NoSafeFolder(String),
    Unreachable(String),
    FeedMissing,
    /// The feed file has no signature, or the wrong one.
    Unverified,
    /// A package does not match its size or checksum; the partial file was deleted.
    Damaged,
    DiskFull,
    ApplyFailed(String),
    /// The person pressed Cancel while the package downloaded: the transfer stopped and the partial file was deleted (updates-S19).
    Cancelled,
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
            BackendFailure::NoSafeFolder(_) => {
                UpdateError::updates_off(crate::words::NO_SAFE_FOLDER)
            }
            BackendFailure::Unreachable(_) => UpdateError::unreachable(),
            BackendFailure::FeedMissing => UpdateError::feed_missing(),
            BackendFailure::Unverified => UpdateError::unverified(),
            BackendFailure::Damaged => UpdateError::damaged(),
            BackendFailure::DiskFull => UpdateError::disk_full(),
            BackendFailure::ApplyFailed(_) => UpdateError::apply_failed(),
            BackendFailure::Cancelled => UpdateError::other("the download was cancelled"),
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
    /// Download `release` (a no-op when it is on disk), telling `progress` 0 to 100. When `cancel` is set the transfer stops, its partial
    /// file is deleted and the answer is [`BackendFailure::Cancelled`] (updates-S19).
    fn download(
        &self,
        release: &Release,
        progress: &dyn Fn(u8),
        cancel: &CancelFlag,
    ) -> Result<(), BackendFailure>;
    /// A downloaded release that is not installed yet.
    fn pending(&self) -> Option<Release>;
    /// Delete a download that finished at the moment the person pressed Cancel (updates-S19): a cancelled update is not left waiting
    /// for a later start to apply. A no-op when nothing is on disk.
    fn discard(&self, _release: &Release) {}
    /// Installing asks for the system's admin password (a `.deb` or `.rpm` copy that is not root: `pkexec` runs the package manager).
    /// The window says so on its "Ready to Install" screen (updates-S19).
    fn needs_admin(&self) -> bool {
        false
    }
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

/// How the packages folder is checked before it is used (updates-S33).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackagesGuard {
    /// Not checked: the folder was given by the caller (the tests, an app started from a place the lookup does not know).
    Unchecked,
    /// The user's own folder, made `0700` by this crate: owned by this uid, closed to group and others, never a link.
    Private(u32),
    /// A folder Velopack made (the Mac's `~/Library/Caches`): owned by this uid, not writable by group or others, never a link.
    Closed(u32),
}

impl PackagesGuard {
    /// `Err(why)` when `dir` exists and breaks the rule; a folder that is not there yet is fine (it is made when the package comes).
    pub fn check(self, dir: &Path) -> Result<(), String> {
        match self {
            PackagesGuard::Unchecked => Ok(()),
            _ if std::fs::symlink_metadata(dir).is_err() => Ok(()),
            PackagesGuard::Private(me) => private_dir::check_folder(dir, me, true),
            PackagesGuard::Closed(me) => private_dir::check_folder(dir, me, false),
        }
    }
}

/// An installed Velopack app found from the running program, and where its packages go.
pub(crate) struct Located {
    pub locator: VelopackLocator,
    /// The locator as a config, when it is not the one Velopack finds by itself (Linux: our own packages folder); passed to every
    /// `UpdateManager` and to the start hook so nobody falls back to Velopack's default folder.
    pub config: Option<VelopackLocatorConfig>,
    pub packages: PathBuf,
    pub guard: PackagesGuard,
}

/// Find the installed app from the running executable (`Contents/MacOS/UpdateMac` in a `.app`; `usr/bin/UpdateNix` in an AppImage).
/// On Linux the packages go to `<cache>/colima-desk/velopack/packages`, a folder of the user's own (updates-S33), not to Velopack's
/// `/var/tmp/velopack/<id>/packages`, which every user can write in.
pub(crate) fn locate_installed(
    me: u32,
    cache_base: Option<PathBuf>,
) -> Result<Located, BackendFailure> {
    let found = locator::auto_locate_app_manifest(LocationContext::FromCurrentExe)
        .map_err(not_installed)?;
    // The AppImage (the one place Velopack's default folder is shared): our own folder. The Mac's is already the user's.
    if std::env::consts::OS == "linux" {
        let appimage = std::env::var_os("APPIMAGE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| BackendFailure::NotInstalled("APPIMAGE is not set".into()))?;
        let base = cache_base.ok_or_else(|| {
            BackendFailure::NoSafeFolder("neither XDG_CACHE_HOME nor HOME is set".into())
        })?;
        let packages =
            private_dir::ensure_private_dir(&base, &["colima-desk", "velopack", "packages"], me)
                .map_err(BackendFailure::NoSafeFolder)?;
        let located = locator::auto_locate_app_manifest(LocationContext::FromSpecifiedRootDir(
            appimage.clone(),
            Some(packages.clone()),
        ))
        .map_err(not_installed)?;
        let bin = located.get_current_bin_dir();
        let config = VelopackLocatorConfig {
            RootAppDir: appimage,
            UpdateExePath: located.get_update_path(),
            PackagesDir: packages.clone(),
            ManifestPath: bin.join("sq.version"),
            CurrentBinaryDir: bin,
            IsPortable: true,
        };
        return Ok(Located {
            locator: located,
            config: Some(config),
            packages,
            guard: PackagesGuard::Private(me),
        });
    }
    let packages = found.get_packages_dir();
    let guard = PackagesGuard::Closed(me);
    guard
        .check(&packages)
        .map_err(BackendFailure::NoSafeFolder)?;
    Ok(Located {
        locator: found,
        config: None,
        packages,
        guard,
    })
}

/// The real engine: the `velopack` crate over a [`SignedFeedSource`].
pub struct VelopackBackend {
    source: Arc<SignedFeedSource>,
    explicit_locator: Option<VelopackLocatorConfig>,
    locator: VelopackLocator,
    guard: PackagesGuard,
    last_check: Mutex<Option<Checked>>,
}

/// What the last check found: Velopack's answer and the signed feed it came from.
struct Checked {
    info: UpdateInfo,
    feed: Option<SignedFeed>,
}

impl VelopackBackend {
    /// Find the installed app from the running executable. A copy that is not installed that way (cargo run, the tests, a .deb) fails
    /// with [`BackendFailure::NotInstalled`]; an AppImage that has no safe folder for its packages fails with
    /// [`BackendFailure::NoSafeFolder`].
    pub fn detect(source: SignedFeedSource) -> Result<Self, BackendFailure> {
        let located = locate_installed(private_dir::current_uid(), private_dir::cache_base())?;
        Ok(Self::build(
            source,
            located.config,
            located.locator,
            located.guard,
        ))
    }

    /// An app whose folders are given (the update tests; also an app started from a place the executable lookup does not know). The
    /// packages folder is the caller's and is not checked; see [`VelopackBackend::with_guarded_locator`].
    pub fn with_locator(
        source: SignedFeedSource,
        config: VelopackLocatorConfig,
    ) -> Result<Self, BackendFailure> {
        Self::with_guarded_locator(source, config, PackagesGuard::Unchecked)
    }

    /// [`VelopackBackend::with_locator`] with the packages folder checked by `guard` before every use.
    pub fn with_guarded_locator(
        source: SignedFeedSource,
        config: VelopackLocatorConfig,
        guard: PackagesGuard,
    ) -> Result<Self, BackendFailure> {
        let locator = VelopackLocator::new(&config).map_err(not_installed)?;
        Ok(Self::build(source, Some(config), locator, guard))
    }

    fn build(
        source: SignedFeedSource,
        explicit_locator: Option<VelopackLocatorConfig>,
        locator: VelopackLocator,
        guard: PackagesGuard,
    ) -> Self {
        Self {
            source: Arc::new(source),
            explicit_locator,
            locator,
            guard,
            last_check: Mutex::new(None),
        }
    }

    /// The packages folder, after its check.
    fn packages_dir(&self) -> Result<PathBuf, BackendFailure> {
        let dir = self.locator.get_packages_dir();
        self.guard
            .check(&dir)
            .map_err(BackendFailure::NoSafeFolder)?;
        Ok(dir)
    }

    fn trust(&self) -> Trust {
        self.source.trust()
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
        Error::Other(text) if text.starts_with(MARK_CANCELLED) => BackendFailure::Cancelled,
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
                *self.last_check.lock().unwrap() = Some(Checked {
                    info: *info,
                    feed: self.source.last_feed(),
                });
                Ok(Some(release))
            }
            UpdateCheck::NoUpdateAvailable | UpdateCheck::RemoteIsEmpty => {
                *self.last_check.lock().unwrap() = None;
                Ok(None)
            }
        }
    }

    fn download(
        &self,
        release: &Release,
        progress: &dyn Fn(u8),
        cancel: &CancelFlag,
    ) -> Result<(), BackendFailure> {
        let (info, feed) = {
            let last = self.last_check.lock().unwrap();
            let checked = last
                .as_ref()
                .filter(|c| c.info.TargetFullRelease.Version == release.version)
                .ok_or_else(|| {
                    BackendFailure::Other("this update was not found by the last check".to_string())
                })?;
            (checked.info.clone(), checked.feed.clone())
        };
        let dir = self.packages_dir()?;
        let trust = self.trust();
        // The feed this package is pinned to (updates-S33): it must be a feed that passed its signature check.
        let feed = feed
            .and_then(|f| {
                String::from_utf8(f.bytes)
                    .ok()
                    .map(|text| (text, f.signature))
            })
            .ok_or_else(|| BackendFailure::Other("the update list was not kept".to_string()))?;
        // A package that already waits and is vouched for by its pinned feed is not downloaded again; whatever else lies in the folder
        // (an older release, a leftover, a file nobody vouched for) goes first, so Velopack never takes it for the download.
        if waiting::verify(&dir, &trust).is_some_and(|w| w.asset.Version == release.version) {
            progress(100);
            return Ok(());
        }
        waiting::clear(&dir);
        let manager = self.manager(Channel::Stable)?;
        self.source.arm(cancel);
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
        let failure = match result {
            Ok(Ok(())) => {
                // Pin the package to the signed entry that names it, then check it against that entry once more: from here on the
                // package is applied only when it still matches (the Install button, quitting, the next start).
                let pin = Pin {
                    feed: feed.0,
                    signature: feed.1,
                    version: release.version.clone(),
                };
                match waiting::write_pin(&dir, &pin) {
                    Ok(()) => match waiting::verify(&dir, &trust) {
                        Some(w) if w.asset.Version == release.version => {
                            progress(100);
                            return Ok(());
                        }
                        _ => BackendFailure::Damaged,
                    },
                    Err(e) => failure_of(e.into()),
                }
            }
            Ok(Err(e)) => failure_of(e),
            Err(_) => BackendFailure::Other("the download stopped unexpectedly".to_string()),
        };
        waiting::clear(&dir);
        Err(failure)
    }

    fn discard(&self, _release: &Release) {
        if let Ok(dir) = self.packages_dir() {
            waiting::clear(&dir);
        }
    }

    fn pending(&self) -> Option<Release> {
        let dir = self.packages_dir().ok()?;
        let found = waiting::verify(&dir, &self.trust())?;
        // a package that is not newer than what runs now was installed already (or is an old leftover): it is not waiting
        let newer = semver::Version::parse(&found.asset.Version)
            .map(|v| v > self.locator.get_manifest_version())
            .unwrap_or(false);
        if !newer {
            waiting::clear(&dir);
            return None;
        }
        Some(Release::of_asset(&found.asset))
    }

    fn apply(&self, release: &Release, restart: bool) -> Result<(), BackendFailure> {
        let dir = self.packages_dir()?;
        // Checked again right before the applier reads it: only the package the signed entry names, and only when its size and SHA-256
        // are still that entry's. A file swapped in the folder since the download is deleted and never applied.
        let found = waiting::verify(&dir, &self.trust())
            .filter(|w| w.asset.Version == release.version)
            .ok_or(BackendFailure::Damaged)?;
        let manager = self.manager(Channel::Stable)?;
        manager
            .wait_exit_then_apply_updates(&found.asset, false, restart, Vec::<String>::new())
            .map_err(|e| BackendFailure::ApplyFailed(e.to_string()))
    }
}
