//! The engine of a `.deb` or `.rpm` copy (D-058, updates-S25 to S29): the same check, window and words as the Velopack copies, with the
//! package manager as the applier.
//!
//! - check: read `linux-packages.<channel>.json` and its `.sig` (signed like the Velopack feed, updates-S12); a version newer than the
//!   installed one is "available", with the notes of the list.
//! - download: the package file of this system (`deb` or `rpm` entry) into the app's cache folder, its size and SHA-256 checked against
//!   the signed list; a file that does not match is deleted (updates-S07). The signed list is kept next to it.
//! - apply: `pkexec apt-get install -y <file>` (deb) or `pkexec dnf install -y <file>` (rpm), which is the desktop's own admin password
//!   prompt; as root (a container, a server) it runs the command directly. The list and the file are checked again just before, so a
//!   file swapped in the cache after the download is not installed. A cancelled prompt is a plain "The update was not installed" and the
//!   app keeps running. Then `/usr/bin/colima-desk` is started again once this process has quit.
//!
//! Which copy is a system package: the package writes `/usr/share/colima-desk/install-kind` (`deb` or `rpm`) and the running program is
//! `/usr/bin/colima-desk` ([`SystemInstall`]). A copy run from `cargo run` on a computer that has the package installed is not one.

use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::backend::{failure_of, BackendFailure, Release, UpdateBackend};
use crate::feed::{Channel, FeedKey};
use crate::private_dir;
use crate::source::{is_plain_name, CancelFlag, SignedFeedSource};

/// Written by the package at build time: `deb` or `rpm`.
pub const INSTALL_KIND_FILE: &str = "/usr/share/colima-desk/install-kind";
/// Where the package puts the program; a relaunch starts it again.
pub const INSTALLED_BINARY: &str = "/usr/bin/colima-desk";

/// The package manager of this system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    Deb,
    Rpm,
}

impl PackageKind {
    /// The text of the `install-kind` file.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim() {
            "deb" => Some(PackageKind::Deb),
            "rpm" => Some(PackageKind::Rpm),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            PackageKind::Deb => "deb",
            PackageKind::Rpm => "rpm",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            PackageKind::Deb => ".deb",
            PackageKind::Rpm => ".rpm",
        }
    }

    /// The installer and its arguments (without `pkexec`).
    pub fn install_command(self, file: &Path) -> (&'static str, Vec<OsString>) {
        match self {
            PackageKind::Deb => (
                "apt-get",
                vec!["install".into(), "-y".into(), file.as_os_str().to_owned()],
            ),
            PackageKind::Rpm => (
                "dnf",
                vec!["install".into(), "-y".into(), file.as_os_str().to_owned()],
            ),
        }
    }
}

/// One package file of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageFile {
    pub file: String,
    pub size: u64,
    pub sha256: String,
}

/// `linux-packages.<channel>.json`: the newest version and its packages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageList {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deb: Option<PackageFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rpm: Option<PackageFile>,
}

impl PackageList {
    pub fn entry(&self, kind: PackageKind) -> Option<&PackageFile> {
        match kind {
            PackageKind::Deb => self.deb.as_ref(),
            PackageKind::Rpm => self.rpm.as_ref(),
        }
    }
}

/// How the admin step ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallOutcome {
    Installed,
    /// The person cancelled the password prompt (or was not allowed).
    Declined,
    /// Not root and no `pkexec`.
    NoPkexec,
    Failed(String),
}

/// The admin step and the relaunch, behind a trait so the tests run neither `pkexec` nor the package manager.
pub trait Installer: Send + Sync {
    fn install(&self, kind: PackageKind, file: &Path) -> InstallOutcome;
    /// Installing asks the person for the admin password (not root: `pkexec` shows the desktop's prompt).
    fn needs_admin(&self) -> bool;
    /// Start `/usr/bin/colima-desk` once this process has quit.
    fn relaunch(&self);
}

/// The real thing: `pkexec <apt-get|dnf> install -y <file>`, or the same directly when this process is root.
pub struct AdminInstaller;

impl AdminInstaller {
    fn is_root() -> bool {
        fs::metadata("/proc/self")
            .map(|m| m.uid() == 0)
            .unwrap_or(false)
    }

    fn find(program: &str) -> Option<PathBuf> {
        let path = std::env::var_os("PATH").unwrap_or_default();
        std::env::split_paths(&path)
            .chain(["/usr/bin", "/bin", "/usr/sbin"].map(PathBuf::from))
            .map(|dir| dir.join(program))
            .find(|candidate| candidate.is_file())
    }
}

impl Installer for AdminInstaller {
    fn needs_admin(&self) -> bool {
        !Self::is_root()
    }

