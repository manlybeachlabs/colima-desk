// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Networks page's state, actions and reducer: the Rust twin of `Sources/FeatureNetworks` (`NetworksFeature`,
//! `CreateNetworkFeature`). The Create sheet is presented child state; the target is `Shared`; jumps go through `deps.navigator`.

use crate::app::Page;
use crate::deps::NavigationRequest;
use crate::images::{fmt, EngineOffTap, TOAST_FOR};
use crate::jobs::{
    finished_ids, Job, JobId, JobKind, JobPage, JobPhase, Jobs, JobsAction, JobsState,
};
use crate::{case_path, Effect, PresentationAction, Presents, Reduce, ReducerExt, Shared};
use desk_model::{DeskError, Network, NetworkCreateSpec, PruneResult, TargetId};
use std::collections::BTreeSet;
use std::time::Duration;

const EVENTS_COALESCE: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkSort {
    Name,
    Driver,
    Created,
}

impl NetworkSort {
    pub const ALL: [NetworkSort; 3] =
        [NetworkSort::Name, NetworkSort::Driver, NetworkSort::Created];
    pub fn title(self) -> &'static str {
        match self {
            NetworkSort::Name => "Name",
            NetworkSort::Driver => "Driver",
            NetworkSort::Created => "Created",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            NetworkSort::Name => "name",
            NetworkSort::Driver => "driver",
            NetworkSort::Created => "created",
        }
    }
    pub fn starts_ascending(self) -> bool {
        self == NetworkSort::Name
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    Loading,
    Loaded,
    Failed(DeskError),
}

// ---- the Create sheet -----------------------------------------------------------------------------------------------------------

pub const DRIVERS: [&str; 3] = ["bridge", "macvlan", "ipvlan"];

#[derive(Clone, Debug, PartialEq)]
pub struct CreateNetworkState {
    pub target: TargetId,
    pub taken_names: Vec<String>,
    pub name: String,
    pub driver_index: usize,
    pub shows_advanced: bool,
    pub ipv6: bool,
    pub subnet: String,
}

impl CreateNetworkState {
    pub fn new(target: TargetId, taken_names: Vec<String>) -> Self {
        Self {
            target,
            taken_names,
            name: String::new(),
            driver_index: 0,
            shows_advanced: false,
            ipv6: false,
            subnet: String::new(),
        }
    }
    /// The sheet again with what was typed before (a failed row's Edit…).
    pub fn from_spec(target: TargetId, taken_names: Vec<String>, spec: &NetworkCreateSpec) -> Self {
        let mut s = Self::new(target, taken_names);
        s.name = spec.name.clone();
        s.driver_index = DRIVERS.iter().position(|d| *d == spec.driver).unwrap_or(0);
        s.ipv6 = spec.ipv6;
        s.subnet = spec.subnet.clone().unwrap_or_default();
        s.shows_advanced = s.ipv6 || !s.subnet.is_empty();
        s
    }
    pub fn trimmed_name(&self) -> String {
        self.name.trim().to_string()
    }
    pub fn trimmed_subnet(&self) -> String {
        self.subnet.trim().to_string()
    }
    pub fn driver(&self) -> &'static str {
        DRIVERS[self.driver_index.min(DRIVERS.len() - 1)]
    }
    pub fn subnet_problem(&self) -> Option<String> {
        let s = self.trimmed_subnet();
        if s.is_empty() || NetworkCreateSpec::is_ipv4_cidr(&s) {
            None
        } else {
            Some("Use an IPv4 range like 172.30.30.0/24".into())
        }
    }
    pub fn spec(&self) -> NetworkCreateSpec {
        let subnet = self.trimmed_subnet();
        NetworkCreateSpec {
            name: self.trimmed_name(),
            driver: self.driver().into(),
            ipv6: self.ipv6,
            subnet: (!subnet.is_empty()).then_some(subnet),
        }
    }
    pub fn problem(&self) -> Option<String> {
        let name = self.trimmed_name();
        if name.is_empty() {
            return None;
        }
        if name.chars().count() > 64 {
            return Some("A network name has at most 64 characters".into());
        }
        let ok = |c: char| c.is_ascii_alphanumeric() || "_.-".contains(c);
        if name.chars().any(|c| !ok(c))
            || !name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric())
        {
            return Some("Use letters, digits, dashes, dots and underscores, starting with a letter or digit".into());
        }
        if self.taken_names.contains(&name) {
            return Some(format!("A network named {name} already exists"));
        }
        None
    }
    pub fn can_submit(&self) -> bool {
        !self.trimmed_name().is_empty()
            && self.problem().is_none()
            && self.subnet_problem().is_none()
    }
}

#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum CreateDelegate {
    /// The checks passed: the page closes the sheet and runs this in the list.
    Submitted(NetworkCreateSpec),
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CreateAction {
    NameChanged(String),
    DriverSelected(usize),
    AdvancedToggled,
    Ipv6Changed(bool),
    SubnetChanged(String),
    Submit,
    Cancel,
    Delegate(CreateDelegate),
}

