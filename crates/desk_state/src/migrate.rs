// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! File > Migrate from Docker Desktop… (D-042, parity C17; the Rust twin of `Sources/FeatureMigrate`): find Docker Desktop, choose what to
//! copy and the machine, copy item by item with progress, Cancel between items, a result list. Docker Desktop is only read.
//!
//! Two parts, as `docs/rust-page-contract.md` ("Work that takes time") asks:
//!
//! * the **sheet** ([`MigrateState`], [`MigrateAction`], [`reduce`]): finding Docker Desktop, the machine and the three switches. Its Copy
//!   button sends the [`MigrateDelegate::Started`] delegate with the [`MigrationRequest`] and the host closes the sheet at once;
//! * the **run** ([`MigrationRun`]): the copy itself. It is part of the window's one [`crate::Jobs`] store (a [`crate::JobKind::Migrate`]),
//!   so the copy goes on while the person works elsewhere, has a row with Cancel and Details, and Details opens the sheet again on its
//!   steps and its result (Try Again copies the failed items only).
//!
//! The words are [`words`] (`MigrateWords.swift`).

use crate::images::fmt::size_text;
use crate::{Deps, Effect};
use desk_model::{
    ContainerRuntime, DeskError, DockerDesktopStatus, Machine, MachineStatus, MigrationInventory,
    MigrationItem, MigrationKind, MigrationOrigin, MigrationPlan, MigrationTargetNames,
    DOCKER_DESKTOP, DOCKER_DESKTOP_CONTEXT,
};
use std::collections::{BTreeMap, BTreeSet};

/// Where the sheet is.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Finding,
    NotInstalled,
    NotRunning,
    NoMachine,
    Reading,
    ReadFailed(String),
    Ready,
}

/// The choice sheet. (The copy has its own state, [`MigrationRun`], in the jobs.)
#[derive(Clone, Debug, PartialEq)]
pub struct MigrateState {
    pub phase: Phase,
    pub socket: Option<String>,
    pub inventory: Option<MigrationInventory>,
    /// Running Docker machines, the target first by default (the one docker uses, else default, else the first).
    pub machines: Vec<String>,
    pub machine: Option<String>,
    pub target_names: MigrationTargetNames,
    pub kinds: BTreeSet<MigrationKind>,
    /// The machine docker commands use, when it is a Colima one (the default target).
    pub docker_machine: Option<String>,
    /// The engines to copy from (ia-S68): Docker Desktop first, then OrbStack when it answers. The sheet offers a choice when there are
    /// two.
    pub sources: Vec<MigrationOrigin>,
    /// The one chosen, by name ("Docker Desktop", "OrbStack").
    pub source: Option<String>,
}

impl Default for MigrateState {
    fn default() -> Self {
        Self {
            phase: Phase::Finding,
            socket: None,
            inventory: None,
            machines: vec![],
            machine: None,
            target_names: MigrationTargetNames::default(),
            kinds: MigrationKind::ALL.into_iter().collect(),
            docker_machine: None,
            sources: vec![],
            source: None,
        }
    }
}

impl MigrateState {
    /// A sheet that starts on this source when it is found (Overview's card names the source it counted, ia-S68).
    pub fn preferring(source: Option<String>) -> Self {
        Self {
            source,
            ..Self::default()
        }
    }

    /// The source chosen.
    pub fn origin(&self) -> Option<&MigrationOrigin> {
        let name = self.source.as_ref()?;
        self.sources.iter().find(|o| &o.name == name)
    }

    /// The chosen source's name for the words: "Docker Desktop" until one is found.
    pub fn source_name(&self) -> &str {
        self.origin().map_or(DOCKER_DESKTOP, |o| o.name.as_str())
    }

    /// The sources' names when there is a choice (two or more).
    pub fn source_choices(&self) -> Vec<String> {
        if self.sources.len() < 2 {
            return vec![];
        }
        self.sources.iter().map(|o| o.name.clone()).collect()
    }

    /// The plan for the kinds chosen.
    pub fn plan(&self) -> MigrationPlan {
        MigrationPlan::make(
            &self.inventory.clone().unwrap_or_default(),
            &self.target_names,
            &self.kinds,
        )
    }

    /// The plan for one kind alone (its count and skips whether or not it is switched on).
    pub fn plan_of(&self, kind: MigrationKind) -> MigrationPlan {
        MigrationPlan::make(
            &self.inventory.clone().unwrap_or_default(),
            &self.target_names,
            &BTreeSet::from([kind]),
        )
    }

    pub fn can_copy(&self) -> bool {
        self.phase == Phase::Ready
            && self.machine.is_some()
            && !self.plan().items.is_empty()
            && self.disk_short().is_none()
    }

    /// The copy does not fit on the machine even with shared layers counted once: the line that says so, and Copy is off (ia-S59).
    /// None while the room is unknown.
    pub fn disk_short(&self) -> Option<String> {
        let free = self.target_names.free_bytes?;
        let needs = self.plan().least_bytes();
        let machine = self.machine.as_deref()?;
        (needs > free).then(|| words::disk_short(machine, needs, free))
    }

    /// The copy fits only if the images' shared layers take less room than their sizes add up to: a warning, Copy stays on (ia-S59).
    pub fn disk_tight(&self) -> Option<String> {
        let free = self.target_names.free_bytes?;
        let plan = self.plan();
        let machine = self.machine.as_deref()?;
        (plan.least_bytes() <= free && plan.total_bytes() > free)
            .then(|| words::disk_tight(machine, plan.total_bytes(), free))
    }

    /// Docker Desktop has nothing at all to copy.
    pub fn nothing_to_copy(&self) -> bool {
        self.phase == Phase::Ready && self.inventory.as_ref().is_some_and(|i| i.is_empty())
    }

    /// What Copy starts.
    pub fn request(&self) -> Option<MigrationRequest> {
        if !self.can_copy() {
            return None;
        }
        let plan = self.plan();
        let (source, context) = match self.origin() {
            Some(o) => (o.name.clone(), o.context.clone()),
            None => (DOCKER_DESKTOP.into(), DOCKER_DESKTOP_CONTEXT.into()),
        };
        Some(MigrationRequest {
            source,
            context,
            socket: self.socket.clone()?,
            machine: self.machine.clone()?,
            items: plan.items,
            skipped: plan.skipped,
        })
    }
}

