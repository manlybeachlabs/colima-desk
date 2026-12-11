//! Targets: the things the app manages, above machines (new in v0.3; `docs/backlog/v0.3/strategy.md` steps 3 and 4).
//!
//! A target has a stable [`TargetId`] and a [`TargetKind`]: a Colima profile, a Docker endpoint (local socket, ssh, tcp) or a
//! Kubernetes context. [`Capabilities`] say which pages a target can show. Nothing here does I/O.

use crate::Timestamp;
use serde::{Deserialize, Serialize};
use std::fmt;

/// The stable id of a target, used as the key of every client call. Built from the kind: `colima/default`,
/// `docker/unix:///var/run/docker.sock`, `docker/ssh://prod-1`, `kube/eks-staging`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TargetId(pub String);

impl TargetId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn colima(profile: &str) -> Self {
        Self(format!("colima/{profile}"))
    }

    pub fn docker(endpoint: &DockerEndpoint) -> Self {
        Self(format!("docker/{}", endpoint.url()))
    }

    /// A Kubernetes context. Contexts of the default kubeconfig are `kube/<context>`; another file is `kube/<file>#<context>`.
    pub fn kube(kubeconfig: &str, context: &str) -> Self {
        if kubeconfig == DEFAULT_KUBECONFIG {
            Self(format!("kube/{context}"))
        } else {
            Self(format!("kube/{kubeconfig}#{context}"))
        }
    }

    pub fn for_kind(kind: &TargetKind) -> Self {
        match kind {
            TargetKind::Colima { profile } => Self::colima(profile),
            TargetKind::Docker { endpoint } => Self::docker(endpoint),
            TargetKind::Kube {
                kubeconfig,
                context,
                ..
            } => Self::kube(kubeconfig, context),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TargetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The kubeconfig every Kubernetes target reads unless it names another file.
pub const DEFAULT_KUBECONFIG: &str = "~/.kube/config";

/// An ssh destination: a `~/.ssh/config` alias or `user@host:port`. The app reads no keys; `ssh` does.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SshDestination {
    #[serde(default)]
    pub user: Option<String>,
    /// A host name, an address or an alias of `~/.ssh/config`.
    pub host: String,
    #[serde(default)]
    pub port: Option<u16>,
}

impl SshDestination {
    pub fn alias(host: impl Into<String>) -> Self {
        Self {
            user: None,
            host: host.into(),
            port: None,
        }
    }

    /// Reads `host`, `user@host` and `user@host:port`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().trim_start_matches("ssh://");
        if text.is_empty() || text.contains(char::is_whitespace) {
            return None;
        }
        let (user, rest) = match text.split_once('@') {
            Some((u, r)) if !u.is_empty() => (Some(u.to_string()), r),
            Some(_) => return None,
            None => (None, text),
        };
        let (host, port) = match rest.rsplit_once(':') {
            Some((h, p)) => (h, Some(p.parse::<u16>().ok()?)),
            None => (rest, None),
        };
        if host.is_empty() {
            return None;
        }
        Some(Self {
            user,
            host: host.to_string(),
            port,
        })
    }
}

impl fmt::Display for SshDestination {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(user) = &self.user {
            write!(f, "{user}@")?;
        }
        f.write_str(&self.host)?;
        if let Some(port) = self.port {
            write!(f, ":{port}")?;
        }
        Ok(())
    }
}

/// Client certificates for a TCP endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TlsConfig {
    pub ca: Option<String>,
    pub cert: Option<String>,
    pub key: Option<String>,
    /// Verify the server certificate (on unless the person turned it off).
    #[serde(default = "yes")]
    pub verify: bool,
}

fn yes() -> bool {
    true
}

/// Where a Docker engine listens.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "transport", rename_all = "snake_case")]
pub enum DockerEndpoint {
    Unix {
        path: String,
    },
    /// Docker over `ssh <destination> docker system dial-stdio`; `socket` is the remote socket path when it is not the default.
    Ssh {
        destination: SshDestination,
        #[serde(default)]
        socket: Option<String>,
    },
    Tcp {
        url: String,
        #[serde(default)]
        tls: Option<TlsConfig>,
    },
}

