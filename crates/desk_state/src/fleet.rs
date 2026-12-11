// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Fleet actions and the watch on favourites, for the Connections page (CON-007, CON-010; `docs/spec-connections.md`, scenarios
//! `connections-S33` and on).
//!
//! * **Selection**: the person picks several connections (Shift for a range, Ctrl for one more: the list's own selection; a checkbox column
//!   only while selecting).
//! * **Run on N connections**: a sheet to choose the action (prune images, pull an image, restart containers by name or label, check
//!   the connections) and how many run together; a prod-tagged target asks a second time. Run closes the sheet at once and the run is a
//!   row above the table ("Prune images on 3 connections · 2 of 3 done", Cancel); it is a job of the app's one `Jobs` store, so it goes
//!   on when the person opens another page (`docs/rust-page-contract.md`, "Work that takes time"). At the end the row says the summary
//!   and has Details, which opens the progress sheet: one row per target, then the summary. The runner is `desk_core::fleet::run`, called
//!   by the jobs store; this file keeps the sheets and sends the jobs their actions.
//! * **Watch**: a favourite that stops answering for a minute sends one desktop notification (through `deps.notifier`) and shows a banner;
//!   when it answers again the banner and one notification say so, once.
//!
//! The feature owns its own state ([`FleetState`]) and reducer ([`reducer`]); the Connections view hosts it next to the page's own.

use crate::binding::{BindingAction, BindingReducer};
use crate::compose::{
    AlertState, ButtonRole, Empty, PresentationAction, Presents, Reduce, Reducer, ReducerExt,
};
use crate::jobs::{Job, JobId, JobKind, JobPage, Jobs, JobsAction, JobsState};
use crate::{case_path, Effect};
use desk_model::{ConnectionStatus, DeskError, Notice, Reachability, TargetId, TargetKind};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

pub use desk_core::fleet::{
    progress_line, summarize, CancelToken, ContainerSelector, FleetEvent, FleetOp, FleetRequest,
    FleetTarget, TargetState, DEFAULT_LIMIT,
};

/// How often the watch asks for the list.
pub const WATCH_INTERVAL: Duration = Duration::from_secs(15);
/// How long a favourite must stay unreachable before the person is told.
pub const DOWN_GRACE: Duration = Duration::from_secs(60);
/// The most targets the sheet lets the person run together.
pub const MAX_LIMIT: usize = 8;

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Watch,
    /// The follow on the app's jobs.
    Jobs,
}

/// The kind of action the sheet offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OpKind {
    #[default]
    PruneImages,
    PullImage,
    RestartContainers,
    CheckConnections,
}

impl OpKind {
    pub const ALL: [OpKind; 4] = [
        OpKind::PruneImages,
        OpKind::PullImage,
        OpKind::RestartContainers,
        OpKind::CheckConnections,
    ];
    pub fn title(self) -> &'static str {
        match self {
            OpKind::PruneImages => "Prune images",
            OpKind::PullImage => "Pull an image",
            OpKind::RestartContainers => "Restart containers",
            OpKind::CheckConnections => "Check connections",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            OpKind::PruneImages => "prune",
            OpKind::PullImage => "pull",
            OpKind::RestartContainers => "restart",
            OpKind::CheckConnections => "check",
        }
    }
    /// The sentence under the title.
    pub fn about(self) -> &'static str {
        match self {
            OpKind::PruneImages => "Removes images that nothing uses.",
            OpKind::PullImage => "Downloads an image on each host.",
            OpKind::RestartContainers => "Restarts the containers you name, or that carry a label.",
            OpKind::CheckConnections => "Tries each connection again and reports what answers.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RestartBy {
    #[default]
    Names,
    Label,
}

/// The "Run on N connections" sheet (`@Presents`).
#[derive(Clone, Debug, PartialEq)]
pub struct ChooseSheet {
    pub kind: OpKind,
    /// Prune: also remove images that no container uses, not only the untagged ones.
    pub prune_all: bool,
    pub reference: String,
    pub restart_by: RestartBy,
    /// Container names separated by commas.
    pub names: String,
    /// `key` or `key=value`.
    pub label: String,
    /// How many targets run together.
    pub limit: usize,
    /// The connections the action runs on, in the order of the page.
    pub targets: Vec<FleetTarget>,
}

