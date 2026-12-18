//! Spike S6 on this computer: an installed 0.3.0-a finds 0.3.0-b in a local feed, downloads it, checks it, and hands it to the applier.
//!
//! Real: the `velopack` crate (feed, download, checksum, package reading, the apply arguments), the signed feed, the http transfer on
//! 127.0.0.1. Stand-in: the applier. Velopack's own `Update` binary (`UpdateMac` in a `.app`, `UpdateNix` in an AppImage) comes out of
//! `vpk pack`; none was available here, so a shell script that does what `Update apply` does (unzip `lib/app`, swap it in) takes its
//! place and the test prints that. Everything is in a temp folder; nothing touches Docker, Kubernetes, Colima or the home folder.

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD, Engine};
use desk_update::feed::sign_feed;
use desk_update::{
    BackendFactory, Channel, FeedKey, FeedLocation, SignedFeedSource, UpdateBackend, UpdateState,
    Updater, UpdaterConfig, VelopackBackend,
};
use sha2::{Digest, Sha256};
use velopack::locator::VelopackLocatorConfig;
use zip::write::SimpleFileOptions;

const SEED: [u8; 32] = [42; 32];
const STAND_IN: &str = r#"#!/bin/sh
# Stand-in for Velopack's Update binary: `apply --package P --root R ...` unzips lib/app and swaps it in for R.
set -e
[ "$1" = apply ] || exit 2
shift
while [ $# -gt 0 ]; do
  case "$1" in
    --package) PKG="$2"; shift 2 ;;
    --root) ROOT="$2"; shift 2 ;;
    --waitPid|--packageDir) shift 2 ;;
    *) shift ;;
  esac
done
echo "$@" > /dev/null
X="$ROOT.x.$$"
mkdir -p "$X"
unzip -q "$PKG" -d "$X"
mv "$ROOT" "$ROOT.old.$$"
mv "$X/lib/app" "$ROOT"
rm -rf "$ROOT.old.$$" "$X"
"#;

fn nuspec(version: &str, channel: &str, notes: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<package xmlns=\"http://schemas.microsoft.com/packaging/2010/07/nuspec.xsd\"><metadata>\
         <id>ColimaDesk</id><title>Colima Desk</title><version>{version}</version><authors>Manly Beach Labs</authors>\
         <channel>{channel}</channel><releaseNotes>{notes}</releaseNotes></metadata></package>"
    )
}

