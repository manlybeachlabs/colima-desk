//! Cases CASE-AGENT-01 to CASE-AGENT-13 of `docs/test-cases-agent.md`: frames, errors, hello, and every method of the protocol between
//! a `Client` and the `FakeAgent` behind `serve`, over in-memory pipes.

use desk_model::*;
use desk_proto::fake::{fake_file, FakeAgent, BIG_FILE};
use desk_proto::frame::{
    write_frame, write_preamble, Frame, FrameDecoder, FrameReader, MAX_FRAME, PREAMBLE,
};
use desk_proto::pipe::pipe;
use desk_proto::rpc::*;
use desk_proto::*;
use futures_lite::future::{block_on, or};
use serde_json::json;
use std::io::{Read, Write};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

fn peer() -> PeerInfo {
    PeerInfo {
        name: "test-app".into(),
        version: "0".into(),
    }
}

struct Rig {
    client: Client,
    agent: FakeAgent,
    server: Option<thread::JoinHandle<std::io::Result<()>>>,
}

/// A client wired to a server around the fake agent. `hello` already said.
fn rig() -> Rig {
    let rig = rig_without_hello();
    block_on(rig.client.hello(peer())).expect("hello");
    rig
}

fn rig_without_hello() -> Rig {
    let (server_in, app_out) = pipe();
    let (app_in, server_out) = pipe();
    let agent = FakeAgent::new();
    let served = Arc::new(agent.clone());
    let server = thread::spawn(move || {
        serve(
            served,
            ServerInfo {
                name: "fake-deskd".into(),
                version: "9.9".into(),
            },
            server_in,
            server_out,
        )
    });
    let client = Client::start(app_in, app_out);
    Rig {
        client,
        agent,
        server: Some(server),
    }
}

/// Waits (at most 10 seconds) for a future, then fails the test.
fn wait<T>(future: impl std::future::Future<Output = T>) -> T {
    block_on(or(async { Some(future.await) }, async {
        async_io_sleep().await;
        None
    }))
    .expect("timed out")
}

async fn async_io_sleep() {
    let (tx, rx) = async_channel::bounded::<()>(1);
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(10));
        let _ = tx.try_send(());
    });
    let _ = rx.recv().await;
}

fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    for _ in 0..200 {
        if check() {
            return;
        }
        thread::sleep(Duration::from_millis(25));
    }
    panic!("never happened: {what}");
}