impl ChooseSheet {
    fn new(targets: Vec<FleetTarget>) -> Self {
        Self {
            kind: OpKind::default(),
            prune_all: false,
            reference: String::new(),
            restart_by: RestartBy::default(),
            names: String::new(),
            label: String::new(),
            limit: DEFAULT_LIMIT,
            targets,
        }
    }

    /// What Run would do now, or none while the choice is not complete.
    pub fn op(&self) -> Option<FleetOp> {
        match self.kind {
            OpKind::PruneImages => Some(FleetOp::PruneImages {
                all: self.prune_all,
            }),
            OpKind::PullImage => {
                let r = self.reference.trim();
                (!r.is_empty() && !r.contains(char::is_whitespace)).then(|| FleetOp::PullImage {
                    reference: r.to_string(),
                })
            }
            OpKind::RestartContainers => {
                let selector = match self.restart_by {
                    RestartBy::Names => ContainerSelector::parse_names(&self.names),
                    RestartBy::Label => ContainerSelector::parse_label(&self.label),
                };
                (!selector.is_empty()).then_some(FleetOp::RestartContainers { selector })
            }
            OpKind::CheckConnections => Some(FleetOp::CheckConnections),
        }
    }

    /// The words under a field that cannot be used yet.
    pub fn problem(&self) -> Option<&'static str> {
        match (self.kind, self.op()) {
            (OpKind::PullImage, None) if !self.reference.trim().is_empty() => {
                Some("An image name has no spaces, like nginx:1.27")
            }
            _ => None,
        }
    }

    /// "Run on 3 connections".
    pub fn run_title(&self) -> String {
        run_title(self.targets.len())
    }
}

/// "Run on 3 connections" (the toolbar button and the sheet).
pub fn run_title(n: usize) -> String {
    format!("Run on {n} connection{}", if n == 1 { "" } else { "s" })
}

/// One row of the progress sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct ProgressRow {
    pub id: TargetId,
    pub name: String,
    pub prod: bool,
    pub state: TargetState,
}

/// The progress sheet (`@Presents`): one row per target, then the summary.
#[derive(Clone, Debug, PartialEq)]
pub struct ProgressSheet {
    pub title: String,
    pub limit: usize,
    pub rows: Vec<ProgressRow>,
    /// Every target has its result (or the run was cancelled).
    pub finished: bool,
    pub cancelled: bool,
}

impl ProgressSheet {
    /// The sheet Details opens: where each target of a finished run ended.
    fn of_job(job: &Job, prod: &[TargetId]) -> Option<Self> {
        let JobKind::Fleet { request } = &job.kind else {
            return None;
        };
        let rows: Vec<ProgressRow> = request
            .targets
            .iter()
            .zip(job.fleet.iter())
            .map(|(t, (_, state))| ProgressRow {
                id: t.id.clone(),
                name: t.name.clone(),
                prod: prod.contains(&t.id),
                state: state.clone(),
            })
            .collect();
        Some(Self {
            title: request.op.title(),
            limit: request.limit,
            cancelled: rows.iter().any(|r| r.state == TargetState::Cancelled),
            finished: !job.is_running(),
            rows,
        })
    }

    /// "3 done, 1 failed: staging-2: Connection timed out after 10 s" once finished; "2 of 4 finished" while it runs.
    pub fn summary(&self) -> String {
        if self.finished {
            summarize(self.rows.iter().map(|r| (r.name.as_str(), &r.state)))
        } else {
            progress_line(self.rows.iter().map(|r| &r.state))
        }
    }

    pub fn failed(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| matches!(r.state, TargetState::Failed(_)))
            .count()
    }
}

