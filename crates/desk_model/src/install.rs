// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Install Colima (design `ux1-design`, O2): what the probe of a host finds, the plan of steps, and the `Install` client that probes,
//! plans and runs a step. Owned by job J2; Step 0 only fixes the names so the other jobs never open the shared files.
//!
//! Nothing here runs anything: the fake world answers from its file (`desk_fakes::install`), the live client is
//! `desk_core::install`. Both are stubs until J2 builds them.

use crate::{DeskError, DeskResult, EventStream, TargetId};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// Whether the person can be administrator on the host (`sudo -n true`, then `pkexec` for this computer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SudoFact {
    /// `sudo` works without a password (design case 12).
    #[default]
    Passwordless,
    /// `sudo` asks for a password (case 13: a terminal).
    AsksPassword,
    /// No sudo at all (case 10).
    No,
}

/// What `/dev/kvm` allows the person (design case 18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KvmFact {
    /// `/dev/kvm` exists and the person may use it.
    #[default]
    Usable,
    /// `/dev/kvm` exists, the person is not in the `kvm` group.
    NotInGroup,
    /// There is no `/dev/kvm`.
    Missing,
}

/// What the probe of a host finds. The defaults describe a healthy Ubuntu 24.04 on x86_64 with everything installed; a world file
/// (`"probe": { .. }`) says only what differs. J2 fills in how the live probe reads each fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProbeFacts {
    /// The system as `/etc/os-release` (or `sw_vers`) says: `ubuntu-24.04`, `fedora-41`, `macos-15.1`, `nixos-24.11`.
    pub os: String,
    /// `x86_64` or `aarch64`.
    pub arch: String,
    /// The package managers found with `command -v`, by program name: `apt-get`, `dnf`, `pacman`, `yay`, `zypper`, `nix`, `brew`, `port`.
    pub package_managers: Vec<String>,
    pub sudo: SudoFact,
    /// `pkexec` and a polkit agent are there (this computer's desktop).
    pub pkexec: bool,
    pub kvm: KvmFact,
    /// `github.com` answers (a HEAD of the release URL).
    pub online: bool,
    /// Colima's version when it is installed; `None`: take the world's own (`colima_installed`).
    pub colima_version: Option<String>,
    pub lima: bool,
    /// A `qemu-system-*` program is there.
    pub qemu: bool,
    /// The `docker` command is there.
    pub docker_cli: bool,
}

impl Default for ProbeFacts {
    fn default() -> Self {
        Self {
            os: "ubuntu-24.04".into(),
            arch: "x86_64".into(),
            package_managers: vec!["apt-get".into()],
            sudo: SudoFact::default(),
            pkexec: true,
            kvm: KvmFact::default(),
            online: true,
            colima_version: None,
            lima: true,
            qemu: true,
            docker_cli: true,
        }
    }
}

/// One step of the plan: its words, its tag and the exact command (what Copy Commands copies and the button runs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallPlanStep {
    pub id: String,
    pub words: String,
    /// `needs administrator`, `about 1 minute`, `already there`.
    pub tag: Option<String>,
    pub command: String,
    pub needs_admin: bool,
}

/// The steps for a host, in order.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct InstallPlan {
    pub steps: Vec<InstallPlanStep>,
}

/// What a running step reports.
#[derive(Debug, Clone, PartialEq)]
pub enum InstallEvent {
    /// A line the step's command printed.
    Output(String),
    /// A download's progress, 0.0 to 1.0.
    Progress(f32),
}

/// Install Colima on this computer or an SSH host: probe it, plan the steps, run one step, cancel. Every call says "Not built yet" until a
/// client (the fake world, `desk_core::install`) overrides it.
///
/// Next consumer: the install page (`desk_ui::install`) on Machines, the first run and the Connections detail.
#[async_trait]
pub trait Install: Send + Sync {
    /// What the host `target` has (OS, package managers, sudo, Colima, Lima, QEMU, Docker command, KVM, network).
    async fn probe(&self, _target: &TargetId) -> DeskResult<ProbeFacts> {
        Err(DeskError::not_built_yet())
    }
    /// The steps for these facts (the design's case table).
    async fn plan(&self, _target: &TargetId, _facts: &ProbeFacts) -> DeskResult<InstallPlan> {
        Err(DeskError::not_built_yet())
    }
    /// Runs one step; its output and progress come on the stream, which ends when the step ends (an error is the last item).
    async fn run_step(
        &self,
        _target: &TargetId,
        _step: &InstallPlanStep,
    ) -> DeskResult<EventStream<InstallEvent>> {
        Err(DeskError::not_built_yet())
    }
    /// Stops after the step that is running.
    async fn cancel(&self, _target: &TargetId) -> DeskResult<()> {
        Err(DeskError::not_built_yet())
    }
}
