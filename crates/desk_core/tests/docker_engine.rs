//! Cases of `docs/test-cases-engine-docker.md`: the transport, the HTTP client, containers, logs and exec on scripted engines
//! (a real unix socket in a temp folder; never the owner's Docker).

mod common;

use common::*;
use desk_core::docker::containers::*;
use desk_core::docker::http::*;
use desk_core::docker::transport::{Transport, UnixTransport};
use desk_model::*;
use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn collect<T>(rx: EventStream<T>) -> Vec<DeskResult<T>> {
    run(async move {
        let mut items = Vec::new();
        while let Ok(item) = rx.recv().await {
            items.push(item);
        }
        items
    })
}

fn ok_items<T: std::fmt::Debug>(rx: EventStream<T>) -> Vec<T> {
    collect(rx)
        .into_iter()
        .map(|i| i.expect("stream item"))
        .collect()
}

fn unix_http(path: &std::path::Path) -> HttpClient {
    HttpClient::new(Arc::new(UnixTransport::new(path)))
}

// ------------------------------------------------------------------------------------------------------------------ transport

#[test]
fn case_transport_01_bytes_flow_both_ways() {
    let path = socket_path("t1");
    let listener = UnixListener::bind(&path).unwrap();
    std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut buf = [0u8; 16];
        let n = s.read(&mut buf).unwrap();
        s.write_all(&buf[..n]).unwrap();
        s.write_all(b"!").unwrap();
    });
    let transport = UnixTransport::new(&path);
    assert!(transport.describe().starts_with("unix://"));
    let stream = run(transport.connect()).unwrap();
    run(stream.send(b"ping")).unwrap();
    let mut got = Vec::new();
    while got.len() < 5 {
        got.extend(run(stream.receive()).unwrap().expect("bytes"));
    }
    assert_eq!(got, b"ping!");
    assert_eq!(run(stream.receive()).unwrap(), None);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn case_transport_02_missing_socket_is_docker_unreachable() {
    let path = socket_path("t2");
    let error = run(UnixTransport::new(&path).connect()).err().unwrap();
    assert_eq!(error.code, ErrorCode::DockerUnreachable);
    assert!(error.message.contains(path.to_str().unwrap()), "{error}");
    assert!(error.message.contains("no such file"), "{error}");
    // A socket that is not a Colima machine's never says "the machine" (fr2 F1).
    assert_eq!(
        error.recovery.as_deref(),
        Some("Docker is not running. Start Docker, then Try Again")
    );
}

#[test]
fn case_fr2_02_a_missing_socket_names_the_engine_not_the_machine() {
    let error = run(UnixTransport::new("/tmp/dkrs-none/.colima/default/docker.sock").connect())
        .err()
        .unwrap();
    assert_eq!(
        error.recovery.as_deref(),
        Some("Start the machine, then try again")
    );
    // Another engine's socket (the first-run explore: arcbox) names it and says what to do; a remote host is not a machine either.
    let error = run(UnixTransport::new("/tmp/dkrs-none/.arcbox/run/docker.sock").connect())
        .err()
        .unwrap();
    assert_eq!(
        error.recovery.as_deref(),
        Some("arcbox is not running. Open arcbox, then Try Again")
    );
    for words in [
        error.recovery.clone().unwrap(),
        desk_model::engine_names::unreachable_recovery("tcp://build-1:2376"),
    ] {
        assert!(!words.contains("machine"), "{words}");
    }
}

#[test]
fn case_transport_03_refused_socket_is_docker_unreachable() {
    let path = socket_path("t3");
    drop(UnixListener::bind(&path).unwrap()); // the file stays, nobody listens
    let error = run(UnixTransport::new(&path).connect()).err().unwrap();
    assert_eq!(error.code, ErrorCode::DockerUnreachable);
    assert!(error.message.contains("connection refused"), "{error}");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn case_transport_04_close_ends_a_pending_receive() {
    let path = socket_path("t4");
    let listener = UnixListener::bind(&path).unwrap();
    let held = std::thread::spawn(move || listener.accept().map(|(s, _)| s));
    let stream = run(UnixTransport::new(&path).connect()).unwrap();
    let closer = stream.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        closer.close();
        closer.close(); // idempotent
    });
    let started = Instant::now();
    assert_eq!(run(stream.receive()).unwrap(), None);
    assert!(started.elapsed() < Duration::from_secs(3));
    drop(held);
    let _ = std::fs::remove_file(&path);
}

// ------------------------------------------------------------------------------------------------------------------ http

#[test]
fn case_http_01_content_length_body() {
    let engine = scripted(|_, s| {
        s.write_all(&response(200, &[("X-Thing", "a")], b"hello"))
            .unwrap();
    });
    let reply = run(unix_http(&engine.path).send(&HttpRequest::new("GET", "/x"), None)).unwrap();
    assert_eq!(reply.head.status, 200);
    assert_eq!(reply.head.reason, "OK");
    assert_eq!(reply.head.headers.get("x-thing"), Some("a"));
    assert_eq!(reply.body, b"hello");
    let head = engine.requests.lock().unwrap()[0].head.clone();
    assert!(head.starts_with("GET /x HTTP/1.1\r\n"));
    assert!(head.contains("Host: docker\r\n") && head.contains("User-Agent: ColimaDesk\r\n"));
}