/// What a press of Copy hands to the jobs: the plan fixed at that moment.
#[derive(Clone, Debug, PartialEq)]
pub struct MigrationRequest {
    /// "Docker Desktop" or "OrbStack" (the words of the row and the result).
    pub source: String,
    /// Its Docker context (how to go back).
    pub context: String,
    pub socket: String,
    pub machine: String,
    pub items: Vec<MigrationItem>,
    /// Skipped because the machine has the name already (listed in the result).
    pub skipped: Vec<MigrationItem>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MigrateAction {
    OnAppear,
    CheckAgainTapped,
    /// The engines to copy from (ia-S68); the chosen one's status follows as `Found`.
    SourcesFound(Vec<MigrationOrigin>),
    /// The person chose another source (when there are two).
    SourceSelected(String),
    Found(DockerDesktopStatus),
    MachinesLoaded {
        machines: Vec<Machine>,
        docker_machine: Option<String>,
    },
    InventoryLoaded(Result<MigrationInventory, DeskError>),
    MachineSelected(String),
    TargetNamesLoaded(String, Result<MigrationTargetNames, DeskError>),
    KindToggled(MigrationKind),
    CopyTapped,
    CancelTapped,
    Delegate(MigrateDelegate),
}

#[derive(Clone, Debug, PartialEq)]
pub enum MigrateDelegate {
    /// Close the sheet.
    Close,
    /// Copy was pressed: close the sheet and start the run in the jobs.
    Started(MigrationRequest),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelId {
    Load,
}

/// The reducer of the sheet.
pub fn reduce(state: &mut MigrateState, action: MigrateAction) -> Effect<MigrateAction> {
    use MigrateAction as A;
    match action {
        A::OnAppear | A::CheckAgainTapped => {
            state.phase = Phase::Finding;
            Effect::run_with("find Docker Desktop", |deps: Deps, send| async move {
                send.send(A::SourcesFound(deps.clients.migration.sources().await));
            })
            .cancellable(CancelId::Load, true)
        }
        A::SourcesFound(sources) => {
            state.sources = sources;
            // The one asked for (or chosen before) when it is there; else the first that answers; else the first (Docker Desktop, to
            // say it is not running).
            let keep = state.origin().is_some();
            if !keep {
                state.source = state
                    .sources
                    .iter()
                    .find(|o| o.running_socket().is_some())
                    .or(state.sources.first())
                    .map(|o| o.name.clone());
            }
            let status = state
                .origin()
                .map_or(DockerDesktopStatus::NotInstalled, |o| o.status.clone());
            Effect::send(A::Found(status))
        }
        A::SourceSelected(name) => {
            if state.source.as_ref() == Some(&name)
                || !state.sources.iter().any(|o| o.name == name)
                || matches!(state.phase, Phase::Finding)
            {
                return Effect::none();
            }
            state.source = Some(name);
            state.inventory = None;
            state.target_names = MigrationTargetNames::default();
            state.phase = Phase::Finding;
            let status = state
                .origin()
                .map_or(DockerDesktopStatus::NotInstalled, |o| o.status.clone());
            Effect::merge([
                Effect::cancel(CancelId::Load),
                Effect::send(A::Found(status)),
            ])
        }
        A::Found(DockerDesktopStatus::NotInstalled) => {
            state.phase = Phase::NotInstalled;
            Effect::none()
        }
        A::Found(DockerDesktopStatus::NotRunning { socket }) => {
            state.socket = Some(socket);
            state.phase = Phase::NotRunning;
            Effect::none()
        }
        A::Found(DockerDesktopStatus::Running { socket }) => {
            state.socket = Some(socket.clone());
            state.phase = Phase::Reading;
            Effect::run_with("read Docker Desktop", move |deps: Deps, send| async move {
                let machines = deps.clients.machines.list().await.unwrap_or_default();
                let current = deps
                    .clients
                    .system
                    .docker_contexts()
                    .await
                    .ok()
                    .and_then(|c| c.into_iter().find(|c| c.is_current))
                    .and_then(|c| crate::settings::machine_of_context(&c.name));
                send.send(A::MachinesLoaded {
                    machines,
                    docker_machine: current,
                });
                send.send(A::InventoryLoaded(
                    deps.clients.migration.inventory(&socket).await,
                ));
            })
            .cancellable(CancelId::Load, true)
        }
        A::MachinesLoaded {
            machines,
            docker_machine,
        } => {
            state.machines = machines
                .iter()
                .filter(|m| {
                    m.status == MachineStatus::Running && m.runtime == ContainerRuntime::Docker
                })
                .map(|m| m.name.clone())
                .collect();
            state.docker_machine = docker_machine.filter(|d| state.machines.contains(d));
            let keep = state
                .machine
                .as_ref()
                .is_some_and(|m| state.machines.contains(m));
            if !keep {
                state.machine = state.docker_machine.clone().or_else(|| {
                    if state.machines.iter().any(|m| m == "default") {
                        Some("default".into())
                    } else {
                        state.machines.first().cloned()
                    }
                });
            }
            Effect::none()
        }
        A::InventoryLoaded(Err(error)) => {
            state.phase = Phase::ReadFailed(error.message);
            Effect::none()
        }
        A::InventoryLoaded(Ok(inventory)) => {
            state.inventory = Some(inventory);
            match state.machine.clone() {
                None => {
                    state.phase = Phase::NoMachine;
                    Effect::none()
                }
                Some(machine) => load_names(machine),
            }
        }
        A::MachineSelected(name) => {
            if !matches!(state.phase, Phase::Ready | Phase::Reading)
                || !state.machines.contains(&name)
            {
                return Effect::none();
            }
            state.machine = Some(name.clone());
            state.phase = Phase::Reading;
            load_names(name)
        }
        A::TargetNamesLoaded(name, result) => {
            if state.machine.as_ref() != Some(&name) {
                return Effect::none();
            }
            match result {
                Ok(names) => {
                    state.target_names = names;
                    state.phase = Phase::Ready;
                }
                Err(error) => state.phase = Phase::ReadFailed(error.message),
            }
            Effect::none()
        }
        A::KindToggled(kind) => {
            if state.phase != Phase::Ready {
                return Effect::none();
            }
            if !state.kinds.remove(&kind) {
                state.kinds.insert(kind);
            }
            Effect::none()
        }
        A::CopyTapped => match state.request() {
            Some(request) => Effect::send(A::Delegate(MigrateDelegate::Started(request))),
            None => Effect::none(),
        },
        A::CancelTapped => Effect::merge([
            Effect::cancel(CancelId::Load),
            Effect::send(A::Delegate(MigrateDelegate::Close)),
        ]),
        A::Delegate(_) => Effect::none(),
    }
}

fn load_names(machine: String) -> Effect<MigrateAction> {
    Effect::run_with(
        "read the machine's names",
        move |deps: Deps, send| async move {
            let mut result = deps.clients.migration.target_names(&machine).await;
            if let Ok(names) = &mut result {
                if names.free_bytes.is_none() {
                    // The live client reads the room apart (ia-S59); unknown says nothing.
                    names.free_bytes = deps.clients.migration.free_bytes(&machine).await;
                }
            }
            send.send(MigrateAction::TargetNamesLoaded(machine, result));
        },
    )
    .cancellable(CancelId::Load, true)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The run

/// The outcome of one item.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Copied,
    Failed(String),
    NotCopied,
}

/// Where one step of the progress list stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    Waiting,
    Running,
    Done,
    Failed,
}

/// One line of the steps ("Copying images… 1 of 1 · 22 MB").
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub kind: MigrationKind,
    pub title: String,
    pub state: StepState,
}