    fn install(&self, kind: PackageKind, file: &Path) -> InstallOutcome {
        let (program, args) = kind.install_command(file);
        let root = Self::is_root();
        let mut command = if root {
            Command::new(program)
        } else {
            match Self::find("pkexec") {
                Some(pkexec) => {
                    let mut c = Command::new(pkexec);
                    c.arg(program);
                    c
                }
                None => return InstallOutcome::NoPkexec,
            }
        };
        let output = command
            .args(args)
            .env("DEBIAN_FRONTEND", "noninteractive")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output();
        let output = match output {
            Ok(output) => output,
            Err(e) => return InstallOutcome::Failed(e.to_string()),
        };
        match output.status.code() {
            Some(0) => InstallOutcome::Installed,
            // pkexec: 126 = the person dismissed the dialog, 127 = not authorized (or the wrong password was given three times)
            Some(126 | 127) if !root => InstallOutcome::Declined,
            _ => {
                let text = String::from_utf8_lossy(&output.stderr);
                let last = text
                    .lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("the package manager failed");
                InstallOutcome::Failed(last.trim().to_string())
            }
        }
    }

    fn relaunch(&self) {
        use std::os::unix::process::CommandExt;
        // A shell that waits for this process to go away (so the single-instance check does not meet it), then starts the program. It
        // is its own process group: quitting this app does not take it down.
        let _ = Command::new("/bin/sh")
            .arg("-c")
            .arg("while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; shift; exec \"$@\"")
            .arg("sh")
            .arg(std::process::id().to_string())
            .arg(INSTALLED_BINARY)
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

/// Where a system-package copy finds its marks (the tests point them at a temp folder).
#[derive(Debug, Clone)]
pub struct SystemInstall {
    pub kind_file: PathBuf,
    pub binary: PathBuf,
    pub current_exe: Option<PathBuf>,
    /// Where packages are kept; `None`: this computer has no cache folder, so there is no safe place (updates-S33).
    pub cache_dir: Option<PathBuf>,
}

impl SystemInstall {
    /// This computer: the package's `install-kind`, the running program, and `~/.cache/colima-desk/updates`. With neither
    /// `XDG_CACHE_HOME` nor `HOME` there is no cache folder (`None`): a folder in `/tmp` would be every user's, so updates are off.
    pub fn real() -> Self {
        Self {
            kind_file: INSTALL_KIND_FILE.into(),
            binary: INSTALLED_BINARY.into(),
            current_exe: std::env::current_exe().ok(),
            cache_dir: private_dir::cache_base()
                .map(|base| base.join("colima-desk").join("updates")),
        }
    }

    /// `Some` when the package says it is a `.deb` or `.rpm` and this is the program it installed.
    pub fn kind(&self) -> Option<PackageKind> {
        let kind = PackageKind::parse(&fs::read_to_string(&self.kind_file).ok()?)?;
        let exe = fs::canonicalize(self.current_exe.as_ref()?).ok()?;
        let installed = fs::canonicalize(&self.binary).ok()?;
        (exe == installed).then_some(kind)
    }
}

/// A list that passed its signature (when there is a key), with the bytes and the signature text it was read from.
#[derive(Debug, Clone)]
struct Checked {
    list: PackageList,
    bytes: Vec<u8>,
    signature: String,
}

pub struct SystemPackageBackend {
    source: SignedFeedSource,
    key: Option<FeedKey>,
    kind: PackageKind,
    installed: String,
    cache_dir: PathBuf,
    installer: Arc<dyn Installer>,
    last_check: Mutex<Option<Checked>>,
}

const PENDING_LIST: &str = "pending.json";
const PENDING_SIGNATURE: &str = "pending.json.sig";

fn other(text: &str) -> BackendFailure {
    BackendFailure::Other(text.to_string())
}

fn parse_version(text: &str) -> Option<semver::Version> {
    semver::Version::parse(text.trim()).ok()
}

impl SystemPackageBackend {
    /// `key` is the key the signature is checked with (`None`: a test feed with no key, as for [`SignedFeedSource`]; it must be the same
    /// the `source` was built with).
    pub fn new(
        source: SignedFeedSource,
        key: Option<FeedKey>,
        kind: PackageKind,
        installed_version: &str,
        cache_dir: PathBuf,
        installer: Arc<dyn Installer>,
    ) -> Self {
        Self {
            source,
            key,
            kind,
            installed: installed_version.to_string(),
            cache_dir,
            installer,
            last_check: Mutex::new(None),
        }
    }

    /// The engine of this computer, or `NotInstalled` when it is not a `.deb` or `.rpm` copy.
    pub fn detect(
        source: SignedFeedSource,
        key: Option<FeedKey>,
        installed_version: &str,
        install: &SystemInstall,
    ) -> Result<Self, BackendFailure> {
        let kind = install.kind().ok_or_else(|| {
            BackendFailure::NotInstalled("not a .deb or .rpm package install".into())
        })?;
        let cache_dir = install.cache_dir.clone().ok_or_else(|| {
            BackendFailure::NoSafeFolder("neither XDG_CACHE_HOME nor HOME is set".into())
        })?;
        Ok(Self::new(
            source,
            key,
            kind,
            installed_version,
            cache_dir,
            Arc::new(AdminInstaller),
        ))
    }

    fn entry_of<'a>(&self, list: &'a PackageList) -> Result<&'a PackageFile, BackendFailure> {
        let entry = list
            .entry(self.kind)
            .ok_or_else(|| other("the update list has no package for this system"))?;
        if !is_plain_name(&entry.file, self.kind.extension()) {
            return Err(BackendFailure::Unverified);
        }
        Ok(entry)
    }

