// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `fake-dockerd` in-process: a real server on a unix socket, a plain HTTP client, the busy-20 world.

use super::*;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

struct Rig {
    socket: PathBuf,
    engine: Arc<Engine>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.engine.stop_streams();
        let _ = std::fs::remove_file(&self.socket);
    }
}

fn rig(world: &str) -> Rig {
    let n = N.fetch_add(1, Ordering::SeqCst);
    let socket = PathBuf::from(format!("/tmp/dkfake-{}-{n}.sock", std::process::id()));
    let (st, failing) = engine_for(world, "default", None, None, None).unwrap();
    let engine = Arc::new(Engine {
        state: Mutex::new(st),
        cv: Condvar::new(),
        failing,
        fail_name: None,
        state_path: None,
        tick: Duration::from_millis(50),
    });
    let e = engine.clone();
    http::serve(
        &socket,
        vec![],
        None,
        Arc::new(Activity::new()),
        move |req, conn| handler::handle(&e, req, conn),
    )
    .unwrap();
    Rig { socket, engine }
}

/// One request, one answer (status, body); `Connection: close` so the body ends with the stream.
fn call(rig: &Rig, method: &str, path: &str, body: &[u8]) -> (u16, Vec<u8>) {
    let mut s = UnixStream::connect(&rig.socket).unwrap();
    write!(
        s,
        "{method} {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .unwrap();
    s.write_all(body).unwrap();
    let mut raw = vec![];
    s.read_to_end(&mut raw).unwrap();
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let status: u16 = head.split(' ').nth(1).unwrap().parse().unwrap();
    let mut body = raw[split + 4..].to_vec();
    if head.to_lowercase().contains("transfer-encoding: chunked") {
        body = unchunk(&body);
    }
    (status, body)
}

fn unchunk(mut b: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    while let Some(i) = b.windows(2).position(|w| w == b"\r\n") {
        let size =
            usize::from_str_radix(std::str::from_utf8(&b[..i]).unwrap().trim(), 16).unwrap_or(0);
        if size == 0 {
            break;
        }
        out.extend_from_slice(&b[i + 2..i + 2 + size]);
        b = &b[i + 2 + size + 2..];
    }
    out
}

fn get_json(rig: &Rig, path: &str) -> Value {
    let (status, body) = call(rig, "GET", path, b"");
    assert_eq!(status, 200, "{path}: {}", String::from_utf8_lossy(&body));
    serde_json::from_slice(&body).unwrap()
}

#[test]
fn case_fkd_01_busy_20_lists_the_world() {
    let r = rig("busy-20");
    let list = get_json(&r, "/v1.47/containers/json?all=1");
    assert_eq!(list.as_array().unwrap().len(), 20);
    let running = get_json(&r, "/containers/json");
    assert_eq!(running.as_array().unwrap().len(), 14);
    assert_eq!(get_json(&r, "/images/json").as_array().unwrap().len(), 12);
    assert_eq!(
        get_json(&r, "/volumes")["Volumes"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
    let names: Vec<String> = get_json(&r, "/networks")
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["Name"].as_str().unwrap().to_string())
        .collect();
    assert!(
        names.contains(&"bridge".into()) && names.contains(&"shop_default".into()),
        "{names:?}"
    );
    assert_eq!(call(&r, "GET", "/_ping", b"").1, b"OK");
    assert_eq!(get_json(&r, "/version")["ApiVersion"], "1.47");
}

#[test]
fn case_fkd_02_create_start_stop_remove() {
    let r = rig("busy-20");
    let body = json!({"Image": "alpine:3.20", "Cmd": ["/bin/sh"], "HostConfig": {"PortBindings": {"80/tcp": [{"HostPort": "8099"}]}}});
    let (status, made) = call(
        &r,
        "POST",
        "/containers/create?name=lab",
        &serde_json::to_vec(&body).unwrap(),
    );
    assert_eq!(status, 201);
    let id = serde_json::from_slice::<Value>(&made).unwrap()["Id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        get_json(&r, "/containers/lab/json")["State"]["Status"],
        "created"
    );
    assert_eq!(call(&r, "POST", "/containers/lab/start", b"").0, 204);
    assert_eq!(
        call(&r, "POST", "/containers/lab/start", b"").0,
        304,
        "already running"
    );
    assert_eq!(
        get_json(&r, &format!("/containers/{id}/json"))["State"]["Running"],
        true
    );
    // A running container is not removed without force.
    assert_eq!(call(&r, "DELETE", "/containers/lab", b"").0, 409);
    assert_eq!(call(&r, "POST", "/containers/lab/stop", b"").0, 204);
    assert_eq!(
        get_json(&r, "/containers/lab/json")["State"]["Status"],
        "exited"
    );
    assert_eq!(call(&r, "DELETE", "/containers/lab", b"").0, 204);
    assert_eq!(call(&r, "GET", "/containers/lab/json", b"").0, 404);
    // The name is taken, and an unknown image is refused.
    assert_eq!(
        call(
            &r,
            "POST",
            "/containers/create?name=cache",
            &serde_json::to_vec(&body).unwrap()
        )
        .0,
        409
    );
    assert_eq!(
        call(&r, "POST", "/containers/create", br#"{"Image":"nope:1"}"#).0,
        404
    );
}

#[test]
fn case_fkd_03_logs_are_multiplexed_and_follow_ends_with_the_container() {
    let r = rig("busy-20");
    let (status, body) = call(
        &r,
        "GET",
        "/containers/shop-web-1/logs?stdout=1&stderr=1&tail=3",
        b"",
    );
    assert_eq!(status, 200);
    // Three frames: stream byte, three zero bytes, a big-endian length, the line.
    let mut frames = 0;
    let mut b = &body[..];
    while b.len() >= 8 {
        let n = u32::from_be_bytes([b[4], b[5], b[6], b[7]]) as usize;
        assert!(b[0] == 1 || b[0] == 2);
        b = &b[8 + n..];
        frames += 1;
    }
    assert_eq!(frames, 3);
    // Following a stopped container ends at once.
    let (status, body) = call(
        &r,
        "GET",
        "/containers/shop-migrate-1/logs?stdout=1&follow=1",
        b"",
    );
    assert_eq!(status, 200);
    assert!(!body.is_empty());
    // No stream asked for is a plain error.
    assert_eq!(call(&r, "GET", "/containers/shop-web-1/logs", b"").0, 400);
}

#[test]
fn case_fkd_04_exec_runs_a_command_on_the_fake_shell() {
    let r = rig("busy-20");
    let (status, made) = call(
        &r,
        "POST",
        "/containers/shop-web-1/exec",
        br#"{"Cmd":["sh","-c","echo hi; cat /etc/hostname"],"AttachStdout":true}"#,
    );
    assert_eq!(status, 201);
    let id = serde_json::from_slice::<Value>(&made).unwrap()["Id"]
        .as_str()
        .unwrap()
        .to_string();
    let mut s = UnixStream::connect(&r.socket).unwrap();
    let body = br#"{"Detach":false,"Tty":false}"#;
    write!(s, "POST /exec/{id}/start HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", body.len()).unwrap();
    s.write_all(body).unwrap();
    let mut raw = vec![];
    s.read_to_end(&mut raw).unwrap();
    let text = String::from_utf8_lossy(&raw).to_string();
    assert!(text.starts_with("HTTP/1.1 101"), "{text}");
    assert!(text.contains("hi\n"), "{text}");
    let info = get_json(&r, &format!("/exec/{id}/json"));
    assert_eq!(
        (info["Running"].clone(), info["ExitCode"].clone()),
        (json!(false), json!(0))
    );
    // A container that is not running cannot exec.
    assert_eq!(
        call(
            &r,
            "POST",
            "/containers/shop-migrate-1/exec",
            br#"{"Cmd":["ls"]}"#
        )
        .0,
        409
    );
}

#[test]
fn case_fkd_05_files_come_as_a_tar_with_the_stat_header() {
    let r = rig("busy-20");
    let (status, body) = call(
        &r,
        "GET",
        "/containers/shop-web-1/archive?path=/etc/hostname",
        b"",
    );
    assert_eq!(status, 200);
    let files = tar::read(&body);
    assert_eq!(files.len(), 1);
    assert!(files["hostname"].ends_with(b"\n"));
    assert_eq!(
        call(&r, "GET", "/containers/shop-web-1/archive?path=/nope", b"").0,
        404
    );
    // `/bin` is a link to `usr/bin`.
    let (_, link) = call(&r, "GET", "/containers/shop-web-1/archive?path=/bin", b"");
    assert_eq!(link[156], b'2');
}

#[test]
fn case_fkd_06_pull_streams_progress_and_adds_the_image() {
    let r = rig("busy-20");
    let (status, body) = call(&r, "POST", "/images/create?fromImage=busybox&tag=1.36", b"");
    assert_eq!(status, 200);
    let text = String::from_utf8_lossy(&body).to_string();
    assert!(
        text.contains("Downloading")
            && text.contains("Status: Downloaded newer image for busybox:1.36"),
        "{text}"
    );
    let tags: Vec<String> = get_json(&r, "/images/json")
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|i| i["RepoTags"].as_array().unwrap().clone())
        .map(|t| t.as_str().unwrap().to_string())
        .collect();
    assert!(tags.contains(&"busybox:1.36".into()));
    let (status, body) = call(
        &r,
        "POST",
        "/images/create?fromImage=private/doesnotexist&tag=1",
        b"",
    );
    assert_eq!(status, 404, "{}", String::from_utf8_lossy(&body));
}

#[test]
fn case_fkd_07_volumes_and_networks_refuse_what_docker_refuses() {
    let r = rig("busy-20");
    assert_eq!(call(&r, "DELETE", "/volumes/shop_db-data", b"").0, 409);
    assert_eq!(call(&r, "DELETE", "/networks/bridge", b"").0, 403);
    assert_eq!(
        call(&r, "POST", "/volumes/create", br#"{"Name":"bad name"}"#).0,
        400
    );
    assert_eq!(
        call(&r, "POST", "/volumes/create", br#"{"Name":"fresh"}"#).0,
        201
    );
    assert_eq!(call(&r, "DELETE", "/volumes/fresh", b"").0, 204);
    let (status, made) = call(
        &r,
        "POST",
        "/networks/create",
        br#"{"Name":"lab","IPAM":{"Config":[{"Subnet":"10.55.0.0/24"}]}}"#,
    );
    assert_eq!(status, 201);
    let id = serde_json::from_slice::<Value>(&made).unwrap()["Id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        get_json(&r, &format!("/networks/{id}"))["IPAM"]["Config"][0]["Gateway"],
        "10.55.0.1"
    );
    assert_eq!(call(&r, "DELETE", &format!("/networks/{id}"), b"").0, 204);
}

#[test]
fn case_fkd_08_the_error_world_fails_every_call_but_ping() {
    let r = rig("error");
    assert_eq!(call(&r, "GET", "/_ping", b"").0, 200);
    assert_eq!(call(&r, "GET", "/containers/json", b"").0, 500);
    assert_eq!(call(&r, "GET", "/version", b"").0, 500);
}

#[test]
fn case_fkd_09_a_saved_engine_comes_back_stopped() {
    let r = rig("busy-20");
    let dir = std::env::temp_dir().join(format!("dkfake-state-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("state.json");
    let engine = Engine {
        state: Mutex::new(
            engine_for("busy-20", "default", None, None, None)
                .unwrap()
                .0,
        ),
        cv: Condvar::new(),
        failing: false,
        fail_name: None,
        state_path: Some(path.clone()),
        tick: Duration::from_secs(1),
    };
    engine.with(|s| s.create_volume(Some("kept"), Default::default()).unwrap());
    engine.persist();
    let saved: Saved = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let (mut again, _) = engine_for("empty", "default", None, None, None).unwrap();
    again.restore(saved);
    assert!(again.volumes.iter().any(|v| v.name == "kept"));
    assert_eq!(again.containers.len(), 20);
    assert!(again
        .containers
        .iter()
        .all(|c| c.state != "running" && c.state != "paused"));
    drop(r);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn case_fkd_10_the_profile_picks_the_machine_and_an_unknown_one_is_empty() {
    let (work, _) = engine_for("two-running", "work", None, None, None).unwrap();
    assert!(
        !work.containers.is_empty() && work.containers.iter().all(|c| c.name.starts_with("work-")),
        "{:?}",
        work.containers.iter().map(|c| &c.name).collect::<Vec<_>>()
    );
    let (none, _) = engine_for("busy-20", "nope", None, None, None).unwrap();
    assert!(none.containers.is_empty());
    assert!(engine_for("nonsense", "default", None, None, None).is_err());
}
