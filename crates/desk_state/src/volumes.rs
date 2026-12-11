// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Volumes page's state, actions and reducer: the Rust twin of `Sources/FeatureVolumes` (`VolumesFeature`, `NewVolumeFeature`).
//! The New Volume sheet is presented child state; the target is `Shared`; jumps go through `deps.navigator`; the Docker event stream
//! and the archive import are cancellable. Sizes and dates use [`crate::images::fmt`].

use crate::app::Page;
use crate::deps::NavigationRequest;
use crate::images::{files_reduce, fmt, EngineOffTap, FilesAction, FilesState, TOAST_FOR};
use crate::{case_path, Effect, PresentationAction, Presents, Reduce, ReducerExt, Shared};
use desk_model::{
    volume_name_problem, DeskError, ErrorCode, PruneResult, TargetId, UploadProgress, Volume,
};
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

#[derive(Clone, Debug, PartialEq)]
pub struct NewVolumeState {
    pub target: TargetId,
    pub name: String,
    /// Names that exist already (a new volume may not reuse one).
    pub existing: Vec<String>,
    pub is_creating: bool,
    pub failure: Option<String>,
    /// "Import from File…" asked for an archive path; the field shows.
    pub choosing_file: bool,
    pub file_path: String,
    pub import_file: Option<PathBuf>,
    pub import_progress: Option<UploadProgress>,
}