    /// Read a list, checking its signature when there is a key.
    fn parse_checked(&self, bytes: &[u8], signature: &str) -> Result<PackageList, BackendFailure> {
        if let Some(key) = &self.key {
            key.verify(bytes, signature)
                .map_err(|_| BackendFailure::Unverified)?;
        }
        serde_json::from_slice(bytes).map_err(|_| other("the update list could not be read"))
    }

    fn release_of(list: &PackageList, entry: &PackageFile) -> Release {
        Release {
            version: list.version.clone(),
            notes_markdown: list.notes.clone(),
            notes_html: String::new(),
            size: entry.size,
        }
    }

    fn is_newer(&self, version: &str) -> Result<bool, BackendFailure> {
        let new =
            parse_version(version).ok_or_else(|| other("the update list could not be read"))?;
        let old = parse_version(&self.installed)
            .ok_or_else(|| other("the installed version could not be read"))?;
        Ok(new > old)
    }

    /// The cache folder, made `0700` when it is missing and refused when it is not the user's own: owned by somebody else, open to
    /// group or others, or a link (updates-S33). The part of the path that exists (`~/.cache`) must belong to the user and not be
    /// writable by others; every folder below it is made and checked one by one.
    fn ensure_cache_dir(&self) -> Result<(), BackendFailure> {
        private_dir::ensure_private_path(&self.cache_dir, private_dir::current_uid())
            .map(|_| ())
            .map_err(BackendFailure::NoSafeFolder)
    }

    /// Remove the package files and the saved list from the cache folder.
    fn clear_cache(&self) {
        let Ok(entries) = fs::read_dir(&self.cache_dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let ours = name == PENDING_LIST
                || name == PENDING_SIGNATURE
                || name.ends_with(".partial")
                || name.ends_with(".deb")
                || name.ends_with(".rpm");
            if ours {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    fn save_pending(&self, checked: &Checked) -> Result<(), BackendFailure> {
        fs::write(self.cache_dir.join(PENDING_LIST), &checked.bytes)
            .and_then(|()| fs::write(self.cache_dir.join(PENDING_SIGNATURE), &checked.signature))
            .map_err(|e| failure_of(e.into()))
    }

    /// The list saved by the last download, checked again.
    fn load_pending(&self) -> Option<PackageList> {
        // a saved list in a folder that is not the user's own is not read
        private_dir::check_folder(&self.cache_dir, private_dir::current_uid(), true).ok()?;
        let bytes = fs::read(self.cache_dir.join(PENDING_LIST)).ok()?;
        let signature =
            fs::read_to_string(self.cache_dir.join(PENDING_SIGNATURE)).unwrap_or_default();
        self.parse_checked(&bytes, &signature).ok()
    }
}

/// Size and SHA-256 of the file against its entry.
fn file_matches(path: &Path, entry: &PackageFile) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if meta.len() != entry.size {
        return false;
    }
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buffer[..n]),
            Err(_) => return false,
        }
    }
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    digest.eq_ignore_ascii_case(entry.sha256.trim())
}

impl UpdateBackend for SystemPackageBackend {
    fn current_version(&self) -> String {
        self.installed.clone()
    }

    fn check(&self, channel: Channel) -> Result<Option<Release>, BackendFailure> {
        let (bytes, signature) = self
            .source
            .fetch_signed(&channel.packages_file())
            .map_err(failure_of)?;
        let list: PackageList = serde_json::from_slice(&bytes)
            .map_err(|_| other("the update list could not be read"))?;
        // Up to date comes first: a list with nothing newer is no error, even when it has no package for this system (updates-S26).
        if !self.is_newer(&list.version)? {
            *self.last_check.lock().unwrap() = None;
            return Ok(None);
        }
        let entry = self.entry_of(&list)?;
        let release = Self::release_of(&list, entry);
        *self.last_check.lock().unwrap() = Some(Checked {
            list,
            bytes,
            signature,
        });
        Ok(Some(release))
    }