#[test]
fn case_agent_01_frame_round_trip() {
    let frames = vec![
        Frame::Json(br#"{"jsonrpc":"2.0"}"#.to_vec()),
        Frame::Data {
            channel: 7,
            bytes: vec![0, 1, 2, 255],
        },
        Frame::Data {
            channel: u32::MAX,
            bytes: Vec::new(),
        },
    ];
    let mut wire = Vec::new();
    write_preamble(&mut wire).unwrap();
    for frame in &frames {
        write_frame(&mut wire, frame).unwrap();
    }
    // all at once
    let mut reader = FrameReader::new(&wire[..], FrameDecoder::expecting_preamble());
    for frame in &frames {
        assert_eq!(reader.read().unwrap().as_ref(), Some(frame));
    }
    assert_eq!(reader.read().unwrap(), None);
    // one byte at a time
    let mut decoder = FrameDecoder::expecting_preamble();
    let mut got = Vec::new();
    for byte in &wire {
        decoder.feed(&[*byte]);
        while let Some(frame) = decoder.next_frame().unwrap() {
            got.push(frame);
        }
    }
    assert_eq!(got, frames);
}

#[test]
fn case_agent_02_bad_frames() {
    let refuse = |bytes: &[u8]| {
        let mut decoder = FrameDecoder::new();
        decoder.feed(bytes);
        decoder.next_frame().expect_err("a bad frame is an error")
    };
    refuse(&[0, 0, 0, 0]); // empty
    refuse(&((MAX_FRAME as u32 + 1).to_be_bytes())); // too long, refused before the bytes come
    refuse(&[0, 0, 0, 2, 9, 9]); // unknown kind
    refuse(&[0, 0, 0, 3, 1, 0, 0]); // data without a full channel id
                                    // an end of stream inside a frame, and before the preamble
    let mut reader = FrameReader::new(&[0u8, 0, 0, 9, 0][..], FrameDecoder::new());
    assert!(reader.read().is_err());
    let mut reader = FrameReader::new(&b"just a banner"[..], FrameDecoder::expecting_preamble());
    assert!(reader.read().is_err());
}

#[test]
fn case_agent_03_preamble_skips_noise() {
    let mut wire = b"Welcome to prod-1! Last login: yesterday\n".to_vec();
    wire.extend_from_slice(&PREAMBLE[..4]); // a false start
    write_preamble(&mut wire).unwrap();
    write_frame(&mut wire, &Frame::Json(b"{}".to_vec())).unwrap();
    let mut reader = FrameReader::new(&wire[..], FrameDecoder::expecting_preamble());
    assert_eq!(reader.read().unwrap(), Some(Frame::Json(b"{}".to_vec())));
    // and through a real client: the server's output is preceded by noise
    let (noisy_rx, mut noisy_tx) = pipe();
    let (server_in, app_out) = pipe();
    let (app_in, server_out) = pipe();
    let mut server_out = server_out;
    noisy_tx.write_all(b"motd line\n").unwrap();
    // forward the server's bytes after the noise
    let forward = thread::spawn(move || {
        let mut app_in = app_in;
        let mut noisy_tx = noisy_tx;
        let mut buffer = [0u8; 4096];
        loop {
            match app_in.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(n) => noisy_tx.write_all(&buffer[..n]).unwrap(),
            }
        }
    });
    let _ = &mut server_out;
    thread::spawn(move || {
        serve(
            Arc::new(FakeAgent::new()),
            ServerInfo {
                name: "x".into(),
                version: "1".into(),
            },
            server_in,
            server_out,
        )
    });
    let client = Client::start(noisy_rx, app_out);
    let hello = wait(client.hello(peer())).expect("hello through noise");
    assert_eq!(hello.version, 1);
    drop(forward);
}

#[test]
fn case_agent_04_desk_error_round_trip() {
    let error = DeskError::new(ErrorCode::ContainerNotFound, "No container web")
        .with_recovery("Choose another container");
    let wire = serde_json::to_vec(&Message::failure(Some(4), RpcError::from_desk(&error))).unwrap();
    let back: Message = serde_json::from_slice(&wire).unwrap();
    assert_eq!(back.error.unwrap().to_desk(), error);
    let no_hint = DeskError::new(ErrorCode::Timeout, "Docker did not answer");
    assert_eq!(RpcError::from_desk(&no_hint).to_desk(), no_hint);
    assert_eq!(
        RpcError::new(METHOD_NOT_FOUND, "no").to_desk().code,
        ErrorCode::Unsupported
    );
    assert_eq!(
        RpcError::new(INVALID_PARAMS, "bad").to_desk().code,
        ErrorCode::InvalidInput
    );
}

#[test]
fn case_agent_05_hello() {
    let rig = rig_without_hello();
    let hello = wait(rig.client.hello(peer())).unwrap();
    assert_eq!(hello.version, PROTOCOL_VERSION);
    assert_eq!(hello.agent.name, "fake-deskd");
    assert_eq!(hello.agent.version, "9.9");
    assert!(
        hello.capabilities.contains(&"snapshot".to_string())
            && hello.capabilities.contains(&"exec".to_string())
    );
    assert_eq!(hello.host.name, "fake-host");
    wait(rig.client.ping()).unwrap();
}

#[test]
fn case_agent_06_hello_first() {
    let rig = rig_without_hello();
    let error = wait(rig.client.request("snapshot", json!({}))).unwrap_err();
    assert_eq!(error.message, "Say hello first");
    wait(rig.client.hello(peer())).unwrap();
    assert!(wait(rig.client.snapshot(SnapshotParams::default())).is_ok());
}

