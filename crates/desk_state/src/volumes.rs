// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Volumes page's state, actions and reducer: the Rust twin of `Sources/FeatureVolumes` (`VolumesFeature`, `NewVolumeFeature`).
//! The New Volume sheet is presented child state; the target is `Shared`; jumps go through `deps.navigator`; the Docker event stream
//! and the archive import are cancellable. Sizes and dates use [`crate::images::fmt`].

use crate::app::Page;
use crate::deps::NavigationRequest;
use crate::images::{files_reduce, fmt, EngineOffTap, FilesAction, FilesState, TOAST_FOR};
use crate::jobs::{
    finished_ids, Job, JobId, JobKind, JobPage, JobPhase, Jobs, JobsAction, JobsState,
};
use crate::{case_path, Effect, PresentationAction, Presents, Reduce, ReducerExt, Shared};
use desk_model::{volume_name_problem, DeskError, PruneResult, TargetId, Volume};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

const EVENTS_COALESCE: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VolumeSort {
    Name,
    Size,
    Created,
}

impl VolumeSort {
    pub const ALL: [VolumeSort; 3] = [VolumeSort::Name, VolumeSort::Size, VolumeSort::Created];
    pub fn title(self) -> &'static str {
        match self {
            VolumeSort::Name => "Name",
            VolumeSort::Size => "Size",
            VolumeSort::Created => "Created",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            VolumeSort::Name => "name",
            VolumeSort::Size => "size",
            VolumeSort::Created => "created",
        }
    }
    pub fn starts_ascending(self) -> bool {
        self == VolumeSort::Name
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Idle,
    Loading,
    Loaded,
    Failed(DeskError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailTab {
    Info,
    Files,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    ConfirmDelete(String),
    Blocked { name: String, users: Vec<String> },
    ConfirmPrune { count: usize, bytes: i64 },
}

// ---- the New Volume sheet -------------------------------------------------------------------------------------------------------

/// The New Volume sheet. It checks the name while typing (empty is allowed: Docker picks one; too short, a bad character or a name
/// in use are said under the field). Create, and Import from File… once a file is chosen, close the sheet at once: the work runs as a
/// row in the list (`desk_state::jobs`), with its progress and a Cancel.
#[derive(Clone, Debug, PartialEq)]
pub struct NewVolumeState {
    pub target: TargetId,
    pub name: String,
    /// Names that exist already (a new volume may not reuse one).
    pub existing: Vec<String>,
    /// "Import from File…" asked for an archive path; the field shows.
    pub choosing_file: bool,
    pub file_path: String,
}

impl NewVolumeState {
    pub fn new(target: TargetId, existing: Vec<String>) -> Self {
        Self {
            target,
            name: String::new(),
            existing,
            choosing_file: false,
            file_path: String::new(),
        }
    }
    /// The sheet again with a name typed before (a failed row's Edit…).
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }
    pub fn problem(&self) -> Option<String> {
        volume_name_problem(&self.name, &self.existing)
    }
    pub fn can_create(&self) -> bool {
        self.name.is_empty() || volume_name_problem(&self.name, &self.existing).is_none()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum NewVolumeDelegate {
    /// The checks passed: the page closes the sheet and runs this in the list (an import when a file is given).
    Submitted {
        name: String,
        import: Option<PathBuf>,
    },
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NewVolumeAction {
    NameChanged(String),
    CreateTapped,
    CancelTapped,
    ImportTapped,
    FilePathChanged(String),
    ImportFileChosen(Option<PathBuf>),
    Delegate(NewVolumeDelegate),
}

fn new_volume_logic(
    state: &mut NewVolumeState,
    action: NewVolumeAction,
) -> Effect<NewVolumeAction> {
    match action {
        NewVolumeAction::NameChanged(name) => {
            state.name = name;
            Effect::none()
        }
        NewVolumeAction::CreateTapped => {
            if !state.can_create() {
                return Effect::none();
            }
            Effect::send(NewVolumeAction::Delegate(NewVolumeDelegate::Submitted {
                name: state.name.clone(),
                import: None,
            }))
        }
        NewVolumeAction::CancelTapped => {
            Effect::send(NewVolumeAction::Delegate(NewVolumeDelegate::Cancelled))
        }
        NewVolumeAction::ImportTapped => {
            if !state.can_create() {
                return Effect::none();
            }
            state.choosing_file = true;
            Effect::none()
        }
        NewVolumeAction::FilePathChanged(text) => {
            state.file_path = text;
            Effect::none()
        }
        NewVolumeAction::ImportFileChosen(file) => {
            let Some(file) = file else {
                state.choosing_file = false;
                return Effect::none();
            };
            if !state.can_create() {
                return Effect::none();
            }
            state.choosing_file = false;
            Effect::send(NewVolumeAction::Delegate(NewVolumeDelegate::Submitted {
                name: state.name.clone(),
                import: Some(file),
            }))
        }
        NewVolumeAction::Delegate(_) => Effect::none(),
    }
}

// ---- the page -------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct VolumesState {
    pub target: Shared<Option<TargetId>>,
    pub status: Status,
    pub volumes: Vec<Volume>,
    /// The selected volume's name.
    pub selection: Option<String>,
    pub query: String,
    pub sort: VolumeSort,
    pub ascending: bool,
    pub detail_tab: DetailTab,
    pub files: Option<FilesState>,
    pub helper: Option<String>,
    pub create: Presents<NewVolumeState>,
    /// The app's background jobs: what New Volume's buttons start runs there, not in the sheet (`docs/spec-volumes.md`).
    pub jobs: Jobs,
    /// The finished jobs this page has reacted to already (a reload, a toast).
    pub jobs_seen: BTreeSet<JobId>,
    /// A volume a finished job made: chosen when the list that has it arrives (when nothing else was chosen meanwhile).
    pub select_after: Option<String>,
    pub dialog: Option<Dialog>,
    pub toast: Option<String>,
    pub search_focused: bool,
    pub inactive_open: bool,
    pub engine_starting: bool,
}

impl VolumesState {
    pub fn new(target: Shared<Option<TargetId>>) -> Self {
        Self {
            target,
            status: Status::Idle,
            volumes: vec![],
            selection: None,
            query: String::new(),
            sort: VolumeSort::Name,
            ascending: true,
            detail_tab: DetailTab::Info,
            files: None,
            helper: None,
            create: Presents::none(),
            jobs: Jobs::default(),
            jobs_seen: BTreeSet::new(),
            select_after: None,
            dialog: None,
            toast: None,
            search_focused: false,
            inactive_open: false,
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
            .rows(JobPage::Volumes)
            .into_iter()
            .filter(|j| Some(&j.target) == target.as_ref())
            .collect()
    }

    pub fn is_filtering(&self) -> bool {
        !self.query.trim().is_empty()
    }

    /// Rows after the search and the sort.
    pub fn visible(&self) -> Vec<Volume> {
        let q = self.query.trim().to_lowercase();
        let mut rows: Vec<Volume> = self
            .volumes
            .iter()
            .filter(|v| q.is_empty() || v.name.to_lowercase().contains(&q))
            .cloned()
            .collect();
        rows.sort_by(|a, b| {
            let by_name = a.name.to_lowercase().cmp(&b.name.to_lowercase());
            match self.sort {
                VolumeSort::Name => by_name,
                VolumeSort::Size => a
                    .size_bytes
                    .unwrap_or(-1)
                    .cmp(&b.size_bytes.unwrap_or(-1))
                    .then(by_name),
                VolumeSort::Created => a.created.cmp(&b.created).then(by_name),
            }
        });
        if !self.ascending {
            rows.reverse();
        }
        rows
    }

    pub fn selected(&self) -> Option<&Volume> {
        let name = self.selection.as_ref()?;
        self.volumes.iter().find(|v| &v.name == name)
    }
    pub fn unused(&self) -> Vec<&Volume> {
        self.volumes
            .iter()
            .filter(|v| v.used_by.is_empty())
            .collect()
    }
    pub fn unused_bytes(&self) -> i64 {
        self.unused()
            .iter()
            .map(|v| v.size_bytes.unwrap_or(0))
            .sum()
    }
    pub fn total_bytes(&self) -> i64 {
        self.volumes.iter().map(|v| v.size_bytes.unwrap_or(0)).sum()
    }
    pub fn selection_in_fold(&self) -> bool {
        self.selected().is_some_and(|v| v.used_by.is_empty())
    }
    /// No volume has a user: every one is under "Unused". Folded, the page would show a lone header and nothing else (explore test of
    /// beta.3, E4), so the fold stays open.
    pub fn nothing_in_use(&self) -> bool {
        !self.volumes.is_empty() && self.volumes.iter().all(|v| v.used_by.is_empty())
    }
    pub fn inactive_shown(&self) -> bool {
        self.inactive_open
            || self.is_filtering()
            || self.selection_in_fold()
            || self.nothing_in_use()
    }
    pub fn is_loaded(&self) -> bool {
        self.status == Status::Loaded
    }
    pub fn subtitle(&self) -> String {
        match &self.status {
            Status::Idle | Status::Loading => "Loading".into(),
            Status::Failed(_) => "Unavailable".into(),
            Status::Loaded => {
                if self.volumes.is_empty() {
                    "No volumes".into()
                } else {
                    format!(
                        "{} · {}",
                        fmt::count(self.volumes.len(), "volume"),
                        fmt::disk(self.total_bytes())
                    )
                }
            }
        }
    }
}

/// What a picture of a named state sets directly (`Action::Stage`): the live app never sends it; only the page's `--state` script does.
// A picture's script is a plain function; two stages are the same when they point at the same one (nothing relies on it: the store only
// compares actions in tests, and these are written with a literal).
#[allow(unpredictable_function_pointer_comparisons)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The list shows "Loading".
    Loading,
    /// The list is read (empty, for the `empty` picture).
    Loaded,
    /// Any other state a world cannot make.
    Script(fn(&mut VolumesState)),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Picture only (`castle_render --state ...`); see [`Stage`].
    Stage(Stage),
    OnAppear,
    TargetChanged(Option<TargetId>),
    Loaded(Result<Vec<Volume>, DeskError>),
    RetryTapped,
    EventReceived,
    EventsReloadDue,
    EngineOff(EngineOffTap),
    EngineStartFinished(Result<(), DeskError>),
    QueryChanged(String),
    ClearQueryTapped,
    InactiveFoldToggled,
    SortTapped(VolumeSort),
    RowTapped(String),
    CloseDetailTapped,
    DetailTabSelected(DetailTab),
    HelperOpened {
        volume: String,
        id: String,
    },
    HelperFailed(DeskError),
    Files(FilesAction),
    NewVolumeTapped,
    Create(PresentationAction<NewVolumeAction>),
    /// The app's jobs changed (the page follows them while it is on show): a finished one reloads the list.
    JobsChanged(JobsState),
    /// A failed row's Retry.
    RetryJob(JobId),
    /// A failed row's Edit…: the sheet again, with the name typed.
    EditJob(JobId),
    /// A running row's Cancel.
    CancelJob(JobId),
    /// A failed or finished row's Dismiss.
    DismissJob(JobId),
    DeleteTapped(String),
    ConfirmDeleteTapped,
    Deleted(String),
    DeleteFailed(DeskError),
    PruneTapped,
    ConfirmPruneTapped,
    Pruned(PruneResult),
    PruneFailed(DeskError),
    DialogDismissed,
    CopyMountpointTapped,
    ShowContainerTapped(String),
    ContainerFound(String),
    SetSearchFocused(bool),
    EscapePressed,
    ToastCleared,
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Target,
    Load,
    Toast,
    Events,
    EventsReload,
    Files,
    Jobs,
}

fn show(state: &mut VolumesState, text: impl Into<String>) -> Effect<Action> {
    state.toast = Some(text.into());
    Effect::run_with("toast timeout", |deps, send| async move {
        deps.clock.sleep(TOAST_FOR).await;
        send.send(Action::ToastCleared);
    })
    .cancellable(CancelID::Toast, true)
}

fn fetch(target: TargetId) -> Effect<Action> {
    Effect::run_with("load volumes", move |deps, send| async move {
        send.send(Action::Loaded(deps.clients.volumes.list(&target).await));
    })
    .cancellable(CancelID::Load, true)
}

fn load(state: &mut VolumesState) -> Effect<Action> {
    let Some(target) = state.target.get() else {
        state.volumes.clear();
        state.status = Status::Idle;
        return Effect::cancel(CancelID::Load);
    };
    if !state.is_loaded() {
        state.status = Status::Loading;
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
                Ok(e) if e.kind == "container" || e.kind == "volume" => {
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

fn close_files(state: &mut VolumesState) -> Effect<Action> {
    let files = state.files.take();
    let helper = state.helper.take();
    let mut effects = vec![Effect::cancel(CancelID::Files)];
    if let (Some(id), Some(target)) = (
        helper.or(files.and_then(|f| f.container)),
        state.target.get(),
    ) {
        effects.push(Effect::fire_and_forget(
            "close helper",
            move |deps| async move {
                deps.clients.volumes.close_helper(&target, &id).await;
            },
        ));
    }
    Effect::merge(effects)
}

fn open_page(page: Page, selection: Option<String>) -> Effect<Action> {
    Effect::fire_and_forget("open page", move |deps| async move {
        let mut request = NavigationRequest::page(page);
        request.selection = selection;
        deps.navigator.open(request);
    })
}

fn sorted_by_name(list: &mut [Volume]) {
    list.sort_by_key(|v| v.name.to_lowercase());
}

/// A job changed: when one of this page's has finished since the last time, say so, read the list again and choose the new volume
/// when nothing else is chosen.
fn jobs_changed(state: &mut VolumesState, jobs: &JobsState) -> Effect<Action> {
    let fresh: Vec<_> = finished_ids(jobs, JobPage::Volumes)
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
            fx.push(show(state, what.clone()));
        }
        if let (JobKind::NewVolume { name } | JobKind::ImportVolume { name, .. }, true) =
            (&job.kind, state.selection.is_none())
        {
            if !name.is_empty() {
                state.select_after = Some(name.clone());
            }
        }
    }
    if let (true, Some(t)) = (ours, state.target.get()) {
        fx.push(fetch(t));
    }
    Effect::merge(fx)
}

fn logic(state: &mut VolumesState, action: Action) -> Effect<Action> {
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
            state.selection = None;
            state.select_after = None;
            state.create.dismiss();
            state.dialog = None;
            state.volumes.clear();
            state.status = Status::Idle;
            state.detail_tab = DetailTab::Info;
            let close = close_files(state);
            let target = state.target.get();
            let load = load(state);
            match target {
                Some(t) => Effect::merge([close, load, events(t)]),
                None => Effect::merge([close, load, Effect::cancel(CancelID::Events)]),
            }
        }
        Action::Loaded(Ok(mut list)) => {
            sorted_by_name(&mut list);
            state.volumes = list;
            state.status = Status::Loaded;
            state.engine_starting = false;
            let made = state
                .select_after
                .clone()
                .filter(|n| state.volumes.iter().any(|v| &v.name == n));
            if let Some(name) = made {
                state.select_after = None;
                if state.selection.is_none() {
                    state.selection = Some(name);
                    state.detail_tab = DetailTab::Info;
                }
            }
            if state.selection.is_some() && state.selected().is_none() {
                state.selection = None;
                return close_files(state);
            }
            Effect::none()
        }
        Action::Loaded(Err(error)) => {
            state.status = Status::Failed(error);
            Effect::none()
        }
        Action::RetryTapped => load(state),
        Action::EventReceived => Effect::run_with("events quiet", |deps, send| async move {
            deps.clock.sleep(EVENTS_COALESCE).await;
            send.send(Action::EventsReloadDue);
        })
        .cancellable(CancelID::EventsReload, true),
        Action::Stage(stage) => {
            match stage {
                Stage::Loading => state.status = Status::Loading,
                Stage::Loaded => state.status = Status::Loaded,
                Stage::Script(script) => script(state),
            }
            Effect::none()
        }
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
            state.status = Status::Idle;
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
            state.status = Status::Failed(error);
            Effect::none()
        }
        Action::QueryChanged(text) => {
            state.query = text;
            Effect::none()
        }
        Action::ClearQueryTapped => {
            state.query.clear();
            Effect::none()
        }
        Action::InactiveFoldToggled => {
            if state.is_filtering() {
                return Effect::none();
            }
            state.inactive_open = !state.inactive_shown();
            if !state.inactive_open && !state.nothing_in_use() && state.selection_in_fold() {
                return Effect::send(Action::CloseDetailTapped);
            }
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
            if state.selection.as_ref() == Some(&id) {
                return Effect::none();
            }
            state.selection = Some(id);
            state.detail_tab = DetailTab::Info;
            close_files(state)
        }
        Action::CloseDetailTapped => {
            state.selection = None;
            state.detail_tab = DetailTab::Info;
            close_files(state)
        }
        Action::EscapePressed => {
            if state.dialog.is_some() {
                state.dialog = None;
                Effect::none()
            } else if state.create.is_presented() {
                state.create.dismiss();
                Effect::none()
            } else {
                Effect::send(Action::CloseDetailTapped)
            }
        }
        Action::DetailTabSelected(tab) => {
            state.detail_tab = tab;
            let (Some(volume), Some(target)) = (state.selection.clone(), state.target.get()) else {
                return close_files(state);
            };
            if tab != DetailTab::Files {
                return close_files(state);
            }
            if state.files.is_some() {
                return Effect::none();
            }
            state.files = Some(FilesState {
                path: "/volume".into(),
                loading: true,
                ..Default::default()
            });
            Effect::run_with("open helper", move |deps, send| async move {
                match deps.clients.volumes.open_helper(&target, &volume).await {
                    Ok(id) => send.send(Action::HelperOpened { volume, id }),
                    Err(e) => send.send(Action::HelperFailed(e)),
                }
            })
        }
        Action::HelperOpened { volume, id } => {
            let Some(target) = state.target.get() else {
                return Effect::none();
            };
            if state.detail_tab != DetailTab::Files
                || state.selection.as_ref() != Some(&volume)
                || state.helper.is_some()
            {
                return Effect::fire_and_forget("close late helper", move |deps| async move {
                    deps.clients.volumes.close_helper(&target, &id).await;
                });
            }
            state.helper = Some(id.clone());
            Effect::send(Action::Files(FilesAction::ContainerReady(Ok(id))))
        }
        Action::HelperFailed(error) => {
            state.detail_tab = DetailTab::Info;
            state.files = None;
            show(state, format!("Cannot open the files: {}", error.message))
        }
        Action::Files(action) => {
            let target = state.target.get();
            match state.files.as_mut() {
                Some(files) => files_reduce(files, action, target)
                    .map(Action::Files)
                    .cancellable(CancelID::Files, false),
                None => Effect::none(),
            }
        }
        Action::NewVolumeTapped => {
            let Some(target) = state.target.get() else {
                return Effect::none();
            };
            if !state.is_loaded() {
                return Effect::none();
            }
            let existing = state.volumes.iter().map(|v| v.name.clone()).collect();
            state.create.present(NewVolumeState::new(target, existing));
            Effect::none()
        }
        // The sheet's checks passed: it closes at once and the work shows in the list.
        Action::Create(PresentationAction::Presented(NewVolumeAction::Delegate(
            NewVolumeDelegate::Submitted { name, import },
        ))) => {
            let Some(target) = state.target.get() else {
                return Effect::none();
            };
            state.create.dismiss();
            let kind = match import {
                Some(file) => JobKind::ImportVolume { name, file },
                None => JobKind::NewVolume { name },
            };
            state.jobs.send(JobsAction::Start {
                kind,
                host_name: crate::containers::place_name(&target),
                target,
            });
            Effect::none()
        }
        Action::Create(PresentationAction::Presented(NewVolumeAction::Delegate(
            NewVolumeDelegate::Cancelled,
        ))) => {
            state.create.dismiss();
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
                let name = match job.kind {
                    JobKind::NewVolume { name } | JobKind::ImportVolume { name, .. } => name,
                    _ => return Effect::none(),
                };
                let (Some(target), true) = (state.target.get(), state.is_loaded()) else {
                    return Effect::none();
                };
                state.jobs.send(JobsAction::Dismiss(id));
                let existing = state.volumes.iter().map(|v| v.name.clone()).collect();
                state
                    .create
                    .present(NewVolumeState::new(target, existing).with_name(name));
            }
            Effect::none()
        }
        Action::Create(_) => Effect::none(),
        Action::DeleteTapped(name) => {
            let Some(volume) = state.volumes.iter().find(|v| v.name == name) else {
                return Effect::none();
            };
            state.dialog = Some(if volume.used_by.is_empty() {
                Dialog::ConfirmDelete(volume.name.clone())
            } else {
                Dialog::Blocked {
                    name: volume.name.clone(),
                    users: volume.used_by.clone(),
                }
            });
            Effect::none()
        }
        Action::ConfirmDeleteTapped => {
            let (Some(Dialog::ConfirmDelete(name)), Some(target)) =
                (state.dialog.clone(), state.target.get())
            else {
                return Effect::none();
            };
            state.dialog = None;
            Effect::run_with("remove volume", move |deps, send| async move {
                match deps.clients.volumes.remove(&target, &name, false).await {
                    Ok(()) => send.send(Action::Deleted(name)),
                    Err(e) => send.send(Action::DeleteFailed(e)),
                }
            })
        }
        Action::Deleted(name) => {
            state.volumes.retain(|v| v.name != name);
            let mut effects = vec![];
            if state.selection.as_ref() == Some(&name) {
                state.selection = None;
                effects.push(close_files(state));
            }
            effects.push(show(state, format!("Deleted {name}")));
            Effect::merge(effects)
        }
        Action::DeleteFailed(error) => show(state, error.message),
        Action::PruneTapped => {
            let unused = state.unused();
            if unused.is_empty() {
                return Effect::none();
            }
            state.dialog = Some(Dialog::ConfirmPrune {
                count: unused.len(),
                bytes: state.unused_bytes(),
            });
            Effect::none()
        }
        Action::ConfirmPruneTapped => {
            let (Some(Dialog::ConfirmPrune { .. }), Some(target)) =
                (state.dialog.clone(), state.target.get())
            else {
                return Effect::none();
            };
            state.dialog = None;
            Effect::run_with("prune volumes", move |deps, send| async move {
                match deps.clients.volumes.prune(&target).await {
                    Ok(r) => send.send(Action::Pruned(r)),
                    Err(e) => send.send(Action::PruneFailed(e)),
                }
            })
        }
        Action::Pruned(result) => {
            state.volumes.retain(|v| !result.deleted.contains(&v.name));
            let mut effects = vec![];
            if state.selection.is_some() && state.selected().is_none() {
                state.selection = None;
                effects.push(close_files(state));
            }
            let count = result.deleted.len();
            let text = if count == 0 {
                "Nothing to remove".to_string()
            } else {
                format!(
                    "Removed {} · freed {}",
                    fmt::count(count, "volume"),
                    fmt::disk(result.reclaimed_bytes)
                )
            };
            effects.push(show(state, text));
            Effect::merge(effects)
        }
        Action::PruneFailed(error) => show(state, error.message),
        Action::DialogDismissed => {
            state.dialog = None;
            Effect::none()
        }
        Action::CopyMountpointTapped => {
            let Some(mountpoint) = state.selected().map(|v| v.mountpoint.clone()) else {
                return Effect::none();
            };
            Effect::merge([Effect::copy(mountpoint), show(state, "Mountpoint copied")])
        }
        Action::ShowContainerTapped(name) => {
            state.dialog = None;
            let Some(target) = state.target.get() else {
                return Effect::none();
            };
            Effect::run_with("find container", move |deps, send| async move {
                // The Containers page selects by id; the volume lists names.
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
        Action::SetSearchFocused(on) => {
            state.search_focused = on;
            Effect::none()
        }
        Action::ToastCleared => {
            state.toast = None;
            Effect::none()
        }
    }
}

/// The page's reducer: its own logic, with the New Volume sheet as a presented child.
pub fn reducer() -> impl crate::Reducer<State = VolumesState, Action = Action> {
    Reduce::new(logic).presents(
        |s: &mut VolumesState| &mut s.create,
        case_path!(Action::Create),
        Reduce::new(new_volume_logic),
    )
}

#[cfg(test)]
mod tests {
    //! Reducer tests, named by case id (`docs/test-cases-volumes.md`), on the fake world.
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
    type Store = TcaStore<VolumesState, Action>;

    fn store_in(name: &str) -> (Store, DeskClients, Navigator) {
        let clients = world(name);
        let nav = Navigator::new();
        let deps = Deps::test()
            .with_clients(clients.clone())
            .with_test_clock()
            .with_date(std::sync::Arc::new(crate::ConstantDate(
                std::time::UNIX_EPOCH + Duration::from_secs(1_796_115_600),
            )))
            .with_navigator(nav.clone())
            .with_host(std::sync::Arc::new(crate::RecordingHost::new()));
        let store = TcaStore::with_reducer(
            VolumesState::new(Shared::new(Some(target()))),
            reducer(),
            deps,
        );
        (store, clients, nav)
    }
    /// A store whose page follows the app's jobs (over a manual executor the test steps with `settle`).
    fn store_with_jobs(
        name: &str,
    ) -> (
        Store,
        DeskClients,
        std::sync::Arc<crate::testing::ManualExecutor>,
    ) {
        let clients = world(name);
        let deps = Deps::test()
            .with_clients(clients.clone())
            .with_test_clock()
            .with_host(std::sync::Arc::new(crate::RecordingHost::new()));
        let (jobs, exec) = Jobs::manual(deps.clone());
        let mut store = TcaStore::with_reducer(
            VolumesState::new(Shared::new(Some(target()))).with_jobs(jobs),
            reducer(),
            deps,
        );
        store.exhaustivity(Exhaustivity::Off);
        (store, clients, exec)
    }
    /// Steps the jobs' executor and the page's until `done` holds.
    fn settle_jobs(
        store: &mut Store,
        exec: &crate::testing::ManualExecutor,
        done: impl Fn(&VolumesState) -> bool,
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
    fn present(store: &mut Store, name: &str) {
        let existing: Vec<String> = store
            .state()
            .volumes
            .iter()
            .map(|v| v.name.clone())
            .collect();
        store.send(Action::NewVolumeTapped, |_| {});
        assert!(store.state().create.is_presented(), "{existing:?}");
        store.send(
            Action::Create(PresentationAction::Presented(NewVolumeAction::NameChanged(
                name.into(),
            ))),
            |_| {},
        );
    }
    fn load(store: &mut Store, clients: &DeskClients) -> Vec<Volume> {
        let raw = block_on(clients.volumes.list(&target())).unwrap();
        let mut sorted = raw.clone();
        sorted_by_name(&mut sorted);
        let expected = sorted.clone();
        store.send(Action::RetryTapped, |s| s.status = Status::Loading);
        store.receive(Action::Loaded(Ok(raw)), move |s| {
            s.status = Status::Loaded;
            s.volumes = expected;
        });
        sorted
    }
    fn settle(store: &mut Store, done: impl Fn(&VolumesState) -> bool) {
        for _ in 0..200 {
            store.skip_received();
            if done(store.state()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn volumes_s01_02_the_list_loads_with_a_subtitle() {
        let (mut store, clients, _) = store_in("busy-20");
        let volumes = load(&mut store, &clients);
        assert_eq!(volumes.len(), 6);
        assert!(store.state().subtitle().starts_with("6 volumes · "));
        store.finish();
    }

    #[test]
    fn volumes_s05_a_failed_load_says_so() {
        let (mut store, clients, _) = store_in("error");
        let error = block_on(clients.volumes.list(&target())).unwrap_err();
        store.send(Action::RetryTapped, |s| s.status = Status::Loading);
        store.receive(Action::Loaded(Err(error.clone())), |s| {
            s.status = Status::Failed(error.clone())
        });
        assert_eq!(store.state().subtitle(), "Unavailable");
        store.finish();
    }

    #[test]
    fn volumes_s03_30_search_and_sort() {
        let (mut store, clients, _) = store_in("busy-20");
        load(&mut store, &clients);
        store.send(Action::QueryChanged("shop".into()), |s| {
            s.query = "shop".into()
        });
        assert_eq!(store.state().visible().len(), 2);
        store.send(Action::ClearQueryTapped, |s| s.query.clear());
        store.send(Action::SortTapped(VolumeSort::Size), |s| {
            s.sort = VolumeSort::Size;
            s.ascending = false;
        });
        assert_eq!(store.state().visible()[0].name, "metrics_prom-data");
        store.finish();
    }

    #[test]
    fn volumes_s09_the_name_is_checked_while_typing() {
        let mut s = NewVolumeState::new(target(), vec!["shop_db-data".into()]);
        assert!(s.can_create(), "an empty name is allowed: Docker picks one");
        s.name = "shop_db-data".into();
        assert!(s.problem().unwrap().contains("already exists"));
        s.name = "a".into();
        assert_eq!(s.problem().unwrap(), "Use at least two characters");
        s.name = "-x".into();
        assert!(!s.can_create());
    }

    #[test]
    fn volumes_s10_create_closes_the_sheet_at_once_and_the_row_runs_in_the_list() {
        let (mut store, clients, exec) = store_with_jobs("busy-20");
        store.send(Action::OnAppear, |_| {});
        settle_jobs(&mut store, &exec, |s| s.is_loaded());
        present(&mut store, "notes-data");
        store.send(
            Action::Create(PresentationAction::Presented(NewVolumeAction::CreateTapped)),
            |_| {},
        );
        store.skip_received();
        // The sheet is gone before any work has run; the row is "Creating…".
        assert!(!store.state().create.is_presented());
        let rows = store.state().job_rows();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].is_running());
        assert_eq!(rows[0].title(), "notes-data");
        assert_eq!(rows[0].line(), "Creating…");
        // The work runs; the row is done, the list is read again and the new volume is chosen.
        settle_jobs(&mut store, &exec, |s| {
            s.selection.as_deref() == Some("notes-data")
        });
        assert!(store.state().job_rows()[0].is_done());
        assert_eq!(store.state().selection.as_deref(), Some("notes-data"));
        assert_eq!(store.state().toast.as_deref(), Some("Created notes-data"));
        assert!(store.state().volumes.iter().any(|v| v.name == "notes-data"));
        let _ = clients;
        store.skip_in_flight();
    }

    #[test]
    fn volumes_s27_28_import_from_a_file_closes_the_sheet_and_shows_progress_in_the_list() {
        let (mut store, _clients, exec) = store_with_jobs("busy-20");
        store.send(Action::OnAppear, |_| {});
        settle_jobs(&mut store, &exec, |s| s.is_loaded());
        present(&mut store, "from-tar");
        let sheet = |a| Action::Create(PresentationAction::Presented(a));
        store.send(sheet(NewVolumeAction::ImportTapped), |_| {});
        assert!(store.state().create.as_ref().unwrap().choosing_file);
        store.send(
            sheet(NewVolumeAction::ImportFileChosen(Some(
                "/tmp/notes.txt".into(),
            ))),
            |_| {},
        );
        store.skip_received();
        assert!(
            !store.state().create.is_presented(),
            "the sheet closes at once"
        );
        let rows = store.state().job_rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title(), "from-tar");
        assert_eq!(rows[0].line(), "Importing notes.txt…");
        assert!(rows[0].can_cancel());
        // A bad archive: the row fails with the engine's words and a Retry and an Edit….
        settle_jobs(&mut store, &exec, |s| {
            s.job_rows().iter().any(|j| j.is_failed())
        });
        let failed = store.state().job_rows()[0].clone();
        assert!(
            failed.line().contains("could not unpack"),
            "{}",
            failed.line()
        );
        assert!(failed.can_edit());
        // Edit… reopens the sheet with the name typed; the row goes.
        store.send(Action::EditJob(failed.id), |_| {});
        assert!(store.state().job_rows().is_empty());
        assert_eq!(store.state().create.as_ref().unwrap().name, "from-tar");
        // A good archive: the row runs and ends done; the volume is chosen.
        store.send(
            sheet(NewVolumeAction::ImportFileChosen(Some(
                "/tmp/notes.tar".into(),
            ))),
            |_| {},
        );
        settle_jobs(&mut store, &exec, |s| {
            s.selection.as_deref() == Some("from-tar")
        });
        assert_eq!(
            store.state().toast.as_deref(),
            Some("Imported notes.tar into from-tar")
        );
        store.skip_in_flight();
    }

    #[test]
    fn volumes_s94_a_failed_create_is_a_row_with_retry_and_edit() {
        let (mut store, _clients, exec) = store_with_jobs("error");
        store.send(Action::Stage(Stage::Loaded), |_| {});
        present(&mut store, "notes-data");
        store.send(
            Action::Create(PresentationAction::Presented(NewVolumeAction::CreateTapped)),
            |_| {},
        );
        settle_jobs(&mut store, &exec, |s| {
            s.job_rows().iter().any(|j| j.is_failed())
        });
        let row = store.state().job_rows()[0].clone();
        assert!(row.is_failed() && row.can_edit());
        // Retry runs it again (it fails again on this world).
        store.send(Action::RetryJob(row.id), |_| {});
        assert!(store.state().job_rows()[0].is_running());
        settle_jobs(&mut store, &exec, |s| {
            s.job_rows().iter().any(|j| j.is_failed())
        });
        // Edit… reopens the sheet with what was typed; Dismiss on a row takes it away.
        store.send(Action::EditJob(row.id), |_| {});
        assert_eq!(store.state().create.as_ref().unwrap().name, "notes-data");
        assert!(store.state().job_rows().is_empty());
        store.skip_in_flight();
    }

    #[test]
    fn volumes_s95_cancel_on_a_running_import_row_stops_it_and_removes_the_row() {
        let (mut store, _clients, _exec) = store_with_jobs("busy-20");
        store.send(Action::Stage(Stage::Loaded), |_| {});
        present(&mut store, "from-tar");
        store.send(
            Action::Create(PresentationAction::Presented(
                NewVolumeAction::ImportFileChosen(Some("/tmp/notes.tar".into())),
            )),
            |_| {},
        );
        store.skip_received();
        let id = store.state().job_rows()[0].id;
        store.send(Action::CancelJob(id), |_| {});
        assert!(store.state().job_rows().is_empty());
        store.skip_in_flight();
    }

    #[test]
    fn volumes_s29_files_tab_opens_a_helper_and_closes_it() {
        let (mut store, clients, _) = store_in("busy-20");
        let volumes = load(&mut store, &clients);
        let name = volumes[0].name.clone();
        store.exhaustivity(Exhaustivity::Off);
        store.send(Action::RowTapped(name), |_| {});
        store.send(Action::DetailTabSelected(DetailTab::Files), |_| {});
        settle(&mut store, |s| s.files.as_ref().is_some_and(|f| !f.loading));
        assert!(store.state().helper.is_some());
        assert_eq!(store.state().files.as_ref().unwrap().path, "/volume");
        store.send(Action::DetailTabSelected(DetailTab::Info), |_| {});
        assert!(store.state().helper.is_none() && store.state().files.is_none());
        store.skip_in_flight();
    }

    /// E4 of the explore test of beta.3: a host whose volumes are all unused lists them, so the page is never one lone header.
    #[test]
    fn volumes_s35_a_host_with_nothing_in_use_lists_its_rows() {
        let (mut store, clients, _) = store_in("busy-20");
        let mut volumes = block_on(clients.volumes.list(&target())).unwrap();
        for v in &mut volumes {
            v.used_by.clear();
        }
        store.exhaustivity(Exhaustivity::Off);
        store.send(Action::Loaded(Ok(volumes.clone())), |_| {});
        assert!(store.state().nothing_in_use());
        assert!(store.state().inactive_shown(), "the fold is open");
        let name = volumes[0].name.clone();
        store.send(Action::RowTapped(name.clone()), |_| {});
        store.send(Action::InactiveFoldToggled, |_| {});
        assert!(store.state().inactive_shown());
        assert_eq!(store.state().selection, Some(name));
        store.skip_in_flight();
    }

    #[test]
    fn volumes_s32_unused_volumes_sit_under_a_fold() {
        let (mut store, clients, _) = store_in("busy-20");
        let volumes = load(&mut store, &clients);
        assert!(!store.state().inactive_shown());
        store.send(Action::InactiveFoldToggled, |s| s.inactive_open = true);
        store.send(Action::InactiveFoldToggled, |s| s.inactive_open = false);
        let unused = volumes
            .iter()
            .find(|v| v.used_by.is_empty())
            .unwrap()
            .name
            .clone();
        store.send(Action::RowTapped(unused.clone()), |s| {
            s.selection = Some(unused.clone())
        });
        assert!(store.state().inactive_shown());
        store.finish();
    }
}