/// The copy: what is copied, where it stands and how each item ended. Lives in the job (`Job::migration`); the jobs reducer calls these.
#[derive(Clone, Debug, PartialEq)]
pub struct MigrationRun {
    /// "Docker Desktop" or "OrbStack", and its Docker context (how to go back).
    pub source: String,
    pub context: String,
    pub machine: String,
    pub socket: String,
    /// In copy order (Try Again puts the failed ones last).
    pub items: Vec<MigrationItem>,
    pub skipped: Vec<MigrationItem>,
    pub index: usize,
    /// Bytes of the item under way.
    pub bytes: i64,
    pub outcomes: BTreeMap<String, Outcome>,
    pub cancel_requested: bool,
    /// The check after the copy, in words ("Checked: all 7 items are on default."), once it ran.
    pub checked: Option<String>,
}

impl MigrationRun {
    pub fn new(request: &MigrationRequest) -> Self {
        Self {
            source: request.source.clone(),
            context: request.context.clone(),
            machine: request.machine.clone(),
            socket: request.socket.clone(),
            items: request.items.clone(),
            skipped: request.skipped.clone(),
            index: 0,
            bytes: 0,
            outcomes: BTreeMap::new(),
            cancel_requested: false,
            checked: None,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.index >= self.items.len()
    }

    /// The item under way.
    pub fn current(&self) -> Option<&MigrationItem> {
        self.items.get(self.index)
    }

    pub fn items_of(&self, kind: MigrationKind) -> Vec<&MigrationItem> {
        self.items.iter().filter(|i| i.kind() == kind).collect()
    }

    pub fn failed_count(&self) -> usize {
        self.outcomes
            .values()
            .filter(|o| matches!(o, Outcome::Failed(_)))
            .count()
    }

    pub fn copied_count(&self) -> usize {
        self.outcomes
            .values()
            .filter(|o| **o == Outcome::Copied)
            .count()
    }

    pub fn was_cancelled(&self) -> bool {
        self.outcomes.values().any(|o| *o == Outcome::NotCopied)
    }

    /// Try Again: only the failed items copy again.
    pub fn can_retry(&self) -> bool {
        self.is_finished() && self.failed_count() > 0
    }

    /// The bytes of the item under way, as a bar (none when the item has no size or nothing moved yet).
    pub fn item_fraction(&self) -> Option<f64> {
        let size = self.current()?.size();
        (size > 0 && self.bytes > 0).then(|| (self.bytes as f64 / size as f64).min(1.0))
    }

    /// How far the whole copy is, for the row's bar: the items done, plus the part of the one under way.
    pub fn fraction(&self) -> f64 {
        if self.items.is_empty() {
            return 1.0;
        }
        let part = self.item_fraction().unwrap_or(0.0);
        ((self.index as f64 + part) / self.items.len() as f64).min(1.0)
    }

    pub fn progress(&mut self, bytes: i64) {
        if !self.is_finished() {
            self.bytes = bytes;
        }
    }

    /// The item under way ended: its outcome, then the next one; after Cancel the rest are marked not copied.
    pub fn item_finished(&mut self, result: Result<(), DeskError>) {
        let Some(item) = self.current().cloned() else {
            return;
        };
        let outcome = match result {
            Ok(()) => Outcome::Copied,
            Err(error) => Outcome::Failed(error.message),
        };
        self.outcomes.insert(item.id(), outcome);
        self.index += 1;
        self.bytes = 0;
        if self.cancel_requested {
            for rest in &self.items[self.index.min(self.items.len())..] {
                self.outcomes.insert(rest.id(), Outcome::NotCopied);
            }
            self.index = self.items.len();
        }
    }

    /// Cancel: the item under way finishes (a half-copied image or volume would be worse than a whole one), then the copy stops.
    pub fn request_cancel(&mut self) {
        if !self.is_finished() {
            self.cancel_requested = true;
        }
    }

    /// Try Again: the items already copied keep their place and outcome; the failed ones go last and copy again, in their order.
    pub fn retry_failed(&mut self) {
        if !self.can_retry() {
            return;
        }
        let (failed, kept): (Vec<MigrationItem>, Vec<MigrationItem>) = self
            .items
            .drain(..)
            .partition(|i| matches!(self.outcomes.get(&i.id()), Some(Outcome::Failed(_))));
        for item in &failed {
            self.outcomes.remove(&item.id());
        }
        self.index = kept.len();
        self.items = kept.into_iter().chain(failed).collect();
        self.bytes = 0;
        self.cancel_requested = false;
        self.checked = None;
    }

    /// The steps list: one line per kind that has items.
    pub fn steps(&self) -> Vec<Step> {
        MigrationKind::ALL
            .into_iter()
            .filter_map(|kind| {
                let items = self.items_of(kind);
                if items.is_empty() {
                    return None;
                }
                let first = self
                    .items
                    .iter()
                    .position(|i| i.kind() == kind)
                    .unwrap_or(0);
                let outcome = |i: &&MigrationItem| self.outcomes.get(&i.id());
                let finished = items.iter().filter(|i| outcome(i).is_some()).count();
                let failed = items
                    .iter()
                    .filter(|i| matches!(outcome(i), Some(Outcome::Failed(_))))
                    .count();
                let copied = items
                    .iter()
                    .filter(|i| outcome(i) == Some(&Outcome::Copied))
                    .count();
                let not_copied = items
                    .iter()
                    .any(|i| outcome(i) == Some(&Outcome::NotCopied));
                let state = if finished == items.len() {
                    if failed > 0 || not_copied {
                        StepState::Failed
                    } else {
                        StepState::Done
                    }
                } else if self.current().map(|c| c.kind()) == Some(kind) && !self.is_finished() {
                    StepState::Running
                } else if self.index > first && items.iter().all(|i| outcome(i).is_some()) {
                    // Not reached yet (or a failed item waiting for Try Again).
                    StepState::Failed
                } else {
                    StepState::Waiting
                };
                let done = items
                    .iter()
                    .filter(|i| matches!(outcome(i), Some(Outcome::Copied | Outcome::Failed(_))))
                    .count();
                Some(Step {
                    kind,
                    title: words::step_title(kind, state, done, items.len(), copied, self.bytes),
                    state,
                })
            })
            .collect()
    }

    /// The failed items in plain words (the result's list), in copy order.
    pub fn failures(&self) -> Vec<words::Failure> {
        self.items
            .iter()
            .filter_map(|item| match self.outcomes.get(&item.id()) {
                Some(Outcome::Failed(message)) => Some(words::failure(
                    &item.name(),
                    item.kind(),
                    message,
                    &self.machine,
                )),
                _ => None,
            })
            .collect()
    }

    pub fn not_copied(&self) -> Vec<String> {
        self.items
            .iter()
            .filter(|i| self.outcomes.get(&i.id()) == Some(&Outcome::NotCopied))
            .map(|i| i.name())
            .collect()
    }

    /// The row's progress words while it runs.
    pub fn running_words(&self) -> String {
        if self.cancel_requested {
            return words::STOPPING.into();
        }
        match self.steps().iter().find(|s| s.state == StepState::Running) {
            Some(step) => step.title.clone(),
            None => words::copying_title(&self.machine),
        }
    }

    /// The check after the copy (ia-S60): which copied items the machine now has, read back from it.
    pub fn check(&self, names: &MigrationTargetNames) -> (usize, Vec<String>) {
        let mut found = 0;
        let mut missing = vec![];
        for item in self
            .items
            .iter()
            .filter(|i| self.outcomes.get(&i.id()) == Some(&Outcome::Copied))
        {
            let there = match &item.source {
                desk_model::MigrationSource::Image(im) => {
                    im.tags.is_empty() || im.tags.iter().any(|t| names.image_tags.contains(t))
                }
                desk_model::MigrationSource::Volume(v) => names.volumes.contains(&v.name),
                desk_model::MigrationSource::Container(c) => names.containers.contains(&c.name),
            };
            if there {
                found += 1;
            } else {
                missing.push(item.name());
            }
        }
        (found, missing)
    }

    /// The row's last words: the result title and line.
    pub fn result_words(&self) -> String {
        format!(
            "{}. {}",
            words::result_title(&self.machine, self.failed_count(), self.was_cancelled()),
            words::result_line(self.copied_count(), self.items.len())
        )
    }
}

/// Every sentence of Migrate from Docker Desktop (`MigrateWords.swift`: plain, short, sentence case, each sentence ends with a stop; a
/// machine name keeps its case; Docker Desktop's context name is never printed).
pub mod words {
    use super::{size_text, MigrationKind, MigrationPlan, StepState};