#[test]
fn case_http_02_chunked_body_split_anywhere() {
    let mut wire = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
    wire.extend(b"5;ext=1\r\nhello\r\n");
    wire.extend(chunk(b" world"));
    wire.extend(b"0\r\nTrailer: x\r\n\r\n");
    for step in [1usize, 2, 3, 7, wire.len()] {
        let mut parser = ResponseParser::new("GET");
        let mut body = Vec::new();
        let mut ended = false;
        for piece in wire.chunks(step) {
            for event in parser.feed(piece).unwrap() {
                match event {
                    Event::Body(b) => body.extend(b),
                    Event::End => ended = true,
                    Event::Head(h) => assert_eq!(h.status, 200),
                }
            }
        }
        assert!(ended && parser.is_done(), "step {step}");
        assert_eq!(body, b"hello world", "step {step}");
    }
    // A bad chunk size is an error, not a hang.
    let mut parser = ResponseParser::new("GET");
    let error = parser
        .feed(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n")
        .err()
        .unwrap();
    assert_eq!(error.code, ErrorCode::CommandFailed);
}

#[test]
fn case_http_03_read_until_close() {
    let engine = scripted(|_, s| {
        s.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nabc")
            .unwrap();
        s.write_all(b"def").unwrap();
    });
    let reply = run(unix_http(&engine.path).send(&HttpRequest::new("GET", "/x"), None)).unwrap();
    assert_eq!(reply.body, b"abcdef");
}

#[test]
fn case_http_04_silent_engine_times_out() {
    let engine = scripted(|_, s| {
        std::thread::sleep(Duration::from_secs(5));
        let _ = s.write_all(b"");
    });
    let client = unix_http(&engine.path).with_request_timeout(Duration::from_millis(300));
    let started = Instant::now();
    let error = run(client.send(&HttpRequest::new("GET", "/x"), None))
        .err()
        .unwrap();
    assert_eq!(error.code, ErrorCode::Timeout);
    assert!(error.message.contains("did not answer within"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(3));
    // A slow action may take longer than the client's limit.
    let slow = scripted(|_, s| {
        std::thread::sleep(Duration::from_millis(500));
        s.write_all(&response(204, &[], b"")).unwrap();
    });
    let client = unix_http(&slow.path).with_request_timeout(Duration::from_millis(200));
    let reply = run(client.send(
        &HttpRequest::new("POST", "/x"),
        Some(Duration::from_secs(5)),
    ))
    .unwrap();
    assert_eq!(reply.head.status, 204);
}

#[test]
fn case_http_05_cut_short_answer_is_a_closed_connection() {
    let engine = scripted(|_, s| {
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc")
            .unwrap();
    });
    let error = run(unix_http(&engine.path).send(&HttpRequest::new("GET", "/x"), None))
        .err()
        .unwrap();
    assert_eq!(error.code, ErrorCode::DockerUnreachable);
    assert!(error.message.contains("closed unexpectedly"), "{error}");
}

#[test]
fn case_http_06_upgrade_hands_over_the_stream() {
    let engine = scripted(|_, s| {
        s.write_all(b"HTTP/1.1 101 UPGRADED\r\nConnection: Upgrade\r\nUpgrade: tcp\r\n\r\nfirst")
            .unwrap();
        let mut buf = [0u8; 64];
        while let Ok(n) = s.read(&mut buf) {
            if n == 0 {
                break;
            }
            s.write_all(&buf[..n]).unwrap();
        }
    });
    let hijacked =
        run(unix_http(&engine.path).upgrade(&HttpRequest::new("POST", "/exec/x/start"))).unwrap();
    assert_eq!(hijacked.head.status, 101);
    assert_eq!(hijacked.initial, b"first");
    let head = engine.requests.lock().unwrap()[0].head.clone();
    assert!(head.contains("Connection: Upgrade\r\n") && head.contains("Upgrade: tcp\r\n"));
    run(hijacked.stream.send(b"echo me")).unwrap();
    assert_eq!(run(hijacked.stream.receive()).unwrap().unwrap(), b"echo me");
    hijacked.stream.close();
}

#[test]
fn case_http_07_refused_upgrade_reads_the_error() {
    let engine = scripted(|_, s| {
        s.write_all(&json(404, r#"{"message":"No such exec instance: zz"}"#))
            .unwrap();
    });
    let error = run(unix_http(&engine.path).upgrade(&HttpRequest::new("POST", "/exec/zz/start")))
        .err()
        .unwrap();
    assert!(
        error.message.contains("No such exec instance: zz"),
        "{error}"
    );
}

#[test]
fn case_http_08_dropping_a_stream_closes_the_connection() {
    let closed = Arc::new(AtomicBool::new(false));
    let flag = closed.clone();
    let engine = scripted(move |_, s| {
        s.write_all(&chunked_head(&[])).unwrap();
        s.write_all(&chunk(b"one")).unwrap();
        let mut buf = [0u8; 8];
        while let Ok(n) = s.read(&mut buf) {
            if n == 0 {
                break;
            }
        }
        flag.store(true, Ordering::SeqCst);
    });
    let mut response = run(unix_http(&engine.path).stream(&HttpRequest::new("GET", "/x"))).unwrap();
    assert_eq!(response.head.status, 200);
    assert_eq!(run(response.body.next()).unwrap().unwrap(), b"one");
    assert!(!closed.load(Ordering::SeqCst));
    drop(response);
    eventually("the server sees the close", || {
        closed.load(Ordering::SeqCst)
    });
}

#[test]
fn case_http_09_version_is_negotiated_once() {
    let engine = scripted(|_, _| {});
    let docker = engine.engine();
    assert_eq!(run(docker.negotiate()).unwrap(), ApiVersion(1, 44));
    assert_eq!(run(docker.negotiate()).unwrap(), ApiVersion(1, 44));
    assert_eq!(
        run(docker.path("/containers/json")).unwrap(),
        "/v1.44/containers/json"
    );
    assert_eq!(docker.version_requests(), 1);

    let old = scripted_with_version(&golden("version-old.json"), |_, _| {});
    assert_eq!(run(old.engine().negotiate()).unwrap(), ApiVersion(1, 43));

    let too_old =
        scripted_with_version(r#"{"ApiVersion":"1.30","MinAPIVersion":"1.12"}"#, |_, _| {});
    let error = run(too_old.engine().negotiate()).err().unwrap();
    assert_eq!(error.code, ErrorCode::CommandFailed);
    assert!(error.message.contains("not supported"), "{error}");
    assert_eq!(error.recovery.as_deref(), Some("Update Colima and Docker"));

    // A failure is not remembered: the next call asks again.
    let gone = socket_path("gone");
    let docker = DockerEngine::new(Arc::new(UnixTransport::new(&gone)));
    assert!(run(docker.negotiate()).is_err());
    assert!(run(docker.negotiate()).is_err());
    assert_eq!(docker.version_requests(), 2);
}

#[test]
fn case_http_10_engine_errors_become_plain_errors() {
    let engine = scripted(|r, s| {
        let (status, message) = match r.path().as_str() {
            "/e400" => (400, "bad parameter"),
            "/e403" => (403, "forbidden"),
            "/e404c" => (404, "No such container: x"),
            "/e404i" => (404, "No such image: x"),
            "/e404n" => (404, "network foo not found"),
            "/e404v" => (404, "get data: no such volume"),
            "/e409" => (409, "conflict"),
            "/e500" => (500, ""),
            _ => (200, ""),
        };
        s.write_all(&json(status, &format!(r#"{{"message":"{message}"}}"#)))
            .unwrap();
    });
    let docker = engine.engine();
    let code = |path: &str| {
        run(docker.send("GET", path, None, &[200], None))
            .err()
            .map(|e| (e.code, e.message))
            .unwrap()
    };
    assert_eq!(code("/e400").0, ErrorCode::InvalidInput);
    assert_eq!(code("/e403").0, ErrorCode::PermissionDenied);
    assert_eq!(code("/e404c").0, ErrorCode::ContainerNotFound);
    assert_eq!(code("/e404i").0, ErrorCode::ImageNotFound);
    assert_eq!(code("/e404n").0, ErrorCode::NetworkNotFound);
    assert_eq!(code("/e404v").0, ErrorCode::VolumeNotFound);
    assert_eq!(code("/e409").0, ErrorCode::InUse);
    let (c, m) = code("/e500");
    assert_eq!(c, ErrorCode::CommandFailed);
    assert_eq!(m, "Docker answered 500");
}

#[test]
fn case_http_11_not_found_ignores_words_in_the_name() {
    use desk_core::docker::errors::not_found_code;
    assert_eq!(
        not_found_code("No such container: volume-backup"),
        ErrorCode::ContainerNotFound
    );
    assert_eq!(
        not_found_code("No such container: image-cache"),
        ErrorCode::ContainerNotFound
    );
    assert_eq!(
        not_found_code("No such image: network-tools"),
        ErrorCode::ImageNotFound
    );
    assert_eq!(
        not_found_code("something odd"),
        ErrorCode::ContainerNotFound
    );
}

// ------------------------------------------------------------------------------------------------------------------ logs

fn golden_frames() -> Vec<u8> {
    golden("logs.txt")
        .lines()
        .flat_map(|line| {
            let (stream, text) = line.split_once('|').unwrap();
            frame(stream.parse().unwrap(), &format!("{text}\n"))
        })
        .collect()
}

#[test]
fn case_logs_01_multiplexed_logs_split_streams() {
    let frames = golden_frames();
    let cuts = vec![
        frames[..5].to_vec(),
        frames[5..60].to_vec(),
        frames[60..].to_vec(),
    ];
    let engine = scripted(move |_, s| {
        s.write_all(&chunked_head(&[(
            "Content-Type",
            "application/vnd.docker.multiplexed-stream",
        )]))
        .unwrap();
        for cut in &cuts {
            s.write_all(&chunk(cut)).unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
        s.write_all(END_CHUNK).unwrap();
    });
    let options = LogOptions {
        tail: Some(100),
        follow: false,
        since: None,
        timestamps: true,
    };
    let rx = run(Logs::container(
        &engine.client(),
        &Scripted::target(),
        "abc",
        options,
    ))
    .unwrap();
    let lines = ok_items(rx);
    assert_eq!(
        lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
        ["starting", "listening on 8080", "warning: slow disk"]
    );
    assert_eq!(
        lines.iter().map(|l| l.stream).collect::<Vec<_>>(),
        [LogStream::Stdout, LogStream::Stdout, LogStream::Stderr]
    );
    let t = lines[0].time.unwrap();
    assert_eq!(
        (t.timestamp(), t.timestamp_subsec_millis()),
        (1_796_457_600, 100)
    );
    assert_eq!(
        engine.calls(),
        ["GET /containers/abc/logs?follow=0&stdout=1&stderr=1&timestamps=1&tail=100"]
    );

    // The demuxer alone: a header cut in half, a payload cut in half, and a bad stream byte.
    let mut demuxer = MultiplexedDemuxer::new();
    let all = frame(1, "hello\n");
    assert!(demuxer.feed(&all[..3]).unwrap().is_empty());
    assert!(demuxer.feed(&all[3..10]).unwrap().is_empty());
    assert_eq!(demuxer.pending(), 10);
    assert_eq!(demuxer.feed(&all[10..]).unwrap().len(), 1);
    assert_eq!(demuxer.pending(), 0);
    assert!(demuxer.feed(&[9, 0, 0, 0, 0, 0, 0, 1, b'x']).is_err());
}

#[test]
fn case_logs_02_raw_logs_and_options() {
    let engine = scripted(|r, s| {
        if r.path().starts_with("/containers/gone") {
            s.write_all(&json(404, r#"{"message":"No such container: gone"}"#))
                .unwrap();
        } else {
            s.write_all(&response(
                200,
                &[("Content-Type", "application/vnd.docker.raw-stream")],
                b"2026-12-05T08:00:00Z one\r\n2026-12-05T08:00:01Z two",
            ))
            .unwrap();
        }
    });
    let since = chrono::DateTime::parse_from_rfc3339("2026-12-05T07:50:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let client = engine.client();
    let options = LogOptions {
        tail: None,
        follow: true,
        since: Some(since),
        timestamps: true,
    };
    let lines = ok_items(
        run(Logs::container(
            &client,
            &Scripted::target(),
            "tty",
            options,
        ))
        .unwrap(),
    );
    assert_eq!(
        lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
        ["one", "two"]
    );
    assert!(lines
        .iter()
        .all(|l| l.stream == LogStream::Stdout && l.time.is_some()));
    let plain = LogOptions {
        tail: Some(5),
        follow: false,
        since: None,
        timestamps: false,
    };
    let lines = ok_items(run(Logs::container(&client, &Scripted::target(), "tty", plain)).unwrap());
    assert_eq!(lines[0].text, "2026-12-05T08:00:00Z one");
    assert!(lines[0].time.is_none());
    assert_eq!(
        engine.calls(),
        [
            "GET /containers/tty/logs?follow=1&stdout=1&stderr=1&timestamps=1&tail=all&since=1796457000.000000000",
            "GET /containers/tty/logs?follow=0&stdout=1&stderr=1&timestamps=0&tail=5",
        ]
    );
}

#[test]
fn case_logs_03_dropping_the_receiver_closes_the_connection() {
    let closed = Arc::new(AtomicBool::new(false));
    let flag = closed.clone();
    let engine = scripted(move |_, s| {
        s.write_all(&chunked_head(&[(
            "Content-Type",
            "application/vnd.docker.multiplexed-stream",
        )]))
        .unwrap();
        s.write_all(&chunk(&frame(1, "2026-12-05T08:00:00Z hi\n")))
            .unwrap();
        let mut buf = [0u8; 8];
        while let Ok(n) = s.read(&mut buf) {
            if n == 0 {
                break;
            }
        }
        flag.store(true, Ordering::SeqCst);
    });
    let rx = run(Logs::container(
        &engine.client(),
        &Scripted::target(),
        "abc",
        LogOptions::default(),
    ))
    .unwrap();
    let first = run(rx.recv()).unwrap().unwrap();
    assert_eq!(first.text, "hi");
    drop(rx);
    eventually("the engine sees the close", || {
        closed.load(Ordering::SeqCst)
    });
}

#[test]
fn case_logs_04_missing_container_fails_the_call() {
    let engine = scripted(|_, s| {
        s.write_all(&json(404, r#"{"message":"No such container: gone"}"#))
            .unwrap();
    });
    let error = run(Logs::container(
        &engine.client(),
        &Scripted::target(),
        "gone",
        LogOptions::default(),
    ))
    .err()
    .unwrap();
    assert_eq!(error.code, ErrorCode::ContainerNotFound);
    assert_eq!(
        error.recovery.as_deref(),
        Some("List the containers to see their names")
    );
}

// ------------------------------------------------------------------------------------------------------------------ containers

fn golden_engine() -> Scripted {
    scripted(|r, s| {
        let path = r.path();
        let reply = if path.starts_with("/containers/json") {
            json(200, &golden("containers.json"))
        } else if path.starts_with("/containers/aaaaaaaaaaaa") {
            json(200, &golden("inspect.json"))
        } else if path.starts_with("/containers/cccc") {
            json(200, &golden("inspect-never-ran.json"))
        } else {
            json(
                404,
                &format!(r#"{{"message":"No such container: {path}"}}"#),
            )
        };
        s.write_all(&reply).unwrap();
    })
}

#[test]
fn case_containers_01_list_matches_the_golden_file() {
    let engine = golden_engine();
    let all = run(Containers::list(&engine.client(), &Scripted::target())).unwrap();
    assert_eq!(engine.calls(), ["GET /containers/json?all=1"]);
    assert_eq!(
        all.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["shop-web-1", "shop-db-1", "hello", "blog-app-1"]
    );
    let web = &all[0];
    assert_eq!(web.compose_project.as_deref(), Some("shop"));
    assert_eq!(web.compose_service.as_deref(), Some("web"));
    assert_eq!(all[2].compose_project, None);
    let (projects, loose) = ComposeProject::group(&all);
    assert_eq!(
        projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["blog", "shop"]
    );
    assert_eq!(projects[1].working_dir.as_deref(), Some("/work/shop"));
    assert_eq!(
        loose.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["hello"]
    );
    assert_eq!(
        (web.state, web.status.as_str()),
        (ContainerState::Running, "Up 2 hours")
    );
    assert_eq!(
        web.ports,
        vec![
            PortBinding {
                host_ip: Some("0.0.0.0".into()),
                host_port: Some(8080),
                container_port: 80,
                proto: "tcp".into()
            },
            PortBinding {
                host_ip: None,
                host_port: None,
                container_port: 443,
                proto: "tcp".into()
            },
        ]
    );
    assert_eq!(web.networks, ["bridge", "shop_default"]);
    assert_eq!(
        web.mounts,
        vec![
            ContainerMount {
                kind: "volume".into(),
                source: "shop_data".into(),
                destination: "/data".into(),
                read_only: false
            },
            ContainerMount {
                kind: "bind".into(),
                source: "/work/shop".into(),
                destination: "/srv".into(),
                read_only: true
            },
        ]
    );
    assert_eq!(web.created.timestamp(), 1_764_900_000);
    assert_eq!(web.health, ContainerHealth::None);
    assert_eq!(all[1].health, ContainerHealth::Healthy);
    assert_eq!(all[3].health, ContainerHealth::Unhealthy);
    assert_eq!(all[2].state, ContainerState::Exited);
}

#[test]
fn case_containers_02_inspect_matches_the_golden_file() {
    let engine = golden_engine();
    let client = engine.client();
    let target = Scripted::target();
    let d = run(Containers::inspect(&client, &target, "aaaaaaaaaaaa")).unwrap();
    assert_eq!(engine.calls(), ["GET /containers/aaaaaaaaaaaa/json"]);
    assert_eq!(
        (
            d.container.name.as_str(),
            d.container.restarts,
            d.container.health
        ),
        ("shop-web-1", 2, ContainerHealth::Healthy)
    );
    assert_eq!(d.command, ["nginx", "-g", "daemon off;"]);
    assert_eq!(d.entrypoint, ["/docker-entrypoint.sh"]);
    assert_eq!(d.env, ["A=1", "B=2"]);
    assert_eq!(
        (
            d.working_dir.as_str(),
            d.ip_address.as_deref(),
            d.restart_policy.as_str()
        ),
        ("/", Some("172.18.0.2"), "unless-stopped")
    );
    assert_eq!(
        d.container.ports,
        vec![PortBinding {
            host_ip: Some("0.0.0.0".into()),
            host_port: Some(8080),
            container_port: 80,
            proto: "tcp".into()
        }]
    );
    let started = d.started_at.unwrap();
    assert_eq!(
        (started.timestamp(), started.timestamp_subsec_millis()),
        (1_796_432_401, 500)
    );
    assert_eq!((d.finished_at, d.exit_code), (None, Some(0)));
    assert_eq!(d.container.compose_project.as_deref(), Some("shop"));

    let never = run(Containers::inspect(&client, &target, "cccc")).unwrap();
    assert_eq!((never.started_at, never.finished_at), (None, None));
    assert_eq!(
        (never.restart_policy.as_str(), never.container.state),
        ("no", ContainerState::Created)
    );

    let error = run(Containers::inspect(&client, &target, "zzzz"))
        .err()
        .unwrap();
    assert_eq!(error.code, ErrorCode::ContainerNotFound);
}

#[test]
fn case_containers_03_actions_send_the_matching_request() {
    let engine = scripted(|r, s| {
        let reply = match r.path().as_str() {
            "/containers/same/start" => response(304, &[], b""),
            "/containers/paused/stop" => json(409, r#"{"message":"Container is paused"}"#),
            "/containers/idle/stop" => json(409, r#"{"message":"container is not running"}"#),
            "/containers/gone/start" => json(404, r#"{"message":"No such container: gone"}"#),
            _ => response(204, &[], b""),
        };
        s.write_all(&reply).unwrap();
    });
    let client = engine.client();
    let target = Scripted::target();
    for action in [
        ContainerAction::Start,
        ContainerAction::Stop,
        ContainerAction::Restart,
        ContainerAction::Kill,
        ContainerAction::Pause,
        ContainerAction::Unpause,
    ] {
        run(Containers::act(&client, &target, "abc", action)).unwrap();
    }
    run(Containers::act(
        &client,
        &target,
        "same",
        ContainerAction::Start,
    ))
    .unwrap();
    run(Containers::kill_signal(&client, &target, "abc", "SIGHUP")).unwrap();
    assert_eq!(
        engine.calls(),
        [
            "POST /containers/abc/start",
            "POST /containers/abc/stop",
            "POST /containers/abc/restart",
            "POST /containers/abc/kill",
            "POST /containers/abc/pause",
            "POST /containers/abc/unpause",
            "POST /containers/same/start",
            "POST /containers/abc/kill?signal=SIGHUP",
        ]
    );
    let paused = run(Containers::act(
        &client,
        &target,
        "paused",
        ContainerAction::Stop,
    ))
    .err()
    .unwrap();
    assert_eq!(paused.code, ErrorCode::InUse);
    assert_eq!(
        paused.recovery.as_deref(),
        Some("Unpause the container first")
    );
    let idle = run(Containers::act(
        &client,
        &target,
        "idle",
        ContainerAction::Stop,
    ))
    .err()
    .unwrap();
    assert_eq!(idle.recovery.as_deref(), Some("Start the container first"));
    let gone = run(Containers::act(
        &client,
        &target,
        "gone",
        ContainerAction::Start,
    ))
    .err()
    .unwrap();
    assert_eq!(gone.code, ErrorCode::ContainerNotFound);
}

#[test]
fn case_containers_04_remove_forces_only_when_told() {
    let engine = scripted(|r, s| {
        let reply = if r.target.ends_with("force=1") {
            response(204, &[], b"")
        } else {
            json(409, r#"{"message":"cannot remove a running container"}"#)
        };
        s.write_all(&reply).unwrap();
    });
    let client = engine.client();
    let target = Scripted::target();
    run(Containers::remove(&client, &target, "abc", true)).unwrap();
    let error = run(Containers::remove(&client, &target, "abc", false))
        .err()
        .unwrap();
    assert_eq!(error.code, ErrorCode::InUse);
    assert_eq!(
        error.recovery.as_deref(),
        Some("Stop the container first, or force the removal")
    );
    assert_eq!(
        engine.calls(),
        [
            "DELETE /containers/abc?force=1",
            "DELETE /containers/abc?force=0"
        ]
    );
}

fn project_engine() -> Scripted {
    let list = serde_json::json!([
        {"Id":"web","Names":["/p-web"],"Image":"w","Created":300,"State":"exited","Status":"Exited","Labels":{
            "com.docker.compose.project":"p","com.docker.compose.service":"web","com.docker.compose.depends_on":"db:service_started:false"}},
        {"Id":"job","Names":["/p-job"],"Image":"j","Created":200,"State":"paused","Status":"Up (Paused)","Labels":{
            "com.docker.compose.project":"p","com.docker.compose.service":"job"}},
        {"Id":"db","Names":["/p-db"],"Image":"d","Created":100,"State":"running","Status":"Up","Labels":{
            "com.docker.compose.project":"p","com.docker.compose.service":"db"}},
        {"Id":"other","Names":["/o"],"Image":"o","Created":1,"State":"running","Status":"Up","Labels":{}}
    ])
    .to_string();
    scripted(move |r, s| {
        let reply = match (r.method.as_str(), r.path().as_str()) {
            ("GET", p) if p.starts_with("/containers/json") => json(200, &list),
            ("POST", "/containers/job/stop") => json(500, r#"{"message":"boom"}"#),
            _ => response(204, &[], b""),
        };
        s.write_all(&reply).unwrap();
    })
}

#[test]
fn case_containers_05_project_actions_follow_the_plan() {
    let engine = project_engine();
    let client = engine.client();
    let target = Scripted::target();

    let start = run(Containers::project_action(
        &client,
        &target,
        "p",
        ContainerAction::Start,
    ))
    .unwrap();
    let summary = |r: &Vec<ProjectMemberResult>| {
        r.iter()
            .map(|m| (m.id.clone(), m.outcome, m.performed.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        summary(&start),
        [
            ("db".into(), MemberOutcome::Skipped, None),
            ("job".into(), MemberOutcome::Done, Some("unpause".into())),
            ("web".into(), MemberOutcome::Done, None),
        ]
    );

    // Stop: dependents first; a member that fails is reported and the rest still run.
    let stop = run(Containers::project_action(
        &client,
        &target,
        "p",
        ContainerAction::Stop,
    ))
    .unwrap();
    assert_eq!(
        stop.iter()
            .map(|m| (m.id.as_str(), m.outcome))
            .collect::<Vec<_>>(),
        [
            ("web", MemberOutcome::Skipped),
            ("job", MemberOutcome::Failed),
            ("db", MemberOutcome::Done)
        ]
    );
    assert_eq!(stop[1].error.as_ref().unwrap().message, "boom");

    let removed = run(Containers::remove_project(&client, &target, "p", true)).unwrap();
    assert_eq!(
        removed.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        ["web", "job", "db"]
    );
    assert!(removed
        .iter()
        .all(|m| m.outcome == MemberOutcome::Done && m.action == "remove"));

    let calls: Vec<String> = engine
        .calls()
        .into_iter()
        .filter(|c| !c.starts_with("GET"))
        .collect();
    assert_eq!(
        calls,
        [
            "POST /containers/job/unpause",
            "POST /containers/web/start",
            "POST /containers/job/stop",
            "POST /containers/db/stop",
            "DELETE /containers/web?force=1",
            "DELETE /containers/job?force=1",
            "DELETE /containers/db?force=1",
        ]
    );

    let missing = run(Containers::project_action(
        &client,
        &target,
        "nope",
        ContainerAction::Start,
    ))
    .err()
    .unwrap();
    assert_eq!(missing.code, ErrorCode::ContainerNotFound);
    assert_eq!(missing.message, "No Compose project named nope");
}

#[test]
fn case_containers_06_events_match_the_golden_file() {
    let events = golden("events.ndjson");
    let engine = scripted(move |_, s| {
        s.write_all(&chunked_head(&[])).unwrap();
        let bytes = events.as_bytes();
        // Cut in the middle of a line.
        s.write_all(&chunk(&bytes[..40])).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        s.write_all(&chunk(&bytes[40..])).unwrap();
        s.write_all(END_CHUNK).unwrap();
    });
    let rx = run(Containers::events(&engine.client(), &Scripted::target())).unwrap();
    let events = ok_items(rx);
    assert_eq!(engine.calls(), ["GET /events"]);
    assert_eq!(events.len(), 3, "{events:?}");
    assert_eq!(
        (
            events[0].kind.as_str(),
            events[0].action.as_str(),
            events[0].id.as_str()
        ),
        ("container", "start", "aaaa")
    );
    assert_eq!(
        (
            events[0].time.timestamp(),
            events[0].time.timestamp_subsec_nanos()
        ),
        (1_796_457_600, 123_456_789)
    );
    assert_eq!(events[1].action, "exec_start: sh");
    assert_eq!(events[1].time.timestamp(), 1_796_457_601);
    assert_eq!(
        (events[2].kind.as_str(), events[2].id.as_str()),
        ("image", "nginx:1.27")
    );
}

fn progress_line(json: &str) -> Vec<u8> {
    format!("{json}\r\n").into_bytes()
}

#[test]
fn case_containers_07_create_pulls_then_creates() {
    let engine = scripted(|r, s| {
        let reply = match (r.method.as_str(), r.path().as_str()) {
            ("GET", "/images/nginx:1.27/json") => {
                json(404, r#"{"message":"No such image: nginx:1.27"}"#)
            }
            ("POST", "/images/create?fromImage=nginx&tag=1.27&platform=linux/amd64") => {
                let mut out = chunked_head(&[]);
                let lines = [
                    progress_line(r#"{"status":"Pulling from library/nginx","id":"1.27"}"#),
                    progress_line(r#"{"status":"Downloading","id":"aaa","progressDetail":{"current":10,"total":100}}"#),
                    progress_line(r#"{"status":"Pull complete","id":"aaa","progressDetail":{}}"#),
                ]
                .concat();
                // Cut a line in two.
                out.extend(chunk(&lines[..30]));
                out.extend(chunk(&lines[30..]));
                out.extend(END_CHUNK);
                out
            }
            ("POST", "/containers/create?name=web&platform=linux/amd64") => {
                json(201, r#"{"Id":"abc123"}"#)
            }
            _ => json(500, r#"{"message":"unexpected"}"#),
        };
        s.write_all(&reply).unwrap();
    });
    let mut spec = ContainerCreateSpec::new("nginx:1.27");
    spec.name = Some("web".into());
    spec.platform = Some("linux/amd64".into());
    spec.ports = vec![PortMapping {
        host_port: 8080,
        container_port: 80,
        proto: "tcp".into(),
    }];
    let steps = ok_items(
        run(Containers::create(
            &engine.client(),
            &Scripted::target(),
            spec,
        ))
        .unwrap(),
    );
    assert_eq!(
        steps,
        vec![
            ContainerCreateStep::Pulling(PullProgress::status("Pulling from library/nginx")),
            ContainerCreateStep::Pulling(PullProgress {
                layer: Some("aaa".into()),
                status: "Downloading".into(),
                current_bytes: Some(10),
                total_bytes: Some(100)
            }),
            ContainerCreateStep::Pulling(PullProgress {
                layer: Some("aaa".into()),
                status: "Pull complete".into(),
                current_bytes: None,
                total_bytes: None
            }),
            ContainerCreateStep::Creating,
            ContainerCreateStep::Created {
                id: "abc123".into()
            },
        ]
    );
    let body: serde_json::Value = {
        let requests = engine.requests.lock().unwrap();
        serde_json::from_slice(&requests.last().unwrap().body).unwrap()
    };
    assert_eq!(body["Image"], "nginx:1.27");
    assert_eq!(
        body["HostConfig"]["PortBindings"]["80/tcp"][0]["HostPort"],
        "8080"
    );
}

#[test]
fn case_containers_08_taken_name_is_in_use() {
    let engine = scripted(|r, s| {
        let reply = if r.method == "GET" {
            json(200, "{}")
        } else {
            json(
                409,
                r#"{"message":"Conflict. The container name \"/web\" is already in use"}"#,
            )
        };
        s.write_all(&reply).unwrap();
    });
    let mut spec = ContainerCreateSpec::new("nginx");
    spec.name = Some("web".into());
    let items = collect(
        run(Containers::create(
            &engine.client(),
            &Scripted::target(),
            spec,
        ))
        .unwrap(),
    );
    let error = items.last().unwrap().as_ref().err().unwrap();
    assert_eq!(error.code, ErrorCode::InUse);
    assert_eq!(error.message, "A container named web already exists");
    assert_eq!(
        error.recovery.as_deref(),
        Some("Pick another name, or leave it empty")
    );

    // A pull that reports an error inside the stream.
    let engine = scripted(|r, s| {
        let reply = if r.method == "GET" {
            json(404, r#"{"message":"No such image: nope"}"#)
        } else {
            let mut out = chunked_head(&[]);
            out.extend(chunk(&progress_line(
                r#"{"error":"pull access denied for nope, repository does not exist"}"#,
            )));
            out.extend(END_CHUNK);
            out
        };
        s.write_all(&reply).unwrap();
    });
    let items = collect(
        run(Containers::create(
            &engine.client(),
            &Scripted::target(),
            ContainerCreateSpec::new("nope"),
        ))
        .unwrap(),
    );
    let error = items.last().unwrap().as_ref().err().unwrap();
    assert_eq!(error.code, ErrorCode::ImageNotFound);
    assert!(error
        .recovery
        .as_deref()
        .unwrap()
        .starts_with("Check the name and the tag"));
}

#[test]
fn case_containers_09_pull_parameters() {
    let p = |s: &str| pull_parameters(s);
    assert_eq!(p("nginx"), Some(("nginx".into(), "latest".into())));
    assert_eq!(
        p("nginx:1.27-alpine"),
        Some(("nginx".into(), "1.27-alpine".into()))
    );
    assert_eq!(
        p("ghcr.io/owner/app:1.0"),
        Some(("ghcr.io/owner/app".into(), "1.0".into()))
    );
    assert_eq!(
        p("localhost:5000/team/x"),
        Some(("localhost:5000/team/x".into(), "latest".into()))
    );
    let digest = format!("sha256:{}", "a".repeat(64));
    assert_eq!(
        p(&format!("nginx@{digest}")),
        Some(("nginx".into(), digest.clone()))
    );
    assert_eq!(
        p(&format!("nginx:1.0@{digest}")),
        Some(("nginx".into(), digest))
    );
    for bad in [
        "",
        "  ",
        "Nginx",
        "a b",
        "nginx:",
        "nginx:-x",
        "a//b",
        "nginx@sha256:xyz",
        "-nginx",
    ] {
        assert_eq!(p(bad), None, "{bad:?}");
    }
}

#[test]
fn case_containers_10_create_body() {
    let mut spec = ContainerCreateSpec::new("redis:7");
    spec.ports = vec![
        PortMapping {
            host_port: 6380,
            container_port: 6379,
            proto: "tcp".into(),
        },
        PortMapping {
            host_port: 53,
            container_port: 53,
            proto: "udp".into(),
        },
    ];
    spec.binds = vec![
        Bind {
            source: "/data".into(),
            target: "/d".into(),
            read_only: false,
        },
        Bind {
            source: "/etc/x".into(),
            target: "/x".into(),
            read_only: true,
        },
    ];
    spec.env = vec!["A=1".into()];
    spec.restart_policy = "always".into();
    spec.auto_remove = true;
    spec.working_dir = Some("/w".into());
    let body = create_body(&spec);
    assert_eq!(body["Image"], "redis:7");
    assert_eq!(body["Env"][0], "A=1");
    assert_eq!(body["WorkingDir"], "/w");
    assert!(body["ExposedPorts"]["6379/tcp"].is_object());
    assert_eq!(
        body["HostConfig"]["PortBindings"]["6379/tcp"][0]["HostPort"],
        "6380"
    );
    assert_eq!(
        body["HostConfig"]["PortBindings"]["53/udp"][0]["HostPort"],
        "53"
    );
    assert_eq!(
        body["HostConfig"]["Binds"],
        serde_json::json!(["/data:/d", "/etc/x:/x:ro"])
    );
    // Docker refuses AutoRemove with a restart policy: auto-remove wins.
    assert_eq!(body["HostConfig"]["AutoRemove"], true);
    assert_eq!(body["HostConfig"]["RestartPolicy"]["Name"], "no");
    // Only what the spec sets.
    let bare = create_body(&ContainerCreateSpec::new("alpine"));
    assert!(
        bare.get("Env").is_none()
            && bare.get("Cmd").is_none()
            && bare.get("ExposedPorts").is_none()
    );
    assert!(bare["HostConfig"].get("Binds").is_none());

    assert_eq!(
        port_mappings(&[
            "80/tcp".into(),
            "53/udp".into(),
            "x/tcp".into(),
            "8080".into()
        ])
        .iter()
        .map(|m| (m.container_port, m.proto.as_str()))
        .collect::<Vec<_>>(),
        [(53, "udp"), (80, "tcp"), (8080, "tcp")]
    );
}

#[test]
fn case_containers_11_unknown_target() {
    let client = DockerContainers::new(Arc::new(StaticEngines::new()));
    let error = run(Containers::list(&client, &TargetId::new("docker/ghost")))
        .err()
        .unwrap();
    assert_eq!(error.code, ErrorCode::TargetNotFound);
    assert!(run(Logs::container(
        &client,
        &TargetId::new("docker/ghost"),
        "x",
        LogOptions::default()
    ))
    .is_err());
}

// ------------------------------------------------------------------------------------------------------------------ exec

#[test]
fn case_exec_01_terminal_session_round_trip() {
    let engine = scripted(|r, s| {
        let reply = match (r.method.as_str(), r.path().as_str()) {
            ("POST", "/containers/abc/exec") => json(201, r#"{"Id":"e1"}"#),
            ("POST", "/exec/e1/resize?h=40&w=100") => response(201, &[], b""),
            ("GET", "/exec/e1/json") => json(200, r#"{"Running":false,"ExitCode":3}"#),
            ("POST", "/exec/e1/start") => {
                s.write_all(
                    b"HTTP/1.1 101 UPGRADED\r\nConnection: Upgrade\r\nUpgrade: tcp\r\n\r\nhello$ ",
                )
                .unwrap();
                let mut buf = [0u8; 64];
                while let Ok(n) = s.read(&mut buf) {
                    if n == 0 || buf[..n].starts_with(b"exit") {
                        break;
                    }
                    let mut echo = b"got:".to_vec();
                    echo.extend_from_slice(&buf[..n]);
                    s.write_all(&echo).unwrap();
                }
                return;
            }
            _ => json(500, r#"{"message":"unexpected"}"#),
        };
        s.write_all(&reply).unwrap();
    });
    let client = engine.client();
    let session = run(Exec::container(
        &client,
        &Scripted::target(),
        "abc",
        &["sh".to_string()],
        TerminalSize {
            columns: 80,
            rows: 24,
        },
    ))
    .unwrap();
    let output = session.output();
    let mut seen = Vec::new();
    let read_until = |needle: &str, seen: &mut Vec<u8>| {
        while !String::from_utf8_lossy(seen).contains(needle) {
            seen.extend(run(output.recv()).expect("output closed early"));
        }
    };
    read_until("hello$ ", &mut seen);
    run(session.write(b"ls\n")).unwrap();
    read_until("got:ls\n", &mut seen);
    run(session.resize(TerminalSize {
        columns: 100,
        rows: 40,
    }))
    .unwrap();
    assert_eq!(run(session.exit_code()), Some(3));
    run(session.write(b"exit\n")).unwrap();
    // The engine ends the stream: the output closes.
    while run(output.recv()).is_ok() {}
    run(session.close());

    let create: serde_json::Value =
        serde_json::from_slice(&engine.requests.lock().unwrap()[1].body).unwrap();
    assert_eq!(create["Tty"], true);
    assert_eq!(create["Cmd"], serde_json::json!(["sh"]));
    assert_eq!(create["ConsoleSize"], serde_json::json!([24, 80]));
    assert!(engine
        .calls()
        .contains(&"POST /exec/e1/resize?h=40&w=100".to_string()));
}

#[test]
fn case_exec_02_machine_and_pod_are_unsupported() {
    let client = DockerContainers::new(Arc::new(StaticEngines::new()));
    let target = TargetId::new("docker/test");
    let error = run(Exec::machine(&client, &target, TerminalSize::default()))
        .err()
        .unwrap();
    assert_eq!(error.code, ErrorCode::Unsupported);
    let error = run(Exec::pod(
        &client,
        &target,
        "ns",
        "pod",
        None,
        TerminalSize::default(),
    ))
    .err()
    .unwrap();
    assert_eq!(error.code, ErrorCode::Unsupported);
    let error = run(Logs::pod(&client, &target, "ns", "pod", None, None, false))
        .err()
        .unwrap();
    assert_eq!(error.code, ErrorCode::Unsupported);
}
