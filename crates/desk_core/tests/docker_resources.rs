//! Cases CASE-STATS-*, CASE-TAR-*, CASE-ARCH-*, CASE-IMG-*, CASE-HUB-*, CASE-UPL-*, CASE-VOL-* and CASE-NET-* of
//! `docs/test-cases-engine-resources.md`: the Stats, Archive, Images, Volumes and Networks clients against in-process scripted engines
//! on a real unix socket (fake data only; the owner's Docker is never touched).

mod common;

use async_trait::async_trait;
use common::*;
use desk_core::docker::archive::*;
use desk_core::docker::containers::StaticEngines;
use desk_core::docker::images::*;
use desk_core::docker::networks::DockerNetworks;
use desk_core::docker::stats::{sample, Baseline, DockerStats};
use desk_core::docker::transport::with_timeout;
use desk_core::docker::volumes::{DockerVolumes, HELPER_LABEL};
use desk_model::clients::*;
use desk_model::*;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

// ---------------------------------------------------------------------------------------------------------------------------------
// Helpers

fn engines(s: &Scripted) -> StaticEngines {
    StaticEngines::new().with(Scripted::target(), s.engine())
}

fn target() -> TargetId {
    Scripted::target()
}

fn write(s: &mut UnixStream, bytes: Vec<u8>) {
    let _ = s.write_all(&bytes);
}

/// Everything a stream gives (items and errors), until it ends (or 10 seconds pass).
fn drain<T: Send>(rx: &EventStream<T>) -> Vec<DeskResult<T>> {
    let mut items = Vec::new();
    loop {
        match run(async { with_timeout(Duration::from_secs(10), rx.recv()).await }) {
            Some(Ok(item)) => items.push(item),
            Some(Err(_)) => return items,
            None => panic!(
                "timed out waiting for the stream; got {} items",
                items.len()
            ),
        }
    }
}

/// Every item until the stream ends, and the error that ended it, if any.
fn collect<T: Send>(rx: &EventStream<T>) -> (Vec<T>, Option<DeskError>) {
    let mut items = Vec::new();
    loop {
        match run(async { with_timeout(Duration::from_secs(10), rx.recv()).await }) {
            Some(Ok(Ok(item))) => items.push(item),
            Some(Ok(Err(error))) => return (items, Some(error)),
            Some(Err(_)) => return (items, None),
            None => panic!(
                "timed out waiting for the stream; got {} items",
                items.len()
            ),
        }
    }
}

fn ok_items<T: Send>(rx: &EventStream<T>) -> Vec<T> {
    drain(rx)
        .into_iter()
        .map(|i| i.expect("an item, not an error"))
        .collect()
}