impl DockerEndpoint {
    /// The `unix://`, `ssh://` or `tcp://` form (what `docker context ls` shows).
    pub fn url(&self) -> String {
        match self {
            Self::Unix { path } => format!("unix://{path}"),
            Self::Ssh { destination, .. } => format!("ssh://{destination}"),
            Self::Tcp { url, .. } => {
                if url.contains("://") {
                    url.clone()
                } else {
                    format!("tcp://{url}")
                }
            }
        }
    }

    /// Reads a Docker context endpoint: `unix://…`, `ssh://…` or `tcp://…` (a context's TLS files are not part of the URL).
    pub fn parse(url: &str) -> Option<Self> {
        if let Some(path) = url.strip_prefix("unix://") {
            Some(Self::Unix {
                path: path.to_string(),
            })
        } else if url.starts_with("ssh://") {
            SshDestination::parse(url).map(|destination| Self::Ssh {
                destination,
                socket: None,
            })
        } else if url.starts_with("tcp://") {
            Some(Self::Tcp {
                url: url.to_string(),
                tls: None,
            })
        } else {
            None
        }
    }
}

/// What a target is.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TargetKind {
    /// A Colima machine; its Docker endpoint is its socket.
    Colima {
        profile: String,
    },
    Docker {
        endpoint: DockerEndpoint,
    },
    Kube {
        /// The kubeconfig file; [`DEFAULT_KUBECONFIG`] for the usual one.
        kubeconfig: String,
        context: String,
        #[serde(default)]
        namespace: Option<String>,
    },
}

/// A target with its id and the name the person sees.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Target {
    pub id: TargetId,
    pub name: String,
    pub kind: TargetKind,
}

impl Target {
    pub fn new(name: impl Into<String>, kind: TargetKind) -> Self {
        Self {
            id: TargetId::for_kind(&kind),
            name: name.into(),
            kind,
        }
    }

    pub fn capabilities(&self) -> Capabilities {
        Capabilities::for_kind(&self.kind)
    }
}

/// What a target can do; the pages show only what applies (machine life cycle and VM usage are Colima-only; Files, exec, logs and
/// stats work wherever the Docker API does).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Capabilities {
    pub machine_lifecycle: bool,
    pub vm_usage: bool,
    pub containers: bool,
    pub images: bool,
    pub volumes: bool,
    pub networks: bool,
    pub exec: bool,
    pub logs: bool,
    pub stats: bool,
    pub files: bool,
    pub kubernetes: bool,
    pub port_forward: bool,
}

impl Capabilities {
    pub fn for_kind(kind: &TargetKind) -> Self {
        let docker = Self {
            containers: true,
            images: true,
            volumes: true,
            networks: true,
            exec: true,
            logs: true,
            stats: true,
            files: true,
            ..Self::default()
        };
        match kind {
            TargetKind::Colima { .. } => Self {
                machine_lifecycle: true,
                vm_usage: true,
                ..docker
            },
            TargetKind::Docker { .. } => docker,
            TargetKind::Kube { .. } => Self {
                kubernetes: true,
                port_forward: true,
                exec: true,
                logs: true,
                ..Self::default()
            },
        }
    }
}

/// Whether a target answers (`connecting`, `reachable`, `unreachable(error, since)`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Reachability {
    Connecting,
    Reachable {
        latency_ms: u32,
    },
    /// `error` carries the cause as a code (unknown host key, auth failed, no docker, timeout, expired token), so the page offers the right way out.
    Unreachable {
        error: crate::DeskError,
        since: Timestamp,
    },
}

impl Reachability {
    pub fn is_reachable(&self) -> bool {
        matches!(self, Self::Reachable { .. })
    }
}

/// Whether Colima is on a host, as the app last saw it (the Connections detail's `Colima` fact).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ColimaOnHost {
    NotInstalled,
    Installed { version: String },
}

