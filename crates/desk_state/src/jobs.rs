// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Background work (owner round 2, item 2; `docs/rust-page-contract.md`, "Work that takes time"): what a sheet's main button starts
//! (a new container, a pull, a new volume, a new network, an import) runs **in the list**, not in the sheet.
//!
//! The sheet checks what it can check at once and shows those errors itself. When that passes, the main button closes the sheet and the
//! page hands a [`JobKind`] to the app's one [`Jobs`] store. The list shows it as a row in progress (its words: "Pulling nginx:latest · 12
//! of 40 MB", "Creating…", "Starting…"), the app stays usable, and the person can open other pages and sheets meanwhile. A failed job is
//! a failed row with the reason and two buttons, Retry and Edit… (the sheet again, with what was typed); Dismiss takes it away. Several
//! jobs run at once. A running job that can be cancelled has a Cancel button.
//!
//! Why a store of its own: a page's effects stop when its view goes (`EffectRunner`'s `Drop`), and the shell builds the page again each
//! time the person comes back. The jobs live in this store, which the shell owns for the window, so a pull goes on while another page
//! is open, and the row is there when the person returns. Pages hold a clone of the [`Jobs`] handle in their state (as they hold
//! `Shared` target), draw [`Jobs::rows`] for their own page, send [`JobsAction`]s for Retry, Cancel and Dismiss, and reload their list
//! when [`Jobs::changes`] says a job of theirs finished.
//!
//! The reducer ([`jobs_reducer`]) is pure and tested with `TcaStore` like any other; [`Jobs::manual`] is the same store over a manual
//! executor for the page tests.

use crate::containers::NewForm;
use crate::images::fmt;
use crate::migrate::{words as migrate_words, MigrationRequest, MigrationRun};
use crate::store::{Spawn, Store, Subscription};
use crate::testing::ManualExecutor;
use crate::{Deps, Effect};
use async_channel::{Receiver, Sender};
use desk_core::fleet::{summarize, CancelToken, FleetEvent, FleetRequest, TargetState};
use desk_model::{
    ContainerAction, ContainerCreateStep, DeskError, ErrorCode, NetworkCreateSpec, PullProgress,
    TargetId, UploadProgress,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long a finished job's row stays ("Created web") before it goes by itself.
pub const DONE_FOR: Duration = Duration::from_secs(5);

/// The page whose list shows the job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum JobPage {
    Containers,
    Images,
    Volumes,
    Networks,
    Machines,
    /// "Run on N connections" (the fleet row above the Connections table; the page has no sidebar item, so no count there).
    Connections,
    /// File > Migrate from Docker Desktop…: the copy fills Containers, Images and Volumes, so its row is the window's own (under the
    /// toolbar, whatever page is on show) and the three pages read their lists again when it ends.
    Migrate,
}

impl JobPage {
    pub const ALL: [JobPage; 7] = [
        JobPage::Containers,
        JobPage::Images,
        JobPage::Volumes,
        JobPage::Networks,
        JobPage::Machines,
        JobPage::Connections,
        JobPage::Migrate,
    ];

    /// Whether the page's lists change when a migration ends (the copy makes images, volumes, containers and their networks).
    pub fn sees_migration(self) -> bool {
        matches!(
            self,
            JobPage::Containers | JobPage::Images | JobPage::Volumes | JobPage::Networks
        )
    }
}

pub type JobId = u64;

/// What a job does, with what the person typed (so Retry runs it again and Edit… puts it back in the sheet).
#[derive(Clone, Debug, PartialEq)]
pub enum JobKind {
    /// New Container: pulls the image when missing, creates, and starts when `start`.
    NewContainer {
        form: Box<NewForm>,
        start: bool,
    },
    PullImage {
        reference: String,
    },
    /// Images ▸ Import…: `docker load` from a file.
    ImportImage {
        file: PathBuf,
    },
    NewVolume {
        name: String,
    },
    /// New Volume ▸ Import from File…
    ImportVolume {
        name: String,
        file: PathBuf,
    },
    NewNetwork {
        spec: NetworkCreateSpec,
    },
    /// New Machine: Colima makes the machine (the operation list shows its steps); `delete_first` removes a partly made one before.
    CreateMachine {
        config: Box<desk_model::MachineConfig>,
        delete_first: bool,
    },
    /// Edit Machine ▸ Save (and the Kubernetes switch): a running machine restarts to apply it.
    EditMachine {
        config: Box<desk_model::MachineConfig>,
    },
    /// Connections ▸ Run on N connections: one action on many targets (`desk_core::fleet::run`); the row says "2 of 3 done", and
    /// Details opens the per-target sheet. Retry runs again only the targets that failed or were cancelled.
    Fleet {
        request: Box<FleetRequest>,
    },
    /// File > Migrate from Docker Desktop…: the copy, item by item (`crate::migrate`). Cancel stops it after the item under way; Retry
    /// copies the failed items only; Details opens the sheet on its steps and its result.
    Migrate {
        request: Box<MigrationRequest>,
    },
}

impl JobKind {
    pub fn page(&self) -> JobPage {
        match self {
            JobKind::NewContainer { .. } => JobPage::Containers,
            JobKind::PullImage { .. } | JobKind::ImportImage { .. } => JobPage::Images,
            JobKind::NewVolume { .. } | JobKind::ImportVolume { .. } => JobPage::Volumes,
            JobKind::NewNetwork { .. } => JobPage::Networks,
            JobKind::CreateMachine { .. } | JobKind::EditMachine { .. } => JobPage::Machines,
            JobKind::Fleet { .. } => JobPage::Connections,
            JobKind::Migrate { .. } => JobPage::Migrate,
        }
    }

    /// What the row is called.
    pub fn title(&self) -> String {
        match self {
            JobKind::NewContainer { form, .. } => {
                if form.name.trim().is_empty() {
                    form.image.trim().to_string()
                } else {
                    form.name.trim().to_string()
                }
            }
            JobKind::PullImage { reference } => reference.trim().to_string(),
            JobKind::ImportImage { file } => file_name(file),
            JobKind::ImportVolume { name, .. } if name.is_empty() => "New volume".into(),
            JobKind::ImportVolume { name, .. } => name.clone(),
            JobKind::NewVolume { name } if name.is_empty() => "New volume".into(),
            JobKind::NewVolume { name } => name.clone(),
            JobKind::NewNetwork { spec } => spec.name.clone(),
            JobKind::CreateMachine { config, .. } | JobKind::EditMachine { config } => {
                config.name.clone()
            }
            // "Prune images on 3 connections", "Prune images on staging-1".
            JobKind::Fleet { request } => match request.targets.as_slice() {
                [one] => format!("{} on {}", request.op.title(), one.name),
                many => format!("{} on {} connections", request.op.title(), many.len()),
            },
            JobKind::Migrate { request } => migrate_words::title(&request.source),
        }
    }