/// A package the way `vpk pack` lays it out for a Mac app: the nuspec at the root, the app under `lib/app`.
fn pack(feed: &Path, version: &str, channel: &str) -> (String, u64, String) {
    let name = format!("ColimaDesk-{version}-full.nupkg");
    let path = feed.join(&name);
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    let plain = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let exec = plain.unix_permissions(0o755);
    let spec = nuspec(version, channel, &format!("Notes for {version}"));
    zip.start_file("ColimaDesk.nuspec", plain).unwrap();
    zip.write_all(spec.as_bytes()).unwrap();
    zip.start_file("lib/app/Contents/MacOS/sq.version", plain)
        .unwrap();
    zip.write_all(spec.as_bytes()).unwrap();
    zip.start_file("lib/app/Contents/MacOS/UpdateMac", exec)
        .unwrap();
    zip.write_all(STAND_IN.as_bytes()).unwrap();
    zip.start_file("lib/app/Contents/MacOS/ColimaDesk", exec)
        .unwrap();
    zip.write_all(format!("#!/bin/sh\necho {version}\n").as_bytes())
        .unwrap();
    zip.finish().unwrap();
    let bytes = fs::read(&path).unwrap();
    (name, bytes.len() as u64, hex(&Sha256::digest(&bytes)))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Publish `versions` in `feed` for `channel`, signed with the test key.
fn publish(feed: &Path, channel: &str, versions: &[&str]) {
    let assets: Vec<String> = versions
        .iter()
        .map(|v| {
            let (name, size, sha) = pack(feed, v, channel);
            format!(
                r#"{{"PackageId":"ColimaDesk","Version":"{v}","Type":"Full","FileName":"{name}","SHA1":"","SHA256":"{sha}","Size":{size},"NotesMarkdown":"Notes for {v}","NotesHtml":"<p>Notes for {v}</p>"}}"#
            )
        })
        .collect();
    let json = format!(r#"{{"Assets":[{}]}}"#, assets.join(","));
    let file = format!("releases.{channel}.json");
    fs::write(feed.join(&file), &json).unwrap();
    fs::write(
        feed.join(format!("{file}.sig")),
        sign_feed(&SEED, json.as_bytes()),
    )
    .unwrap();
}

/// What a finished download leaves next to the package: the signed feed it came from (updates-S33). A package that waits in the folder
/// without it is never applied.
fn pin_downloaded(feed: &Path, packages: &Path, version: &str) {
    let file = format!("releases.{}.json", Channel::Stable.velopack_name());
    desk_update::waiting::write_pin(
        packages,
        &desk_update::waiting::Pin {
            feed: fs::read_to_string(feed.join(&file)).unwrap(),
            signature: fs::read_to_string(feed.join(format!("{file}.sig"))).unwrap(),
            version: version.into(),
        },
    )
    .unwrap();
}

struct Install {
    root: PathBuf,
    config: VelopackLocatorConfig,
}

impl Install {
    fn new(base: &Path, version: &str) -> Install {
        let app = base.join("install/ColimaDesk.app");
        let macos = app.join("Contents/MacOS");
        fs::create_dir_all(&macos).unwrap();
        fs::write(
            macos.join("sq.version"),
            nuspec(version, &Channel::Stable.velopack_name(), ""),
        )
        .unwrap();
        fs::write(macos.join("UpdateMac"), STAND_IN).unwrap();
        fs::set_permissions(macos.join("UpdateMac"), fs::Permissions::from_mode(0o755)).unwrap();
        let config = VelopackLocatorConfig {
            RootAppDir: app.clone(),
            UpdateExePath: macos.join("UpdateMac"),
            PackagesDir: base.join("packages"),
            ManifestPath: macos.join("sq.version"),
            CurrentBinaryDir: macos,
            IsPortable: true,
        };
        Install { root: app, config }
    }

    fn version_on_disk(&self) -> String {
        let text = fs::read_to_string(self.root.join("Contents/MacOS/sq.version")).unwrap();
        let start = text.find("<version>").unwrap() + 9;
        text[start..text[start..].find('<').unwrap() + start].to_string()
    }
}

fn updater(install: &Install, location: FeedLocation, settings_dir: &Path) -> Updater {
    let config = install.config.clone();
    let factory: BackendFactory = Arc::new(move |location, key| {
        let source = SignedFeedSource::new(location.clone(), key.cloned(), "0.3.0-a");
        VelopackBackend::with_locator(source, config.clone())
            .map(|b| Box::new(b) as Box<dyn UpdateBackend>)
    });
    fs::create_dir_all(settings_dir).unwrap();
    fs::write(
        settings_dir.join("updates.json"),
        format!(
            r#"{{"feed_url": {}}}"#,
            serde_json::to_string(&location.display()).unwrap()
        ),
    )
    .unwrap();
    Updater::new(
        UpdaterConfig {
            settings_dir: settings_dir.to_path_buf(),
            app_version: "0.3.0-a".into(),
            is_release_copy: false,
            key: FeedKey::of_seed(&SEED),
            sparkle_seed: None,
            clock: UpdaterConfig::system_clock(),
            beta_channel: true,
        },
        factory,
    )
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < until, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A web server for a folder, on 127.0.0.1, that remembers each request's path and user agent.
struct Server {
    port: u16,
    requests: Arc<Mutex<Vec<(String, String)>>>,
    stop: Arc<AtomicBool>,
}

impl Server {
    fn start(dir: PathBuf) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (log, flag) = (requests.clone(), stop.clone());
        std::thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let (dir, log) = (dir.clone(), log.clone());
                        std::thread::spawn(move || serve(stream, &dir, &log));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        Server {
            port,
            requests,
            stop,
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn serve(mut stream: TcpStream, dir: &Path, log: &Mutex<Vec<(String, String)>>) {
    stream.set_nonblocking(false).unwrap();
    let mut buf = vec![0u8; 8192];
    let mut len = 0;
    while !buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buf[len..]) {
            Ok(0) | Err(_) => return,
            Ok(n) => len += n,
        }
    }
    let head = String::from_utf8_lossy(&buf[..len]).into_owned();
    let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
    let agent = head
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .starts_with("user-agent:")
                .then(|| l[11..].trim().to_string())
        })
        .unwrap_or_default();
    log.lock().unwrap().push((path.clone(), agent));
    let file = dir.join(path.trim_start_matches('/').split('?').next().unwrap());
    let reply = match fs::read(&file) {
        Ok(body) => [
            format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .into_bytes(),
            body,
        ]
        .concat(),
        Err(_) => {
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
        }
    };
    let _ = stream.write_all(&reply);
}

#[test]
fn case_updr_13_local_folder_update() {
    println!(
        "applier: a stand-in script for Velopack's Update binary (see the header of this file)"
    );
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(
        &feed,
        &Channel::Stable.velopack_name(),
        &["0.3.0-a", "0.3.0-b"],
    );
    let install = Install::new(base.path(), "0.3.0-a");
    let mut updater = updater(
        &install,
        FeedLocation::Dir(feed),
        &base.path().join("settings"),
    );
    assert_eq!(updater.status().current_version, "0.3.0-a");
    // check: finds b, with its notes, and (automatic downloads on) downloads it
    let status = updater.check().unwrap();
    let UpdateState::Ready(release) = &status.state else {
        panic!("{:?}", status.state)
    };
    assert_eq!(release.version, "0.3.0-b");
    assert_eq!(release.notes_markdown, "Notes for 0.3.0-b");
    assert!(base
        .path()
        .join("packages/ColimaDesk-0.3.0-b-full.nupkg")
        .exists());
    // Install Update: the applier runs, the app on disk becomes b
    assert_eq!(install.version_on_disk(), "0.3.0-a");
    updater.install_and_restart().unwrap();
    wait_for("the new version on disk", || {
        install.version_on_disk() == "0.3.0-b"
    });
    let run = fs::read_to_string(install.root.join("Contents/MacOS/ColimaDesk")).unwrap();
    assert!(run.contains("0.3.0-b"));
    // started again as b: nothing newer
    let mut again = Updater::new(
        UpdaterConfig {
            settings_dir: base.path().join("settings"),
            app_version: "0.3.0-b".into(),
            is_release_copy: false,
            key: FeedKey::of_seed(&SEED),
            sparkle_seed: None,
            clock: UpdaterConfig::system_clock(),
            beta_channel: true,
        },
        {
            let config = install.config.clone();
            let feed = base.path().join("feed");
            Arc::new(move |_, key| {
                let source =
                    SignedFeedSource::new(FeedLocation::Dir(feed.clone()), key.cloned(), "0.3.0-b");
                VelopackBackend::with_locator(source, config.clone())
                    .map(|b| Box::new(b) as Box<dyn UpdateBackend>)
            })
        },
    );
    assert_eq!(again.status().current_version, "0.3.0-b");
    assert_eq!(again.check().unwrap().state, UpdateState::UpToDate);
}

#[test]
fn case_updr_14_local_http_update() {
    println!(
        "applier: a stand-in script for Velopack's Update binary (see the header of this file)"
    );
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(&feed, &Channel::Stable.velopack_name(), &["0.3.0-b"]);
    let server = Server::start(feed.clone());
    let install = Install::new(base.path(), "0.3.0-a");
    let mut updater = updater(
        &install,
        FeedLocation::Http {
            url: format!("http://127.0.0.1:{}", server.port),
        },
        &base.path().join("settings"),
    );
    let status = updater.check().unwrap();
    assert!(
        matches!(status.state, UpdateState::Ready(_)),
        "{:?}",
        status.state
    );
    updater.install_and_restart().unwrap();
    wait_for("the new version on disk", || {
        install.version_on_disk() == "0.3.0-b"
    });
    // the requests: the signed list, its signature, the package; each with only the user agent, no query
    let requests = server.requests.lock().unwrap().clone();
    let paths: Vec<&str> = requests.iter().map(|(p, _)| p.as_str()).collect();
    let list = format!("/{}", Channel::Stable.feed_file());
    let signature = format!("{list}.sig");
    assert_eq!(
        paths,
        [
            list.as_str(),
            signature.as_str(),
            "/ColimaDesk-0.3.0-b-full.nupkg"
        ]
    );
    assert!(
        requests
            .iter()
            .all(|(_, agent)| agent.starts_with("ColimaDesk/0.3.0-a")),
        "{requests:?}"
    );
}

#[test]
fn case_updr_11_feed_signature_on_the_wire() {
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(&feed, &Channel::Stable.velopack_name(), &["0.3.0-b"]);
    let check = |feed: &Path, name: &str| {
        // a fresh install each time: a package left in the packages folder by an earlier check would be Ready already
        let install = Install::new(&base.path().join(name), "0.3.0-a");
        let mut u = updater(
            &install,
            FeedLocation::Dir(feed.to_path_buf()),
            &base.path().join(name).join("settings"),
        );
        u.check()
    };
    assert!(check(&feed, "s1").is_ok());
    // the list changed after it was signed
    let list = feed.join(Channel::Stable.feed_file());
    let text = fs::read_to_string(&list).unwrap();
    fs::write(&list, text.replace("Notes for", "Evil for")).unwrap();
    let error = check(&feed, "s2").unwrap_err();
    assert_eq!(error.message, "The update could not be verified");
    // signed with another key
    fs::write(&list, &text).unwrap();
    fs::write(
        feed.join(format!("{}.sig", Channel::Stable.feed_file())),
        sign_feed(&[1; 32], text.as_bytes()),
    )
    .unwrap();
    assert_eq!(
        check(&feed, "s3").unwrap_err().message,
        "The update could not be verified"
    );
    // no signature at all
    fs::remove_file(feed.join(format!("{}.sig", Channel::Stable.feed_file()))).unwrap();
    assert_eq!(
        check(&feed, "s4").unwrap_err().message,
        "The update could not be verified"
    );
    // no list for the channel
    fs::remove_file(&list).unwrap();
    assert_eq!(
        check(&feed, "s5").unwrap_err().message,
        "The update server has no update list for this channel"
    );
    // a list that points a package at another folder
    let evil = text.replace("ColimaDesk-0.3.0-b-full.nupkg", "../../etc/passwd.nupkg");
    fs::write(&list, &evil).unwrap();
    fs::write(
        feed.join(format!("{}.sig", Channel::Stable.feed_file())),
        sign_feed(&SEED, evil.as_bytes()),
    )
    .unwrap();
    assert_eq!(
        check(&feed, "s6").unwrap_err().message,
        "The update could not be verified"
    );
    // the signature file may carry a trailing newline
    fs::write(&list, &text).unwrap();
    fs::write(
        feed.join(format!("{}.sig", Channel::Stable.feed_file())),
        format!("{}\n", sign_feed(&SEED, text.as_bytes())),
    )
    .unwrap();
    assert!(check(&feed, "s7").is_ok());
    assert_eq!(STANDARD.decode(sign_feed(&SEED, b"x")).unwrap().len(), 64);
}

#[test]
fn case_updr_12_damaged_package() {
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(&feed, &Channel::Stable.velopack_name(), &["0.3.0-b"]);
    // one byte of the package changes after the list was written (the size stays the same)
    let package = feed.join("ColimaDesk-0.3.0-b-full.nupkg");
    let mut bytes = fs::read(&package).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    fs::write(&package, bytes).unwrap();
    let install = Install::new(base.path(), "0.3.0-a");
    let mut updater = updater(
        &install,
        FeedLocation::Dir(feed),
        &base.path().join("settings"),
    );
    let error = updater.check().unwrap_err();
    assert_eq!(error.message, "The downloaded update is damaged");
    assert!(matches!(updater.status().state, UpdateState::Failed(_)));
    let left: Vec<_> = fs::read_dir(base.path().join("packages"))
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name() != ".velopack_lock")
                .collect()
        })
        .unwrap_or_default();
    assert!(left.is_empty(), "the damaged file is deleted: {left:?}");
    assert_eq!(
        install.version_on_disk(),
        "0.3.0-a",
        "the running version stays"
    );
    assert!(updater.install_and_restart().is_err());
}