#[test]
fn case_agent_07_version_mismatch() {
    let rig = rig_without_hello();
    let error = wait(rig.client.hello_versions(peer(), vec![2, 3])).unwrap_err();
    assert_eq!(error.code, ErrorCode::Unsupported);
    assert_eq!(error.message, "This agent speaks protocol 1, the app 2, 3");
    assert_eq!(
        error.recovery.as_deref(),
        Some("Upgrade the agent from the host's page")
    );
    // still not greeted
    assert!(wait(rig.client.snapshot(SnapshotParams::default())).is_err());
}

#[test]
fn case_agent_08_bad_requests_survive() {
    let rig = rig();
    let error = wait(rig.client.request("nope.nothing", json!({}))).unwrap_err();
    assert_eq!(error.message, "This agent has no method nope.nothing");
    let error = wait(rig.client.request("files.list", json!({"id": 5}))).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert!(error
        .message
        .starts_with("Invalid parameters for files.list"));
    wait(rig.client.ping()).unwrap();
    // a channel id in use twice
    let first = wait(rig.client.events()).unwrap();
    let error = wait(
        rig.client
            .request("events.subscribe", json!({"channel": first.channel()})),
    )
    .unwrap_err();
    assert_eq!(
        error.message,
        format!("Channel {} is already open", first.channel())
    );
    // a message that is not JSON-RPC does not end the session either
    let (server_in, mut raw) = pipe();
    let (mut raw_in, server_out) = pipe();
    thread::spawn(move || {
        serve(
            Arc::new(FakeAgent::new()),
            ServerInfo {
                name: "x".into(),
                version: "1".into(),
            },
            server_in,
            server_out,
        )
    });
    write_frame(&mut raw, &Frame::Json(b"this is not json".to_vec())).unwrap();
    write_frame(
        &mut raw,
        &Frame::Json(
            Message::request(
                1,
                "hello",
                json!({"client": {"name": "a", "version": "1"}, "versions": [1]}),
            )
            .to_bytes(),
        ),
    )
    .unwrap();
    let mut reader = FrameReader::new(&mut raw_in, FrameDecoder::expecting_preamble());
    let Some(Frame::Json(first)) = reader.read().unwrap() else {
        panic!("a message")
    };
    assert_eq!(
        serde_json::from_slice::<Message>(&first)
            .unwrap()
            .error
            .unwrap()
            .code,
        PARSE_ERROR
    );
    let Some(Frame::Json(second)) = reader.read().unwrap() else {
        panic!("a message")
    };
    assert!(serde_json::from_slice::<Message>(&second)
        .unwrap()
        .result
        .is_some());
}

#[test]
fn case_agent_09_fake_agent_every_method() {
    let rig = rig();
    let snapshot = wait(rig.client.snapshot(SnapshotParams::default())).unwrap();
    let docker = snapshot.docker.unwrap();
    assert_eq!(docker.containers.unwrap().len(), 2);
    assert_eq!(
        (
            docker.images.unwrap().len(),
            docker.volumes.unwrap().len(),
            docker.networks.unwrap().len()
        ),
        (1, 1, 1)
    );
    assert_eq!(snapshot.host.cpu_count, Some(4));
    assert!(snapshot.errors.is_empty());

    let events = wait(rig.client.events()).unwrap();
    rig.agent.push_event("start", "web");
    let AgentEvent::Docker(event) = wait(events.items.recv()).unwrap().unwrap() else {
        panic!("a Docker event")
    };
    assert_eq!((event.action.as_str(), event.id.as_str()), ("start", "web"));

    let logs = wait(rig.client.logs(
        Source::Container { id: "web".into() },
        LogOptions::default(),
        false,
    ))
    .unwrap();
    for n in 1..=3 {
        assert_eq!(
            wait(logs.items.recv()).unwrap().unwrap().text,
            format!("line {n}")
        );
    }
    let error = wait(rig.client.logs(
        Source::Container {
            id: "missing".into(),
        },
        LogOptions::default(),
        false,
    ))
    .err()
    .unwrap();
    assert_eq!(error.code, ErrorCode::ContainerNotFound);

    let listing = wait(rig.client.list_files("web", "/")).unwrap();
    assert_eq!(
        listing
            .entries
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["etc", "motd"]
    );
    assert_eq!(
        wait(rig.client.read_file("web", "/etc/motd", 1000)).unwrap(),
        b"hello fake\n"
    );
    assert_eq!(wait(rig.client.operations()).unwrap(), Vec::new());
    assert_eq!(
        wait(rig.client.cancel_operation("op-1")).unwrap_err().code,
        ErrorCode::Unsupported
    );
}

