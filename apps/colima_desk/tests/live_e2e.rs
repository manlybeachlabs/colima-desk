// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The app on its live clients, end to end, with no real engine: `colima_desk` with no flag, a temporary home, a fake `colima` on PATH and a
//! fake Docker engine on the machine's socket. The window is driven through the ids socket (`COLIMA_DESK_TEST_IDS`): no screenshots.
//!
//! Safety: the child gets a cleared environment (its own HOME, config, runtime folder, COLIMA_HOME, DOCKER_CONFIG, and the system Docker socket
//! pointed at a file that does not exist), so the person's Docker, Colima, Kubernetes, `~/.ssh`, keyring, autostart folder and tray are never
//! reached. Where no display exists (a Linux box with no X server) the test says so and passes without checking; set
//! `COLIMA_DESK_REQUIRE_DISPLAY=1` (the gate on a box that has Xvfb) to make that a failure.

use castle_xrun::client::{Client, Snapshot};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const VERSION: &str = include_str!("../../../fixtures/golden/docker/version.json");
const CONTAINERS: &str = include_str!("../../../fixtures/golden/docker/containers.json");
const COLIMA_LIST: &str = include_str!("../../../crates/desk_core/src/colima/golden/list.ndjson");

/// A short folder (a unix socket path is limited to about 100 bytes), removed at the end.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        let path = std::env::temp_dir().join("cd-e2e").join(format!(
            "{}-{}",
            std::process::id(),
            unique()
        ));
        std::fs::create_dir_all(&path).unwrap();
        Dir(path)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn unique() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    N.fetch_add(1, Ordering::SeqCst)
}

/// A fake Docker engine: answers `/version`, `/containers/json` and an empty list for everything else.
fn fake_engine(socket: &Path) {
    let listener = UnixListener::bind(socket).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || serve(stream));
        }
    });
}