    fn download(
        &self,
        release: &Release,
        progress: &dyn Fn(u8),
        cancel: &CancelFlag,
    ) -> Result<(), BackendFailure> {
        let checked = self
            .last_check
            .lock()
            .unwrap()
            .clone()
            .filter(|c| c.list.version == release.version)
            .ok_or_else(|| other("this update was not found by the last check"))?;
        let entry = self.entry_of(&checked.list)?.clone();
        self.ensure_cache_dir()?;
        let target = self.cache_dir.join(&entry.file);
        if file_matches(&target, &entry) {
            self.save_pending(&checked)?;
            progress(100);
            return Ok(());
        }
        // anything older that is still lying in the cache goes first
        self.clear_cache();
        let partial = self.cache_dir.join(format!("{}.partial", entry.file));
        let (tx, rx) = mpsc::channel::<i16>();
        let result = std::thread::scope(|scope| {
            let source = &self.source;
            let (name, size, partial) = (&entry.file, entry.size, &partial);
            let worker =
                scope.spawn(move || source.download_named(name, size, partial, Some(tx), cancel));
            for percent in rx {
                progress(percent.clamp(0, 99) as u8);
            }
            worker.join()
        });
        match result {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                let _ = fs::remove_file(&partial);
                return Err(failure_of(e));
            }
            Err(_) => {
                let _ = fs::remove_file(&partial);
                return Err(other("the download stopped unexpectedly"));
            }
        }
        if !file_matches(&partial, &entry) {
            let _ = fs::remove_file(&partial);
            return Err(BackendFailure::Damaged);
        }
        fs::rename(&partial, &target).map_err(|e| failure_of(e.into()))?;
        self.save_pending(&checked)?;
        progress(100);
        Ok(())
    }

    fn needs_admin(&self) -> bool {
        self.installer.needs_admin()
    }

    fn discard(&self, _release: &Release) {
        self.clear_cache();
    }

    fn pending(&self) -> Option<Release> {
        let list = self.load_pending()?;
        let entry = list.entry(self.kind)?;
        if !is_plain_name(&entry.file, self.kind.extension()) {
            return None;
        }
        // an update that is not newer than what runs now was installed (or is an old leftover): it is not pending
        if !self.is_newer(&list.version).unwrap_or(false) {
            self.clear_cache();
            return None;
        }
        let size = fs::metadata(self.cache_dir.join(&entry.file)).ok()?.len();
        (size == entry.size).then(|| Self::release_of(&list, entry))
    }

    fn apply(&self, release: &Release, restart: bool) -> Result<(), BackendFailure> {
        if !restart {
            // Quitting never asks for the admin password: the downloaded package waits in the cache and is offered as ready at the next
            // launch.
            return Ok(());
        }
        let list = self
            .load_pending()
            .filter(|l| l.version == release.version)
            .ok_or_else(|| BackendFailure::ApplyFailed("the downloaded package is gone".into()))?;
        let entry = self.entry_of(&list)?;
        let path = self.cache_dir.join(&entry.file);
        // Checked again right before the installer reads it: a file swapped in the cache since the download is refused.
        if !file_matches(&path, entry) {
            self.clear_cache();
            return Err(BackendFailure::Damaged);
        }
        match self.installer.install(self.kind, &path) {
            InstallOutcome::Installed => {
                self.clear_cache();
                self.installer.relaunch();
                Ok(())
            }
            InstallOutcome::Declined => Err(BackendFailure::Declined),
            InstallOutcome::NoPkexec => Err(BackendFailure::NoPkexec),
            InstallOutcome::Failed(why) => Err(BackendFailure::ApplyFailed(why)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feed::{sign_feed, FeedLocation};

    const SEED: [u8; 32] = [11; 32];

    fn no_cancel() -> CancelFlag {
        Arc::new(std::sync::atomic::AtomicBool::new(false))
    }

    struct Recorder {
        outcome: Mutex<InstallOutcome>,
        installed: Mutex<Vec<(PackageKind, PathBuf)>>,
        relaunched: Mutex<u32>,
    }

    impl Recorder {
        fn new(outcome: InstallOutcome) -> Arc<Self> {
            Arc::new(Self {
                outcome: Mutex::new(outcome),
                installed: Mutex::new(vec![]),
                relaunched: Mutex::new(0),
            })
        }
    }

    impl Installer for Recorder {
        fn needs_admin(&self) -> bool {
            true
        }
        fn install(&self, kind: PackageKind, file: &Path) -> InstallOutcome {
            self.installed
                .lock()
                .unwrap()
                .push((kind, file.to_path_buf()));
            self.outcome.lock().unwrap().clone()
        }
        fn relaunch(&self) {
            *self.relaunched.lock().unwrap() += 1;
        }
    }

    struct Rig {
        dir: tempfile::TempDir,
        recorder: Arc<Recorder>,
    }

    impl Rig {
        fn feed(&self) -> PathBuf {
            self.dir.path().join("feed")
        }
        fn cache(&self) -> PathBuf {
            self.dir.path().join("cache")
        }
        fn backend(&self, kind: PackageKind, installed: &str) -> SystemPackageBackend {
            let key = FeedKey::of_seed(&SEED);
            let source =
                SignedFeedSource::new(FeedLocation::Dir(self.feed()), Some(key.clone()), installed);
            SystemPackageBackend::new(
                source,
                Some(key),
                kind,
                installed,
                self.cache(),
                self.recorder.clone(),
            )
        }
    }

    fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// A feed folder offering 0.3.2 with a .deb and an .rpm; returns the rig.
    fn rig(outcome: InstallOutcome) -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let feed = dir.path().join("feed");
        fs::create_dir_all(&feed).unwrap();
        let deb = b"pretend deb bytes".to_vec();
        let rpm = b"pretend rpm bytes, longer".to_vec();
        fs::write(
            feed.join("Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb"),
            &deb,
        )
        .unwrap();
        fs::write(feed.join("Colima-Desk-0.3.2-Fedora-x86_64.rpm"), &rpm).unwrap();
        let list = PackageList {
            version: "0.3.2".into(),
            notes: "Fixes and a faster list".into(),
            deb: Some(PackageFile {
                file: "Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb".into(),
                size: deb.len() as u64,
                sha256: sha(&deb),
            }),
            rpm: Some(PackageFile {
                file: "Colima-Desk-0.3.2-Fedora-x86_64.rpm".into(),
                size: rpm.len() as u64,
                sha256: sha(&rpm),
            }),
        };
        write_list(&feed, &list);
        Rig {
            dir,
            recorder: Recorder::new(outcome),
        }
    }

    fn write_list(feed: &Path, list: &PackageList) {
        let bytes = serde_json::to_vec_pretty(list).unwrap();
        fs::write(feed.join("linux-packages.stable.json"), &bytes).unwrap();
        fs::write(
            feed.join("linux-packages.stable.json.sig"),
            sign_feed(&SEED, &bytes),
        )
        .unwrap();
    }

    #[test]
    fn case_updr_34_the_signed_package_list_is_checked() {
        let rig = rig(InstallOutcome::Installed);
        // newer: available, with the notes
        let backend = rig.backend(PackageKind::Deb, "0.3.1");
        let found = backend.check(Channel::Stable).unwrap().unwrap();
        assert_eq!(found.version, "0.3.2");
        assert_eq!(found.notes_markdown, "Fixes and a faster list");
        assert_eq!(found.size, 17);
        assert_eq!(backend.current_version(), "0.3.1");
        // the rpm system reads its own entry
        let found = rig
            .backend(PackageKind::Rpm, "0.3.1")
            .check(Channel::Stable)
            .unwrap()
            .unwrap();
        assert_eq!(found.size, 25);
        // the same or a newer version installed: nothing
        assert_eq!(
            rig.backend(PackageKind::Deb, "0.3.2")
                .check(Channel::Stable),
            Ok(None)
        );
        assert_eq!(
            rig.backend(PackageKind::Deb, "0.4.0")
                .check(Channel::Stable),
            Ok(None)
        );
        // a pre-release sorts before its release, and test.2 after test.1
        assert!(rig
            .backend(PackageKind::Deb, "0.3.2-beta.1")
            .check(Channel::Stable)
            .unwrap()
            .is_some());
        assert_eq!(
            rig.backend(PackageKind::Deb, "0.3.3-test.1")
                .check(Channel::Stable),
            Ok(None)
        );
        // no list for the channel
        assert_eq!(
            rig.backend(PackageKind::Deb, "0.3.1").check(Channel::Beta),
            Err(BackendFailure::FeedMissing)
        );
        // an altered list (one byte), a missing signature and another key's signature are refused
        let list = rig.feed().join("linux-packages.stable.json");
        let good = fs::read(&list).unwrap();
        let mut altered = good.clone();
        altered[good.len() / 2] ^= 1;
        fs::write(&list, &altered).unwrap();
        assert_eq!(
            rig.backend(PackageKind::Deb, "0.3.1")
                .check(Channel::Stable),
            Err(BackendFailure::Unverified)
        );
        fs::write(&list, &good).unwrap();
        fs::write(
            rig.feed().join("linux-packages.stable.json.sig"),
            sign_feed(&[12; 32], &good),
        )
        .unwrap();
        assert_eq!(
            rig.backend(PackageKind::Deb, "0.3.1")
                .check(Channel::Stable),
            Err(BackendFailure::Unverified)
        );
        fs::remove_file(rig.feed().join("linux-packages.stable.json.sig")).unwrap();
        assert_eq!(
            rig.backend(PackageKind::Deb, "0.3.1")
                .check(Channel::Stable),
            Err(BackendFailure::Unverified)
        );
    }

    #[test]
    fn case_updr_34_a_list_entry_cannot_leave_the_folder() {
        let rig = rig(InstallOutcome::Installed);
        let mut list: PackageList = serde_json::from_slice(
            &fs::read(rig.feed().join("linux-packages.stable.json")).unwrap(),
        )
        .unwrap();
        for bad in [
            "../colima-desk.deb",
            "/etc/passwd.deb",
            "a/b.deb",
            "x.deb?y",
            "colima.rpm",
        ] {
            list.deb.as_mut().unwrap().file = bad.into();
            write_list(&rig.feed(), &list);
            assert_eq!(
                rig.backend(PackageKind::Deb, "0.3.1")
                    .check(Channel::Stable),
                Err(BackendFailure::Unverified),
                "{bad}"
            );
        }
        // a list with no package for this system
        list.deb = None;
        write_list(&rig.feed(), &list);
        assert!(matches!(
            rig.backend(PackageKind::Deb, "0.3.1")
                .check(Channel::Stable),
            Err(BackendFailure::Other(_))
        ));
    }

    #[test]
    fn case_updr_35_the_package_download_is_checked_and_a_damaged_one_deleted() {
        let rig = rig(InstallOutcome::Installed);
        let backend = rig.backend(PackageKind::Deb, "0.3.1");
        let release = backend.check(Channel::Stable).unwrap().unwrap();
        // not found by a check: refused
        assert!(backend
            .download(
                &Release {
                    version: "9.9.9".into(),
                    ..release.clone()
                },
                &|_| {},
                &no_cancel()
            )
            .is_err());
        let seen = Mutex::new(vec![]);
        backend
            .download(&release, &|p| seen.lock().unwrap().push(p), &no_cancel())
            .unwrap();
        assert_eq!(*seen.lock().unwrap().last().unwrap(), 100);
        assert_eq!(
            fs::read(
                rig.cache()
                    .join("Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb")
            )
            .unwrap(),
            b"pretend deb bytes"
        );
        assert!(!rig
            .cache()
            .join("Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb.partial")
            .exists());
        assert_eq!(backend.pending().unwrap().version, "0.3.2");
        // downloading again is a no-op that keeps the file
        backend.download(&release, &|_| {}, &no_cancel()).unwrap();

        // one byte changed in the feed after the list was written: refused, nothing left in the cache
        let rig2 = self::rig(InstallOutcome::Installed);
        fs::write(
            rig2.feed()
                .join("Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb"),
            b"pretend deb byteX",
        )
        .unwrap();
        let backend = rig2.backend(PackageKind::Deb, "0.3.1");
        let release = backend.check(Channel::Stable).unwrap().unwrap();
        assert_eq!(
            backend.download(&release, &|_| {}, &no_cancel()),
            Err(BackendFailure::Damaged)
        );
        let left: Vec<_> = fs::read_dir(rig2.cache())
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert!(left.is_empty(), "{left:?}");
        assert!(backend.pending().is_none());
        // a short file: size mismatch
        fs::write(
            rig2.feed()
                .join("Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb"),
            b"short",
        )
        .unwrap();
        assert_eq!(
            backend.download(&release, &|_| {}, &no_cancel()),
            Err(BackendFailure::Damaged)
        );
        assert!(rig2.recorder.installed.lock().unwrap().is_empty());
    }

    #[test]
    fn case_updr_36_apply_installs_checks_again_and_relaunches() {
        let rig = rig(InstallOutcome::Installed);
        let backend = rig.backend(PackageKind::Deb, "0.3.1");
        let release = backend.check(Channel::Stable).unwrap().unwrap();
        backend.download(&release, &|_| {}, &no_cancel()).unwrap();
        // quitting never asks for a password and installs nothing; the package stays for the next launch
        backend.apply(&release, false).unwrap();
        assert!(rig.recorder.installed.lock().unwrap().is_empty());
        let next_launch = rig.backend(PackageKind::Deb, "0.3.1");
        assert_eq!(next_launch.pending().unwrap().version, "0.3.2");
        // Install Update: the installer gets the cached file of this system's kind, then the app relaunches
        backend.apply(&release, true).unwrap();
        let installed = rig.recorder.installed.lock().unwrap().clone();
        assert_eq!(
            installed,
            vec![(
                PackageKind::Deb,
                rig.cache()
                    .join("Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb")
            )]
        );
        assert_eq!(*rig.recorder.relaunched.lock().unwrap(), 1);
        assert!(!rig
            .cache()
            .join("Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb")
            .exists());
        assert!(next_launch.pending().is_none());
    }

    #[test]
    fn case_updr_36_a_cancelled_prompt_keeps_everything_and_can_be_tried_again() {
        let rig = rig(InstallOutcome::Declined);
        let backend = rig.backend(PackageKind::Rpm, "0.3.1");
        let release = backend.check(Channel::Stable).unwrap().unwrap();
        backend.download(&release, &|_| {}, &no_cancel()).unwrap();
        let error = backend.apply(&release, true).unwrap_err();
        assert_eq!(error, BackendFailure::Declined);
        let words = error.into_error();
        assert_eq!(words.message, "The update was not installed");
        assert!(!words.message.ends_with('.'));
        assert_eq!(*rig.recorder.relaunched.lock().unwrap(), 0);
        // the package is still there: the person presses Install Update again and says yes
        assert_eq!(backend.pending().unwrap().version, "0.3.2");
        *rig.recorder.outcome.lock().unwrap() = InstallOutcome::Installed;
        backend.apply(&release, true).unwrap();
        assert_eq!(
            rig.recorder.installed.lock().unwrap().last().unwrap().0,
            PackageKind::Rpm
        );
        // no pkexec, and a failing package manager
        let rig = self::rig(InstallOutcome::NoPkexec);
        let backend = rig.backend(PackageKind::Deb, "0.3.1");
        let release = backend.check(Channel::Stable).unwrap().unwrap();
        backend.download(&release, &|_| {}, &no_cancel()).unwrap();
        let error = backend.apply(&release, true).unwrap_err();
        assert_eq!(error, BackendFailure::NoPkexec);
        let words = error.into_error();
        assert_eq!(
            words.recovery.as_deref(),
            Some("Download it from the releases page")
        );
        *rig.recorder.outcome.lock().unwrap() = InstallOutcome::Failed("dpkg: error".into());
        assert_eq!(
            backend.apply(&release, true),
            Err(BackendFailure::ApplyFailed("dpkg: error".into()))
        );
    }

    #[test]
    fn case_updr_36_a_package_swapped_in_the_cache_is_not_installed() {
        let rig = rig(InstallOutcome::Installed);
        let backend = rig.backend(PackageKind::Deb, "0.3.1");
        let release = backend.check(Channel::Stable).unwrap().unwrap();
        backend.download(&release, &|_| {}, &no_cancel()).unwrap();
        fs::write(
            rig.cache()
                .join("Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb"),
            b"pretend deb byteX",
        )
        .unwrap();
        assert_eq!(backend.apply(&release, true), Err(BackendFailure::Damaged));
        assert!(rig.recorder.installed.lock().unwrap().is_empty());
        assert!(!rig
            .cache()
            .join("Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb")
            .exists());
        // a forged saved list (no valid signature) is not a pending update
        let rig = self::rig(InstallOutcome::Installed);
        let backend = rig.backend(PackageKind::Deb, "0.3.1");
        let release = backend.check(Channel::Stable).unwrap().unwrap();
        backend.download(&release, &|_| {}, &no_cancel()).unwrap();
        fs::write(rig.cache().join(PENDING_SIGNATURE), "AAAA").unwrap();
        assert!(backend.pending().is_none());
        assert!(backend.apply(&release, true).is_err());
        assert!(rig.recorder.installed.lock().unwrap().is_empty());
    }

    #[test]
    fn case_updr_54_up_to_date_is_decided_before_this_systems_entry_is_looked_for() {
        let rig = rig(InstallOutcome::Installed);
        let mut list: PackageList = serde_json::from_slice(
            &fs::read(rig.feed().join("linux-packages.stable.json")).unwrap(),
        )
        .unwrap();
        // a list of the version that runs, with no package for this system and a bad file name for the other: nothing is newer, so
        // there is nothing to look for and nothing to complain about
        list.version = "0.3.1".into();
        list.deb = None;
        list.rpm.as_mut().unwrap().file = "../x.rpm".into();
        write_list(&rig.feed(), &list);
        assert_eq!(
            rig.backend(PackageKind::Deb, "0.3.1")
                .check(Channel::Stable),
            Ok(None)
        );
        assert_eq!(
            rig.backend(PackageKind::Rpm, "0.3.1")
                .check(Channel::Stable),
            Ok(None)
        );
        // a newer list with no package for this system is still an error
        list.version = "0.3.2".into();
        write_list(&rig.feed(), &list);
        assert!(matches!(
            rig.backend(PackageKind::Deb, "0.3.1")
                .check(Channel::Stable),
            Err(BackendFailure::Other(_))
        ));
    }

    fn downloaded_to(rig: &Rig) -> Result<(), BackendFailure> {
        let backend = rig.backend(PackageKind::Deb, "0.3.1");
        let release = backend.check(Channel::Stable).unwrap().unwrap();
        backend.download(&release, &|_| {}, &CancelFlag::default())
    }

    #[test]
    fn case_updr_54_the_cache_folder_is_made_0700() {
        use std::os::unix::fs::PermissionsExt;
        let rig = rig(InstallOutcome::Installed);
        downloaded_to(&rig).unwrap();
        let mode = fs::metadata(rig.cache()).unwrap().permissions().mode() & 0o7777;
        assert_eq!(mode, 0o700);
    }

    #[test]
    fn case_updr_54_a_cache_folder_open_to_others_is_refused_and_nothing_is_written_in_it() {
        use std::os::unix::fs::PermissionsExt;
        let rig = rig(InstallOutcome::Installed);
        // somebody else made it first and left it open
        fs::create_dir(rig.cache()).unwrap();
        fs::set_permissions(rig.cache(), fs::Permissions::from_mode(0o777)).unwrap();
        assert!(matches!(
            downloaded_to(&rig),
            Err(BackendFailure::NoSafeFolder(_))
        ));
        assert_eq!(fs::read_dir(rig.cache()).unwrap().count(), 0);
    }

    #[test]
    fn case_updr_54_a_cache_folder_that_is_a_link_is_refused() {
        let rig = rig(InstallOutcome::Installed);
        let elsewhere = rig.dir.path().join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, rig.cache()).unwrap();
        assert!(matches!(
            downloaded_to(&rig),
            Err(BackendFailure::NoSafeFolder(_))
        ));
        assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    }

    #[test]
    fn case_updr_54_a_saved_list_in_a_folder_open_to_others_is_not_read() {
        use std::os::unix::fs::PermissionsExt;
        let rig = rig(InstallOutcome::Installed);
        downloaded_to(&rig).unwrap();
        let backend = rig.backend(PackageKind::Deb, "0.3.1");
        assert!(backend.pending().is_some());
        fs::set_permissions(rig.cache(), fs::Permissions::from_mode(0o777)).unwrap();
        assert!(backend.pending().is_none());
    }

    #[test]
    fn case_updr_54_no_home_and_no_cache_variable_means_updates_are_off_with_a_reason() {
        let dir = tempfile::tempdir().unwrap();
        let kind_file = dir.path().join("install-kind");
        fs::write(&kind_file, "deb\n").unwrap();
        let exe = dir.path().join("colima-desk");
        fs::write(&exe, "x").unwrap();
        let install = SystemInstall {
            kind_file,
            binary: exe.clone(),
            current_exe: Some(exe),
            cache_dir: None,
        };
        let source = SignedFeedSource::new(FeedLocation::Dir(dir.path().into()), None, "0.3.1");
        let failure = SystemPackageBackend::detect(source, None, "0.3.1", &install)
            .err()
            .expect("no folder, no updates");
        assert!(matches!(failure, BackendFailure::NoSafeFolder(_)));
        // and it is never /tmp
        let real = SystemInstall::real();
        if let Some(cache) = real.cache_dir {
            assert!(!cache.starts_with("/tmp"), "{}", cache.display());
        }
    }

    #[test]
    fn case_updr_37_which_copy_is_a_system_package() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("colima-desk");
        fs::write(&exe, "").unwrap();
        let other = dir.path().join("target-colima-desk");
        fs::write(&other, "").unwrap();
        let kind_file = dir.path().join("install-kind");
        let install = |current: Option<&Path>| SystemInstall {
            kind_file: kind_file.clone(),
            binary: exe.clone(),
            current_exe: current.map(Path::to_path_buf),
            cache_dir: Some(dir.path().join("cache")),
        };
        // no file: not a package copy
        assert_eq!(install(Some(&exe)).kind(), None);
        fs::write(&kind_file, "deb\n").unwrap();
        assert_eq!(install(Some(&exe)).kind(), Some(PackageKind::Deb));
        fs::write(&kind_file, "rpm").unwrap();
        assert_eq!(install(Some(&exe)).kind(), Some(PackageKind::Rpm));
        // a program run from somewhere else (cargo run) on a computer that has the package is not a package copy
        assert_eq!(install(Some(&other)).kind(), None);
        assert_eq!(install(None).kind(), None);
        // junk in the file
        fs::write(&kind_file, "appimage").unwrap();
        assert_eq!(install(Some(&exe)).kind(), None);
        // the installer commands
        let (program, args) = PackageKind::Deb.install_command(Path::new("/x/a.deb"));
        assert_eq!(program, "apt-get");
        assert_eq!(args, vec!["install", "-y", "/x/a.deb"]);
        let (program, args) = PackageKind::Rpm.install_command(Path::new("/x/a.rpm"));
        assert_eq!(program, "dnf");
        assert_eq!(args, vec!["install", "-y", "/x/a.rpm"]);
        // detect refuses a copy that is not a package install
        let source = SignedFeedSource::new(FeedLocation::Dir(dir.path().into()), None, "0.3.1");
        assert!(matches!(
            SystemPackageBackend::detect(source, None, "0.3.1", &install(Some(&other))),
            Err(BackendFailure::NotInstalled(_))
        ));
    }
}
