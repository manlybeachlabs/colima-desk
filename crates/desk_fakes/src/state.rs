//! The mutable state of a fake world and the rules to find things in it.

use crate::world_file::{DesktopFile, EngineContent, WorldFile};
use async_channel::Sender;
use chrono::Duration as ChronoDuration;
use desk_model::*;

/// One target of the world: a Colima machine, a stored connection, or the Kubernetes cluster of a connection.
pub struct Node {
    pub conn: Connection,
    /// Remote nodes carry their reachability; a Colima node's follows its machine.
    pub reach: Reachability,
    pub last_seen: Option<Timestamp>,
    pub engine_info: Option<EngineInfo>,
    pub kube_version: Option<String>,
    pub namespaces: Vec<String>,
    pub content: EngineContent,
    pub machine: Option<(Machine, MachineConfig)>,
}

impl Node {
    pub fn id(&self) -> TargetId {
        self.conn.id()
    }

    pub fn name(&self) -> &str {
        &self.conn.name
    }

    pub fn is_colima(&self) -> bool {
        matches!(self.conn.kind, TargetKind::Colima { .. })
    }

    pub fn running_containers(&self) -> usize {
        self.content
            .containers
            .iter()
            .filter(|c| c.state.is_running())
            .count()
    }
}

pub struct Inner {
    pub now: Timestamp,
    pub colima_installed: bool,
    pub failing: bool,
    pub linux_host: bool,
    /// What the install probe finds (`Install` client, job J2).
    pub probe: ProbeFacts,
    /// What the probe of this computer (not a host) finds when it is not the file's `probe`: a Mac world's own facts.
    pub local_probe: Option<ProbeFacts>,
    pub nodes: Vec<Node>,
    pub operations: Vec<DeskOperation>,
    pub op_seq: u32,
    pub listeners: Vec<Sender<Vec<DeskOperation>>>,
    pub settings: DeskSettings,
    pub login_item: bool,
    pub docker_contexts: Vec<DeskContext>,
    /// `/var/run/docker.sock` exists in this world (see `System::socket_exists`).
    pub system_socket_there: bool,
    pub ssh_hosts: Vec<SshHostEntry>,
    pub kubeconfig: Kubeconfig,
    pub host: HostResources,
    pub port_forwards: Vec<PortForward>,
    pub next_local_port: u16,
    /// Workloads scaled in this run (by id), so one scaled to zero stays listed (R07).
    pub scaled: std::collections::BTreeMap<String, Workload>,
    /// The commands `open_shell_in_terminal` would have run (nothing opens in a fake world).
    pub opened_shells: Vec<String>,
    pub activity: Vec<ActivityEntry>,
    pub process_ticks: u64,
    /// The fake Docker Desktop (Migrate from Docker Desktop).
    pub desktop: DesktopFile,
    /// The fake OrbStack, the other source of a copy (ia-S68).
    pub orbstack: DesktopFile,
}

/// The kube context name of a Colima profile.
pub fn colima_kube_context(profile: &str) -> String {
    if profile == "default" {
        "colima".into()
    } else {
        format!("colima-{profile}")
    }
}

pub fn colima_socket(profile: &str) -> String {
    format!("/tmp/colima-desk-fake/{profile}/docker.sock")
}

pub fn colima_docker_context(profile: &str) -> DeskContext {
    let name = if profile == "default" {
        "colima".to_string()
    } else {
        format!("colima-{profile}")
    };
    DeskContext {
        name,
        endpoint: format!("unix://{}", colima_socket(profile)),
        is_current: false,
    }
}