fn serve(mut stream: UnixStream) {
    let mut buf = vec![0u8; 8192];
    let Ok(n) = stream.read(&mut buf) else { return };
    let head = String::from_utf8_lossy(&buf[..n]).to_string();
    let target = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("/")
        .to_string();
    let path = target
        .split_once('?')
        .map_or(target.as_str(), |(p, _)| p)
        .rsplit_once("/v1.")
        .map_or(target.as_str(), |(_, rest)| {
            rest.split_once('/').map_or("/", |(_, p)| p)
        });
    let path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    let body = match path.as_str() {
        "/version" => VERSION.to_string(),
        "/containers/json" => CONTAINERS.to_string(),
        "/info" => {
            r#"{"ServerVersion":"27.3.1","Containers":4,"ContainersRunning":3,"Images":2}"#.into()
        }
        "/networks" | "/images/json" => "[]".into(),
        "/volumes" => r#"{"Volumes":[],"Warnings":null}"#.into(),
        _ => "[]".into(),
    };
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

/// A fake `colima`: `list --json` prints the golden machines (none when `machines` is false: Colima installed, nothing made yet); every
/// other command succeeds quietly.
fn fake_colima(bin: &Path, machines: bool) {
    std::fs::create_dir_all(bin).unwrap();
    let script = bin.join("colima");
    let list = if machines { COLIMA_LIST } else { "" };
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nif [ \"$1\" = list ]; then cat <<'EOF'\n{list}EOF\nelse echo colima version 0.8.1; fi\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// One window at a time: the tests share a display (a private Xvfb on Linux) and the screen.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Rig {
    dir: Dir,
    config: PathBuf,
    ids: String,
    child: Option<Child>,
    xvfb: Option<Child>,
    _one: Option<std::sync::MutexGuard<'static, ()>>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = Client::new(&self.ids).request("quit");
        for c in [self.child.as_mut(), self.xvfb.as_mut()]
            .into_iter()
            .flatten()
        {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// A display to open the window on: the one there is, or a private Xvfb on Linux. `None` when there is none.
type Screen = (Vec<(String, String)>, Option<Child>);

fn display() -> Option<Screen> {
    if std::env::consts::OS != "linux" {
        return Some((vec![], None)); // the window opens through the system's own windowing; nothing to point at
    }
    if let Ok(d) = std::env::var("DISPLAY") {
        if !d.is_empty() {
            // The app runs with a cleared environment: an X server that needs a cookie (xvfb-run, a desktop session) also needs XAUTHORITY.
            let mut env = vec![("DISPLAY".into(), d)];
            if let Ok(a) = std::env::var("XAUTHORITY") {
                env.push(("XAUTHORITY".into(), a));
            }
            return Some((env, None));
        }
    }
    let number = 90 + (std::process::id() % 9);
    let name = format!(":{number}");
    let child = Command::new("Xvfb")
        .args([name.as_str(), "-screen", "0", "1400x900x24"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    std::thread::sleep(Duration::from_millis(800));
    Some((vec![("DISPLAY".into(), name)], Some(child)))
}

/// What the computer of a run has besides the fake Colima.
#[derive(Default)]
struct Setup {
    /// No Colima machine at all (the golden list is empty).
    no_machines: bool,
    /// Colima is not installed: no `colima` on PATH, and COLIMA_PATH names a file that is not there.
    no_colima: bool,
    /// Docker contexts on unix sockets under the run's folder, as `(name, answers)`: the socket of a running one has a fake engine.
    contexts: Vec<(&'static str, bool)>,
}

fn start(first_run_done: bool, extra: &[(&str, &str)]) -> Option<Rig> {
    start_with(first_run_done, extra, &Setup::default())
}

fn start_with(first_run_done: bool, extra: &[(&str, &str)], setup: &Setup) -> Option<Rig> {
    let one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let Some((display_env, xvfb)) = display() else {
        assert!(
            std::env::var("COLIMA_DESK_REQUIRE_DISPLAY").is_err(),
            "no display and no Xvfb to open the window on"
        );
        eprintln!("SKIPPED: no display and no Xvfb to open the window on");
        return None;
    };
    let dir = Dir::new();
    let root = dir.0.clone();
    let (home, run, bin, colima) = (
        root.join("h"),
        root.join("r"),
        root.join("b"),
        root.join("c"),
    );
    for d in [&home, &run, &colima.join("default")] {
        std::fs::create_dir_all(d).unwrap();
    }
    if setup.no_colima {
        std::fs::create_dir_all(&bin).unwrap();
    } else {
        fake_colima(&bin, !setup.no_machines);
    }
    if !setup.no_machines && !setup.no_colima {
        fake_engine(&colima.join("default/docker.sock"));
    }
    // Docker contexts (the owner's computer has default, arcbox, kiri and orbstack): each names a socket; only a running one has an engine.
    for (name, answers) in &setup.contexts {
        // Where the engine keeps it (`~/.arcbox/run/docker.sock`): the name of a context's engine comes from this path.
        let socket = root.join(format!(".{name}/run/docker.sock"));
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let meta = home.join(".docker/contexts/meta").join(name);
        std::fs::create_dir_all(&meta).unwrap();
        std::fs::write(
            meta.join("meta.json"),
            format!(
                r#"{{"Name":"{name}","Endpoints":{{"docker":{{"Host":"unix://{}"}}}}}}"#,
                socket.display()
            ),
        )
        .unwrap();
        if *answers {
            fake_engine(&socket);
        }
    }
    let config = home.join(".config/colima-desk");
    if first_run_done {
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("settings.json"), r#"{"first_run_done": true}"#).unwrap();
    }
    let ids = root.join("i.sock").to_string_lossy().to_string();
    let mut command = Command::new(env!("CARGO_BIN_EXE_colima_desk"));
    command
        .env_clear()
        .envs(display_env)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &home)
        .env("XDG_RUNTIME_DIR", &run)
        .env("COLIMA_HOME", &colima)
        .env("COLIMA_PATH", bin.join("colima"))
        .env("DOCKER_CONFIG", home.join(".docker"))
        .env("DESK_SYSTEM_DOCKER_SOCKET", root.join("none.sock"))
        .env("DESK_FAKE_HUB", "offline")
        .env("COLIMA_DESK_TEST_IDS", &ids)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for (k, v) in extra {
        command.env(k, v);
    }
    let child = command.spawn().expect("start colima_desk");
    Some(Rig {
        dir,
        config,
        ids,
        child: Some(child),
        xvfb,
        _one: Some(one),
    })
}

fn wait_for(rig: &Rig, what: &str, check: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let client = Client::new(&rig.ids);
    let until = Instant::now() + Duration::from_secs(40);
    let mut last = String::from("no answer from the test socket");
    while Instant::now() < until {
        match client.snapshot() {
            Ok(s) if check(&s) => return s,
            Ok(s) => {
                last = format!(
                    "page {}, {} ids, e.g. {:?}",
                    s.page,
                    s.ids.len(),
                    s.ids
                        .iter()
                        .take(8)
                        .map(|e| e.id.as_str())
                        .collect::<Vec<_>>()
                )
            }
            Err(e) => last = e,
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    panic!("waited 40 s for {what}; last seen: {last}");
}

/// The start opens the Connection Manager (docs/spec-connections-ia.md ia-S38): Return on `row` opens that connection's window.
fn open_from_manager(rig: &Rig, row: &str) {
    let id = format!("manager.{row}");
    wait_for(rig, "the Connection Manager", |s| s.find(&id).is_some());
    let client = Client::new(&rig.ids);
    client.command(&format!("press {id}")).unwrap();
    client.command("key enter").unwrap();
}

/// The window opens on Overview (ia-S45): its Containers row.
fn to_containers(rig: &Rig) {
    wait_for(rig, "the window's Overview", |s| s.page == "overview");
    Client::new(&rig.ids)
        .command("press sidebar.containers")
        .unwrap();
}

#[test]
fn case_wire_90_no_flag_starts_on_live_clients_and_lists_the_fake_tools_containers() {
    let Some(rig) = start(true, &[]) else { return };
    open_from_manager(&rig, "row.colima");
    to_containers(&rig);
    let s = wait_for(&rig, "the fake engine's container rows", |s| {
        s.find("containers.row.shop-web-1").is_some()
    });
    assert_eq!(s.page, "containers");
    // Rows of the golden file; the world of the demo (busy-20) has none of these names, so this is the live engine.
    assert!(s.find("containers.row.shop-db-1").is_some());
    assert!(s.find("containers.row.blog-app-1").is_some());
    // The engine picker names the machine the fake colima lists.
    assert!(
        s.find("toolbar.engine")
            .is_some_and(|e| e.text.contains("default")),
        "{:?}",
        s.find("toolbar.engine")
    );
    let _ = &rig.dir;
}

#[test]
fn case_wire_91_a_running_engine_opens_the_app_on_it_with_no_question_and_first_run_is_kept_done() {
    let Some(rig) = start(false, &[]) else { return };
    open_from_manager(&rig, "row.colima");
    // Owner round 4: no picker. The machine runs, so first run is over by itself: Overview (ia-S58), on that target.
    wait_for(&rig, "Overview without any press", |s| s.page == "overview");
    let settings = std::fs::read_to_string(rig.config.join("settings.json")).unwrap();
    assert!(settings.contains("\"first_run_done\": true"), "{settings}");
    let state = {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let text = std::fs::read_to_string(rig.config.join("state.json")).unwrap_or_default();
            if text.contains("colima/default") || Instant::now() > until {
                break text;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    };
    assert!(
        state.contains("colima/default"),
        "the choice was not kept: {state:?}"
    );
}

/// Owner round 4, a flow over several Docker contexts: arcbox, kiri (answers) and orbstack, Colima without a machine. The app opens on kiri
/// with no question, and first run is kept as done.
#[test]
fn case_wire_93_several_docker_contexts_one_runs_the_app_opens_on_it() {
    let setup = Setup {
        no_machines: true,
        no_colima: false,
        contexts: vec![("arcbox", false), ("kiri", true), ("orbstack", false)],
    };
    let Some(rig) = start_with(false, &[], &setup) else {
        return;
    };
    open_from_manager(&rig, "row.colima");
    wait_for(&rig, "Overview on kiri, without any press", |s| {
        s.page == "overview"
    });
    let kiri = format!(
        "docker/unix://{}",
        rig.dir.0.join(".kiri/run/docker.sock").display()
    );
    let until = Instant::now() + Duration::from_secs(10);
    let state = loop {
        let text = std::fs::read_to_string(rig.config.join("state.json")).unwrap_or_default();
        if text.contains(&kiri) || Instant::now() > until {
            break text;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    assert!(state.contains(&kiri), "the app is not on kiri: {state:?}");
    let settings = std::fs::read_to_string(rig.config.join("settings.json")).unwrap();
    assert!(settings.contains("\"first_run_done\": true"), "{settings}");
}

#[test]
fn case_wire_92_a_second_launch_brings_the_first_forward_and_ends() {
    let Some(rig) = start(true, &[]) else { return };
    wait_for(&rig, "the first window", |s| {
        s.find("manager.search").is_some()
    });
    // The second launch uses the same runtime folder: it must end by itself (it is told the first one is there).
    let socket = rig.dir.0.join("r/colima-desk.sock");
    assert!(
        socket.exists(),
        "the one-process socket is {}",
        socket.display()
    );
    let mut second = Command::new(env!("CARGO_BIN_EXE_colima_desk"))
        .env_clear()
        .env("HOME", rig.dir.0.join("h"))
        .env("XDG_RUNTIME_DIR", rig.dir.0.join("r"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = second.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(Instant::now() < until, "the second launch did not end");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn case_wire_93_the_demo_still_runs_on_a_fake_world() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    // Its own rig: the fake backend needs no engine and no config.
    let Some((display_env, xvfb)) = display() else {
        return;
    };
    let dir = Dir::new();
    let ids = dir.0.join("i.sock").to_string_lossy().to_string();
    let child = Command::new(env!("CARGO_BIN_EXE_colima_desk"))
        .args(["--backend", "fake", "--world", "busy-20"])
        .env_clear()
        .envs(display_env)
        .env("COLIMA_DESK_TEST_IDS", &ids)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let rig = Rig {
        dir,
        config: PathBuf::new(),
        ids,
        child: Some(child),
        xvfb,
        _one: None,
    };
    open_from_manager(&rig, "row.colima");
    to_containers(&rig);
    wait_for(&rig, "the busy-20 world's rows", |s| {
        s.find("containers.row.blog-proxy-1").is_some()
    });
}

/// settings-S57 on the live clients: no Colima, one Docker context (arcbox) that does not answer. The manager's empty state offers
/// Colima's first run; Skip for Now keeps Colima's window on its "Colima is not installed" page (arcbox is a connection of its own,
/// ia-S02), and the manager offers arcbox as an engine found on this computer.
#[test]
fn case_set_57_skip_with_no_colima_and_arcbox_down_keeps_colimas_window() {
    let setup = Setup {
        no_machines: true,
        no_colima: true,
        contexts: vec![("arcbox", false)],
    };
    let Some(rig) = start_with(false, &[], &setup) else {
        return;
    };
    let s = wait_for(&rig, "the empty manager", |s| {
        s.find("manager.card.colima").is_some()
    });
    assert!(
        s.find("manager.found.arcbox").is_some(),
        "{:?}",
        s.ids.iter().map(|e| &e.id).collect::<Vec<_>>()
    );
    Client::new(&rig.ids)
        .command("press manager.card.colima")
        .unwrap();
    wait_for(&rig, "the first-run page", |s| {
        s.find("first-run.skip").is_some()
    });
    Client::new(&rig.ids)
        .command("press first-run.skip")
        .unwrap();
    // The first run is done: Overview (ia-S58), which says Colima is not installed (ia-S50).
    wait_for(&rig, "Colima's Overview", |s| {
        s.page == "overview"
            && s.find("overview.empty")
                .is_some_and(|e| e.text.contains("Colima is not installed"))
    });
    let _ = &rig.dir;
}