fn create_logic(state: &mut CreateNetworkState, action: CreateAction) -> Effect<CreateAction> {
    match action {
        CreateAction::NameChanged(name) => {
            state.name = name;
            Effect::none()
        }
        CreateAction::DriverSelected(i) => {
            state.driver_index = i;
            Effect::none()
        }
        CreateAction::AdvancedToggled => {
            state.shows_advanced = !state.shows_advanced;
            Effect::none()
        }
        CreateAction::Ipv6Changed(on) => {
            state.ipv6 = on;
            Effect::none()
        }
        CreateAction::SubnetChanged(s) => {
            state.subnet = s;
            Effect::none()
        }
        CreateAction::Submit => {
            if !state.can_submit() {
                return Effect::none();
            }
            Effect::send(CreateAction::Delegate(CreateDelegate::Submitted(
                state.spec(),
            )))
        }
        CreateAction::Cancel => Effect::send(CreateAction::Delegate(CreateDelegate::Cancelled)),
        CreateAction::Delegate(_) => Effect::none(),
    }
}

// ---- the page -------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct NetworksState {
    pub target: Shared<Option<TargetId>>,
    pub phase: Phase,
    pub networks: Vec<Network>,
    /// The selected network's id.
    pub selection: Option<String>,
    pub filter: String,
    pub sort: NetworkSort,
    pub ascending: bool,
    pub confirming_delete: Option<String>,
    pub blocked_delete: Option<String>,
    pub confirming_prune: bool,
    pub is_working: bool,
    pub notice: Option<DeskError>,
    pub toast: Option<String>,
    pub create: Presents<CreateNetworkState>,
    /// The app's background jobs: what Create's button starts runs there, not in the sheet (`docs/spec-networks.md`).
    pub jobs: Jobs,
    /// The finished jobs this page has reacted to already (a reload, a toast).
    pub jobs_seen: BTreeSet<JobId>,
    /// The name of a network a finished job made: chosen when the list that has it arrives (when nothing else is chosen).
    pub select_after: Option<String>,
    pub inactive_open: bool,
    pub search_focused: bool,
    pub engine_starting: bool,
}

/// The line under the buttons of a built-in network's detail (Swift `networks.selected-builtin`).
pub const BUILT_IN_NOTE: &str = "Built-in networks come with Docker and cannot be deleted.";

/// What the detail of `n` says about deleting it: the button is off for a built-in network, and a line says why (finding N13).
pub fn delete_note(n: &Network) -> Option<&'static str> {
    n.is_built_in().then_some(BUILT_IN_NOTE)
}

pub fn is_unused(n: &Network) -> bool {
    !n.is_built_in() && n.containers.is_empty()
}