impl NewVolumeState {
    pub fn new(target: TargetId, existing: Vec<String>) -> Self {
        Self {
            target,
            name: String::new(),
            existing,
            is_creating: false,
            failure: None,
            choosing_file: false,
            file_path: String::new(),
            import_file: None,
            import_progress: None,
        }
    }
    pub fn problem(&self) -> Option<String> {
        self.failure
            .clone()
            .or_else(|| volume_name_problem(&self.name, &self.existing))
    }
    pub fn can_create(&self) -> bool {
        (self.name.is_empty() || volume_name_problem(&self.name, &self.existing).is_none())
            && !self.is_creating
    }
    pub fn is_importing(&self) -> bool {
        self.import_file.is_some() && self.failure.is_none() && self.is_creating
    }
    /// "Importing notes.tar… 2.1 MB of 4.0 MB"
    pub fn import_line(&self) -> Option<String> {
        if !self.is_importing() {
            return None;
        }
        let file = self.import_file.as_ref()?;
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        Some(match &self.import_progress {
            Some(p) if p.total_bytes > 0 => format!(
                "Importing {name}… {} of {}",
                fmt::disk(p.sent_bytes),
                fmt::disk(p.total_bytes)
            ),
            _ => format!("Importing {name}…"),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum NewVolumeDelegate {
    Created(Volume),
    /// The new volume, and the archive's file name.
    Imported(Volume, String),
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NewVolumeAction {
    NameChanged(String),
    CreateTapped,
    CancelTapped,
    Created(Volume),
    CreateFailed(DeskError),
    ImportTapped,
    FilePathChanged(String),
    ImportFileChosen(Option<PathBuf>),
    /// A step of the import, with the date it came (`deps.date`), which stamps the volume it made.
    ImportProgressed(UploadProgress, desk_model::Timestamp),
    Delegate(NewVolumeDelegate),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum NewCancel {
    Importing,
}

fn new_volume_logic(
    state: &mut NewVolumeState,
    action: NewVolumeAction,
) -> Effect<NewVolumeAction> {
    match action {
        NewVolumeAction::NameChanged(name) => {
            state.name = name;
            state.failure = None;
            Effect::none()
        }
        NewVolumeAction::CreateTapped => {
            if !state.can_create() {
                return Effect::none();
            }
            state.is_creating = true;
            state.failure = None;
            let (target, name) = (state.target.clone(), state.name.clone());
            Effect::run_with("create volume", move |deps, send| async move {
                match deps.clients.volumes.create(&target, &name).await {
                    Ok(v) => send.send(NewVolumeAction::Created(v)),
                    Err(e) => send.send(NewVolumeAction::CreateFailed(e)),
                }
            })
        }
        NewVolumeAction::CancelTapped => Effect::merge([
            Effect::cancel(NewCancel::Importing),
            Effect::send(NewVolumeAction::Delegate(NewVolumeDelegate::Cancelled)),
        ]),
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
            state.import_file = Some(file.clone());
            state.import_progress = None;
            state.is_creating = true;
            state.failure = None;
            let (target, name) = (state.target.clone(), state.name.clone());
            Effect::run_with("import archive", move |deps, send| async move {
                match deps
                    .clients
                    .volumes
                    .import_archive(&target, &name, &file)
                    .await
                {
                    Err(e) => send.send(NewVolumeAction::CreateFailed(e)),
                    Ok(rx) => {
                        while let Ok(item) = rx.recv().await {
                            match item {
                                Ok(p) => send.send(NewVolumeAction::ImportProgressed(
                                    p,
                                    desk_model::Timestamp::from(deps.date.now()),
                                )),
                                Err(e) => {
                                    send.send(NewVolumeAction::CreateFailed(e));
                                    return;
                                }
                            }
                        }
                    }
                }
            })
            .cancellable(NewCancel::Importing, true)
        }
        NewVolumeAction::ImportProgressed(p, now) => {
            state.import_progress = Some(p.clone());
            let (Some(made), Some(file)) = (
                p.made.as_ref().and_then(|m| m.first()),
                state.import_file.clone(),
            ) else {
                return Effect::none();
            };
            state.is_creating = false;
            let volume = Volume {
                name: made.clone(),
                driver: "local".into(),
                mountpoint: format!("/var/lib/docker/volumes/{made}/_data"),
                created: now,
                size_bytes: Some(p.total_bytes),
                used_by: vec![],
                labels: Default::default(),
            };
            let file_name = file
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            Effect::send(NewVolumeAction::Delegate(NewVolumeDelegate::Imported(
                volume, file_name,
            )))
        }
        NewVolumeAction::Created(v) => {
            state.is_creating = false;
            Effect::send(NewVolumeAction::Delegate(NewVolumeDelegate::Created(v)))
        }
        NewVolumeAction::CreateFailed(error) => {
            state.is_creating = false;
            if error.code == ErrorCode::Cancelled {
                return Effect::none();
            }
            let tail = if state.import_file.is_some() {
                error
                    .recovery
                    .as_ref()
                    .map(|r| format!(". {r}."))
                    .unwrap_or_else(|| ".".into())
            } else {
                String::new()
            };
            state.failure = Some(format!("{}{tail}", error.message));
            Effect::none()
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
            dialog: None,
            toast: None,
            search_focused: false,
            inactive_open: false,
            engine_starting: false,
        }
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
                Err(_) => return,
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

fn logic(state: &mut VolumesState, action: Action) -> Effect<Action> {
    match action {
        Action::OnAppear => {
            let target = state.target.get();
            let load = load(state);
            // The shell shares one handle for the chosen target: a change made there reaches this page as `TargetChanged`.
            let watch =
                Effect::observe_shared("target changed", &state.target, Action::TargetChanged)
                    .cancellable(CancelID::Target, true);
            match target {
                Some(t) => Effect::merge([watch, load, events(t)]),
                None => Effect::merge([watch, load]),
            }
        }
        Action::TargetChanged(_) => {
            state.selection = None;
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
        Action::EngineOff(EngineOffTap::Start) => {
            let Some(target) = state.target.get() else {
                return Effect::none();
            };
            state.engine_starting = true;
            Effect::run_with("start machine", move |deps, send| async move {
                send.send(Action::EngineStartFinished(
                    deps.clients.machines.start(&target).await,
                ));
            })
        }
        Action::EngineOff(EngineOffTap::CheckAgain) => load(state),
        Action::EngineOff(EngineOffTap::OpenMachines) => open_page(Page::Machines, None),
        Action::EngineStartFinished(Ok(())) => {
            state.engine_starting = false;
            state.status = Status::Idle;
            load(state)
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
        Action::Create(PresentationAction::Presented(NewVolumeAction::Delegate(
            NewVolumeDelegate::Created(volume),
        ))) => {
            state.create.dismiss();
            state.volumes.push(volume.clone());
            sorted_by_name(&mut state.volumes);
            state.selection = Some(volume.name.clone());
            state.query.clear();
            show(state, format!("Created {}", volume.name))
        }
        Action::Create(PresentationAction::Presented(NewVolumeAction::Delegate(
            NewVolumeDelegate::Imported(volume, file),
        ))) => {
            state.create.dismiss();
            state.volumes.retain(|v| v.name != volume.name);
            state.volumes.push(volume.clone());
            sorted_by_name(&mut state.volumes);
            state.selection = Some(volume.name.clone());
            state.query.clear();
            show(state, format!("Imported {file} into {}", volume.name))
        }
        Action::Create(PresentationAction::Presented(NewVolumeAction::Delegate(
            NewVolumeDelegate::Cancelled,
        ))) => {
            state.create.dismiss();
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
    fn volumes_s10_creating_adds_the_volume_and_selects_it() {
        let (mut store, clients, _) = store_in("busy-20");
        let before = load(&mut store, &clients);
        let existing: Vec<String> = before.iter().map(|v| v.name.clone()).collect();
        let sheet = |a| Action::Create(PresentationAction::Presented(a));
        store.send(Action::NewVolumeTapped, |s| {
            s.create
                .present(NewVolumeState::new(target(), existing.clone()))
        });
        store.send(
            sheet(NewVolumeAction::NameChanged("notes-data".into())),
            |s| s.create.as_mut().unwrap().name = "notes-data".into(),
        );
        store.send(sheet(NewVolumeAction::CreateTapped), |s| {
            s.create.as_mut().unwrap().is_creating = true
        });
        store.exhaustivity(Exhaustivity::Off);
        settle(&mut store, |s| !s.create.is_presented());
        assert!(!store.state().create.is_presented());
        assert_eq!(store.state().selection.as_deref(), Some("notes-data"));
        assert_eq!(store.state().toast.as_deref(), Some("Created notes-data"));
        assert!(store.state().volumes.iter().any(|v| v.name == "notes-data"));
        store.skip_in_flight();
    }

    #[test]
    fn volumes_s12_14_delete_asks_then_removes_and_a_used_volume_is_blocked() {
        let (mut store, clients, _) = store_in("busy-20");
        let volumes = load(&mut store, &clients);
        let used = volumes
            .iter()
            .find(|v| !v.used_by.is_empty())
            .unwrap()
            .clone();
        store.send(Action::DeleteTapped(used.name.clone()), |s| {
            s.dialog = Some(Dialog::Blocked {
                name: used.name.clone(),
                users: used.used_by.clone(),
            })
        });
        store.send(Action::DialogDismissed, |s| s.dialog = None);
        let unused = volumes
            .iter()
            .find(|v| v.used_by.is_empty())
            .unwrap()
            .clone();
        store.send(Action::DeleteTapped(unused.name.clone()), |s| {
            s.dialog = Some(Dialog::ConfirmDelete(unused.name.clone()))
        });
        store.send(Action::ConfirmDeleteTapped, |s| s.dialog = None);
        store.receive(Action::Deleted(unused.name.clone()), |s| {
            s.volumes.retain(|v| v.name != unused.name);
            s.toast = Some(format!("Deleted {}", unused.name));
        });
        store.advance(TOAST_FOR);
        store.receive(Action::ToastCleared, |s| s.toast = None);
        store.finish();
    }

    #[test]
    fn volumes_s15_prune_asks_and_reports_what_it_freed() {
        let (mut store, clients, _) = store_in("busy-20");
        load(&mut store, &clients);
        let expected = block_on(world("busy-20").volumes.prune(&target())).unwrap();
        let (count, bytes) = (store.state().unused().len(), store.state().unused_bytes());
        store.send(Action::PruneTapped, |s| {
            s.dialog = Some(Dialog::ConfirmPrune { count, bytes })
        });
        store.send(Action::ConfirmPruneTapped, |s| s.dialog = None);
        let gone = expected.deleted.clone();
        let text = format!(
            "Removed {} · freed {}",
            fmt::count(gone.len(), "volume"),
            fmt::disk(expected.reclaimed_bytes)
        );
        store.receive(Action::Pruned(expected), move |s| {
            s.volumes.retain(|v| !gone.contains(&v.name));
            s.toast = Some(text);
        });
        store.advance(TOAST_FOR);
        store.receive(Action::ToastCleared, |s| s.toast = None);
        store.finish();
    }

    #[test]
    fn volumes_s16_with_nothing_to_remove_prune_does_nothing() {
        let (mut store, _, _) = store_in("busy-20");
        store.send(Action::PruneTapped, |_| {});
        store.finish();
    }

    #[test]
    fn volumes_s17_copy_mountpoint_toasts() {
        let (mut store, clients, _) = store_in("busy-20");
        let volumes = load(&mut store, &clients);
        let name = volumes[0].name.clone();
        store.send(Action::RowTapped(name.clone()), |s| {
            s.selection = Some(name.clone())
        });
        store.send(Action::CopyMountpointTapped, |s| {
            s.toast = Some("Mountpoint copied".into())
        });
        store.advance(TOAST_FOR);
        store.receive(Action::ToastCleared, |s| s.toast = None);
        store.finish();
    }

    #[test]
    fn volumes_s18_show_container_opens_containers_on_that_container() {
        let (mut store, clients, nav) = store_in("busy-20");
        load(&mut store, &clients);
        store.exhaustivity(Exhaustivity::Off);
        store.send(Action::ShowContainerTapped("shop-db-1".into()), |_| {});
        settle(&mut store, |_| !nav.opened().is_empty());
        let opened = nav.opened();
        assert_eq!(opened.len(), 1);
        assert_eq!(opened[0].page, Page::Containers);
        assert!(opened[0].selection.is_some());
        store.skip_in_flight();
    }

    #[test]
    fn volumes_s27_28_import_from_a_file_with_progress_and_a_bad_archive() {
        let (mut store, clients, _) = store_in("busy-20");
        let before = load(&mut store, &clients);
        let existing: Vec<String> = before.iter().map(|v| v.name.clone()).collect();
        let sheet = |a| Action::Create(PresentationAction::Presented(a));
        store.send(Action::NewVolumeTapped, |s| {
            s.create
                .present(NewVolumeState::new(target(), existing.clone()))
        });
        store.exhaustivity(Exhaustivity::Off);
        store.send(
            sheet(NewVolumeAction::NameChanged("from-tar".into())),
            |_| {},
        );
        store.send(
            sheet(NewVolumeAction::ImportFileChosen(Some(
                "/tmp/notes.txt".into(),
            ))),
            |_| {},
        );
        settle(&mut store, |s| {
            s.create.as_ref().is_some_and(|c| c.failure.is_some())
        });
        let failure = store
            .state()
            .create
            .as_ref()
            .unwrap()
            .failure
            .clone()
            .unwrap();
        assert!(failure.contains("could not unpack"), "{failure}");
        store.send(
            sheet(NewVolumeAction::NameChanged("from-tar".into())),
            |_| {},
        );
        store.send(
            sheet(NewVolumeAction::ImportFileChosen(Some(
                "/tmp/notes.tar".into(),
            ))),
            |_| {},
        );
        settle(&mut store, |s| !s.create.is_presented());
        assert_eq!(store.state().selection.as_deref(), Some("from-tar"));
        assert_eq!(
            store.state().toast.as_deref(),
            Some("Imported notes.tar into from-tar")
        );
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

    /// An imported volume is stamped with the date the dependency gave while the import ran, not with the wall clock (review T10).
    #[test]
    fn volumes_s93_an_imported_volume_carries_the_dependency_date() {
        let (mut store, clients, _) = store_in("busy-20");
        let before = load(&mut store, &clients);
        let existing: Vec<String> = before.iter().map(|v| v.name.clone()).collect();
        let sheet = |a| Action::Create(PresentationAction::Presented(a));
        store.send(Action::NewVolumeTapped, |s| {
            s.create
                .present(NewVolumeState::new(target(), existing.clone()))
        });
        store.exhaustivity(Exhaustivity::Off);
        store.send(sheet(NewVolumeAction::NameChanged("dated".into())), |_| {});
        store.send(
            sheet(NewVolumeAction::ImportFileChosen(Some(
                "/tmp/notes.tar".into(),
            ))),
            |_| {},
        );
        settle(&mut store, |s| !s.create.is_presented());
        let made = store
            .state()
            .volumes
            .iter()
            .find(|v| v.name == "dated")
            .expect("the imported volume is in the list")
            .created;
        let date =
            desk_model::Timestamp::from(std::time::UNIX_EPOCH + Duration::from_secs(1_796_115_600));
        assert_eq!(made, date);
        store.skip_in_flight();
    }
}