/// A deterministic 64-hex id from a seed (the same function as the Swift fake world's `Fake.id`).
pub fn fake_id(seed: &str) -> String {
    let mut out = String::new();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut round = 0;
    while out.len() < 64 {
        for b in format!("{seed}{round}").bytes() {
            hash ^= b as u64;
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
        out.push_str(&format!("{hash:016x}"));
        round += 1;
    }
    out.truncate(64);
    out
}

impl Inner {
    pub fn from_file(file: WorldFile) -> Inner {
        let mut nodes = Vec::new();
        for m in file.machines {
            let conn = Connection::new(
                m.machine.name.clone(),
                TargetKind::Colima {
                    profile: m.machine.name.clone(),
                },
            );
            nodes.push(Node {
                conn,
                reach: Reachability::Connecting,
                last_seen: None,
                engine_info: None,
                kube_version: m.machine.kubernetes.then(|| {
                    m.config
                        .kubernetes_version
                        .clone()
                        .unwrap_or_else(|| "v1.33.4+k3s1".into())
                }),
                namespaces: vec![],
                content: m.content,
                machine: Some((m.machine, m.config)),
            });
        }
        for r in file.remote {
            nodes.push(Node {
                conn: r.connection,
                reach: r.reachability,
                last_seen: r.last_seen,
                engine_info: r.engine_info,
                kube_version: r.kube_version,
                namespaces: r.namespaces,
                content: r.content,
                machine: None,
            });
        }
        let mut docker_contexts = file.docker_contexts;
        for n in &nodes {
            if let Some((m, _)) = &n.machine {
                // Colima writes a machine's Docker context when it starts and removes it when it stops: running machines only.
                let c = colima_docker_context(&m.name);
                if m.status == MachineStatus::Running
                    && !docker_contexts.iter().any(|d| d.name == c.name)
                {
                    docker_contexts.push(c);
                }
            }
        }
        // The system socket is there when the world names it (a `default` context in the file, or an engine on it); the implicit default
        // context that every world has is not a socket on disk.
        let system_socket_there = docker_contexts.iter().any(|d| d.name == "default")
            || nodes.iter().any(|n| {
                matches!(&n.conn.kind, TargetKind::Docker { endpoint: DockerEndpoint::Unix { path } } if path == "/var/run/docker.sock")
            });
        if !docker_contexts.iter().any(|d| d.name == "default") {
            docker_contexts.push(DeskContext {
                name: "default".into(),
                endpoint: "unix:///var/run/docker.sock".into(),
                is_current: false,
            });
        }
        if !docker_contexts.iter().any(|d| d.is_current) {
            let first_colima = docker_contexts
                .iter()
                .position(|d| d.name.starts_with("colima"));
            let i = first_colima.unwrap_or(0);
            docker_contexts[i].is_current = true;
        }
        // A world with no `probe` and no `linux_host` is a Mac (the Apple Virtualization worlds): this computer is Apple silicon with
        // Homebrew, and has Colima when the world has it, so the first run is the Mac's three steps. Only this computer: an SSH host of
        // the same world keeps the file's facts (a Linux server).
        let probe = file.probe;
        let mut local_probe = None;
        if !file.linux_host && probe == ProbeFacts::default() {
            let mut mac = probe.clone();
            mac.os = "macos-15.1".into();
            mac.arch = "aarch64".into();
            mac.package_managers = vec!["brew".into()];
            mac.pkexec = false;
            mac.kvm = KvmFact::Missing;
            mac.krunkit_eligible = true;
            mac.shell = "zsh".into();
            mac.qemu = false;
            if file.colima_installed {
                mac.colima_version = Some("0.9.1".into());
                mac.colima_path = Some("/opt/homebrew/bin/colima".into());
            }
            local_probe = Some(mac);
        }
        Inner {
            now: file.now,
            colima_installed: file.colima_installed,
            failing: file.failing,
            linux_host: file.linux_host,
            nodes,
            operations: vec![],
            op_seq: 0,
            listeners: vec![],
            settings: file.settings.unwrap_or_default(),
            login_item: false,
            docker_contexts,
            system_socket_there,
            ssh_hosts: file.ssh_hosts,
            kubeconfig: file.kubeconfig,
            host: file.host,
            probe,
            local_probe,
            port_forwards: vec![],
            next_local_port: 18080,
            scaled: Default::default(),
            opened_shells: vec![],
            activity: vec![],
            process_ticks: 0,
            desktop: file.docker_desktop,
            orbstack: file.orbstack,
        }
    }

    pub fn ago(&self, seconds: i64) -> Timestamp {
        self.now - ChronoDuration::seconds(seconds)
    }

    /// The architecture of images the host pulls (`amd64` on Linux, `arm64` on the Mac the worlds were made on).
    pub fn image_arch(&self) -> &'static str {
        if self.linux_host {
            "amd64"
        } else {
            "arm64"
        }
    }

    /// Colima's word for the host's architecture.
    pub fn machine_arch(&self) -> &'static str {
        if self.linux_host {
            "x86_64"
        } else {
            "aarch64"
        }
    }

    /// Fails when the world is `error`.
    pub fn check(&self) -> DeskResult<()> {
        if self.failing {
            return Err(DeskError::new(
                ErrorCode::CommandFailed,
                "The fake world fails every call (world error)",
            )
            .with_recovery("Run with another world"));
        }
        Ok(())
    }

    pub fn find(&self, id: &TargetId) -> DeskResult<usize> {
        self.nodes
            .iter()
            .position(|n| &n.id() == id)
            .ok_or_else(|| DeskError::target_not_found(id))
    }

    /// The reachability the Connections page shows (a Colima node's follows its machine).
    pub fn reach_of(&self, n: &Node) -> Reachability {
        match &n.machine {
            Some((m, _)) if m.status == MachineStatus::Running => {
                Reachability::Reachable { latency_ms: 1 }
            }
            Some((m, _)) => Reachability::Unreachable {
                error: DeskError::machine_not_running(&m.name),
                since: self.now,
            },
            None => n.reach.clone(),
        }
    }

    fn reachable(&self, n: &Node) -> DeskResult<()> {
        match self.reach_of(n) {
            Reachability::Reachable { .. } => Ok(()),
            Reachability::Unreachable { error, .. } => Err(error),
            Reachability::Connecting => Err(DeskError::new(
                ErrorCode::HostUnreachable,
                format!("Still connecting to {}", n.name()),
            )),
        }
    }

    /// A Colima machine (any status).
    pub fn colima(&self, id: &TargetId) -> DeskResult<usize> {
        self.check()?;
        if !self.colima_installed {
            return Err(DeskError::colima_not_installed());
        }
        let i = self.find(id)?;
        if !self.nodes[i].is_colima() {
            return Err(DeskError::unsupported(
                "The machine life cycle",
                self.nodes[i].name(),
            ));
        }
        Ok(i)
    }

    /// A target that speaks the Docker API and answers.
    pub fn docker(&self, id: &TargetId) -> DeskResult<usize> {
        self.check()?;
        let i = self.find(id)?;
        let n = &self.nodes[i];
        if matches!(n.conn.kind, TargetKind::Kube { .. }) {
            return Err(DeskError::unsupported("Docker", n.name()));
        }
        self.reachable(n)?;
        Ok(i)
    }

    /// A Kubernetes target that answers: a kube connection, or the cluster of a Colima machine (`kube/colima`).
    pub fn kube(&self, id: &TargetId) -> DeskResult<usize> {
        self.check()?;
        if let Some(i) = self
            .nodes
            .iter()
            .position(|n| &n.id() == id && matches!(n.conn.kind, TargetKind::Kube { .. }))
        {
            self.reachable(&self.nodes[i])?;
            return Ok(i);
        }
        for (i, n) in self.nodes.iter().enumerate() {
            if let TargetKind::Colima { profile } = &n.conn.kind {
                if &TargetId::kube(DEFAULT_KUBECONFIG, &colima_kube_context(profile)) == id {
                    self.reachable(n)?;
                    if !n.machine.as_ref().is_some_and(|(m, _)| m.kubernetes) {
                        return Err(DeskError::new(
                            ErrorCode::KubernetesOff,
                            format!("Kubernetes is off on {}", n.name()),
                        )
                        .with_recovery(format!(
                            "Turn Kubernetes on for {}, then try again",
                            n.name()
                        )));
                    }
                    return Ok(i);
                }
            }
        }
        Err(DeskError::target_not_found(id))
    }

    // ---- operations ----

    pub fn begin_op(
        &mut self,
        kind: OperationKind,
        target: &TargetId,
        subject: Option<String>,
    ) -> String {
        self.op_seq += 1;
        let id = format!("op-{}", self.op_seq);
        self.operations.push(DeskOperation {
            id: id.clone(),
            kind,
            target: target.clone(),
            subject,
            progress: vec![],
            fraction: None,
            state: OperationState::Running,
            error: None,
            started: self.now,
            steps: vec![],
            downloaded_bytes: None,
            purpose: None,
        });
        if self.operations.len() > 50 {
            self.operations.remove(0);
        }
        self.publish();
        id
    }

    pub fn op_mut(&mut self, id: &str) -> Option<&mut DeskOperation> {
        self.operations.iter_mut().find(|o| o.id == id)
    }

    pub fn op_progress(&mut self, id: &str, line: impl Into<String>) {
        if let Some(o) = self.op_mut(id) {
            o.progress.push(line.into());
        }
        self.publish();
    }

    pub fn op_finish(&mut self, id: &str, error: Option<DeskError>) {
        if let Some(o) = self.op_mut(id) {
            o.state = match &error {
                None => OperationState::Succeeded,
                Some(e) if e.code == ErrorCode::Cancelled => OperationState::Cancelled,
                Some(_) => OperationState::Failed,
            };
            if error.is_none() {
                o.fraction = Some(1.0);
            }
            o.error = error;
        }
        self.publish();
    }

    pub fn op_cancelled(&self, id: &str) -> bool {
        self.operations
            .iter()
            .any(|o| o.id == id && o.state == OperationState::Cancelled)
    }

    pub fn publish(&mut self) {
        let ops = self.operations.clone();
        self.listeners.retain(|tx| tx.try_send(ops.clone()).is_ok());
    }

    /// One line of the local activity log, for actions on targets that are not the local Colima machines.
    pub fn record(&mut self, idx: usize, action: impl Into<String>, result: ActivityResult) {
        let n = &self.nodes[idx];
        if n.is_colima() {
            return;
        }
        let entry = ActivityEntry {
            time: self.now,
            target: n.id(),
            target_name: n.name().to_string(),
            action: action.into(),
            result,
        };
        self.activity.push(entry);
    }

    pub fn set_machine_status(&mut self, idx: usize, status: MachineStatus) {
        if let Some((m, _)) = &mut self.nodes[idx].machine {
            m.status = status;
            m.docker_socket = (status == MachineStatus::Running
                && m.runtime == ContainerRuntime::Docker)
                .then(|| colima_socket(&m.name));
        }
    }
}
