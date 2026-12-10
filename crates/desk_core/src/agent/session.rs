//! The session to the agent on one host: `ssh host ~/.local/bin/deskd serve --stdio`, one long process that carries every request, event and
//! byte channel. [`AgentRoute`] keeps one session per host, dials it on first use, dials again after it breaks, and remembers a host that has
//! no agent so the next calls go straight to the fallback.

use super::remote::{spawn_error, SshRemote};
use crate::spawn::SpawnRetrying as _;
use crate::ssh::{classify, SshEndpoint, SshOptions};
use async_io::Timer;
use async_lock::Mutex as AsyncMutex;
use async_trait::async_trait;
use desk_model::{DeskError, DeskResult, ErrorCode, TargetId};
use desk_proto::client::connection_closed;
use desk_proto::{Client, HelloResult, PeerInfo, Snapshot, SnapshotParams};
use futures_lite::future;
use std::collections::HashMap;
use std::future::Future;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a host without an agent is left alone before the next try.
pub const MISSING_COOLDOWN: Duration = Duration::from_secs(60);
/// How long a host that could not be reached is left alone before the next try.
pub const UNREACHABLE_COOLDOWN: Duration = Duration::from_secs(5);
/// How long one snapshot answers the lists of a poll.
pub const SNAPSHOT_TTL: Duration = Duration::from_millis(1500);
const HELLO_TIMEOUT: Duration = Duration::from_secs(20);

/// A live session: the client, what hello said, and whatever must stay alive with it (the `ssh` process).
pub struct AgentSession {
    pub client: Client,
    pub hello: HelloResult,
    _guard: Option<Box<dyn Send + Sync>>,
}

impl AgentSession {
    pub fn new(client: Client, hello: HelloResult) -> Self {
        Self {
            client,
            hello,
            _guard: None,
        }
    }

    pub fn with_guard(mut self, guard: Box<dyn Send + Sync>) -> Self {
        self._guard = Some(guard);
        self
    }

    pub fn has(&self, capability: &str) -> bool {
        self.hello.capabilities.iter().any(|c| c == capability)
    }
}

/// Opens sessions. [`SshDialer`] runs `ssh`; tests run a fake agent over a pipe.
#[async_trait]
pub trait AgentDialer: Send + Sync {
    fn describe(&self) -> String;
    /// A session with hello done. An error with [`ErrorCode::Unsupported`] says the host has no (usable) agent.
    async fn dial(&self) -> DeskResult<AgentSession>;
}

pub fn app_peer() -> PeerInfo {
    PeerInfo {
        name: "colima-desk".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    }
}

/// Starts the agent over `ssh`.
#[derive(Debug, Clone)]
pub struct SshDialer {
    remote: SshRemote,
}

impl SshDialer {
    pub fn new(endpoint: SshEndpoint, options: SshOptions) -> Self {
        Self {
            remote: SshRemote::new(endpoint, options),
        }
    }

    /// The whole command line, for logs and tests: `ssh ... host ~/.local/bin/deskd serve --stdio`.
    pub fn command_line(&self) -> Vec<String> {
        let mut line = vec![self.remote.program().display().to_string()];
        line.extend(
            self.remote
                .args_for(&["~/.local/bin/deskd", "serve", "--stdio"]),
        );
        line
    }
}

/// Kills the `ssh` process with the session.
struct ChildGuard(Mutex<Child>);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Ok(mut child) = self.0.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[async_trait]
impl AgentDialer for SshDialer {
    fn describe(&self) -> String {
        self.remote.endpoint().describe()
    }

    async fn dial(&self) -> DeskResult<AgentSession> {
        let endpoint = self.remote.endpoint().clone();
        self.remote.prepare()?;
        let args = self
            .remote
            .args_for(&["~/.local/bin/deskd", "serve", "--stdio"]);
        let mut child = Command::new(self.remote.program())
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn_retrying()
            .map_err(|e| spawn_error(&e))?;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let mut stderr = child.stderr.take().expect("piped stderr");
        let captured = Arc::new(Mutex::new(Vec::<u8>::new()));
        {
            let captured = captured.clone();
            std::thread::spawn(move || {
                use std::io::Read;
                let mut buffer = [0u8; 4096];
                while let Ok(n) = stderr.read(&mut buffer) {
                    if n == 0 {
                        break;
                    }
                    let mut text = captured.lock().unwrap();
                    let room = (16 * 1024usize).saturating_sub(text.len());
                    text.extend_from_slice(&buffer[..n.min(room)]);
                }
            });
        }
        let guard = Arc::new(ChildGuard(Mutex::new(child)));
        let client = Client::start(stdout, stdin);
        let hello = future::or(client.hello(app_peer()), async {
            Timer::after(HELLO_TIMEOUT).await;
            Err(DeskError::new(
                ErrorCode::Timeout,
                "The agent did not answer in time",
            ))
        })
        .await;
        match hello {
            Ok(hello) => Ok(AgentSession::new(client, hello).with_guard(Box::new(guard))),
            Err(e) => {
                // The process may still be exiting: give it a moment so its exit code and words are there to read.
                let mut code = None;
                for _ in 0..50 {
                    if let Ok(mut child) = guard.0.lock() {
                        if let Ok(Some(status)) = child.try_wait() {
                            code = status.code();
                            break;
                        }
                    }
                    Timer::after(Duration::from_millis(20)).await;
                }
                let text = String::from_utf8_lossy(&captured.lock().unwrap()).into_owned();
                Err(dial_error(&endpoint, e, &text, code))
            }
        }
    }
}