fn error_of<T: std::fmt::Debug>(result: DeskResult<T>) -> DeskError {
    result.expect_err("an error")
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&text[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn temp_file(label: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("deskres-{}-{label}.tar", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

// A tar writer for the tests.
fn tar_entry(name: &str, kind: u8, mode: u32, mtime: u64, link: &str, content: &[u8]) -> Vec<u8> {
    let mut header = vec![0u8; 512];
    header[..name.len()].copy_from_slice(name.as_bytes());
    header[100..108].copy_from_slice(format!("{mode:07o}\0").as_bytes());
    header[124..136].copy_from_slice(format!("{:011o}\0", content.len()).as_bytes());
    header[136..148].copy_from_slice(format!("{mtime:011o}\0").as_bytes());
    header[148..156].copy_from_slice(b"        ");
    header[156] = kind;
    header[157..157 + link.len()].copy_from_slice(link.as_bytes());
    header[257..263].copy_from_slice(b"ustar\0");
    let sum: u32 = header.iter().map(|b| *b as u32).sum();
    header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    let mut out = header;
    out.extend_from_slice(content);
    out.extend(std::iter::repeat_n(0u8, (512 - content.len() % 512) % 512));
    out
}

fn file(name: &str, content: &[u8]) -> Vec<u8> {
    tar_entry(name, b'0', 0o644, 1_700_000_000, "", content)
}

fn folder(name: &str) -> Vec<u8> {
    tar_entry(name, b'5', 0o755, 1_700_000_000, "", b"")
}

fn link(name: &str, to: &str) -> Vec<u8> {
    tar_entry(name, b'2', 0o777, 1_700_000_000, to, b"")
}

fn end_of_tar() -> Vec<u8> {
    vec![0u8; 1024]
}

fn tar(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut out: Vec<u8> = parts.concat();
    out.extend(end_of_tar());
    out
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Stats

fn cpu(total: u64, system: u64, online: i64) -> serde_json::Value {
    serde_json::json!({"cpu_usage": {"total_usage": total}, "system_cpu_usage": system, "online_cpus": online})
}

fn bytes(value: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&value).unwrap()
}

#[test]
fn case_stats_01_cpu_from_the_two_readings() {
    let json = bytes(serde_json::json!({
        "read": "2026-12-05T08:00:01.5Z",
        "cpu_stats": cpu(2_234_567, 150_000_000, 2),
        "precpu_stats": cpu(1_000_000, 100_000_000, 2),
        "memory_stats": {"usage": 100, "limit": 1000},
        "pids_stats": {"current": 7},
    }));
    let s = sample(&json, "abc", &mut Baseline::default()).unwrap();
    // 1_234_567 / 50_000_000 × 2 × 100 = 4.938134
    assert_eq!(s.cpu_percent, 4.94);
    assert_eq!(s.container_id, "abc");
    assert_eq!(s.pids, 7);
    assert_eq!(s.memory_limit_bytes, 1000);
    assert_eq!(s.time.to_rfc3339(), "2026-12-05T08:00:01.500+00:00");
    // The count of CPUs comes from percpu_usage when online_cpus is missing.
    let json = bytes(serde_json::json!({
        "cpu_stats": {"cpu_usage": {"total_usage": 200, "percpu_usage": [1, 1, 1, 1]}, "system_cpu_usage": 1000},
        "precpu_stats": cpu(100, 900, 4),
    }));
    assert_eq!(
        sample(&json, "abc", &mut Baseline::default())
            .unwrap()
            .cpu_percent,
        400.0
    );
}

#[test]
fn case_stats_02_the_last_sample_is_the_baseline() {
    let empty = serde_json::json!({});
    let first =
        bytes(serde_json::json!({"cpu_stats": cpu(1000, 10_000, 2), "precpu_stats": empty}));
    let second =
        bytes(serde_json::json!({"cpu_stats": cpu(1500, 20_000, 2), "precpu_stats": cpu(0, 0, 2)}));
    let mut baseline = Baseline::default();
    assert_eq!(sample(&first, "a", &mut baseline).unwrap().cpu_percent, 0.0);
    assert_eq!(
        sample(&second, "a", &mut baseline).unwrap().cpu_percent,
        10.0
    );
    // A counter that went backwards (a restarted container) is 0, not negative.
    let third = bytes(serde_json::json!({"cpu_stats": cpu(100, 30_000, 2), "precpu_stats": empty}));
    assert_eq!(sample(&third, "a", &mut baseline).unwrap().cpu_percent, 0.0);
}

#[test]
fn case_stats_03_memory_without_cache() {
    let with = |stats: serde_json::Value, usage: i64| {
        let json = bytes(
            serde_json::json!({"memory_stats": {"usage": usage, "limit": 5000, "stats": stats}}),
        );
        sample(&json, "a", &mut Baseline::default())
            .unwrap()
            .memory_bytes
    };
    assert_eq!(
        with(serde_json::json!({"total_inactive_file": 300}), 1000),
        700
    );
    assert_eq!(with(serde_json::json!({"inactive_file": 200}), 1000), 800);
    assert_eq!(with(serde_json::json!({}), 1000), 1000);
    assert_eq!(with(serde_json::json!({"inactive_file": 5000}), 1000), 0);
}

#[test]
fn case_stats_04_network_and_block_sums() {
    let json = bytes(serde_json::json!({
        "id": "full-id",
        "networks": {"eth0": {"rx_bytes": 10, "tx_bytes": 1}, "eth1": {"rx_bytes": 5}},
        "blkio_stats": {"io_service_bytes_recursive": [
            {"op": "Read", "value": 100}, {"op": "write", "value": 7}, {"op": "Read", "value": 20}, {"op": "Total", "value": 999}]},
    }));
    let s = sample(&json, "short", &mut Baseline::default()).unwrap();
    assert_eq!((s.network_rx_bytes, s.network_tx_bytes), (15, 1));
    assert_eq!((s.block_read_bytes, s.block_write_bytes), (120, 7));
    assert_eq!(s.container_id, "full-id");
    let none = sample(b"{}", "short", &mut Baseline::default()).unwrap();
    assert_eq!(
        (none.network_rx_bytes, none.block_read_bytes, none.pids),
        (0, 0, 0)
    );
    assert_eq!(
        sample(b"not json", "x", &mut Baseline::default())
            .unwrap_err()
            .message,
        "The Docker Engine sent stats that cannot be read"
    );
}

fn stats_line(total: u64, system: u64) -> Vec<u8> {
    let mut line = bytes(serde_json::json!({
        "read": "2026-12-05T08:00:00Z",
        "cpu_stats": cpu(total, system, 1),
        "precpu_stats": {},
        "memory_stats": {"usage": 1000, "limit": 4000},
    }));
    line.push(b'\n');
    line
}

#[test]
fn case_stats_05_samples_split_anywhere() {
    let mut all = stats_line(100, 1000);
    all.extend(stats_line(200, 2000));
    all.extend(stats_line(500, 3000));
    let engine = scripted(move |r, s| {
        assert_eq!(r.path(), "/containers/abc/stats?stream=true");
        write(s, chunked_head(&[("Content-Type", "application/json")]));
        for piece in all.chunks(7) {
            write(s, chunk(piece));
        }
        write(s, END_CHUNK.to_vec());
    });
    let client = DockerStats::with_static(engines(&engine));
    let rx = run(Stats::container(&client, &target(), "abc")).unwrap();
    let samples = ok_items(&rx);
    assert_eq!(samples.len(), 3);
    // The baseline of each is the sample before.
    assert_eq!(samples[0].cpu_percent, 0.0);
    assert_eq!(samples[1].cpu_percent, 10.0);
    assert_eq!(samples[2].cpu_percent, 30.0);
    assert!(samples
        .iter()
        .all(|s| s.container_id == "abc" && s.memory_bytes == 1000));
}

#[test]
fn case_stats_06_unknown_container_in_plain_words() {
    let engine = scripted(|_, s| write(s, json(404, r#"{"message":"No such container: gone"}"#)));
    let client = DockerStats::with_static(engines(&engine));
    let error = error_of(run(Stats::container(&client, &target(), "gone")));
    assert_eq!(error.code, ErrorCode::ContainerNotFound);
    assert_eq!(error.message, "No container named or numbered gone");
    assert_eq!(
        error.recovery.as_deref(),
        Some("List the containers to see their names")
    );
}

#[test]
fn case_stats_07_all_gives_one_array_per_tick() {
    let engine = scripted(|r, s| {
        let path = r.path();
        if path == "/containers/json" {
            write(s, json(200, r#"[{"Id":"a"},{"Id":"b"}]"#));
            return;
        }
        write(s, chunked_head(&[]));
        for n in 1..=3u64 {
            write(s, chunk(&stats_line(n * 100, n * 1000)));
            std::thread::sleep(Duration::from_millis(40));
        }
        write(s, END_CHUNK.to_vec());
    });
    let client = DockerStats::with_static(engines(&engine));
    let rx = run(Stats::all(&client, &target())).unwrap();
    let ticks = ok_items(&rx);
    assert!(!ticks.is_empty());
    for tick in &ticks {
        let mut ids: Vec<&str> = tick.iter().map(|s| s.container_id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["a", "b"], "every tick has every container: {ticks:?}");
    }
}

#[test]
fn case_stats_08_dropping_the_stream_closes_the_connection() {
    let closed = Arc::new(AtomicBool::new(false));
    let seen = closed.clone();
    let engine = scripted(move |_, s| {
        write(s, chunked_head(&[]));
        loop {
            if s.write_all(&chunk(&stats_line(1, 2))).is_err() {
                seen.store(true, Ordering::SeqCst);
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let client = DockerStats::with_static(engines(&engine));
    let rx = run(Stats::container(&client, &target(), "abc")).unwrap();
    assert!(run(async { with_timeout(Duration::from_secs(5), rx.recv()).await }).is_some());
    drop(rx);
    eventually("the server sees the close", || {
        closed.load(Ordering::SeqCst)
    });
}

#[test]
fn case_stats_09_machine_usage_is_not_a_docker_thing() {
    let engine = scripted(|_, _| {});
    let client = DockerStats::with_static(engines(&engine));
    let error = error_of(run(Stats::machine(&client, &target())));
    assert_eq!(error.code, ErrorCode::Unsupported);
}

#[test]
fn case_stats_10_all_with_nothing_running() {
    let engine = scripted(|_, s| write(s, json(200, "[]")));
    let client = DockerStats::with_static(engines(&engine));
    let rx = run(Stats::all(&client, &target())).unwrap();
    assert_eq!(ok_items(&rx), vec![Vec::<ContainerStats>::new()]);
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Tar

fn events_of(bytes: &[u8], step: usize) -> Vec<TarEvent> {
    let mut reader = TarReader::new();
    let mut events = Vec::new();
    for piece in bytes.chunks(step) {
        events.extend(reader.feed(piece));
    }
    assert!(reader.is_finished());
    events
}

#[test]
fn case_tar_01_headers_and_content() {
    let archive = tar(&[
        folder("etc/"),
        file("etc/hosts", b"127.0.0.1 localhost\n"),
        link("etc/mtab", "/proc/mounts"),
    ]);
    let events = events_of(&archive, archive.len());
    let entries: Vec<&TarEntry> = events
        .iter()
        .filter_map(|e| {
            if let TarEvent::Entry(e) = e {
                Some(e)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(entries.len(), 3);
    assert_eq!(
        (entries[0].kind, entries[0].name.as_str()),
        (TarKind::Directory, "etc/")
    );
    assert_eq!(
        (entries[1].kind, entries[1].size, entries[1].mode),
        (TarKind::File, 20, 0o644)
    );
    assert_eq!(entries[1].modified, 1_700_000_000);
    assert_eq!(
        (entries[2].kind, entries[2].link_name.as_str()),
        (TarKind::Symlink, "/proc/mounts")
    );
    let data: Vec<u8> = events
        .iter()
        .filter_map(|e| {
            if let TarEvent::Data(d) = e {
                Some(d.clone())
            } else {
                None
            }
        })
        .flatten()
        .collect();
    assert_eq!(data, b"127.0.0.1 localhost\n");
}

#[test]
fn case_tar_02_long_names() {
    let long = format!("deep/{}/file.txt", "x".repeat(150));
    let gnu = tar(&[
        tar_entry(
            "././@LongLink",
            b'L',
            0,
            0,
            "",
            format!("{long}\0").as_bytes(),
        ),
        file("deep/xxxxxxxx-cut", b"1"),
    ]);
    let names = |events: Vec<TarEvent>| -> Vec<String> {
        events
            .into_iter()
            .filter_map(|e| {
                if let TarEvent::Entry(e) = e {
                    Some(e.name)
                } else {
                    None
                }
            })
            .collect()
    };
    assert_eq!(names(events_of(&gnu, 512)), vec![long.clone()]);
    // A pax record is `<length> path=<value>\n`, the length counting itself.
    let body = format!(" path={long}\n");
    let digits = (1..6)
        .find(|d| (body.len() + d).to_string().len() == *d)
        .unwrap();
    let record = format!("{}{body}", body.len() + digits);
    let pax = tar(&[
        tar_entry("PaxHeaders/1", b'x', 0, 0, "", record.as_bytes()),
        file("short", b"1"),
    ]);
    assert_eq!(names(events_of(&pax, 100)), vec![long]);
}

#[test]
fn case_tar_03_split_anywhere() {
    let archive = tar(&[
        folder("a/"),
        file("a/b", &vec![7u8; 1300]),
        link("a/c", "b"),
    ]);
    let whole = events_of(&archive, archive.len());
    let merge = |events: Vec<TarEvent>| -> (Vec<TarEntry>, Vec<u8>) {
        let mut entries = Vec::new();
        let mut data = Vec::new();
        for e in events {
            match e {
                TarEvent::Entry(e) => entries.push(e),
                TarEvent::Data(d) => data.extend(d),
                TarEvent::EndEntry => {}
            }
        }
        (entries, data)
    };
    let expected = merge(whole);
    assert_eq!(expected.1.len(), 1300);
    for step in [1, 3, 511, 512, 513] {
        assert_eq!(merge(events_of(&archive, step)), expected, "step {step}");
    }
}

#[test]
fn case_tar_04_end_of_archive() {
    let mut reader = TarReader::new();
    assert!(!reader.is_finished());
    reader.feed(&file("x", b"abc"));
    assert!(!reader.is_finished());
    reader.feed(&end_of_tar());
    assert!(reader.is_finished());
    assert!(reader.feed(b"junk after the end").is_empty());
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Archive

fn archive_client(engine: &Scripted) -> DockerArchive {
    DockerArchive::with_static(engines(engine))
}

fn tar_answer(bytes: Vec<u8>) -> Vec<u8> {
    response(200, &[("Content-Type", "application/x-tar")], &bytes)
}

#[test]
fn case_arch_01_list_gives_direct_children() {
    let engine = scripted(|r, s| {
        assert_eq!(r.path(), "/containers/c1/archive?path=/var/app");
        write(
            s,
            tar_answer(tar(&[
                folder("app/"),
                file("app/readme.md", b"hello"),
                folder("app/logs/"),
                file("app/logs/today.log", b"deep"),
                file("app/img10.png", b"x"),
                file("app/img2.png", b"xx"),
                folder("app/Data/"),
                link("app/current", "logs"),
            ])),
        );
    });
    let entries = run(Archive::list(
        &archive_client(&engine),
        &target(),
        "c1",
        "/var/./app",
    ))
    .unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Data",
            "logs",
            "current",
            "img2.png",
            "img10.png",
            "readme.md"
        ]
    );
    let readme = entries.iter().find(|e| e.name == "readme.md").unwrap();
    assert_eq!(readme.path, "/var/app/readme.md");
    assert_eq!((readme.kind, readme.size), (FileKind::File, 5));
    assert_eq!(readme.mode, "-rw-r--r--");
    let logs = entries.iter().find(|e| e.name == "logs").unwrap();
    assert_eq!(
        (logs.kind, logs.size, logs.mode.as_str()),
        (FileKind::Directory, 0, "drwxr-xr-x")
    );
    let current = entries.iter().find(|e| e.name == "current").unwrap();
    assert_eq!(
        (current.kind, current.link_target.as_deref()),
        (FileKind::Symlink, Some("logs"))
    );
}

#[test]
fn case_arch_02_truncated_listing_says_so() {
    let closed = Arc::new(AtomicBool::new(false));
    let seen = closed.clone();
    let engine = scripted(move |_, s| {
        let mut parts = vec![folder("big/")];
        for n in 0..50 {
            parts.push(file(&format!("big/f{n:02}"), b"x"));
        }
        let head = "HTTP/1.1 200 OK\r\nContent-Type: application/x-tar\r\nTransfer-Encoding: chunked\r\n\r\n".to_string();
        write(s, head.into_bytes());
        write(s, chunk(&parts.concat()));
        // The tar never ends: the client has to be the one to stop.
        loop {
            if s.write_all(&chunk(&[0u8; 512])).is_err() {
                seen.store(true, Ordering::SeqCst);
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let client = archive_client(&engine).with_limits(5, Duration::from_secs(20));
    let listing = run(Archive::listing(&client, &target(), "c1", "/big")).unwrap();
    assert!(listing.truncated);
    assert!(
        listing.entries.len() >= 4 && listing.entries.len() < 50,
        "entries: {}",
        listing.entries.len()
    );
    eventually("the connection is closed", || closed.load(Ordering::SeqCst));
}

#[test]
fn case_arch_03_a_link_to_a_folder_is_followed() {
    let engine = scripted(|r, s| {
        if r.path().ends_with("path=/cur") {
            write(s, tar_answer(tar(&[link("cur", "/var/real")])));
        } else {
            assert_eq!(r.path(), "/containers/c1/archive?path=/cur/.");
            write(
                s,
                tar_answer(tar(&[folder("cur/"), file("cur/a.txt", b"a")])),
            );
        }
    });
    let listing = run(Archive::listing(
        &archive_client(&engine),
        &target(),
        "c1",
        "/cur",
    ))
    .unwrap();
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.entries[0].path, "/cur/a.txt");
    assert!(!listing.truncated);
}

#[test]
fn case_arch_04_listing_a_file_gives_the_file() {
    let engine = scripted(|_, s| write(s, tar_answer(tar(&[file("hosts", b"127.0.0.1\n")]))));
    let entries = run(Archive::list(
        &archive_client(&engine),
        &target(),
        "c1",
        "/etc/hosts",
    ))
    .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(
        (
            entries[0].path.as_str(),
            entries[0].name.as_str(),
            entries[0].size
        ),
        ("/etc/hosts", "hosts", 10)
    );
}

#[test]
fn case_arch_05_read_stops_at_the_limit() {
    let closed = Arc::new(AtomicBool::new(false));
    let seen = closed.clone();
    let engine = scripted(move |_, s| {
        let content = vec![b'z'; 100_000];
        let all = tar(&[file("big.bin", &content)]);
        write(s, chunked_head(&[("Content-Type", "application/x-tar")]));
        for piece in all.chunks(8192) {
            if s.write_all(&chunk(piece)).is_err() {
                seen.store(true, Ordering::SeqCst);
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        seen.store(s.write_all(END_CHUNK).is_err(), Ordering::SeqCst);
    });
    let data = run(Archive::read(
        &archive_client(&engine),
        &target(),
        "c1",
        "/big.bin",
        1000,
    ))
    .unwrap();
    assert_eq!(data, vec![b'z'; 1000]);
    eventually("the client stopped reading and closed", || {
        closed.load(Ordering::SeqCst)
    });
}

#[test]
fn case_arch_06_reading_a_folder_is_refused() {
    let engine = scripted(|_, s| write(s, tar_answer(tar(&[folder("etc/"), file("etc/a", b"1")]))));
    let error = error_of(run(Archive::read(
        &archive_client(&engine),
        &target(),
        "c1",
        "/etc",
        100,
    )));
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(error.message, "/etc is a folder, not a file");
    assert_eq!(error.recovery.as_deref(), Some("List it instead"));
}

#[test]
fn case_arch_07_read_follows_a_link() {
    let engine = scripted(|r, s| {
        if r.path().ends_with("path=/etc/os-release") {
            write(
                s,
                tar_answer(tar(&[link("os-release", "../usr/lib/os-release")])),
            );
        } else {
            assert_eq!(r.path(), "/containers/c1/archive?path=/usr/lib/os-release");
            write(s, tar_answer(tar(&[file("os-release", b"NAME=Alpine\n")])));
        }
    });
    let data = run(Archive::read(
        &archive_client(&engine),
        &target(),
        "c1",
        "/etc/os-release",
        100,
    ))
    .unwrap();
    assert_eq!(data, b"NAME=Alpine\n");
}

#[test]
fn case_arch_08_missing_path_in_plain_words() {
    let engine = scripted(|_, s| {
        write(
            s,
            json(
                404,
                r#"{"message":"Could not find the file /nope in container abc123"}"#,
            ),
        )
    });
    let client = archive_client(&engine);
    for error in [
        error_of(run(Archive::list(&client, &target(), "c1", "/nope"))),
        error_of(run(Archive::read(&client, &target(), "c1", "/nope", 10))),
    ] {
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(error.message, "/nope was not found in the container");
        assert_eq!(error.recovery.as_deref(), Some("Check the path"));
    }
}

#[test]
fn case_arch_09_missing_container_in_plain_words() {
    let engine = scripted(|_, s| write(s, json(404, r#"{"message":"No such container: gone"}"#)));
    let error = error_of(run(Archive::list(
        &archive_client(&engine),
        &target(),
        "gone",
        "/",
    )));
    assert_eq!(error.code, ErrorCode::ContainerNotFound);
    assert_eq!(error.message, "No container named or numbered gone");
    assert_eq!(
        error.recovery.as_deref(),
        Some("List the containers to see their names")
    );
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Images

struct FakeHub {
    answers: Mutex<Vec<DeskResult<HubResponse>>>,
    urls: Mutex<Vec<String>>,
}

impl FakeHub {
    fn new(answers: Vec<DeskResult<HubResponse>>) -> Arc<Self> {
        Arc::new(Self {
            answers: Mutex::new(answers),
            urls: Mutex::new(Vec::new()),
        })
    }

    fn ok(status: u16, body: &str) -> DeskResult<HubResponse> {
        Ok(HubResponse {
            status,
            body: body.as_bytes().to_vec(),
        })
    }
}

#[async_trait]
impl HubClient for FakeHub {
    async fn get(&self, url: &str) -> DeskResult<HubResponse> {
        self.urls.lock().unwrap().push(url.to_string());
        let mut answers = self.answers.lock().unwrap();
        if answers.len() > 1 {
            answers.remove(0)
        } else {
            answers[0].clone()
        }
    }
}

fn images_client(engine: &Scripted) -> DockerImages {
    DockerImages::with_static(engines(engine), FakeHub::new(vec![FakeHub::ok(200, "{}")]))
}

#[test]
fn case_img_01_list_counts_and_architectures() {
    let engine = scripted(|r, s| match r.path().as_str() {
        "/images/json" => write(
            s,
            json(
                200,
                r#"[{"Id":"sha256:old01","RepoTags":["redis:6"],"Created":100,"Size":10},
                    {"Id":"sha256:new01","RepoTags":["nginx:1","nginx:latest"],"Created":300,"Size":30},
                    {"Id":"sha256:dang01","RepoTags":["<none>:<none>"],"Created":200,"Size":20}]"#,
            ),
        ),
        "/containers/json?all=1" => write(
            s,
            json(
                200,
                r#"[{"ImageID":"sha256:new01"},{"ImageID":"sha256:new01"},{"ImageID":"sha256:old01"},{}]"#,
            ),
        ),
        p if p.ends_with("/json") => {
            let arch = if p.contains("new01") {
                "arm64"
            } else if p.contains("old01") {
                "amd64"
            } else {
                ""
            };
            if p.contains("dang01") {
                write(s, json(500, r#"{"message":"boom"}"#));
            } else {
                write(s, json(200, &format!(r#"{{"Architecture":"{arch}"}}"#)));
            }
        }
        _ => write(s, json(404, "{}")),
    });
    let images = run(Images::list(&images_client(&engine), &target())).unwrap();
    let summary: Vec<(&str, usize, u32, &str)> = images
        .iter()
        .map(|i| {
            (
                i.id.as_str(),
                i.tags.len(),
                i.containers,
                i.architecture.as_str(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("sha256:new01", 2, 2, "arm64"),
            ("sha256:dang01", 0, 0, ""),
            ("sha256:old01", 1, 1, "amd64"),
        ]
    );
    assert!(images[1].is_dangling());
    assert_eq!(images[0].size_bytes, 30);
    assert_eq!(images[0].created.timestamp(), 300);
}

#[test]
fn case_img_02_architecture_is_asked_once() {
    let engine = scripted(|r, s| match r.path().as_str() {
        "/images/json" => write(
            s,
            json(
                200,
                r#"[{"Id":"sha256:once02","RepoTags":["a:1"],"Created":1,"Size":1}]"#,
            ),
        ),
        "/containers/json?all=1" => write(s, json(200, "[]")),
        _ => write(s, json(200, r#"{"Architecture":"arm64"}"#)),
    });
    let client = images_client(&engine);
    for _ in 0..3 {
        let images = run(Images::list(&client, &target())).unwrap();
        assert_eq!(images[0].architecture, "arm64");
    }
    let inspects = engine
        .calls()
        .iter()
        .filter(|c| c.contains("once02/json"))
        .count();
    assert_eq!(inspects, 1);
}

fn pull_stream() -> Vec<u8> {
    let lines = [
        r#"{"status":"Pulling from library/redis","id":"7"}"#,
        r#"{"status":"Pulling fs layer","progressDetail":{},"id":"a1b2c3"}"#,
        r#"{"status":"Downloading","progressDetail":{"current":1048576,"total":4194304},"progress":"[=>   ]","id":"a1b2c3"}"#,
        r#"{"status":"Pull complete","progressDetail":{},"id":"a1b2c3"}"#,
        r#"{"status":"Digest: sha256:abcd"}"#,
        r#"{"status":"Status: Downloaded newer image for redis:7"}"#,
    ];
    lines
        .iter()
        .map(|l| format!("{l}\r\n"))
        .collect::<String>()
        .into_bytes()
}

#[test]
fn case_img_03_pull_progress_per_layer() {
    let body = pull_stream();
    let engine = scripted(move |r, s| {
        assert_eq!(r.method, "POST");
        assert_eq!(r.path(), "/images/create?fromImage=redis&tag=7");
        write(s, chunked_head(&[("Content-Type", "application/json")]));
        for piece in body.chunks(5) {
            write(s, chunk(piece));
        }
        write(s, END_CHUNK.to_vec());
    });
    let rx = run(Images::pull(&images_client(&engine), &target(), "redis:7")).unwrap();
    let progress = ok_items(&rx);
    type Row<'a> = (Option<&'a str>, &'a str, Option<i64>, Option<i64>);
    let rows: Vec<Row> = progress
        .iter()
        .map(|p| {
            (
                p.layer.as_deref(),
                p.status.as_str(),
                p.current_bytes,
                p.total_bytes,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (None, "Pulling from library/redis", None, None),
            (Some("a1b2c3"), "Pulling fs layer", None, None),
            (Some("a1b2c3"), "Downloading", Some(1048576), Some(4194304)),
            (Some("a1b2c3"), "Pull complete", None, None),
            (None, "Digest: sha256:abcd", None, None),
            (
                None,
                "Status: Downloaded newer image for redis:7",
                None,
                None
            ),
        ]
    );
}

#[test]
fn case_img_04_error_inside_the_pull_stream() {
    let engine = scripted(|_, s| {
        let body = b"{\"status\":\"Pulling from library/nope\",\"id\":\"1\"}\r\n{\"error\":\"manifest for nope:1 not found: manifest unknown\"}\r\n";
        write(
            s,
            response(200, &[("Content-Type", "application/json")], body),
        );
    });
    let rx = run(Images::pull(&images_client(&engine), &target(), "nope:1")).unwrap();
    let (progress, error) = collect(&rx);
    assert_eq!(progress.len(), 1, "the progress line before the error");
    let error = error.expect("the stream ends with an error");
    assert_eq!(error.code, ErrorCode::ImageNotFound);
    assert_eq!(
        error.message,
        "manifest for nope:1 not found: manifest unknown"
    );
    assert!(error.recovery.unwrap().contains("Private registries"));
    // Other errors keep their words and are plain command failures.
    let engine = scripted(|_, s| {
        write(
            s,
            response(
                200,
                &[],
                b"{\"error\":\"net/http: TLS handshake timeout\"}\r\n",
            ),
        );
    });
    let rx = run(Images::pull(&images_client(&engine), &target(), "redis")).unwrap();
    let error = rx.recv_blocking().unwrap().unwrap_err();
    assert_eq!(error.code, ErrorCode::CommandFailed);
    assert_eq!(error.message, "net/http: TLS handshake timeout");
    assert_eq!(
        engine.calls(),
        ["POST /images/create?fromImage=redis&tag=latest"]
    );
}

#[test]
fn case_img_05_refused_pull() {
    let engine = scripted(|_, s| {
        write(
            s,
            json(
                404,
                r#"{"message":"pull access denied for private/app, repository does not exist"}"#,
            ),
        )
    });
    let error = error_of(run(Images::pull(
        &images_client(&engine),
        &target(),
        "private/app:1",
    )));
    assert_eq!(error.code, ErrorCode::ImageNotFound);
    assert_eq!(
        error.message,
        "pull access denied for private/app, repository does not exist"
    );
    assert!(error
        .recovery
        .unwrap()
        .starts_with("Check the name and the tag."));
    let engine = scripted(|_, s| write(s, json(500, r#"{"message":"disk full"}"#)));
    let error = error_of(run(Images::pull(
        &images_client(&engine),
        &target(),
        "redis",
    )));
    assert_eq!(
        (error.code, error.message.as_str()),
        (ErrorCode::CommandFailed, "disk full")
    );
}

#[test]
fn case_img_06_invalid_reference() {
    let engine = scripted(|_, _| panic!("a bad name never reaches the engine"));
    let error = error_of(run(Images::pull(
        &images_client(&engine),
        &target(),
        "Not A Name",
    )));
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(error.message, "“Not A Name” is not a valid image name");
    assert_eq!(
        error.recovery.as_deref(),
        Some("Use a name like nginx:latest or ghcr.io/owner/app:1.0")
    );
}

#[test]
fn case_img_07_remove_errors_in_plain_words() {
    let engine = scripted(|r, s| match r.path().as_str() {
        p if p.contains("/missing") => {
            write(s, json(404, r#"{"message":"No such image: missing"}"#))
        }
        p if p.contains("/busy") => write(
            s,
            json(
                409,
                r#"{"message":"conflict: unable to delete abc (must be forced) - image is being used by stopped container 123"}"#,
            ),
        ),
        p if p.contains("/multi") => write(
            s,
            json(
                409,
                r#"{"message":"conflict: unable to delete abc (must be forced) - image is referenced in multiple repositories"}"#,
            ),
        ),
        _ => write(s, json(200, "[]")),
    });
    let client = images_client(&engine);
    let missing = error_of(run(Images::remove(&client, &target(), "missing", false)));
    assert_eq!(
        (missing.code, missing.message.as_str()),
        (ErrorCode::ImageNotFound, "Image missing not found")
    );
    assert_eq!(
        missing.recovery.as_deref(),
        Some("List the images to see what exists")
    );
    let busy = error_of(run(Images::remove(&client, &target(), "busy", false)));
    assert_eq!(
        (busy.code, busy.message.as_str()),
        (ErrorCode::InUse, "Image busy is in use by a container")
    );
    assert_eq!(
        busy.recovery.as_deref(),
        Some("Remove the container, or delete with force")
    );
    let forced = error_of(run(Images::remove(&client, &target(), "busy", true)));
    assert_eq!(
        forced.recovery.as_deref(),
        Some("Remove the container first")
    );
    let multi = error_of(run(Images::remove(&client, &target(), "multi", false)));
    assert!(multi.message.starts_with("Image multi has several tags: "));
    assert_eq!(
        multi.recovery.as_deref(),
        Some("Delete it by tag, or delete with force")
    );
    run(Images::remove(&client, &target(), "fine", true)).unwrap();
    assert!(engine
        .calls()
        .contains(&"DELETE /images/fine?force=1&noprune=0".to_string()));
}

#[test]
fn case_img_08_prune_filters_and_result() {
    let engine = scripted(|_, s| {
        write(
            s,
            json(
                200,
                r#"{"ImagesDeleted":[{"Untagged":"a:1"},{"Deleted":"sha256:111"},{"Deleted":"sha256:222"}],"SpaceReclaimed":4096}"#,
            ),
        )
    });
    let client = images_client(&engine);
    let result = run(Images::prune(&client, &target(), false)).unwrap();
    assert_eq!(result.deleted, ["a:1", "sha256:111", "sha256:222"]);
    assert_eq!(result.reclaimed_bytes, 4096);
    run(Images::prune(&client, &target(), true)).unwrap();
    let filters: Vec<String> = engine
        .calls()
        .iter()
        .map(|c| percent_decode(c.split("filters=").nth(1).unwrap()))
        .collect();
    assert_eq!(
        filters,
        [r#"{"dangling":["true"]}"#, r#"{"dangling":["false"]}"#]
    );
    // A prune with nothing to delete: the engine sends null.
    let engine =
        scripted(|_, s| write(s, json(200, r#"{"ImagesDeleted":null,"SpaceReclaimed":0}"#)));
    let empty = run(Images::prune(&images_client(&engine), &target(), true)).unwrap();
    assert_eq!((empty.deleted.len(), empty.reclaimed_bytes), (0, 0));
}

#[test]
fn case_img_09_scratch_containers() {
    let engine = scripted(|r, s| match (r.method.as_str(), r.path().as_str()) {
        ("POST", "/containers/create") => write(s, json(201, r#"{"Id":"scratch1"}"#)),
        ("POST", "/containers/scratch1/start") => write(s, response(204, &[], b"")),
        _ => write(s, response(204, &[], b"")),
    });
    let client = images_client(&engine);
    let files = run(Images::create_scratch(&client, &target(), "alpine:3.20")).unwrap();
    let shell = run(Images::start_scratch(&client, &target(), "alpine:3.20")).unwrap();
    assert_eq!((files.as_str(), shell.as_str()), ("scratch1", "scratch1"));
    run(Images::remove_scratch(&client, &target(), "scratch1"));
    let requests = engine.requests.lock().unwrap().clone();
    let bodies: Vec<serde_json::Value> = requests
        .iter()
        .filter(|r| r.path() == "/containers/create")
        .map(|r| serde_json::from_slice(&r.body).unwrap())
        .collect();
    assert_eq!(bodies[0]["Image"], "alpine:3.20");
    assert_eq!(bodies[0]["Cmd"], serde_json::json!(["true"]));
    assert_eq!(bodies[0]["Labels"][HELPER_LABEL], "image-files");
    assert_eq!(bodies[1]["Entrypoint"], serde_json::json!(["/bin/sh"]));
    assert_eq!(
        (bodies[1]["Tty"].as_bool(), bodies[1]["OpenStdin"].as_bool()),
        (Some(true), Some(true))
    );
    assert_eq!(bodies[1]["Labels"][HELPER_LABEL], "image");
    assert_eq!(
        engine.calls(),
        [
            "POST /containers/create",
            "POST /containers/create",
            "POST /containers/scratch1/start",
            "DELETE /containers/scratch1?force=1&v=1"
        ]
    );
}

#[test]
fn case_img_10_scratch_without_a_shell() {
    let engine = scripted(|r, s| match r.path().as_str() {
        "/containers/create" => write(s, json(201, r#"{"Id":"noshell"}"#)),
        p if p.ends_with("/start") => write(
            s,
            json(
                500,
                r#"{"message":"failed to create task: OCI runtime create failed: exec: \"/bin/sh\": stat /bin/sh: no such file or directory"}"#,
            ),
        ),
        _ => write(s, response(204, &[], b"")),
    });
    let error = error_of(run(Images::start_scratch(
        &images_client(&engine),
        &target(),
        "scratch:latest",
    )));
    assert_eq!(error.code, ErrorCode::CommandFailed);
    assert_eq!(
        error.message,
        "scratch:latest has no shell (/bin/sh), so it has no terminal"
    );
    assert_eq!(
        error.recovery.as_deref(),
        Some("Use the Files tab to look inside it")
    );
    assert_eq!(
        engine.calls().last().unwrap(),
        "DELETE /containers/noshell?force=1&v=1"
    );
}

#[test]
fn case_img_11_reference_grammar() {
    let ok = |text: &str| ImageReference::parse(text).unwrap_or_else(|| panic!("{text} parses"));
    assert_eq!(
        ok("nginx").pull_parameters(),
        ("nginx".into(), "latest".into())
    );
    assert_eq!(ok("nginx").to_string(), "nginx:latest");
    assert_eq!(ok("redis:7-alpine").pull_parameters().1, "7-alpine");
    assert_eq!(ok("ghcr.io/owner/app:1.0").repository, "ghcr.io/owner/app");
    assert_eq!(ok("localhost:5000/team/app").tag, None);
    assert_eq!(ok("localhost:5000/team/app:v1").tag.as_deref(), Some("v1"));
    let digest = format!("sha256:{}", "a".repeat(64));
    let by_digest = ok(&format!("nginx@{digest}"));
    assert_eq!(
        by_digest.pull_parameters(),
        ("nginx".into(), digest.clone())
    );
    assert_eq!(by_digest.to_string(), format!("nginx@{digest}"));
    assert_eq!(ok("a_b-d/e__f.g").repository, "a_b-d/e__f.g");
    for bad in [
        "",
        "  ",
        "Nginx",
        "nginx:",
        "nginx:tag with space",
        "a//b",
        "-a",
        "a-",
        "a___b",
        "nginx@sha256:abc",
        "ghcr.io:/x",
        "UPPER/case",
    ] {
        assert!(ImageReference::parse(bad).is_none(), "{bad:?} is refused");
    }
    assert_eq!(
        ok("nginx").docker_hub_repository(),
        Some(("library".into(), "nginx".into()))
    );
    assert_eq!(
        ok("grafana/grafana:11").docker_hub_repository(),
        Some(("grafana".into(), "grafana".into()))
    );
    assert_eq!(
        ok("docker.io/library/redis").docker_hub_repository(),
        Some(("library".into(), "redis".into()))
    );
    assert_eq!(ok("ghcr.io/owner/app").docker_hub_repository(), None);
    assert_eq!(ok("a/b/c").docker_hub_repository(), None);
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Docker Hub

fn hub_client(answers: Vec<DeskResult<HubResponse>>) -> (DockerImages, Arc<FakeHub>) {
    let hub = FakeHub::new(answers);
    let engine = scripted(|_, _| {});
    let images = DockerImages::with_static(engines(&engine), hub.clone());
    std::mem::forget(engine);
    (images, hub)
}

#[test]
fn case_hub_01_search_is_ranked() {
    let (client, hub) = hub_client(vec![FakeHub::ok(
        200,
        r#"{"results":[
            {"repo_name":"bitnami/redis","short_description":"Bitnami Redis","star_count":900,"is_official":false},
            {"repo_name":"redis-stack","short_description":"","star_count":50,"is_official":false},
            {"repo_name":"valkey","short_description":"A fork","star_count":3000,"is_official":true},
            {"repo_name":"redis","short_description":"The data platform","star_count":13000,"is_official":true},
            {"repo_name":"","short_description":"nameless","star_count":1}]}"#,
    )]);
    let found = run(Images::search(&client, "Redis ", 25)).unwrap();
    let names: Vec<&str> = found.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(names, ["redis", "valkey", "bitnami/redis", "redis-stack"]);
    assert_eq!(
        (
            found[0].stars,
            found[0].official,
            found[0].description.as_str()
        ),
        (13000, true, "The data platform")
    );
    assert_eq!(
        hub.urls.lock().unwrap()[0],
        "https://hub.docker.com/v2/search/repositories/?query=Redis%20&page_size=25"
    );
}

#[test]
fn case_hub_02_tags_keep_linux_platforms() {
    let (client, hub) = hub_client(vec![FakeHub::ok(
        200,
        r#"{"results":[
            {"name":"1.27","last_updated":"2026-12-01T10:00:00.123456Z","images":[
                {"os":"linux","architecture":"arm64","variant":"v8"},{"os":"linux","architecture":"amd64"},
                {"os":"linux","architecture":"amd64"},{"os":"windows","architecture":"amd64"},{"os":"unknown","architecture":"unknown"}]},
            {"name":"old","last_updated":null,"images":null}]}"#,
    )]);
    let tags = run(Images::tags(&client, "nginx")).unwrap();
    assert_eq!(tags.len(), 2);
    assert_eq!(tags[0].name, "1.27");
    assert_eq!(tags[0].platforms, ["linux/arm64/v8", "linux/amd64"]);
    assert_eq!(
        tags[0].last_updated.unwrap().to_rfc3339(),
        "2026-12-01T10:00:00.123456+00:00"
    );
    assert_eq!((tags[1].last_updated, tags[1].platforms.len()), (None, 0));
    assert_eq!(
        hub.urls.lock().unwrap()[0],
        "https://hub.docker.com/v2/namespaces/library/repositories/nginx/tags?page_size=50&ordering=last_updated"
    );
}

#[test]
fn case_hub_03_hub_failures_in_plain_words() {
    let failing = |answer: DeskResult<HubResponse>| {
        let (client, _) = hub_client(vec![answer]);
        error_of(run(Images::search(&client, "x", 5)))
    };
    let limited = failing(FakeHub::ok(429, "{}"));
    assert_eq!(limited.message, "Docker Hub is limiting requests");
    assert_eq!(
        limited.recovery.as_deref(),
        Some("Wait a minute and try again")
    );
    let down = failing(FakeHub::ok(503, ""));
    assert_eq!(down.message, "Docker Hub answered with HTTP 503");
    assert_eq!(
        down.recovery.as_deref(),
        Some("Check the internet connection; the images on the machine still work")
    );
    assert_eq!(
        failing(FakeHub::ok(200, "<html>")).message,
        "Docker Hub sent an answer this app cannot read"
    );
    let offline = failing(Err(DeskError::new(ErrorCode::Unknown, "dns")));
    assert_eq!(offline.message, "Docker Hub is not reachable");
    assert!(offline.recovery.is_some());
    let engine = scripted(|_, _| {});
    let client = DockerImages::with_static(engines(&engine), Arc::new(OfflineHub));
    assert_eq!(
        error_of(run(Images::tags(&client, "nginx"))).message,
        "Docker Hub is not reachable"
    );
}

#[test]
fn case_hub_04_other_registries_have_no_tags() {
    let (client, hub) = hub_client(vec![FakeHub::ok(404, "{}")]);
    assert!(run(Images::tags(&client, "ghcr.io/owner/app"))
        .unwrap()
        .is_empty());
    assert!(
        hub.urls.lock().unwrap().is_empty(),
        "no request for another registry"
    );
    assert!(run(Images::tags(&client, "nobody/nothing"))
        .unwrap()
        .is_empty());
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Upload

fn big_file(label: &str, size: usize) -> (std::path::PathBuf, Vec<u8>) {
    let bytes: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
    (temp_file(label, &bytes), bytes)
}

#[test]
fn case_upl_01_upload_sends_the_file_with_progress() {
    let (path, bytes) = big_file("upl01", 204_800);
    let engine = scripted(|_, s| write(s, response(200, &[], b"ok")));
    let mut seen: Vec<(i64, i64)> = Vec::new();
    let answer = run(engine.engine().upload(
        "POST",
        "/images/load?quiet=1",
        &path,
        Duration::from_secs(10),
        &mut |sent, total| seen.push((sent, total)),
    ))
    .unwrap();
    assert_eq!(
        (answer.head.status, answer.body.as_slice()),
        (200, b"ok".as_slice())
    );
    let request = engine
        .requests
        .lock()
        .unwrap()
        .iter()
        .find(|r| r.method == "POST")
        .cloned()
        .unwrap();
    assert!(request.head.contains("Content-Length: 204800"));
    assert!(request.head.contains("Content-Type: application/x-tar"));
    assert_eq!(request.body, bytes);
    assert_eq!(seen.first(), Some(&(0, 204_800)));
    assert_eq!(seen.last(), Some(&(204_800, 204_800)));
    assert!(seen.windows(2).all(|w| w[0].0 <= w[1].0));
    assert!(seen.len() >= 4, "progress comes in pieces: {seen:?}");
    let _ = std::fs::remove_file(path);
}

fn manifest_tar(tags: &[&str]) -> Vec<u8> {
    let manifest =
        serde_json::json!([{ "Config": "blobs/sha256/abc", "RepoTags": tags, "Layers": [] }]);
    tar(&[file("manifest.json", manifest.to_string().as_bytes())])
}

#[test]
fn case_upl_02_load_reports_what_it_made() {
    let path = temp_file("upl02", &manifest_tar(&["redis:7"]));
    let engine = scripted(|_, s| {
        write(s, response(200, &[("Content-Type", "application/json")], b"{\"stream\":\"Loaded image: redis:7\\n\"}\n{\"stream\":\"Loaded image ID: sha256:abc\\n\"}\n"))
    });
    let rx = run(Images::load(&images_client(&engine), &target(), &path)).unwrap();
    let items = ok_items(&rx);
    let size = std::fs::metadata(&path).unwrap().len() as i64;
    let last = items.last().unwrap();
    assert_eq!(
        last.made.as_deref(),
        Some(&["redis:7".to_string(), "sha256:abc".to_string()][..])
    );
    assert_eq!((last.sent_bytes, last.total_bytes), (size, size));
    assert!(last.is_done());
    assert!(items[..items.len() - 1]
        .iter()
        .all(|p| p.made.is_none() && p.total_bytes == size));
    assert!(items.len() >= 2, "an upload message before the last one");
    assert_eq!(engine.calls(), ["POST /images/load?quiet=1"]);
    let _ = std::fs::remove_file(path);
}

#[test]
fn case_upl_03_load_error_inside_a_200_answer() {
    let path = temp_file("upl03", b"not a tar");
    let engine = scripted(|_, s| {
        write(s, response(200, &[], b"{\"errorDetail\":{\"message\":\"unexpected EOF\"},\"error\":\"unexpected EOF\"}\n"))
    });
    let rx = run(Images::load(&images_client(&engine), &target(), &path)).unwrap();
    let (progress, error) = collect(&rx);
    assert!(progress.iter().all(|p| p.made.is_none()));
    let error = error.expect("the stream ends with an error");
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(
        error.message,
        "Docker could not load this file: unexpected EOF"
    );
    assert_eq!(
        error.recovery.as_deref(),
        Some("Choose an archive made by docker save")
    );
    let _ = std::fs::remove_file(path);
}

#[test]
fn case_upl_04_early_answer_beats_a_broken_pipe() {
    let path = std::env::temp_dir().join(format!("deskres-{}-early.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            std::thread::spawn(move || {
                let Some(request) = read_head_only(&mut stream) else {
                    return;
                };
                if request.starts_with("GET /version") {
                    let _ = stream.write_all(&json(200, &golden("version.json")));
                    return;
                }
                let _ = stream.write_all(&json(413, r#"{"message":"archive too large"}"#));
                std::thread::sleep(Duration::from_millis(300));
            });
        }
    });
    let (file, _) = big_file("upl04", 6_000_000);
    let engine = desk_core::docker::http::DockerEngine::new(Arc::new(
        desk_core::docker::transport::UnixTransport::new(&path),
    ));
    let answer = run(engine.upload(
        "POST",
        "/images/load",
        &file,
        Duration::from_secs(10),
        &mut |_, _| {},
    ))
    .unwrap();
    assert_eq!(answer.head.status, 413);
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(file);
}

fn read_head_only(stream: &mut UnixStream) -> Option<String> {
    use std::io::Read;
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).ok()? != 1 {
            return None;
        }
        buf.push(byte[0]);
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

#[test]
fn case_upl_05_missing_file() {
    let engine = scripted(|_, _| panic!("no request for a missing file"));
    let rx = run(Images::load(
        &images_client(&engine),
        &target(),
        std::path::Path::new("/nonexistent/image.tar"),
    ))
    .unwrap();
    let error = rx.recv_blocking().unwrap().unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert!(
        error
            .message
            .starts_with("Cannot read /nonexistent/image.tar"),
        "{}",
        error.message
    );
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Volumes

fn volumes_client(engine: &Scripted) -> DockerVolumes {
    DockerVolumes::with_static(engines(engine))
}

#[test]
fn case_vol_01_list_with_sizes_and_users() {
    let engine = scripted(|r, s| match r.path().as_str() {
        "/volumes" => write(
            s,
            json(
                200,
                r#"{"Volumes":[
                    {"Name":"zeta","Driver":"local","Mountpoint":"/v/zeta","CreatedAt":"2026-12-01T10:00:00Z","Labels":null},
                    {"Name":"shop_db","Driver":"local","Mountpoint":"/v/shop_db","CreatedAt":"2026-12-02T10:00:00.5Z",
                     "Labels":{"com.docker.compose.project":"shop"}}]}"#,
            ),
        ),
        "/system/df?type=volume" => write(
            s,
            json(
                200,
                r#"{"Volumes":[{"Name":"shop_db","UsageData":{"Size":4096,"RefCount":2}},{"Name":"zeta","UsageData":{"Size":-1}}]}"#,
            ),
        ),
        "/containers/json?all=true" => write(
            s,
            json(
                200,
                r#"[{"Id":"1234567890abcdef","Names":["/shop-web-1"],"Mounts":[{"Type":"volume","Name":"shop_db"},{"Type":"bind","Name":"zeta"}]},
                    {"Id":"fedcba0987654321","Names":[],"Mounts":[{"Type":"volume","Name":"shop_db"},{"Type":"volume","Name":"shop_db"}]},
                    {"Id":"x","Names":["/aaa"],"Mounts":[{"Type":"volume","Name":"shop_db"}]}]"#,
            ),
        ),
        _ => write(s, json(404, "{}")),
    });
    let volumes = run(Volumes::list(&volumes_client(&engine), &target())).unwrap();
    assert_eq!(
        volumes.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(),
        ["shop_db", "zeta"]
    );
    let shop = &volumes[0];
    assert_eq!(shop.size_bytes, Some(4096));
    assert_eq!(shop.used_by, ["aaa", "fedcba098765", "shop-web-1"]);
    assert_eq!(shop.compose_project(), Some("shop"));
    assert_eq!(shop.created.to_rfc3339(), "2026-12-02T10:00:00.500+00:00");
    let zeta = &volumes[1];
    assert_eq!(
        (zeta.size_bytes, zeta.used_by.len(), zeta.driver.as_str()),
        (None, 0, "local")
    );
}

#[test]
fn case_vol_02_create() {
    let engine = scripted(|_, s| {
        write(
            s,
            json(
                201,
                r#"{"Name":"data","Driver":"local","Mountpoint":"/v/data","CreatedAt":"2026-12-05T08:00:00Z","Labels":{}}"#,
            ),
        )
    });
    let volume = run(Volumes::create(&volumes_client(&engine), &target(), "data")).unwrap();
    assert_eq!(
        (
            volume.name.as_str(),
            volume.size_bytes,
            volume.used_by.len()
        ),
        ("data", Some(0), 0)
    );
    let request = engine
        .requests
        .lock()
        .unwrap()
        .iter()
        .find(|r| r.method == "POST")
        .cloned()
        .unwrap();
    assert_eq!(request.path(), "/volumes/create");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&request.body).unwrap(),
        serde_json::json!({"Name":"data"})
    );
}

#[test]
fn case_vol_03_remove_in_use_names_the_containers() {
    let engine = scripted(|r, s| match (r.method.as_str(), r.path().as_str()) {
        ("DELETE", _) => write(
            s,
            json(
                409,
                r#"{"message":"remove busy: volume is in use - [abc]"}"#,
            ),
        ),
        (_, "/containers/json?all=true") => write(
            s,
            json(
                200,
                r#"[{"Id":"abc","Names":["/web"],"Mounts":[{"Type":"volume","Name":"busy"}]},{"Id":"def","Names":["/db"],"Mounts":[{"Type":"volume","Name":"busy"}]}]"#,
            ),
        ),
        _ => write(s, json(404, "{}")),
    });
    let error = error_of(run(Volumes::remove(
        &volumes_client(&engine),
        &target(),
        "busy",
        false,
    )));
    assert_eq!(
        (error.code, error.message.as_str()),
        (ErrorCode::InUse, "Volume busy is in use by db, web")
    );
    assert_eq!(
        error.recovery.as_deref(),
        Some("Stop and remove those containers, or remove with --force")
    );
    assert_eq!(engine.calls()[0], "DELETE /volumes/busy");
}

#[test]
fn case_vol_04_remove_missing() {
    let engine = scripted(|_, s| write(s, json(404, r#"{"message":"get gone: no such volume"}"#)));
    let client = volumes_client(&engine);
    let error = error_of(run(Volumes::remove(&client, &target(), "gone", true)));
    assert_eq!(
        (error.code, error.message.as_str()),
        (ErrorCode::VolumeNotFound, "Volume gone not found")
    );
    assert_eq!(
        error.recovery.as_deref(),
        Some("Check the name in the list of volumes")
    );
    assert_eq!(engine.calls(), ["DELETE /volumes/gone?force=true"]);
}

#[test]
fn case_vol_05_prune_unused_names_too() {
    let engine = scripted(|_, s| {
        write(
            s,
            json(200, r#"{"VolumesDeleted":["a","b"],"SpaceReclaimed":8192}"#),
        )
    });
    let result = run(Volumes::prune(&volumes_client(&engine), &target())).unwrap();
    assert_eq!(
        (result.deleted, result.reclaimed_bytes),
        (vec!["a".to_string(), "b".to_string()], 8192)
    );
    let call = engine.calls()[0].clone();
    assert_eq!(
        percent_decode(call.split("filters=").nth(1).unwrap()),
        r#"{"all":["true"]}"#
    );
    let engine = scripted(|_, s| {
        write(
            s,
            json(200, r#"{"VolumesDeleted":null,"SpaceReclaimed":0}"#),
        )
    });
    assert!(run(Volumes::prune(&volumes_client(&engine), &target()))
        .unwrap()
        .deleted
        .is_empty());
}

fn helper_engine() -> Scripted {
    scripted(|r, s| match (r.method.as_str(), r.path().as_str()) {
        ("GET", "/images/json") => write(
            s,
            json(
                200,
                r#"[{"RepoTags":["nginx:1"]},{"RepoTags":["<none>:<none>"]},{"RepoTags":["busybox:1.36"]}]"#,
            ),
        ),
        ("POST", "/containers/create") => write(s, json(201, r#"{"Id":"helper1"}"#)),
        ("PUT", _) => write(s, response(200, &[], b"")),
        _ => write(s, response(204, &[], b"")),
    })
}

#[test]
fn case_vol_06_helper_container() {
    let engine = helper_engine();
    let client = volumes_client(&engine);
    let id = run(Volumes::open_helper(&client, &target(), "shop_db")).unwrap();
    assert_eq!(id, "helper1");
    run(Volumes::close_helper(&client, &target(), &id));
    let create = engine
        .requests
        .lock()
        .unwrap()
        .iter()
        .find(|r| r.path() == "/containers/create")
        .cloned()
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&create.body).unwrap();
    assert_eq!(
        body["Image"], "busybox:1.36",
        "a small image the machine has"
    );
    assert_eq!(
        body["HostConfig"]["Binds"],
        serde_json::json!(["shop_db:/volume"])
    );
    assert_eq!(body["Labels"][HELPER_LABEL], "volume");
    assert_eq!(
        engine.calls(),
        [
            "GET /images/json",
            "POST /containers/create",
            "DELETE /containers/helper1?force=1&v=0"
        ],
        "never started"
    );
}

#[test]
fn case_vol_07_helper_pulls_busybox_when_needed() {
    let engine = scripted(|r, s| match (r.method.as_str(), r.path().as_str()) {
        ("GET", "/images/json") => write(s, json(200, "[]")),
        ("POST", p) if p.starts_with("/images/create") => write(
            s,
            response(200, &[], b"{\"status\":\"Pull complete\",\"id\":\"1\"}\r\n"),
        ),
        ("POST", "/containers/create") => write(s, json(201, r#"{"Id":"h2"}"#)),
        _ => write(s, response(204, &[], b"")),
    });
    let id = run(Volumes::open_helper(
        &volumes_client(&engine),
        &target(),
        "v",
    ))
    .unwrap();
    assert_eq!(id, "h2");
    assert_eq!(
        engine.calls()[1],
        "POST /images/create?fromImage=busybox&tag=latest"
    );
    let create = engine
        .requests
        .lock()
        .unwrap()
        .iter()
        .find(|r| r.path() == "/containers/create")
        .cloned()
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&create.body).unwrap();
    assert_eq!(body["Image"], "busybox:latest");
}

fn import_engine(put_status: u16) -> Scripted {
    scripted(move |r, s| match (r.method.as_str(), r.path().as_str()) {
        ("POST", "/volumes/create") => write(
            s,
            json(
                201,
                r#"{"Name":"imp","Driver":"local","Mountpoint":"/v/imp","CreatedAt":"2026-12-05T08:00:00Z"}"#,
            ),
        ),
        ("GET", "/images/json") => write(s, json(200, r#"[{"RepoTags":["alpine:3.20"]}]"#)),
        ("POST", "/containers/create") => write(s, json(201, r#"{"Id":"helper1"}"#)),
        ("PUT", _) if put_status == 200 => write(s, response(200, &[], b"")),
        ("PUT", _) => write(
            s,
            json(
                put_status,
                r#"{"message":"Error processing tar file(exit status 1): unexpected EOF"}"#,
            ),
        ),
        _ => write(s, response(204, &[], b"")),
    })
}

#[test]
fn case_vol_08_import_makes_a_volume() {
    let path = temp_file("vol08", &tar(&[file("data.txt", b"hello")]));
    let engine = import_engine(200);
    let rx = run(Volumes::import_archive(
        &volumes_client(&engine),
        &target(),
        "imp",
        &path,
    ))
    .unwrap();
    let items = ok_items(&rx);
    let last = items.last().unwrap();
    assert_eq!(last.made.as_deref(), Some(&["imp".to_string()][..]));
    assert_eq!(last.sent_bytes, last.total_bytes);
    assert!(items.len() >= 2);
    assert_eq!(
        engine.calls(),
        [
            "POST /volumes/create",
            "GET /images/json",
            "POST /containers/create",
            "PUT /containers/helper1/archive?path=/volume",
            "DELETE /containers/helper1?force=1&v=0",
        ]
    );
    let put = engine
        .requests
        .lock()
        .unwrap()
        .iter()
        .find(|r| r.method == "PUT")
        .cloned()
        .unwrap();
    assert_eq!(put.body, std::fs::read(&path).unwrap());
    let _ = std::fs::remove_file(path);
}

#[test]
fn case_vol_09_failed_import_cleans_up() {
    let path = temp_file("vol09", b"not a tar");
    let engine = import_engine(400);
    let rx = run(Volumes::import_archive(
        &volumes_client(&engine),
        &target(),
        "imp",
        &path,
    ))
    .unwrap();
    let error = collect(&rx).1.expect("the stream ends with an error");
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(
        error.message,
        "Docker could not unpack this file: Error processing tar file(exit status 1): unexpected EOF"
    );
    assert_eq!(error.recovery.as_deref(), Some("Choose a .tar archive"));
    eventually("the volume and the helper are removed", || {
        let calls = engine.calls();
        calls.contains(&"DELETE /volumes/imp?force=true".to_string())
            && calls.contains(&"DELETE /containers/helper1?force=1&v=0".to_string())
    });
    let _ = std::fs::remove_file(path);
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Networks

fn networks_client(engine: &Scripted) -> DockerNetworks {
    DockerNetworks::with_static(engines(engine))
}

fn network_json(id: &str, name: &str, containers: &[&str]) -> String {
    let attached: Vec<String> = containers
        .iter()
        .enumerate()
        .map(|(i, c)| format!(r#""ep{i}":{{"Name":"{c}"}}"#))
        .collect();
    format!(
        r#"{{"Id":"{id}","Name":"{name}","Driver":"bridge","Scope":"local","Created":"2026-12-01T10:00:00.123456789Z","Internal":false,
        "IPAM":{{"Config":[{{"Subnet":"fd00::/64"}},{{"Subnet":"172.20.0.0/16","Gateway":"172.20.0.1"}}]}},
        "Containers":{{{}}},"Labels":{{"a":"b"}}}}"#,
        attached.join(",")
    )
}

#[test]
fn case_net_01_list_inspects_each_network() {
    let engine = scripted(|r, s| match r.path().as_str() {
        "/networks" => write(s, json(200, r#"[{"Id":"n10"},{"Id":"n2"},{"Id":"gone"}]"#)),
        "/networks/n10" => write(s, json(200, &network_json("n10", "net10", &["web", "db"]))),
        "/networks/n2" => write(s, json(200, &network_json("n2", "net2", &[]))),
        _ => write(s, json(404, r#"{"message":"network gone not found"}"#)),
    });
    let networks = run(Networks::list(&networks_client(&engine), &target())).unwrap();
    assert_eq!(
        networks.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(),
        ["net2", "net10"]
    );
    let net10 = &networks[1];
    assert_eq!(net10.containers, ["db", "web"]);
    assert_eq!(
        (net10.subnet.as_deref(), net10.gateway.as_deref()),
        (Some("172.20.0.0/16"), Some("172.20.0.1"))
    );
    assert_eq!(net10.driver, "bridge");
    assert!(!net10.is_internal);
    assert_eq!(net10.labels.get("a").map(String::as_str), Some("b"));
    assert_eq!(net10.created.timestamp(), 1_796_119_200);
}

#[test]
fn case_net_02_create_body() {
    let engine = scripted(|r, s| match r.path().as_str() {
        "/networks/create" => write(s, json(201, r#"{"Id":"newid"}"#)),
        _ => write(s, json(200, &network_json("newid", "made", &[]))),
    });
    let client = networks_client(&engine);
    let mut spec = NetworkCreateSpec::new("made");
    spec.ipv6 = true;
    spec.subnet = Some("10.9.0.0/24".into());
    let made = run(Networks::create(&client, &target(), spec)).unwrap();
    assert_eq!(made.id, "newid");
    run(Networks::create(
        &client,
        &target(),
        NetworkCreateSpec::new("plain"),
    ))
    .unwrap();
    let bodies: Vec<serde_json::Value> = engine
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.path() == "/networks/create")
        .map(|r| serde_json::from_slice(&r.body).unwrap())
        .collect();
    assert_eq!(
        bodies[0],
        serde_json::json!({"Name":"made","Driver":"bridge","EnableIPv6":true,"IPAM":{"Config":[{"Subnet":"10.9.0.0/24"}]}})
    );
    assert_eq!(
        bodies[1],
        serde_json::json!({"Name":"plain","Driver":"bridge","EnableIPv6":false})
    );
}

#[test]
fn case_net_03_built_in_networks_stay() {
    let engine = scripted(|_, s| write(s, json(200, &network_json("abc", "bridge", &[]))));
    let client = networks_client(&engine);
    for name in ["bridge", "host", "none"] {
        let error = error_of(run(Networks::remove(&client, &target(), name)));
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.message,
            format!("\"{name}\" comes with Docker and cannot be removed")
        );
    }
    // By id: the inspect tells it is `bridge`.
    let error = error_of(run(Networks::remove(&client, &target(), "abc")));
    assert_eq!(
        error.message,
        "\"bridge\" comes with Docker and cannot be removed"
    );
    assert!(engine.calls().iter().all(|c| !c.starts_with("DELETE")));
}

#[test]
fn case_net_04_remove_in_use_names_the_containers() {
    let engine = scripted(|r, s| match r.method.as_str() {
        "DELETE" => write(
            s,
            json(
                403,
                r#"{"message":"error while removing network: network shop_default id 0123456789abcdef has active endpoints"}"#,
            ),
        ),
        _ => write(
            s,
            json(
                200,
                &network_json(
                    "0123456789abcdef",
                    "shop_default",
                    &["web-10", "web-2", "db", "cache", "queue"],
                ),
            ),
        ),
    });
    let error = error_of(run(Networks::remove(
        &networks_client(&engine),
        &target(),
        "shop_default",
    )));
    assert_eq!(error.code, ErrorCode::InUse);
    assert_eq!(
        error.message,
        "Network shop_default is in use by cache, db, queue and 2 more"
    );
    assert_eq!(
        error.recovery.as_deref(),
        Some("Stop or disconnect the containers on this network first")
    );
    assert!(!error.message.contains("0123456789abcdef"));
}

#[test]
fn case_net_05_prune() {
    let engine = scripted(|_, s| write(s, json(200, r#"{"NetworksDeleted":["old1","old2"]}"#)));
    let result = run(Networks::prune(&networks_client(&engine), &target())).unwrap();
    assert_eq!(
        (result.deleted, result.reclaimed_bytes),
        (vec!["old1".to_string(), "old2".to_string()], 0)
    );
    assert_eq!(engine.calls(), ["POST /networks/prune"]);
    let engine = scripted(|_, s| write(s, json(200, r#"{"NetworksDeleted":null}"#)));
    assert!(run(Networks::prune(&networks_client(&engine), &target()))
        .unwrap()
        .deleted
        .is_empty());
}

#[test]
fn case_net_06_missing_network() {
    let engine = scripted(|_, s| write(s, json(404, r#"{"message":"network nope not found"}"#)));
    let error = error_of(run(Networks::remove(
        &networks_client(&engine),
        &target(),
        "nope",
    )));
    assert_eq!(
        (error.code, error.message.as_str()),
        (ErrorCode::NetworkNotFound, "Network nope not found")
    );
    assert_eq!(
        error.recovery.as_deref(),
        Some("Check the name in the list of networks")
    );
}