#[test]
fn case_updr_19_no_downgrade() {
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(&feed, &Channel::Stable.velopack_name(), &["0.3.0-a"]);
    let install = Install::new(base.path(), "0.3.0-b");
    let mut updater = updater(
        &install,
        FeedLocation::Dir(feed.clone()),
        &base.path().join("settings"),
    );
    assert_eq!(updater.status().channel, Channel::Stable);
    assert_eq!(updater.check().unwrap().state, UpdateState::UpToDate);
    // beta: its own file; a missing one is a plain error, not a crash
    updater.set_channel(Channel::Beta).unwrap();
    assert_eq!(
        updater.check().unwrap_err().message,
        "The update server has no update list for this channel"
    );
}

#[test]
fn case_updr_06_the_test_binary_is_not_an_installed_app() {
    let source = SignedFeedSource::new(FeedLocation::default_feed(), None, "0.3.0");
    match VelopackBackend::detect(source) {
        Err(desk_update::BackendFailure::NotInstalled(_)) => {}
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("the test binary is not an installed Velopack app"),
    }
}

// ---- fixes of round R09-f1: Cancel, needs_admin, the start-up apply rule ----

use desk_update::system_package::{
    InstallOutcome, Installer, PackageFile, PackageKind, PackageList,
};
use desk_update::{SettingsStore, SystemPackageBackend, UpdateSettings};

