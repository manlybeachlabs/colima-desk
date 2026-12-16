// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Commands page: copyable terminal commands for the selected target. Twin of `Sources/FeatureCommands`.
//!
//! A Colima machine lists Docker, Colima and Kubernetes groups; another Docker target (a remote host, a local socket) lists only the
//! Docker group, built with `--context` and `DOCKER_HOST`. The page copies through a delegate action; the shell owns the clipboard.

use crate::app::Page;
use crate::deps::NavigationRequest;
use crate::settings::{context_of_machine, machine_of_context};
use crate::{Effect, Shared};
use desk_model::{
    ContainerRuntime, DeskContext, DeskError, ErrorCode, Machine, MachineArch, MachineConfig,
    MachineStatus, MountType, PortForwarder, TargetId, VmType,
};

#[derive(Clone, Debug, PartialEq)]
pub struct CommandItem {
    pub id: String,
    pub name: String,
    pub line: String,
    pub command: String,
}

impl CommandItem {
    fn new(id: &str, name: &str, line: impl Into<String>, command: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            line: line.into(),
            command: command.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommandGroup {
    pub id: String,
    pub title: String,
    pub icon: &'static str,
    pub line: String,
    pub items: Vec<CommandItem>,
}

// ---- the builder: pure functions of the machine and its settings -----------------------------------------------------------------------

pub fn profile_flag(name: &str) -> String {
    if name == "default" {
        String::new()
    } else {
        format!(" --profile {}", quote(name))
    }
}

/// Wraps a word in single quotes when a shell would split or expand it.
pub fn quote(word: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "_@%+=:,./-$".contains(c);
    if !word.is_empty() && word.chars().all(safe) {
        return word.to_string();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

fn number(v: f64) -> String {
    if v == v.round() {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

pub fn docker_socket(machine: &Machine) -> String {
    machine
        .docker_socket
        .clone()
        .unwrap_or_else(|| format!("$HOME/.colima/{}/docker.sock", machine.name))
}

fn vm_type(v: VmType) -> &'static str {
    match v {
        VmType::Vz => "vz",
        VmType::Qemu => "qemu",
        VmType::Krunkit => "krunkit",
    }
}
fn runtime(v: ContainerRuntime) -> &'static str {
    match v {
        ContainerRuntime::Docker => "docker",
        ContainerRuntime::Containerd => "containerd",
        ContainerRuntime::Incus => "incus",
    }
}
fn mount_type(v: MountType) -> &'static str {
    match v {
        MountType::Virtiofs => "virtiofs",
        MountType::Sshfs => "sshfs",
        MountType::NineP => "9p",
    }
}

/// `colima start` with the settings of the machine.
pub fn start_command(c: &MachineConfig) -> String {
    let mut parts = vec![format!("colima start{}", profile_flag(&c.name))];
    parts.push(format!("--cpus {}", c.cpus));
    parts.push(format!("--memory {}", number(c.memory_gib)));
    parts.push(format!("--disk {}", c.disk_gib));
    if c.root_disk_gib != 20 {
        parts.push(format!("--root-disk {}", c.root_disk_gib));
    }
    parts.push(format!("--vm-type {}", vm_type(c.vm_type)));
    parts.push(format!("--runtime {}", runtime(c.runtime)));
    match c.arch {
        MachineArch::Host => {}
        MachineArch::Aarch64 => parts.push("--arch aarch64".into()),
        MachineArch::X86_64 => parts.push("--arch x86_64".into()),
    }
    parts.push(format!("--mount-type {}", mount_type(c.mount_type)));
    if c.kubernetes {
        parts.push("--kubernetes".into());
        if let Some(v) = c.kubernetes_version.as_ref().filter(|v| !v.is_empty()) {
            parts.push(format!("--kubernetes-version {}", quote(v)));
        }
    }
    if c.vz_rosetta {
        parts.push("--vz-rosetta".into());
    }
    for m in &c.mounts {
        let loc = format!("{}{}", m.location, if m.writable { ":w" } else { "" });
        parts.push(format!("--mount {}", quote(&loc)));
    }
    if c.network_address {
        parts.push("--network-address".into());
    }
    for d in &c.dns {
        parts.push(format!("--dns {}", quote(d)));
    }
    for (k, v) in &c.env {
        parts.push(format!("--env {}", quote(&format!("{k}={v}"))));
    }
    if let Some(h) = c.hostname.as_ref().filter(|h| !h.is_empty()) {
        parts.push(format!("--hostname {}", quote(h)));
    }
    if c.ssh_agent {
        parts.push("--ssh-agent".into());
    }
    match c.port_forwarder {
        PortForwarder::Ssh => {}
        PortForwarder::Grpc => parts.push("--port-forwarder grpc".into()),
        PortForwarder::None => parts.push("--port-forwarder none".into()),
    }
    parts.push(if c.activate {
        "--activate".into()
    } else {
        "--activate=false".into()
    });
    parts.join(" ")
}

/// The groups of one Colima machine.
pub fn machine_groups(machine: &Machine, config: &MachineConfig) -> Vec<CommandGroup> {
    let flag = profile_flag(&machine.name);
    let context = context_of_machine(&machine.name);
    let mut docker = vec![
        CommandItem::new(
            "docker-context",
            "Use this machine for Docker",
            "Makes the machine the current Docker context.",
            format!("docker context use {context}"),
        ),
        CommandItem::new(
            "docker-host",
            "Point one shell at it",
            "Sets DOCKER_HOST for the terminal you paste it in.",
            format!("export DOCKER_HOST=unix://{}", docker_socket(machine)),
        ),
        CommandItem::new(
            "docker-once",
            "Run one command on it",
            "Lists the machine's containers without changing the context.",
            format!("docker --context {context} ps"),
        ),
    ];
    if config.runtime != ContainerRuntime::Docker {
        let command = if config.runtime == ContainerRuntime::Containerd {
            format!("colima nerdctl{flag} -- ps")
        } else {
            format!("colima ssh{flag} -- incus list")
        };
        docker = vec![CommandItem::new(
            "docker-runtime",
            "List what runs",
            format!("This machine uses {}, not Docker.", runtime(config.runtime)),
            command,
        )];
    }
    let colima = vec![
        CommandItem::new(
            "colima-ssh",
            "Open a shell in the machine",
            "Logs in to the virtual machine.",
            format!("colima ssh{flag}"),
        ),
        CommandItem::new(
            "colima-start",
            "Start with these settings",
            "Starts the machine the way it is set up now.",
            start_command(config),
        ),
        CommandItem::new(
            "colima-stop",
            "Stop the machine",
            "Stops the virtual machine and everything in it.",
            format!("colima stop{flag}"),
        ),
        CommandItem::new(
            "colima-restart",
            "Restart the machine",
            "Stops and starts it again.",
            format!("colima restart{flag}"),
        ),
        CommandItem::new(
            "colima-status",
            "Show its status",
            "Prints the runtime, address and socket.",
            format!("colima status{flag}"),
        ),
    ];
    let kube = if config.kubernetes {
        vec![
            CommandItem::new(
                "kube-context",
                "Use this machine for kubectl",
                "Makes the machine's cluster the current context.",
                format!("kubectl config use-context {context}"),
            ),
            CommandItem::new(
                "kube-once",
                "Run one command on it",
                "Lists pods without changing the context.",
                format!("kubectl --context {context} get pods --all-namespaces"),
            ),
        ]
    } else {
        vec![]
    };
    vec![
        CommandGroup {
            id: "docker".into(),
            title: "Docker".into(),
            icon: "box",
            line: "Talk to the machine's engine from a terminal.".into(),
            items: docker,
        },
        CommandGroup {
            id: "colima".into(),
            title: "Colima".into(),
            icon: "terminal",
            line: "Control the machine itself.".into(),
            items: colima,
        },
        CommandGroup {
            id: "kubernetes".into(),
            title: "Kubernetes".into(),
            icon: "package",
            line: if config.kubernetes {
                "Use the machine's cluster.".into()
            } else {
                "Kubernetes is off on this machine.".into()
            },
            items: kube,
        },
    ]
}

/// The one group of a Docker target that is not a Colima machine (a remote host, a local socket): docker with `--host`.
pub fn docker_target_groups(name: &str, endpoint: &str) -> Vec<CommandGroup> {
    // This computer's own engine, a local socket: the line names the computer, not the engine's connection name ("Docker").
    let name = if endpoint.starts_with("unix://") {
        "Docker on this computer"
    } else {
        name
    };
    vec![CommandGroup {
        id: "docker".into(),
        title: "Docker".into(),
        icon: "box",
        line: format!("Talk to {name} from a terminal."),
        items: vec![
            CommandItem::new(
                "docker-host",
                "Point one shell at it",
                "Sets DOCKER_HOST for the terminal you paste it in.",
                format!("export DOCKER_HOST={endpoint}"),
            ),
            CommandItem::new(
                "docker-once",
                "Run one command on it",
                "Lists its containers without changing the context.",
                format!("docker --host {endpoint} ps"),
            ),
        ],
    }]
}

/// The "Get started" commands (as the reference app lists them).
pub fn get_started() -> Vec<CommandItem> {
    vec![
        CommandItem::new(
            "start-docker",
            "Main command",
            "Build and run containers, and more.",
            "docker help",
        ),
        CommandItem::new(
            "start-compose",
            "Compose",
            "Build and run multiple containers at once.",
            "docker compose",
        ),
        CommandItem::new(
            "start-run",
            "Run a container",
            "Start an example server and open it at localhost.",
            "docker run -it -p 80:80 docker/getting-started",
        ),
    ]
}

// ---- state ---------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    NoTarget,
    Loading,
    Loaded,
    Failed(DeskError),
    /// Colima is not installed (the read says so).
    NotInstalled,
}

/// What the target on show is.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    Machine(Machine),
    /// A Docker target that is not a Colima machine: its name and endpoint.
    Docker {
        name: String,
        endpoint: String,
    },
}

/// Where docker commands go, against the target on show ("Get started").
#[derive(Clone, Debug, PartialEq)]
pub enum GetStarted {
    InUse(String),
    /// docker commands use the machine `target`, not `machine`.
    Differs {
        target: String,
        machine: String,
    },
    /// docker commands go to `engine`, an engine that is not a Colima machine ("kiri", "OrbStack"), not to `machine`.
    Elsewhere {
        engine: String,
        machine: String,
    },
    /// The machine on show is docker's target and is stopped.
    Waiting(String),
}

impl GetStarted {
    pub fn sentence(&self) -> String {
        match self {
            GetStarted::InUse(m) => format!("docker and docker compose in Terminal use {m}."),
            GetStarted::Elsewhere { engine, machine } => {
                format!("docker commands in Terminal go to {engine}, not Colima. Use {machine} for them:")
            }
            GetStarted::Differs { target, machine } => {
                format!("docker commands in Terminal use {target}, not {machine}.")
            }
            GetStarted::Waiting(m) => {
                format!("{m} is stopped. docker commands wait for it.")
            }
        }
    }
}

/// The banner over the commands when the machine on show is not running.
#[derive(Clone, Debug, PartialEq)]
pub enum StoppedBanner {
    Stopped(String),
    Starting(String),
    Failed(String),
}

impl StoppedBanner {
    pub fn sentence(&self) -> String {
        match self {
            StoppedBanner::Stopped(m) => format!("{m} is stopped. Start it to use these commands."),
            StoppedBanner::Starting(m) => format!("Starting {m}…"),
            StoppedBanner::Failed(m) => format!("{m} didn't start."),
        }
    }
    pub fn button(&self) -> Option<String> {
        match self {
            StoppedBanner::Stopped(m) => Some(format!("Start {m}")),
            StoppedBanner::Starting(_) => None,
            StoppedBanner::Failed(_) => Some("Try Again".into()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommandsState {
    pub target: Shared<Option<TargetId>>,
    pub phase: Phase,
    pub shown: Option<Shown>,
    pub groups: Vec<CommandGroup>,
    /// The id of the command copied last.
    pub copied: Option<String>,
    /// The docker context now current (read with the target): where docker commands go.
    pub docker_context: Option<String>,
    pub switching: bool,
    /// The sentence of a failed switch or start.
    pub problem: Option<String>,
    pub start_failed: bool,
    pub starting: bool,
}

impl CommandsState {
    pub fn new(target: Shared<Option<TargetId>>) -> Self {
        Self {
            target,
            phase: Phase::NoTarget,
            shown: None,
            groups: vec![],
            copied: None,
            docker_context: None,
            switching: false,
            problem: None,
            start_failed: false,
            starting: false,
        }
    }

    pub fn machine(&self) -> Option<&Machine> {
        match &self.shown {
            Some(Shown::Machine(m)) => Some(m),
            _ => None,
        }
    }

    /// The toolbar subtitle after the shell's picker: the machine's state; none before it is read.
    pub fn subtitle(&self) -> Option<String> {
        let m = self.machine()?;
        (self.phase == Phase::Loaded).then(|| match m.status {
            MachineStatus::Running => "running".to_string(),
            MachineStatus::Stopped => "stopped".to_string(),
            MachineStatus::Starting => "starting".to_string(),
            MachineStatus::Stopping => "stopping".to_string(),
            MachineStatus::Error => "error".to_string(),
        })
    }

    pub fn get_started(&self) -> Option<GetStarted> {
        let machine = self.machine()?;
        if self.phase != Phase::Loaded
            || !self
                .groups
                .iter()
                .any(|g| g.items.iter().any(|i| i.id == "docker-context"))
        {
            return None;
        }
        let current = self.docker_context.as_deref()?;
        if machine_of_context(current).as_deref() == Some(machine.name.as_str()) {
            return Some(if machine.status == MachineStatus::Running {
                GetStarted::InUse(machine.name.clone())
            } else {
                GetStarted::Waiting(machine.name.clone())
            });
        }
        Some(match machine_of_context(current) {
            Some(target) => GetStarted::Differs {
                target,
                machine: machine.name.clone(),
            },
            None => GetStarted::Elsewhere {
                engine: desk_model::engine_names::engine_of_context(current),
                machine: machine.name.clone(),
            },
        })
    }

    /// Apps that read /var/run/docker.sock directly skip docker's contexts; the DOCKER_HOST of the machine on show sends them to it.
    pub fn socket_line(&self) -> Option<(String, String)> {
        let m = self.machine()?;
        if self.phase != Phase::Loaded
            || !self
                .groups
                .iter()
                .any(|g| g.items.iter().any(|i| i.id == "docker-host"))
        {
            return None;
        }
        Some((
            format!("Apps that read /var/run/docker.sock directly (some IDEs, Testcontainers) don't use Colima. To send them to {}, set:", m.name),
            format!("DOCKER_HOST=unix://{}", docker_socket(m)),
        ))
    }

    /// The groups on show: "Use this machine for Docker" only when docker commands go elsewhere.
    pub fn visible_groups(&self) -> Vec<CommandGroup> {
        match self.get_started() {
            Some(GetStarted::InUse(_)) | Some(GetStarted::Waiting(_)) => self
                .groups
                .iter()
                .cloned()
                .map(|mut g| {
                    g.items.retain(|i| i.id != "docker-context");
                    g
                })
                .collect(),
            _ => self.groups.clone(),
        }
    }

    pub fn stopped_banner(&self) -> Option<StoppedBanner> {
        let m = self.machine()?;
        if self.phase != Phase::Loaded {
            return None;
        }
        if self.starting {
            return Some(StoppedBanner::Starting(m.name.clone()));
        }
        match m.status {
            MachineStatus::Running => None,
            MachineStatus::Starting | MachineStatus::Stopping => {
                Some(StoppedBanner::Starting(m.name.clone()))
            }
            MachineStatus::Error => Some(StoppedBanner::Failed(m.name.clone())),
            MachineStatus::Stopped if self.start_failed => {
                Some(StoppedBanner::Failed(m.name.clone()))
            }
            MachineStatus::Stopped => Some(StoppedBanner::Stopped(m.name.clone())),
        }
    }

    /// What the menu item "Copy Docker Context Command" copies.
    pub fn copy_docker_context_command(&self) -> Option<String> {
        let t = self.target.get()?;
        let name = t.as_str().strip_prefix("colima/")?;
        Some(format!("docker context use {}", context_of_machine(name)))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CommandsAction {
    OnAppear,
    RetryTapped,
    TargetChanged(Option<TargetId>),
    Loaded {
        shown: Shown,
        groups: Vec<CommandGroup>,
        contexts: Vec<DeskContext>,
    },
    LoadFailed(DeskError),
    CopyTapped {
        id: String,
        command: String,
    },
    CopyDone(String),
    /// "Use for docker commands" in Get started.
    UseForDockerTapped,
    DockerSwitched(Result<Vec<DeskContext>, DeskError>),
    /// Start in the stopped banner (Start default, Try Again).
    StartTapped,
    StartFinished(Option<DeskError>),
    /// No machine: Customize… opens Machines on the new machine sheet.
    CreateMachineTapped,
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Load,
    Target,
}

fn load(state: &mut CommandsState, quiet: bool) -> Effect<CommandsAction> {
    let Some(target) = state.target.get() else {
        state.phase = Phase::NoTarget;
        state.shown = None;
        state.groups = vec![];
        return Effect::cancel(CancelID::Load);
    };
    if !quiet || state.phase != Phase::Loaded {
        state.phase = Phase::Loading;
    }
    Effect::run_with("load commands", move |deps, send| async move {
        let c = &deps.clients;
        let contexts = c.system.docker_contexts().await.unwrap_or_default();
        if let Some(profile) = target.as_str().strip_prefix("colima/") {
            let machine = c.machines.details(&target).await;
            let config = c.machines.config(&target).await;
            match (machine, config) {
                (Ok(m), Ok(cfg)) => {
                    let groups = machine_groups(&m, &cfg);
                    let _ = profile;
                    send.send(CommandsAction::Loaded {
                        shown: Shown::Machine(m),
                        groups,
                        contexts,
                    });
                }
                (Err(e), _) | (_, Err(e)) => send.send(CommandsAction::LoadFailed(e)),
            }
        } else {
            let endpoint = target
                .as_str()
                .strip_prefix("docker/")
                .unwrap_or(target.as_str())
                .to_string();
            let name = c
                .connections
                .list()
                .await
                .ok()
                .and_then(|l| l.into_iter().find(|s| s.connection.id() == target))
                .map(|s| s.connection.name)
                .unwrap_or_else(|| endpoint.clone());
            send.send(CommandsAction::Loaded {
                groups: docker_target_groups(&name, &endpoint),
                shown: Shown::Docker { name, endpoint },
                contexts,
            });
        }
    })
    .cancellable(CancelID::Load, true)
}

pub fn reduce(state: &mut CommandsState, action: CommandsAction) -> Vec<Effect<CommandsAction>> {
    use CommandsAction as A;
    let effect = match action {
        A::OnAppear => Effect::merge([
            load(state, false),
            Effect::observe_shared("target", &state.target, A::TargetChanged)
                .cancellable(CancelID::Target, true),
        ]),
        A::RetryTapped => load(state, false),
        A::TargetChanged(_) => load(state, false),
        A::Loaded {
            shown,
            groups,
            contexts,
        } => {
            state.shown = Some(shown);
            state.groups = groups;
            state.docker_context = contexts
                .iter()
                .find(|c| c.is_current)
                .map(|c| c.name.clone());
            state.phase = Phase::Loaded;
            state.starting = false;
            Effect::none()
        }
        A::LoadFailed(error) => {
            state.shown = None;
            state.groups = vec![];
            state.phase = if error.code == ErrorCode::ColimaNotInstalled {
                Phase::NotInstalled
            } else {
                Phase::Failed(error)
            };
            Effect::none()
        }
        // The clipboard is the host's; the mark follows the copy.
        A::CopyTapped { id, command } => {
            Effect::run_with("copy a command", move |deps, send| async move {
                deps.host.copy(command);
                send.send(A::CopyDone(id));
            })
        }
        A::CopyDone(id) => {
            state.copied = Some(id);
            Effect::none()
        }
        A::UseForDockerTapped => {
            let Some(GetStarted::Differs { machine, .. } | GetStarted::Elsewhere { machine, .. }) =
                state.get_started()
            else {
                return vec![];
            };
            if state.switching {
                return vec![];
            }
            state.switching = true;
            state.problem = None;
            let context = context_of_machine(&machine);
            Effect::run_with("use for docker", move |deps, send| async move {
                let system = &deps.clients.system;
                let result = match system.use_docker_context(&context).await {
                    Ok(()) => system.docker_contexts().await,
                    Err(e) => Err(e),
                };
                send.send(A::DockerSwitched(result.map_err(|e| {
                    DeskError::new(
                        e.code,
                        format!("Couldn't make docker commands use {machine}. {}", e.message),
                    )
                })));
            })
        }
        A::DockerSwitched(Ok(contexts)) => {
            state.switching = false;
            state.docker_context = contexts
                .iter()
                .find(|c| c.is_current)
                .map(|c| c.name.clone());
            Effect::none()
        }
        A::DockerSwitched(Err(error)) => {
            state.switching = false;
            state.problem = Some(error.message);
            Effect::none()
        }
        A::StartTapped => {
            let Some(banner) = state.stopped_banner() else {
                return vec![];
            };
            if banner.button().is_none() {
                return vec![];
            }
            let Some(target) = state.target.get() else {
                return vec![];
            };
            state.problem = None;
            state.start_failed = false;
            state.starting = true;
            Effect::run_with("start machine", move |deps, send| async move {
                let r = deps.clients.machines.start(&target).await;
                send.send(A::StartFinished(r.err()));
            })
        }
        A::StartFinished(error) => {
            state.starting = false;
            if let Some(e) = error {
                state.problem = Some(e.message);
                state.start_failed = true;
            }
            load(state, true)
        }
        A::CreateMachineTapped => Effect::fire_and_forget("customize", |deps| async move {
            deps.navigator
                .open(NavigationRequest::page(Page::Machines).with_selection("new?name=default"));
        }),
    };
    vec![effect]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Deps, Exhaustivity, Navigator, Reduce, TcaStore};
    use desk_model::DeskClients;
    use std::time::Duration;

    fn contexts(current: &str) -> String {
        let row = |name: &str, endpoint: &str| {
            format!(
                r#"{{"name": "{name}", "endpoint": "{endpoint}", "is_current": {}}}"#,
                name == current
            )
        };
        format!(
            r#""docker_contexts": [{}, {}, {}],"#,
            row("colima", "unix:///tmp/colima-desk-fake/default/docker.sock"),
            row(
                "colima-work",
                "unix:///tmp/colima-desk-fake/work/docker.sock"
            ),
            row("default", "unix:///var/run/docker.sock")
        )
    }

    fn clients(world: &str, current: &str) -> DeskClients {
        let text = match world {
            "no-colima" => include_str!("../../../fixtures/worlds/no-colima.json"),
            _ => include_str!("../../../fixtures/worlds/busy-20.json"),
        };
        let text = text.replace("\"docker_contexts\": [],", &contexts(current));
        desk_fakes::World::from_json(&text)
            .unwrap()
            .with_delay(Duration::ZERO)
            .clients()
    }

    fn store(
        world: &str,
        current: &str,
        target: Option<TargetId>,
        nav: &Navigator,
    ) -> TcaStore<CommandsState, CommandsAction> {
        let deps = Deps::test()
            .with_clients(clients(world, current))
            .with_test_clock()
            .with_navigator(nav.clone());
        let mut store = TcaStore::with_reducer(
            CommandsState::new(Shared::new(target)),
            Reduce::new(reduce),
            deps,
        );
        store.exhaustivity(Exhaustivity::Off);
        store
    }

    fn open(store: &mut TcaStore<CommandsState, CommandsAction>) {
        store.send(CommandsAction::OnAppear, |_| {});
        store.receive_where(
            |a| {
                matches!(
                    a,
                    CommandsAction::Loaded { .. } | CommandsAction::LoadFailed(_)
                )
            },
            |_| {},
        );
    }

    #[test]
    fn case_cmd_01_get_started_in_use() {
        let nav = Navigator::new();
        let mut store = store("busy-20", "colima", Some(TargetId::colima("default")), &nav);
        open(&mut store);
        let s = store.state();
        assert_eq!(s.get_started(), Some(GetStarted::InUse("default".into())));
        assert_eq!(
            s.get_started().unwrap().sentence(),
            "docker and docker compose in Terminal use default."
        );
        assert!(!s
            .visible_groups()
            .iter()
            .any(|g| g.items.iter().any(|i| i.id == "docker-context")));
        store.skip_in_flight();
    }

    #[test]
    fn case_cmd_02_get_started_differs_and_use() {
        let nav = Navigator::new();
        let mut store = store(
            "busy-20",
            "colima-work",
            Some(TargetId::colima("default")),
            &nav,
        );
        open(&mut store);
        assert_eq!(
            store.state().get_started(),
            Some(GetStarted::Differs {
                target: "work".into(),
                machine: "default".into()
            })
        );
        assert_eq!(
            store.state().get_started().unwrap().sentence(),
            "docker commands in Terminal use work, not default."
        );
        store.send(CommandsAction::UseForDockerTapped, |_| {});
        store.receive_where(
            |a| matches!(a, CommandsAction::DockerSwitched(Ok(_))),
            |_| {},
        );
        assert!(!store.state().switching);
        assert_eq!(store.state().docker_context.as_deref(), Some("colima"));
        assert_eq!(
            store.state().get_started(),
            Some(GetStarted::InUse("default".into()))
        );
        store.skip_in_flight();
    }

    #[test]
    fn case_cmd_03_stopped_banner_starts() {
        let nav = Navigator::new();
        let mut store = store("busy-20", "colima", Some(TargetId::colima("work")), &nav);
        open(&mut store);
        let banner = store.state().stopped_banner().expect("work is stopped");
        assert_eq!(
            banner.sentence(),
            "work is stopped. Start it to use these commands."
        );
        assert_eq!(banner.button().as_deref(), Some("Start work"));
        store.send(CommandsAction::StartTapped, |_| {});
        assert_eq!(
            store.state().stopped_banner(),
            Some(StoppedBanner::Starting("work".into()))
        );
        store.receive_where(|a| matches!(a, CommandsAction::StartFinished(None)), |_| {});
        store.receive_where(|a| matches!(a, CommandsAction::Loaded { .. }), |_| {});
        assert_eq!(
            store.state().stopped_banner(),
            None,
            "running now, so no banner"
        );
        store.skip_in_flight();
    }

    /// E7 of the explore test of beta.3: this computer's own Docker engine (a local socket, no Colima) lists the Docker group, built with
    /// its socket; the Colima and Kubernetes groups are not there (no machine to control).
    #[test]
    fn case_cmd_06_the_computers_own_docker_engine_lists_the_docker_group() {
        let nav = Navigator::new();
        let mut store = store(
            "busy-20",
            "colima",
            Some(TargetId::new("docker/unix:///var/run/docker.sock")),
            &nav,
        );
        open(&mut store);
        assert_eq!(store.state().phase, Phase::Loaded);
        let groups = store.state().visible_groups();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].title, "Docker");
        assert_eq!(
            groups[0].line,
            "Talk to Docker on this computer from a terminal."
        );
        assert_eq!(
            groups[0].items[0].command,
            "export DOCKER_HOST=unix:///var/run/docker.sock"
        );
        store.skip_in_flight();
    }

    #[test]
    fn case_cmd_04_not_installed_shows_the_tool_list() {
        let nav = Navigator::new();
        let mut store = store(
            "no-colima",
            "colima",
            Some(TargetId::colima("default")),
            &nav,
        );
        open(&mut store);
        assert_eq!(store.state().phase, Phase::NotInstalled);
        store.skip_in_flight();
    }

    #[test]
    fn case_cmd_05_toolbar_subtitle_is_the_state_alone() {
        let nav = Navigator::new();
        let mut store = store("busy-20", "colima", Some(TargetId::colima("default")), &nav);
        assert_eq!(store.state().subtitle(), None, "nothing before the read");
        open(&mut store);
        assert_eq!(store.state().subtitle().as_deref(), Some("running"));
        store.skip_in_flight();
    }

    #[test]
    fn case_cmd_01_copy_puts_the_command_on_the_clipboard_and_marks_it() {
        let host = crate::RecordingHost::new();
        let nav = Navigator::new();
        let mut store = TcaStore::with_reducer(
            CommandsState::new(Shared::new(Some(TargetId::colima("default")))),
            Reduce::new(reduce),
            Deps::test()
                .with_clients(clients("busy-20", "colima"))
                .with_test_clock()
                .with_navigator(nav.clone())
                .with_host(std::sync::Arc::new(host.clone())),
        );
        store.exhaustivity(Exhaustivity::Off);
        store.send(
            CommandsAction::CopyTapped {
                id: "ps".into(),
                command: "docker ps".into(),
            },
            |_| {},
        );
        store.receive(CommandsAction::CopyDone("ps".into()), |_| {});
        assert_eq!(store.state().copied.as_deref(), Some("ps"));
        assert_eq!(host.copied(), vec!["docker ps".to_string()]);
    }

    #[test]
    fn case_cmd_01_no_machine_opens_the_new_machine_sheet() {
        let nav = Navigator::new();
        let mut store = store("busy-20", "colima", None, &nav);
        open_none(&mut store);
        store.send(CommandsAction::CreateMachineTapped, |_| {});
        store.finish();
        assert_eq!(
            nav.opened(),
            vec![NavigationRequest::page(Page::Machines).with_selection("new?name=default")]
        );
    }

    fn open_none(store: &mut TcaStore<CommandsState, CommandsAction>) {
        store.send(CommandsAction::OnAppear, |_| {});
        assert_eq!(store.state().phase, Phase::NoTarget);
    }
}
