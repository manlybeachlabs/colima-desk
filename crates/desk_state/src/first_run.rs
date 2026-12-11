// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The first run on Linux (settings-S50 to S56). Twin in spirit of `Sources/FeatureFirstRun`, with a new step: the page finds the engines
//! this computer already has (Docker, rootless Docker, Podman, Colima machines), lists each with its state, and asks which to use, or to
//! add a remote host. It never starts an engine. When Colima is missing its row has an Install… button that opens the install steps in
//! place (`docs/spec-install-colima.md`, install-S12): nothing runs until the person presses the install page's own button.

use crate::app::Page;
use crate::deps::NavigationRequest;
use crate::Effect;
use desk_model::{DeskContext, DeskError, ErrorCode, MachineStatus, TargetId};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EngineKind {
    Docker,
    RootlessDocker,
    Podman,
    Colima,
}

impl EngineKind {
    pub fn title(self) -> &'static str {
        match self {
            EngineKind::Docker => "Docker",
            EngineKind::RootlessDocker => "Rootless Docker",
            EngineKind::Podman => "Podman",
            EngineKind::Colima => "Colima",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            EngineKind::Docker => "docker",
            EngineKind::RootlessDocker => "rootless-docker",
            EngineKind::Podman => "podman",
            EngineKind::Colima => "colima",
        }
    }
    /// The kit icon.
    pub fn icon(self) -> &'static str {
        match self {
            EngineKind::Colima => "server",
            _ => "box",
        }
    }
}

/// What kind of engine listens on a Unix socket path (`/var/run/docker.sock`, `/run/user/1000/docker.sock`, `/run/podman/podman.sock`).
pub fn kind_of_socket(path: &str) -> Option<EngineKind> {
    let p = path.to_ascii_lowercase();
    if p.contains("podman") {
        Some(EngineKind::Podman)
    } else if p.contains("colima") || p.contains("/.lima/") {
        Some(EngineKind::Colima)
    } else if p.starts_with("/run/user/") || p.contains("/.docker/run/") {
        Some(EngineKind::RootlessDocker)
    } else if p.contains("docker") {
        Some(EngineKind::Docker)
    } else {
        None
    }
}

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
    /// "Docker", "Rootless Docker", "Podman" or the Colima machine's name.
    pub name: String,
    /// The socket, in plain `unix://` form.
    pub socket: String,
    pub state: EngineState,
    pub target: TargetId,
}