/// A web server whose package download stalls half way, as a network that stops sending does: the first half of the body goes out,
/// `half_sent` is set, and the rest follows only after `release` is set. Every other file is served at once.
struct StallServer {
    port: u16,
    half_sent: Arc<AtomicBool>,
    release: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl StallServer {
    fn start(dir: PathBuf, stall_suffix: &'static str) -> StallServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let half_sent = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (half, rel, flag) = (half_sent.clone(), release.clone(), stop.clone());
        std::thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let (dir, half, rel) = (dir.clone(), half.clone(), rel.clone());
                        std::thread::spawn(move || {
                            serve_stalling(stream, &dir, stall_suffix, &half, &rel)
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        StallServer {
            port,
            half_sent,
            release,
            stop,
        }
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

impl Drop for StallServer {
    fn drop(&mut self) {
        self.release.store(true, Ordering::Relaxed);
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn serve_stalling(
    mut stream: TcpStream,
    dir: &Path,
    stall_suffix: &str,
    half_sent: &AtomicBool,
    release: &AtomicBool,
) {
    stream.set_nonblocking(false).unwrap();
    let mut buf = vec![0u8; 8192];
    let mut len = 0;
    while !buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buf[len..]) {
            Ok(0) | Err(_) => return,
            Ok(n) => len += n,
        }
    }
    let head = String::from_utf8_lossy(&buf[..len]).into_owned();
    let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
    let file = dir.join(path.trim_start_matches('/').split('?').next().unwrap());
    let Ok(body) = fs::read(&file) else {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let _ = stream.write_all(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .as_bytes(),
    );
    if path.ends_with(stall_suffix) && !release.load(Ordering::Relaxed) {
        let half = body.len() / 2;
        let _ = stream.write_all(&body[..half]);
        let _ = stream.flush();
        half_sent.store(true, Ordering::Relaxed);
        let until = Instant::now() + Duration::from_secs(30);
        while !release.load(Ordering::Relaxed) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = stream.write_all(&body[half..]);
    } else {
        let _ = stream.write_all(&body);
    }
}

fn files_with_extension(dir: &Path, extension: &str) -> Vec<String> {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|name| name.ends_with(extension))
                .collect()
        })
        .unwrap_or_default()
}

/// An installer that never installs: it only says whether the person would be asked for a password.
struct AskOnly {
    admin: bool,
}

impl Installer for AskOnly {
    fn needs_admin(&self) -> bool {
        self.admin
    }
    fn install(&self, _: PackageKind, _: &Path) -> InstallOutcome {
        InstallOutcome::Installed
    }
    fn relaunch(&self) {}
}

#[test]
fn case_updr_43_cancel_stops_the_velopack_transfer_and_the_next_download_works() {
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(&feed, &Channel::Stable.velopack_name(), &["0.3.0-b"]);
    let server = StallServer::start(feed.clone(), ".nupkg");
    let install = Install::new(base.path(), "0.3.0-a");
    let mut updater = updater(
        &install,
        FeedLocation::Http { url: server.url() },
        &base.path().join("settings"),
    );
    updater.set_automatic_downloads(false).unwrap();
    let status = updater.check().unwrap();
    assert!(matches!(status.state, UpdateState::Available(_)));
    let packages = base.path().join("packages");
    let cancel = updater.cancel_flag();
    // Install Update: the transfer starts and the network stops sending half way
    let worker = std::thread::spawn(move || {
        let result = updater.download();
        (updater, result)
    });
    wait_for("half of the package", || {
        server.half_sent.load(Ordering::Relaxed)
    });
    wait_for("the partial file", || {
        !files_with_extension(&packages, ".partial").is_empty()
    });
    // Cancel: the transfer ends at once (the server is still silent), the partial file is gone, the update is offered again
    cancel.store(true, Ordering::SeqCst);
    let started = Instant::now();
    let (mut updater, result) = worker.join().unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "Cancel waited for the silent server"
    );
    assert!(
        matches!(result.unwrap().state, UpdateState::Available(_)),
        "offered again"
    );
    assert_eq!(
        files_with_extension(&packages, ".partial"),
        Vec::<String>::new()
    );
    assert_eq!(
        files_with_extension(&packages, ".nupkg"),
        Vec::<String>::new()
    );
    // the server wakes up and sends the rest: nothing arrives in the packages folder
    server.release.store(true, Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(
        files_with_extension(&packages, ".partial"),
        Vec::<String>::new()
    );
    assert_eq!(
        files_with_extension(&packages, ".nupkg"),
        Vec::<String>::new()
    );
    // the next download works
    let status = updater.download().unwrap();
    assert!(
        matches!(status.state, UpdateState::Ready(_)),
        "{:?}",
        status.state
    );
    assert_eq!(
        files_with_extension(&packages, ".nupkg"),
        ["ColimaDesk-0.3.0-b-full.nupkg"]
    );
    assert_eq!(
        files_with_extension(&packages, ".partial"),
        Vec::<String>::new()
    );
}

#[test]
fn case_updr_43_cancel_stops_a_folder_copy_and_leaves_nothing() {
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(&feed, &Channel::Stable.velopack_name(), &["0.3.0-b"]);
    let source = SignedFeedSource::new(FeedLocation::Dir(feed), None, "0.3.0-a");
    let target = base.path().join("package.partial");
    let cancel = AtomicBool::new(true);
    let error = source
        .download_named("ColimaDesk-0.3.0-b-full.nupkg", 1, &target, None, &cancel)
        .unwrap_err();
    assert!(error.to_string().contains("cancelled"), "{error}");
    assert!(!target.exists());
    cancel.store(false, Ordering::SeqCst);
    source
        .download_named("ColimaDesk-0.3.0-b-full.nupkg", 1, &target, None, &cancel)
        .unwrap();
    assert!(target.metadata().unwrap().len() > 100);
}

/// A signed package list for a .deb of 4000 bytes in `feed`; returns the list.
fn publish_deb(feed: &Path, version: &str) -> PackageList {
    let bytes: Vec<u8> = (0..4000u32).map(|i| (i % 251) as u8).collect();
    let file = format!("Colima-Desk-{version}-Ubuntu-Debian-x86_64.deb");
    fs::write(feed.join(&file), &bytes).unwrap();
    let list = PackageList {
        version: version.into(),
        notes: "Notes".into(),
        deb: Some(PackageFile {
            file,
            size: bytes.len() as u64,
            sha256: hex(&Sha256::digest(&bytes)),
        }),
        rpm: None,
    };
    let json = serde_json::to_vec_pretty(&list).unwrap();
    fs::write(feed.join("linux-packages.stable.json"), &json).unwrap();
    fs::write(
        feed.join("linux-packages.stable.json.sig"),
        sign_feed(&SEED, &json),
    )
    .unwrap();
    list
}

#[test]
fn case_updr_44_cancel_stops_the_deb_download_and_the_next_one_works() {
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish_deb(&feed, "0.3.2");
    let server = StallServer::start(feed.clone(), ".deb");
    let cache = base.path().join("cache");
    let key = FeedKey::of_seed(&SEED);
    let source = SignedFeedSource::new(
        FeedLocation::Http { url: server.url() },
        Some(key.clone()),
        "0.3.1",
    );
    let backend = Arc::new(SystemPackageBackend::new(
        source,
        Some(key),
        PackageKind::Deb,
        "0.3.1",
        cache.clone(),
        Arc::new(AskOnly { admin: true }),
    ));
    let release = backend.check(Channel::Stable).unwrap().unwrap();
    let cancel: desk_update::CancelFlag = Arc::new(AtomicBool::new(false));
    let worker = {
        let (backend, release, cancel) = (backend.clone(), release.clone(), cancel.clone());
        std::thread::spawn(move || backend.download(&release, &|_| {}, &cancel))
    };
    wait_for("half of the package", || {
        server.half_sent.load(Ordering::Relaxed)
    });
    wait_for("the partial file", || {
        !files_with_extension(&cache, ".partial").is_empty()
    });
    cancel.store(true, Ordering::SeqCst);
    let started = Instant::now();
    let result = worker.join().unwrap();
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(result, Err(desk_update::BackendFailure::Cancelled));
    assert_eq!(
        files_with_extension(&cache, ".partial"),
        Vec::<String>::new()
    );
    assert_eq!(files_with_extension(&cache, ".deb"), Vec::<String>::new());
    // the server's rest does not come back as a file; the next download is whole and checked
    server.release.store(true, Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(
        files_with_extension(&cache, ".partial"),
        Vec::<String>::new()
    );
    cancel.store(false, Ordering::SeqCst);
    backend.download(&release, &|_| {}, &cancel).unwrap();
    assert_eq!(
        files_with_extension(&cache, ".deb"),
        ["Colima-Desk-0.3.2-Ubuntu-Debian-x86_64.deb"]
    );
    assert_eq!(backend.pending().unwrap().version, "0.3.2");
}

#[test]
fn case_updr_45_a_deb_or_rpm_copy_that_is_not_root_needs_the_admin_password() {
    let status_of = |admin: bool| {
        let base = tempfile::tempdir().unwrap();
        let feed = base.path().join("feed");
        fs::create_dir_all(&feed).unwrap();
        publish_deb(&feed, "0.3.2");
        let cache = base.path().join("cache");
        let settings = base.path().join("settings");
        fs::create_dir_all(&settings).unwrap();
        let feed_text = FeedLocation::Dir(feed).display();
        fs::write(
            settings.join("updates.json"),
            format!(
                r#"{{"feed_url": {}}}"#,
                serde_json::to_string(&feed_text).unwrap()
            ),
        )
        .unwrap();
        let factory: BackendFactory = Arc::new(move |location, key| {
            let source = SignedFeedSource::new(location.clone(), key.cloned(), "0.3.1");
            Ok(Box::new(SystemPackageBackend::new(
                source,
                key.cloned(),
                PackageKind::Deb,
                "0.3.1",
                cache.clone(),
                Arc::new(AskOnly { admin }),
            )) as Box<dyn UpdateBackend>)
        });
        let mut updater = Updater::new(
            UpdaterConfig {
                settings_dir: settings,
                app_version: "0.3.1".into(),
                is_release_copy: false,
                key: FeedKey::of_seed(&SEED),
                sparkle_seed: None,
                clock: UpdaterConfig::system_clock(),
                beta_channel: true,
            },
            factory,
        );
        let before = updater.status().needs_admin;
        let after = updater.check().unwrap();
        assert!(matches!(after.state, UpdateState::Ready(_)));
        (before, after.needs_admin)
    };
    // the window shows "Your system will ask for your password to install it." from this flag
    assert_eq!(status_of(true), (true, true));
    // running as root, the command runs directly: no password
    assert_eq!(status_of(false), (false, false));
    // a Velopack copy (the AppImage, the Mac app) never asks for one
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(&feed, &Channel::Stable.velopack_name(), &["0.3.0-b"]);
    let install = Install::new(base.path(), "0.3.0-a");
    let mut u = updater(
        &install,
        FeedLocation::Dir(feed),
        &base.path().join("settings"),
    );
    assert!(!u.check().unwrap().needs_admin);
}

// ---- the start-up apply rule (updates-S32) ----
//
// `VelopackApp::run` applies a waiting package at the next start and exits the process, so the proof runs the start hook in a child
// process: this test binary again, told by the variable below which folder and which rule to use.

const CHILD_ENV: &str = "DESK_START_HOOK_CHILD";

/// What the child does: the start hook over the install in `base`, with `rule` ("plain": Velopack's own default; "app": the app's
/// hook reading updates.json); when the hook returns the process says STARTED, as the app would go on to open its window.
#[test]
fn case_updr_46_child_the_start_hook() {
    let Ok(spec) = std::env::var(CHILD_ENV) else {
        return;
    };
    let (rule, base) = spec.split_once(':').unwrap();
    let base = PathBuf::from(base);
    let install = Install::new(&base, "0.3.0-a");
    let app = velopack::VelopackApp::build().set_args(vec![]);
    match rule {
        "plain" => app.set_locator(install.config.clone()).run(),
        _ => desk_update::start_hook_with(
            Some(&base.join("settings")),
            app,
            install.config.clone(),
            &desk_update::Trust::Keys(vec![FeedKey::of_seed(&SEED)]),
        ),
    }
    println!("STARTED");
}

#[test]
fn case_updr_46_a_waiting_update_is_applied_at_the_start_only_when_downloads_are_automatic() {
    let exe = std::env::current_exe().unwrap();
    let run = |rule: &str, automatic: bool| -> (bool, String) {
        let base = tempfile::tempdir().unwrap();
        let feed = base.path().join("feed");
        fs::create_dir_all(&feed).unwrap();
        publish(&feed, &Channel::Stable.velopack_name(), &["0.3.0-b"]);
        // a downloaded update waits in the packages folder, as it does after Remind Me Later or Later
        fs::create_dir_all(base.path().join("packages")).unwrap();
        fs::copy(
            feed.join("ColimaDesk-0.3.0-b-full.nupkg"),
            base.path().join("packages/ColimaDesk-0.3.0-b-full.nupkg"),
        )
        .unwrap();
        pin_downloaded(&feed, &base.path().join("packages"), "0.3.0-b");
        SettingsStore::in_dir(&base.path().join("settings"))
            .save(&UpdateSettings {
                automatic_downloads: automatic,
                ..Default::default()
            })
            .unwrap();
        let output = std::process::Command::new(&exe)
            .args([
                "--exact",
                "case_updr_46_child_the_start_hook",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD_ENV, format!("{rule}:{}", base.path().display()))
            .output()
            .unwrap();
        let started = String::from_utf8_lossy(&output.stdout).contains("STARTED");
        // the stand-in applier runs on its own once it was started
        std::thread::sleep(Duration::from_millis(700));
        let text = fs::read_to_string(
            base.path()
                .join("install/ColimaDesk.app/Contents/MacOS/sq.version"),
        )
        .unwrap();
        let version = if text.contains("<version>0.3.0-b</version>") {
            "0.3.0-b"
        } else {
            "0.3.0-a"
        };
        (started, version.to_string())
    };
    // the control: Velopack's own default installs it silently and the process ends before the app starts
    assert_eq!(run("plain", false), (false, "0.3.0-b".to_string()));
    // the app's rule: switch off, nothing is installed and the app starts (the update shows as Ready to Install)
    assert_eq!(run("app", false), (true, "0.3.0-a".to_string()));
    // switch on ("Installed when Colima Desk quits"): the waiting update is applied at the start
    assert_eq!(run("app", true), (false, "0.3.0-b".to_string()));
}

// ---- fixes of round R09-f2: the packages folder and the check before a package is applied (updates-S33), a newer release replaces a
// ready one, the feed of one run, no beta feed (updates-S10, S11) ----

use desk_update::PackagesGuard;
use std::os::unix::fs::symlink;

/// Like [`updater`], with the packages folder checked by `guard`, and `settings` as the text of updates.json (the feed address is added).
fn updater_with(
    install: &Install,
    feed: Option<&Path>,
    settings_dir: &Path,
    guard: PackagesGuard,
    stored: serde_json::Value,
    beta_channel: bool,
) -> Updater {
    let config = install.config.clone();
    let factory: BackendFactory = Arc::new(move |location, key| {
        let source = SignedFeedSource::new(location.clone(), key.cloned(), "0.3.0-a");
        VelopackBackend::with_guarded_locator(source, config.clone(), guard)
            .map(|b| Box::new(b) as Box<dyn UpdateBackend>)
    });
    fs::create_dir_all(settings_dir).unwrap();
    let mut stored = stored;
    if let Some(feed) = feed {
        stored["feed_url"] = serde_json::Value::String(FeedLocation::Dir(feed.into()).display());
    }
    fs::write(settings_dir.join("updates.json"), stored.to_string()).unwrap();
    Updater::new(
        UpdaterConfig {
            settings_dir: settings_dir.to_path_buf(),
            app_version: "0.3.0-a".into(),
            is_release_copy: false,
            key: FeedKey::of_seed(&SEED),
            sparkle_seed: None,
            clock: UpdaterConfig::system_clock(),
            beta_channel,
        },
        factory,
    )
}

fn packages_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".nupkg") || n.ends_with(".partial"))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// A package nobody vouched for: a real, readable package of a newer version that is in no signed feed.
fn plant_unsigned(packages: &Path, version: &str) -> PathBuf {
    let scratch = tempfile::tempdir().unwrap();
    let (name, _, _) = pack(scratch.path(), version, &Channel::Stable.velopack_name());
    fs::create_dir_all(packages).unwrap();
    let target = packages.join(&name);
    fs::copy(scratch.path().join(&name), &target).unwrap();
    target
}

#[test]
fn case_updr_51_a_package_planted_in_the_folder_is_never_applied_by_install() {
    let base = tempfile::tempdir().unwrap();
    let install = Install::new(base.path(), "0.3.0-a");
    let packages = base.path().join("packages");
    let planted = plant_unsigned(&packages, "0.3.0-z");
    // no feed has a newer version; the folder holds a newer, unsigned package
    let mut updater = updater(
        &install,
        FeedLocation::Dir({
            let feed = base.path().join("feed");
            fs::create_dir_all(&feed).unwrap();
            publish(&feed, &Channel::Stable.velopack_name(), &["0.3.0-a"]);
            feed
        }),
        &base.path().join("settings"),
    );
    // it is not a waiting update: the state is not Ready, and the file is gone
    assert!(!matches!(updater.status().state, UpdateState::Ready(_)));
    assert!(!planted.exists(), "the unvouched package was deleted");
    // pressing Install does nothing: there is no ready update
    assert!(updater.install_and_restart().is_err());
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(install.version_on_disk(), "0.3.0-a");
}

#[test]
fn case_updr_51_a_package_swapped_after_the_download_is_never_applied_by_install() {
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(
        &feed,
        &Channel::Stable.velopack_name(),
        &["0.3.0-a", "0.3.0-b"],
    );
    let install = Install::new(base.path(), "0.3.0-a");
    let mut updater = updater(
        &install,
        FeedLocation::Dir(feed),
        &base.path().join("settings"),
    );
    let UpdateState::Ready(release) = updater.check().unwrap().state else {
        panic!("downloaded")
    };
    assert_eq!(release.version, "0.3.0-b");
    let package = base.path().join("packages/ColimaDesk-0.3.0-b-full.nupkg");
    // the one hash check is long past: another file takes its place (same name; this one is a newer version, unsigned)
    let evil = plant_unsigned(&base.path().join("evil"), "0.3.0-z");
    fs::copy(&evil, &package).unwrap();
    let error = updater.install_and_restart().unwrap_err();
    assert_eq!(error.message, "The downloaded update is damaged");
    assert!(!package.exists(), "the swapped package was deleted");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(install.version_on_disk(), "0.3.0-a", "nothing was applied");
}

#[test]
fn case_updr_51_a_package_changed_by_one_byte_is_not_ready_at_the_next_start() {
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(
        &feed,
        &Channel::Stable.velopack_name(),
        &["0.3.0-a", "0.3.0-b"],
    );
    let install = Install::new(base.path(), "0.3.0-a");
    let mut first = updater(
        &install,
        FeedLocation::Dir(feed.clone()),
        &base.path().join("settings"),
    );
    assert!(matches!(
        first.check().unwrap().state,
        UpdateState::Ready(_)
    ));
    let package = base.path().join("packages/ColimaDesk-0.3.0-b-full.nupkg");
    let mut bytes = fs::read(&package).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    fs::write(&package, bytes).unwrap();
    let again = updater(
        &install,
        FeedLocation::Dir(feed),
        &base.path().join("settings"),
    );
    assert!(!matches!(again.status().state, UpdateState::Ready(_)));
    assert!(packages_in(&base.path().join("packages")).is_empty());
}

/// The start hook, in a child process (it applies a waiting package and ends the process): `plant` runs after the downloaded state
/// is set up, to tamper with the folder. Returns (the app started, the version on disk afterwards).
fn start_hook_after(plant: &dyn Fn(&Path)) -> (bool, String) {
    let exe = std::env::current_exe().unwrap();
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(&feed, &Channel::Stable.velopack_name(), &["0.3.0-b"]);
    let packages = base.path().join("packages");
    fs::create_dir_all(&packages).unwrap();
    fs::copy(
        feed.join("ColimaDesk-0.3.0-b-full.nupkg"),
        packages.join("ColimaDesk-0.3.0-b-full.nupkg"),
    )
    .unwrap();
    pin_downloaded(&feed, &packages, "0.3.0-b");
    plant(&packages);
    SettingsStore::in_dir(&base.path().join("settings"))
        .save(&UpdateSettings {
            automatic_downloads: true,
            ..Default::default()
        })
        .unwrap();
    let output = std::process::Command::new(&exe)
        .args([
            "--exact",
            "case_updr_46_child_the_start_hook",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_ENV, format!("app:{}", base.path().display()))
        .output()
        .unwrap();
    let started = String::from_utf8_lossy(&output.stdout).contains("STARTED");
    std::thread::sleep(Duration::from_millis(700));
    let text = fs::read_to_string(
        base.path()
            .join("install/ColimaDesk.app/Contents/MacOS/sq.version"),
    )
    .unwrap();
    let version = if text.contains("<version>0.3.0-b</version>") {
        "0.3.0-b"
    } else if text.contains("<version>0.3.0-z</version>") {
        "0.3.0-z"
    } else {
        "0.3.0-a"
    };
    (started, version.to_string())
}

#[test]
fn case_updr_51_the_start_hook_applies_only_the_package_the_signed_entry_names() {
    // the control: the downloaded, pinned package is applied
    assert_eq!(start_hook_after(&|_| {}), (false, "0.3.0-b".to_string()));
    // a newer package that no feed names lies beside it: the named one is applied, never the "latest file in the folder"
    assert_eq!(
        start_hook_after(&|packages| {
            plant_unsigned(packages, "0.3.0-z");
        }),
        (false, "0.3.0-b".to_string())
    );
    // the named package was swapped for an unsigned newer one: nothing is applied and the app starts as it was
    assert_eq!(
        start_hook_after(&|packages| {
            let evil = plant_unsigned(&packages.join("evil"), "0.3.0-z");
            fs::copy(&evil, packages.join("ColimaDesk-0.3.0-b-full.nupkg")).unwrap();
        }),
        (true, "0.3.0-a".to_string())
    );
    // the pin is gone (an unsigned package dropped into the folder by someone else): nothing is applied
    assert_eq!(
        start_hook_after(&|packages| {
            fs::remove_file(packages.join(desk_update::waiting::PIN_FILE)).unwrap();
        }),
        (true, "0.3.0-a".to_string())
    );
}

#[test]
fn case_updr_52_a_folder_open_to_others_or_owned_by_another_user_is_never_used() {
    use std::os::unix::fs::PermissionsExt;
    let me = desk_update::private_dir::current_uid();
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(
        &feed,
        &Channel::Stable.velopack_name(),
        &["0.3.0-a", "0.3.0-b"],
    );
    let install = Install::new(base.path(), "0.3.0-a");
    let packages = base.path().join("packages");
    let make = |mode: u32| {
        let _ = fs::remove_dir_all(&packages);
        fs::create_dir_all(&packages).unwrap();
        fs::set_permissions(&packages, fs::Permissions::from_mode(mode)).unwrap();
    };
    let try_it = |guard: PackagesGuard| {
        let mut updater = updater_with(
            &install,
            Some(&feed),
            &base.path().join("settings"),
            guard,
            serde_json::json!({}),
            true,
        );
        updater.check().map(|s| s.state)
    };
    // our own 0700 folder: it works
    make(0o700);
    assert!(matches!(
        try_it(PackagesGuard::Private(me)),
        Ok(UpdateState::Ready(_))
    ));
    // open to everybody (a folder another user made first and left at 0777): updates are off, nothing is downloaded into it
    make(0o777);
    assert!(try_it(PackagesGuard::Private(me)).is_err());
    assert!(packages_in(&packages).is_empty());
    // open to the group
    make(0o770);
    assert!(try_it(PackagesGuard::Private(me)).is_err());
    assert!(packages_in(&packages).is_empty());
    // owned by somebody else (the folder is ours, the check says it should belong to another uid)
    make(0o700);
    assert!(try_it(PackagesGuard::Private(me + 1)).is_err());
    assert!(packages_in(&packages).is_empty());
    // a link in place of the folder
    let _ = fs::remove_dir_all(&packages);
    let real = base.path().join("real");
    fs::create_dir_all(&real).unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o700)).unwrap();
    symlink(&real, &packages).unwrap();
    assert!(try_it(PackagesGuard::Private(me)).is_err());
    assert!(
        packages_in(&real).is_empty(),
        "nothing was written behind the link"
    );
    // and a waiting package in an open folder is not ready
    fs::remove_file(&packages).unwrap();
    make(0o700);
    assert!(matches!(
        try_it(PackagesGuard::Private(me)),
        Ok(UpdateState::Ready(_))
    ));
    fs::set_permissions(&packages, fs::Permissions::from_mode(0o777)).unwrap();
    let again = updater_with(
        &install,
        Some(&feed),
        &base.path().join("settings"),
        PackagesGuard::Private(me),
        serde_json::json!({}),
        true,
    );
    assert!(!matches!(again.status().state, UpdateState::Ready(_)));
}

#[test]
fn case_updr_52_a_link_planted_at_the_partial_file_is_not_written_through() {
    use std::os::unix::fs::PermissionsExt;
    let me = desk_update::private_dir::current_uid();
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(
        &feed,
        &Channel::Stable.velopack_name(),
        &["0.3.0-a", "0.3.0-b"],
    );
    let install = Install::new(base.path(), "0.3.0-a");
    let packages = base.path().join("packages");
    fs::create_dir_all(&packages).unwrap();
    fs::set_permissions(&packages, fs::Permissions::from_mode(0o700)).unwrap();
    let victim = base.path().join("victim");
    fs::write(&victim, b"precious").unwrap();
    // Velopack downloads to <package>.partial; a link is waiting at that name (and at the package's own)
    symlink(&victim, packages.join("ColimaDesk-0.3.0-b-full.partial")).unwrap();
    symlink(&victim, packages.join("ColimaDesk-0.3.0-b-full.nupkg")).unwrap();
    let mut updater = updater_with(
        &install,
        Some(&feed),
        &base.path().join("settings"),
        PackagesGuard::Private(me),
        serde_json::json!({}),
        true,
    );
    assert!(matches!(
        updater.check().unwrap().state,
        UpdateState::Ready(_)
    ));
    assert_eq!(fs::read(&victim).unwrap(), b"precious");
    assert!(
        !fs::symlink_metadata(packages.join("ColimaDesk-0.3.0-b-full.nupkg"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    // the transfer itself never follows a link either, whatever the caller did before it
    let source = SignedFeedSource::new(FeedLocation::Dir(feed.clone()), None, "0.3.0-a");
    let target = packages.join("by-hand.partial");
    symlink(&victim, &target).unwrap();
    source
        .download_named(
            "ColimaDesk-0.3.0-b-full.nupkg",
            1,
            &target,
            None,
            &AtomicBool::new(false),
        )
        .unwrap();
    assert_eq!(fs::read(&victim).unwrap(), b"precious");
}

#[test]
fn case_updr_53_a_newer_release_replaces_the_one_that_is_ready() {
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(
        &feed,
        &Channel::Stable.velopack_name(),
        &["0.3.0-a", "0.3.0-b"],
    );
    let install = Install::new(base.path(), "0.3.0-a");
    let packages = base.path().join("packages");
    let mut updater = updater(
        &install,
        FeedLocation::Dir(feed.clone()),
        &base.path().join("settings"),
    );
    let UpdateState::Ready(first) = updater.check().unwrap().state else {
        panic!("b is ready")
    };
    assert_eq!(first.version, "0.3.0-b");
    // the same release again: still ready, still the same package
    assert!(matches!(
        updater.check().unwrap().state,
        UpdateState::Ready(ref r) if r.version == "0.3.0-b"
    ));
    // 0.3.0-c is published while b waits: a check offers c, and b is dropped
    publish(
        &feed,
        &Channel::Stable.velopack_name(),
        &["0.3.0-a", "0.3.0-b", "0.3.0-c"],
    );
    let status = updater.check().unwrap();
    assert!(
        matches!(status.state, UpdateState::Ready(ref r) if r.version == "0.3.0-c"),
        "{:?}",
        status.state
    );
    assert_eq!(
        packages_in(&packages),
        vec!["ColimaDesk-0.3.0-c-full.nupkg".to_string()],
        "the old package is dropped"
    );
    // Install applies c, not b
    updater.install_and_restart().unwrap();
    wait_for("c on disk", || install.version_on_disk() == "0.3.0-c");
}

#[test]
fn case_updr_53_with_downloads_off_the_newer_release_is_found_and_the_old_package_is_dropped() {
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(
        &feed,
        &Channel::Stable.velopack_name(),
        &["0.3.0-a", "0.3.0-b"],
    );
    let install = Install::new(base.path(), "0.3.0-a");
    let packages = base.path().join("packages");
    let mut updater = updater_with(
        &install,
        Some(&feed),
        &base.path().join("settings"),
        PackagesGuard::Unchecked,
        serde_json::json!({}),
        true,
    );
    assert!(matches!(
        updater.check().unwrap().state,
        UpdateState::Ready(_)
    ));
    updater.set_automatic_downloads(false).unwrap();
    publish(
        &feed,
        &Channel::Stable.velopack_name(),
        &["0.3.0-a", "0.3.0-b", "0.3.0-c"],
    );
    let status = updater.check().unwrap();
    assert!(
        matches!(status.state, UpdateState::Available(ref r) if r.version == "0.3.0-c"),
        "{:?}",
        status.state
    );
    assert!(packages_in(&packages).is_empty());
    // a feed that cannot be read while an update is ready leaves it ready
    let mut again = updater_with(
        &install,
        Some(&feed),
        &base.path().join("settings"),
        PackagesGuard::Unchecked,
        serde_json::json!({"automatic_downloads": true}),
        true,
    );
    assert!(matches!(
        again.check().unwrap().state,
        UpdateState::Ready(_)
    ));
    fs::remove_file(feed.join(format!("releases.{}.json", Channel::Stable.velopack_name())))
        .unwrap();
    assert!(matches!(
        again.check().unwrap().state,
        UpdateState::Ready(_)
    ));
}

#[test]
fn case_updr_55_the_feed_of_this_run_is_never_written_to_updates_json() {
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(
        &feed,
        &Channel::Stable.velopack_name(),
        &["0.3.0-a", "0.3.0-b"],
    );
    let install = Install::new(base.path(), "0.3.0-a");
    let settings = base.path().join("settings");
    // updates.json names no feed (the default one); this run is told another
    let mut updater = updater_with(
        &install,
        None,
        &settings,
        PackagesGuard::Unchecked,
        serde_json::json!({"automatic_downloads": false}),
        true,
    );
    let before = fs::read(settings.join("updates.json")).unwrap();
    updater
        .set_run_feed(&FeedLocation::Dir(feed.clone()).display())
        .unwrap();
    assert_eq!(
        updater.status().feed_url,
        FeedLocation::Dir(feed.clone()).display()
    );
    let status = updater.check().unwrap();
    assert!(
        matches!(status.state, UpdateState::Available(_)),
        "{:?}",
        status.state
    );
    // the check saved its time, but the feed is not in the file; a restart of the app is back on the saved feed
    let saved = SettingsStore::in_dir(&settings).load();
    assert_eq!(saved.feed_url, None, "the run's feed was not saved");
    assert!(saved.last_checked.is_some());
    let _ = before;
    let next_run = updater_with(
        &install,
        None,
        &settings,
        PackagesGuard::Unchecked,
        serde_json::to_value(&saved).unwrap(),
        true,
    );
    assert_eq!(next_run.status().feed_url, "");
    // a bad address changes nothing
    assert!(updater.set_run_feed("http://example.org/feed").is_err());
    assert_eq!(
        updater.status().feed_url,
        FeedLocation::Dir(feed.clone()).display()
    );
    // an address the person types in Settings is theirs: it is saved, and it replaces the run's feed
    let other = base.path().join("other");
    fs::create_dir_all(&other).unwrap();
    updater
        .set_feed_address(&FeedLocation::Dir(other.clone()).display())
        .unwrap();
    assert_eq!(
        SettingsStore::in_dir(&settings).load().feed_url,
        Some(FeedLocation::Dir(other.clone()).display())
    );
    assert_eq!(
        updater.status().feed_url,
        FeedLocation::Dir(other).display()
    );
}

#[test]
fn case_updr_56_a_stored_beta_channel_is_read_as_stable_while_there_is_no_beta_feed() {
    let base = tempfile::tempdir().unwrap();
    let feed = base.path().join("feed");
    fs::create_dir_all(&feed).unwrap();
    publish(
        &feed,
        &Channel::Stable.velopack_name(),
        &["0.3.0-a", "0.3.0-b"],
    );
    publish(
        &feed,
        &Channel::Beta.velopack_name(),
        &["0.3.0-a", "0.3.0-y"],
    );
    let install = Install::new(base.path(), "0.3.0-a");
    let stored = serde_json::json!({"channel": "beta", "automatic_downloads": false});
    let mut stable = updater_with(
        &install,
        Some(&feed),
        &base.path().join("s1"),
        PackagesGuard::Unchecked,
        stored.clone(),
        false,
    );
    assert_eq!(stable.status().channel, Channel::Stable);
    let UpdateState::Available(release) = stable.check().unwrap().state else {
        panic!("found")
    };
    assert_eq!(release.version, "0.3.0-b", "the stable feed was read");
    // the code path stays: with a beta feed on offer the stored channel is the beta one
    let mut beta = updater_with(
        &install,
        Some(&feed),
        &base.path().join("s2"),
        PackagesGuard::Unchecked,
        stored,
        true,
    );
    assert_eq!(beta.status().channel, Channel::Beta);
    let UpdateState::Available(release) = beta.check().unwrap().state else {
        panic!("found")
    };
    assert_eq!(release.version, "0.3.0-y");
}