#[test]
fn case_agent_10_channels_do_not_mix() {
    let rig = rig();
    let events = wait(rig.client.events()).unwrap();
    let logs = wait(rig.client.logs(
        Source::Container { id: "web".into() },
        LogOptions::default(),
        false,
    ))
    .unwrap();
    let terminal = wait(rig.client.exec(
        Source::Container { id: "web".into() },
        vec!["sh".into()],
        TerminalSize::default(),
    ))
    .unwrap();
    for n in 1..=20 {
        rig.agent.push_log(&format!("more {n}"));
        rig.agent.push_event("exec_start", &format!("e{n}"));
        wait(terminal.write(format!("cmd {n}\n").as_bytes())).unwrap();
    }
    // the tail of 3 lines, then 20 more, in order, and only log lines
    for n in 1..=3 {
        assert_eq!(
            wait(logs.items.recv()).unwrap().unwrap().text,
            format!("line {n}")
        );
    }
    for n in 1..=20 {
        assert_eq!(
            wait(logs.items.recv()).unwrap().unwrap().text,
            format!("more {n}")
        );
        let AgentEvent::Docker(event) = wait(events.items.recv()).unwrap().unwrap() else {
            panic!()
        };
        assert_eq!(event.id, format!("e{n}"));
    }
    let mut seen = Vec::new();
    while seen.len() < "CMD 1\n".len() * 9 + "CMD 10\n".len() * 11 {
        seen.extend(wait(terminal.output().recv()).unwrap());
    }
    let text = String::from_utf8(seen).unwrap();
    let expected: String = (1..=20).map(|n| format!("CMD {n}\n")).collect();
    assert_eq!(text, expected);
}

#[test]
fn case_agent_11_close_and_link_end() {
    let mut rig = rig();
    // dropping the subscription stops the source behind it
    let logs = wait(rig.client.logs(
        Source::Container { id: "web".into() },
        LogOptions::default(),
        false,
    ))
    .unwrap();
    let events = wait(rig.client.events()).unwrap();
    let terminal = wait(rig.client.exec(
        Source::Container { id: "web".into() },
        vec![],
        TerminalSize::default(),
    ))
    .unwrap();
    assert_eq!(
        (rig.agent.open_logs(), rig.agent.open_event_streams()),
        (1, 1)
    );
    drop(logs);
    drop(events);
    eventually("the log and event sources stop", || {
        rig.agent.open_logs() == 0 && rig.agent.open_event_streams() == 0
    });
    // the app ends the session: the server stops and closes the terminal
    let tail = wait(rig.client.logs(
        Source::Container { id: "web".into() },
        LogOptions::default(),
        false,
    ))
    .unwrap();
    let held = wait(rig.client.events()).unwrap();
    let agent = rig.agent.clone();
    let server = rig.server.take().unwrap();
    drop(terminal);
    eventually("the terminal is closed on the host", || {
        agent.terminals_closed() >= 1
    });
    drop(tail);
    drop(held);
    drop(rig.client);
    let ended = server.join().expect("the server thread");
    assert!(ended.is_ok(), "a clean end: {ended:?}");
}

#[test]
fn case_agent_11b_pending_calls_fail_when_the_stream_ends() {
    // an agent that never answers: its output pipe closes at once
    let (_server_in, app_out) = pipe();
    let (app_in, server_out) = pipe();
    let mut server_out = server_out;
    write_preamble(&mut server_out).unwrap();
    let client = Client::start(app_in, app_out);
    let pending = thread::spawn({
        let client = client.clone();
        move || block_on(client.snapshot(SnapshotParams::default()))
    });
    thread::sleep(Duration::from_millis(100));
    drop(server_out);
    let error = pending.join().unwrap().unwrap_err();
    assert_eq!(error.message, "The connection to the agent closed");
    assert_eq!(
        wait(client.ping()).unwrap_err().message,
        "The connection to the agent closed"
    );
}