/// What the app last learned of a host besides whether it answers: shown in the Connections detail, never needed to reach it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct KnownFacts {
    /// The host's system as the engine reports it ("Fedora 41").
    #[serde(default)]
    pub os: Option<String>,
    #[serde(default)]
    pub colima: Option<ColimaOnHost>,
}

impl KnownFacts {
    pub fn is_empty(&self) -> bool {
        self.os.is_none() && self.colima.is_none()
    }
}

/// A stored entry of `connections.json`: what the person added, with its group, tags and favourite mark. No secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connection {
    pub name: String,
    pub kind: TargetKind,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub favourite: bool,
    /// The `~/.ssh/config` `Host` this was added from; `None`: typed by hand (the address is then the connection's own).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_alias: Option<String>,
    /// The identity file (`ssh -i`) for a host added by hand. The app reads no keys; `ssh` does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_file: Option<String>,
    /// When the person last chose this connection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "KnownFacts::is_empty")]
    pub facts: KnownFacts,
}

impl Connection {
    pub fn new(name: impl Into<String>, kind: TargetKind) -> Self {
        Self {
            name: name.into(),
            kind,
            group: None,
            tags: vec![],
            favourite: false,
            ssh_alias: None,
            identity_file: None,
            last_used: None,
            facts: KnownFacts::default(),
        }
    }

    pub fn id(&self) -> TargetId {
        TargetId::for_kind(&self.kind)
    }

    pub fn target(&self) -> Target {
        Target::new(self.name.clone(), self.kind.clone())
    }

    /// Targets tagged "prod" ask twice before a destructive action.
    pub fn is_prod(&self) -> bool {
        self.tags.iter().any(|t| t == "prod")
    }
}

/// A connection with what the Connections page shows of it: reachability, versions and counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionStatus {
    pub connection: Connection,
    pub reachability: Reachability,
    #[serde(default)]
    pub engine_version: Option<String>,
    #[serde(default)]
    pub kube_version: Option<String>,
    #[serde(default)]
    pub containers: Option<u32>,
    #[serde(default)]
    pub pods: Option<u32>,
    /// The last time the target answered.
    #[serde(default)]
    pub last_seen: Option<Timestamp>,
}

/// What a Test of a connection found (the Add connection sheet's Test button).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestReport {
    pub reachability: Reachability,
    /// The Docker engine's version facts, for an ssh or tcp host.
    #[serde(default)]
    pub engine: Option<crate::EngineInfo>,
    /// The cluster's version, for a Kubernetes context.
    #[serde(default)]
    pub kube_version: Option<String>,
    /// The namespaces a Kubernetes test lists.
    #[serde(default)]
    pub namespaces: Vec<String>,
}

/// A host of `~/.ssh/config` (the Add connection sheet's SSH tab picks from these).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshHostEntry {
    /// The `Host` alias.
    pub alias: String,
    #[serde(default)]
    pub hostname: Option<String>,
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub proxy_jump: Option<String>,
}

/// One context of a kubeconfig file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KubeconfigContext {
    pub name: String,
    pub cluster: String,
    pub server: String,
    #[serde(default)]
    pub namespace: Option<String>,
    #[serde(default)]
    pub is_current: bool,
    /// The token or login of this context has expired.
    #[serde(default)]
    pub auth_expired: bool,
}

/// What the app read from a kubeconfig file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kubeconfig {
    pub path: String,
    pub contexts: Vec<KubeconfigContext>,
}

/// How an action of the activity log ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum ActivityResult {
    Ok,
    Failed { message: String },
}

/// One line of the local activity log: what, where, result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityEntry {
    pub time: Timestamp,
    pub target: TargetId,
    /// The name the person sees for the target ("prod-1").
    pub target_name: String,
    /// What was done, in words: "Stopped container shop-web-1".
    pub action: String,
    #[serde(flatten)]
    pub result: ActivityResult,
}