    pub const TITLE: &str = "Migrate from Docker Desktop";
    pub const MESSAGE: &str = "Copies images, volumes and containers from Docker Desktop to a Colima machine. Nothing in Docker Desktop is changed or deleted.";
    pub const HELP_URL: &str = "https://github.com/abiosoft/colima/blob/main/docs/FAQ.md";
    pub const FINDING: &str = "Looking for Docker Desktop…";
    pub const READING: &str = "Reading what Docker Desktop has…";
    pub const NOT_INSTALLED_TITLE: &str = "Docker Desktop is not installed";
    pub const NOT_INSTALLED_LINE: &str = "There is no Docker Desktop on this Mac to copy from.";
    pub const NOT_RUNNING_TITLE: &str = "Docker Desktop is not running";
    pub const NOT_RUNNING_LINE: &str = "Open Docker Desktop, then Check Again.";
    pub const NO_MACHINE_TITLE: &str = "No Colima machine is running";
    pub const NO_MACHINE_LINE: &str = "Start a machine in Machines, then Check Again.";
    pub const READ_FAILED_TITLE: &str = "Couldn't read Docker Desktop";
    pub const NOTHING_TITLE: &str = "Docker Desktop has nothing to copy";
    pub const NOTHING_LINE: &str = "It has no images, volumes or containers.";
    pub const CHECK_AGAIN: &str = "Check Again";
    pub const COPY_INTO: &str = "Copy into";
    pub const COPY: &str = "Copy";
    pub const CANCEL: &str = "Cancel";
    pub const DONE: &str = "Done";
    pub const TRY_AGAIN: &str = "Try Again";
    pub const DETAILS: &str = "Details";
    pub const HIDE_DETAILS: &str = "Hide Details";
    pub const STOPPING: &str = "Stopping after this item…";
    pub const UNTOUCHED: &str =
        "Docker Desktop is only read. Its images, volumes and containers stay as they are.";
    /// How to go back (ia-S60): nothing was deleted, so the docker command can point at Docker Desktop again.
    pub const GO_BACK: &str =
        "To go back, run docker context use desktop-linux. Docker Desktop still has everything.";
    pub const CHECKING: &str = "Checking what arrived…";

    // The words that name the source (ia-S68): the constants above are Docker Desktop's.

    /// "Migrate from OrbStack".
    pub fn title(source: &str) -> String {
        format!("Migrate from {source}")
    }

    pub fn message(source: &str) -> String {
        format!("Copies images, volumes and containers from {source} to a Colima machine. Nothing in {source} is changed or deleted.")
    }

    pub fn reading(source: &str) -> String {
        format!("Reading what {source} has…")
    }

    pub fn read_failed_title(source: &str) -> String {
        format!("Couldn't read {source}")
    }

    pub fn nothing_title(source: &str) -> String {
        format!("{source} has nothing to copy")
    }

    pub fn untouched(source: &str) -> String {
        format!("{source} is only read. Its images, volumes and containers stay as they are.")
    }

    /// "To go back, run docker context use orbstack. OrbStack still has everything."
    pub fn go_back(source: &str, context: &str) -> String {
        format!("To go back, run docker context use {context}. {source} still has everything.")
    }

