// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Settings page's state, actions and reducer. Twin of `Sources/FeatureSettings/SettingsFeature.swift`.
//!
//! Panes General, Colima and Docker (one About: the About page has the version and licences). Every change applies at once and is saved
//! through the `Settings` client; a failed save puts the old value back and says why in a toast. Launch at login asks the system first.
//! The page jumps out only by delegate: copying the install command and the appearance the window must draw.

use crate::{Effect, Sender};
use desk_model::{
    Appearance, DeskContext, DeskError, DeskSettings, QuitMachines, UpdateCheck, UpdatesInfo,
};
use std::time::{Duration, SystemTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pane {
    General,
    Colima,
    Docker,
}

impl Pane {
    pub const ALL: [Pane; 3] = [Pane::General, Pane::Colima, Pane::Docker];
    pub fn id(self) -> &'static str {
        match self {
            Pane::General => "general",
            Pane::Colima => "colima",
            Pane::Docker => "docker",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Pane::General => "General",
            Pane::Colima => "Colima",
            Pane::Docker => "Docker",
        }
    }
    /// The kit icon of the pane's sidebar row.
    pub fn icon(self) -> &'static str {
        match self {
            Pane::General => "settings",
            Pane::Colima => "package",
            Pane::Docker => "plug",
        }
    }
    pub fn from_id(id: &str) -> Option<Pane> {
        Pane::ALL.into_iter().find(|p| p.id() == id)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Load {
    Loading,
    Loaded,
    Failed(DeskError),
}

/// General > Updates. CONTRACT REQUEST: an `Updates` client (status, check, the two switches); until it exists the page keeps this value
/// itself and a check only moves the "last checked" time.
#[derive(Clone, Debug, PartialEq)]
pub struct UpdatesStatus {
    pub can_update: bool,
    pub automatic_checks: bool,
    pub automatic_downloads: bool,
    pub last_check: Option<SystemTime>,
    /// Why this copy cannot update (shown under the version).
    pub reason: Option<String>,
    pub checking: bool,
}

impl UpdatesStatus {
    pub fn available() -> Self {
        Self {
            can_update: true,
            automatic_checks: true,
            automatic_downloads: false,
            last_check: None,
            reason: None,
            checking: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsState {
    pub pane: Pane,
    pub load: Load,
    pub settings: DeskSettings,
    /// Where Colima was found (none: not found).
    pub detected_colima_path: Option<String>,
    pub is_checking_colima: bool,
    pub machines: Vec<String>,
    pub contexts: Vec<DeskContext>,
    pub toast: Option<String>,
    pub updates: UpdatesStatus,
    /// "0.3.0 (1)": the running version, for the Updates group.
    pub app_version: String,
    /// This is a Mac: the words say "menu bar icon", "Launch Colima Desk at login" and name Homebrew. Elsewhere they are the Linux words.
    pub mac: bool,
}

impl SettingsState {
    pub fn new(pane: Pane, app_version: impl Into<String>) -> Self {
        Self {
            pane,
            load: Load::Loading,
            settings: DeskSettings::default(),
            detected_colima_path: None,
            is_checking_colima: false,
            machines: vec![],
            contexts: vec![],
            toast: None,
            updates: UpdatesStatus::available(),
            app_version: app_version.into(),
            mac: std::env::consts::OS == "macos",
        }
    }

    /// The title of the switch that starts the app at login: the Mac's words, or "Start at login" (spec-linux-platform).
    pub fn launch_at_login_title(&self) -> &'static str {
        if self.mac {
            "Launch Colima Desk at login"
        } else {
            "Start at login"
        }
    }

    /// The title of the switch for the icon in the system's bar: the menu bar on a Mac, the tray elsewhere.
    pub fn tray_icon_title(&self) -> &'static str {
        if self.mac {
            "Show the menu bar icon"
        } else {
            "Show the tray icon"
        }
    }

    /// What the "Colima was not found" notice says to do.
    pub fn colima_missing_hint(&self) -> &'static str {
        if self.mac {
            "Install it with Homebrew, or choose where it is below."
        } else {
            "Install Colima with your package manager or from github.com/abiosoft/colima/releases, or choose where it is below."
        }
    }

    /// The command the notice offers to copy: Homebrew's on a Mac; none elsewhere (the one Linux sentence says how, and Colima Desk
    /// never installs it).
    pub fn install_command(&self) -> Option<&'static str> {
        self.mac.then_some(INSTALL_COMMAND)
    }

    /// The path in use: the person's choice, else the detected one.
    pub fn effective_colima_path(&self) -> Option<&str> {
        self.settings
            .colima_path
            .as_deref()
            .or(self.detected_colima_path.as_deref())
    }
    pub fn colima_found(&self) -> bool {
        self.effective_colima_path().is_some()
    }
    /// The Docker pane's rows: Colima machines only (Colima Desk shows only Colima's state).
    pub fn colima_contexts(&self) -> Vec<&DeskContext> {
        self.contexts
            .iter()
            .filter(|c| machine_of_context(&c.name).is_some())
            .collect()
    }
    /// The engine docker commands go to when it is not a Colima machine ("kiri", "OrbStack", "Docker").
    pub fn docker_engine_name(&self) -> Option<String> {
        self.contexts
            .iter()
            .find(|c| c.is_current && machine_of_context(&c.name).is_none())
            .map(|c| desk_model::engine_names::engine_of_context(&c.name))
    }
    /// docker commands go to a context that is not a Colima machine: the pane says "Not Colima", read only.
    pub fn docker_not_colima(&self) -> bool {
        self.contexts
            .iter()
            .any(|c| c.is_current && machine_of_context(&c.name).is_none())
    }
}