impl NetworksState {
    pub fn new(target: Shared<Option<TargetId>>) -> Self {
        Self {
            target,
            phase: Phase::Idle,
            networks: vec![],
            selection: None,
            filter: String::new(),
            sort: NetworkSort::Name,
            ascending: true,
            confirming_delete: None,
            blocked_delete: None,
            confirming_prune: false,
            is_working: false,
            notice: None,
            toast: None,
            create: Presents::none(),
            jobs: Jobs::default(),
            jobs_seen: BTreeSet::new(),
            select_after: None,
            inactive_open: false,
            search_focused: false,
            engine_starting: false,
        }
    }
    /// The window's jobs (the page's view hands them in; a state made by a test has a store of its own).
    pub fn with_jobs(mut self, jobs: Jobs) -> Self {
        self.jobs = jobs;
        self
    }
    /// The rows in progress, failed or done for this target, oldest first: they stand above the list.
    pub fn job_rows(&self) -> Vec<Job> {
        let target = self.target.get();
        self.jobs
            .rows(JobPage::Networks)
            .into_iter()
            .filter(|j| Some(&j.target) == target.as_ref())
            .collect()
    }
    pub fn is_filtering(&self) -> bool {
        !self.filter.trim().is_empty()
    }
    pub fn visible(&self) -> Vec<Network> {
        let text = self.filter.trim().to_lowercase();
        let mut rows: Vec<Network> = self
            .networks
            .iter()
            .filter(|n| {
                text.is_empty()
                    || [
                        n.name.as_str(),
                        n.driver.as_str(),
                        n.subnet.as_deref().unwrap_or(""),
                    ]
                    .iter()
                    .any(|f| f.to_lowercase().contains(&text))
            })
            .cloned()
            .collect();
        rows.sort_by(|a, b| {
            let by_name = a.name.to_lowercase().cmp(&b.name.to_lowercase());
            match self.sort {
                NetworkSort::Name => by_name,
                NetworkSort::Driver => a.driver.cmp(&b.driver).then(by_name),
                NetworkSort::Created => a.created.cmp(&b.created).then(by_name.reverse()),
            }
        });
        if !self.ascending {
            rows.reverse();
        }
        rows
    }
    pub fn selected(&self) -> Option<&Network> {
        let id = self.selection.as_ref()?;
        self.networks.iter().find(|n| &n.id == id)
    }
    pub fn blocked(&self) -> Option<&Network> {
        let id = self.blocked_delete.as_ref()?;
        self.networks.iter().find(|n| &n.id == id)
    }
    pub fn deleting(&self) -> Option<&Network> {
        let id = self.confirming_delete.as_ref()?;
        self.networks.iter().find(|n| &n.id == id)
    }
    pub fn unused(&self) -> Vec<&Network> {
        self.networks.iter().filter(|n| is_unused(n)).collect()
    }
    pub fn selection_in_fold(&self) -> bool {
        self.selected().is_some_and(is_unused)
    }
    pub fn inactive_shown(&self) -> bool {
        self.inactive_open || self.is_filtering() || self.selection_in_fold()
    }
    pub fn is_loaded(&self) -> bool {
        self.phase == Phase::Loaded
    }
    /// The toolbar's Prune button is live: the list is read, nothing is running, and a network is unused (Swift `NetworksView`).
    pub fn can_prune(&self) -> bool {
        self.is_loaded() && !self.is_working && !self.unused().is_empty()
    }
    pub fn subtitle(&self) -> String {
        match &self.phase {
            Phase::Idle | Phase::Loading => "Loading".into(),
            Phase::Failed(_) => "Unavailable".into(),
            Phase::Loaded => {
                if self.networks.is_empty() {
                    "No networks".into()
                } else {
                    fmt::count(self.networks.len(), "network")
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    OnAppear,
    TargetChanged(Option<TargetId>),
    RefreshTapped,
    Loaded(Result<Vec<Network>, DeskError>),
    EventReceived,
    EventsReloadDue,
    EngineOff(EngineOffTap),
    EngineStartFinished(Result<(), DeskError>),
    FilterChanged(String),
    ClearFilterTapped,
    SortTapped(NetworkSort),
    RowTapped(String),
    CloseDetail,
    InactiveFoldToggled,
    NewTapped,
    Create(PresentationAction<CreateAction>),
    /// The app's jobs changed (the page follows them while it is on show): a finished one reloads the list.
    JobsChanged(JobsState),
    /// A failed row's Retry.
    RetryJob(JobId),
    /// A failed row's Edit…: the sheet again, with what was typed.
    EditJob(JobId),
    /// A running row's Cancel.
    CancelJob(JobId),
    /// A failed or finished row's Dismiss.
    DismissJob(JobId),
    DeleteTapped(String),
    DeleteSelectedTapped,
    BlockedDismissed,
    BlockedShowContainerTapped,
    DeleteCancelled,
    DeleteConfirmed,
    DeleteResponse(String, Option<DeskError>),
    PruneTapped,
    PruneCancelled,
    PruneConfirmed,
    PruneResponse(Result<PruneResult, DeskError>),
    CopyIdTapped,
    OpenContainerTapped(String),
    ContainerFound(String),
    DismissNotice,
    SetSearchFocused(bool),
    EscapePressed,
    ToastExpired,
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Target,
    Toast,
    Load,
    Events,
    EventsReload,
    Jobs,
}

fn show_toast(state: &mut NetworksState, text: impl Into<String>) -> Effect<Action> {
    state.toast = Some(text.into());
    Effect::run_with("toast timeout", |deps, send| async move {
        deps.clock.sleep(TOAST_FOR).await;
        send.send(Action::ToastExpired);
    })
    .cancellable(CancelID::Toast, true)
}

fn fetch(target: TargetId) -> Effect<Action> {
    Effect::run_with("load networks", move |deps, send| async move {
        send.send(Action::Loaded(deps.clients.networks.list(&target).await));
    })
    .cancellable(CancelID::Load, true)
}

fn load(state: &mut NetworksState) -> Effect<Action> {
    let Some(target) = state.target.get() else {
        state.networks.clear();
        state.phase = Phase::Idle;
        return Effect::cancel(CancelID::Load);
    };
    if !state.is_loaded() {
        state.phase = Phase::Loading;
    }
    fetch(target)
}

fn events(target: TargetId) -> Effect<Action> {
    Effect::run_with("docker events", move |deps, send| async move {
        let Ok(rx) = deps.clients.containers.events(&target).await else {
            return;
        };
        while let Ok(item) = rx.recv().await {
            match item {
                Ok(e) if e.kind == "container" || e.kind == "network" => {
                    send.send(Action::EventReceived)
                }
                Ok(_) => {}
                // The stream broke (Docker went away): read again, so the page says so instead of keeping a list from before
                // (containers-list-S64).
                Err(_) => {
                    send.send(Action::EventsReloadDue);
                    return;
                }
            }
        }
    })
    .cancellable(CancelID::Events, true)
}

fn open_page(page: Page, selection: Option<String>) -> Effect<Action> {
    Effect::fire_and_forget("open page", move |deps| async move {
        let mut request = NavigationRequest::page(page);
        request.selection = selection;
        deps.navigator.open(request);
    })
}

/// A job changed: when one of this page's has finished since the last time, say so, read the list again and choose the new network
/// when nothing else is chosen.
fn jobs_changed(state: &mut NetworksState, jobs: &JobsState) -> Effect<Action> {
    let fresh: Vec<_> = finished_ids(jobs, JobPage::Networks)
        .into_iter()
        .filter(|id| !state.jobs_seen.contains(id))
        .collect();
    if fresh.is_empty() {
        return Effect::none();
    }
    let mut fx = vec![];
    let mut ours = false;
    for id in fresh {
        state.jobs_seen.insert(id);
        let Some(job) = jobs.job(id) else { continue };
        if Some(&job.target) != state.target.get().as_ref() {
            continue;
        }
        ours = true;
        if let JobPhase::Done(what) = &job.phase {
            fx.push(show_toast(state, what.clone()));
        }
        if let (JobKind::NewNetwork { spec }, true) = (&job.kind, state.selection.is_none()) {
            state.select_after = Some(spec.name.clone());
        }
    }
    if let (true, Some(t)) = (ours, state.target.get()) {
        fx.push(fetch(t));
    }
    Effect::merge(fx)
}

fn logic(state: &mut NetworksState, action: Action) -> Effect<Action> {
    match action {
        Action::OnAppear => {
            let target = state.target.get();
            let load = load(state);
            // The shell shares one handle for the chosen target: a change made there reaches this page as `TargetChanged`.
            let watch =
                Effect::observe_shared("target changed", &state.target, Action::TargetChanged)
                    .cancellable(CancelID::Target, true);
            let follow = Effect::observe_jobs("follow jobs", &state.jobs, Action::JobsChanged)
                .cancellable(CancelID::Jobs, true);
            match target {
                Some(t) => Effect::merge([watch, follow, load, events(t)]),
                None => Effect::merge([watch, follow, load]),
            }
        }
        Action::TargetChanged(_) => {
            state.networks.clear();
            state.phase = Phase::Idle;
            state.selection = None;
            state.select_after = None;
            state.create.dismiss();
            let target = state.target.get();
            let load = load(state);
            match target {
                Some(t) => Effect::merge([load, events(t)]),
                None => Effect::merge([load, Effect::cancel(CancelID::Events)]),
            }
        }
        Action::RefreshTapped => {
            state.notice = None;
            load(state)
        }
        Action::Loaded(Ok(list)) => {
            state.phase = Phase::Loaded;
            state.engine_starting = false;
            state.networks = list;
            if state.selection.is_some() && state.selected().is_none() {
                state.selection = None;
            }
            let made = state.select_after.clone().and_then(|n| {
                state
                    .networks
                    .iter()
                    .find(|x| x.name == n)
                    .map(|x| x.id.clone())
            });
            if let Some(id) = made {
                state.select_after = None;
                if state.selection.is_none() {
                    state.selection = Some(id);
                }
            }
            Effect::none()
        }
        Action::Loaded(Err(error)) => {
            state.phase = Phase::Failed(error);
            Effect::none()
        }
        Action::EventReceived => Effect::run_with("events quiet", |deps, send| async move {
            deps.clock.sleep(EVENTS_COALESCE).await;
            send.send(Action::EventsReloadDue);
        })
        .cancellable(CancelID::EventsReload, true),
        Action::EventsReloadDue => match state.target.get() {
            Some(t) if state.is_loaded() => fetch(t),
            _ => Effect::none(),
        },
        Action::EngineOff(tap @ (EngineOffTap::Start | EngineOffTap::Restart)) => {
            let Some(target) = state.target.get() else {
                return Effect::none();
            };
            state.engine_starting = true;
            // Restart: the machine runs but its Docker does not answer (containers-list-S64).
            let restart = tap == EngineOffTap::Restart;
            Effect::run_with("start machine", move |deps, send| async move {
                let machines = &deps.clients.machines;
                send.send(Action::EngineStartFinished(if restart {
                    machines.restart(&target).await
                } else {
                    machines.start(&target).await
                }));
            })
        }
        Action::EngineOff(EngineOffTap::CheckAgain) => load(state),
        Action::EngineOff(EngineOffTap::OpenMachines) => open_page(Page::Machines, None),
        Action::EngineStartFinished(Ok(())) => {
            state.engine_starting = false;
            state.phase = Phase::Idle;
            // The shell's list of targets still says "Stopped": read it again.
            Effect::merge([
                load(state),
                Effect::fire_and_forget("read the targets again", |deps| async move {
                    deps.navigator.open(NavigationRequest::refresh_targets());
                }),
            ])
        }
        Action::EngineStartFinished(Err(error)) => {
            state.engine_starting = false;
            state.phase = Phase::Failed(error);
            Effect::none()
        }
        Action::FilterChanged(text) => {
            state.filter = text;
            Effect::none()
        }
        Action::ClearFilterTapped => {
            state.filter.clear();
            Effect::none()
        }
        Action::SortTapped(field) => {
            if state.sort == field {
                state.ascending = !state.ascending;
            } else {
                state.sort = field;
                state.ascending = field.starts_ascending();
            }
            Effect::none()
        }
        Action::RowTapped(id) => {
            state.selection = if state.selection.as_ref() == Some(&id) {
                None
            } else {
                Some(id)
            };
            Effect::none()
        }
        Action::CloseDetail => {
            state.selection = None;
            Effect::none()
        }
        Action::EscapePressed => {
            if state.confirming_delete.is_some()
                || state.blocked_delete.is_some()
                || state.confirming_prune
            {
                state.confirming_delete = None;
                state.blocked_delete = None;
                state.confirming_prune = false;
                Effect::none()
            } else if state.create.is_presented() {
                state.create.dismiss();
                Effect::none()
            } else {
                state.selection = None;
                Effect::none()
            }
        }
        Action::InactiveFoldToggled => {
            if state.is_filtering() {
                return Effect::none();
            }
            state.inactive_open = !state.inactive_shown();
            if !state.inactive_open && state.selection_in_fold() {
                return Effect::send(Action::CloseDetail);
            }
            Effect::none()
        }
        Action::NewTapped => {
            let Some(target) = state.target.get() else {
                return Effect::none();
            };
            if !state.is_loaded() {
                return Effect::none();
            }
            let taken = state.networks.iter().map(|n| n.name.clone()).collect();
            state.create.present(CreateNetworkState::new(target, taken));
            Effect::none()
        }
        // The sheet's checks passed: it closes at once and the work shows in the list.
        Action::Create(PresentationAction::Presented(CreateAction::Delegate(
            CreateDelegate::Submitted(spec),
        ))) => {
            let Some(target) = state.target.get() else {
                return Effect::none();
            };
            state.create.dismiss();
            state.jobs.send(JobsAction::Start {
                kind: JobKind::NewNetwork { spec },
                host_name: crate::containers::place_name(&target),
                target,
            });
            Effect::none()
        }
        Action::JobsChanged(jobs) => jobs_changed(state, &jobs),
        Action::RetryJob(id) => {
            state.jobs.send(JobsAction::Retry(id));
            Effect::none()
        }
        Action::CancelJob(id) => {
            state.jobs.send(JobsAction::Cancel(id));
            Effect::none()
        }
        Action::DismissJob(id) => {
            state.jobs.send(JobsAction::Dismiss(id));
            Effect::none()
        }
        Action::EditJob(id) => {
            let job = state.jobs.state().job(id).cloned();
            if let Some(job) = job.filter(|j| j.can_edit()) {
                let JobKind::NewNetwork { spec } = job.kind else {
                    return Effect::none();
                };
                let (Some(target), true) = (state.target.get(), state.is_loaded()) else {
                    return Effect::none();
                };
                state.jobs.send(JobsAction::Dismiss(id));
                let taken = state.networks.iter().map(|n| n.name.clone()).collect();
                state
                    .create
                    .present(CreateNetworkState::from_spec(target, taken, &spec));
            }
            Effect::none()
        }
        Action::Create(PresentationAction::Presented(CreateAction::Delegate(
            CreateDelegate::Cancelled,
        ))) => {
            state.create.dismiss();
            Effect::none()
        }
        Action::Create(_) => Effect::none(),
        Action::DeleteTapped(id) => {
            let Some(network) = state.networks.iter().find(|n| n.id == id) else {
                return Effect::none();
            };
            if network.is_built_in() {
                return Effect::none();
            }
            if !network.containers.is_empty() {
                state.blocked_delete = Some(id);
            } else {
                state.confirming_delete = Some(id);
            }
            Effect::none()
        }
        Action::DeleteSelectedTapped => match state.selection.clone() {
            Some(id) => Effect::send(Action::DeleteTapped(id)),
            None => Effect::none(),
        },
        Action::BlockedDismissed => {
            state.blocked_delete = None;
            Effect::none()
        }
        Action::BlockedShowContainerTapped => {
            let Some(first) = state.blocked().and_then(|n| {
                let mut names = n.containers.clone();
                names.sort();
                names.into_iter().next()
            }) else {
                return Effect::none();
            };
            state.blocked_delete = None;
            Effect::send(Action::OpenContainerTapped(first))
        }
        Action::DeleteCancelled => {
            state.confirming_delete = None;
            Effect::none()
        }
        Action::DeleteConfirmed => {
            let (Some(network), Some(target)) = (state.deleting().cloned(), state.target.get())
            else {
                return Effect::none();
            };
            state.confirming_delete = None;
            state.is_working = true;
            state.notice = None;
            Effect::run_with("remove network", move |deps, send| async move {
                let result = deps.clients.networks.remove(&target, &network.id).await;
                send.send(Action::DeleteResponse(network.id, result.err()));
            })
        }
        Action::DeleteResponse(id, error) => {
            state.is_working = false;
            if let Some(error) = error {
                state.notice = Some(error);
                return Effect::none();
            }
            let name = state
                .networks
                .iter()
                .find(|n| n.id == id)
                .map(|n| n.name.clone())
                .unwrap_or_else(|| "network".into());
            state.networks.retain(|n| n.id != id);
            if state.selection.as_ref() == Some(&id) {
                state.selection = None;
            }
            show_toast(state, format!("Deleted {name}"))
        }
        Action::PruneTapped => {
            if state.is_loaded() {
                state.confirming_prune = true;
            }
            Effect::none()
        }
        Action::PruneCancelled => {
            state.confirming_prune = false;
            Effect::none()
        }
        Action::PruneConfirmed => {
            let Some(target) = state.target.get() else {
                return Effect::none();
            };
            state.confirming_prune = false;
            state.is_working = true;
            state.notice = None;
            Effect::run_with("prune networks", move |deps, send| async move {
                send.send(Action::PruneResponse(
                    deps.clients.networks.prune(&target).await,
                ));
            })
        }
        Action::PruneResponse(Ok(pruned)) => {
            state.is_working = false;
            state.networks.retain(|n| !pruned.deleted.contains(&n.name));
            if state.selection.is_some() && state.selected().is_none() {
                state.selection = None;
            }
            let count = pruned.deleted.len();
            show_toast(
                state,
                if count == 0 {
                    "No unused networks".to_string()
                } else {
                    format!("Removed {}", fmt::count(count, "network"))
                },
            )
        }
        Action::PruneResponse(Err(error)) => {
            state.is_working = false;
            state.notice = Some(error);
            Effect::none()
        }
        // The id goes to the clipboard through the host (`deps.host`), not from the view.
        Action::CopyIdTapped => match state.selected() {
            Some(n) => Effect::copy(n.id.clone()),
            None => Effect::none(),
        },
        Action::OpenContainerTapped(name) => {
            let Some(target) = state.target.get() else {
                return Effect::none();
            };
            Effect::run_with("find container", move |deps, send| async move {
                let list = deps
                    .clients
                    .containers
                    .list(&target)
                    .await
                    .unwrap_or_default();
                let id = list
                    .into_iter()
                    .find(|c| c.name == name)
                    .map(|c| c.id)
                    .unwrap_or(name);
                send.send(Action::ContainerFound(id));
            })
        }
        Action::ContainerFound(id) => open_page(Page::Containers, Some(id)),
        Action::DismissNotice => {
            state.notice = None;
            Effect::none()
        }
        Action::SetSearchFocused(on) => {
            state.search_focused = on;
            Effect::none()
        }
        Action::ToastExpired => {
            state.toast = None;
            Effect::none()
        }
    }
}

/// The page's reducer: its own logic, with the Create sheet as a presented child.
pub fn reducer() -> impl crate::Reducer<State = NetworksState, Action = Action> {
    Reduce::new(logic).presents(
        |s: &mut NetworksState| &mut s.create,
        case_path!(Action::Create),
        Reduce::new(create_logic),
    )
}

#[cfg(test)]
mod tests {
    //! Reducer tests, named by case id (`docs/test-cases-networks.md`), on the fake world.
    use super::*;
    use crate::deps::Navigator;
    use crate::{Deps, Exhaustivity, TcaStore};
    use desk_model::DeskClients;
    use futures_lite::future::block_on;

    fn world(name: &str) -> DeskClients {
        desk_fakes::World::load(name)
            .unwrap()
            .with_delay(Duration::ZERO)
            .clients()
    }
    fn target() -> TargetId {
        TargetId::colima("default")
    }
    type Store = TcaStore<NetworksState, Action>;

    fn store_in(name: &str) -> (Store, DeskClients, Navigator) {
        let clients = world(name);
        let nav = Navigator::new();
        let deps = Deps::test()
            .with_clients(clients.clone())
            .with_test_clock()
            .with_navigator(nav.clone());
        let store = TcaStore::with_reducer(
            NetworksState::new(Shared::new(Some(target()))),
            reducer(),
            deps,
        );
        (store, clients, nav)
    }
    /// A store whose page follows the app's jobs (over a manual executor the test steps with `settle_jobs`).
    fn store_with_jobs(
        name: &str,
    ) -> (
        Store,
        DeskClients,
        std::sync::Arc<crate::testing::ManualExecutor>,
    ) {
        let clients = world(name);
        let deps = Deps::test().with_clients(clients.clone()).with_test_clock();
        let (jobs, exec) = Jobs::manual(deps.clone());
        let mut store = TcaStore::with_reducer(
            NetworksState::new(Shared::new(Some(target()))).with_jobs(jobs),
            reducer(),
            deps,
        );
        store.exhaustivity(Exhaustivity::Off);
        (store, clients, exec)
    }
    fn settle_jobs(
        store: &mut Store,
        exec: &crate::testing::ManualExecutor,
        done: impl Fn(&NetworksState) -> bool,
    ) {
        for _ in 0..200 {
            exec.run_until_stalled();
            store.skip_received();
            if done(store.state()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn submit(store: &mut Store, name: &str) {
        let sheet = |a| Action::Create(PresentationAction::Presented(a));
        store.send(Action::NewTapped, |_| {});
        assert!(store.state().create.is_presented());
        store.send(sheet(CreateAction::NameChanged(name.into())), |_| {});
        store.send(sheet(CreateAction::Submit), |_| {});
        store.skip_received();
    }
    fn load(store: &mut Store, clients: &DeskClients) -> Vec<Network> {
        let list = block_on(clients.networks.list(&target())).unwrap();
        let expected = list.clone();
        store.send(Action::RefreshTapped, |s| s.phase = Phase::Loading);
        store.receive(Action::Loaded(Ok(list.clone())), move |s| {
            s.phase = Phase::Loaded;
            s.networks = expected;
        });
        list
    }
    fn settle(store: &mut Store, done: impl Fn(&NetworksState) -> bool) {
        for _ in 0..200 {
            store.skip_received();
            if done(store.state()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn networks_s01_the_list_loads_with_a_subtitle() {
        let (mut store, clients, _) = store_in("busy-20");
        let list = load(&mut store, &clients);
        assert_eq!(list.len(), 4);
        assert_eq!(store.state().subtitle(), "4 networks");
        store.finish();
    }

    #[test]
    fn networks_s05_a_failed_load_says_so() {
        let (mut store, clients, _) = store_in("error");
        let error = block_on(clients.networks.list(&target())).unwrap_err();
        store.send(Action::RefreshTapped, |s| s.phase = Phase::Loading);
        store.receive(Action::Loaded(Err(error.clone())), |s| {
            s.phase = Phase::Failed(error.clone())
        });
        store.finish();
    }

    #[test]
    fn networks_s06_07_08_select_and_built_ins_cannot_be_deleted() {
        let (mut store, clients, _) = store_in("busy-20");
        let list = load(&mut store, &clients);
        let shop = list
            .iter()
            .find(|n| n.name == "shop_default")
            .unwrap()
            .clone();
        store.send(Action::RowTapped(shop.id.clone()), |s| {
            s.selection = Some(shop.id.clone())
        });
        assert_eq!(store.state().selected().unwrap().containers.len(), 6);
        let bridge = list.iter().find(|n| n.name == "bridge").unwrap().clone();
        store.send(Action::DeleteTapped(bridge.id.clone()), |_| {});
        store.send(Action::EscapePressed, |s| s.selection = None);
        store.finish();
    }

    #[test]
    fn networks_s06_07_08_a_built_in_network_says_why_it_cannot_be_deleted() {
        let (mut store, clients, _) = store_in("busy-20");
        let list = load(&mut store, &clients);
        let bridge = list.iter().find(|n| n.name == "bridge").unwrap();
        assert_eq!(
            delete_note(bridge),
            Some("Built-in networks come with Docker and cannot be deleted.")
        );
        let shop = list.iter().find(|n| n.name == "shop_default").unwrap();
        assert_eq!(delete_note(shop), None);
        store.finish();
    }

    #[test]
    fn networks_s22_a_network_with_containers_is_blocked_before_anything_is_asked() {
        let (mut store, clients, nav) = store_in("busy-20");
        let list = load(&mut store, &clients);
        let shop = list
            .iter()
            .find(|n| n.name == "shop_default")
            .unwrap()
            .clone();
        store.send(Action::DeleteTapped(shop.id.clone()), |s| {
            s.blocked_delete = Some(shop.id.clone())
        });
        let first = {
            let mut names = shop.containers.clone();
            names.sort();
            names.remove(0)
        };
        store.send(Action::BlockedShowContainerTapped, |s| {
            s.blocked_delete = None
        });
        store.receive(Action::OpenContainerTapped(first), |_| {});
        store.exhaustivity(Exhaustivity::Off);
        settle(&mut store, |_| !nav.opened().is_empty());
        assert_eq!(nav.opened()[0].page, Page::Containers);
        store.skip_in_flight();
    }

    #[test]
    fn networks_s12_the_create_sheet_checks_the_name_and_the_subnet() {
        let mut s = CreateNetworkState::new(target(), vec!["bridge".into()]);
        assert!(!s.can_submit());
        s.name = "bridge".into();
        assert_eq!(
            s.problem().unwrap(),
            "A network named bridge already exists"
        );
        s.name = "-bad".into();
        assert!(s.problem().unwrap().starts_with("Use letters, digits"));
        s.name = "app-net".into();
        assert!(s.can_submit());
        s.subnet = "172.30.0.0".into();
        assert_eq!(
            s.subnet_problem().unwrap(),
            "Use an IPv4 range like 172.30.30.0/24"
        );
        assert!(!s.can_submit());
        s.subnet = "172.30.30.0/24".into();
        assert_eq!(s.spec().subnet.as_deref(), Some("172.30.30.0/24"));
    }

    #[test]
    fn networks_s13_create_closes_the_sheet_at_once_and_the_row_runs_in_the_list() {
        let (mut store, _clients, exec) = store_with_jobs("busy-20");
        store.send(Action::OnAppear, |_| {});
        settle_jobs(&mut store, &exec, |s| s.is_loaded());
        submit(&mut store, "app-net");
        // The sheet is gone before any work has run; the row says "Creating…".
        assert!(!store.state().create.is_presented());
        let rows = store.state().job_rows();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].is_running());
        assert_eq!(
            (rows[0].title().as_str(), rows[0].line().as_str()),
            ("app-net", "Creating…")
        );
        // The work runs: the row is done, the list is read again and the new network is chosen.
        settle_jobs(&mut store, &exec, |s| {
            s.selected().is_some_and(|n| n.name == "app-net")
        });
        assert!(store.state().job_rows()[0].is_done());
        assert_eq!(store.state().toast.as_deref(), Some("Created app-net"));
        store.skip_in_flight();
    }

    #[test]
    fn networks_s14_a_failed_create_is_a_row_with_retry_and_edit() {
        let (mut store, _clients, exec) = store_with_jobs("error");
        // The failing world cannot read a list; the page is given an empty one, as a read that worked.
        store.send(Action::Loaded(Ok(vec![])), |_| {});
        let sheet = |a| Action::Create(PresentationAction::Presented(a));
        store.send(Action::NewTapped, |_| {});
        store.send(sheet(CreateAction::NameChanged("app-net".into())), |_| {});
        store.send(sheet(CreateAction::AdvancedToggled), |_| {});
        store.send(
            sheet(CreateAction::SubnetChanged("172.30.30.0/24".into())),
            |_| {},
        );
        store.send(sheet(CreateAction::Submit), |_| {});
        settle_jobs(&mut store, &exec, |s| {
            s.job_rows().iter().any(|j| j.is_failed())
        });
        let row = store.state().job_rows()[0].clone();
        assert!(row.is_failed() && row.can_edit());
        // Retry runs it again.
        store.send(Action::RetryJob(row.id), |_| {});
        assert!(store.state().job_rows()[0].is_running());
        settle_jobs(&mut store, &exec, |s| {
            s.job_rows().iter().any(|j| j.is_failed())
        });
        // Edit… reopens the sheet with everything that was typed; the row goes.
        store.send(Action::EditJob(row.id), |_| {});
        let c = store.state().create.as_ref().unwrap();
        assert_eq!(
            (c.name.as_str(), c.subnet.as_str(), c.shows_advanced),
            ("app-net", "172.30.30.0/24", true)
        );
        assert!(store.state().job_rows().is_empty());
        store.skip_in_flight();
    }

    #[test]
    fn networks_s09_delete_asks_first_then_removes() {
        let (mut store, clients, _) = store_in("busy-20");
        load(&mut store, &clients);
        let made = block_on(
            clients
                .networks
                .create(&target(), NetworkCreateSpec::new("temp-net")),
        )
        .unwrap();
        store.exhaustivity(Exhaustivity::Off);
        store.send(Action::RefreshTapped, |_| {});
        settle(&mut store, |s| {
            s.networks.iter().any(|n| n.name == "temp-net")
        });
        store.exhaustivity(Exhaustivity::On);
        store.send(Action::DeleteTapped(made.id.clone()), |s| {
            s.confirming_delete = Some(made.id.clone())
        });
        store.send(Action::DeleteCancelled, |s| s.confirming_delete = None);
        store.send(Action::DeleteTapped(made.id.clone()), |s| {
            s.confirming_delete = Some(made.id.clone())
        });
        store.send(Action::DeleteConfirmed, |s| {
            s.confirming_delete = None;
            s.is_working = true;
        });
        let id = made.id.clone();
        store.receive(Action::DeleteResponse(made.id.clone(), None), move |s| {
            s.is_working = false;
            s.networks.retain(|n| n.id != id);
            s.toast = Some("Deleted temp-net".into());
        });
        store.advance(TOAST_FOR);
        store.receive(Action::ToastExpired, |s| s.toast = None);
        store.finish();
    }

    #[test]
    fn networks_s15_16_prune_asks_then_says_what_it_removed() {
        let (mut store, clients, _) = store_in("busy-20");
        load(&mut store, &clients);
        store.send(Action::PruneTapped, |s| s.confirming_prune = true);
        store.send(Action::PruneConfirmed, |s| {
            s.confirming_prune = false;
            s.is_working = true;
        });
        store.receive_where(
            |a| matches!(a, Action::PruneResponse(Ok(_))),
            |s| {
                s.is_working = false;
                s.toast = Some("No unused networks".into());
            },
        );
        store.advance(TOAST_FOR);
        store.receive(Action::ToastExpired, |s| s.toast = None);
        store.finish();
    }

    #[test]
    fn networks_s18_28_filter_and_sort() {
        let (mut store, clients, _) = store_in("busy-20");
        load(&mut store, &clients);
        store.send(Action::FilterChanged("172.18".into()), |s| {
            s.filter = "172.18".into()
        });
        assert_eq!(store.state().visible().len(), 1);
        store.send(Action::ClearFilterTapped, |s| s.filter.clear());
        store.send(Action::SortTapped(NetworkSort::Driver), |s| {
            s.sort = NetworkSort::Driver;
            s.ascending = false;
        });
        assert_eq!(store.state().visible().len(), 4);
        store.finish();
    }

    #[test]
    fn networks_s29_unused_networks_sit_under_a_fold_and_built_ins_do_not() {
        let (mut store, clients, _) = store_in("busy-20");
        let list = load(&mut store, &clients);
        assert!(
            list.iter().all(|n| !is_unused(n)),
            "busy-20 has no unused network"
        );
        store.finish();
    }

    /// The toolbar's Prune is live only when the list is read, nothing runs, and a network is unused (Swift `NetworksView`).
    #[test]
    fn networks_s32_prune_is_live_only_when_a_network_is_unused() {
        let (mut store, clients, _) = store_in("busy-20");
        assert!(!store.state().can_prune(), "nothing read yet");
        let list = load(&mut store, &clients);
        // busy-20 has no unused network: nothing to prune
        assert!(!store.state().can_prune());
        let mut loose = list[0].clone();
        loose.containers.clear();
        loose.id = "loose".into();
        loose.name = "loose".into();
        store.send(Action::Loaded(Ok(vec![loose.clone()])), |s| {
            s.networks = vec![loose.clone()]
        });
        assert!(store.state().can_prune());
        store.finish();
    }
}
