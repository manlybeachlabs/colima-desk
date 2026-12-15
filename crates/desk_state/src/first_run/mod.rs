// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! First run (settings-S50 to S58, owner round 4). Twin of `Sources/FeatureFirstRun`, with one rule the Swift app did not have: **the
//! app never asks the person to pick an engine.** It looks at this computer, and when an engine is running it opens straight on its
//! pages (a running Colima machine first, else the Docker context that is current, else the first one that runs), saves that first run
//! is done and leaves; the connection switcher says which engine it is on, so the person changes it later.
//!
//! Only when nothing runs does the page stay, with one main (green) action that does the useful thing: start the stopped machine,
//! create the default machine, install Colima, or Check Again when the person has other engines to open. Other engines that are found
//! but stopped are listed by their real names (OrbStack, Docker Desktop, kiri…) with a hint, never a dead button. Nothing is started or
//! installed without a click, and every button of the page changes the page or says something.

pub mod names;
#[cfg(test)]
mod tests;

pub use names::{colima_context_of, kind_of_socket, EngineKind};

use crate::app::Page;
use crate::deps::NavigationRequest;
use crate::Effect;
use desk_model::{
    DeskContext, DeskError, ErrorCode, MachineConfig, MachineStatus, MountType, TargetId, VmType,
};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub enum EngineState {
    Running { version: Option<String> },
    Starting,
    NotRunning,
}

impl EngineState {
    pub fn is_running(&self) -> bool {
        matches!(self, EngineState::Running { .. })
    }
    pub fn words(&self) -> String {
        match self {
            EngineState::Running { version: Some(v) } => format!("Running · {v}"),
            EngineState::Running { version: None } => "Running".into(),
            EngineState::Starting => "Starting".into(),
            EngineState::NotRunning => "Not running".into(),
        }
    }
}

/// One engine found on this computer.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalEngine {
    pub kind: EngineKind,
    /// What it is: "OrbStack", "Docker", "Colima · work", "kiri".
    pub name: String,
    /// The line under the name: the socket, and where it points when it is a link.
    pub detail: String,
    /// The socket, in plain `unix://` form.
    pub socket: String,
    pub state: EngineState,
    pub target: TargetId,
    /// The Docker context that names it, when one does.
    pub context: Option<String>,
    /// `docker` commands go to it now (its context is the current one).
    pub current: bool,
}

impl LocalEngine {
    /// The row's id: its target (`docker/unix:///Users/me/.kiri/run/docker.sock`, `colima/work`). Unique on the page: two Docker engines
    /// are two rows with two keys (R4-1, where the key was the kind and Use acted on the wrong row).
    pub fn key(&self) -> String {
        self.target.as_str().to_string()
    }
    /// The key as a test id: letters, digits and dashes (`docker-unix-users-me-kiri-run-docker-sock`).
    pub fn slug(&self) -> String {
        slug(self.target.as_str())
    }
    /// The Colima machine this row is, when it is one.
    pub fn machine(&self) -> Option<&str> {
        self.target.as_str().strip_prefix("colima/")
    }
    /// What to do to make it run (the row's hint), when it does not.
    pub fn hint(&self) -> String {
        names::hint(self.kind, &self.name)
    }
}

pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Load {
    Loading,
    Loaded,
    Failed(DeskError),
}

/// What the page's main button does (only one has the green fill).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Primary {
    /// "Start default": a Colima machine exists and is stopped.
    Start(String),
    /// "Create Default Machine": Colima is installed and has no machine.
    Create,
    /// "Install with Homebrew" on a Mac, "Install…" elsewhere: Colima is not installed and nothing else is there to open.
    Install,
    /// Colima is not installed, but another engine is found: open it, then Check Again.
    CheckAgain,
}

