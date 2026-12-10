//! Cases EDISC of `docs/test-cases-engine-colima.md`: temp homes under /tmp with real unix sockets that nothing but the test listens on.

use super::*;
use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct World {
    root: PathBuf,
    listeners: Vec<UnixListener>,
}

impl World {
    fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = PathBuf::from(format!("/tmp/dkt-disc-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("run/podman")).unwrap();
        std::fs::create_dir_all(root.join("colima")).unwrap();
        std::fs::create_dir_all(root.join("docker/contexts/meta")).unwrap();
        Self {
            root,
            listeners: vec![],
        }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    /// A socket somebody listens on.
    fn listen(&mut self, relative: &str) -> PathBuf {
        let path = self.path(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        self.listeners.push(UnixListener::bind(&path).unwrap());
        path
    }

    /// A socket file nobody listens on (the listener is dropped, the file stays).
    fn stale(&self, relative: &str) -> PathBuf {
        let path = self.path(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        drop(UnixListener::bind(&path).unwrap());
        // A child process forked by a parallel test may hold the closed listener for a moment: wait until nobody answers.
        for _ in 0..200 {
            if std::os::unix::net::UnixStream::connect(&path).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        path
    }

    fn context(&self, name: &str, host: &str) {
        let dir = self.path(&format!("docker/contexts/meta/{name}-hash"));
        std::fs::create_dir_all(&dir).unwrap();
        let meta = format!(
            r#"{{"Name":"{name}","Metadata":{{}},"Endpoints":{{"docker":{{"Host":"{host}","SkipTLSVerify":false}}}}}}"#
        );
        std::fs::write(dir.join("meta.json"), meta).unwrap();
    }

    fn env(&self) -> DiscoverEnv {
        DiscoverEnv {
            system_socket: self.path("var/run/docker.sock"),
            runtime_dir: Some(self.path("run")),
            colima_home: self.path("colima"),
            docker_config: self.path("docker"),
            docker_host: None,
            probe_timeout: Duration::from_secs(2),
        }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn names(found: &[DiscoveredEngine]) -> Vec<&str> {
    found.iter().map(|f| f.target.name.as_str()).collect()
}

fn unix_id(path: &Path) -> String {
    format!("docker/unix://{}", path.display())
}

#[test]
fn case_edisc_01_rootful_docker() {
    let mut w = World::new();
    let socket = w.listen("var/run/docker.sock");
    let found = discover_blocking(&w.env());
    assert_eq!(names(&found), ["Docker"]);
    assert_eq!(found[0].source, Source::SystemDocker);
    assert_eq!(found[0].target.id.as_str(), unix_id(&socket));
    assert!(found[0].reachability.is_reachable());
    assert!(found[0].target.capabilities().containers);
}

#[test]
fn case_edisc_02_rootless_docker() {
    let mut w = World::new();
    let socket = w.listen("run/docker.sock");
    let found = discover_blocking(&w.env());
    assert_eq!(names(&found), ["Docker (rootless)"]);
    assert_eq!(found[0].target.id.as_str(), unix_id(&socket));
    assert!(found[0].reachability.is_reachable());
    // Without XDG_RUNTIME_DIR there is nothing to look in.
    let mut env = w.env();
    env.runtime_dir = None;
    assert!(discover_blocking(&env).is_empty());
}

#[test]
fn case_edisc_03_podman() {
    let mut w = World::new();
    let socket = w.listen("run/podman/podman.sock");
    let found = discover_blocking(&w.env());
    assert_eq!(names(&found), ["Podman"]);
    assert_eq!(found[0].source, Source::Podman);
    assert_eq!(found[0].target.id.as_str(), unix_id(&socket));
    assert!(found[0].reachability.is_reachable());
}

#[test]
fn case_edisc_04_colima_sockets() {
    let mut w = World::new();
    w.listen("colima/work/docker.sock");
    w.listen("colima/default/docker.sock");
    // A profile that is stopped has no socket; Lima's folder is not a profile.
    std::fs::create_dir_all(w.path("colima/stopped")).unwrap();
    std::fs::create_dir_all(w.path("colima/_lima/colima")).unwrap();
    let found = discover_blocking(&w.env());
    assert_eq!(names(&found), ["default", "work"]);
    assert_eq!(found[0].target.id.as_str(), "colima/default");
    assert_eq!(found[1].target.id.as_str(), "colima/work");
    assert!(found
        .iter()
        .all(|f| f.source == Source::Colima && f.reachability.is_reachable()));
    assert!(found[0].target.capabilities().machine_lifecycle);
}

#[test]
fn case_edisc_05_docker_contexts() {
    let mut w = World::new();
    let rootless = w.listen("home-docker/rootless.sock");
    w.context("rootless", &format!("unix://{}", rootless.display()));
    w.context("prod", "ssh://deploy@prod-1");
    w.context("lab", "tcp://10.0.0.5:2376");
    w.context(
        "gone",
        &format!("unix://{}", w.path("nowhere/docker.sock").display()),
    );
    std::fs::write(
        w.path("docker/config.json"),
        r#"{"currentContext":"rootless"}"#,
    )
    .unwrap();
    let found = discover_blocking(&w.env());
    assert_eq!(names(&found), ["gone", "rootless"]);
    let rootless_target = found.iter().find(|f| f.target.name == "rootless").unwrap();
    assert!(rootless_target.reachability.is_reachable() && rootless_target.current_context);
    assert_eq!(rootless_target.target.id.as_str(), unix_id(&rootless));
    // A context that names a socket nothing is at is shown, unreachable.
    let gone = found.iter().find(|f| f.target.name == "gone").unwrap();
    match &gone.reachability {
        Reachability::Unreachable { error, .. } => {
            assert_eq!(error.code, ErrorCode::DockerUnreachable)
        }
        other => panic!("{other:?}"),
    }
    assert!(!gone.current_context);
}

#[test]
fn case_edisc_06_a_stale_socket() {
    let w = World::new();
    let stale = w.stale("var/run/docker.sock");
    let found = discover_blocking(&w.env());
    assert_eq!(names(&found), ["Docker"]);
    match &found[0].reachability {
        Reachability::Unreachable { error, .. } => {
            assert_eq!(error.code, ErrorCode::DockerUnreachable);
            assert_eq!(
                error.message,
                format!("Nothing answers on {}", stale.display())
            );
            assert_eq!(
                error.recovery.as_deref(),
                Some("Start the engine, or remove the stale socket file")
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn case_edisc_07_a_socket_the_person_may_not_open() {
    use std::os::unix::fs::PermissionsExt;
    let mut w = World::new();
    let socket = w.listen("var/run/docker.sock");
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Running as root opens it anyway: then there is nothing to prove.
    if std::os::unix::net::UnixStream::connect(&socket).is_ok() {
        eprintln!("note: case_edisc_07 skipped, this user may open any socket");
        return;
    }
    let found = discover_blocking(&w.env());
    match &found[0].reachability {
        Reachability::Unreachable { error, .. } => {
            assert_eq!(error.code, ErrorCode::PermissionDenied);
            assert!(error.recovery.as_deref().unwrap().contains("docker group"));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn case_edisc_08_nothing_there() {
    let w = World::new();
    assert!(discover_blocking(&w.env()).is_empty());
    // A plain file at a socket path is not an engine.
    std::fs::create_dir_all(w.path("var/run")).unwrap();
    std::fs::write(w.path("var/run/docker.sock"), "").unwrap();
    assert!(discover_blocking(&w.env()).is_empty());
    // Missing folders everywhere.
    let mut env = w.env();
    env.colima_home = w.path("no/colima");
    env.docker_config = w.path("no/docker");
    assert!(discover_blocking(&env).is_empty());
}

#[test]
fn case_edisc_09_one_engine_one_target() {
    let mut w = World::new();
    let colima = w.listen("colima/default/docker.sock");
    let system = w.listen("var/run/docker.sock");
    w.context("colima", &format!("unix://{}", colima.display()));
    w.context("system", &format!("unix://{}", system.display()));
    std::fs::write(
        w.path("docker/config.json"),
        r#"{"currentContext":"colima"}"#,
    )
    .unwrap();
    let mut env = w.env();
    env.docker_host = Some(format!("unix://{}", system.display()));
    let found = discover_blocking(&env);
    assert_eq!(names(&found), ["Docker", "default"]);
    // The context that names the Colima socket marks it current; the Colima target is not repeated as a Docker one.
    assert!(found[1].current_context && !found[0].current_context);
    // A symlink to the same socket is the same engine.
    std::os::unix::fs::symlink(&system, w.path("alias.sock")).unwrap();
    w.context(
        "alias",
        &format!("unix://{}", w.path("alias.sock").display()),
    );
    assert_eq!(names(&discover_blocking(&env)), ["Docker", "default"]);
}

#[test]
fn case_edisc_10_nothing_is_started() {
    let mut w = World::new();
    let socket = w.listen("var/run/docker.sock");
    let listener = w.listeners.pop().unwrap();
    let received = Arc::new(Mutex::new(vec![]));
    let sink = received.clone();
    let server = std::thread::spawn(move || {
        use std::io::Read;
        for _ in 0..1 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut bytes = vec![];
            stream.read_to_end(&mut bytes).unwrap();
            sink.lock().unwrap().push(bytes);
        }
    });
    let found = discover_blocking(&w.env());
    assert_eq!(found[0].socket, socket);
    assert!(found[0].reachability.is_reachable());
    server.join().unwrap();
    assert_eq!(
        *received.lock().unwrap(),
        vec![Vec::<u8>::new()],
        "the engine saw a connect and not a byte"
    );
}

#[test]
fn case_edisc_11_docker_host() {
    let mut w = World::new();
    let socket = w.listen("custom/engine.sock");
    let mut env = w.env();
    env.docker_host = Some(format!("unix://{}", socket.display()));
    let found = discover_blocking(&env);
    assert_eq!(names(&found), ["DOCKER_HOST"]);
    assert_eq!(found[0].source, Source::DockerHost);
    assert!(found[0].reachability.is_reachable());
    // ssh and tcp hosts are not local engines.
    env.docker_host = Some("tcp://10.0.0.5:2376".into());
    assert!(discover_blocking(&env).is_empty());
    // Named by a well-known source first: not repeated.
    let mut w2 = World::new();
    let system = w2.listen("var/run/docker.sock");
    let mut env2 = w2.env();
    env2.docker_host = Some(format!("unix://{}", system.display()));
    assert_eq!(names(&discover_blocking(&env2)), ["Docker"]);
}

#[test]
fn case_edisc_12_the_order() {
    let mut w = World::new();
    let ctx = w.listen("elsewhere/ctx.sock");
    let host = w.listen("elsewhere/host.sock");
    w.context("mine", &format!("unix://{}", ctx.display()));
    w.listen("run/podman/podman.sock");
    w.listen("colima/work/docker.sock");
    w.listen("colima/default/docker.sock");
    w.listen("run/docker.sock");
    w.listen("var/run/docker.sock");
    let mut env = w.env();
    env.docker_host = Some(format!("unix://{}", host.display()));
    let found = discover_blocking(&env);
    assert_eq!(
        names(&found),
        [
            "Docker",
            "Docker (rootless)",
            "Podman",
            "default",
            "work",
            "mine",
            "DOCKER_HOST"
        ]
    );
    assert!(found.iter().all(|f| f.reachability.is_reachable()));
    // The async entry point answers the same.
    let again = crate::colima::tests::block_on(discover(env));
    assert_eq!(names(&again), names(&found));
}