    /// The words of a job that has just started.
    fn first_words(&self) -> String {
        match self {
            JobKind::NewContainer { form, .. } => format!("Pulling {}", form.image.trim()),
            JobKind::PullImage { .. } => "Contacting the registry".into(),
            JobKind::ImportImage { file } => format!("Importing {}…", file_name(file)),
            JobKind::NewVolume { .. } | JobKind::NewNetwork { .. } => "Creating…".into(),
            JobKind::ImportVolume { file, .. } => format!("Importing {}…", file_name(file)),
            JobKind::CreateMachine { config, .. } => format!("Creating {}…", config.name),
            JobKind::EditMachine { config } => format!("Applying {}…", config.name),
            JobKind::Fleet { request } => format!("0 of {} done", request.targets.len()),
            JobKind::Migrate { request } => migrate_words::copying_title(&request.machine),
        }
    }

    /// Whether the row has a Cancel button while it runs.
    pub fn cancellable(&self) -> bool {
        matches!(
            self,
            JobKind::NewContainer { .. }
                | JobKind::PullImage { .. }
                | JobKind::ImportImage { .. }
                | JobKind::ImportVolume { .. }
                | JobKind::CreateMachine { .. }
                | JobKind::Fleet { .. }
                | JobKind::Migrate { .. }
        )
    }

    /// Whether a failed row offers Edit… (the sheet with what was typed): a pull of a name, a new container, a new volume or network.
    pub fn editable(&self) -> bool {
        !matches!(
            self,
            JobKind::ImportImage { .. } | JobKind::Fleet { .. } | JobKind::Migrate { .. }
        )
    }
}

fn file_name(file: &std::path::Path) -> String {
    file.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq)]
pub enum JobPhase {
    Running,
    /// The reason, in words.
    Failed(String),
    /// What was made ("Created web", "Pulled nginx:latest").
    Done(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub id: JobId,
    pub kind: JobKind,
    /// Where it works (the target the sheet was opened on); a name for the words ("prod-1", "default").
    pub target: TargetId,
    pub host_name: String,
    /// The progress line while running: "Pulling nginx:latest · 12 of 40 MB", "Creating…", "Starting…".
    pub words: String,
    /// 0 to 1 when the work knows how far it is.
    pub fraction: Option<f64>,
    pub phase: JobPhase,
    /// The id of the container made, once it exists (a start that failed is retried from here).
    pub created: Option<String>,
    /// Seconds a machine create has run (the Machines page says "0:07"); the store counts them while it runs.
    pub elapsed: u64,
    /// A create that failed left a partly made machine: Retry deletes it first.
    pub leftover: bool,
    /// A fleet run: where each target stands, in the order of the request (empty for every other kind).
    pub fleet: Vec<(TargetId, TargetState)>,
    /// A migration: where the copy stands and how each item ended (none for every other kind).
    pub migration: Option<MigrationRun>,
    /// Pull progress by layer: (bytes so far, bytes in all).
    layers: BTreeMap<String, (i64, i64)>,
}

impl Job {
    pub fn title(&self) -> String {
        self.kind.title()
    }
    pub fn page(&self) -> JobPage {
        self.kind.page()
    }
    pub fn is_running(&self) -> bool {
        self.phase == JobPhase::Running
    }
    pub fn is_failed(&self) -> bool {
        matches!(self.phase, JobPhase::Failed(_))
    }
    pub fn is_done(&self) -> bool {
        matches!(self.phase, JobPhase::Done(_))
    }
    /// The line the row shows under its name: the progress, the reason it failed, or what it made.
    pub fn line(&self) -> String {
        match &self.phase {
            JobPhase::Running => self.words.clone(),
            JobPhase::Failed(why) => why.clone(),
            JobPhase::Done(what) => what.clone(),
        }
    }
    pub fn can_cancel(&self) -> bool {
        self.is_running() && self.kind.cancellable()
    }
    /// Retry is offered on a failed row; Edit… when there is something to edit and the container does not exist yet.
    pub fn can_edit(&self) -> bool {
        self.is_failed() && self.kind.editable() && self.created.is_none()
    }

    /// A fleet run's words and bar from where its targets stand: "2 of 3 done".
    fn refresh_fleet(&mut self) {
        let total = self.fleet.len();
        let finished = self.fleet.iter().filter(|(_, s)| s.is_finished()).count();
        self.words = format!("{finished} of {total} done");
        self.fraction = (total > 0).then(|| finished as f64 / total as f64);
    }

    /// A fleet run is over (every target has its result, or it was cancelled): the row says the summary, green when nothing failed and
    /// red when something did.
    fn settle_fleet(&mut self) {
        let JobKind::Fleet { request } = &self.kind else {
            return;
        };
        let summary = summarize(
            request
                .targets
                .iter()
                .zip(self.fleet.iter())
                .map(|(t, (_, s))| (t.name.as_str(), s)),
        );
        let failed = self
            .fleet
            .iter()
            .any(|(_, s)| matches!(s, TargetState::Failed(_)));
        self.fraction = Some(1.0);
        self.phase = if failed {
            JobPhase::Failed(summary)
        } else {
            JobPhase::Done(summary)
        };
    }

