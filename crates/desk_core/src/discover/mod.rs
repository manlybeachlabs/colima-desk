//! Local engine discovery: finds the Docker-compatible engines on this computer and returns them as targets with their reachability,
//! without starting anything. Sources, in this order: the system Docker socket (`/var/run/docker.sock`), rootless Docker
//! (`$XDG_RUNTIME_DIR/docker.sock`), Podman (`$XDG_RUNTIME_DIR/podman/podman.sock`), the Colima profiles (`<COLIMA_HOME>/<profile>/docker.sock`),
//! the unix endpoints of the Docker contexts, and `DOCKER_HOST`. A well-known socket appears only when its file is there; a context or
//! `DOCKER_HOST` that names a socket appears even when nothing answers on it (reachability says so).
//!
//! Reachability is one connect to the socket, closed at once: no byte is sent. (A socket-activated engine may start when connected to; the
//! app never starts one by itself.) Cases: `docs/test-cases-engine-colima.md` (EDISC).
//!
//! Unix sockets only exist on unix systems; elsewhere every probe reads as unreachable.

#[cfg(test)]
mod tests;

use crate::colima::{state_folder, Env};
use desk_model::{DeskError, DockerEndpoint, ErrorCode, Reachability, Target, TargetKind};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Where an engine was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    SystemDocker,
    RootlessDocker,
    Podman,
    Colima,
    DockerContext,
    DockerHost,
}

/// One engine found on this computer.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscoveredEngine {
    pub target: Target,
    pub reachability: Reachability,
    pub source: Source,
    /// The socket file.
    pub socket: PathBuf,
    /// The Docker context named `currentContext` in the Docker config points here.
    pub current_context: bool,
}

/// What discovery reads: every path comes from here, so a test points it at a temp folder.
#[derive(Debug, Clone)]
pub struct DiscoverEnv {
    /// The system Docker socket.
    pub system_socket: PathBuf,
    /// `$XDG_RUNTIME_DIR`.
    pub runtime_dir: Option<PathBuf>,
    /// Colima's state folder (`$COLIMA_HOME`, ...).
    pub colima_home: PathBuf,
    /// `$DOCKER_CONFIG`, else `~/.docker`.
    pub docker_config: PathBuf,
    /// `$DOCKER_HOST`.
    pub docker_host: Option<String>,
    /// How long one connect may take.
    pub probe_timeout: Duration,
}

impl DiscoverEnv {
    pub fn from_env(env: &Env) -> Self {
        let get = |key: &str| env.get(key).filter(|v| !v.is_empty());
        let home = get("HOME")
            .map(PathBuf::from)
            .or_else(std::env::home_dir)
            .unwrap_or_default();
        Self {
            system_socket: PathBuf::from("/var/run/docker.sock"),
            runtime_dir: get("XDG_RUNTIME_DIR").map(PathBuf::from),
            colima_home: state_folder(env),
            docker_config: get("DOCKER_CONFIG")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".docker")),
            docker_host: get("DOCKER_HOST").cloned(),
            probe_timeout: Duration::from_millis(1500),
        }
    }

    pub fn from_process_env() -> Self {
        Self::from_env(&std::env::vars().collect())
    }
}

/// Finds the local engines on a plain thread and returns them; executor-neutral.
pub async fn discover(env: DiscoverEnv) -> Vec<DiscoveredEngine> {
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = tx.send_blocking(discover_blocking(&env));
    });
    rx.recv().await.unwrap_or_default()
}