#[test]
fn case_agent_12_exec_round_trip() {
    let rig = rig();
    let size = TerminalSize {
        columns: 100,
        rows: 30,
    };
    let terminal = wait(rig.client.exec(
        Source::Container { id: "web".into() },
        vec!["sh".into()],
        size,
    ))
    .unwrap();
    assert_eq!(rig.agent.last_terminal_size(), Some(size));
    wait(terminal.write(b"echo hi\n")).unwrap();
    assert_eq!(wait(terminal.output().recv()).unwrap(), b"ECHO HI\n");
    let bigger = TerminalSize {
        columns: 120,
        rows: 40,
    };
    wait(terminal.resize(bigger)).unwrap();
    assert_eq!(rig.agent.last_terminal_size(), Some(bigger));
    assert_eq!(wait(terminal.exit_code()), None);
    wait(terminal.write(b"exit\n")).unwrap();
    assert!(
        wait(terminal.output().recv()).is_err(),
        "the output closes with the terminal"
    );
    assert_eq!(wait(terminal.exit_code()), Some(3));
}

#[test]
fn case_agent_13_files() {
    let rig = rig();
    let all = wait(rig.client.read_file("web", BIG_FILE, usize::MAX)).unwrap();
    assert_eq!(all, fake_file(BIG_FILE));
    let head = wait(rig.client.read_file("web", BIG_FILE, 70_000)).unwrap();
    assert_eq!(head, fake_file(BIG_FILE)[..70_000]);
    let error = wait(rig.client.read_file("web", "/nope", 10)).unwrap_err();
    assert_eq!(error.message, "No file /nope");
    assert_eq!(
        wait(rig.client.list_files("missing", "/"))
            .unwrap_err()
            .code,
        ErrorCode::ContainerNotFound
    );
}

#[test]
fn case_agent_19_start_operation_and_machine_reads() {
    let rig = rig();
    // `operations.start {request}` answers `{id}` and the agent got the request whole.
    let pull = OpRequest::Pull {
        reference: "nginx:latest".into(),
    };
    assert_eq!(
        block_on(rig.client.start_operation(pull.clone())).unwrap(),
        "op-1"
    );
    let start = OpRequest::Machine {
        action: MachineAction::Start {
            target: TargetId::colima("work"),
        },
    };
    assert_eq!(
        block_on(rig.client.start_operation(start.clone())).unwrap(),
        "op-2"
    );
    assert_eq!(rig.agent.started_operations(), [pull, start]);
    // An agent's refusal comes back as its own error.
    let e = block_on(rig.client.start_operation(OpRequest::Pull {
        reference: " ".into(),
    }))
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidInput);
    // The wire form of the request and the answer.
    assert_eq!(
        serde_json::to_value(StartOperationParams {
            request: OpRequest::Machine {
                action: MachineAction::Stop {
                    target: TargetId::colima("work"),
                    force: true
                }
            }
        })
        .unwrap(),
        json!({"request": {"kind": "machine", "action": {"action": "stop", "target": "colima/work", "force": true}}})
    );
    // The machine reads: the fake answers a version and the logs of `default`; the rest is not on this host.
    assert_eq!(block_on(rig.client.machine_version()).unwrap(), "0.8.1");
    let logs = block_on(rig.client.machine_logs(&TargetId::colima("default"))).unwrap();
    assert_eq!(logs[0].title, "Colima");
    assert_eq!(
        block_on(rig.client.machine_logs(&TargetId::colima("ghost")))
            .unwrap_err()
            .code,
        ErrorCode::MachineNotFound
    );
    for e in [
        block_on(rig.client.machine_config(&TargetId::colima("default"))).unwrap_err(),
        block_on(rig.client.machine_details(&TargetId::colima("default"))).unwrap_err(),
        block_on(rig.client.machine_usage(&TargetId::colima("default"))).unwrap_err(),
        block_on(rig.client.machine_process(&TargetId::colima("default"))).unwrap_err(),
    ] {
        assert_eq!(e.code, ErrorCode::Unsupported);
    }
}