    /// The pull's own words from the layers seen so far: "Pulling nginx:latest · 12 of 40 MB".
    fn pull_words(&self, image: &str) -> String {
        let (done, total) = self
            .layers
            .values()
            .fold((0, 0), |(d, t), (c, n)| (d + c, t + n));
        if total > 0 {
            format!("Pulling {image} · {} of {}", mb_number(done), mb(total))
        } else {
            format!("Pulling {image}")
        }
    }
}

fn mb_number(bytes: i64) -> i64 {
    (bytes + 500_000) / 1_000_000
}

fn mb(bytes: i64) -> String {
    format!("{} MB", mb_number(bytes))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct JobsState {
    pub jobs: Vec<Job>,
    next: JobId,
}

impl JobsState {
    pub fn job(&self, id: JobId) -> Option<&Job> {
        self.jobs.iter().find(|j| j.id == id)
    }
    fn job_mut(&mut self, id: JobId) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|j| j.id == id)
    }
    /// The jobs of a page's list, oldest first.
    pub fn rows(&self, page: JobPage) -> Vec<Job> {
        self.jobs
            .iter()
            .filter(|j| j.page() == page)
            .cloned()
            .collect()
    }
    /// How many are running now for a page (the sidebar item's count).
    pub fn running(&self, page: JobPage) -> usize {
        self.jobs
            .iter()
            .filter(|j| j.page() == page && j.is_running())
            .count()
    }
    pub fn running_total(&self) -> usize {
        self.jobs.iter().filter(|j| j.is_running()).count()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum JobsAction {
    /// A sheet's main button, after its own checks passed.
    Start {
        kind: JobKind,
        target: TargetId,
        host_name: String,
    },
    /// Run it again (a failed row's Retry).
    Retry(JobId),
    /// Stop a running job and take its row away.
    Cancel(JobId),
    /// Take a failed or finished row away.
    Dismiss(JobId),
    // What the work reports:
    Words(JobId, String),
    Pulled(JobId, PullProgress),
    Sent(JobId, UploadProgress),
    Created(JobId, String),
    Succeeded(JobId, String),
    Failed(JobId, DeskError),
    /// A second went by (a machine create's clock).
    Elapsed(JobId),
    /// A failed machine create left a partly made machine behind.
    Leftover(JobId),
    /// A fleet run: one target changed state.
    Fleet(JobId, FleetEvent),
    /// A fleet run ended with the final state of every target.
    FleetDone(JobId, Vec<(TargetId, TargetState)>),
    /// A migration: the bytes of the item under way.
    MigrationBytes(JobId, i64),
    /// A migration: the item under way ended; the next one starts, or the copy is over.
    MigrationItemDone(JobId, Result<(), DeskError>),
    /// The machine's names read back after the copy (none when they could not be read).
    MigrationChecked(JobId, Option<desk_model::MigrationTargetNames>),
}

#[derive(Hash, PartialEq, Eq, Debug)]
struct Work(JobId);

/// The words of a failure: the message, then the way out.
pub fn failure_words(e: &DeskError) -> String {
    match &e.recovery {
        Some(r) => format!("{}. {}", e.message.trim_end_matches('.'), r),
        None => e.message.clone(),
    }
}

pub fn jobs_reducer(state: &mut JobsState, action: JobsAction) -> Effect<JobsAction> {
    use JobsAction as A;
    match action {
        A::Start {
            kind,
            target,
            host_name,
        } => {
            state.next += 1;
            let id = state.next;
            let fleet = match &kind {
                JobKind::Fleet { request } => waiting(request),
                _ => vec![],
            };
            let migration = match &kind {
                JobKind::Migrate { request } => Some(MigrationRun::new(request)),
                _ => None,
            };
            let job = Job {
                id,
                words: kind.first_words(),
                kind,
                target,
                host_name,
                fraction: None,
                phase: JobPhase::Running,
                created: None,
                elapsed: 0,
                leftover: false,
                fleet,
                migration,
                layers: BTreeMap::new(),
            };
            let mut job = job;
            if let Some(run) = &job.migration {
                job.words = run.running_words();
                job.fraction = Some(run.fraction());
            }
            let effect = Effect::merge([work(&job), clock_of(&job)]);
            state.jobs.push(job);
            effect
        }
        A::Retry(id) => {
            let Some(job) = state.job_mut(id) else {
                return Effect::none();
            };
            if !job.is_failed() {
                return Effect::none();
            }
            job.phase = JobPhase::Running;
            job.fraction = None;
            job.elapsed = 0;
            job.layers.clear();
            if let JobKind::Fleet { request } = &mut job.kind {
                // Only what did not work runs again.
                let again: Vec<TargetId> = job
                    .fleet
                    .iter()
                    .filter(|(_, s)| matches!(s, TargetState::Failed(_) | TargetState::Cancelled))
                    .map(|(t, _)| t.clone())
                    .collect();
                request.targets.retain(|t| again.contains(&t.id));
                job.fleet = waiting(request);
            }
            if let JobKind::CreateMachine { delete_first, .. } = &mut job.kind {
                // A partly made machine is deleted before the create starts again.
                *delete_first = job.leftover;
            }
            if let Some(run) = &mut job.migration {
                // Only the failed items copy again; the ones copied stay copied.
                run.retry_failed();
                job.words = run.running_words();
                job.fraction = Some(run.fraction());
                return Effect::merge([work(job), clock_of(job)]);
            }
            job.words = if job.created.is_some() {
                "Starting…".into()
            } else {
                job.kind.first_words()
            };
            Effect::merge([work(job), clock_of(job)])
        }
        A::Cancel(id) => {
            let Some(at) = state.jobs.iter().position(|j| j.id == id) else {
                return Effect::none();
            };
            if !state.jobs[at].is_running() {
                return Effect::none();
            }
            if let Some(run) = &mut state.jobs[at].migration {
                // The item under way finishes (a half-copied image or volume would be worse than a whole one); the rest are listed.
                run.request_cancel();
                state.jobs[at].words = run.running_words();
                return Effect::none();
            }
            if matches!(state.jobs[at].kind, JobKind::Fleet { .. }) {
                // What finished stays told: the row says "1 done, 2 cancelled" and keeps its Details.
                let job = &mut state.jobs[at];
                for (_, s) in job.fleet.iter_mut().filter(|(_, s)| !s.is_finished()) {
                    *s = TargetState::Cancelled;
                }
                job.settle_fleet();
                return Effect::cancel(Work(id));
            }
            let gone = state.jobs.remove(at);
            let mut fx = vec![Effect::cancel(Work(id)), Effect::cancel(Clock(id))];
            if let JobKind::CreateMachine { config, .. } = gone.kind {
                // The partly made machine is stopped and deleted with its operation.
                fx.push(stop_create(config.name));
            }
            Effect::merge(fx)
        }
        A::Dismiss(id) => {
            state.jobs.retain(|j| j.id != id || j.is_running());
            Effect::cancel(Work(id))
        }
        A::Elapsed(id) => {
            if let Some(job) = state.job_mut(id).filter(|j| j.is_running()) {
                job.elapsed += 1;
            }
            Effect::none()
        }
        A::Fleet(id, FleetEvent::State(target, new)) => {
            if let Some(job) = state.job_mut(id).filter(|j| j.is_running()) {
                if let Some(row) = job.fleet.iter_mut().find(|(t, _)| *t == target) {
                    row.1 = new;
                }
                job.refresh_fleet();
            }
            Effect::none()
        }
        A::FleetDone(id, results) => {
            if let Some(job) = state.job_mut(id).filter(|j| j.is_running()) {
                for (target, new) in results {
                    if let Some(row) = job.fleet.iter_mut().find(|(t, _)| *t == target) {
                        row.1 = new;
                    }
                }
                job.settle_fleet();
            }
            // The row stays until the person dismisses it: it carries Details.
            Effect::none()
        }
        A::MigrationBytes(id, bytes) => {
            if let Some(job) = state.job_mut(id).filter(|j| j.is_running()) {
                if let Some(run) = &mut job.migration {
                    run.progress(bytes);
                    job.words = run.running_words();
                    job.fraction = Some(run.fraction());
                }
            }
            Effect::none()
        }
        A::MigrationItemDone(id, result) => {
            let Some(job) = state.job_mut(id).filter(|j| j.is_running()) else {
                return Effect::none();
            };
            let Some(run) = &mut job.migration else {
                return Effect::none();
            };
            run.item_finished(result);
            job.fraction = Some(run.fraction());
            if !run.is_finished() {
                job.words = run.running_words();
                return work(job);
            }
            // The copy is over: read back what the machine has before the result (ia-S60). A stopped copy is not checked.
            if run.was_cancelled() || run.copied_count() == 0 {
                return finish_migration(job, None);
            }
            job.words = migrate_words::CHECKING.into();
            let machine = run.machine.clone();
            Effect::run_with("migration check", move |deps, send| async move {
                let names = deps.clients.migration.target_names(&machine).await;
                send.send(A::MigrationChecked(id, names.ok()));
            })
            .cancellable(Work(id), true)
        }
        A::MigrationChecked(id, names) => {
            let Some(job) = state.job_mut(id).filter(|j| j.is_running()) else {
                return Effect::none();
            };
            finish_migration(job, names)
        }
        A::Leftover(id) => {
            if let Some(job) = state.job_mut(id) {
                job.leftover = true;
            }
            Effect::none()
        }
        A::Words(id, words) => {
            if let Some(job) = state.job_mut(id).filter(|j| j.is_running()) {
                job.words = words;
            }
            Effect::none()
        }
        A::Pulled(id, p) => {
            if let Some(job) = state.job_mut(id).filter(|j| j.is_running()) {
                if let Some(layer) = p.layer {
                    let entry = job.layers.entry(layer).or_insert((0, 0));
                    if let Some(t) = p.total_bytes {
                        entry.1 = t;
                    }
                    if let Some(c) = p.current_bytes {
                        entry.0 = c;
                    }
                    if matches!(p.status.as_str(), "Pull complete" | "Already exists") {
                        entry.0 = entry.1;
                    }
                }
                let (done, total) = job
                    .layers
                    .values()
                    .fold((0, 0), |(d, t), (c, n)| (d + c, t + n));
                job.fraction = (total > 0).then(|| (done as f64 / total as f64).clamp(0.0, 1.0));
                job.words = match &job.kind {
                    JobKind::NewContainer { form, .. } => job.pull_words(form.image.trim()),
                    JobKind::PullImage { reference } => job.pull_words(reference.trim()),
                    _ => job.words.clone(),
                };
            }
            Effect::none()
        }
        A::Sent(id, p) => {
            if let Some(job) = state.job_mut(id).filter(|j| j.is_running()) {
                let name = file_name(match &job.kind {
                    JobKind::ImportImage { file } | JobKind::ImportVolume { file, .. } => file,
                    _ => std::path::Path::new(""),
                });
                job.fraction = (p.total_bytes > 0).then(|| p.fraction());
                job.words = if p.total_bytes > 0 {
                    format!(
                        "Importing {name}… {} of {}",
                        fmt::disk(p.sent_bytes),
                        fmt::disk(p.total_bytes)
                    )
                } else {
                    format!("Importing {name}…")
                };
            }
            Effect::none()
        }
        A::Created(id, container) => {
            if let Some(job) = state.job_mut(id) {
                job.created = Some(container);
            }
            Effect::none()
        }
        A::Succeeded(id, note) => {
            let Some(job) = state.job_mut(id).filter(|j| j.is_running()) else {
                return Effect::none();
            };
            job.phase = JobPhase::Done(note);
            job.fraction = Some(1.0);
            // The row stays a few seconds, then the list's own row has taken its place.
            Effect::merge([
                Effect::cancel(Clock(id)),
                Effect::run_with("job row leaves", move |deps, send| async move {
                    deps.clock.sleep(DONE_FOR).await;
                    send.send(A::Dismiss(id));
                }),
            ])
        }
        A::Failed(id, error) => {
            let Some(job) = state.job_mut(id).filter(|j| j.is_running()) else {
                return Effect::none();
            };
            if error.code == ErrorCode::Cancelled {
                state.jobs.retain(|j| j.id != id);
                return Effect::cancel(Clock(id));
            }
            let words = match (&job.kind, &error.code) {
                (JobKind::NewContainer { form, .. }, ErrorCode::InUse)
                    if !form.name.trim().is_empty() =>
                {
                    format!(
                        "A container named {} already exists on {}.",
                        form.name.trim(),
                        job.host_name
                    )
                }
                (JobKind::NewContainer { form, .. }, _) if job.created.is_some() => {
                    let name = if form.name.trim().is_empty() {
                        "The container".to_string()
                    } else {
                        form.name.trim().to_string()
                    };
                    format!(
                        "{name} was created but did not start. {}",
                        failure_words(&error)
                    )
                }
                // A pull says what it could not reach or find, then the way out (the Pull sheet's own words, Docker's text last).
                (JobKind::PullImage { reference }, _) => {
                    let f = crate::images::pull_failure(reference, &error);
                    format!("{}. {} {}", f.title, f.hint, f.details)
                }
                // Colima's message in plain words, not its raw log line.
                (JobKind::CreateMachine { .. } | JobKind::EditMachine { .. }, _) => {
                    crate::machines::failure_text(&error)
                }
                _ => failure_words(&error),
            };
            job.phase = JobPhase::Failed(words);
            Effect::cancel(Clock(id))
        }
    }
}

#[derive(Hash, PartialEq, Eq, Debug)]
struct Clock(JobId);

/// A machine create counts its seconds in the store, so the page that is rebuilt later still says how long it has run.
fn clock_of(job: &Job) -> Effect<JobsAction> {
    let id = job.id;
    if !matches!(job.kind, JobKind::CreateMachine { .. }) {
        return Effect::none();
    }
    Effect::run_with("job clock", move |deps, send| async move {
        loop {
            deps.clock.sleep(Duration::from_secs(1)).await;
            send.send(JobsAction::Elapsed(id));
        }
    })
    .cancellable(Clock(id), true)
    .background()
}

/// Cancel on a create: the operation is cancelled and what Colima made so far is deleted.
fn stop_create(name: String) -> Effect<JobsAction> {
    Effect::run_with("stop create", move |deps, _send| async move {
        let target = TargetId::colima(&name);
        let ops = deps.clients.operations.current().await;
        for op in ops
            .into_iter()
            .filter(|o| o.target == target && !o.state.is_finished())
        {
            let _ = deps.clients.operations.cancel(&op.id).await;
        }
        let _ = deps.clients.machines.delete(&target, true).await;
    })
}

/// The work of a job: calls the engine and tells the store how it goes.
fn work(job: &Job) -> Effect<JobsAction> {
    use JobsAction as A;
    let id = job.id;
    let target = job.target.clone();
    let kind = job.kind.clone();
    let created = job.created.clone();
    if let (JobKind::Migrate { .. }, Some(run)) = (&job.kind, &job.migration) {
        return migrate_item(id, run);
    }
    Effect::run_with("background job", move |deps, send| async move {
        match kind {
            JobKind::NewContainer { form, start } => {
                let started = if let Some(container) = created {
                    // Retry of a start that failed: the container exists.
                    send.send(A::Words(id, "Starting…".into()));
                    start_container(&deps, &target, &container, id, &send, &form).await;
                    return;
                } else {
                    let spec = form.spec();
                    match deps.clients.containers.create(&target, spec).await {
                        Err(e) => {
                            send.send(A::Failed(id, e));
                            return;
                        }
                        Ok(rx) => {
                            let mut made = None;
                            while let Ok(step) = rx.recv().await {
                                match step {
                                    Ok(ContainerCreateStep::Pulling(p)) => {
                                        send.send(A::Pulled(id, p))
                                    }
                                    Ok(ContainerCreateStep::Creating) => {
                                        send.send(A::Words(id, "Creating…".into()))
                                    }
                                    Ok(ContainerCreateStep::Created { id: c }) => {
                                        send.send(A::Created(id, c.clone()));
                                        made = Some(c);
                                    }
                                    Err(e) => {
                                        send.send(A::Failed(id, e));
                                        return;
                                    }
                                }
                            }
                            made
                        }
                    }
                };
                let Some(container) = started else {
                    send.send(A::Failed(
                        id,
                        DeskError::new(ErrorCode::Unknown, "The container was not created"),
                    ));
                    return;
                };
                if start {
                    send.send(A::Words(id, "Starting…".into()));
                    start_container(&deps, &target, &container, id, &send, &form).await;
                } else {
                    send.send(A::Succeeded(id, format!("Created {}", display(&form))));
                }
            }
            JobKind::PullImage { reference } => {
                match deps.clients.images.pull(&target, reference.trim()).await {
                    Err(e) => send.send(A::Failed(id, e)),
                    Ok(rx) => {
                        while let Ok(item) = rx.recv().await {
                            match item {
                                Ok(p) => send.send(A::Pulled(id, p)),
                                Err(e) => {
                                    send.send(A::Failed(id, e));
                                    return;
                                }
                            }
                        }
                        let tagged = crate::images::tagged(&reference);
                        send.send(A::Succeeded(id, format!("Pulled {tagged}")));
                    }
                }
            }
            JobKind::ImportImage { file } => match deps.clients.images.load(&target, &file).await {
                Err(e) => send.send(A::Failed(id, e)),
                Ok(rx) => {
                    let mut made = vec![];
                    while let Ok(item) = rx.recv().await {
                        match item {
                            Ok(p) => {
                                if let Some(m) = &p.made {
                                    made = m.clone();
                                }
                                send.send(A::Sent(id, p));
                            }
                            Err(e) => {
                                send.send(A::Failed(id, e));
                                return;
                            }
                        }
                    }
                    send.send(A::Succeeded(
                        id,
                        match made.as_slice() {
                            [] => format!("Imported {}", file_name(&file)),
                            [one] => format!("Imported {one}"),
                            many => format!("Imported {} images", many.len()),
                        },
                    ));
                }
            },
            JobKind::NewVolume { name } => {
                match deps.clients.volumes.create(&target, &name).await {
                    // A name left empty is the one Docker picked.
                    Ok(v) => send.send(A::Succeeded(id, format!("Created {}", v.name))),
                    Err(e) => send.send(A::Failed(id, e)),
                }
            }
            JobKind::ImportVolume { name, file } => {
                match deps
                    .clients
                    .volumes
                    .import_archive(&target, &name, &file)
                    .await
                {
                    Err(e) => send.send(A::Failed(id, e)),
                    Ok(rx) => {
                        while let Ok(item) = rx.recv().await {
                            match item {
                                Ok(p) => send.send(A::Sent(id, p)),
                                Err(e) => {
                                    send.send(A::Failed(id, e));
                                    return;
                                }
                            }
                        }
                        send.send(A::Succeeded(
                            id,
                            format!("Imported {} into {name}", file_name(&file)),
                        ));
                    }
                }
            }
            JobKind::NewNetwork { spec } => {
                let name = spec.name.clone();
                match deps.clients.networks.create(&target, spec).await {
                    Ok(_) => send.send(A::Succeeded(id, format!("Created {name}"))),
                    Err(e) => send.send(A::Failed(id, e)),
                }
            }
            JobKind::CreateMachine {
                config,
                delete_first,
            } => {
                let name = config.name.clone();
                if delete_first {
                    let _ = deps
                        .clients
                        .machines
                        .delete(&TargetId::colima(&name), true)
                        .await;
                }
                match deps.clients.machines.create(*config).await {
                    Ok(_) => send.send(A::Succeeded(id, format!("{name} is ready"))),
                    Err(e) => {
                        let left = deps
                            .clients
                            .machines
                            .list()
                            .await
                            .map(|l| l.iter().any(|m| m.name == name))
                            .unwrap_or(false);
                        if left {
                            send.send(A::Leftover(id));
                        }
                        send.send(A::Failed(id, e));
                    }
                }
            }
            JobKind::EditMachine { config } => {
                let name = config.name.clone();
                match deps.clients.machines.edit(*config).await {
                    Ok(()) => send.send(A::Succeeded(id, format!("{name} is ready"))),
                    Err(e) => send.send(A::Failed(id, e)),
                }
            }
            // A migration copies one item per effect (`migrate_item`); the reducer starts the next when one ends.
            JobKind::Migrate { .. } => {}
            JobKind::Fleet { request } => {
                let events = send.clone();
                let results = desk_core::fleet::run(
                    &deps.clients,
                    &request,
                    &CancelToken::new(),
                    &move |e| {
                        // Every row starts as Waiting already.
                        if !matches!(&e, FleetEvent::State(_, TargetState::Waiting)) {
                            events.send(A::Fleet(id, e));
                        }
                    },
                )
                .await;
                send.send(A::FleetDone(id, results));
            }
        }
    })
    .cancellable(Work(id), true)
}

/// The end of a migration: green when every item arrived or the person stopped it, red when an item failed (Details says which, Retry
/// copies those again). The words carry the check (when it ran) and how to go back.
fn finish_migration(
    job: &mut Job,
    names: Option<desk_model::MigrationTargetNames>,
) -> Effect<JobsAction> {
    let id = job.id;
    let Some(run) = &mut job.migration else {
        return Effect::none();
    };
    let mut words = run.result_words();
    if let Some(names) = &names {
        let (found, missing) = run.check(names);
        let line = migrate_words::checked(&run.machine, found, run.copied_count(), &missing);
        run.checked = Some(line.clone());
        words = format!("{words} {line}");
    }
    job.phase = if run.failed_count() > 0 {
        JobPhase::Failed(format!("{words} Details shows what failed."))
    } else {
        JobPhase::Done(words)
    };
    if job.is_done() {
        Effect::merge([
            Effect::cancel(Clock(id)),
            Effect::run_with("job row leaves", move |deps, send| async move {
                deps.clock.sleep(DONE_FOR * 3).await;
                send.send(JobsAction::Dismiss(id));
            }),
        ])
    } else {
        Effect::none()
    }
}

/// The item under way of a migration: the bytes move, then the item is on the machine (or says why not). The copy is stopped by dropping
/// its stream, which Cancel never does: it waits for the item to end.
fn migrate_item(id: JobId, run: &MigrationRun) -> Effect<JobsAction> {
    let Some(item) = run.current().cloned() else {
        return Effect::none();
    };
    let (socket, machine) = (run.socket.clone(), run.machine.clone());
    Effect::run_with("migrate item", move |deps, send| async move {
        let rx = match deps.clients.migration.copy(&socket, &machine, &item).await {
            Ok(rx) => rx,
            Err(e) => {
                send.send(JobsAction::MigrationItemDone(id, Err(e)));
                return;
            }
        };
        while let Ok(event) = rx.recv().await {
            match event {
                Ok(desk_model::MigrationProgress::Bytes(bytes)) => {
                    send.send(JobsAction::MigrationBytes(id, bytes))
                }
                Err(e) => {
                    send.send(JobsAction::MigrationItemDone(id, Err(e)));
                    return;
                }
            }
        }
        send.send(JobsAction::MigrationItemDone(id, Ok(())));
    })
    .cancellable(Work(id), true)
}

/// Every target of a fleet run, not started.
fn waiting(request: &FleetRequest) -> Vec<(TargetId, TargetState)> {
    request
        .targets
        .iter()
        .map(|t| (t.id.clone(), TargetState::Waiting))
        .collect()
}

fn display(form: &NewForm) -> String {
    if form.name.trim().is_empty() {
        form.image.trim().to_string()
    } else {
        form.name.trim().to_string()
    }
}

async fn start_container(
    deps: &Deps,
    target: &TargetId,
    container: &str,
    id: JobId,
    send: &crate::Sender<JobsAction>,
    form: &NewForm,
) {
    match deps
        .clients
        .containers
        .act(target, container, ContainerAction::Start)
        .await
    {
        Ok(()) => send.send(JobsAction::Succeeded(
            id,
            format!("Started {}", display(form)),
        )),
        Err(e) => send.send(JobsAction::Failed(id, e)),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The handle

/// The app's one store of background jobs. Cheap to clone; every clone is the same store.
#[derive(Clone)]
pub struct Jobs {
    store: Store<JobsState, JobsAction>,
    watchers: Arc<Mutex<Vec<Sender<JobsState>>>>,
    _subscription: Arc<Mutex<Subscription>>,
}

impl Jobs {
    /// The window's store: effects run on `spawn` (GPUI's executor in the app).
    pub fn new(deps: Deps, spawn: Arc<dyn Spawn>) -> Self {
        let store = Store::from_fn(JobsState::default(), jobs_reducer, deps, spawn);
        let watchers: Arc<Mutex<Vec<Sender<JobsState>>>> = Arc::default();
        let subscription = {
            let (store, watchers) = (store.clone(), watchers.clone());
            store.clone().subscribe(move || {
                let state = store.state();
                crate::deps::lock(&watchers).retain(|w| w.try_send(state.clone()).is_ok());
            })
        };
        Jobs {
            store,
            watchers,
            _subscription: Arc::new(Mutex::new(subscription)),
        }
    }

    /// A store over a manual executor, for tests and pictures: nothing runs until `settle` (it runs every ready future).
    pub fn manual(deps: Deps) -> (Jobs, Arc<ManualExecutor>) {
        let exec = Arc::new(ManualExecutor::new());
        (Jobs::new(deps, Arc::new(ManualSpawn(exec.clone()))), exec)
    }

    pub fn send(&self, action: JobsAction) {
        self.store.send(action);
    }

    pub fn state(&self) -> JobsState {
        self.store.state()
    }

    /// The jobs of a page's list.
    pub fn rows(&self, page: JobPage) -> Vec<Job> {
        self.store.with_state(|s| s.rows(page))
    }

    pub fn running(&self, page: JobPage) -> usize {
        self.store.with_state(|s| s.running(page))
    }

    /// The whole state after every change, until the receiver is dropped (`Effect::observe_jobs`).
    pub fn changes(&self) -> Receiver<JobsState> {
        let (tx, rx) = async_channel::unbounded();
        crate::deps::lock(&self.watchers).push(tx);
        rx
    }

    /// Calls `f` after every change, on whichever thread changed it; dropped with the returned handle (a view redraws from it).
    pub fn subscribe(&self, f: impl Fn() + Send + Sync + 'static) -> Subscription {
        self.store.subscribe(f)
    }

    /// Stops every running job (the window closes).
    pub fn cancel_all(&self) {
        self.store.cancel_all();
    }
}

impl std::fmt::Debug for Jobs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Jobs({} jobs)", self.store.with_state(|s| s.jobs.len()))
    }
}

/// Handles to one store are equal. (A page's state holds a handle; the jobs are asserted in their own tests.)
impl PartialEq for Jobs {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.watchers, &other.watchers)
    }
}