/// `colima` is the machine `default`; `colima-work` is `work`; every other context is not Colima's.
pub fn machine_of_context(context: &str) -> Option<String> {
    if context == "colima" {
        return Some("default".into());
    }
    context
        .strip_prefix("colima-")
        .filter(|m| !m.is_empty())
        .map(str::to_string)
}

/// The context Colima makes for a machine.
pub fn context_of_machine(machine: &str) -> String {
    if machine == "default" {
        "colima".into()
    } else {
        format!("colima-{machine}")
    }
}

/// A Docker pane row's title: the machine's name for a Colima context, else "Not Colima".
pub fn context_title(context: &str) -> String {
    machine_of_context(context).unwrap_or_else(|| "Not Colima".into())
}

pub const INSTALL_COMMAND: &str = "brew install colima";
/// The words of the install notice on Linux (the demo never installs anything; Colima comes from the distribution or its releases).
pub const REFRESH_RANGE: (f64, f64) = (1.0, 60.0);
/// The Settings choice that follows docker.
pub const DOCKERS_CHOICE: &str = "The one docker uses (recommended)";
pub const QUIT_MACHINES_TITLE: &str = "When quitting with machines running";

pub fn quit_machines_words(choice: QuitMachines) -> &'static str {
    match choice {
        QuitMachines::Ask => "Ask every time",
        QuitMachines::Stop => "Stop the machines",
        QuitMachines::KeepRunning => "Keep them running",
    }
}

pub fn appearance_words(a: Appearance) -> &'static str {
    match a {
        Appearance::System => "System",
        Appearance::Light => "Light",
        Appearance::Dark => "Dark",
    }
}

/// What one load brings back.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub settings: DeskSettings,
    pub colima_path: Option<String>,
    pub machines: Vec<String>,
    pub contexts: Vec<DeskContext>,
}