/// A machine being created or started, in place.
#[derive(Clone, Debug, PartialEq)]
pub struct Working {
    pub creating: bool,
    pub machine: String,
    /// The last thing Colima said.
    pub line: Option<String>,
    pub fraction: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FirstRunState {
    pub load: Load,
    pub engines: Vec<LocalEngine>,
    /// The engine the app is opening on (its key): the page says so for the moment it takes.
    pub opening: Option<String>,
    pub toast: Option<String>,
    pub finished: bool,
    /// Colima is not installed: the page says so and has the install button.
    pub colima_missing: bool,
    pub colima_path: Option<String>,
    /// The install steps are open in place of the page.
    pub installing: bool,
    /// This computer is a Mac (the page is the Swift app's three steps) and not Linux (the page lists the engines).
    pub mac: bool,
    /// Homebrew is there.
    pub brew: bool,
    pub contexts: Vec<DeskContext>,
    pub host_memory_bytes: i64,
    pub working: Option<Working>,
    /// Why the last create or start failed.
    pub work_error: Option<String>,
    /// Check Again is reading.
    pub checking: bool,
}

impl Default for FirstRunState {
    fn default() -> Self {
        Self::new()
    }
}

impl FirstRunState {
    pub fn new() -> Self {
        Self {
            load: Load::Loading,
            engines: vec![],
            opening: None,
            toast: None,
            finished: false,
            colima_missing: false,
            colima_path: None,
            installing: false,
            mac: false,
            brew: false,
            contexts: vec![],
            host_memory_bytes: 16 << 30,
            working: None,
            work_error: None,
            checking: false,
        }
    }

    pub fn any_running(&self) -> bool {
        self.engines.iter().any(|e| e.state.is_running())
    }

    /// The Colima machines.
    pub fn machines(&self) -> impl Iterator<Item = &LocalEngine> {
        self.engines.iter().filter(|e| e.kind == EngineKind::Colima)
    }

    /// The engines that are not Colima machines.
    pub fn others(&self) -> impl Iterator<Item = &LocalEngine> {
        self.engines.iter().filter(|e| e.kind != EngineKind::Colima)
    }

    /// The engine the app opens on: a running Colima machine first (`default` before the others), else the running engine whose Docker
    /// context is the current one, else the first running one.
    pub fn auto_pick(&self) -> Option<&LocalEngine> {
        let running = || self.engines.iter().filter(|e| e.state.is_running());
        running()
            .filter(|e| e.kind == EngineKind::Colima)
            .min_by_key(|e| e.machine() != Some("default"))
            .or_else(|| running().find(|e| e.current))
            .or_else(|| running().next())
    }

    /// The machine "Start default" starts: `default`, else the first stopped one.
    pub fn machine_to_start(&self) -> Option<&LocalEngine> {
        let stopped = || {
            self.machines()
                .filter(|e| e.state == EngineState::NotRunning)
        };
        stopped()
            .find(|e| e.machine() == Some("default"))
            .or_else(|| stopped().next())
    }

    /// Colima is there and has no machine.
    pub fn no_machine(&self) -> bool {
        !self.colima_missing && self.machines().next().is_none()
    }

    pub fn primary(&self) -> Option<Primary> {
        if self.working.is_some() || self.opening.is_some() {
            return None;
        }
        if self.colima_missing {
            return Some(if self.others().next().is_some() {
                Primary::CheckAgain
            } else {
                Primary::Install
            });
        }
        if self.no_machine() {
            return Some(Primary::Create);
        }
        if let Some(m) = self.machine_to_start() {
            return Some(Primary::Start(m.machine().unwrap_or("default").to_string()));
        }
        // A machine is starting, or every engine is found and none runs: look again.
        (self.others().next().is_some() || self.machines().next().is_some())
            .then_some(Primary::CheckAgain)
    }

    /// The label of the install button.
    pub fn install_label(&self) -> &'static str {
        if self.mac && self.brew {
            "Install with Homebrew"
        } else {
            "Install…"
        }
    }

    /// The Docker context the "docker commands in Terminal" step would switch to: Colima's context of the machine, when it exists.
    pub fn colima_context(&self) -> Option<String> {
        let machine = self
            .machines()
            .find(|e| e.machine() == Some("default"))
            .or_else(|| self.machines().next())?;
        let name = colima_context_of(machine.machine()?);
        self.contexts.iter().any(|c| c.name == name).then_some(name)
    }

