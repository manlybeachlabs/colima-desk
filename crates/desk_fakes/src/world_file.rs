//! The JSON schema of `fixtures/worlds/*.json`. The files are the source of the fake worlds (strategy step 1).

use desk_model::*;
use serde::Deserialize;

/// What a Docker (and Kubernetes) target holds.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct EngineContent {
    #[serde(default)]
    pub containers: Vec<Container>,
    #[serde(default)]
    pub images: Vec<ContainerImage>,
    #[serde(default)]
    pub volumes: Vec<Volume>,
    #[serde(default)]
    pub networks: Vec<Network>,
    #[serde(default)]
    pub pods: Vec<Pod>,
    #[serde(default)]
    pub services: Vec<KubeService>,
}

/// A Colima machine with what runs in it.
#[derive(Debug, Clone, Deserialize)]
pub struct MachineEntry {
    pub machine: Machine,
    pub config: MachineConfig,
    #[serde(flatten)]
    pub content: EngineContent,
}

/// A stored connection (SSH host, TCP host, Kubernetes context) with what the fake knows about it.
#[derive(Debug, Clone, Deserialize)]
pub struct RemoteEntry {
    pub connection: Connection,
    pub reachability: Reachability,
    #[serde(default)]
    pub last_seen: Option<Timestamp>,
    #[serde(default)]
    pub engine_info: Option<EngineInfo>,
    #[serde(default)]
    pub kube_version: Option<String>,
    #[serde(default)]
    pub namespaces: Vec<String>,
    #[serde(flatten)]
    pub content: EngineContent,
    /// A big cluster names how many pods it has instead of listing them (`k8s-big`: 1550 pods in 53 namespaces, R07).
    #[serde(default)]
    pub generate_pods: Option<GeneratePods>,
}

/// How many pods a big fake cluster makes (`kube_synth::generate_pods`).
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct GeneratePods {
    pub pods: usize,
    pub namespaces: usize,
}

impl WorldFile {
    /// Fills in what the file only names: the pods of a big cluster.
    pub fn expanded(mut self) -> Self {
        let now = self.now;
        for r in &mut self.remote {
            if let Some(g) = r.generate_pods {
                if r.content.pods.is_empty() {
                    r.content.pods = crate::kube_synth::generate_pods(g.pods, g.namespaces, now);
                    let mut ns: Vec<String> =
                        r.content.pods.iter().map(|p| p.namespace.clone()).collect();
                    ns.extend(["kube-system".to_string()]);
                    ns.sort();
                    ns.dedup();
                    r.namespaces = ns;
                }
            }
        }
        self
    }
}

/// How Docker Desktop stands in a world (the Migrate sheet's source): not installed (the default: no `docker_desktop` at all), installed
/// but not running, or running with what it has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DesktopStatus {
    #[default]
    NotInstalled,
    NotRunning,
    Running,
}

/// The fake Docker Desktop of a world: what it has (images, volumes, containers, as the Migrate plan reads them) and the names it cannot
/// give (the first copy of one of them fails, as when Docker Desktop stops during it; a second try works).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct DesktopFile {
    #[serde(default)]
    pub status: DesktopStatus,
    #[serde(flatten)]
    pub inventory: MigrationInventory,
    #[serde(default)]
    pub fail: Vec<String>,
    /// The free disk room of the machine a copy goes to (`migrate-low-disk`); none means plenty.
    #[serde(default)]
    pub free_bytes: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorldFile {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The fake clock: every date of the world is relative to it, so pictures never change.
    pub now: Timestamp,
    pub colima_installed: bool,
    /// The host is a Linux computer (Colima with QEMU on x86_64): what the fake makes (a pulled image's architecture, a new machine's
    /// architecture, the Lima log) is that host's, not a Mac's. The `*-linux` worlds say so.
    #[serde(default)]
    pub linux_host: bool,
    /// Every call fails (world `error`).
    #[serde(default)]
    pub failing: bool,
    #[serde(default)]
    pub machines: Vec<MachineEntry>,
    #[serde(default)]
    pub remote: Vec<RemoteEntry>,
    /// The fake `~/.ssh/config`.
    #[serde(default)]
    pub ssh_hosts: Vec<SshHostEntry>,
    /// The fake `~/.kube/config`.
    pub kubeconfig: Kubeconfig,
    /// The fake Docker contexts (local ones and the ssh:// and tcp:// ones Import offers).
    #[serde(default)]
    pub docker_contexts: Vec<DeskContext>,
    #[serde(default)]
    pub settings: Option<DeskSettings>,
    pub host: HostResources,
    /// What the install probe finds on this host (`os`, `arch`, `package_managers`, `sudo`, `pkexec`, `kvm`, `online`,
    /// `colima_version`, `lima`, `qemu`, `docker_cli`); every fact left out has [`ProbeFacts`]'s default (a healthy Ubuntu 24.04).
    #[serde(default)]
    pub probe: ProbeFacts,
    /// Docker Desktop on this computer, for File > Migrate from Docker Desktop… (the Mac worlds `migrate*`).
    #[serde(default)]
    pub docker_desktop: DesktopFile,
    /// OrbStack as a second source of the copy (ia-S68, the worlds `migrate-orbstack*`): same shape as `docker_desktop`.
    #[serde(default)]
    pub orbstack: DesktopFile,
}
