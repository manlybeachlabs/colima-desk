//! Cases CASE-AGENTINSTALL-01 to 26 of `docs/test-cases-agent-install.md`.

use super::binaries::{sha256_hex, Arch, Os};
use super::session::{app_peer, AgentSession};
use super::*;
use crate::ssh::{SshEndpoint, SshOptions};
use async_trait::async_trait;
use desk_model::*;
use desk_proto::fake::FakeAgent;
use desk_proto::pipe::{pipe, PipeWriter};
use desk_proto::server::{serve, Agent, ServerInfo};
use desk_proto::{AgentEvent, Client, DockerSnapshot, KubeSnapshot, Snapshot, SnapshotParams};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn run<T>(future: impl std::future::Future<Output = T>) -> T {
    futures_lite::future::block_on(future)
}

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .join(path)
}

fn write_exec(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

// ---- the lab: a stand-in ssh, a temporary home, a bundle of binaries -----------------------------------------------------------------

const TARGETS: [&str; 4] = [
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
];

struct Lab {
    root: tempfile::TempDir,
}

impl Lab {
    fn new() -> Self {
        let lab = Lab {
            root: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(lab.home()).unwrap();
        std::fs::create_dir_all(lab.shims()).unwrap();
        lab.uname("Linux x86_64");
        lab
    }

    fn home(&self) -> PathBuf {
        self.root.path().join("home")
    }
    fn shims(&self) -> PathBuf {
        self.root.path().join("shims")
    }
    fn log(&self) -> String {
        std::fs::read_to_string(self.root.path().join("ssh.log")).unwrap_or_default()
    }

    /// A stand-in for a command of the host: `body` runs instead; `ORIG_PATH` is the real path.
    fn shim(&self, name: &str, body: &str) {
        write_exec(&self.shims().join(name), &format!("#!/bin/sh\n{body}\n"));
    }

    fn uname(&self, system: &str) {
        self.shim(
            "uname",
            &format!("if [ \"$1\" = \"-sm\" ]; then echo '{system}'; else PATH=\"$ORIG_PATH\" exec uname \"$@\"; fi"),
        );
    }
    fn df_free_kb(&self, kb: u64) {
        self.shim(
            "df",
            &format!("echo 'Filesystem 1024-blocks Used Available Capacity Mounted on'; echo 'fake 99999 1 {kb} 1% /'"),
        );
    }
    fn noexec(&self) {
        self.shim(
            "chmod",
            "case \"$*\" in *.probe-*) exit 0 ;; esac; PATH=\"$ORIG_PATH\" exec chmod \"$@\"",
        );
    }
    fn damaged_copy(&self) {
        self.shim("sha256sum", "echo 'deadbeef  file'");
    }

    /// `ssh`: the tool of `tools/fake-ssh` behind a wrapper that runs the remote command through a shell, as a real ssh does.
    fn ssh(&self, mode: &str) -> PathBuf {
        let path = self.root.path().join("ssh");
        let text = format!(
            r#"#!/bin/bash
export ORIG_PATH="$PATH"
export PATH='{shims}':"$PATH"
export HOME='{home}'
export DOCKER_HOST='unix://{home}/no-docker.sock' DOCKER_CONFIG='{home}/.docker' KUBECONFIG='{home}/.kube/config' COLIMA_HOME='{home}/.colima'
export FAKE_SSH_MODE='{mode}'
export FAKE_SSH_LOG='{log}'
args=("$@")
while (($#)); do case "$1" in -o|-p) shift 2 ;; -*) shift ;; *) break ;; esac; done
shift
export FAKE_SSH_ENGINE="$*"
exec '{tool}' "${{args[@]}}"
"#,
            shims = self.shims().display(),
            home = self.home().display(),
            log = self.root.path().join("ssh.log").display(),
            tool = repo("tools/fake-ssh/fake-ssh").display(),
        );
        write_exec(&path, &text);
        path
    }

    fn options(&self, mode: &str) -> SshOptions {
        SshOptions {
            program: self.ssh(mode),
            control_dir: None,
            ..SshOptions::default()
        }
    }

    fn remote(&self, mode: &str) -> Arc<dyn Remote> {
        SshRemote::new(
            SshEndpoint::parse("dev@box:2222").unwrap(),
            self.options(mode),
        )
        .shared()
    }

    /// A folder of binaries (every target the same fake `deskd`) and its checksum list.
    fn bundle(&self, name: &str, version: &str, script: &str) -> Arc<DirBinaries> {
        let dir = self.root.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let mut sums = String::new();
        for target in TARGETS {
            write_exec(&dir.join(format!("deskd-{target}")), script);
            sums.push_str(&format!(
                "{}  deskd-{target}\n",
                sha256_hex(script.as_bytes())
            ));
        }
        std::fs::write(dir.join("SHA256SUMS"), sums).unwrap();
        Arc::new(DirBinaries::new(dir, version))
    }

    fn installer(&self, version: &str) -> Installer {
        Installer::new(
            self.remote("ok"),
            self.bundle(&format!("bundle-{version}"), version, &fake_deskd(version)),
        )
    }

    /// Every file and link under the home, relative, sorted.
    fn files(&self) -> Vec<String> {
        fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                let rel = path.strip_prefix(base).unwrap().display().to_string();
                if path.is_dir() && !path.is_symlink() {
                    walk(&path, base, out);
                } else {
                    out.push(rel);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.home(), &self.home(), &mut out);
        out.sort();
        out
    }

    fn uploads(&self) -> usize {
        self.log()
            .lines()
            .filter(|l| l.starts_with("cat > "))
            .count()
    }
}

fn fake_deskd(version: &str) -> String {
    format!("#!/bin/sh\ncase \"$1\" in --version) echo \"deskd {version} protocol 1\" ;; *) exit 2 ;; esac\n")
}

const AGENT_FILE: &str = ".local/share/colima-desk/deskd-0.3.0";
const LINK_FILE: &str = ".local/bin/deskd";

// ---- install --------------------------------------------------------------------------------------------------------------------------

#[test]
fn case_agentinstall_01_platform_detection() {
    let p = |s: &str| Platform::from_uname(s);
    assert_eq!(
        p("Linux x86_64\n"),
        Some(Platform {
            os: Os::Linux,
            arch: Arch::X86_64
        })
    );
    assert_eq!(
        p("Linux aarch64"),
        Some(Platform {
            os: Os::Linux,
            arch: Arch::Aarch64
        })
    );
    assert_eq!(
        p("Darwin arm64").map(|x| x.target()),
        Some("aarch64-apple-darwin")
    );
    assert_eq!(
        p("Linux x86_64").map(|x| x.target()),
        Some("x86_64-unknown-linux-musl")
    );
    assert_eq!(p("Linux armv7l"), None);
    assert_eq!(p("FreeBSD amd64"), None);
    assert_eq!(p(""), None);
}

#[test]
fn case_agentinstall_02_binary_store() {
    let lab = Lab::new();
    let store = lab.bundle("b", "0.3.0", &fake_deskd("0.3.0"));
    let linux = Platform::from_uname("Linux aarch64").unwrap();
    let found = store.find(linux).unwrap();
    assert_eq!(found.sha256, sha256_hex(fake_deskd("0.3.0").as_bytes()));
    assert!(found.path.ends_with("deskd-aarch64-unknown-linux-musl"));

    let dir = lab.root.path().join("b");
    // A file that is not what the list says.
    std::fs::write(dir.join("deskd-aarch64-unknown-linux-musl"), "tampered").unwrap();
    let err = store.find(linux).unwrap_err();
    assert!(err.message.contains("damaged"), "{err}");
    // A file that is not there.
    std::fs::remove_file(dir.join("deskd-aarch64-unknown-linux-musl")).unwrap();
    assert!(store
        .find(linux)
        .unwrap_err()
        .message
        .contains("has no agent for Linux aarch64"));
    // A target that is not in the list.
    let sums = std::fs::read_to_string(dir.join("SHA256SUMS")).unwrap();
    let trimmed: String = sums
        .lines()
        .filter(|l| !l.contains("x86_64-apple"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(dir.join("SHA256SUMS"), trimmed).unwrap();
    let mac = Platform::from_uname("Darwin x86_64").unwrap();
    assert!(store
        .find(mac)
        .unwrap_err()
        .message
        .contains("no agent for macOS x86_64"));
    // No list at all.
    std::fs::remove_file(dir.join("SHA256SUMS")).unwrap();
    assert!(store
        .find(linux)
        .unwrap_err()
        .message
        .contains("no list of agent checksums"));
}

#[test]
fn case_agentinstall_03_install_fresh_home() {
    let lab = Lab::new();
    let installer = lab.installer("0.3.0");
    let before = run(installer.status()).unwrap();
    assert_eq!(before.system, "Linux x86_64");
    assert!(before.installed.is_none() && !before.upgrade_due() && !before.up_to_date());

    let outcome = run(installer.install(&|_| {})).unwrap();
    assert_eq!(
        outcome,
        InstallOutcome::Installed {
            version: "0.3.0".into()
        }
    );
    // Only the binary and the link, both under the home.
    assert_eq!(
        lab.files(),
        vec![LINK_FILE.to_string(), AGENT_FILE.to_string()]
    );
    let binary = lab.home().join(AGENT_FILE);
    assert_eq!(
        std::fs::read(&binary).unwrap(),
        fake_deskd("0.3.0").as_bytes()
    );
    assert_eq!(
        std::fs::metadata(&binary).unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert_eq!(
        std::fs::read_link(lab.home().join(LINK_FILE)).unwrap(),
        PathBuf::from("../share/colima-desk/deskd-0.3.0")
    );
    let out = std::process::Command::new(lab.home().join(LINK_FILE))
        .arg("--version")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "deskd 0.3.0 protocol 1"
    );

    let after = run(installer.status()).unwrap();
    let agent = after.installed.unwrap();
    assert_eq!(
        (agent.version.as_str(), agent.protocol, agent.linked),
        ("0.3.0", Some(1), true)
    );
    assert!(!lab.log().contains("sudo"), "never sudo:\n{}", lab.log());
}

#[test]
fn case_agentinstall_04_install_is_idempotent() {
    let lab = Lab::new();
    let installer = lab.installer("0.3.0");
    run(installer.install(&|_| {})).unwrap();
    assert_eq!(lab.uploads(), 1);
    let again = run(installer.install(&|_| {})).unwrap();
    assert_eq!(
        again,
        InstallOutcome::UpToDate {
            version: "0.3.0".into()
        }
    );
    assert_eq!(lab.uploads(), 1, "nothing is copied twice");
}

#[test]
fn case_agentinstall_05_upgrade() {
    let lab = Lab::new();
    run(lab.installer("0.2.0").install(&|_| {})).unwrap();
    let newer = lab.installer("0.3.0");
    let status = run(newer.status()).unwrap();
    assert!(status.upgrade_due() && !status.up_to_date());
    assert_eq!(status.installed.as_ref().unwrap().version, "0.2.0");

    let outcome = run(newer.install(&|_| {})).unwrap();
    assert_eq!(
        outcome,
        InstallOutcome::Upgraded {
            from: "0.2.0".into(),
            to: "0.3.0".into()
        }
    );
    assert_eq!(
        lab.files(),
        vec![LINK_FILE.to_string(), AGENT_FILE.to_string()]
    );
    assert!(run(newer.status()).unwrap().up_to_date());
}

#[test]
fn case_agentinstall_06_remove() {
    let lab = Lab::new();
    let installer = lab.installer("0.3.0");
    run(installer.install(&|_| {})).unwrap();
    run(installer.remove()).unwrap();
    assert_eq!(lab.files(), Vec::<String>::new());
    assert!(!lab.home().join(".local/share/colima-desk").exists());
    run(installer.remove()).unwrap(); // nothing left: still fine
    assert!(run(installer.status()).unwrap().installed.is_none());

    // A link that points somewhere else is not ours.
    std::fs::create_dir_all(lab.home().join(".local/bin")).unwrap();
    std::os::unix::fs::symlink("/opt/other/deskd", lab.home().join(LINK_FILE)).unwrap();
    run(installer.remove()).unwrap();
    assert_eq!(
        std::fs::read_link(lab.home().join(LINK_FILE)).unwrap(),
        PathBuf::from("/opt/other/deskd")
    );
}

#[test]
fn case_agentinstall_07_no_space() {
    let lab = Lab::new();
    lab.df_free_kb(100);
    let err = run(lab.installer("0.3.0").install(&|_| {})).unwrap_err();
    assert!(err.message.contains("has no room for the agent"), "{err}");
    assert!(
        err.message.contains("MB") && err.message.contains("are free"),
        "{err}"
    );
    assert!(err.recovery.as_deref().unwrap().contains("Free some space"));
    assert_eq!(lab.uploads(), 0, "nothing is copied when there is no room");
    assert_eq!(lab.files(), Vec::<String>::new());
}

#[test]
fn case_agentinstall_08_noexec_home() {
    let lab = Lab::new();
    lab.noexec();
    let err = run(lab.installer("0.3.0").install(&|_| {})).unwrap_err();
    assert_eq!(
        err.message,
        "Programs cannot run from the home folder of dev@box"
    );
    assert!(err
        .recovery
        .as_deref()
        .unwrap()
        .contains("without permission to run programs"));
    assert_eq!(lab.uploads(), 0);
    assert_eq!(lab.files(), Vec::<String>::new());
    assert!(!lab.home().join(".local/share/colima-desk").exists());
}

#[test]
fn case_agentinstall_09_unknown_arch() {
    let lab = Lab::new();
    lab.uname("Linux riscv64");
    let err = run(lab.installer("0.3.0").install(&|_| {})).unwrap_err();
    assert_eq!(
        err.message,
        "Colima Desk has no agent for Linux riscv64 yet"
    );
    assert_eq!(lab.uploads(), 0);
    assert_eq!(lab.files(), Vec::<String>::new());

    // A known system the bundle lacks.
    lab.uname("Linux aarch64");
    let store = lab.bundle("short", "0.3.0", &fake_deskd("0.3.0"));
    std::fs::remove_file(
        lab.root
            .path()
            .join("short/deskd-aarch64-unknown-linux-musl"),
    )
    .unwrap();
    let err = run(Installer::new(lab.remote("ok"), store).install(&|_| {})).unwrap_err();
    assert!(
        err.message.contains("has no agent for Linux aarch64"),
        "{err}"
    );
}

#[test]
fn case_agentinstall_10_checksum_mismatch() {
    let lab = Lab::new();
    lab.damaged_copy();
    let err = run(lab.installer("0.3.0").install(&|_| {})).unwrap_err();
    assert_eq!(err.message, "The agent arrived damaged on dev@box");
    assert!(lab.files().is_empty(), "{:?}", lab.files());
}

#[test]
fn case_agentinstall_11_binary_does_not_run() {
    let lab = Lab::new();
    let broken = "#!/bin/sh\necho 'cannot execute binary file: Exec format error' >&2\nexit 126\n";
    let installer = Installer::new(lab.remote("ok"), lab.bundle("broken", "0.3.0", broken));
    let err = run(installer.install(&|_| {})).unwrap_err();
    assert!(
        err.message
            .starts_with("The agent does not run on dev@box: cannot execute binary file"),
        "{err}"
    );
    assert!(lab.files().is_empty(), "{:?}", lab.files());
}

#[test]
fn case_agentinstall_12_ssh_errors() {
    let lab = Lab::new();
    let bundle = lab.bundle("b", "0.3.0", &fake_deskd("0.3.0"));
    let status =
        |mode: &str| run(Installer::new(lab.remote(mode), bundle.clone()).status()).unwrap_err();
    assert_eq!(status("host-key-unknown").code, ErrorCode::HostKeyUnknown);
    assert_eq!(status("auth-failed").code, ErrorCode::AuthFailed);
    let err = run(Installer::new(lab.remote("auth-failed"), bundle.clone()).install(&|_| {}))
        .unwrap_err();
    assert_eq!(err.message, "box refused the login");
}

#[test]
fn case_agentinstall_13_status() {
    let lab = Lab::new();
    let dir = lab.home().join(".local/share/colima-desk");
    write_exec(&dir.join("deskd-0.1.0"), "#!/bin/sh\nexit 1\n");
    let installer = lab.installer("0.3.0");
    let s = run(installer.status()).unwrap();
    assert!(s.installed.is_none());
    assert_eq!(s.broken, vec!["deskd-0.1.0".to_string()]);

    write_exec(&dir.join("deskd-0.4.0"), &fake_deskd("0.4.0"));
    let s = run(installer.status()).unwrap();
    let a = s.installed.clone().unwrap();
    assert_eq!((a.version.as_str(), a.linked), ("0.4.0", false));
    assert!(
        s.upgrade_due(),
        "a newer agent is replaced too: the app and the agent ship together"
    );

    run(installer.install(&|_| {})).unwrap();
    assert_eq!(
        lab.files(),
        vec![LINK_FILE.to_string(), AGENT_FILE.to_string()]
    );
    let s = run(installer.status()).unwrap();
    assert!(s.up_to_date() && s.broken.is_empty());
}

#[test]
fn case_agentinstall_14_progress_steps() {
    let lab = Lab::new();
    let seen = Mutex::new(Vec::new());
    run(lab
        .installer("0.3.0")
        .install(&|step| seen.lock().unwrap().push(step)))
    .unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        vec![
            InstallStep::Detecting,
            InstallStep::Checking,
            InstallStep::Copying,
            InstallStep::Verifying,
            InstallStep::Finishing
        ]
    );
    assert_eq!(InstallStep::Copying.label(), "Copying the agent");
}

#[test]
fn case_agentinstall_15_serve_command_line() {
    let dialer = SshDialer::new(
        SshEndpoint::parse("dev@box:2222").unwrap(),
        SshOptions::default(),
    );
    let line = dialer.command_line();
    assert_eq!(line[0], "ssh");
    let tail: Vec<&str> = line[line.len() - 4..].iter().map(String::as_str).collect();
    assert_eq!(tail, ["dev@box", "~/.local/bin/deskd", "serve", "--stdio"]);
    assert!(line.contains(&"BatchMode=yes".to_string()));
    assert!(line.windows(2).any(|w| w == ["-p", "2222"]));
    assert!(!line.iter().any(|a| a.contains("docker")));
}

// ---- agent-backed targets ------------------------------------------------------------------------------------------------------------

/// An agent whose snapshot the test chooses; everything else is the fake agent's.
struct Canned {
    inner: FakeAgent,
    snapshot: Mutex<Snapshot>,
    snapshots: Arc<AtomicUsize>,
}

#[async_trait]
impl Agent for Canned {
    fn capabilities(&self) -> Vec<String> {
        let mut c = self.inner.capabilities();
        c.push("kube".into());
        c
    }
    fn host(&self) -> desk_proto::HostInfo {
        self.inner.host()
    }
    async fn snapshot(&self, _params: SnapshotParams) -> DeskResult<Snapshot> {
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        Ok(self.snapshot.lock().unwrap().clone())
    }
    async fn events(&self) -> DeskResult<EventStream<AgentEvent>> {
        self.inner.events().await
    }
    async fn logs(
        &self,
        source: desk_proto::Source,
        options: LogOptions,
        previous: bool,
    ) -> DeskResult<EventStream<LogLine>> {
        self.inner.logs(source, options, previous).await
    }
    async fn exec(
        &self,
        source: desk_proto::Source,
        command: Vec<String>,
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        self.inner.exec(source, command, size).await
    }
    async fn list_files(&self, id: &str, path: &str) -> DeskResult<FileListing> {
        self.inner.list_files(id, path).await
    }
    async fn read_file(&self, id: &str, path: &str, max_bytes: usize) -> DeskResult<Vec<u8>> {
        self.inner.read_file(id, path, max_bytes).await
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Up,
    Missing,
    Unreachable,
}

/// Dials the agent over in-memory pipes. A relay lets the test cut the link the way a dropped ssh does.
struct PipeDialer {
    agent: Arc<dyn Agent>,
    dials: AtomicUsize,
    mode: Mutex<Mode>,
    link: Mutex<Option<Arc<Mutex<Option<PipeWriter>>>>>,
}

impl PipeDialer {
    fn new(agent: Arc<dyn Agent>) -> Arc<Self> {
        Arc::new(Self {
            agent,
            dials: AtomicUsize::new(0),
            mode: Mutex::new(Mode::Up),
            link: Mutex::new(None),
        })
    }
    fn mode(&self, mode: Mode) {
        *self.mode.lock().unwrap() = mode;
    }
    fn cut(&self) {
        if let Some(link) = self.link.lock().unwrap().take() {
            link.lock().unwrap().take();
        }
    }
    fn dials(&self) -> usize {
        self.dials.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl AgentDialer for PipeDialer {
    fn describe(&self) -> String {
        "pipe".into()
    }
    async fn dial(&self) -> DeskResult<AgentSession> {
        self.dials.fetch_add(1, Ordering::SeqCst);
        match *self.mode.lock().unwrap() {
            Mode::Missing => {
                return Err(DeskError::new(
                    ErrorCode::Unsupported,
                    "The agent is not installed on pipe",
                ))
            }
            Mode::Unreachable => {
                return Err(DeskError::new(
                    ErrorCode::HostUnreachable,
                    "Cannot reach pipe",
                ))
            }
            Mode::Up => {}
        }
        let (from_client, to_server) = pipe();
        let (server_out_reader, server_out) = pipe();
        let (client_in, link_writer) = pipe();
        let link = Arc::new(Mutex::new(Some(link_writer)));
        *self.link.lock().unwrap() = Some(link.clone());
        let agent = self.agent.clone();
        std::thread::spawn(move || {
            let info = ServerInfo {
                name: "deskd".into(),
                version: "0.3.0".into(),
            };
            let _ = serve(agent, info, from_client, server_out);
        });
        std::thread::spawn(move || {
            let mut reader = server_out_reader;
            let mut buffer = [0u8; 4096];
            while let Ok(n) = reader.read(&mut buffer) {
                if n == 0 {
                    break;
                }
                match link.lock().unwrap().as_mut() {
                    Some(w) => {
                        let _ = w.write_all(&buffer[..n]);
                    }
                    None => break,
                }
            }
        });
        let client = Client::start(client_in, to_server);
        let hello = client.hello(app_peer()).await?;
        Ok(AgentSession::new(client, hello))
    }
}

struct Rig {
    clients: DeskClients,
    fallback: DeskClients,
    targets: Arc<AgentTargets>,
    dialer: Arc<PipeDialer>,
    route: Arc<AgentRoute>,
    agent: FakeAgent,
    snapshots: Arc<AtomicUsize>,
    /// A Docker target on the host with the agent, one on a host without it, and a Kubernetes target on the first.
    docker: TargetId,
    other: TargetId,
    kube: TargetId,
}

fn rig_with(edit: impl FnOnce(&mut Snapshot, &TargetId)) -> Rig {
    let fallback = desk_fakes::World::load("remote").unwrap().clients();
    let statuses = run(fallback.connections.list()).unwrap();
    let find = |name: &str| {
        statuses
            .iter()
            .find(|s| s.connection.name == name)
            .unwrap()
            .connection
            .target()
            .id
    };
    let (docker, other, kube) = (find("prod-1"), find("build-box"), find("eks-staging"));
    let agent = FakeAgent::new();
    let mut snapshot = FakeAgent::canned_snapshot();
    // The pods of the host's cluster, as the agent names them.
    let mut pods = run(fallback.kube.pods(&kube, None)).unwrap();
    for pod in &mut pods {
        pod.name = format!("agent-{}", pod.name);
    }
    snapshot.kube = Some(KubeSnapshot {
        target: kube.clone(),
        namespaces: vec!["agent-ns".into()],
        pods,
        services: run(fallback.kube.services(&kube, None)).unwrap(),
    });
    edit(&mut snapshot, &docker);
    let snapshots = Arc::new(AtomicUsize::new(0));
    let canned = Arc::new(Canned {
        inner: agent.clone(),
        snapshot: Mutex::new(snapshot),
        snapshots: snapshots.clone(),
    });
    let dialer = PipeDialer::new(canned);
    let targets = AgentTargets::new();
    let route = targets.attach(docker.clone(), dialer.clone());
    targets.attach_route(kube.clone(), route.clone(), kube.clone());
    Rig {
        clients: targets.wrap(fallback.clone()),
        fallback,
        targets,
        dialer,
        route,
        agent,
        snapshots,
        docker,
        other,
        kube,
    }
}

fn rig() -> Rig {
    rig_with(|_, _| {})
}

fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(Instant::now() < until, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn names(list: &[Container]) -> Vec<String> {
    list.iter().map(|c| c.name.clone()).collect()
}

#[test]
fn case_agentinstall_16_snapshot_through_agent() {
    let rig = rig();
    let containers = run(rig.clients.containers.list(&rig.docker)).unwrap();
    assert_eq!(names(&containers), ["web", "db"]);
    assert_eq!(
        run(rig.clients.images.list(&rig.docker)).unwrap()[0].tags,
        ["nginx:1.27"]
    );
    assert_eq!(
        run(rig.clients.volumes.list(&rig.docker)).unwrap()[0].name,
        "pgdata"
    );
    assert_eq!(
        run(rig.clients.networks.list(&rig.docker)).unwrap()[0].name,
        "bridge"
    );
    let snapshot = run(rig.route.snapshot(None)).unwrap().unwrap();
    assert_eq!(snapshot.host.name, "fake-host");
}

#[test]
fn case_agentinstall_17_one_request_per_poll() {
    let rig = rig();
    run(rig.clients.containers.list(&rig.docker)).unwrap();
    run(rig.clients.images.list(&rig.docker)).unwrap();
    run(rig.clients.volumes.list(&rig.docker)).unwrap();
    run(rig.clients.networks.list(&rig.docker)).unwrap();
    assert_eq!(
        rig.snapshots.load(Ordering::SeqCst),
        1,
        "four lists, one snapshot"
    );
    assert_eq!(rig.route.snapshot_requests(), 1);

    // An action goes to the fallback and drops the snapshot: the next list asks again.
    let first = run(rig.fallback.containers.list(&rig.other)).unwrap();
    let _ = run(rig
        .clients
        .containers
        .act(&rig.docker, &first[0].id, ContainerAction::Stop));
    run(rig.clients.containers.list(&rig.docker)).unwrap();
    assert_eq!(rig.snapshots.load(Ordering::SeqCst), 2);
}

#[test]
fn case_agentinstall_18_fallback_when_no_agent() {
    let rig = rig();
    rig.dialer.mode(Mode::Missing);
    let expected = run(rig.fallback.containers.list(&rig.docker)).unwrap();
    assert!(expected.len() > 2);
    assert_eq!(
        run(rig.clients.containers.list(&rig.docker)).unwrap(),
        expected
    );
    assert_eq!(
        run(rig.clients.containers.list(&rig.docker)).unwrap(),
        expected
    );
    assert_eq!(
        rig.dialer.dials(),
        1,
        "a host without the agent is not asked again at once"
    );

    // The person installs it and asks to try again.
    rig.dialer.mode(Mode::Up);
    run(rig.targets.retry(&rig.docker));
    assert_eq!(
        names(&run(rig.clients.containers.list(&rig.docker)).unwrap()),
        ["web", "db"]
    );
}

#[test]
fn case_agentinstall_19_link_breaks_then_redial() {
    let rig = rig();
    assert_eq!(
        names(&run(rig.clients.containers.list(&rig.docker)).unwrap()),
        ["web", "db"]
    );
    assert_eq!(rig.dialer.dials(), 1);
    rig.dialer.cut();
    rig.route.invalidate();
    let expected = run(rig.fallback.containers.list(&rig.docker)).unwrap();
    // The call that meets the broken link is answered by the fallback...
    assert_eq!(
        run(rig.clients.containers.list(&rig.docker)).unwrap(),
        expected
    );
    // ...and the next one dials again.
    assert_eq!(
        names(&run(rig.clients.containers.list(&rig.docker)).unwrap()),
        ["web", "db"]
    );
    assert_eq!(rig.dialer.dials(), 2);

    // A host that cannot be reached at all is served by the fallback too.
    rig.dialer.cut();
    rig.dialer.mode(Mode::Unreachable);
    rig.route.invalidate();
    run(rig.clients.containers.list(&rig.docker)).unwrap();
    assert_eq!(
        run(rig.clients.containers.list(&rig.docker)).unwrap(),
        expected
    );
}

#[test]
fn case_agentinstall_20_agent_errors_are_answers() {
    let rig = rig();
    let err = run(rig
        .clients
        .archive
        .read(&rig.docker, "web", "/etc/nope", 100))
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    assert_eq!(
        err.message, "No file /etc/nope",
        "the agent's own words, not the fallback's"
    );
    let err = run(rig.clients.archive.list(&rig.docker, "missing", "/")).unwrap_err();
    assert_eq!(err.code, ErrorCode::ContainerNotFound);
    assert_eq!(err.message, "No container missing");
    assert_eq!(
        rig.dialer.dials(),
        1,
        "an error answer does not drop the session"
    );
}

#[test]
fn case_agentinstall_21_streams_through_agent() {
    let rig = rig();
    // Logs: the first lines, then a pushed one; dropping the stream stops the agent's reader.
    let logs = run(rig
        .clients
        .logs
        .container(&rig.docker, "web", LogOptions::default()))
    .unwrap();
    for n in 1..=3 {
        assert_eq!(run(logs.recv()).unwrap().unwrap().text, format!("line {n}"));
    }
    rig.agent.push_log("pushed");
    assert_eq!(run(logs.recv()).unwrap().unwrap().text, "pushed");
    drop(logs);
    wait_for("the agent to stop the log", || rig.agent.open_logs() == 0);

    // Events.
    let events = run(rig.clients.containers.events(&rig.docker)).unwrap();
    wait_for("the event stream", || rig.agent.open_event_streams() == 1);
    rig.agent.push_event("start", "web");
    let event = run(events.recv()).unwrap().unwrap();
    assert_eq!((event.action.as_str(), event.id.as_str()), ("start", "web"));
    // An event drops the snapshot in hand, so the refresh that follows asks again.
    run(rig.clients.containers.list(&rig.docker)).unwrap();
    let before = rig.snapshots.load(Ordering::SeqCst);
    rig.agent.push_event("die", "web");
    run(events.recv()).unwrap().unwrap();
    run(rig.clients.containers.list(&rig.docker)).unwrap();
    assert_eq!(rig.snapshots.load(Ordering::SeqCst), before + 1);
    drop(events);
    wait_for("the agent to stop the events", || {
        rig.agent.open_event_streams() == 0
    });

    // Files.
    let listing = run(rig.clients.archive.listing(&rig.docker, "web", "/")).unwrap();
    assert_eq!(listing.entries.len(), 2);
    assert_eq!(
        run(rig
            .clients
            .archive
            .read(&rig.docker, "web", "/etc/motd", 100))
        .unwrap(),
        b"hello fake\n"
    );

    // A terminal.
    let term = run(rig.clients.exec.container(
        &rig.docker,
        "web",
        &["sh".to_string()],
        TerminalSize {
            columns: 80,
            rows: 24,
        },
    ))
    .unwrap();
    run(term.write(b"abc")).unwrap();
    assert_eq!(run(term.output().recv()).unwrap(), b"ABC");
    run(term.resize(TerminalSize {
        columns: 100,
        rows: 30,
    }))
    .unwrap();
    wait_for("the resize", || {
        rig.agent.last_terminal_size()
            == Some(TerminalSize {
                columns: 100,
                rows: 30,
            })
    });
    run(term.close());
    wait_for("the terminal to close", || {
        rig.agent.terminals_closed() >= 1
    });
}

#[test]
fn case_agentinstall_22_other_targets_and_actions() {
    let rig = rig();
    // A target that is not on the agent's host is the fallback's, and never dials.
    let expected = run(rig.fallback.containers.list(&rig.other)).unwrap();
    assert_eq!(
        run(rig.clients.containers.list(&rig.other)).unwrap(),
        expected
    );
    assert_eq!(rig.dialer.dials(), 0);
    // So are the calls the protocol has no method for.
    let details = run(rig.clients.containers.inspect(&rig.other, &expected[0].id)).unwrap();
    assert_eq!(details.container.id, expected[0].id);
    assert_eq!(rig.dialer.dials(), 0);
    // Detaching sends the host back to the fallback.
    rig.targets.detach(&rig.docker);
    assert_eq!(
        run(rig.clients.containers.list(&rig.docker)).unwrap(),
        run(rig.fallback.containers.list(&rig.docker)).unwrap()
    );
}

#[test]
fn case_agentinstall_23_kube_through_agent() {
    let rig = rig();
    let pods = run(rig.clients.kube.pods(&rig.kube, None)).unwrap();
    assert!(!pods.is_empty() && pods.iter().all(|p| p.name.starts_with("agent-")));
    let first_namespace = pods[0].namespace.clone();
    let only = run(rig.clients.kube.pods(&rig.kube, Some(&first_namespace))).unwrap();
    assert!(only.iter().all(|p| p.namespace == first_namespace));
    assert_eq!(
        run(rig.clients.kube.namespaces(&rig.kube)).unwrap(),
        ["agent-ns"]
    );
    assert!(!run(rig.clients.kube.services(&rig.kube, None))
        .unwrap()
        .is_empty());
}

#[test]
fn case_agentinstall_24_partial_snapshot() {
    let rig = rig_with(|snapshot, _| {
        let docker: &mut DockerSnapshot = snapshot.docker.as_mut().unwrap();
        docker.images = None;
        snapshot.errors.insert(
            "docker.images".into(),
            DeskError::new(ErrorCode::DockerUnreachable, "Docker said no")
                .with_recovery("Start Docker"),
        );
    });
    assert_eq!(
        names(&run(rig.clients.containers.list(&rig.docker)).unwrap()),
        ["web", "db"]
    );
    let err = run(rig.clients.images.list(&rig.docker)).unwrap_err();
    assert_eq!(
        (err.code, err.message.as_str()),
        (ErrorCode::DockerUnreachable, "Docker said no")
    );
    assert_eq!(err.recovery.as_deref(), Some("Start Docker"));
    assert_eq!(run(rig.clients.volumes.list(&rig.docker)).unwrap().len(), 1);
}

// ---- through a real process -----------------------------------------------------------------------------------------------------------

#[test]
fn case_agentinstall_25_ssh_dialer_end_to_end() {
    let lab = Lab::new();
    let fallback = desk_fakes::World::load("remote").unwrap().clients();
    let statuses = run(fallback.connections.list()).unwrap();
    let docker = statuses
        .iter()
        .find(|s| s.connection.name == "prod-1")
        .unwrap()
        .connection
        .target()
        .id;
    let endpoint = SshEndpoint::parse("dev@box").unwrap();

    // No agent on the host yet: ssh runs a command that is not there; the fallback answers.
    let targets = AgentTargets::new();
    targets.attach(
        docker.clone(),
        Arc::new(SshDialer::new(endpoint.clone(), lab.options("ok"))),
    );
    let clients = targets.wrap(fallback.clone());
    let expected = run(fallback.containers.list(&docker)).unwrap();
    assert_eq!(run(clients.containers.list(&docker)).unwrap(), expected);
    assert!(lab.log().contains("~/.local/bin/deskd"), "{}", lab.log());
    assert!(
        !lab.log().contains("docker"),
        "the agent is asked, not dial-stdio"
    );

    // The agent is installed (here: a script that starts this test program as the fake agent).
    let exe = std::env::current_exe().unwrap();
    write_exec(
        &lab.home().join(LINK_FILE),
        &format!(
            "#!/bin/sh\nDESK_FAKE_AGENT_SERVE=1 exec '{}' --exact agent::tests::case_agentinstall_26_fake_agent_process --nocapture\n",
            exe.display()
        ),
    );
    run(targets.retry(&docker));
    assert_eq!(
        names(&run(clients.containers.list(&docker)).unwrap()),
        ["web", "db"]
    );
    let route = targets.route(&docker).unwrap();
    assert!(run(route.connected()));
    assert_eq!(route.snapshot_requests(), 1);
    // The host's numbers come with the same answer.
    let snapshot = run(route.snapshot(None)).unwrap().unwrap();
    assert_eq!(snapshot.host.name, "fake-host");
    // Host key and login problems are not "no agent": they are the host's own errors, and the fallback still answers.
    let refused = AgentTargets::new();
    refused.attach(
        docker.clone(),
        Arc::new(SshDialer::new(endpoint, lab.options("auth-failed"))),
    );
    assert_eq!(
        run(refused.wrap(fallback.clone()).containers.list(&docker)).unwrap(),
        expected
    );
}

/// Not a case: the process `case_agentinstall_25_ssh_dialer_end_to_end` starts. Without its variable set it does nothing.
#[test]
fn case_agentinstall_26_fake_agent_process() {
    if std::env::var("DESK_FAKE_AGENT_SERVE").is_err() {
        return;
    }
    let canned = FakeAgent::canned_snapshot();
    let agent = Arc::new(Canned {
        inner: FakeAgent::new(),
        snapshot: Mutex::new(canned),
        snapshots: Arc::new(AtomicUsize::new(0)),
    });
    let info = ServerInfo {
        name: "deskd".into(),
        version: "0.3.0".into(),
    };
    let _ = serve(agent, info, std::io::stdin(), std::io::stdout());
    std::process::exit(0);
}

/// The real thing: the `deskd` binary of this workspace is installed into a temporary home through the stand-in ssh, started over it, and says
/// hello. Needs `cargo build -p deskd` first; without the binary it prints SKIPPED and passes (`DESK_REQUIRE_DESKD=1` makes that a failure).
#[test]
fn case_agentinstall_27_real_deskd_install_and_serve() {
    // Somewhere above the test program: `<target>/<profile>/deskd` (the test program itself may sit in a build folder below that).
    let binary = std::env::current_exe().ok().and_then(|exe| {
        exe.ancestors()
            .skip(1)
            .map(|dir| dir.join("deskd"))
            .find(|p| p.is_file())
    });
    let Some(binary) = binary else {
        assert!(
            std::env::var("DESK_REQUIRE_DESKD").is_err(),
            "DESK_REQUIRE_DESKD is set and no deskd is built"
        );
        println!("SKIPPED: no deskd next to the test program (cargo build -p deskd)");
        return;
    };
    let lab = Lab::new();
    // The host is this computer: its own `uname`, so the binary of its own system is the one that runs.
    std::fs::remove_file(lab.shims().join("uname")).unwrap();
    let script = std::fs::read(&binary).unwrap();
    let dir = lab.root.path().join("real");
    std::fs::create_dir_all(&dir).unwrap();
    let mut sums = String::new();
    for target in TARGETS {
        std::fs::write(dir.join(format!("deskd-{target}")), &script).unwrap();
        sums.push_str(&format!("{}  deskd-{target}\n", sha256_hex(&script)));
    }
    std::fs::write(dir.join("SHA256SUMS"), sums).unwrap();
    let version = env!("CARGO_PKG_VERSION");
    let installer = Installer::new(lab.remote("ok"), Arc::new(DirBinaries::new(&dir, version)));
    let outcome = run(installer.install(&|_| {})).unwrap();
    assert_eq!(
        outcome,
        InstallOutcome::Installed {
            version: version.into()
        }
    );
    let status = run(installer.status()).unwrap();
    assert_eq!(status.installed.unwrap().protocol, Some(1));

    let dialer = SshDialer::new(SshEndpoint::parse("dev@box").unwrap(), lab.options("ok"));
    let session = run(AgentDialer::dial(&dialer)).unwrap();
    assert_eq!(session.hello.agent.name, "deskd");
    assert_eq!(session.hello.version, 1);
    drop(session);
    run(installer.remove()).unwrap();
    assert!(lab.files().is_empty());
}