    /// The machine the current Docker context belongs to.
    pub fn docker_machine(&self) -> Option<String> {
        let current = self.contexts.iter().find(|c| c.is_current)?;
        names::colima_machine_of_context(&current.name)
    }

    /// Swift's third step: where docker commands go, in words (never a raw context name).
    pub fn docker_line(&self) -> String {
        if let Some(machine) = self.docker_machine() {
            return format!("They go to {machine}.");
        }
        if self.contexts.iter().any(|c| c.is_current) {
            "They don't use Colima yet.".into()
        } else {
            "They go nowhere yet.".into()
        }
    }

    /// The recommended machine, as the caption says it.
    pub fn default_config(&self) -> MachineConfig {
        let mut config = MachineConfig::new("default");
        let gib = self.host_memory_bytes as f64 / (1u64 << 30) as f64;
        config.cpus = 2;
        config.memory_gib = if gib >= 8.0 { 4.0 } else { 2.0 };
        config.disk_gib = 100;
        config.activate = true;
        if !self.mac {
            config.vm_type = VmType::Qemu;
            config.mount_type = MountType::Sshfs;
        }
        config
    }

    /// "2 CPUs · 4 GB memory limit · 100 GB disk limit" and what the download costs (the Swift caption).
    pub fn create_caption(&self) -> String {
        let c = self.default_config();
        format!(
            "{} CPUs · {} GB memory limit · {} GB disk limit\nabout 300 MB to download, 1 to 5 minutes",
            c.cpus, c.memory_gib as u32, c.disk_gib
        )
    }
}