impl LocalEngine {
    /// The row's id: `docker`, `rootless-docker`, `podman`, `colima-default`.
    pub fn key(&self) -> String {
        match self.kind {
            EngineKind::Colima => format!("colima-{}", self.name),
            k => k.id().to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Load {
    Loading,
    Loaded,
    Failed(DeskError),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FirstRunState {
    pub load: Load,
    pub engines: Vec<LocalEngine>,
    /// An engine is being switched to (its Use button waits).
    pub choosing: Option<String>,
    pub toast: Option<String>,
    pub finished: bool,
    /// Colima is not installed: its row says so and has Install….
    pub colima_missing: bool,
    /// The install steps are open in place of the engines.
    pub installing: bool,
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
            choosing: None,
            toast: None,
            finished: false,
            colima_missing: false,
            installing: false,
        }
    }
    pub fn any_running(&self) -> bool {
        self.engines.iter().any(|e| e.state.is_running())
    }
    /// The key of the engine the page suggests: the first one that is running, in the list's order (Docker, rootless Docker, Podman,
    /// Colima). Its Use button is the page's one main action; every other Use is secondary (M10).
    pub fn suggested(&self) -> Option<String> {
        self.engines
            .iter()
            .find(|e| e.state.is_running())
            .map(|e| e.key())
    }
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
    Loaded(Vec<LocalEngine>),
    LoadFailed(DeskError),
    /// The Use button of an engine row (its key).
    UseTapped(String),
    ChoiceSaved(TargetId),
    ChoiceFailed(DeskError),
    AddRemoteHost,
    SkipTapped,
    ToastCleared,
    /// Colima's list said it is not installed (sent after `Loaded`).
    ColimaMissing(bool),
    /// The Install… button of the Colima row.
    InstallTapped,
    /// The install steps closed (the way back, or Colima is there): the engines are read again.
    InstallClosed,
    Delegate(Delegate),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Toast,
    Load,
}

const TOAST_FOR: Duration = Duration::from_secs(3);

fn socket_of(context: &DeskContext) -> Option<&str> {
    context.endpoint.strip_prefix("unix://")
}

fn find_engines() -> Effect<FirstRunAction> {
    Effect::run_with("find engines", |deps, send| async move {
        let c = &deps.clients;
        // Colima missing is zero machines, not a failure: a Docker-only Linux host is the common case (settings-S50, S55).
        let mut missing = false;
        let machines = match c.machines.list().await {
            Ok(m) => m,
            Err(e) if e.code == ErrorCode::ColimaNotInstalled => {
                missing = true;
                vec![]
            }
            Err(e) => {
                send.send(FirstRunAction::LoadFailed(e));
                return;
            }
        };
        let contexts = match c.system.docker_contexts().await {
            Ok(c) => c,
            Err(e) => {
                send.send(FirstRunAction::LoadFailed(e));
                return;
            }
        };
        let mut engines = vec![];
        for context in &contexts {
            let Some(path) = socket_of(context) else {
                continue;
            };
            let Some(kind) = kind_of_socket(path) else {
                continue;
            };
            if kind == EngineKind::Colima {
                continue; // Colima's machines are listed from Colima itself, below
            }
            let target = TargetId::new(format!("docker/unix://{path}"));
            let state = match c.system.engine_info(&target).await {
                Ok(info) => EngineState::Running {
                    version: Some(info.version),
                },
                Err(_) => EngineState::NotRunning,
            };
            engines.push(LocalEngine {
                kind,
                name: kind.title().into(),
                socket: format!("unix://{path}"),
                state,
                target,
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
            engines.push(LocalEngine {
                kind: EngineKind::Colima,
                target: TargetId::colima(&m.name),
                name: m.name,
                socket,
                state,
            });
        }
        // Docker, rootless Docker, Podman, then Colima machines.
        engines.sort_by_key(|e| match e.kind {
            EngineKind::Docker => 0,
            EngineKind::RootlessDocker => 1,
            EngineKind::Podman => 2,
            EngineKind::Colima => 3,
        });
        send.send(FirstRunAction::Loaded(engines));
        if missing {
            send.send(FirstRunAction::ColimaMissing(true));
        }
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

/// Marks first run done in the saved settings.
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
            Ok(()) => match target {
                Some(t) => send.send(FirstRunAction::ChoiceSaved(t)),
                None => send.send(FirstRunAction::Delegate(Delegate::Finished(None))),
            },
            Err(e) => send.send(FirstRunAction::ChoiceFailed(e)),
        }
    })
}

pub fn reduce(state: &mut FirstRunState, action: FirstRunAction) -> Vec<Effect<FirstRunAction>> {
    use FirstRunAction as A;
    let effect = match action {
        A::OnAppear => find_engines(),
        A::CheckAgain => {
            state.load = Load::Loading;
            state.colima_missing = false;
            find_engines()
        }
        A::ColimaMissing(missing) => {
            state.colima_missing = missing;
            Effect::none()
        }
        A::InstallTapped => {
            state.installing = true;
            Effect::none()
        }
        A::InstallClosed => {
            state.installing = false;
            state.load = Load::Loading;
            state.colima_missing = false;
            find_engines()
        }
        A::Loaded(engines) => {
            state.load = Load::Loaded;
            state.engines = engines;
            Effect::none()
        }
        A::LoadFailed(error) => {
            state.load = Load::Failed(error);
            Effect::none()
        }
        A::UseTapped(key) => {
            let Some(engine) = state.engines.iter().find(|e| e.key() == key) else {
                return vec![];
            };
            if !engine.state.is_running() {
                let text = format!(
                    "{} is not running. Start it yourself, then press Check Again.",
                    engine.name
                );
                return vec![show_toast(state, text)];
            }
            state.choosing = Some(key);
            finish_effect(Some(engine.target.clone()))
        }
        A::ChoiceSaved(target) => {
            state.choosing = None;
            state.finished = true;
            Effect::merge([
                Effect::fire_and_forget("open containers", {
                    let target = target.clone();
                    move |deps| async move {
                        deps.navigator
                            .open(NavigationRequest::page(Page::Containers).with_target(target));
                    }
                }),
                Effect::send(A::Delegate(Delegate::Finished(Some(target)))),
            ])
        }
        A::ChoiceFailed(error) => {
            state.choosing = None;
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
        A::SkipTapped => {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Deps, Navigator, Reduce, TcaStore};
    use desk_model::DeskClients;
    use futures_lite::future::block_on;

    const CONTEXTS: &str = r#""docker_contexts": [
      {"name": "default", "endpoint": "unix:///var/run/docker.sock", "is_current": true},
      {"name": "podman", "endpoint": "unix:///run/user/1000/podman/podman.sock", "is_current": false}
    ],"#;

    fn clients(world: &str, with_contexts: bool) -> DeskClients {
        let text = match world {
            "error" => include_str!("../../../fixtures/worlds/error.json"),
            "no-colima" => include_str!("../../../fixtures/worlds/no-colima.json"),
            "empty" => include_str!("../../../fixtures/worlds/empty.json"),
            _ => include_str!("../../../fixtures/worlds/busy-20.json"),
        };
        let text = if with_contexts {
            text.replace("\"docker_contexts\": [],", CONTEXTS)
        } else {
            text.to_string()
        };
        desk_fakes::World::from_json(&text)
            .unwrap()
            .with_delay(Duration::ZERO)
            .clients()
    }

    fn store(c: DeskClients, nav: &Navigator) -> TcaStore<FirstRunState, FirstRunAction> {
        let deps = Deps::test()
            .with_clients(c)
            .with_test_clock()
            .with_navigator(nav.clone());
        TcaStore::with_reducer(FirstRunState::new(), Reduce::new(reduce), deps)
    }

    fn engine(kind: EngineKind, name: &str, state: EngineState, target: &str) -> LocalEngine {
        LocalEngine {
            kind,
            name: name.into(),
            socket: format!("unix:///x/{name}"),
            state,
            target: TargetId::new(target),
        }
    }

    fn loaded(engines: Vec<LocalEngine>) -> FirstRunState {
        let mut s = FirstRunState::new();
        s.load = Load::Loaded;
        s.engines = engines;
        s
    }

    fn store_with(
        engines: Vec<LocalEngine>,
        nav: &Navigator,
    ) -> TcaStore<FirstRunState, FirstRunAction> {
        let deps = Deps::test()
            .with_clients(clients("busy-20", false))
            .with_test_clock()
            .with_navigator(nav.clone());
        TcaStore::with_reducer(loaded(engines), Reduce::new(reduce), deps)
    }

    #[test]
    fn case_set_50_first_run_lists_engines() {
        let nav = Navigator::new();
        let mut store = store(clients("busy-20", true), &nav);
        store.exhaustivity(crate::Exhaustivity::Off);
        store.send(FirstRunAction::OnAppear, |_| {});
        store.receive_where(|a| matches!(a, FirstRunAction::Loaded(_)), |_| {});
        let kinds: Vec<_> = store.state().engines.iter().map(|e| e.kind).collect();
        // Docker, Podman, then the Colima machines of the world, in that order.
        assert_eq!(kinds.first(), Some(&EngineKind::Docker));
        assert!(kinds.contains(&EngineKind::Podman));
        assert_eq!(
            kinds.iter().filter(|k| **k == EngineKind::Colima).count(),
            2
        );
        assert!(store.state().any_running());
        store.skip_received();
    }

    #[test]
    fn case_set_51_sockets_are_classified() {
        assert_eq!(
            kind_of_socket("/var/run/docker.sock"),
            Some(EngineKind::Docker)
        );
        assert_eq!(
            kind_of_socket("/run/user/1000/docker.sock"),
            Some(EngineKind::RootlessDocker)
        );
        assert_eq!(
            kind_of_socket("/run/user/1000/podman/podman.sock"),
            Some(EngineKind::Podman)
        );
        assert_eq!(
            kind_of_socket("/home/me/.colima/default/docker.sock"),
            Some(EngineKind::Colima)
        );
    }

    #[test]
    fn case_set_51_state_words() {
        assert_eq!(
            EngineState::Running {
                version: Some("27.3".into())
            }
            .words(),
            "Running · 27.3"
        );
        assert_eq!(EngineState::Running { version: None }.words(), "Running");
        assert_eq!(EngineState::Starting.words(), "Starting");
        assert_eq!(EngineState::NotRunning.words(), "Not running");
    }

    #[test]
    fn case_set_52_use_running_engine() {
        let nav = Navigator::new();
        let e = engine(
            EngineKind::Colima,
            "default",
            EngineState::Running { version: None },
            "colima/default",
        );
        let key = e.key();
        let mut store = store_with(vec![e], &nav);
        store.send(FirstRunAction::UseTapped(key.clone()), move |s| {
            s.choosing = Some(key)
        });
        let target = TargetId::new("colima/default");
        store.receive(FirstRunAction::ChoiceSaved(target.clone()), |s| {
            s.choosing = None;
            s.finished = true;
        });
        store.receive(
            FirstRunAction::Delegate(Delegate::Finished(Some(target.clone()))),
            |_| {},
        );
        store.finish();
        assert_eq!(
            nav.opened(),
            vec![NavigationRequest::page(Page::Containers).with_target(target)]
        );
    }

    #[test]
    fn case_set_53_not_running_is_not_started() {
        let nav = Navigator::new();
        let e = engine(
            EngineKind::Podman,
            "Podman",
            EngineState::NotRunning,
            "docker/unix:///x/podman",
        );
        let key = e.key();
        let mut store = store_with(vec![e], &nav);
        store.send(FirstRunAction::UseTapped(key), |s| {
            s.toast =
                Some("Podman is not running. Start it yourself, then press Check Again.".into())
        });
        store.advance(TOAST_FOR);
        store.receive(FirstRunAction::ToastCleared, |s| s.toast = None);
        store.finish();
        assert!(nav.opened().is_empty());
        assert!(!store.state().finished);
    }

    #[test]
    fn case_set_54_add_remote_host_opens_connections() {
        let nav = Navigator::new();
        let mut store = store_with(vec![], &nav);
        store.send(FirstRunAction::AddRemoteHost, |_| {});
        store.finish();
        assert_eq!(
            nav.opened(),
            vec![NavigationRequest::page(Page::Connections).with_selection("add")]
        );
    }

    #[test]
    fn case_set_55_no_engine() {
        let nav = Navigator::new();
        let mut store = store(clients("empty", false), &nav);
        store.send(FirstRunAction::OnAppear, |_| {});
        store.exhaustivity(crate::Exhaustivity::Off);
        store.receive_where(|a| matches!(a, FirstRunAction::Loaded(_)), |_| {});
        assert_eq!(store.state().load, Load::Loaded);
        assert!(!store.state().any_running(), "{:?}", store.state().engines);
        store.skip_received();
    }

    /// H3: a Docker-only Linux host. Colima is missing, so `colima list` fails; the page lists Docker and Podman instead of a dead-end error.
    #[test]
    fn case_set_55_docker_only_host_lists_docker_and_podman() {
        let nav = Navigator::new();
        let mut store = store(clients("no-colima", true), &nav);
        store.exhaustivity(crate::Exhaustivity::Off);
        store.send(FirstRunAction::OnAppear, |_| {});
        store.receive_where(|a| matches!(a, FirstRunAction::Loaded(_)), |_| {});
        assert_eq!(store.state().load, Load::Loaded);
        let kinds: Vec<_> = store.state().engines.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, vec![EngineKind::Docker, EngineKind::Podman]);
        store.skip_received();
    }

    /// H3: Colima missing and nothing running is the "No engine found" screen (Add a Remote Host, Check Again), not an error.
    #[test]
    fn case_set_55_no_colima_and_nothing_running_is_not_an_error() {
        let nav = Navigator::new();
        let mut store = store(clients("no-colima", false), &nav);
        store.exhaustivity(crate::Exhaustivity::Off);
        store.send(FirstRunAction::OnAppear, |_| {});
        store.receive_where(|a| matches!(a, FirstRunAction::Loaded(_)), |_| {});
        assert_eq!(store.state().load, Load::Loaded);
        // The fake always has the default Docker context, with nothing answering on it: listed, not running, no Colima row.
        assert!(!store.state().any_running(), "{:?}", store.state().engines);
        assert!(store
            .state()
            .engines
            .iter()
            .all(|e| e.kind != EngineKind::Colima));
        store.skip_received();
    }

    /// M10: one main action. Four running engines still give one suggested Use.
    #[test]
    fn case_set_50_one_suggested_engine() {
        let running = EngineState::Running { version: None };
        let s = loaded(vec![
            engine(EngineKind::Docker, "Docker", EngineState::NotRunning, "d"),
            engine(EngineKind::Podman, "Podman", running.clone(), "p"),
            engine(EngineKind::Colima, "default", running, "c"),
        ]);
        assert_eq!(s.suggested().as_deref(), Some("podman"));
        assert_eq!(loaded(vec![]).suggested(), None);
    }

    #[test]
    fn case_set_56_check_again() {
        let nav = Navigator::new();
        let mut store = store_with(vec![], &nav);
        store.exhaustivity(crate::Exhaustivity::Off);
        store.send(FirstRunAction::CheckAgain, |s| s.load = Load::Loading);
        store.receive_where(|a| matches!(a, FirstRunAction::Loaded(_)), |_| {});
        assert_eq!(store.state().load, Load::Loaded);
        assert!(!store.state().engines.is_empty());
        store.skip_received();
    }

    #[test]
    fn case_set_57_skip() {
        let nav = Navigator::new();
        let mut store = store_with(vec![], &nav);
        store.send(FirstRunAction::SkipTapped, |s| s.finished = true);
        store.receive(FirstRunAction::Delegate(Delegate::Finished(None)), |_| {});
        store.finish();
        assert!(
            block_on(store.deps().clients.settings.load())
                .unwrap()
                .first_run_done
        );
    }

    #[test]
    fn case_set_58_load_failure_then_retry() {
        let nav = Navigator::new();
        let c = clients("error", false);
        let error = block_on(c.machines.list()).unwrap_err();
        let mut store = store(c, &nav);
        store.send(FirstRunAction::OnAppear, |_| {});
        let e = error.clone();
        store.receive(FirstRunAction::LoadFailed(error.clone()), move |s| {
            s.load = Load::Failed(e)
        });
        store.send(FirstRunAction::CheckAgain, |s| s.load = Load::Loading);
        let e = error.clone();
        store.receive(FirstRunAction::LoadFailed(error), move |s| {
            s.load = Load::Failed(e)
        });
        store.finish();
    }
}
