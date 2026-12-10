//! Cases CASE-RESFAKE-* of `docs/test-cases-engine-resources.md`: the Stats, Archive, Images, Volumes and Networks clients against the
//! Swift package's `fake-dockerd` (fake data only; the owner's Docker is never touched), in the busy-20 and error scenarios.
//!
//! The binary is `FAKE_DOCKERD`, else `<repo>/.build/debug/fake-dockerd` (`swift build --product fake-dockerd`). When it is not built the
//! tests say so and pass without checking; set `DESK_REQUIRE_FAKE_DOCKERD=1` (the gate does) to make that a failure.

mod common;

use async_trait::async_trait;
use common::*;
use desk_core::docker::archive::DockerArchive;
use desk_core::docker::containers::*;
use desk_core::docker::http::DockerEngine;
use desk_core::docker::images::*;
use desk_core::docker::networks::DockerNetworks;
use desk_core::docker::stats::DockerStats;
use desk_core::docker::transport::{with_timeout, UnixTransport};
use desk_core::docker::volumes::DockerVolumes;
use desk_model::clients::*;
use desk_model::*;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

struct Fake {
    child: Child,
    path: PathBuf,
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.path);
    }
}

fn binary() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("FAKE_DOCKERD") {
        return Some(PathBuf::from(path));
    }
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.build/debug/fake-dockerd");
    path.exists().then_some(path)
}

fn start(scenario: &str) -> Option<Fake> {
    let Some(binary) = binary() else {
        assert!(
            std::env::var("DESK_REQUIRE_FAKE_DOCKERD").is_err(),
            "fake-dockerd is not built (swift build --product fake-dockerd)"
        );
        eprintln!("SKIPPED: fake-dockerd is not built (swift build --product fake-dockerd)");
        return None;
    };
    let path = socket_path("fakeres");
    let _ = std::fs::remove_file(&path);
    let child = Command::new(binary)
        .args(["--socket", path.to_str().unwrap(), "--scenario", scenario])
        .env("FAKE_DOCKER_TICK", "0.1")
        .env("HOME", std::env::temp_dir())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start fake-dockerd");
    let fake = Fake { child, path };
    eventually("fake-dockerd listens", || {
        std::os::unix::net::UnixStream::connect(&fake.path).is_ok()
    });
    Some(fake)
}

fn target() -> TargetId {
    TargetId::new("docker/fake")
}

fn engines(fake: &Fake) -> StaticEngines {
    let engine = Arc::new(DockerEngine::new(Arc::new(UnixTransport::new(&fake.path))));
    StaticEngines::new().with(target(), engine)
}

/// The Docker Hub of the tests: a canned catalogue, never the real one.
struct CannedHub;

#[async_trait]
impl HubClient for CannedHub {
    async fn get(&self, url: &str) -> DeskResult<HubResponse> {
        let body = if url.contains("/search/") {
            r#"{"results":[{"repo_name":"nginx","short_description":"Official build of Nginx","star_count":21000,"is_official":true}]}"#
        } else {
            r#"{"results":[{"name":"1.27","last_updated":"2026-12-01T10:00:00Z","images":[{"os":"linux","architecture":"arm64"}]}]}"#
        };
        Ok(HubResponse {
            status: 200,
            body: body.as_bytes().to_vec(),
        })
    }
}

struct Clients {
    containers: DockerContainers,
    stats: DockerStats,
    archive: DockerArchive,
    images: DockerImages,
    volumes: DockerVolumes,
    networks: DockerNetworks,
}

fn clients(fake: &Fake) -> Clients {
    let source = |f: &Fake| -> Arc<dyn EngineSource> { Arc::new(engines(f)) };
    Clients {
        containers: DockerContainers::new(source(fake)),
        stats: DockerStats::new(source(fake)),
        archive: DockerArchive::new(source(fake)),
        images: DockerImages::new(source(fake), Arc::new(CannedHub)),
        volumes: DockerVolumes::new(source(fake)),
        networks: DockerNetworks::new(source(fake)),
    }
}