/// What a failed start of the agent means: no agent on the host, or an `ssh` problem (host key, login, network).
fn dial_error(
    endpoint: &SshEndpoint,
    hello: DeskError,
    stderr: &str,
    code: Option<i32>,
) -> DeskError {
    let lower = stderr.to_lowercase();
    let host = endpoint.host();
    if code == Some(127)
        || lower.contains("deskd: not found")
        || lower.contains("deskd: no such file")
        || lower.contains("deskd: command not found")
    {
        return DeskError::new(
            ErrorCode::Unsupported,
            format!("The agent is not installed on {host}"),
        )
        .with_recovery("Install it from the host's page, or use the host without it");
    }
    if hello.code == ErrorCode::Unsupported {
        return hello;
    }
    if code == Some(255) || code.is_none() && !stderr.trim().is_empty() {
        return classify(endpoint, stderr, code);
    }
    if hello.code == ErrorCode::HostUnreachable && !stderr.trim().is_empty() {
        return classify(endpoint, stderr, code);
    }
    hello
}

#[derive(Default)]
struct RouteState {
    session: Option<Arc<AgentSession>>,
    /// Until when the next call goes to the fallback without a try.
    down_until: Option<Instant>,
}

/// One host's agent: the session, the cooldown and the snapshot kept for one poll.
pub struct AgentRoute {
    dialer: Arc<dyn AgentDialer>,
    state: AsyncMutex<RouteState>,
    snapshot_lock: AsyncMutex<()>,
    snapshots: Mutex<HashMap<Option<TargetId>, (Instant, Snapshot)>>,
    requests: std::sync::atomic::AtomicUsize,
}

impl AgentRoute {
    pub fn new(dialer: Arc<dyn AgentDialer>) -> Arc<Self> {
        Arc::new(Self {
            dialer,
            state: AsyncMutex::new(RouteState::default()),
            snapshot_lock: AsyncMutex::new(()),
            snapshots: Mutex::default(),
            requests: Default::default(),
        })
    }

    pub fn describe(&self) -> String {
        self.dialer.describe()
    }

    /// The session, dialed when there is none. `None` means use the fallback.
    pub async fn session(&self) -> Option<Arc<AgentSession>> {
        let mut state = self.state.lock().await;
        if let Some(session) = &state.session {
            return Some(session.clone());
        }
        if state.down_until.is_some_and(|until| Instant::now() < until) {
            return None;
        }
        match self.dialer.dial().await {
            Ok(session) => {
                state.down_until = None;
                let session = Arc::new(session);
                state.session = Some(session.clone());
                Some(session)
            }
            Err(e) => {
                let wait = if e.code == ErrorCode::Unsupported {
                    MISSING_COOLDOWN
                } else {
                    UNREACHABLE_COOLDOWN
                };
                state.down_until = Some(Instant::now() + wait);
                None
            }
        }
    }

    /// Forgets the session (it broke, or the agent was removed): the next call dials again.
    pub async fn drop_session(&self) {
        self.state.lock().await.session = None;
        self.invalidate();
    }

    /// Ends the cooldown of a host that had no agent (the person just installed it).
    pub async fn retry(&self) {
        let mut state = self.state.lock().await;
        state.down_until = None;
        state.session = None;
        self.invalidate();
    }

    /// Whether the agent can be used right now (a session is open).
    pub async fn connected(&self) -> bool {
        self.state.lock().await.session.is_some()
    }

    /// Runs one call on the session. `None`: no agent, or the link broke (the session is dropped, the caller uses the fallback).
    /// `Some`: the agent's answer, an error answer included.
    pub async fn call<T, F, Fut>(&self, capability: &str, f: F) -> Option<DeskResult<T>>
    where
        F: FnOnce(Client) -> Fut,
        Fut: Future<Output = DeskResult<T>>,
    {
        let session = self.session().await?;
        if !session.has(capability) {
            return None;
        }
        match f(session.client.clone()).await {
            Err(e) if is_link_error(&e) => {
                self.drop_session().await;
                None
            }
            answer => Some(answer),
        }
    }

    /// The host's snapshot, kept for [`SNAPSHOT_TTL`]: the lists of one poll cost one request. `kube` adds that Kubernetes target's pods.
    pub async fn snapshot(&self, kube: Option<TargetId>) -> Option<DeskResult<Snapshot>> {
        let _one_at_a_time = self.snapshot_lock.lock().await;
        if let Some((at, snapshot)) = self.snapshots.lock().unwrap().get(&kube) {
            if at.elapsed() < SNAPSHOT_TTL {
                return Some(Ok(snapshot.clone()));
            }
        }
        let params = SnapshotParams { kube: kube.clone() };
        self.requests
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let answer = self
            .call(desk_proto::capability::SNAPSHOT, |client| async move {
                client.snapshot(params).await
            })
            .await?;
        if let Ok(snapshot) = &answer {
            self.snapshots
                .lock()
                .unwrap()
                .insert(kube, (Instant::now(), snapshot.clone()));
        }
        Some(answer)
    }

    /// An action changed something: the next list asks again.
    pub fn invalidate(&self) {
        self.snapshots.lock().unwrap().clear();
    }

    /// Snapshot requests sent so far (tests, and the activity log).
    pub fn snapshot_requests(&self) -> usize {
        self.requests.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// An error that says the link or the process is gone, not that Docker or Kubernetes answered no.
pub(crate) fn is_link_error(e: &DeskError) -> bool {
    *e == connection_closed() || e.message == connection_closed().message
}