pub fn discover_blocking(env: &DiscoverEnv) -> Vec<DiscoveredEngine> {
    struct Candidate {
        name: String,
        socket: PathBuf,
        source: Source,
        kind: TargetKind,
        /// Shown even when the socket file is missing.
        always: bool,
        current_context: bool,
    }
    let docker = |socket: &Path| TargetKind::Docker {
        endpoint: DockerEndpoint::Unix {
            path: socket.to_string_lossy().to_string(),
        },
    };
    let mut candidates: Vec<Candidate> = vec![];
    let mut add_known = |name: &str, socket: PathBuf, source: Source| {
        let kind = docker(&socket);
        candidates.push(Candidate {
            name: name.into(),
            socket,
            source,
            kind,
            always: false,
            current_context: false,
        });
    };
    add_known("Docker", env.system_socket.clone(), Source::SystemDocker);
    if let Some(run) = &env.runtime_dir {
        add_known(
            "Docker (rootless)",
            run.join("docker.sock"),
            Source::RootlessDocker,
        );
        add_known("Podman", run.join("podman/podman.sock"), Source::Podman);
    }
    for profile in colima_profiles(&env.colima_home) {
        let socket = env.colima_home.join(&profile).join("docker.sock");
        candidates.push(Candidate {
            name: profile.clone(),
            socket,
            source: Source::Colima,
            kind: TargetKind::Colima { profile },
            always: false,
            current_context: false,
        });
    }
    let current = current_context(&env.docker_config);
    for (name, host) in docker_contexts(&env.docker_config) {
        if let Some(path) = host.strip_prefix("unix://") {
            let socket = PathBuf::from(path);
            candidates.push(Candidate {
                kind: docker(&socket),
                current_context: current.as_deref() == Some(name.as_str()),
                name,
                socket,
                source: Source::DockerContext,
                always: true,
            });
        }
    }
    if let Some(path) = env
        .docker_host
        .as_deref()
        .and_then(|h| h.strip_prefix("unix://"))
    {
        let socket = PathBuf::from(path);
        candidates.push(Candidate {
            name: "DOCKER_HOST".into(),
            kind: docker(&socket),
            socket,
            source: Source::DockerHost,
            always: true,
            current_context: false,
        });
    }

    // One engine, one target: the first source to name a socket keeps it (a context only marks the current one).
    let mut found: Vec<DiscoveredEngine> = vec![];
    for c in candidates {
        if !c.always && !is_socket_file(&c.socket) {
            continue;
        }
        if let Some(seen) = found.iter_mut().find(|f| same_file(&f.socket, &c.socket)) {
            seen.current_context |= c.current_context;
            continue;
        }
        let reachability = probe(&c.socket, env.probe_timeout);
        found.push(DiscoveredEngine {
            target: Target::new(c.name, c.kind),
            reachability,
            source: c.source,
            socket: c.socket,
            current_context: c.current_context,
        });
    }
    found
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || match (a.canonicalize(), b.canonicalize()) {
            (Ok(x), Ok(y)) => x == y,
            _ => false,
        }
}

fn is_socket_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        std::fs::metadata(path).is_ok_and(|m| m.file_type().is_socket())
            || std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// The profile folders of Colima's state folder that hold a Docker socket file, `default` first.
fn colima_profiles(home: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(home) else {
        return vec![];
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| {
            !n.starts_with('_') && !n.starts_with('.') && home.join(n).join("docker.sock").exists()
        })
        .collect();
    names.sort_by(|a, b| (a != "default", a).cmp(&(b != "default", b)));
    names
}

#[derive(Deserialize)]
struct ContextMeta {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Endpoints", default)]
    endpoints: std::collections::BTreeMap<String, ContextEndpoint>,
}

#[derive(Deserialize)]
struct ContextEndpoint {
    #[serde(rename = "Host", default)]
    host: String,
}

/// (name, docker endpoint host) of the contexts under `<docker config>/contexts/meta/*/meta.json`, by name.
fn docker_contexts(config: &Path) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(config.join("contexts/meta")) else {
        return vec![];
    };
    let mut contexts: Vec<(String, String)> = entries
        .filter_map(Result::ok)
        .filter_map(|e| std::fs::read_to_string(e.path().join("meta.json")).ok())
        .filter_map(|text| serde_json::from_str::<ContextMeta>(&text).ok())
        .filter_map(|meta| {
            let host = meta.endpoints.get("docker")?.host.clone();
            (!host.is_empty()).then_some((meta.name, host))
        })
        .collect();
    contexts.sort();
    contexts
}

fn current_context(config: &Path) -> Option<String> {
    let text = std::fs::read_to_string(config.join("config.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value.get("currentContext")?.as_str().map(str::to_string)
}

/// One connect, closed at once. No byte is sent.
fn probe(socket: &Path, timeout: Duration) -> Reachability {
    #[cfg(unix)]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        let path = socket.to_path_buf();
        std::thread::spawn(move || {
            let started = Instant::now();
            let result = std::os::unix::net::UnixStream::connect(&path).map(|_| started.elapsed());
            let _ = tx.send(result);
        });
        match rx.recv_timeout(timeout) {
            Ok(Ok(elapsed)) => Reachability::Reachable {
                latency_ms: elapsed.as_millis() as u32,
            },
            Ok(Err(e)) => unreachable_because(socket, Some(e.kind())),
            Err(_) => unreachable_because(socket, None),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (timeout, Instant::now());
        unreachable_because(socket, None)
    }
}

fn unreachable_because(socket: &Path, kind: Option<std::io::ErrorKind>) -> Reachability {
    let path = socket.display();
    let error = match kind {
        Some(std::io::ErrorKind::PermissionDenied) => DeskError::new(
            ErrorCode::PermissionDenied,
            format!("No permission to open {path}"),
        )
        .with_recovery(
            "Add yourself to the docker group and sign in again, or use rootless Docker",
        ),
        None => DeskError::new(
            ErrorCode::Timeout,
            format!("Nothing answered on {path} in time"),
        )
        .with_recovery("Check that the engine is running, then try again"),
        Some(_) => DeskError::new(
            ErrorCode::DockerUnreachable,
            format!("Nothing answers on {path}"),
        )
        .with_recovery("Start the engine, or remove the stale socket file"),
    };
    Reachability::Unreachable {
        error,
        since: chrono::Utc::now(),
    }
}