/// A store with nothing to do, for a page built outside a window (a unit test of its state).
impl Default for Jobs {
    fn default() -> Self {
        Jobs::manual(Deps::test()).0
    }
}

struct ManualSpawn(Arc<ManualExecutor>);
impl Spawn for ManualSpawn {
    fn spawn(&self, future: crate::effect::BoxFuture<()>) {
        self.0.spawn(future);
    }
}

impl<A: Send + 'static> Effect<A> {
    /// Sends `f(state)` after every change of the app's jobs, until cancelled (a page reloads its list when one of its jobs ends).
    pub fn observe_jobs(
        label: &'static str,
        jobs: &Jobs,
        f: impl Fn(JobsState) -> A + Send + Sync + 'static,
    ) -> Self {
        Effect::forward_map(label, jobs.changes(), f).background()
    }
}

/// What a page does with the jobs it shows, so each page says the same things.
pub fn finished_ids(state: &JobsState, page: JobPage) -> Vec<JobId> {
    state
        .jobs
        .iter()
        .filter(|j| {
            (j.page() == page && j.is_done())
                // A migration that ended (done, or failed with some items copied) changes the lists of the pages it fills.
                || (j.page() == JobPage::Migrate
                    && page.sees_migration()
                    && !j.is_running()
                    && j.migration.as_ref().is_some_and(|m| m.copied_count() > 0))
        })
        .map(|j| j.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_fakes::World;

    fn target() -> TargetId {
        TargetId::colima("default")
    }

    fn start(state: &mut JobsState, kind: JobKind) -> JobId {
        let _ = jobs_reducer(
            state,
            JobsAction::Start {
                kind,
                target: target(),
                host_name: "default".into(),
            },
        );
        state.jobs.last().unwrap().id
    }

    fn container(image: &str, name: &str, start: bool) -> JobKind {
        JobKind::NewContainer {
            form: Box::new(NewForm {
                image: image.into(),
                name: name.into(),
                ..NewForm::default()
            }),
            start,
        }
    }

    fn layer(id: &str, status: &str, c: i64, t: i64) -> PullProgress {
        PullProgress {
            layer: Some(id.into()),
            status: status.into(),
            current_bytes: Some(c),
            total_bytes: Some(t),
        }
    }

    #[test]
    fn jobs_s01_a_started_job_is_a_running_row_with_its_first_words() {
        let mut s = JobsState::default();
        let id = start(&mut s, container("mongo:8", "mongo", true));
        let j = s.job(id).unwrap();
        assert!(j.is_running());
        assert_eq!(j.title(), "mongo");
        assert_eq!(j.words, "Pulling mongo:8");
        assert_eq!(j.line(), "Pulling mongo:8");
        assert!(j.can_cancel());
        assert_eq!(s.running(JobPage::Containers), 1);
        assert_eq!(s.running(JobPage::Images), 0);
        // With no name the row is called by its image.
        let id = start(&mut s, container("redis:7", "", false));
        assert_eq!(s.job(id).unwrap().title(), "redis:7");
    }

    #[test]
    fn jobs_s02_pull_bytes_are_summed_over_the_layers_then_creating_then_starting() {
        let mut s = JobsState::default();
        let id = start(&mut s, container("mongo:8", "mongo", true));
        for p in [
            layer("a", "Downloading", 10_000_000, 40_000_000),
            layer("b", "Downloading", 30_000_000, 80_000_000),
        ] {
            let _ = jobs_reducer(&mut s, JobsAction::Pulled(id, p));
        }
        assert_eq!(s.job(id).unwrap().words, "Pulling mongo:8 · 40 of 120 MB");
        let f = s.job(id).unwrap().fraction.unwrap();
        assert!((f - 1.0 / 3.0).abs() < 0.001, "{f}");
        // A finished layer counts whole.
        let _ = jobs_reducer(
            &mut s,
            JobsAction::Pulled(id, layer("a", "Pull complete", 0, 40_000_000)),
        );
        assert_eq!(s.job(id).unwrap().words, "Pulling mongo:8 · 70 of 120 MB");
        let _ = jobs_reducer(&mut s, JobsAction::Words(id, "Creating…".into()));
        assert_eq!(s.job(id).unwrap().line(), "Creating…");
        let _ = jobs_reducer(&mut s, JobsAction::Created(id, "c1".into()));
        let _ = jobs_reducer(&mut s, JobsAction::Words(id, "Starting…".into()));
        assert_eq!(s.job(id).unwrap().line(), "Starting…");
        let _ = jobs_reducer(&mut s, JobsAction::Succeeded(id, "Started mongo".into()));
        let j = s.job(id).unwrap();
        assert_eq!(j.phase, JobPhase::Done("Started mongo".into()));
        assert_eq!(j.line(), "Started mongo");
        assert!(!j.can_cancel());
        assert_eq!(s.running_total(), 0);
        // Late words do not change a finished row.
        let _ = jobs_reducer(&mut s, JobsAction::Words(id, "Starting…".into()));
        assert_eq!(s.job(id).unwrap().line(), "Started mongo");
    }

    #[test]
    fn jobs_s03_a_failure_says_why_and_offers_retry_and_edit() {
        let mut s = JobsState::default();
        let id = start(&mut s, container("mongo:8", "mongo", false));
        let _ = jobs_reducer(
            &mut s,
            JobsAction::Failed(
                id,
                DeskError::new(ErrorCode::CommandFailed, "no space left on device")
                    .with_recovery("Free some disk and try again"),
            ),
        );
        let j = s.job(id).unwrap();
        assert_eq!(
            j.phase,
            JobPhase::Failed("no space left on device. Free some disk and try again".into())
        );
        assert!(j.can_edit());
        assert!(!j.can_cancel());
        // Retry makes it run again from its first words.
        let _ = jobs_reducer(&mut s, JobsAction::Retry(id));
        let j = s.job(id).unwrap();
        assert!(j.is_running());
        assert_eq!(j.words, "Pulling mongo:8");
        // Retry on a row that is not failed does nothing.
        let _ = jobs_reducer(&mut s, JobsAction::Retry(id));
        assert!(s.job(id).unwrap().is_running());
    }

    #[test]
    fn jobs_s04_a_name_in_use_and_a_start_that_failed_have_their_own_words() {
        let mut s = JobsState::default();
        let id = start(&mut s, container("alpine", "web", true));
        let _ = jobs_reducer(
            &mut s,
            JobsAction::Failed(id, DeskError::new(ErrorCode::InUse, "conflict")),
        );
        assert_eq!(
            s.job(id).unwrap().line(),
            "A container named web already exists on default."
        );
        let id = start(&mut s, container("alpine", "db", true));
        let _ = jobs_reducer(&mut s, JobsAction::Created(id, "c2".into()));
        let _ = jobs_reducer(
            &mut s,
            JobsAction::Failed(
                id,
                DeskError::new(ErrorCode::CommandFailed, "port is already allocated"),
            ),
        );
        let j = s.job(id).unwrap();
        assert_eq!(
            j.line(),
            "db was created but did not start. port is already allocated"
        );
        // The container exists: nothing to edit, Retry starts it.
        assert!(!j.can_edit());
        let _ = jobs_reducer(&mut s, JobsAction::Retry(id));
        assert_eq!(s.job(id).unwrap().words, "Starting…");
    }

    #[test]
    fn jobs_s05_cancel_takes_a_running_row_away_and_dismiss_only_a_finished_one() {
        let mut s = JobsState::default();
        let id = start(
            &mut s,
            JobKind::PullImage {
                reference: "redis:7".into(),
            },
        );
        let _ = jobs_reducer(&mut s, JobsAction::Dismiss(id));
        assert!(s.job(id).is_some(), "a running row is not dismissed");
        let _ = jobs_reducer(&mut s, JobsAction::Cancel(id));
        assert!(s.job(id).is_none());
        // An engine that answers "cancelled" takes the row away too.
        let id = start(
            &mut s,
            JobKind::PullImage {
                reference: "redis:7".into(),
            },
        );
        let _ = jobs_reducer(
            &mut s,
            JobsAction::Failed(id, DeskError::cancelled("stopped")),
        );
        assert!(s.job(id).is_none());
        let id = start(
            &mut s,
            JobKind::PullImage {
                reference: "redis:7".into(),
            },
        );
        let _ = jobs_reducer(&mut s, JobsAction::Succeeded(id, "Pulled redis:7".into()));
        let _ = jobs_reducer(&mut s, JobsAction::Dismiss(id));
        assert!(s.job(id).is_none());
    }

    #[test]
    fn jobs_s06_each_page_counts_its_own_running_jobs() {
        let mut s = JobsState::default();
        start(
            &mut s,
            JobKind::PullImage {
                reference: "a".into(),
            },
        );
        start(
            &mut s,
            JobKind::PullImage {
                reference: "b".into(),
            },
        );
        start(&mut s, JobKind::NewVolume { name: "v".into() });
        let n = start(
            &mut s,
            JobKind::NewNetwork {
                spec: NetworkCreateSpec::new("n"),
            },
        );
        assert_eq!(s.running(JobPage::Images), 2);
        assert_eq!(s.running(JobPage::Volumes), 1);
        assert_eq!(s.running(JobPage::Networks), 1);
        assert_eq!(s.running(JobPage::Containers), 0);
        let _ = jobs_reducer(&mut s, JobsAction::Succeeded(n, "Created n".into()));
        assert_eq!(s.running(JobPage::Networks), 0);
        assert_eq!(s.running_total(), 3);
        assert_eq!(s.rows(JobPage::Images).len(), 2);
    }

    /// The store over the fake world: each kind of work runs to its end and the row says what was made.
    #[test]
    fn jobs_s07_the_work_of_each_kind_runs_against_the_engine_and_ends_done() {
        let clients = World::load("busy-20")
            .unwrap()
            .with_delay(Duration::ZERO)
            .clients();
        let deps = Deps::test().with_clients(clients).with_test_clock();
        let (jobs, exec) = Jobs::manual(deps);
        let go = |kind: JobKind| {
            jobs.send(JobsAction::Start {
                kind,
                target: target(),
                host_name: "default".into(),
            });
        };
        go(container("alpine:3.20", "fresh", true));
        go(JobKind::PullImage {
            reference: "redis:7".into(),
        });
        go(JobKind::NewVolume {
            name: "scratch".into(),
        });
        go(JobKind::NewNetwork {
            spec: NetworkCreateSpec::new("backend"),
        });
        // Nothing has run: all four are rows in progress.
        assert_eq!(jobs.state().running_total(), 4);
        // The fake engine answers from threads of its own: let the streams come in.
        for _ in 0..400 {
            exec.run_until_stalled();
            if jobs.state().running_total() == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let done: Vec<String> = jobs.state().jobs.iter().map(|j| j.line()).collect();
        assert_eq!(
            done,
            [
                "Started fresh",
                "Pulled redis:7",
                "Created scratch",
                "Created backend"
            ]
        );
        assert_eq!(jobs.state().running_total(), 0);
    }

    #[test]
    fn jobs_s08_a_finished_row_leaves_after_a_few_seconds() {
        let clients = World::load("busy-20")
            .unwrap()
            .with_delay(Duration::ZERO)
            .clients();
        let clock = Deps::test().with_clients(clients).with_test_clock();
        let test_clock = clock.test_clock();
        let (jobs, exec) = Jobs::manual(clock);
        jobs.send(JobsAction::Start {
            kind: JobKind::NewVolume {
                name: "scratch".into(),
            },
            target: target(),
            host_name: "default".into(),
        });
        exec.run_until_stalled();
        assert!(jobs.state().jobs[0].is_done());
        test_clock.advance(DONE_FOR + Duration::from_millis(1));
        exec.run_until_stalled();
        assert!(jobs.state().jobs.is_empty());
    }

    #[test]
    fn jobs_s09_a_watcher_hears_every_change_until_it_is_dropped() {
        let (jobs, _exec) = Jobs::manual(Deps::test());
        let rx = jobs.changes();
        jobs.send(JobsAction::Start {
            kind: JobKind::NewVolume { name: "v".into() },
            target: target(),
            host_name: "default".into(),
        });
        let seen = rx.try_recv().unwrap();
        assert_eq!(seen.jobs.len(), 1);
        drop(rx);
        // A dropped receiver is forgotten on the next change, with no panic.
        jobs.send(JobsAction::Dismiss(99));
        jobs.send(JobsAction::Dismiss(99));
    }
}