/// What the prod question's button sends.
#[derive(Clone, Debug, PartialEq)]
pub enum ConfirmAlert {
    Run,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ChooseAction {
    Binding(BindingAction<ChooseSheet>),
    RunTapped,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProgressAction {
    /// Close the sheet (the run's Cancel is on its row).
    DoneTapped,
}

/// A favourite that stopped answering, or answers again, as the banner tells it.
#[derive(Clone, Debug, PartialEq)]
pub enum WatchNote {
    Down(String),
    Back,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WatchBanner {
    pub id: TargetId,
    pub name: String,
    pub note: WatchNote,
}

impl WatchBanner {
    /// "staging-2 is unreachable. Connection timed out after 10 s" / "staging-2 is back".
    pub fn text(&self) -> String {
        match &self.note {
            WatchNote::Down(why) => format!("{} is unreachable. {why}", self.name),
            WatchNote::Back => format!("{} is back", self.name),
        }
    }
}

/// What the watch knows of one favourite that does not answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Down {
    pub name: String,
    /// When the watch first saw it not answer (the clock's time).
    pub since: Duration,
    /// The person was told.
    pub told: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WatchConfig {
    pub interval: Duration,
    pub grace: Duration,
}

impl Default for WatchConfig {
    fn default() -> Self {
        Self {
            interval: WATCH_INTERVAL,
            grace: DOWN_GRACE,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FleetState {
    /// The connections as the last poll listed them (Colima machines left out).
    pub rows: Vec<ConnectionStatus>,
    /// The checkbox column shows.
    pub selecting: bool,
    /// The ticked connections.
    pub selected: Vec<TargetId>,
    /// The last one ticked.
    pub anchor: Option<TargetId>,
    pub choose: Presents<ChooseSheet>,
    pub confirm: Presents<AlertState<ConfirmAlert>>,
    /// Details of a finished run (`@Presents`): opened from the run's row, never by Run.
    pub progress: Presents<ProgressSheet>,
    /// The app's background jobs: Run starts a fleet job there, and its row is drawn above the table (`desk_state::jobs`).
    pub jobs: Jobs,
    /// The finished runs the page has reacted to already (it read the list again).
    pub jobs_seen: BTreeSet<JobId>,
    /// The run the prod question is about, held until the person answers.
    pub pending: Option<FleetRequest>,
    pub watch: BTreeMap<TargetId, Down>,
    pub watch_config: WatchConfig,
    /// Banners for favourites that went down or came back, oldest first.
    pub banners: Vec<WatchBanner>,
}

impl Default for FleetState {
    fn default() -> Self {
        Self {
            rows: vec![],
            selecting: false,
            selected: vec![],
            anchor: None,
            choose: Presents::none(),
            confirm: Presents::none(),
            progress: Presents::none(),
            jobs: Jobs::default(),
            jobs_seen: BTreeSet::new(),
            pending: None,
            watch: BTreeMap::new(),
            watch_config: WatchConfig::default(),
            banners: vec![],
        }
    }
}

impl FleetState {
    /// The window's jobs (the page's view hands them in; a state made by a test has a store of its own).
    pub fn with_jobs(mut self, jobs: Jobs) -> Self {
        self.jobs = jobs;
        self
    }

    /// The runs of this page, oldest first: a row each above the table.
    pub fn job_rows(&self) -> Vec<Job> {
        self.jobs.rows(JobPage::Connections)
    }

    pub fn is_selected(&self, id: &TargetId) -> bool {
        self.selected.contains(id)
    }

    /// The ticked connections in the order of the page's list.
    fn selected_targets(&self) -> Vec<FleetTarget> {
        self.rows
            .iter()
            .filter(|r| self.selected.contains(&r.connection.id()))
            .map(|r| FleetTarget::of(&r.connection))
            .collect()
    }

    /// The toolbar button: "Run on 3 connections" (none while nothing is ticked).
    pub fn run_button(&self) -> Option<String> {
        (!self.selected.is_empty()).then(|| run_title(self.selected.len()))
    }

    /// "3 selected".
    pub fn selection_text(&self) -> String {
        format!("{} selected", self.selected.len())
    }

    fn prod_ids(&self) -> Vec<TargetId> {
        self.rows
            .iter()
            .filter(|r| r.connection.is_prod())
            .map(|r| r.connection.id())
            .collect()
    }

    fn tick(&mut self, id: TargetId) {
        if let Some(at) = self.selected.iter().position(|s| *s == id) {
            self.selected.remove(at);
        } else {
            self.selected.push(id.clone());
        }
        self.anchor = Some(id);
    }
}

/// What the page asks of the view above it.
#[derive(Clone, Debug, PartialEq)]
pub enum Delegate {
    /// A run ended: the list of connections may have changed (versions, counts), read it again.
    RunFinished,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FleetAction {
    OnAppear,
    OnDisappear,
    /// The list, with the clock's time when it came.
    Polled(Result<Vec<ConnectionStatus>, DeskError>, Duration),
    /// The page's list changed (a connection was added, removed or edited): the rows the selection and the sheets read.
    RowsRefreshed(Vec<ConnectionStatus>),
    // Selection
    /// "Select" in the toolbar: the checkbox column shows.
    SelectPressed,
    /// "Done" in the selection bar: the column goes and the ticks with it.
    SelectDonePressed,
    /// Ctrl-click or the checkbox of one row.
    Toggled(TargetId),
    /// The list's own selection changed (Shift or Ctrl clicks, Select All with the keys): the ticks are these rows. Two or more rows,
    /// or any row while the checkbox column shows, start selecting.
    SelectionSet(Vec<TargetId>),
    /// "Select all" over the rows the page shows.
    SelectAllPressed(Vec<TargetId>),
    SelectNonePressed,
    // Run
    RunOnPressed,
    Choose(PresentationAction<ChooseAction>),
    Confirm(PresentationAction<ConfirmAlert>),
    Progress(PresentationAction<ProgressAction>),
    /// The app's jobs changed (the page follows them while it is on show): a run that has ended reads the list again.
    JobsChanged(JobsState),
    /// A run's row: Details opens the per-target sheet, Retry runs the failed targets again, Cancel stops it, Dismiss takes the row away.
    DetailsTapped(JobId),
    RetryTapped(JobId),
    CancelTapped(JobId),
    DismissTapped(JobId),
    // Banners
    BannerDismissed(TargetId),
    Delegate(Delegate),
}

impl FleetAction {
    pub fn choose(action: ChooseAction) -> Self {
        FleetAction::Choose(PresentationAction::Presented(action))
    }
    pub fn progress(action: ProgressAction) -> Self {
        FleetAction::Progress(PresentationAction::Presented(action))
    }
    pub fn confirm_run() -> Self {
        FleetAction::Confirm(PresentationAction::Presented(ConfirmAlert::Run))
    }
}

type Fx = Effect<FleetAction>;

/// The feature's reducer: the choose sheet, the prod question and the details sheet are presented from it.
pub fn reducer() -> impl Reducer<State = FleetState, Action = FleetAction> {
    Reduce::new(logic)
        .presents(
            |s| &mut s.choose,
            case_path!(FleetAction::Choose),
            BindingReducer::new(|a: &ChooseAction| match a {
                ChooseAction::Binding(b) => Some(b),
                _ => None,
            }),
        )
        .presents_alert(|s| &mut s.confirm, case_path!(FleetAction::Confirm))
        .presents(
            |s| &mut s.progress,
            case_path!(FleetAction::Progress),
            Empty::new(),
        )
}

fn watch_effect(interval: Duration) -> Fx {
    Effect::run_with("watch favourites", move |deps, send| async move {
        loop {
            let result = deps.clients.connections.list().await;
            send.send(FleetAction::Polled(result, deps.clock.now()));
            deps.clock.sleep(interval).await;
        }
    })
    // It waits for ever: pictures and tests that wait for the effects to settle are not held by it.
    .background()
    .cancellable(CancelID::Watch, true)
}

fn notify(notice: Notice) -> Fx {
    Effect::fire_and_forget("notify", move |deps| async move {
        deps.notifier.notify(notice);
    })
}

fn is_machine(row: &ConnectionStatus) -> bool {
    matches!(row.connection.kind, TargetKind::Colima { .. })
}

/// The watch's step for one list: who went quiet for long enough, who is back.
fn watch_step(state: &mut FleetState, rows: &[ConnectionStatus], at: Duration) -> Vec<Notice> {
    let mut notices = vec![];
    let grace = state.watch_config.grace;
    for row in rows.iter().filter(|r| r.connection.favourite) {
        let id = row.connection.id();
        let name = row.connection.name.clone();
        match &row.reachability {
            Reachability::Unreachable { error, .. } => {
                let entry = state.watch.entry(id.clone()).or_insert(Down {
                    name: name.clone(),
                    since: at,
                    told: false,
                });
                if !entry.told && at.saturating_sub(entry.since) >= grace {
                    entry.told = true;
                    let why = error.plain_text();
                    state.banners.retain(|b| b.id != id);
                    state.banners.push(WatchBanner {
                        id,
                        name: name.clone(),
                        note: WatchNote::Down(why.clone()),
                    });
                    notices.push(Notice::new(format!("{name} is unreachable"), why));
                }
            }
            Reachability::Reachable { .. } => {
                if let Some(down) = state.watch.remove(&id) {
                    state.banners.retain(|b| b.id != id);
                    if down.told {
                        state.banners.push(WatchBanner {
                            id,
                            name: name.clone(),
                            note: WatchNote::Back,
                        });
                        notices.push(Notice::new(format!("{name} is back"), "It answers again."));
                    }
                }
            }
            Reachability::Connecting => {}
        }
    }
    // A favourite that was removed, or is not one any more, is not watched.
    let keep: Vec<TargetId> = rows
        .iter()
        .filter(|r| r.connection.favourite)
        .map(|r| r.connection.id())
        .collect();
    state.watch.retain(|id, _| keep.contains(id));
    state.banners.retain(|b| keep.contains(&b.id));
    notices
}

/// Run: the sheet is already closed; the run is a job of the app, its row appears above the table.
fn start_run(state: &mut FleetState, request: FleetRequest) -> Fx {
    let Some(first) = request.targets.first() else {
        return Effect::none();
    };
    state.jobs.send(JobsAction::Start {
        target: first.id.clone(),
        host_name: String::new(),
        kind: JobKind::Fleet {
            request: Box::new(request),
        },
    });
    Effect::none()
}

/// A job changed: a run of this page that has ended since the last time makes the page read its list again (versions, counts).
fn jobs_changed(state: &mut FleetState, jobs: &JobsState) -> Fx {
    let ended: BTreeSet<JobId> = jobs
        .rows(JobPage::Connections)
        .iter()
        .filter(|j| !j.is_running())
        .map(|j| j.id)
        .collect();
    let fresh = ended.difference(&state.jobs_seen).count();
    // A retried run is running again and counts as new when it ends.
    state.jobs_seen = ended;
    if fresh == 0 {
        Effect::none()
    } else {
        Effect::send(FleetAction::Delegate(Delegate::RunFinished))
    }
}

fn logic(state: &mut FleetState, action: FleetAction) -> Fx {
    use FleetAction as A;
    match action {
        A::OnAppear => Effect::merge([
            watch_effect(state.watch_config.interval),
            Effect::observe_jobs("follow jobs", &state.jobs, A::JobsChanged)
                .cancellable(CancelID::Jobs, true),
        ]),
        A::OnDisappear => Effect::merge([
            Effect::cancel(CancelID::Watch),
            Effect::cancel(CancelID::Jobs),
        ]),
        A::Polled(Ok(rows), at) => {
            state.rows = rows.into_iter().filter(|r| !is_machine(r)).collect();
            let live: Vec<TargetId> = state.rows.iter().map(|r| r.connection.id()).collect();
            state.selected.retain(|s| live.contains(s));
            if state.selected.is_empty() && state.choose.is_presented() {
                state.choose.dismiss();
            }
            let rows = state.rows.clone();
            Effect::merge(watch_step(state, &rows, at).into_iter().map(notify))
        }
        A::RowsRefreshed(rows) => {
            state.rows = rows;
            let live: Vec<TargetId> = state.rows.iter().map(|r| r.connection.id()).collect();
            state.selected.retain(|s| live.contains(s));
            if state.selected.is_empty() && state.choose.is_presented() {
                state.choose.dismiss();
            }
            Effect::none()
        }
        // A list that cannot be read says nothing about the favourites.
        A::Polled(Err(_), _) => Effect::none(),
        A::SelectPressed => {
            state.selecting = true;
            Effect::none()
        }
        A::SelectDonePressed => {
            state.selecting = false;
            state.selected.clear();
            state.anchor = None;
            Effect::none()
        }
        A::Toggled(id) => {
            state.selecting = true;
            state.tick(id);
            Effect::none()
        }
        A::SelectionSet(ids) => {
            if ids.len() > 1 {
                state.selecting = true;
            }
            if state.selecting {
                state.anchor = ids.last().cloned();
                state.selected = ids;
            }
            Effect::none()
        }
        A::SelectAllPressed(ids) => {
            state.selecting = true;
            for id in ids {
                if !state.selected.contains(&id) {
                    state.selected.push(id);
                }
            }
            Effect::none()
        }
        A::SelectNonePressed => {
            state.selected.clear();
            state.anchor = None;
            Effect::none()
        }
        A::RunOnPressed => {
            let targets = state.selected_targets();
            if !targets.is_empty() {
                state.choose.present(ChooseSheet::new(targets));
            }
            Effect::none()
        }
        A::Choose(PresentationAction::Presented(ChooseAction::RunTapped)) => {
            let Some(sheet) = state.choose.as_ref().cloned() else {
                return Effect::none();
            };
            let Some(op) = sheet.op() else {
                return Effect::none();
            };
            state.choose.dismiss();
            let request = FleetRequest::new(op, sheet.targets.clone()).with_limit(sheet.limit);
            // A prod target asks a second time before anything that changes it.
            let prod: Vec<String> = request
                .targets
                .iter()
                .filter(|t| state.prod_ids().contains(&t.id))
                .map(|t| t.name.clone())
                .collect();
            if request.op.changes_target() && !prod.is_empty() {
                let places = list_words(&prod);
                let question = match &request.op {
                    FleetOp::PruneImages { .. } => format!("Prune images on {places}?"),
                    FleetOp::PullImage { reference } => format!("Pull {reference} on {places}?"),
                    FleetOp::RestartContainers { .. } => format!("Restart containers on {places}?"),
                    FleetOp::CheckConnections => format!("Check {places}?"),
                };
                let tagged = if prod.len() == 1 {
                    format!("{places} is tagged prod.")
                } else {
                    format!("{places} are tagged prod.")
                };
                let others = request.targets.len() - prod.len();
                let message = if others == 0 {
                    tagged
                } else {
                    format!(
                        "{tagged} The action also runs on {others} other connection{}.",
                        if others == 1 { "" } else { "s" }
                    )
                };
                state.pending = Some(request);
                state.confirm.present(
                    AlertState::new(question)
                        .message(message)
                        .button("Run", ButtonRole::Destructive, Some(ConfirmAlert::Run))
                        .button("Cancel", ButtonRole::Cancel, None),
                );
                return Effect::none();
            }
            start_run(state, request)
        }
        A::Choose(_) => Effect::none(),
        // The alert closes after this (`presents_alert`).
        A::Confirm(PresentationAction::Presented(ConfirmAlert::Run)) => {
            match state.pending.take() {
                Some(request) => start_run(state, request),
                None => Effect::none(),
            }
        }
        A::Confirm(PresentationAction::Dismiss) => {
            state.pending = None;
            Effect::none()
        }
        A::Progress(PresentationAction::Presented(ProgressAction::DoneTapped)) => {
            state.progress.dismiss();
            Effect::none()
        }
        A::Progress(PresentationAction::Dismiss) => Effect::none(),
        A::JobsChanged(jobs) => jobs_changed(state, &jobs),
        A::DetailsTapped(id) => {
            let prod = state.prod_ids();
            let sheet = state
                .jobs
                .state()
                .job(id)
                .filter(|j| !j.is_running())
                .and_then(|j| ProgressSheet::of_job(j, &prod));
            if let Some(sheet) = sheet {
                state.progress.present(sheet);
            }
            Effect::none()
        }
        A::RetryTapped(id) => {
            state.jobs.send(JobsAction::Retry(id));
            Effect::none()
        }
        A::CancelTapped(id) => {
            state.jobs.send(JobsAction::Cancel(id));
            Effect::none()
        }
        A::DismissTapped(id) => {
            state.jobs.send(JobsAction::Dismiss(id));
            Effect::none()
        }
        A::BannerDismissed(id) => {
            state.banners.retain(|b| b.id != id);
            Effect::none()
        }
        A::Delegate(_) => Effect::none(),
    }
}

/// "prod-1", "prod-1 and gke-prod", "a, b and c".
pub fn list_words(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

#[cfg(test)]
mod tests;