    /// The chooser's label when there are two sources.
    pub const COPY_FROM: &str = "Copy from";

    /// "Not enough room on default: the copy needs 734 MB and the machine has 200 MB free. Free some room or copy fewer kinds."
    pub fn disk_short(machine: &str, needs: i64, free: i64) -> String {
        format!(
            "Not enough room on {machine}: the copy needs {} and the machine has {} free. Free some room or copy fewer kinds.",
            size_text(needs),
            size_text(free)
        )
    }

    /// "The copy may need up to 11 GB on default, which has 4 GB free. Images that share layers take less room."
    pub fn disk_tight(machine: &str, total: i64, free: i64) -> String {
        format!(
            "The copy may need up to {} on {machine}, which has {} free. Images that share layers take less room.",
            size_text(total),
            size_text(free)
        )
    }

    /// "Checked: all 7 items are on default." / "Checked: 6 of 7 items are on default. Not found: uploads."
    pub fn checked(machine: &str, found: usize, copied: usize, missing: &[String]) -> String {
        let items = if copied == 1 { "item is" } else { "items are" };
        if missing.is_empty() {
            if copied == 1 {
                format!("Checked: the item is on {machine}.")
            } else {
                format!("Checked: all {copied} {items} on {machine}.")
            }
        } else {
            format!(
                "Checked: {found} of {copied} {items} on {machine}. Not found: {}.",
                missing.join(", ")
            )
        }
    }
    /// The row's name while a copy runs or has ended.
    pub const ROW_TITLE: &str = "Migrate from Docker Desktop";

    pub fn kind_title(kind: MigrationKind) -> &'static str {
        match kind {
            MigrationKind::Images => "Images",
            MigrationKind::Volumes => "Volumes",
            MigrationKind::Containers => "Containers",
        }
    }

