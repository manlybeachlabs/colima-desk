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