/// What the look at this computer found.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub engines: Vec<LocalEngine>,
    pub colima_missing: bool,
    pub colima_path: Option<String>,
    pub contexts: Vec<DeskContext>,
    pub mac: bool,
    pub brew: bool,
    pub host_memory_bytes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Delegate {
    /// First run is over: the shell shows the app on this target (none when the person skipped).
    Finished(Option<TargetId>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum FirstRunAction {
    OnAppear,
    CheckAgain,
    Loaded(Box<Snapshot>),
    LoadFailed(DeskError),
    /// "Start default": starts the stopped machine.
    StartMachine(String),
    /// "Create Default Machine".
    CreateDefault,
    /// Colima said something while it works (its last line and how far it is).
    WorkProgress(Option<String>, Option<f64>),
    /// The create or start ended (the error when it failed).
    WorkDone(Option<DeskError>),
    /// "Customize…": the Machines page.
    Customize,
    /// "Use Colima": docker commands go to the machine.
    UseColima,
    ContextSwitched(Result<String, DeskError>),
    /// The save of "first run is done" worked; the app opens on the target (none: where it is).
    ChoiceSaved(Option<TargetId>),
    ChoiceFailed(DeskError),
    AddRemoteHost,
    /// "Skip for Now" and "Get Started" with nothing to open on: first run is done, the window lands on Overview (ia-S58).
    SkipTapped,
    ToastCleared,
    /// The Install… button.
    InstallTapped,
    /// The install steps closed (the way back, or Colima is there): the engines are read again.
    InstallClosed,
    Delegate(Delegate),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Toast,
    Load,
    Progress,
}

const TOAST_FOR: Duration = Duration::from_secs(3);

fn socket_of(context: &DeskContext) -> Option<&str> {
    context.endpoint.strip_prefix("unix://")
}

fn find_engines() -> Effect<FirstRunAction> {
    Effect::run_with("find engines", |deps, send| async move {
        let c = &deps.clients;
        let probe = c.install.probe(None).await.ok();
        let mac = probe.as_ref().is_some_and(|p| p.is_mac());
        let brew = probe.as_ref().is_some_and(|p| p.has("brew"));
        // Colima missing is zero machines, not a failure: a Docker-only host is the common case (settings-S50, S55).
        let mut colima_missing = false;
        let machines = match c.machines.list().await {
            Ok(m) => m,
            Err(e) if e.code == ErrorCode::ColimaNotInstalled => {
                colima_missing = true;
                vec![]
            }
            Err(e) => {
                send.send(FirstRunAction::LoadFailed(e));
                return;
            }
        };
        let colima_path = c.system.colima_path().await.ok().flatten();
        let contexts = match c.system.docker_contexts().await {
            Ok(c) => c,
            Err(e) => {
                send.send(FirstRunAction::LoadFailed(e));
                return;
            }
        };
        let host_memory_bytes = c
            .system
            .host_resources()
            .await
            .ok()
            .map(|h| h.memory_bytes)
            .filter(|b| *b > 0);
        // The sockets of the contexts, named by what they are. Colima's contexts are its machines, listed from Colima itself below.
        struct Found {
            naming: names::Naming,
            path: String,
            link: Option<String>,
            context: String,
            current: bool,
        }
        let mut found: Vec<Found> = vec![];
        for context in &contexts {
            let Some(path) = socket_of(context) else {
                continue;
            };
            let system = context.name == "default";
            let link = if system {
                c.system.resolve_socket(path).await
            } else {
                None
            };
            // The system socket of a computer that has no Docker is not an engine: nothing to list, nothing to hint.
            if system && link.is_none() && !c.system.socket_exists(path).await {
                continue;
            }
            let naming = names::name_engine(&context.name, path, link.as_deref());
            if naming.kind == EngineKind::Colima {
                continue;
            }
            if found.iter().any(|f| f.path == path) {
                continue; // two contexts on one socket are one engine
            }
            found.push(Found {
                naming,
                path: path.to_string(),
                link,
                context: context.name.clone(),
                current: context.is_current,
            });
        }
        // The system socket that is a link to another engine's socket is that engine: one row, not two.
        let linked: Vec<(usize, usize)> = found
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                let to = f.link.as_deref()?;
                let j = found
                    .iter()
                    .position(|o| o.path != f.path && o.path == to)?;
                Some((i, j))
            })
            .collect();
        let mut engines = vec![];
        for (i, f) in found.iter().enumerate() {
            if linked.iter().any(|(from, _)| *from == i) {
                continue;
            }
            let current = f.current
                || linked
                    .iter()
                    .any(|(from, to)| *to == i && found[*from].current);
            let target = TargetId::new(format!("docker/unix://{}", f.path));
            let state = match c.system.engine_info(&target).await {
                Ok(info) => EngineState::Running {
                    version: Some(info.version),
                },
                Err(_) => EngineState::NotRunning,
            };
            let mut detail = f.naming.detail.clone();
            if linked.iter().any(|(_, to)| *to == i) {
                detail.push_str(" · also /var/run/docker.sock");
            }
            engines.push(LocalEngine {
                kind: f.naming.kind,
                name: f.naming.name.clone(),
                detail,
                socket: format!("unix://{}", f.path),
                state,
                target,
                context: Some(f.context.clone()),
                current,
            });
        }
        for m in machines {
            let socket = m
                .docker_socket
                .clone()
                .map(|p| format!("unix://{p}"))
                .unwrap_or_else(|| format!("unix://~/.colima/{}/docker.sock", m.name));
            let state = match m.status {
                MachineStatus::Running => EngineState::Running { version: None },
                MachineStatus::Starting => EngineState::Starting,
                _ => EngineState::NotRunning,
            };
            let context = colima_context_of(&m.name);
            let current = contexts.iter().any(|c| c.is_current && c.name == context);
            engines.push(LocalEngine {
                kind: EngineKind::Colima,
                target: TargetId::colima(&m.name),
                name: format!("Colima · {}", m.name),
                detail: names::home_short(&socket),
                socket,
                state,
                context: Some(context),
                current,
            });
        }
        engines.sort_by_key(|e| e.kind.order());
        send.send(FirstRunAction::Loaded(Box::new(Snapshot {
            engines,
            colima_missing,
            colima_path,
            contexts,
            mac,
            brew,
            host_memory_bytes,
        })));
    })
    .cancellable(CancelID::Load, true)
}