fn next<T: Send>(rx: &EventStream<T>) -> Option<DeskResult<T>> {
    run(async { with_timeout(Duration::from_secs(10), rx.recv()).await })
        .expect("timed out waiting for the stream")
        .ok()
}

fn collect<T: Send>(rx: &EventStream<T>) -> (Vec<T>, Option<DeskError>) {
    let mut items = Vec::new();
    while let Some(item) = next(rx) {
        match item {
            Ok(item) => items.push(item),
            Err(error) => return (items, Some(error)),
        }
    }
    (items, None)
}

fn tar_file(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, content) in files {
        let mut header = vec![0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..108].copy_from_slice(b"0000644\0");
        header[124..136].copy_from_slice(format!("{:011o}\0", content.len()).as_bytes());
        header[136..148].copy_from_slice(b"14000000000\0");
        header[148..156].copy_from_slice(b"        ");
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        let sum: u32 = header.iter().map(|b| *b as u32).sum();
        header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        out.extend(header);
        out.extend_from_slice(content);
        out.extend(std::iter::repeat_n(0u8, (512 - content.len() % 512) % 512));
    }
    out.extend(vec![0u8; 1024]);
    out
}

fn temp_file(label: &str, bytes: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("deskresfake-{}-{label}.tar", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

fn running(c: &Clients) -> Vec<Container> {
    run(Containers::list(&c.containers, &target()))
        .unwrap()
        .into_iter()
        .filter(|c| c.state == ContainerState::Running)
        .collect()
}

#[test]
fn case_resfake_01_stats_on_busy_20() {
    let Some(fake) = start("busy-20") else { return };
    let c = clients(&fake);
    let running = running(&c);
    assert!(!running.is_empty());
    let one = &running[0];
    let rx = run(Stats::container(&c.stats, &target(), &one.id)).unwrap();
    let first = next(&rx).expect("a sample").expect("not an error");
    let second = next(&rx).expect("a second sample").expect("not an error");
    assert!(
        first
            .container_id
            .starts_with(&one.id[..12.min(one.id.len())])
            || one.id.starts_with(&first.container_id)
    );
    assert!(first.memory_bytes > 0 && first.memory_limit_bytes >= first.memory_bytes);
    assert!(second.time >= first.time);
    drop(rx);
    // All running containers, one array per tick.
    let rx = run(Stats::all(&c.stats, &target())).unwrap();
    let tick = next(&rx).expect("a tick").expect("not an error");
    assert_eq!(tick.len(), running.len());
    assert!(tick.iter().all(|s| s.memory_bytes > 0));
    let again = next(&rx).expect("a second tick").expect("not an error");
    assert_eq!(again.len(), running.len());
    drop(rx);
    // A container that does not exist.
    let error = run(Stats::container(&c.stats, &target(), "no-such-one")).unwrap_err();
    assert_eq!(error.code, ErrorCode::ContainerNotFound);
    assert_eq!(error.message, "No container named or numbered no-such-one");
}

#[test]
fn case_resfake_02_files_on_busy_20() {
    let Some(fake) = start("busy-20") else { return };
    let c = clients(&fake);
    let id = running(&c)[0].id.clone();
    let root = run(Archive::list(&c.archive, &target(), &id, "/")).unwrap();
    let names: Vec<&str> = root.iter().map(|e| e.name.as_str()).collect();
    for wanted in ["etc", "app", "var", "usr", "bin"] {
        assert!(names.contains(&wanted), "{wanted} in {names:?}");
    }
    let first_file = root
        .iter()
        .position(|e| e.kind != FileKind::Directory)
        .unwrap();
    assert!(
        root[..first_file]
            .iter()
            .all(|e| e.kind == FileKind::Directory),
        "folders first: {names:?}"
    );
    let bin = root.iter().find(|e| e.name == "bin").unwrap();
    assert_eq!(
        (bin.kind, bin.link_target.as_deref()),
        (FileKind::Symlink, Some("usr/bin"))
    );
    // A link to a folder is followed.
    let through = run(Archive::list(&c.archive, &target(), &id, "/bin")).unwrap();
    assert!(through.iter().any(|e| e.name == "env"));
    // A file, and a file behind a link.
    let os = run(Archive::read(
        &c.archive,
        &target(),
        &id,
        "/etc/os-release",
        1000,
    ))
    .unwrap();
    assert!(String::from_utf8(os).unwrap().contains("Alpine Linux"));
    let short = run(Archive::read(
        &c.archive,
        &target(),
        &id,
        "/etc/os-release",
        4,
    ))
    .unwrap();
    assert_eq!(short, b"NAME");
    let readme = run(Archive::read(
        &c.archive,
        &target(),
        &id,
        "/etc/localtime",
        1000,
    ))
    .unwrap();
    assert_eq!(readme, b"A fake file tree.\n");
    let listing = run(Archive::listing(&c.archive, &target(), &id, "/etc")).unwrap();
    assert!(
        !listing.truncated
            && listing
                .entries
                .iter()
                .any(|e| e.name == "hosts" && e.path == "/etc/hosts")
    );
    // Errors in plain words.
    let missing = run(Archive::list(&c.archive, &target(), &id, "/nope")).unwrap_err();
    assert_eq!(missing.message, "/nope was not found in the container");
    let folder = run(Archive::read(&c.archive, &target(), &id, "/etc", 10)).unwrap_err();
    assert_eq!(folder.message, "/etc is a folder, not a file");
    let gone = run(Archive::list(&c.archive, &target(), "deadbeef", "/")).unwrap_err();
    assert_eq!(gone.code, ErrorCode::ContainerNotFound);
}

#[test]
fn case_resfake_03_images_on_busy_20() {
    let Some(fake) = start("busy-20") else { return };
    let c = clients(&fake);
    let images = run(Images::list(&c.images, &target())).unwrap();
    assert_eq!(images.len(), 12);
    assert_eq!(images.iter().filter(|i| i.is_dangling()).count(), 1);
    assert!(images.windows(2).all(|w| w[0].created >= w[1].created));
    let mysql = images
        .iter()
        .find(|i| i.tags.iter().any(|t| t == "mysql:8.4"))
        .unwrap();
    assert_eq!(mysql.architecture, "amd64");
    assert!(images.iter().any(|i| i.containers > 0));
    // Pull with progress.
    let rx = run(Images::pull(&c.images, &target(), "busybox:1.36")).unwrap();
    let (progress, error) = collect(&rx);
    assert!(error.is_none(), "{error:?}");
    assert!(progress.len() >= 2, "{progress:?}");
    assert!(
        progress.last().unwrap().status.starts_with("Status:"),
        "{progress:?}"
    );
    assert!(run(Images::list(&c.images, &target()))
        .unwrap()
        .iter()
        .any(|i| i.tags.iter().any(|t| t == "busybox:1.36")));
    // A pull of nothing.
    let refused = run(Images::pull(&c.images, &target(), "private/doesnotexist:1"));
    match refused {
        Err(error) => assert_eq!(error.code, ErrorCode::ImageNotFound, "{error:?}"),
        Ok(rx) => {
            let (_, error) = collect(&rx);
            assert_eq!(error.expect("an error").code, ErrorCode::ImageNotFound);
        }
    }
    // Remove: in use, then free.
    let used = images.iter().find(|i| i.containers > 0).unwrap();
    let in_use = run(Images::remove(&c.images, &target(), &used.id, false)).unwrap_err();
    assert!(matches!(in_use.code, ErrorCode::InUse), "{in_use:?}");
    let missing = run(Images::remove(&c.images, &target(), "sha256:0000", false)).unwrap_err();
    assert_eq!(missing.code, ErrorCode::ImageNotFound);
    // Prune the dangling image.
    let pruned = run(Images::prune(&c.images, &target(), false)).unwrap();
    assert!(!pruned.deleted.is_empty());
    assert_eq!(
        run(Images::list(&c.images, &target()))
            .unwrap()
            .iter()
            .filter(|i| i.is_dangling())
            .count(),
        0
    );
    // Load: a `docker save` archive of one tag.
    let manifest = r#"[{"Config":"blobs/sha256/cafe","RepoTags":["loaded:1"],"Layers":[]}]"#;
    let path = temp_file("load", &tar_file(&[("manifest.json", manifest.as_bytes())]));
    let rx = run(Images::load(&c.images, &target(), &path)).unwrap();
    let (uploads, error) = collect(&rx);
    assert!(error.is_none(), "{error:?}");
    assert_eq!(
        uploads.last().unwrap().made.as_deref(),
        Some(&["loaded:1".to_string()][..])
    );
    let bad = temp_file("bad", b"this is not a tar");
    let rx = run(Images::load(&c.images, &target(), &bad)).unwrap();
    let (_, error) = collect(&rx);
    let error = error.expect("a bad file is refused");
    assert!(
        error.message.starts_with("Docker could not load this file"),
        "{error:?}"
    );
    // Scratch containers.
    let files = run(Images::create_scratch(&c.images, &target(), "alpine:3.20")).unwrap();
    assert!(!run(Archive::list(&c.archive, &target(), &files, "/"))
        .unwrap()
        .is_empty());
    let shell = run(Images::start_scratch(&c.images, &target(), "alpine:3.20")).unwrap();
    run(Images::remove_scratch(&c.images, &target(), &files));
    run(Images::remove_scratch(&c.images, &target(), &shell));
    // The Hub, canned.
    assert_eq!(
        run(Images::search(&c.images, "nginx", 5)).unwrap()[0].name,
        "nginx"
    );
    assert_eq!(
        run(Images::tags(&c.images, "nginx")).unwrap()[0].platforms,
        ["linux/arm64"]
    );
    let _ = (std::fs::remove_file(path), std::fs::remove_file(bad));
}

#[test]
fn case_resfake_04_volumes_on_busy_20() {
    let Some(fake) = start("busy-20") else { return };
    let c = clients(&fake);
    let volumes = run(Volumes::list(&c.volumes, &target())).unwrap();
    assert_eq!(volumes.len(), 6);
    assert!(volumes.windows(2).all(|w| w[0].name <= w[1].name));
    let shop = volumes.iter().find(|v| v.name == "shop_db-data").unwrap();
    assert_eq!(shop.size_bytes, Some(412 << 20));
    assert_eq!(shop.compose_project(), Some("shop"));
    assert!(!shop.used_by.is_empty(), "{shop:?}");
    // In use: named containers; free: gone.
    let in_use = run(Volumes::remove(
        &c.volumes,
        &target(),
        "shop_db-data",
        false,
    ))
    .unwrap_err();
    assert_eq!(in_use.code, ErrorCode::InUse);
    assert!(
        in_use
            .message
            .starts_with("Volume shop_db-data is in use by "),
        "{in_use:?}"
    );
    let missing = run(Volumes::remove(&c.volumes, &target(), "nope", false)).unwrap_err();
    assert_eq!(missing.code, ErrorCode::VolumeNotFound);
    // Create, helper, files, remove.
    let made = run(Volumes::create(&c.volumes, &target(), "fresh")).unwrap();
    assert_eq!((made.name.as_str(), made.size_bytes), ("fresh", Some(0)));
    let helper = run(Volumes::open_helper(&c.volumes, &target(), "shop_db-data")).unwrap();
    let files = run(Archive::list(&c.archive, &target(), &helper, "/volume")).unwrap();
    assert!(!files.is_empty());
    run(Volumes::close_helper(&c.volumes, &target(), &helper));
    // Import from a tar file.
    let path = temp_file("import", &tar_file(&[("hello.txt", b"hello volume")]));
    let rx = run(Volumes::import_archive(
        &c.volumes,
        &target(),
        "imported",
        &path,
    ))
    .unwrap();
    let (progress, error) = collect(&rx);
    assert!(error.is_none(), "{error:?}");
    assert_eq!(
        progress.last().unwrap().made.as_deref(),
        Some(&["imported".to_string()][..])
    );
    let helper = run(Volumes::open_helper(&c.volumes, &target(), "imported")).unwrap();
    let data = run(Archive::read(
        &c.archive,
        &target(),
        &helper,
        "/volume/hello.txt",
        100,
    ))
    .unwrap();
    assert_eq!(data, b"hello volume");
    run(Volumes::close_helper(&c.volumes, &target(), &helper));
    // An import of something that is not a tar leaves nothing behind.
    let bad = temp_file("importbad", b"definitely not a tar archive");
    let rx = run(Volumes::import_archive(
        &c.volumes,
        &target(),
        "broken",
        &bad,
    ))
    .unwrap();
    let (_, error) = collect(&rx);
    assert!(error
        .expect("refused")
        .message
        .starts_with("Docker could not unpack this file"));
    eventually("the failed import's volume is gone", || {
        !run(Volumes::list(&c.volumes, &target()))
            .unwrap()
            .iter()
            .any(|v| v.name == "broken")
    });
    run(Volumes::remove(&c.volumes, &target(), "fresh", false)).unwrap();
    let pruned = run(Volumes::prune(&c.volumes, &target())).unwrap();
    assert!(pruned.deleted.iter().any(|n| n == "scratch"), "{pruned:?}");
    let _ = (std::fs::remove_file(path), std::fs::remove_file(bad));
}

#[test]
fn case_resfake_05_networks_on_busy_20() {
    let Some(fake) = start("busy-20") else { return };
    let c = clients(&fake);
    let networks = run(Networks::list(&c.networks, &target())).unwrap();
    let names: Vec<&str> = networks.iter().map(|n| n.name.as_str()).collect();
    for built_in in ["bridge", "host", "none"] {
        assert!(names.contains(&built_in), "{names:?}");
    }
    assert!(
        networks
            .iter()
            .any(|n| n.name.starts_with("shop") && !n.containers.is_empty()),
        "{names:?}"
    );
    let bridge = networks.iter().find(|n| n.name == "bridge").unwrap();
    assert_eq!(bridge.subnet.as_deref(), Some("172.17.0.0/16"));
    assert!(bridge.is_built_in());
    let refused = run(Networks::remove(&c.networks, &target(), "bridge")).unwrap_err();
    assert_eq!(
        refused.message,
        "\"bridge\" comes with Docker and cannot be removed"
    );
    // Create (with a subnet), remove, in use.
    let mut spec = NetworkCreateSpec::new("lab");
    spec.subnet = Some("10.55.0.0/24".into());
    let made = run(Networks::create(&c.networks, &target(), spec)).unwrap();
    assert_eq!(
        (made.name.as_str(), made.subnet.as_deref()),
        ("lab", Some("10.55.0.0/24"))
    );
    let in_use = networks
        .iter()
        .find(|n| !n.containers.is_empty() && !n.is_built_in())
        .unwrap();
    let error = run(Networks::remove(&c.networks, &target(), &in_use.name)).unwrap_err();
    assert_eq!(error.code, ErrorCode::InUse);
    assert!(
        error
            .message
            .starts_with(&format!("Network {} is in use by ", in_use.name)),
        "{error:?}"
    );
    run(Networks::remove(&c.networks, &target(), &made.id)).unwrap();
    let missing = run(Networks::remove(&c.networks, &target(), "nowhere")).unwrap_err();
    assert_eq!(missing.code, ErrorCode::NetworkNotFound);
    run(Networks::create(
        &c.networks,
        &target(),
        NetworkCreateSpec::new("unused"),
    ))
    .unwrap();
    let pruned = run(Networks::prune(&c.networks, &target())).unwrap();
    assert!(pruned.deleted.iter().any(|n| n == "unused"), "{pruned:?}");
}

#[test]
fn case_resfake_06_error_scenario() {
    let Some(fake) = start("error") else { return };
    let c = clients(&fake);
    let t = target();
    let spec = NetworkCreateSpec::new("x");
    let file = temp_file("err", &tar_file(&[("a", b"b")]));
    let failures: Vec<(&str, DeskError)> = vec![
        (
            "stats.container",
            run(Stats::container(&c.stats, &t, "a")).unwrap_err(),
        ),
        ("stats.all", run(Stats::all(&c.stats, &t)).unwrap_err()),
        (
            "archive.list",
            run(Archive::list(&c.archive, &t, "a", "/")).unwrap_err(),
        ),
        (
            "archive.listing",
            run(Archive::listing(&c.archive, &t, "a", "/")).unwrap_err(),
        ),
        (
            "archive.read",
            run(Archive::read(&c.archive, &t, "a", "/x", 10)).unwrap_err(),
        ),
        ("images.list", run(Images::list(&c.images, &t)).unwrap_err()),
        (
            "images.pull",
            run(Images::pull(&c.images, &t, "redis")).unwrap_err(),
        ),
        (
            "images.remove",
            run(Images::remove(&c.images, &t, "a", false)).unwrap_err(),
        ),
        (
            "images.prune",
            run(Images::prune(&c.images, &t, true)).unwrap_err(),
        ),
        (
            "images.create_scratch",
            run(Images::create_scratch(&c.images, &t, "a")).unwrap_err(),
        ),
        (
            "images.start_scratch",
            run(Images::start_scratch(&c.images, &t, "a")).unwrap_err(),
        ),
        (
            "volumes.list",
            run(Volumes::list(&c.volumes, &t)).unwrap_err(),
        ),
        (
            "volumes.create",
            run(Volumes::create(&c.volumes, &t, "v")).unwrap_err(),
        ),
        (
            "volumes.remove",
            run(Volumes::remove(&c.volumes, &t, "v", false)).unwrap_err(),
        ),
        (
            "volumes.prune",
            run(Volumes::prune(&c.volumes, &t)).unwrap_err(),
        ),
        (
            "volumes.open_helper",
            run(Volumes::open_helper(&c.volumes, &t, "v")).unwrap_err(),
        ),
        (
            "networks.list",
            run(Networks::list(&c.networks, &t)).unwrap_err(),
        ),
        (
            "networks.create",
            run(Networks::create(&c.networks, &t, spec)).unwrap_err(),
        ),
        (
            "networks.remove",
            run(Networks::remove(&c.networks, &t, "n")).unwrap_err(),
        ),
        (
            "networks.prune",
            run(Networks::prune(&c.networks, &t)).unwrap_err(),
        ),
    ];
    for (call, error) in &failures {
        assert!(
            error.message.contains("fake engine failure"),
            "{call}: the engine's words, got {error:?}"
        );
    }
    // Streams that start on their own thread: the error is the last item.
    let rx = run(Images::load(&c.images, &t, &file)).unwrap();
    assert!(collect(&rx)
        .1
        .unwrap()
        .message
        .contains("fake engine failure"));
    let rx = run(Volumes::import_archive(&c.volumes, &t, "v", &file)).unwrap();
    assert!(collect(&rx)
        .1
        .unwrap()
        .message
        .contains("fake engine failure"));
    // Without an engine for the target.
    let unknown = TargetId::new("docker/unknown");
    assert_eq!(
        run(Volumes::list(&c.volumes, &unknown)).unwrap_err().code,
        ErrorCode::TargetNotFound
    );
    let _ = std::fs::remove_file(file);
}