    fn noun(kind: MigrationKind, count: usize) -> &'static str {
        match (kind, count == 1) {
            (MigrationKind::Images, true) => "image",
            (MigrationKind::Images, false) => "images",
            (MigrationKind::Volumes, true) => "volume",
            (MigrationKind::Volumes, false) => "volumes",
            (MigrationKind::Containers, true) => "container",
            (MigrationKind::Containers, false) => "containers",
        }
    }

    fn counted(kind: MigrationKind, count: usize) -> String {
        format!("{count} {}", noun(kind, count))
    }

    /// The line under a kind's switch: "4 images · 734 MB, with their tags.", "2 volumes · 57 MB, with their data.",
    /// "3 containers, made stopped, on their networks."; with skips: "… 2 already on default."
    pub fn kind_line(
        kind: MigrationKind,
        plan: &MigrationPlan,
        skipped: usize,
        machine: &str,
    ) -> String {
        let count = plan.count(kind);
        let mut line = match kind {
            MigrationKind::Images => format!(
                "{} · {}, with their tags.",
                counted(kind, count),
                size_text(plan.bytes(kind))
            ),
            MigrationKind::Volumes => format!(
                "{} · {}, with their data.",
                counted(kind, count),
                size_text(plan.bytes(kind))
            ),
            MigrationKind::Containers => {
                format!("{}, made stopped, on their networks.", counted(kind, count))
            }
        };
        if skipped > 0 {
            line.push_str(&format!(" {skipped} already on {machine}."));
        }
        line
    }

    /// "Already on default, so skipped: nginx:1.27, postgres:16."
    pub fn skipped(names: &[String], machine: &str) -> String {
        format!("Already on {machine}, so skipped: {}.", names.join(", "))
    }

    pub fn copying_title(machine: &str) -> String {
        format!("Copying to {machine}")
    }

    /// Step words: waiting ("Copy 1 image"), running ("Copying images… 1 of 1 · 22 MB"), done or failed ("1 image copied", "1 of 2 volumes
    /// copied"). `done` is the items that ended (copied or failed), `copied` the ones that arrived.
    pub fn step_title(
        kind: MigrationKind,
        state: StepState,
        done: usize,
        total: usize,
        copied: usize,
        bytes: i64,
    ) -> String {
        match state {
            StepState::Waiting => match kind {
                MigrationKind::Containers => format!("Create {}", counted(kind, total)),
                _ => format!("Copy {}", counted(kind, total)),
            },
            StepState::Running => {
                let amount = if bytes > 0 {
                    format!(" · {}", size_text(bytes))
                } else {
                    String::new()
                };
                match kind {
                    MigrationKind::Images => {
                        format!("Copying images… {} of {total}{amount}", done + 1)
                    }
                    MigrationKind::Volumes => {
                        format!("Copying volumes… {} of {total}{amount}", done + 1)
                    }
                    MigrationKind::Containers => {
                        format!("Creating containers… {} of {total}", done + 1)
                    }
                }
            }
            StepState::Done | StepState::Failed => {
                let verb = if kind == MigrationKind::Containers {
                    "created"
                } else {
                    "copied"
                };
                if copied == total {
                    format!("{} {verb}", counted(kind, total))
                } else {
                    format!("{copied} of {} {verb}", counted(kind, total))
                }
            }
        }
    }

    /// The footer total: "item 3 of 7".
    pub fn total(index: usize, count: usize) -> String {
        format!("item {} of {count}", (index + 1).min(count))
    }

    pub fn result_title(machine: &str, failed: usize, cancelled: bool) -> String {
        if cancelled {
            return format!("Stopped copying to {machine}");
        }
        if failed == 0 {
            format!("Copied to {machine}")
        } else {
            format!("Copied to {machine}, with problems")
        }
    }

    /// "7 items copied. They are on the Containers, Images and Volumes pages." / "5 of 7 items copied."
    pub fn result_line(copied: usize, total: usize) -> String {
        let items = if total == 1 { "item" } else { "items" };
        if copied == total {
            format!("{total} {items} copied. They are on the Containers, Images and Volumes pages.")
        } else {
            format!("{copied} of {total} {items} copied.")
        }
    }

    /// A failed item in plain words: the cause and what to do, from Docker's message; the message itself goes under Details.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Failure {
        /// "uploads was not copied: a file in it is too large for the copy, or changed while it was copied."
        pub line: String,
        /// "Stop the containers that use it in Docker Desktop, then Try Again."
        pub what_to_do: String,
        /// Docker's own words, as written.
        pub details: String,
    }

    /// The common failures named; any other keeps Docker's message as the cause.
    pub fn failure(name: &str, kind: MigrationKind, message: &str, machine: &str) -> Failure {
        let verb = if kind == MigrationKind::Containers {
            "was not created"
        } else {
            "was not copied"
        };
        let lower = message.to_lowercase();
        let noun = match kind {
            MigrationKind::Images => "an image",
            MigrationKind::Volumes => "a volume",
            MigrationKind::Containers => "a container",
        };
        let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
        let (cause, todo) = if has(&["no space left"]) {
            (
                format!("{machine}'s disk is full."),
                format!("Free space on {machine} (delete images or volumes you no longer need) or give it a bigger disk in Machines, then Try Again."),
            )
        } else if has(&["write too long", "file too large", "too large"]) {
            (
                "a file in it is too large for the copy, or changed while it was copied."
                    .to_string(),
                "Stop the containers that use it in Docker Desktop, then Try Again.".to_string(),
            )
        } else if has(&[
            "cannot connect to the docker daemon",
            "connection refused",
            "docker desktop is not running",
            "broken pipe",
            "connection reset",
            "unexpected eof",
        ]) {
            (
                "Docker Desktop stopped during the copy.".to_string(),
                "Open Docker Desktop, then Try Again.".to_string(),
            )
        } else if has(&["already in use", "already exists", "conflict"]) {
            (
                format!("{machine} already has {noun} named {name}."),
                format!("Rename or delete it on {machine}, then Try Again."),
            )
        } else {
            let reason = if message.ends_with('.') {
                message.to_string()
            } else {
                format!("{message}.")
            };
            return Failure {
                line: format!("{name} {verb}: {reason}"),
                what_to_do: "Try Again; if it fails again, copy it by hand with docker.".into(),
                details: message.into(),
            };
        };
        Failure {
            line: format!("{name} {verb}: {cause}"),
            what_to_do: todo,
            details: message.into(),
        }
    }

    pub fn not_copied(names: &[String]) -> String {
        format!("Not copied, as you stopped: {}.", names.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Deps, Exhaustivity, Reduce, TcaStore};
    use desk_fakes::World;
    use desk_model::{MigrationContainer, MigrationImage, MigrationSource, MigrationVolume};

    fn store(world: &str) -> TcaStore<MigrateState, MigrateAction> {
        let world = World::load(world).unwrap();
        TcaStore::with_reducer(
            MigrateState::default(),
            Reduce::new(reduce),
            Deps::test().with_clients(world.clients()),
        )
    }

    fn images() -> Vec<MigrationItem> {
        vec![MigrationItem::new(MigrationSource::Image(MigrationImage {
            id: "sha256:a3".into(),
            tags: vec!["acme/store-api:1.4".into()],
            size: 96 << 20,
            shared: 0,
        }))]
    }

    fn volume(name: &str) -> MigrationItem {
        MigrationItem::new(MigrationSource::Volume(MigrationVolume {
            name: name.into(),
            size: 3 << 20,
            labels: Default::default(),
        }))
    }

    fn container(name: &str) -> MigrationItem {
        MigrationItem::new(MigrationSource::Container(MigrationContainer {
            id: format!("id-{name}"),
            name: name.into(),
            image: "nginx:1.27".into(),
            project: None,
            bind_paths: vec![],
            volumes: vec![],
            networks: vec![],
        }))
    }

    fn run_of(items: Vec<MigrationItem>) -> MigrationRun {
        MigrationRun::new(&MigrationRequest {
            source: "Docker Desktop".into(),
            context: "desktop-linux".into(),
            socket: "/tmp/docker.sock".into(),
            machine: "default".into(),
            items,
            skipped: vec![],
        })
    }

    #[test]
    fn case_mig_01_not_installed_and_not_running_say_so_and_check_again_looks_again() {
        let mut store = store("busy-20");
        store.send(MigrateAction::OnAppear, |_| {});
        store.receive(MigrateAction::SourcesFound(vec![]), |_| {});
        store.receive(
            MigrateAction::Found(DockerDesktopStatus::NotInstalled),
            |s| s.phase = Phase::NotInstalled,
        );
        store.finish();

        let mut store = self::store("migrate-not-running");
        store.send(MigrateAction::OnAppear, |_| {});
        let stopped = MigrationOrigin::docker_desktop(DockerDesktopStatus::NotRunning {
            socket: desk_fakes_socket(),
        });
        store.receive(MigrateAction::SourcesFound(vec![stopped.clone()]), |s| {
            s.sources = vec![stopped.clone()];
            s.source = Some("Docker Desktop".into());
        });
        store.receive_where(
            |a| {
                matches!(
                    a,
                    MigrateAction::Found(DockerDesktopStatus::NotRunning { .. })
                )
            },
            |s| {
                s.phase = Phase::NotRunning;
                s.socket = Some(desk_fakes_socket());
            },
        );
        store.finish();
    }

    fn desk_fakes_socket() -> String {
        "/tmp/colima-desk-fake/docker-desktop/docker.sock".into()
    }

    #[test]
    fn case_mig_02_the_machine_is_the_one_docker_uses_else_default_else_the_first() {
        let mut state = MigrateState::default();
        let machine = |name: &str, status, runtime| Machine {
            name: name.into(),
            status,
            runtime,
            ..World::load("busy-20")
                .map(|w| block_on(w.clients().machines.list()).unwrap().remove(0))
                .unwrap()
        };
        let machines = vec![
            machine("work", MachineStatus::Running, ContainerRuntime::Docker),
            machine("default", MachineStatus::Running, ContainerRuntime::Docker),
            machine("old", MachineStatus::Stopped, ContainerRuntime::Docker),
            machine(
                "containerd",
                MachineStatus::Running,
                ContainerRuntime::Containerd,
            ),
        ];
        // Docker uses `work`: it is the target.
        let _ = reduce(
            &mut state,
            MigrateAction::MachinesLoaded {
                machines: machines.clone(),
                docker_machine: Some("work".into()),
            },
        );
        assert_eq!(state.machines, ["work", "default"]);
        assert_eq!(state.machine.as_deref(), Some("work"));
        // Docker uses none of them: `default`.
        let mut state = MigrateState::default();
        let _ = reduce(
            &mut state,
            MigrateAction::MachinesLoaded {
                machines: machines.clone(),
                docker_machine: None,
            },
        );
        assert_eq!(state.machine.as_deref(), Some("default"));
        // No `default` either: the first.
        let mut state = MigrateState::default();
        let _ = reduce(
            &mut state,
            MigrateAction::MachinesLoaded {
                machines: vec![machines[0].clone()],
                docker_machine: None,
            },
        );
        assert_eq!(state.machine.as_deref(), Some("work"));
        // None running: no machine, and the inventory then says so.
        let mut state = MigrateState::default();
        let _ = reduce(
            &mut state,
            MigrateAction::MachinesLoaded {
                machines: vec![machines[2].clone()],
                docker_machine: None,
            },
        );
        assert_eq!(state.machine, None);
        let _ = reduce(
            &mut state,
            MigrateAction::InventoryLoaded(Ok(MigrationInventory::default())),
        );
        assert_eq!(state.phase, Phase::NoMachine);
    }

    fn block_on<T>(f: impl std::future::Future<Output = T>) -> T {
        futures_lite::future::block_on(f)
    }

    #[test]
    fn case_mig_03_choose_reads_docker_desktop_then_the_names_and_the_switches_change_the_plan() {
        let mut store = store("migrate");
        store.exhaustivity(Exhaustivity::Off);
        store.send(MigrateAction::OnAppear, |_| {});
        store.skip_received();
        let state = store.state();
        assert_eq!(state.phase, Phase::Ready);
        assert_eq!(state.machine.as_deref(), Some("default"));
        // Three of the four images are on default already.
        assert_eq!(state.plan().count(MigrationKind::Images), 1);
        assert_eq!(state.plan().skipped.len(), 3);
        assert!(state.can_copy());
        // Every switch is on; one off leaves its items out.
        store.send(MigrateAction::KindToggled(MigrationKind::Images), |_| {});
        assert_eq!(store.state().plan().count(MigrationKind::Images), 0);
        assert!(store.state().can_copy());
        for kind in [MigrationKind::Volumes, MigrationKind::Containers] {
            store.send(MigrateAction::KindToggled(kind), |_| {});
        }
        // Nothing to copy: Copy is off.
        assert!(!store.state().can_copy());
        store.send(MigrateAction::CopyTapped, |_| {});
        store.skip_received();
        assert!(store.state().plan().items.is_empty());
    }

    #[test]
    fn case_mig_03_copy_hands_the_plan_to_the_host_and_cancel_closes() {
        let mut store = store("migrate");
        store.exhaustivity(Exhaustivity::Off);
        store.send(MigrateAction::OnAppear, |_| {});
        store.skip_received();
        let expected = store.state().request().unwrap();
        assert_eq!(expected.machine, "default");
        assert_eq!(expected.items.len(), 6);
        assert_eq!(expected.skipped.len(), 3);
        store.send(MigrateAction::CopyTapped, |_| {});
        store.receive(
            MigrateAction::Delegate(MigrateDelegate::Started(expected)),
            |_| {},
        );
        store.send(MigrateAction::CancelTapped, |_| {});
        store.receive(MigrateAction::Delegate(MigrateDelegate::Close), |_| {});
    }

    #[test]
    fn case_mig_03_a_machine_that_cannot_be_read_says_why_and_a_stale_answer_is_ignored() {
        let mut state = MigrateState {
            phase: Phase::Reading,
            machine: Some("default".into()),
            machines: vec!["default".into(), "work".into()],
            ..MigrateState::default()
        };
        // The answer of a machine that is no longer chosen does not count.
        let _ = reduce(
            &mut state,
            MigrateAction::TargetNamesLoaded("work".into(), Ok(MigrationTargetNames::default())),
        );
        assert_eq!(state.phase, Phase::Reading);
        let _ = reduce(
            &mut state,
            MigrateAction::TargetNamesLoaded(
                "default".into(),
                Err(DeskError::new(
                    desk_model::ErrorCode::MachineNotRunning,
                    "default is not running",
                )),
            ),
        );
        assert_eq!(
            state.phase,
            Phase::ReadFailed("default is not running".into())
        );
        // Switches do nothing while the sheet is not ready.
        let _ = reduce(
            &mut state,
            MigrateAction::KindToggled(MigrationKind::Images),
        );
        assert_eq!(state.kinds.len(), 3);
    }

    #[test]
    fn case_mig_04_the_steps_follow_the_copy_item_by_item() {
        let mut run = run_of(vec![
            images().remove(0),
            volume("uploads"),
            container("web"),
        ]);
        let titles = |run: &MigrationRun| -> Vec<String> {
            run.steps().into_iter().map(|s| s.title).collect()
        };
        // The first item is under way at once; the others wait.
        assert_eq!(
            titles(&run),
            [
                "Copying images… 1 of 1",
                "Copy 1 volume",
                "Create 1 container"
            ]
        );
        run.progress(22 << 20);
        assert_eq!(
            titles(&run),
            [
                "Copying images… 1 of 1 · 23.1 MB",
                "Copy 1 volume",
                "Create 1 container"
            ]
        );
        assert!(run.item_fraction().unwrap() < 0.3);
        run.item_finished(Ok(()));
        assert_eq!(run.bytes, 0);
        assert_eq!(
            titles(&run),
            [
                "1 image copied",
                "Copying volumes… 1 of 1",
                "Create 1 container"
            ]
        );
        run.item_finished(Ok(()));
        run.item_finished(Ok(()));
        assert!(run.is_finished());
        assert_eq!(
            titles(&run),
            ["1 image copied", "1 volume copied", "1 container created"]
        );
        assert!(run.steps().iter().all(|s| s.state == StepState::Done));
        assert_eq!(run.copied_count(), 3);
        assert_eq!(run.fraction(), 1.0);
    }

    #[test]
    fn case_mig_05_cancel_lets_the_item_under_way_finish_and_lists_the_rest() {
        let mut run = run_of(vec![
            images().remove(0),
            volume("a"),
            volume("b"),
            container("web"),
        ]);
        run.request_cancel();
        assert_eq!(run.running_words(), "Stopping after this item…");
        run.item_finished(Ok(()));
        assert!(run.is_finished());
        assert!(run.was_cancelled());
        assert_eq!(run.not_copied(), ["a", "b", "web"]);
        assert_eq!(run.outcomes["images/acme/store-api:1.4"], Outcome::Copied);
        assert_eq!(
            words::result_title("default", 0, true),
            "Stopped copying to default"
        );
        assert_eq!(
            words::not_copied(&run.not_copied()),
            "Not copied, as you stopped: a, b, web."
        );
        // Nothing failed, so there is nothing to Try Again.
        assert!(!run.can_retry());
        // The steps say how many arrived of each kind (never a negative count).
        let steps: Vec<String> = run.steps().into_iter().map(|s| s.title).collect();
        assert_eq!(
            steps,
            [
                "1 image copied",
                "0 of 2 volumes copied",
                "0 of 1 container created"
            ]
        );
    }

    #[test]
    fn case_mig_06_one_failure_goes_on_with_the_rest_and_is_told_in_plain_words() {
        let mut run = run_of(vec![volume("uploads"), volume("cache"), container("web")]);
        run.item_finished(Err(DeskError::new(
            desk_model::ErrorCode::CommandFailed,
            "archive/tar: write too long",
        )));
        run.item_finished(Ok(()));
        run.item_finished(Ok(()));
        assert!(run.is_finished());
        assert_eq!(run.failed_count(), 1);
        assert_eq!(run.copied_count(), 2);
        assert_eq!(run.steps()[0].title, "1 of 2 volumes copied");
        assert_eq!(run.steps()[0].state, StepState::Failed);
        assert_eq!(
            words::result_title("default", run.failed_count(), false),
            "Copied to default, with problems"
        );
        assert_eq!(words::result_line(2, 3), "2 of 3 items copied.");
        let failures = run.failures();
        assert_eq!(failures.len(), 1);
        assert_eq!(
            failures[0].line,
            "uploads was not copied: a file in it is too large for the copy, or changed while it was copied."
        );
        assert_eq!(
            failures[0].what_to_do,
            "Stop the containers that use it in Docker Desktop, then Try Again."
        );
        // Docker's own words stay under Details.
        assert_eq!(failures[0].details, "archive/tar: write too long");
        assert!(run.can_retry());
    }

    #[test]
    fn case_mig_09_a_failed_item_names_its_cause_and_what_to_do() {
        let say = |message: &str, kind| words::failure("uploads", kind, message, "default");
        let full = say(
            "write /var/lib: no space left on device",
            MigrationKind::Volumes,
        );
        assert_eq!(full.line, "uploads was not copied: default's disk is full.");
        assert!(full.what_to_do.starts_with("Free space on default"));
        let stopped = say(
            "Cannot connect to the Docker daemon at unix:///x",
            MigrationKind::Images,
        );
        assert_eq!(
            stopped.line,
            "uploads was not copied: Docker Desktop stopped during the copy."
        );
        assert_eq!(stopped.what_to_do, "Open Docker Desktop, then Try Again.");
        let taken = say(
            "Conflict. The container name is already in use",
            MigrationKind::Containers,
        );
        assert_eq!(
            taken.line,
            "uploads was not created: default already has a container named uploads."
        );
        assert_eq!(
            taken.what_to_do,
            "Rename or delete it on default, then Try Again."
        );
        // Anything else keeps Docker's message as the cause.
        let other = say("manifest unknown", MigrationKind::Images);
        assert_eq!(other.line, "uploads was not copied: manifest unknown.");
        assert_eq!(
            other.what_to_do,
            "Try Again; if it fails again, copy it by hand with docker."
        );
        assert_eq!(other.details, "manifest unknown");
    }

    #[test]
    fn case_mig_10_try_again_copies_only_the_failed_items_and_keeps_the_copied_ones() {
        let mut run = run_of(vec![volume("uploads"), volume("cache"), container("web")]);
        let boom = || DeskError::new(desk_model::ErrorCode::CommandFailed, "boom");
        run.item_finished(Err(boom()));
        run.item_finished(Ok(()));
        run.item_finished(Ok(()));
        assert!(run.can_retry());
        run.retry_failed();
        // The failed one goes last and is the one under way; the copied ones keep their outcome.
        let names: Vec<String> = run.items.iter().map(|i| i.name()).collect();
        assert_eq!(names, ["cache", "web", "uploads"]);
        assert_eq!(run.index, 2);
        assert_eq!(run.current().unwrap().name(), "uploads");
        assert_eq!(run.copied_count(), 2);
        assert_eq!(run.failed_count(), 0);
        assert!(!run.is_finished());
        run.item_finished(Ok(()));
        assert!(run.is_finished());
        assert_eq!(run.copied_count(), 3);
        assert!(!run.can_retry());
        assert_eq!(
            words::result_title("default", 0, false),
            "Copied to default"
        );
        // A second try with nothing failed does nothing.
        let before = run.clone();
        run.retry_failed();
        assert_eq!(run, before);
    }

    #[test]
    fn case_mig_07_the_words_of_the_sheet() {
        let state = {
            let mut state = MigrateState {
                phase: Phase::Ready,
                machine: Some("default".into()),
                inventory: Some(MigrationInventory {
                    images: vec![MigrationImage {
                        id: "sha256:1".into(),
                        tags: vec!["acme/store-api:1.4".into()],
                        size: 96 << 20,
                        shared: 0,
                    }],
                    volumes: vec![
                        MigrationVolume {
                            name: "store_db-data".into(),
                            size: 54 << 20,
                            labels: Default::default(),
                        },
                        MigrationVolume {
                            name: "uploads".into(),
                            size: 3 << 20,
                            labels: Default::default(),
                        },
                    ],
                    containers: vec![],
                }),
                ..MigrateState::default()
            };
            state.target_names.volumes.insert("uploads".into());
            state
        };
        assert_eq!(
            words::kind_line(
                MigrationKind::Images,
                &state.plan_of(MigrationKind::Images),
                0,
                "default"
            ),
            "1 image · 100.7 MB, with their tags."
        );
        let volumes = state.plan_of(MigrationKind::Volumes);
        assert_eq!(
            words::kind_line(
                MigrationKind::Volumes,
                &volumes,
                volumes.skipped.len(),
                "default"
            ),
            "1 volume · 56.6 MB, with their data. 1 already on default."
        );
        assert_eq!(
            words::kind_line(
                MigrationKind::Containers,
                &MigrationPlan::default(),
                0,
                "default"
            ),
            "0 containers, made stopped, on their networks."
        );
        assert_eq!(
            words::skipped(&["nginx:1.27".into(), "postgres:16".into()], "default"),
            "Already on default, so skipped: nginx:1.27, postgres:16."
        );
        assert_eq!(words::total(0, 6), "item 1 of 6");
        assert_eq!(words::total(9, 6), "item 6 of 6");
        assert_eq!(
            words::result_line(7, 7),
            "7 items copied. They are on the Containers, Images and Volumes pages."
        );
        assert!(words::result_line(1, 1).starts_with("1 item copied."));
    }
}