fn show_toast(state: &mut FirstRunState, text: impl Into<String>) -> Effect<FirstRunAction> {
    state.toast = Some(text.into());
    Effect::run_with("toast", |deps, send| async move {
        deps.clock.sleep(TOAST_FOR).await;
        send.send(FirstRunAction::ToastCleared);
    })
    .cancellable(CancelID::Toast, true)
}

/// Marks first run done in the saved settings, then the app opens (on the target, when there is one).
fn finish_effect(target: Option<TargetId>) -> Effect<FirstRunAction> {
    Effect::run_with("finish first run", move |deps, send| async move {
        let settings = &deps.clients.settings;
        let saved = match settings.load().await {
            Ok(mut s) => {
                s.first_run_done = true;
                settings.save(s).await
            }
            Err(e) => Err(e),
        };
        match saved {
            Ok(()) => send.send(FirstRunAction::ChoiceSaved(target)),
            Err(e) => send.send(FirstRunAction::ChoiceFailed(e)),
        }
    })
}

/// Colima's own words for a create or start that failed, as one sentence.
fn failure_line(error: &DeskError, what: &str) -> String {
    let message = error.message.trim().trim_end_matches('.');
    format!("Couldn't {what}: {message}.")
}

fn start_work(
    state: &mut FirstRunState,
    machine: &str,
    creating: bool,
) -> Option<Effect<FirstRunAction>> {
    if state.working.is_some() || state.opening.is_some() {
        return None;
    }
    state.work_error = None;
    state.working = Some(Working {
        creating,
        machine: machine.to_string(),
        line: None,
        fraction: None,
    });
    let target = TargetId::colima(machine);
    let config = creating.then(|| state.default_config());
    let work = Effect::run_with("machine work", move |deps, send| async move {
        let machines = &deps.clients.machines;
        let result = match config {
            Some(config) => machines.create(config).await.map(|_| ()),
            None => machines.start(&target).await,
        };
        send.send(FirstRunAction::WorkDone(result.err()));
    });
    // What Colima says while it works, in place (Swift's progress rows, as one line and a bar).
    let watch_target = TargetId::colima(machine);
    let watch = Effect::run_with("machine progress", move |deps, send| async move {
        let updates = deps.clients.operations.updates();
        while let Ok(list) = updates.recv().await {
            if let Some(op) = list
                .iter()
                .rev()
                .find(|o| o.target == watch_target && !o.state.is_finished())
            {
                send.send(FirstRunAction::WorkProgress(
                    op.progress.last().cloned(),
                    op.fraction,
                ));
            }
        }
    })
    .background()
    .cancellable(CancelID::Progress, true);
    Some(Effect::merge([work, watch]))
}