/// What the page asks of the app (`SettingsFeature` has none in Swift: the window reads the saved settings itself).
#[derive(Clone, Debug, PartialEq)]
pub enum Delegate {
    /// The saved settings changed: the shell draws the new appearance and menu bar icon at once.
    SettingsChanged(DeskSettings),
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettingsAction {
    OnAppear,
    Reload,
    Loaded(Snapshot),
    LoadFailed(DeskError),
    SelectPane(Pane),

    // General
    SetLaunchAtLogin(bool),
    LaunchAtLoginFailed(DeskError),
    SetAppearance(Appearance),
    SetMenuBarIcon(bool),
    SetStartDefaultMachine(bool),
    SetQuitWithMachines(QuitMachines),
    // General > Updates
    CheckForUpdatesTapped,
    /// The Software Update window changed the updater (a check, a download, the checkbox): read its account again.
    RefreshUpdates,
    UpdatesChecked(SystemTime),
    /// The updater's own account of General > Updates, read with the settings (a fake world has none).
    UpdatesRead(UpdatesInfo),
    /// A check found this version.
    UpdateFound(String, SystemTime),
    /// A check could not finish: the sentence to show.
    UpdateCheckFailed(String),
    SetAutomaticChecks(bool),
    SetAutomaticDownloads(bool),
    // Colima
    SetColimaPath(String),
    ResetColimaPath,
    CheckColimaAgain,
    CopyInstallCommand,
    ColimaChecked(Option<String>),
    SetDefaultMachine(Option<String>),
    SetRefreshSeconds(f64),
    // Docker
    UseDockerContext(String),
    DockerContextsLoaded {
        contexts: Vec<DeskContext>,
        sentence: String,
    },
    DockerSwitchFailed(DeskError),

    Saved,
    SaveFailed {
        error: DeskError,
        previous: DeskSettings,
    },
    ToastCleared,
    Delegate(Delegate),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Toast,
}

const TOAST_FOR: Duration = Duration::from_secs(3);

fn load() -> Effect<SettingsAction> {
    Effect::run_with(
        "load settings",
        |deps, send: Sender<SettingsAction>| async move {
            let c = &deps.clients;
            match c.settings.load().await {
                Err(error) => send.send(SettingsAction::LoadFailed(error)),
                Ok(settings) => {
                    let colima_path = c.system.colima_path().await.ok().flatten();
                    let machines = c
                        .machines
                        .list()
                        .await
                        .map(|l| l.into_iter().map(|m| m.name).collect())
                        .unwrap_or_default();
                    let contexts = c.system.docker_contexts().await.unwrap_or_default();
                    send.send(SettingsAction::Loaded(Snapshot {
                        settings,
                        colima_path,
                        machines,
                        contexts,
                    }));
                    if let Ok(Some(info)) = c.settings.updates().await {
                        send.send(SettingsAction::UpdatesRead(info));
                    }
                }
            }
        },
    )
}

/// Tells the updater the two switches of General > Updates.
fn update_switches(checks: bool, downloads: bool) -> Effect<SettingsAction> {
    Effect::fire_and_forget("set update switches", move |deps| async move {
        let _ = deps.clients.settings.set_updates(checks, downloads).await;
    })
}

fn check_colima(state: &mut SettingsState) -> Effect<SettingsAction> {
    state.is_checking_colima = true;
    Effect::run_with("check colima", |deps, send| async move {
        let path = deps.clients.system.colima_path().await.ok().flatten();
        send.send(SettingsAction::ColimaChecked(path));
    })
}

fn show_toast(state: &mut SettingsState, text: impl Into<String>) -> Effect<SettingsAction> {
    state.toast = Some(text.into());
    Effect::run_with("toast", |deps, send| async move {
        deps.clock.sleep(TOAST_FOR).await;
        send.send(SettingsAction::ToastCleared);
    })
    .cancellable(CancelID::Toast, true)
}

/// Applies `edit` to the settings at once and saves; a failed save puts the old settings back.
fn change(
    state: &mut SettingsState,
    edit: impl FnOnce(&mut DeskSettings),
) -> Effect<SettingsAction> {
    let previous = state.settings.clone();
    let mut new = previous.clone();
    edit(&mut new);
    if new == previous {
        return Effect::none();
    }
    state.settings = new.clone();
    Effect::run_with("save settings", move |deps, send| async move {
        match deps.clients.settings.save(new.clone()).await {
            Ok(()) => {
                send.send(SettingsAction::Saved);
                send.send(SettingsAction::Delegate(Delegate::SettingsChanged(new)));
            }
            Err(error) => send.send(SettingsAction::SaveFailed { error, previous }),
        }
    })
}

pub fn reduce(state: &mut SettingsState, action: SettingsAction) -> Vec<Effect<SettingsAction>> {
    use SettingsAction as A;
    let effect = match action {
        // Every time the page shows: the machines and Docker contexts may have changed elsewhere. Values on show stay meanwhile.
        A::OnAppear => load(),
        A::Reload => {
            state.load = Load::Loading;
            load()
        }
        A::Loaded(snapshot) => {
            state.load = Load::Loaded;
            state.settings = snapshot.settings;
            state.detected_colima_path = snapshot.colima_path;
            state.machines = snapshot.machines;
            state.contexts = snapshot.contexts;
            Effect::none()
        }
        A::LoadFailed(error) => {
            state.load = Load::Failed(error);
            Effect::none()
        }
        A::SelectPane(pane) => {
            state.pane = pane;
            Effect::none()
        }

        A::SetLaunchAtLogin(on) => {
            if state.settings.launch_at_login == on {
                return vec![];
            }
            state.settings.launch_at_login = on;
            let saved = state.settings.clone();
            // The system first; the choice is saved only after it worked, so the next launch does not undo it.
            Effect::run_with("launch at login", move |deps, send| async move {
                if let Err(error) = deps.clients.settings.set_launch_at_login(on).await {
                    send.send(A::LaunchAtLoginFailed(error));
                    return;
                }
                match deps.clients.settings.save(saved.clone()).await {
                    Ok(()) => send.send(A::Saved),
                    Err(error) => {
                        let mut previous = saved;
                        previous.launch_at_login = !on;
                        send.send(A::SaveFailed { error, previous });
                    }
                }
            })
        }
        A::LaunchAtLoginFailed(error) => {
            state.settings.launch_at_login = !state.settings.launch_at_login;
            show_toast(
                state,
                format!("Could not change launch at login: {}", error.message),
            )
        }
        A::SetAppearance(a) => change(state, |s| s.appearance = a),
        A::SetMenuBarIcon(on) => change(state, |s| s.show_menu_bar_icon = on),
        A::SetStartDefaultMachine(on) => change(state, |s| s.start_default_machine_on_open = on),
        A::SetQuitWithMachines(choice) => change(state, |s| s.quit_with_machines_running = choice),

        A::CheckForUpdatesTapped => {
            if !state.updates.can_update || state.updates.checking {
                return vec![];
            }
            state.updates.checking = true;
            Effect::run_with("check for updates", |deps, send| async move {
                deps.clock.sleep(Duration::from_millis(800)).await;
                match deps.clients.settings.check_for_updates().await {
                    Ok(UpdateCheck::UpToDate) => send.send(A::UpdatesChecked(deps.date.now())),
                    Ok(UpdateCheck::Available { version }) => {
                        send.send(A::UpdateFound(version, deps.date.now()))
                    }
                    Ok(UpdateCheck::Failed(sentence)) => send.send(A::UpdateCheckFailed(sentence)),
                    Err(error) => send.send(A::UpdateCheckFailed(error.message)),
                }
            })
        }
        A::RefreshUpdates => Effect::run_with("read the updater", |deps, send| async move {
            if let Ok(Some(info)) = deps.clients.settings.updates().await {
                send.send(A::UpdatesRead(info));
            }
        }),
        A::UpdatesChecked(at) => {
            state.updates.checking = false;
            state.updates.last_check = Some(at);
            show_toast(state, "Colima Desk is up to date")
        }
        A::UpdatesRead(info) => {
            state.updates.can_update = info.can_update;
            state.updates.reason = info.reason;
            state.updates.automatic_checks = info.automatic_checks;
            state.updates.automatic_downloads = info.automatic_downloads;
            state.updates.last_check = info
                .last_checked
                .and_then(|s| u64::try_from(s).ok())
                .map(|s| SystemTime::UNIX_EPOCH + Duration::from_secs(s));
            Effect::none()
        }
        A::UpdateFound(version, at) => {
            state.updates.checking = false;
            state.updates.last_check = Some(at);
            show_toast(state, format!("Colima Desk {version} is available"))
        }
        A::UpdateCheckFailed(sentence) => {
            state.updates.checking = false;
            show_toast(state, format!("Could not check for updates: {sentence}"))
        }
        A::SetAutomaticChecks(on) => {
            if !state.updates.can_update || state.updates.automatic_checks == on {
                return vec![];
            }
            state.updates.automatic_checks = on;
            let downloads = state.updates.automatic_downloads;
            update_switches(on, downloads)
        }
        A::SetAutomaticDownloads(on) => {
            if !state.updates.can_update || state.updates.automatic_downloads == on {
                return vec![];
            }
            state.updates.automatic_downloads = on;
            let checks = state.updates.automatic_checks;
            update_switches(checks, on)
        }

        A::SetColimaPath(path) => {
            let trimmed = path.trim().to_string();
            change(state, |s| {
                s.colima_path = (!trimmed.is_empty()).then_some(trimmed)
            })
        }
        A::ResetColimaPath => {
            if state.settings.colima_path.is_none() {
                return vec![];
            }
            let saved = change(state, |s| s.colima_path = None);
            return vec![saved, check_colima(state)];
        }
        A::CheckColimaAgain => check_colima(state),
        A::CopyInstallCommand => match state.install_command() {
            // The clipboard is the host's (`deps.host`), not a delegate the view carries out.
            Some(command) => Effect::copy(command),
            None => Effect::none(),
        },
        A::ColimaChecked(path) => {
            state.is_checking_colima = false;
            state.detected_colima_path = path;
            Effect::none()
        }
        A::SetDefaultMachine(name) => change(state, |s| s.default_machine = name),
        A::SetRefreshSeconds(seconds) => {
            let clamped = seconds.round().clamp(REFRESH_RANGE.0, REFRESH_RANGE.1);
            change(state, |s| s.refresh_seconds = clamped)
        }

        A::UseDockerContext(name) => {
            if !state
                .contexts
                .iter()
                .any(|c| c.name == name && !c.is_current)
            {
                return vec![];
            }
            Effect::run_with("use docker context", move |deps, send| async move {
                let system = &deps.clients.system;
                match system.use_docker_context(&name).await {
                    Err(error) => send.send(A::DockerSwitchFailed(error)),
                    Ok(()) => match system.docker_contexts().await {
                        Ok(contexts) => send.send(A::DockerContextsLoaded {
                            contexts,
                            sentence: switch_sentence(&name),
                        }),
                        Err(error) => send.send(A::DockerSwitchFailed(error)),
                    },
                }
            })
        }
        A::DockerContextsLoaded { contexts, sentence } => {
            state.contexts = contexts;
            show_toast(state, sentence)
        }
        A::DockerSwitchFailed(error) => show_toast(
            state,
            format!("Could not switch the Docker context: {}", error.message),
        ),

        A::Saved => Effect::none(),
        A::SaveFailed { error, previous } => {
            state.settings = previous;
            show_toast(
                state,
                format!("Could not save the setting: {}", error.message),
            )
        }
        A::ToastCleared => {
            state.toast = None;
            Effect::none()
        }
        A::Delegate(_) => Effect::none(),
    };
    vec![effect]
}

/// The sentence a switch ends in: "docker commands now go to work."
pub fn switch_sentence(context: &str) -> String {
    match machine_of_context(context) {
        Some(machine) => format!("docker commands now go to {machine}."),
        None => "docker commands don't use Colima now.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Deps, Reduce, TcaStore};
    use desk_model::DeskClients;
    use futures_lite::future::block_on;

    const CONTEXTS: &str = r#""docker_contexts": [
      {"name": "colima", "endpoint": "unix:///tmp/colima-desk-fake/default/docker.sock", "is_current": true},
      {"name": "colima-work", "endpoint": "unix:///tmp/colima-desk-fake/work/docker.sock", "is_current": false},
      {"name": "default", "endpoint": "unix:///var/run/docker.sock", "is_current": false}
    ],"#;

    fn clients(world: &str) -> DeskClients {
        let text = match world {
            "error" => include_str!("../../../fixtures/worlds/error.json"),
            "no-colima" => include_str!("../../../fixtures/worlds/no-colima.json"),
            _ => include_str!("../../../fixtures/worlds/busy-20.json"),
        };
        let text = text.replace("\"docker_contexts\": [],", CONTEXTS);
        desk_fakes::World::from_json(&text)
            .unwrap()
            .with_delay(Duration::ZERO)
            .clients()
    }

    fn store(
        world: &str,
        state: SettingsState,
    ) -> (TcaStore<SettingsState, SettingsAction>, DeskClients) {
        store_with_host(world, state, crate::RecordingHost::new())
    }

    fn store_with_host(
        world: &str,
        state: SettingsState,
        host: crate::RecordingHost,
    ) -> (TcaStore<SettingsState, SettingsAction>, DeskClients) {
        let c = clients(world);
        let deps = Deps::test()
            .with_clients(c.clone())
            .with_host(std::sync::Arc::new(host))
            .with_test_clock()
            .with_date(std::sync::Arc::new(crate::deps::ConstantDate(
                SystemTime::UNIX_EPOCH,
            )));
        let store = TcaStore::with_reducer(state, Reduce::new(reduce), deps);
        (store, c)
    }

    fn loaded(pane: Pane) -> SettingsState {
        let mut s = SettingsState::new(pane, "0.3.0 (1)");
        s.load = Load::Loaded;
        s
    }

    fn snapshot(c: &DeskClients) -> Snapshot {
        Snapshot {
            settings: block_on(c.settings.load()).unwrap(),
            colima_path: block_on(c.system.colima_path()).unwrap(),
            machines: block_on(c.machines.list())
                .unwrap()
                .into_iter()
                .map(|m| m.name)
                .collect(),
            contexts: block_on(c.system.docker_contexts()).unwrap(),
        }
    }

    #[test]
    fn settings_s01_opens_with_the_saved_values() {
        let (mut store, c) = store("busy-20", SettingsState::new(Pane::General, "0.3.0 (1)"));
        let snap = snapshot(&c);
        store.send(SettingsAction::OnAppear, |_| {});
        let s2 = snap.clone();
        store.receive(SettingsAction::Loaded(snap), move |s| {
            s.load = Load::Loaded;
            s.settings = s2.settings;
            s.detected_colima_path = s2.colima_path;
            s.machines = s2.machines;
            s.contexts = s2.contexts;
        });
        assert_eq!(store.state().settings, DeskSettings::default());
        assert!(!store.state().machines.is_empty());
        store.finish();
    }

    #[test]
    fn settings_s02_load_failure_then_try_again() {
        let (mut store, c) = store("error", SettingsState::new(Pane::General, "0.3.0 (1)"));
        let error = block_on(c.settings.load()).unwrap_err();
        store.send(SettingsAction::OnAppear, |_| {});
        let e = error.clone();
        store.receive(SettingsAction::LoadFailed(error.clone()), move |s| {
            s.load = Load::Failed(e)
        });
        store.send(SettingsAction::Reload, |s| s.load = Load::Loading);
        let e = error.clone();
        store.receive(SettingsAction::LoadFailed(error), move |s| {
            s.load = Load::Failed(e)
        });
        store.finish();
    }

    #[test]
    fn settings_s03_launch_at_login_on() {
        let (mut store, c) = store("busy-20", loaded(Pane::General));
        store.send(SettingsAction::SetLaunchAtLogin(true), |s| {
            s.settings.launch_at_login = true
        });
        store.receive(SettingsAction::Saved, |_| {});
        assert!(block_on(c.settings.launch_at_login()).unwrap());
        assert!(block_on(c.settings.load()).unwrap().launch_at_login);
        store.finish();
    }

    #[test]
    fn settings_s04_launch_at_login_that_fails_goes_back() {
        let (mut store, c) = store("error", loaded(Pane::General));
        let error = block_on(c.settings.launch_at_login()).unwrap_err();
        let message = format!("Could not change launch at login: {}", error.message);
        store.send(SettingsAction::SetLaunchAtLogin(true), |s| {
            s.settings.launch_at_login = true
        });
        let m = message.clone();
        store.receive(SettingsAction::LaunchAtLoginFailed(error), move |s| {
            s.settings.launch_at_login = false;
            s.toast = Some(m);
        });
        store.advance(TOAST_FOR);
        store.receive(SettingsAction::ToastCleared, |s| s.toast = None);
        store.finish();
    }

    #[test]
    fn settings_s05_appearance_is_saved_and_drawn_at_once() {
        let (mut store, c) = store("busy-20", loaded(Pane::General));
        store.send(SettingsAction::SetAppearance(Appearance::Dark), |s| {
            s.settings.appearance = Appearance::Dark
        });
        let saved = store.state().settings.clone();
        store.receive(SettingsAction::Saved, |_| {});
        store.receive(
            SettingsAction::Delegate(Delegate::SettingsChanged(saved)),
            |_| {},
        );
        assert_eq!(
            block_on(c.settings.load()).unwrap().appearance,
            Appearance::Dark
        );
        store.finish();
    }

    #[test]
    fn settings_s06_the_menu_bar_icon_is_switched_off() {
        let (mut store, c) = store("busy-20", loaded(Pane::General));
        store.send(SettingsAction::SetMenuBarIcon(false), |s| {
            s.settings.show_menu_bar_icon = false
        });
        let saved = store.state().settings.clone();
        store.receive(SettingsAction::Saved, |_| {});
        store.receive(
            SettingsAction::Delegate(Delegate::SettingsChanged(saved)),
            |_| {},
        );
        assert!(!block_on(c.settings.load()).unwrap().show_menu_bar_icon);
        store.finish();
    }

    /// L1 and M12 on Linux: the tray icon and "Start at login", and a Colima notice that names no Homebrew and offers no command.
    #[test]
    fn settings_s06_the_linux_words_say_tray_icon_and_start_at_login() {
        let mut s = loaded(Pane::General);
        s.mac = false;
        assert_eq!(s.tray_icon_title(), "Show the tray icon");
        assert_eq!(s.launch_at_login_title(), "Start at login");
        assert_eq!(s.install_command(), None);
        assert!(!s.colima_missing_hint().contains("Homebrew"));
        s.mac = true;
        assert_eq!(s.tray_icon_title(), "Show the menu bar icon");
        assert_eq!(s.launch_at_login_title(), "Launch Colima Desk at login");
        assert_eq!(s.install_command(), Some("brew install colima"));
        assert!(s.colima_missing_hint().contains("Homebrew"));
    }

    /// settings-S08 on Linux: there is no install command to copy, so pressing Copy sends nothing.
    #[test]
    fn settings_s08_on_linux_nothing_is_copied_because_no_command_is_offered() {
        let mut state = loaded(Pane::Colima);
        state.mac = false;
        let (mut store, _) = store("no-colima", state);
        store.send(SettingsAction::CopyInstallCommand, |_| {});
        store.finish();
    }

    #[test]
    fn settings_s07_the_colima_pane_shows_where_colima_is() {
        let mut s = loaded(Pane::Colima);
        s.detected_colima_path = Some("/usr/bin/colima".into());
        assert_eq!(s.effective_colima_path(), Some("/usr/bin/colima"));
        assert!(s.colima_found());
        s.settings.colima_path = Some("/opt/colima".into());
        assert_eq!(s.effective_colima_path(), Some("/opt/colima"));
    }

    #[test]
    fn settings_s08_colima_that_is_not_found_says_so() {
        // The Homebrew command to copy is the Mac's words; the Linux words are in the test below.
        let mut mac = loaded(Pane::Colima);
        mac.mac = true;
        let host = crate::RecordingHost::new();
        let (mut store, _c) = store_with_host("no-colima", mac, host.clone());
        assert!(!store.state().colima_found());
        store.send(SettingsAction::CheckColimaAgain, |s| {
            s.is_checking_colima = true
        });
        store.receive(SettingsAction::ColimaChecked(None), |s| {
            s.is_checking_colima = false
        });
        assert!(!store.state().colima_found());
        store.send(SettingsAction::CopyInstallCommand, |_| {});
        store.finish();
        assert_eq!(host.copied(), vec![INSTALL_COMMAND.to_string()]);
    }

    #[test]
    fn settings_s09_a_colima_path_is_chosen_and_reset() {
        let (mut store, _c) = store("busy-20", loaded(Pane::Colima));
        store.send(
            SettingsAction::SetColimaPath("  /opt/tools/colima  ".into()),
            |s| s.settings.colima_path = Some("/opt/tools/colima".into()),
        );
        let saved = store.state().settings.clone();
        store.receive(SettingsAction::Saved, |_| {});
        store.receive(
            SettingsAction::Delegate(Delegate::SettingsChanged(saved)),
            |_| {},
        );
        store.send(SettingsAction::ResetColimaPath, |s| {
            s.settings.colima_path = None;
            s.is_checking_colima = true;
        });
        let saved = store.state().settings.clone();
        store.receive(SettingsAction::Saved, |_| {});
        store.receive(
            SettingsAction::Delegate(Delegate::SettingsChanged(saved)),
            |_| {},
        );
        store.receive(
            SettingsAction::ColimaChecked(Some("/opt/homebrew/bin/colima".into())),
            |s| {
                s.is_checking_colima = false;
                s.detected_colima_path = Some("/opt/homebrew/bin/colima".into());
            },
        );
        store.finish();
    }

    #[test]
    fn settings_s10_the_machine_shown_when_the_app_opens_is_chosen_and_cleared() {
        let (mut store, c) = store("busy-20", loaded(Pane::Colima));
        store.send(
            SettingsAction::SetDefaultMachine(Some("work".into())),
            |s| s.settings.default_machine = Some("work".into()),
        );
        let saved = store.state().settings.clone();
        store.receive(SettingsAction::Saved, |_| {});
        store.receive(
            SettingsAction::Delegate(Delegate::SettingsChanged(saved)),
            |_| {},
        );
        assert_eq!(
            block_on(c.settings.load())
                .unwrap()
                .default_machine
                .as_deref(),
            Some("work")
        );
        store.send(SettingsAction::SetDefaultMachine(None), |s| {
            s.settings.default_machine = None
        });
        let saved = store.state().settings.clone();
        store.receive(SettingsAction::Saved, |_| {});
        store.receive(
            SettingsAction::Delegate(Delegate::SettingsChanged(saved)),
            |_| {},
        );
        store.finish();
    }

    #[test]
    fn settings_s11_the_refresh_interval_is_clamped() {
        let (mut store, _c) = store("busy-20", loaded(Pane::Colima));
        store.send(SettingsAction::SetRefreshSeconds(500.0), |s| {
            s.settings.refresh_seconds = 60.0
        });
        let saved = store.state().settings.clone();
        store.receive(SettingsAction::Saved, |_| {});
        store.receive(
            SettingsAction::Delegate(Delegate::SettingsChanged(saved)),
            |_| {},
        );
        store.send(SettingsAction::SetRefreshSeconds(0.2), |s| {
            s.settings.refresh_seconds = 1.0
        });
        let saved = store.state().settings.clone();
        store.receive(SettingsAction::Saved, |_| {});
        store.receive(
            SettingsAction::Delegate(Delegate::SettingsChanged(saved)),
            |_| {},
        );
        // The same value again changes nothing and saves nothing.
        store.send(SettingsAction::SetRefreshSeconds(1.0), |_| {});
        store.finish();
    }

    fn with_contexts(c: &DeskClients) -> SettingsState {
        let mut s = loaded(Pane::Docker);
        s.contexts = block_on(c.system.docker_contexts()).unwrap();
        s
    }

    #[test]
    fn settings_s12_the_docker_pane_lists_colima_machines_only() {
        let c = clients("busy-20");
        let s = with_contexts(&c);
        let names: Vec<_> = s.colima_contexts().iter().map(|c| c.name.clone()).collect();
        assert_eq!(names, ["colima", "colima-work"]);
        assert!(!s.docker_not_colima());
        assert_eq!(context_title("colima"), "default");
        assert_eq!(context_title("colima-work"), "work");
        assert_eq!(context_title("default"), "Not Colima");
    }

    #[test]
    fn settings_s13_the_docker_context_is_switched_to_a_machine() {
        let c = clients("busy-20");
        let state = with_contexts(&c);
        let (mut store, c) = store("busy-20", state);
        store.send(
            SettingsAction::UseDockerContext("colima-work".into()),
            |_| {},
        );
        let contexts = {
            let mut v = block_on(c.system.docker_contexts()).unwrap();
            // The store's own world is a new world: the switch has happened in it, not in `c`'s copy.
            for x in v.iter_mut() {
                x.is_current = x.name == "colima-work";
            }
            v
        };
        let sentence = "docker commands now go to work.".to_string();
        let (ctx, sen) = (contexts.clone(), sentence.clone());
        store.receive(
            SettingsAction::DockerContextsLoaded { contexts, sentence },
            move |s| {
                s.contexts = ctx;
                s.toast = Some(sen);
            },
        );
        store.advance(TOAST_FOR);
        store.receive(SettingsAction::ToastCleared, |s| s.toast = None);
        // The row in use takes no second press.
        store.send(
            SettingsAction::UseDockerContext("colima-work".into()),
            |_| {},
        );
        store.finish();
    }

    #[test]
    fn settings_s14_a_docker_switch_that_fails_says_why() {
        let c = clients("busy-20");
        let mut state = with_contexts(&c);
        state.contexts.push(DeskContext {
            name: "colima-gone".into(),
            endpoint: "unix:///x".into(),
            is_current: false,
        });
        let (mut store, c) = store("busy-20", state);
        // A name the world does not know: the switch fails in the client.
        let error = block_on(c.system.use_docker_context("colima-gone")).unwrap_err();
        store.send(
            SettingsAction::UseDockerContext("colima-gone".into()),
            |_| {},
        );
        let message = format!("Could not switch the Docker context: {}", error.message);
        let m = message.clone();
        store.receive(SettingsAction::DockerSwitchFailed(error), move |s| {
            s.toast = Some(m)
        });
        store.advance(TOAST_FOR);
        store.receive(SettingsAction::ToastCleared, |s| s.toast = None);
        store.finish();
    }

    #[test]
    fn settings_s15_there_is_no_about_pane() {
        assert_eq!(
            Pane::ALL.map(|p| p.title()),
            ["General", "Colima", "Docker"]
        );
    }

    #[test]
    fn settings_s16_panes_are_chosen() {
        let (mut store, _c) = store("busy-20", loaded(Pane::General));
        store.send(SettingsAction::SelectPane(Pane::Docker), |s| {
            s.pane = Pane::Docker
        });
        assert_eq!(Pane::from_id("colima"), Some(Pane::Colima));
        store.finish();
    }

    #[test]
    fn settings_s20_settings_read_again_every_time_they_show() {
        let (mut store, c) = store("busy-20", loaded(Pane::General));
        let snap = snapshot(&c);
        store.send(SettingsAction::OnAppear, |_| {});
        let s2 = snap.clone();
        store.receive(SettingsAction::Loaded(snap), move |s| {
            s.settings = s2.settings;
            s.detected_colima_path = s2.colima_path;
            s.machines = s2.machines;
            s.contexts = s2.contexts;
        });
        store.finish();
    }

    #[test]
    fn settings_s22_start_the_default_machine_is_on_by_default_and_saved_when_off() {
        assert!(DeskSettings::default().start_default_machine_on_open);
        let (mut store, c) = store("busy-20", loaded(Pane::General));
        store.send(SettingsAction::SetStartDefaultMachine(false), |s| {
            s.settings.start_default_machine_on_open = false
        });
        let saved = store.state().settings.clone();
        store.receive(SettingsAction::Saved, |_| {});
        store.receive(
            SettingsAction::Delegate(Delegate::SettingsChanged(saved)),
            |_| {},
        );
        assert!(
            !block_on(c.settings.load())
                .unwrap()
                .start_default_machine_on_open
        );
        store.finish();
    }

    #[test]
    fn settings_s25_what_quit_does_is_saved_for_each_choice() {
        for choice in [
            QuitMachines::Stop,
            QuitMachines::KeepRunning,
            QuitMachines::Ask,
        ] {
            let mut start = loaded(Pane::General);
            start.settings.quit_with_machines_running = if choice == QuitMachines::Ask {
                QuitMachines::Stop
            } else {
                QuitMachines::Ask
            };
            let (mut store, _c) = store("busy-20", start);
            store.send(SettingsAction::SetQuitWithMachines(choice), move |s| {
                s.settings.quit_with_machines_running = choice
            });
            let saved = store.state().settings.clone();
            store.receive(SettingsAction::Saved, |_| {});
            store.receive(
                SettingsAction::Delegate(Delegate::SettingsChanged(saved)),
                |_| {},
            );
            store.finish();
        }
        assert_eq!(quit_machines_words(QuitMachines::Ask), "Ask every time");
    }

    #[test]
    fn settings_s01_updates_keep_their_switches_and_a_check_moves_the_time() {
        let (mut store, _c) = store("busy-20", loaded(Pane::General));
        store.send(SettingsAction::SetAutomaticChecks(false), |s| {
            s.updates.automatic_checks = false
        });
        store.send(SettingsAction::CheckForUpdatesTapped, |s| {
            s.updates.checking = true
        });
        store.advance(Duration::from_millis(800));
        store.receive_where(
            |a| matches!(a, SettingsAction::UpdatesChecked(_)),
            |s| {
                s.updates.checking = false;
                s.updates.last_check = Some(SystemTime::UNIX_EPOCH);
                s.toast = Some("Colima Desk is up to date".into());
            },
        );
        store.skip_in_flight();
    }
}