pub fn reduce(state: &mut FirstRunState, action: FirstRunAction) -> Vec<Effect<FirstRunAction>> {
    use FirstRunAction as A;
    let effect = match action {
        A::OnAppear => find_engines(),
        A::CheckAgain => {
            state.checking = true;
            state.colima_missing = false;
            find_engines()
        }
        A::InstallTapped => {
            state.installing = true;
            Effect::none()
        }
        A::InstallClosed => {
            state.installing = false;
            state.checking = true;
            state.colima_missing = false;
            find_engines()
        }
        A::Loaded(snapshot) => {
            let Snapshot {
                engines,
                colima_missing,
                colima_path,
                contexts,
                mac,
                brew,
                host_memory_bytes,
            } = *snapshot;
            state.load = Load::Loaded;
            state.checking = false;
            state.engines = engines;
            state.colima_missing = colima_missing;
            state.colima_path = colima_path;
            state.contexts = contexts;
            state.mac = mac;
            state.brew = brew;
            if let Some(bytes) = host_memory_bytes {
                state.host_memory_bytes = bytes;
            }
            // The one rule: an engine runs, so the app opens on it. No question.
            match state.auto_pick().cloned() {
                Some(engine) if state.opening.is_none() && !state.finished => {
                    state.working = None;
                    state.opening = Some(engine.key());
                    finish_effect(Some(engine.target))
                }
                _ => Effect::none(),
            }
        }
        A::LoadFailed(error) => {
            state.checking = false;
            state.load = Load::Failed(error);
            Effect::none()
        }
        A::StartMachine(name) => start_work(state, &name, false).unwrap_or_else(Effect::none),
        A::CreateDefault => start_work(state, "default", true).unwrap_or_else(Effect::none),
        A::WorkProgress(line, fraction) => {
            if let Some(w) = &mut state.working {
                w.line = line.or(w.line.take());
                w.fraction = fraction;
            }
            Effect::none()
        }
        A::WorkDone(None) => {
            // It ran: look again. The machine runs now, so the app opens on it.
            Effect::merge([Effect::cancel(CancelID::Progress), find_engines()])
        }
        A::WorkDone(Some(error)) => {
            let what = match state.working.take() {
                Some(w) if w.creating => format!("create {}", w.machine),
                Some(w) => format!("start {}", w.machine),
                None => "do that".to_string(),
            };
            let line = failure_line(&error, &what);
            state.work_error = Some(line.clone());
            Effect::merge([Effect::cancel(CancelID::Progress), show_toast(state, line)])
        }
        A::Customize => Effect::fire_and_forget("customize the machine", |deps| async move {
            deps.navigator
                .open(NavigationRequest::page(Page::Machines).with_selection("new"));
        }),
        A::UseColima => match state.colima_context() {
            Some(name) => Effect::run_with("use colima context", move |deps, send| async move {
                let result = deps
                    .clients
                    .system
                    .use_docker_context(&name)
                    .await
                    .map(|_| name);
                send.send(FirstRunAction::ContextSwitched(result));
            }),
            None => show_toast(
                state,
                "Colima has no Docker context yet. Start the machine first.",
            ),
        },
        A::ContextSwitched(Ok(name)) => {
            for c in &mut state.contexts {
                c.is_current = c.name == name;
            }
            let machine = names::colima_machine_of_context(&name).unwrap_or(name);
            show_toast(state, format!("docker commands now go to {machine}."))
        }
        A::ContextSwitched(Err(error)) => show_toast(
            state,
            format!("Could not switch the Docker context: {}", error.message),
        ),
        A::ChoiceSaved(target) => {
            state.opening = None;
            state.finished = true;
            // The first run is done: the window lands on Overview (ia-S58), as does another connection's window it opens (ia-S45).
            let request = NavigationRequest::overview();
            let request = match target.clone() {
                Some(t) => request.with_target(t),
                None => request,
            };
            Effect::merge([
                Effect::fire_and_forget("open overview", move |deps| async move {
                    deps.navigator.open(request);
                }),
                Effect::send(A::Delegate(Delegate::Finished(target))),
            ])
        }
        A::ChoiceFailed(error) => {
            state.opening = None;
            state.finished = false;
            show_toast(
                state,
                format!("Could not save your choice: {}", error.message),
            )
        }
        // The Connections page opens its Add sheet: CONTRACT REQUEST, a navigation request that names the sheet.
        A::AddRemoteHost => Effect::fire_and_forget("add remote host", |deps| async move {
            deps.navigator
                .open(NavigationRequest::page(Page::Connections).with_selection("add"));
        }),
        // Skip for Now is never a dead press: the button is on the page, so the page leaves. While the app is opening on a running engine,
        // or after an earlier press, it saves and opens Overview again (a second save and a second jump are the same as the first;
        // the shell keeps the target it has). fr6: a press that returned nothing left the person on the page.
        A::SkipTapped => {
            state.opening = None;
            state.finished = true;
            finish_effect(None)
        }
        A::ToastCleared => {
            state.toast = None;
            Effect::none()
        }
        A::Delegate(_) => Effect::none(),
    };
    vec![effect]
}
