// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Machines page's state, actions and reducer (twin of `Sources/FeatureMachines`: `MachinesFeature`, `MachineDetailFeature`,
//! `MachineSheetFeature` and `MachineFlags`). Specs: `docs/spec-machines.md`, `docs/spec-machines-sheet.md`.
//!
//! * The page is one reducer; the New/Edit sheet is `Presents<SheetState>` with its own reducer (`.presents`), the delete question is
//!   `Presents<DeleteState>`, the selected target is `Shared`, a jump to Containers goes through `deps.navigator`, and the page tells
//!   the shell whether Colima exists with `Delegate::ColimaAvailable`.
//! * Every stream (operations, usage, terminal) has a typed `CancelID` and stops with `OnDisappear`.

use crate::app::Page;
use crate::compose::{PresentationAction, Presents, Reduce, Reducer, ReducerExt};
use crate::deps::NavigationRequest;
use crate::jobs::{finished_ids, Job, JobId, JobKind, JobPage, Jobs, JobsAction, JobsState};
use crate::{case_path, Effect, Shared};
use desk_model::*;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

// ---- plain words -----------------------------------------------------------------------------------------------------------------

pub const DEFAULT_NEXT_STEP: &str = "Check the machine’s Logs tab, then try again.";
pub const NAME_PROBLEM: &str = "Use lower case letters, digits and dashes only.";
pub const NAME_TAKEN: &str = "A machine with this name exists.";
pub const NAME_RESERVED: &str = "This name is reserved by Colima.";
pub const GIB: i64 = 1 << 30;

/// Colima's message in plain words: not its raw log line (`time=… level=fatal msg="…"`), then a next step.
pub fn failure_text(error: &DeskError) -> String {
    let raw = error.message.trim();
    let message = match raw.find("msg=") {
        Some(i) if raw.contains("level=") => raw[i + 4..].trim().trim_matches('"').to_string(),
        _ => raw.to_string(),
    };
    let message = message.trim_end_matches('.').to_string();
    let next = error
        .recovery
        .clone()
        .unwrap_or_else(|| DEFAULT_NEXT_STEP.to_string());
    format!("{message}. {next}")
}

// ---- MachineFlags: the pure rules of the sheet -----------------------------------------------------------------------------------

/// Colima names a profile `colima` or `colima-<x>` the same as `default` or `<x>`.
pub fn short_name(name: &str) -> String {
    if name == "colima" {
        return "default".into();
    }
    name.strip_prefix("colima-").unwrap_or(name).to_string()
}

pub fn name_problem(name: &str, existing: &[String], is_new: bool) -> Option<&'static str> {
    if name.is_empty() {
        return None;
    }
    let ok = name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-');
    if !ok {
        return Some(NAME_PROBLEM);
    }
    if is_new && (name == "colima" || name.starts_with("colima-")) {
        return Some(NAME_RESERVED);
    }
    if is_new && existing.iter().any(|e| short_name(e) == short_name(name)) {
        return Some(NAME_TAKEN);
    }
    None
}

pub fn rosetta_allowed(vm: VmType, arch: MachineArch) -> bool {
    vm == VmType::Vz && arch != MachineArch::X86_64
}

pub fn cpu_range(host: &HostResources) -> (u32, u32) {
    (1, host.cpu_count.max(1))
}
pub fn memory_range(host: &HostResources) -> (u32, u32) {
    (1, ((host.memory_bytes / GIB) as u32).max(1))
}
pub const DISK_CEILING_GIB: u32 = 2000;
pub fn disk_range(host: &HostResources, current: Option<u32>) -> (u32, u32) {
    let free = (host.disk_free_bytes / GIB) as u32;
    match current {
        Some(c) => (c, c.max(c + free).max(DISK_CEILING_GIB)),
        None => (10, 10u32.max(free).max(DISK_CEILING_GIB)),
    }
}
pub fn disk_warning(host: &HostResources, size: u32, current: Option<u32>) -> Option<String> {
    let free = host.disk_free_bytes / GIB;
    let needed = size as i64 - current.unwrap_or(0) as i64;
    (needed > free).then(|| {
        format!("This Mac has {free} GB free. The disk fills up as you use it; it may run out of space.")
    })
}

fn num(d: f64) -> String {
    if d == d.round() {
        format!("{}", d as i64)
    } else {
        format!("{d}")
    }
}
fn vm_word(v: VmType) -> &'static str {
    match v {
        VmType::Vz => "vz",
        VmType::Qemu => "qemu",
        VmType::Krunkit => "krunkit",
    }
}
fn runtime_word(r: ContainerRuntime) -> &'static str {
    match r {
        ContainerRuntime::Docker => "docker",
        ContainerRuntime::Containerd => "containerd",
        ContainerRuntime::Incus => "incus",
    }
}
fn arch_word(a: MachineArch) -> &'static str {
    match a {
        MachineArch::Aarch64 => "aarch64",
        MachineArch::X86_64 => "x86_64",
        MachineArch::Host => "host",
    }
}
pub fn mount_word(m: MountType) -> &'static str {
    match m {
        MountType::Virtiofs => "virtiofs",
        MountType::Sshfs => "sshfs",
        MountType::NineP => "9p",
    }
}

/// The `colima start` command: every flag for a new machine, only the changed ones for an edit.
pub fn summary(c: &MachineConfig, original: Option<&MachineConfig>) -> String {
    let mut parts: Vec<String> = vec![
        "colima".into(),
        "start".into(),
        "--profile".into(),
        if c.name.is_empty() {
            "<name>".into()
        } else {
            c.name.clone()
        },
    ];
    let o = original.unwrap_or(c);
    let all = original.is_none();
    let mut add = |changed: bool, flags: Vec<String>| {
        if all || changed {
            parts.extend(flags)
        }
    };
    add(c.cpus != o.cpus, vec!["--cpus".into(), c.cpus.to_string()]);
    add(
        c.memory_gib != o.memory_gib,
        vec!["--memory".into(), num(c.memory_gib)],
    );
    add(
        c.disk_gib != o.disk_gib,
        vec!["--disk".into(), c.disk_gib.to_string()],
    );
    if all {
        parts.extend([
            "--vm-type".into(),
            vm_word(c.vm_type).into(),
            "--runtime".into(),
            runtime_word(c.runtime).into(),
            "--arch".into(),
            arch_word(c.arch).into(),
        ]);
    }
    if all || c.kubernetes != o.kubernetes || c.kubernetes_version != o.kubernetes_version {
        if c.kubernetes {
            parts.push("--kubernetes".into());
            if let Some(v) = &c.kubernetes_version {
                parts.extend(["--kubernetes-version".into(), v.clone()]);
            }
        } else {
            parts.push("--kubernetes=false".into());
        }
    }
    if c.vm_type == VmType::Vz && (c.vz_rosetta != o.vz_rosetta || (all && c.vz_rosetta)) {
        parts.push(if c.vz_rosetta {
            "--vz-rosetta".into()
        } else {
            "--vz-rosetta=false".into()
        });
    }
    if all || c.mounts != o.mounts {
        for m in &c.mounts {
            parts.extend([
                "--mount".into(),
                if m.writable {
                    format!("{}:w", m.location)
                } else {
                    m.location.clone()
                },
            ]);
        }
    }
    if c.mount_type != o.mount_type {
        parts.extend(["--mount-type".into(), mount_word(c.mount_type).into()]);
    }
    if all || c.activate != o.activate {
        parts.push(if c.activate {
            "--activate".into()
        } else {
            "--activate=false".into()
        });
    }
    parts.join(" ")
}

// ---- the sheet -------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum SheetMode {
    Create,
    Edit(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum SheetLoad {
    Loading,
    Ready,
    Failed(String),
}

/// A question asked over the sheet.
#[derive(Clone, Debug, PartialEq)]
pub enum Confirm {
    /// The one notice before Kubernetes turns on or off for a running machine.
    Kubernetes { turning_on: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheetState {
    pub mode: SheetMode,
    pub config: MachineConfig,
    pub original: Option<MachineConfig>,
    pub host: Option<HostResources>,
    pub existing_names: Vec<String>,
    pub load: SheetLoad,
    /// Edit only: the machine runs now (a save restarts it, else starts it).
    pub machine_running: bool,
    pub new_mount_path: String,
    pub advanced_open: bool,
    pub confirm: Option<Confirm>,
    /// What was typed before a failed row's Edit…: the sheet opens with it instead of the defaults (or the machine's own settings).
    pub typed: Option<MachineConfig>,
    /// Where docker commands go now, for the toggle's help.
    pub docker_target: Option<String>,
    /// Macs offer Krunkit and Apple Virtualization; Linux only QEMU (D-039; no vz or krunkit on Linux).
    pub mac_engines: bool,
}

impl SheetState {
    pub fn new(mode: SheetMode, mac_engines: bool) -> Self {
        let mut config = MachineConfig::new("");
        if !mac_engines {
            config.vm_type = VmType::Qemu;
            config.mount_type = MountType::Sshfs;
        }
        SheetState {
            mode,
            config,
            original: None,
            host: None,
            existing_names: vec![],
            load: SheetLoad::Loading,
            machine_running: false,
            new_mount_path: String::new(),
            advanced_open: false,
            confirm: None,
            typed: None,
            docker_target: None,
            mac_engines,
        }
    }
    pub fn is_new(&self) -> bool {
        self.mode == SheetMode::Create
    }
    pub fn is_first_machine(&self) -> bool {
        self.is_new() && self.existing_names.is_empty()
    }
    pub fn title(&self) -> String {
        if self.is_new() {
            "New Machine"
        } else {
            "Edit Machine"
        }
        .into()
    }
    pub fn estimate(&self) -> Option<&'static str> {
        self.is_new().then(|| {
            if self.is_first_machine() {
                "The first machine downloads about 300 MB and takes 1 to 5 minutes."
            } else {
                "Usually takes under a minute."
            }
        })
    }
    pub fn save_title(&self) -> &'static str {
        if self.is_new() {
            "Create"
        } else if self.machine_running {
            "Save and Restart"
        } else {
            "Save and Start"
        }
    }
    pub fn start_note(&self) -> Option<String> {
        if self.is_new() {
            return None;
        }
        let n = &self.config.name;
        Some(if self.machine_running {
            format!("{n} is running. Saving restarts it, because Colima applies changes only by starting the machine.")
        } else {
            format!("{n} is stopped. Saving starts it, because Colima applies changes only by starting the machine.")
        })
    }
    pub fn name_problem(&self) -> Option<&'static str> {
        name_problem(&self.config.name, &self.existing_names, self.is_new())
    }
    fn host_or_min(&self) -> HostResources {
        self.host.unwrap_or(HostResources {
            cpu_count: 1,
            memory_bytes: GIB,
            disk_free_bytes: 0,
        })
    }
    pub fn cpu_range(&self) -> (u32, u32) {
        cpu_range(&self.host_or_min())
    }
    pub fn memory_range(&self) -> (u32, u32) {
        memory_range(&self.host_or_min())
    }
    pub fn disk_range(&self) -> (u32, u32) {
        disk_range(
            &self.host_or_min(),
            self.original.as_ref().map(|o| o.disk_gib),
        )
    }
    pub fn disk_warning(&self) -> Option<String> {
        disk_warning(
            self.host.as_ref()?,
            self.config.disk_gib,
            self.original.as_ref().map(|o| o.disk_gib),
        )
    }
    pub fn rosetta_allowed(&self) -> bool {
        rosetta_allowed(self.config.vm_type, self.config.arch)
    }
    pub fn summary(&self) -> String {
        summary(&self.config, self.original.as_ref())
    }
    pub fn has_changes(&self) -> bool {
        match &self.original {
            Some(o) => {
                summary(&self.config, Some(o)) != format!("colima start --profile {}", o.name)
            }
            None => true,
        }
    }
    pub fn can_save(&self) -> bool {
        self.load == SheetLoad::Ready
            && !self.config.name.is_empty()
            && self.name_problem().is_none()
            && self.has_changes()
    }
    /// virtiofs needs vz; krunkit starts only with sshfs; qemu offers sshfs and 9p.
    pub fn mount_types(&self) -> Vec<MountType> {
        match self.config.vm_type {
            VmType::Vz => vec![MountType::Virtiofs, MountType::Sshfs, MountType::NineP],
            VmType::Krunkit => vec![MountType::Sshfs],
            VmType::Qemu => vec![MountType::Sshfs, MountType::NineP],
        }
    }
    /// Whether turning Kubernetes on or off needs the notice (a running machine restarts).
    fn kubernetes_changed(&self) -> Option<bool> {
        let o = self.original.as_ref()?;
        (self.machine_running && o.kubernetes != self.config.kubernetes)
            .then_some(self.config.kubernetes)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SheetDelegate {
    Cancelled,
    /// The checks passed: the sheet closes at once and the page runs the create in the list (a background job).
    Create(MachineConfig),
    /// The same for Save on an edit (a running machine restarts to apply it; Kubernetes was confirmed first when it changed).
    ApplyEdit(MachineConfig),
}

#[derive(Clone, Debug, PartialEq)]
pub enum SheetAction {
    Loaded {
        host: HostResources,
        names: Vec<String>,
        config: Option<MachineConfig>,
        running: bool,
        docker_target: Option<String>,
    },
    LoadFailed(String),
    RetryTapped,
    NameChanged(String),
    RuntimeChanged(ContainerRuntime),
    VmTypeChanged(VmType),
    ArchChanged(MachineArch),
    CpusChanged(u32),
    MemoryChanged(u32),
    DiskChanged(u32),
    KubernetesToggled(bool),
    KubernetesVersionChanged(String),
    RosettaToggled(bool),
    NewMountPathChanged(String),
    AddMountTapped,
    MountWritableToggled(usize),
    RemoveMountTapped(usize),
    MountTypeChanged(MountType),
    ActivateToggled(bool),
    AdvancedToggled,
    /// The Cancel of the question over the sheet.
    ConfirmCancelled,
    CloseTapped,
    SaveTapped,
    KubernetesConfirmed,
    CancelTapped,
    Delegate(SheetDelegate),
}

pub fn sheet_reducer() -> impl Reducer<State = SheetState, Action = SheetAction> {
    Reduce::new(sheet_logic)
}

fn sheet_logic(s: &mut SheetState, action: SheetAction) -> Effect<SheetAction> {
    use SheetAction::*;
    match action {
        Loaded {
            host,
            names,
            config,
            running,
            docker_target,
        } => {
            s.existing_names = names;
            s.docker_target = docker_target;
            s.machine_running = running;
            if let Some(c) = config {
                s.original = Some(c.clone());
                s.config = c;
            } else if s.typed.is_none() {
                // A small Mac brings the defaults down (S39).
                s.config.cpus = s.config.cpus.min(host.cpu_count.max(1));
                s.config.memory_gib = s
                    .config
                    .memory_gib
                    .min(((host.memory_bytes / GIB) as f64).max(1.0));
                s.config.activate = s.existing_names.is_empty();
            }
            if let Some(typed) = s.typed.take() {
                s.config = typed;
            }
            s.host = Some(host);
            s.load = SheetLoad::Ready;
            Effect::none()
        }
        LoadFailed(m) => {
            s.load = SheetLoad::Failed(m);
            Effect::none()
        }
        RetryTapped => {
            s.load = SheetLoad::Loading;
            Effect::none() // the page loads again (it sees `Sheet(Presented(RetryTapped))`)
        }
        NameChanged(n) => {
            s.config.name = n;
            Effect::none()
        }
        RuntimeChanged(r) => {
            s.config.runtime = r;
            Effect::none()
        }
        VmTypeChanged(v) => {
            s.config.vm_type = v;
            if !s.mount_types().contains(&s.config.mount_type) {
                s.config.mount_type = s.mount_types()[0];
            }
            if !s.rosetta_allowed() {
                s.config.vz_rosetta = false;
            }
            Effect::none()
        }
        ArchChanged(a) => {
            s.config.arch = a;
            if !s.rosetta_allowed() {
                s.config.vz_rosetta = false;
            }
            Effect::none()
        }
        CpusChanged(v) => {
            let (lo, hi) = s.cpu_range();
            s.config.cpus = v.clamp(lo, hi);
            Effect::none()
        }
        MemoryChanged(v) => {
            let (lo, hi) = s.memory_range();
            s.config.memory_gib = v.clamp(lo, hi) as f64;
            Effect::none()
        }
        DiskChanged(v) => {
            let (lo, hi) = s.disk_range();
            s.config.disk_gib = v.clamp(lo, hi);
            Effect::none()
        }
        KubernetesToggled(on) => {
            s.config.kubernetes = on;
            if !on {
                s.config.kubernetes_version = None;
            }
            Effect::none()
        }
        KubernetesVersionChanged(v) => {
            s.config.kubernetes_version = if v.is_empty() { None } else { Some(v) };
            Effect::none()
        }
        RosettaToggled(on) => {
            s.config.vz_rosetta = on && s.rosetta_allowed();
            Effect::none()
        }
        NewMountPathChanged(p) => {
            s.new_mount_path = p;
            Effect::none()
        }
        AddMountTapped => {
            let p = s.new_mount_path.trim().to_string();
            if !p.is_empty() && !s.config.mounts.iter().any(|m| m.location == p) {
                s.config.mounts.push(MachineMount {
                    location: p,
                    writable: false,
                });
                s.new_mount_path.clear();
            }
            Effect::none()
        }
        MountWritableToggled(i) => {
            if let Some(m) = s.config.mounts.get_mut(i) {
                m.writable = !m.writable;
            }
            Effect::none()
        }
        RemoveMountTapped(i) => {
            if i < s.config.mounts.len() {
                s.config.mounts.remove(i);
            }
            Effect::none()
        }
        MountTypeChanged(m) => {
            if s.mount_types().contains(&m) {
                s.config.mount_type = m;
            }
            Effect::none()
        }
        ActivateToggled(on) => {
            s.config.activate = on;
            Effect::none()
        }
        AdvancedToggled => {
            s.advanced_open = !s.advanced_open;
            Effect::none()
        }
        ConfirmCancelled => {
            s.confirm = None;
            Effect::none()
        }
        CloseTapped | CancelTapped => Effect::send(Delegate(SheetDelegate::Cancelled)),
        SaveTapped => {
            if !s.can_save() {
                return Effect::none();
            }
            if s.is_new() {
                return Effect::send(Delegate(SheetDelegate::Create(s.config.clone())));
            }
            if let Some(on) = s.kubernetes_changed() {
                s.confirm = Some(Confirm::Kubernetes { turning_on: on });
                return Effect::none();
            }
            Effect::send(Delegate(SheetDelegate::ApplyEdit(s.config.clone())))
        }
        KubernetesConfirmed => {
            s.confirm = None;
            Effect::send(Delegate(SheetDelegate::ApplyEdit(s.config.clone())))
        }
        Delegate(_) => Effect::none(),
    }
}

// ---- the page --------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum DetailTab {
    #[default]
    Info,
    Terminal,
    Stats,
    Logs,
}

impl DetailTab {
    pub const ALL: [DetailTab; 4] = [Self::Info, Self::Terminal, Self::Stats, Self::Logs];
    pub fn id(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Terminal => "terminal",
            Self::Stats => "stats",
            Self::Logs => "logs",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Info => "Info",
            Self::Terminal => "Terminal",
            Self::Stats => "Stats",
            Self::Logs => "Logs",
        }
    }
}

/// The delete question: "Delete work?" with the box "Also delete its data" (off).
#[derive(Clone, Debug, PartialEq)]
pub struct DeleteState {
    pub name: String,
    pub with_data: bool,
}

/// The one Kubernetes notice asked before a running machine restarts to turn Kubernetes on or off (S34).
#[derive(Clone, Debug, PartialEq)]
pub struct KubeNotice {
    pub name: String,
    pub on: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum KubeNoticeAction {
    Confirm,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DeleteAction {
    WithDataToggled(bool),
    Confirm,
}

/// A terminal session handle (the live one or a fake): equal when it is the same session.
#[derive(Clone)]
pub struct SessionHandle(pub Arc<dyn TerminalSession>);
impl PartialEq for SessionHandle {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}
impl fmt::Debug for SessionHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SessionHandle")
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct DetailState {
    pub config: Option<MachineConfig>,
    pub usage: Option<VmUsage>,
    /// Usage readings of this visit to Stats, oldest first.
    pub history: Vec<VmUsage>,
    pub logs: Vec<MachineLog>,
    pub logs_loaded: bool,
    pub session: Option<SessionHandle>,
    pub terminal_lines: Vec<String>,
    pub terminal_exit: Option<i32>,
    pub terminal_error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MachinesState {
    pub target: Shared<Option<TargetId>>,
    pub machines: Vec<Machine>,
    pub is_loading: bool,
    pub has_loaded: bool,
    pub error: Option<DeskError>,
    /// Colima is not installed (the list says so): the page explains how to add it.
    pub colima_missing: bool,
    pub selection: Option<String>,
    pub tab: DetailTab,
    pub ops: Vec<DeskOperation>,
    /// The error of a failed action under a row's name, and the machine it is for.
    pub row_errors: BTreeMap<String, String>,
    /// Actions asked and not yet in the operation list: the row says "Starting…" at once.
    pub pending: BTreeMap<String, OperationKind>,
    pub delete: Presents<DeleteState>,
    pub kube_notice: Presents<KubeNotice>,
    pub sheet: Presents<SheetState>,
    /// The app's background jobs: a create or an edit the sheet's button started runs there, not in the sheet.
    pub jobs: Jobs,
    /// The finished or failed jobs this page has already reacted to (a reload, a toast).
    jobs_seen: BTreeSet<JobId>,
    /// The question over the list: stop a create, or delete the partly made machine and try again.
    pub question: Option<CreateQuestion>,
    pub detail: DetailState,
    pub toast: Option<String>,
    /// Seconds since the create began (for "0:07"): the job's own clock.
    pub create_elapsed: u64,
    /// The machine an Edit job is applying (Kubernetes on or off, a restart to apply settings) and the seconds since it began: the
    /// row and the steps count up, never a frozen look (R07 old-2).
    pub applying: Option<(String, u64)>,
    /// The name of the create that runs now (the store's job: it outlives the sheet and the page).
    pub creating: Option<String>,
    /// What the create being run makes (the step view says it under its title).
    pub creating_config: Option<MachineConfig>,
    pub mac_engines: bool,
    pub docker_target: Option<String>,
    /// Machines whose "docker commands still go to ..." banner was answered with Not now (S35).
    pub docker_dismissed: Vec<String>,
    /// The error screen's Details button was pressed: the page says more under the sentence (the colima words, or where to look).
    pub error_details_open: bool,
}

/// A question over the Machines list about a create.
#[derive(Clone, Debug, PartialEq)]
pub enum CreateQuestion {
    /// Stop creating this machine (its job): the partly made machine is deleted.
    Stop(JobId),
    /// Colima left a partly made machine: delete it and run the create again.
    DeleteAndTryAgain(JobId),
}

impl MachinesState {
    /// The window's jobs (the page's view hands them in; a state made by a test has a store of its own).
    pub fn with_jobs(mut self, jobs: Jobs) -> Self {
        self.jobs = jobs;
        self.sync_jobs();
        self
    }

    /// The jobs the Machines list shows as rows of their own: a failed create or edit, and a create whose machine is not in the list
    /// yet. A machine that is in the list shows its progress in its own row (the operation list), as before.
    pub fn job_rows(&self) -> Vec<Job> {
        self.jobs
            .rows(JobPage::Machines)
            .into_iter()
            .filter(|j| match &j.phase {
                crate::jobs::JobPhase::Failed(_) => true,
                crate::jobs::JobPhase::Running => {
                    matches!(j.kind, JobKind::CreateMachine { .. })
                        && self.machine(&j.kind.title()).is_none()
                }
                crate::jobs::JobPhase::Done(_) => false,
            })
            .collect()
    }

    /// The create that runs now, from the store.
    pub fn creating_job(&self) -> Option<Job> {
        self.jobs
            .rows(JobPage::Machines)
            .into_iter()
            .find(|j| j.is_running() && matches!(j.kind, JobKind::CreateMachine { .. }))
    }

    /// `creating`, its configuration and its clock follow the store's running create.
    pub fn sync_jobs(&mut self) {
        self.sync_from(&self.jobs.state());
    }

    fn sync_from(&mut self, jobs: &JobsState) {
        let job = jobs
            .rows(JobPage::Machines)
            .into_iter()
            .find(|j| j.is_running() && matches!(j.kind, JobKind::CreateMachine { .. }));
        match job {
            Some(Job {
                kind: JobKind::CreateMachine { config, .. },
                elapsed,
                ..
            }) => {
                self.creating = Some(config.name.clone());
                self.creating_config = Some(*config);
                self.create_elapsed = elapsed;
            }
            _ => {
                self.creating = None;
                self.creating_config = None;
            }
        }
        self.applying = jobs
            .rows(JobPage::Machines)
            .into_iter()
            .find_map(|j| match &j.kind {
                JobKind::EditMachine { config } if j.is_running() => {
                    Some((config.name.clone(), j.elapsed))
                }
                _ => None,
            });
    }

    /// Seconds since the job under way on `name` began (a create, or an edit such as Kubernetes on or off); `None` with none.
    pub fn elapsed_of(&self, name: &str) -> Option<u64> {
        if self.creating.as_deref() == Some(name) {
            return Some(self.create_elapsed);
        }
        self.applying
            .as_ref()
            .filter(|(n, _)| n == name)
            .map(|(_, e)| *e)
    }

    pub fn new(target: Shared<Option<TargetId>>) -> Self {
        MachinesState {
            target,
            machines: vec![],
            is_loading: false,
            has_loaded: false,
            error: None,
            colima_missing: false,
            selection: None,
            tab: DetailTab::Info,
            ops: vec![],
            row_errors: BTreeMap::new(),
            pending: BTreeMap::new(),
            delete: Presents::none(),
            kube_notice: Presents::none(),
            sheet: Presents::none(),
            jobs: Jobs::default(),
            jobs_seen: BTreeSet::new(),
            question: None,
            detail: DetailState::default(),
            toast: None,
            create_elapsed: 0,
            applying: None,
            creating: None,
            creating_config: None,
            mac_engines: std::env::consts::OS == "macos",
            docker_target: None,
            docker_dismissed: vec![],
            error_details_open: false,
        }
    }
    /// The context name docker commands use for a machine (`colima` for `default`).
    pub fn docker_context_of(name: &str) -> String {
        if name == "default" {
            "colima".into()
        } else {
            format!("colima-{name}")
        }
    }
    /// S35: the machine runs while docker commands go to another app, and Not now was not pressed for it. With only one Colima
    /// machine there is no choice to make, so it never asks (owner review R07 old-7: after a restart docker's own `default` context
    /// read as "default is running … still go to default", a question with one machine).
    pub fn docker_elsewhere(&self, name: &str) -> Option<&str> {
        let target = self.docker_target.as_deref()?;
        let m = self.machine(name)?;
        (self.machines.len() > 1
            && m.status == MachineStatus::Running
            && target != Self::docker_context_of(name)
            && !self.docker_dismissed.iter().any(|n| n == name))
        .then_some(target)
    }
    pub fn machine(&self, name: &str) -> Option<&Machine> {
        self.machines.iter().find(|m| m.name == name)
    }
    /// The newest operation of a machine that has not finished.
    pub fn op_of(&self, name: &str) -> Option<&DeskOperation> {
        self.ops
            .iter()
            .rev()
            .find(|o| o.target == TargetId::colima(name) && !o.state.is_finished())
    }
    pub fn selected(&self) -> Option<&Machine> {
        self.machine(self.selection.as_deref()?)
    }
    pub fn running_count(&self) -> usize {
        self.machines
            .iter()
            .filter(|m| m.status == MachineStatus::Running)
            .count()
    }
    /// "5 machines · 2 running", "1 machine · creating default".
    pub fn subtitle(&self) -> String {
        let n = self.machines.len();
        let word = if n == 1 { "machine" } else { "machines" };
        if let Some(c) = &self.creating {
            return format!("{n} {word} · creating {c}");
        }
        if n == 0 {
            return "No machines".into();
        }
        format!("{n} {word} · {} running", self.running_count())
    }
    pub fn load_state_is_loading(&self) -> bool {
        self.is_loading && !self.has_loaded
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Delegate {
    /// The shell hides the Colima group when Colima is not there (Linux without Colima).
    ColimaAvailable(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowAction {
    Start,
    Stop,
    Restart,
}

impl RowAction {
    fn kind(self) -> OperationKind {
        match self {
            Self::Start => OperationKind::Start,
            Self::Stop => OperationKind::Stop,
            Self::Restart => OperationKind::Restart,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Picture only (`castle_render --state ...`): the page's state as the named state made it. The live app never sends it; only the
    /// page's `--state` script does, so a made-up state goes in as an action like any change.
    Stage(Box<MachinesState>),
    OnAppear,
    OnDisappear,
    /// The error screen's Details button: show or hide the lines under the sentence.
    ErrorDetailsTapped,
    /// Follow the shared target (the shell's chip); sent with `OnAppear` by the page's view.
    ObserveTarget,
    /// Copy this text (an address, the command, the failed run's log): the host puts it on the clipboard.
    CopyTapped(String),
    /// The chosen target changed (the chip in the shell, or this page's own selection written back): a machine of the list is selected.
    TargetChanged(Option<TargetId>),
    Loaded(Result<Vec<Machine>, DeskError>),
    RetryTapped,
    OperationsUpdated(Vec<DeskOperation>),
    Selected(Option<String>),
    SelectStep(i32),
    TabSelected(DetailTab),
    RowAction {
        name: String,
        action: RowAction,
    },
    ActionFinished {
        name: String,
        result: Result<(), DeskError>,
    },
    DeleteTapped(String),
    Delete(PresentationAction<DeleteAction>),
    KubeNotice(PresentationAction<KubeNoticeAction>),
    DeleteFinished {
        name: String,
        result: Result<(), DeskError>,
    },
    NewTapped,
    EditTapped(String),
    Sheet(PresentationAction<SheetAction>),
    SheetOpened {
        mode: SheetMode,
        result: Result<SheetLoadReply, DeskError>,
    },
    /// The app's jobs changed (the page follows them while it is on show).
    JobsChanged(JobsState),
    /// "Cancel…" on the machine being created: the question first.
    StopCreatingTapped,
    KeepCreatingTapped,
    StopCreatingConfirmed,
    /// A failed row's Retry (a question first when a partly made machine is left).
    RetryJobTapped(JobId),
    DeleteAndTryAgainConfirmed,
    /// A failed row's Edit…: the sheet again, with what was typed.
    EditJobTapped(JobId),
    /// A failed row's Dismiss.
    DismissJobTapped(JobId),
    DetailLoaded {
        name: String,
        config: Option<MachineConfig>,
        usage: Option<VmUsage>,
    },
    UsageReceived(VmUsage),
    LogsLoaded(Vec<MachineLog>),
    TerminalOpened(Result<SessionHandle, DeskError>),
    TerminalOutput(Vec<u8>),
    TerminalEnded(Option<i32>),
    TerminalInput(String),
    ReconnectTapped,
    ShowContainersTapped(String),
    UseForDockerTapped(String),
    DockerContextSet(Result<String, DeskError>),
    DockerTargetLoaded(Option<String>),
    KubernetesToggleTapped {
        name: String,
        on: bool,
    },
    DockerBannerDismissed(String),
    ToastDismissed,
    Delegate(Delegate),
}

/// What the page reads to open the sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetLoadReply {
    pub host: HostResources,
    pub names: Vec<String>,
    pub config: Option<MachineConfig>,
    pub running: bool,
    pub docker_target: Option<String>,
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Load,
    Operations,
    Detail,
    Usage,
    Logs,
    Terminal,
    Jobs,
    Toast,
    Target,
}

const TOAST_FOR: Duration = Duration::from_secs(3);

pub fn machines_reducer() -> impl Reducer<State = MachinesState, Action = Action> {
    Reduce::new(logic).presents(|s| &mut s.sheet, case_path!(Action::Sheet), sheet_reducer())
}

fn load(state: &mut MachinesState) -> Effect<Action> {
    state.is_loading = true;
    Effect::run_with("load machines", |deps, send| async move {
        send.send(Action::Loaded(deps.clients.machines.list().await));
    })
    .cancellable(CancelID::Load, true)
}

fn load_detail(state: &mut MachinesState) -> Effect<Action> {
    state.detail = DetailState::default();
    let Some(name) = state.selection.clone() else {
        return Effect::cancel(CancelID::Detail);
    };
    let running = state
        .machine(&name)
        .is_some_and(|m| m.status == MachineStatus::Running);
    let tab = state.tab;
    let detail = Effect::run_with("load detail", move |deps, send| async move {
        let t = TargetId::colima(&name);
        let config = deps.clients.machines.config(&t).await.ok();
        let usage = if running {
            deps.clients.machines.usage(&t).await.ok()
        } else {
            None
        };
        send.send(Action::DetailLoaded {
            name,
            config,
            usage,
        });
    })
    .cancellable(CancelID::Detail, true);
    Effect::merge([detail, tab_effect(state, tab)])
}

/// What a tab reads while it is open (the other tabs' reads are stopped).
fn tab_effect(state: &MachinesState, tab: DetailTab) -> Effect<Action> {
    let stop = |ids: &[u8]| {
        let mut v: Vec<Effect<Action>> = vec![];
        for i in ids {
            match i {
                0 => v.push(Effect::cancel(CancelID::Usage)),
                1 => v.push(Effect::cancel(CancelID::Logs)),
                _ => v.push(Effect::cancel(CancelID::Terminal)),
            }
        }
        v
    };
    let Some(m) = state.selected() else {
        return Effect::merge(stop(&[0, 1, 2]));
    };
    let name = m.name.clone();
    let running = m.status == MachineStatus::Running;
    match tab {
        DetailTab::Info => Effect::merge(stop(&[0, 1, 2])),
        DetailTab::Stats => {
            let mut v = stop(&[1, 2]);
            if running {
                v.push(
                    Effect::run_with("machine usage", move |deps, send| async move {
                        if let Ok(rx) = deps.clients.stats.machine(&TargetId::colima(&name)).await {
                            while let Ok(item) = rx.recv().await {
                                if let Ok(u) = item {
                                    send.send(Action::UsageReceived(u));
                                }
                            }
                        }
                    })
                    .cancellable(CancelID::Usage, true),
                );
            } else {
                v.push(Effect::cancel(CancelID::Usage));
            }
            Effect::merge(v)
        }
        DetailTab::Logs => {
            let mut v = stop(&[0, 2]);
            v.push(
                Effect::run_with("machine logs", move |deps, send| async move {
                    let logs = deps
                        .clients
                        .machines
                        .logs(&TargetId::colima(&name))
                        .await
                        .unwrap_or_default();
                    send.send(Action::LogsLoaded(logs));
                })
                .cancellable(CancelID::Logs, true),
            );
            Effect::merge(v)
        }
        DetailTab::Terminal => {
            let mut v = stop(&[0, 1]);
            if running {
                v.push(open_terminal(name));
            } else {
                v.push(Effect::cancel(CancelID::Terminal));
            }
            Effect::merge(v)
        }
    }
}

fn open_terminal(name: String) -> Effect<Action> {
    Effect::run_with("open terminal", move |deps, send| async move {
        let size = TerminalSize {
            columns: 80,
            rows: 24,
        };
        match deps
            .clients
            .exec
            .machine(&TargetId::colima(&name), size)
            .await
        {
            Err(e) => send.send(Action::TerminalOpened(Err(e))),
            Ok(session) => {
                let rx = session.output();
                send.send(Action::TerminalOpened(Ok(SessionHandle(session.clone()))));
                while let Ok(bytes) = rx.recv().await {
                    send.send(Action::TerminalOutput(bytes));
                }
                send.send(Action::TerminalEnded(session.exit_code().await));
            }
        }
    })
    .cancellable(CancelID::Terminal, true)
}

fn toast(state: &mut MachinesState, text: impl Into<String>) -> Effect<Action> {
    state.toast = Some(text.into());
    Effect::run_with("toast timeout", |deps, send| async move {
        deps.clock.sleep(TOAST_FOR).await;
        send.send(Action::ToastDismissed);
    })
    .cancellable(CancelID::Toast, true)
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for d in chars.by_ref() {
                    if d.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

fn sheet_effect_for(name: Option<String>) -> Effect<Action> {
    let mode = match &name {
        Some(n) => SheetMode::Edit(n.clone()),
        None => SheetMode::Create,
    };
    Effect::run_with("open machine sheet", move |deps, send| async move {
        let result: Result<SheetLoadReply, DeskError> = async {
            let host = deps.clients.system.host_resources().await?;
            let machines = deps.clients.machines.list().await.unwrap_or_default();
            let names: Vec<String> = machines.iter().map(|m| m.name.clone()).collect();
            let (config, running) = match &name {
                Some(n) => {
                    let t = TargetId::colima(n);
                    let c = deps.clients.machines.config(&t).await?;
                    let r = machines
                        .iter()
                        .find(|m| &m.name == n)
                        .is_some_and(|m| m.status == MachineStatus::Running);
                    (Some(c), r)
                }
                None => (None, false),
            };
            let contexts = deps
                .clients
                .system
                .docker_contexts()
                .await
                .unwrap_or_default();
            let docker_target = contexts
                .iter()
                .find(|c| c.is_current)
                .map(|c| c.name.clone());
            Ok(SheetLoadReply {
                host,
                names,
                config,
                running,
                docker_target,
            })
        }
        .await;
        send.send(Action::SheetOpened { mode, result });
    })
}

fn logic(state: &mut MachinesState, action: Action) -> Effect<Action> {
    match action {
        Action::Stage(made) => {
            *state = *made;
            Effect::none()
        }
        Action::OnAppear => {
            let ops = Effect::run_with("operations", |deps, send| async move {
                send.send(Action::OperationsUpdated(
                    deps.clients.operations.current().await,
                ));
                let rx = deps.clients.operations.updates();
                while let Ok(list) = rx.recv().await {
                    send.send(Action::OperationsUpdated(list));
                }
            })
            .cancellable(CancelID::Operations, true);
            let docker = Effect::run_with("docker target", |deps, send| async move {
                let t = deps
                    .clients
                    .system
                    .docker_contexts()
                    .await
                    .ok()
                    .and_then(|c| c.into_iter().find(|c| c.is_current).map(|c| c.name));
                send.send(Action::DockerTargetLoaded(t));
            });
            let follow = Effect::observe_jobs("follow jobs", &state.jobs, Action::JobsChanged)
                .cancellable(CancelID::Jobs, true);
            state.sync_jobs();
            Effect::merge([load(state), ops, docker, follow])
        }
        Action::OnDisappear => Effect::merge([
            Effect::cancel(CancelID::Target),
            Effect::cancel(CancelID::Operations),
            Effect::cancel(CancelID::Usage),
            Effect::cancel(CancelID::Logs),
            Effect::cancel(CancelID::Terminal),
            Effect::cancel(CancelID::Jobs),
            Effect::cancel(CancelID::Detail),
            Effect::cancel(CancelID::Load),
        ]),
        Action::CopyTapped(text) => Effect::copy(text),
        // The shell shares one handle for the chosen target: a change made there (the chip) reaches this page as `TargetChanged`. The
        // page's own writes (a selection) come back too and change nothing, so the live page starts this with `OnAppear`, apart from it.
        Action::ObserveTarget => {
            Effect::observe_shared("target changed", &state.target, Action::TargetChanged)
                .cancellable(CancelID::Target, true)
        }
        Action::TargetChanged(t) => {
            // A machine of the list that is not selected yet is selected (the page's own write comes back here and changes nothing).
            let name = t.as_ref().and_then(|t| {
                state
                    .machines
                    .iter()
                    .find(|m| TargetId::colima(&m.name) == *t)
                    .map(|m| m.name.clone())
            });
            match name {
                Some(n) if state.selection.as_deref() != Some(n.as_str()) => {
                    state.selection = Some(n);
                    state.tab = DetailTab::Info;
                    load_detail(state)
                }
                _ => Effect::none(),
            }
        }
        Action::RetryTapped => {
            state.error_details_open = false;
            load(state)
        }
        Action::ErrorDetailsTapped => {
            state.error_details_open = !state.error_details_open;
            Effect::none()
        }
        Action::Loaded(Ok(list)) => {
            state.is_loading = false;
            state.has_loaded = true;
            state.error = None;
            state.colima_missing = false;
            state.machines = list;
            let mut fx = vec![Effect::send(Action::Delegate(Delegate::ColimaAvailable(
                true,
            )))];
            let gone = state
                .selection
                .as_ref()
                .is_some_and(|s| state.machine(s).is_none());
            if gone {
                state.selection = None;
                fx.push(load_detail(state));
            } else if state.selection.is_none() && state.creating.is_none() {
                // Swift selects the first machine when the page opens.
                state.selection = state.machines.first().map(|m| m.name.clone());
                if state.selection.is_some() {
                    state
                        .target
                        .set(state.selection.as_ref().map(|n| TargetId::colima(n)));
                    fx.push(load_detail(state));
                }
            }
            Effect::merge(fx)
        }
        Action::Loaded(Err(e)) => {
            state.is_loading = false;
            state.has_loaded = true;
            state.colima_missing = e.code == ErrorCode::ColimaNotInstalled;
            let missing = state.colima_missing;
            state.error = Some(e);
            if missing {
                state.machines.clear();
                return Effect::send(Action::Delegate(Delegate::ColimaAvailable(false)));
            }
            Effect::none()
        }
        Action::OperationsUpdated(list) => {
            let was_busy = state.ops.iter().any(|o| !o.state.is_finished());
            state.ops = list;
            // A finished operation drops its pending mark; the list is the truth, so read it again while something moves.
            let ops = state.ops.clone();
            state.pending.retain(|n, _| {
                !ops.iter()
                    .any(|o| o.target == TargetId::colima(n) && o.state.is_finished())
            });
            let busy = state.ops.iter().any(|o| !o.state.is_finished());
            if busy || was_busy {
                load(state)
            } else {
                Effect::none()
            }
        }
        Action::Selected(name) => {
            if state.selection == name {
                return Effect::none();
            }
            state.selection = name.clone();
            state.tab = DetailTab::Info;
            state.target.set(name.map(|n| TargetId::colima(&n)));
            load_detail(state)
        }
        Action::SelectStep(delta) => {
            let n = state.machines.len() as i32;
            if n == 0 {
                return Effect::none();
            }
            let cur = state
                .selection
                .as_ref()
                .and_then(|s| state.machines.iter().position(|m| &m.name == s))
                .map(|i| i as i32);
            let next = match cur {
                Some(c) => (c + delta).clamp(0, n - 1),
                None => 0,
            };
            let name = state.machines[next as usize].name.clone();
            logic(state, Action::Selected(Some(name)))
        }
        Action::TabSelected(tab) => {
            state.tab = tab;
            if tab == DetailTab::Stats {
                state.detail.history.clear();
            }
            if tab == DetailTab::Terminal {
                state.detail.session = None;
                state.detail.terminal_lines.clear();
                state.detail.terminal_exit = None;
                state.detail.terminal_error = None;
            }
            tab_effect(state, tab)
        }
        Action::RowAction { name, action } => {
            let kind = action.kind();
            state.row_errors.remove(&name);
            state.pending.insert(name.clone(), kind);
            let n = name.clone();
            Effect::run_with("machine action", move |deps, send| async move {
                let t = TargetId::colima(&n);
                let m = &deps.clients.machines;
                let result = match action {
                    RowAction::Start => m.start(&t).await,
                    RowAction::Stop => m.stop(&t).await,
                    RowAction::Restart => m.restart(&t).await,
                };
                send.send(Action::ActionFinished { name: n, result });
            })
        }
        Action::ActionFinished { name, result } => {
            state.pending.remove(&name);
            let mut fx = vec![load(state)];
            if let Err(e) = result {
                let text = failure_text(&e);
                state.row_errors.insert(name.clone(), text.clone());
                fx.push(toast(state, text));
            } else {
                state.row_errors.remove(&name);
                if state.selection.as_deref() == Some(name.as_str()) {
                    fx.push(load_detail(state));
                }
            }
            Effect::merge(fx)
        }
        Action::DeleteTapped(name) => {
            state.delete.present(DeleteState {
                name,
                with_data: false,
            });
            Effect::none()
        }
        Action::Delete(PresentationAction::Dismiss) => {
            state.delete.dismiss();
            Effect::none()
        }
        Action::Delete(PresentationAction::Presented(DeleteAction::WithDataToggled(on))) => {
            if let Some(d) = state.delete.as_mut() {
                d.with_data = on;
            }
            Effect::none()
        }
        Action::Delete(PresentationAction::Presented(DeleteAction::Confirm)) => {
            let Some(d) = state.delete.as_ref().cloned() else {
                return Effect::none();
            };
            state.delete.dismiss();
            state.pending.insert(d.name.clone(), OperationKind::Delete);
            Effect::run_with("delete machine", move |deps, send| async move {
                let result = deps
                    .clients
                    .machines
                    .delete(&TargetId::colima(&d.name), d.with_data)
                    .await;
                send.send(Action::DeleteFinished {
                    name: d.name,
                    result,
                });
            })
        }
        Action::DeleteFinished { name, result } => {
            state.pending.remove(&name);
            match result {
                Ok(()) => {
                    state.machines.retain(|m| m.name != name);
                    let mut fx = vec![load(state)];
                    if state.selection.as_deref() == Some(name.as_str()) {
                        state.selection = state.machines.first().map(|m| m.name.clone());
                        state
                            .target
                            .set(state.selection.as_ref().map(|n| TargetId::colima(n)));
                        fx.push(load_detail(state));
                    }
                    Effect::merge(fx)
                }
                Err(e) => {
                    let text = failure_text(&e);
                    state.row_errors.insert(name, text.clone());
                    toast(state, text)
                }
            }
        }
        Action::NewTapped => {
            state
                .sheet
                .present(SheetState::new(SheetMode::Create, state.mac_engines));
            sheet_effect_for(None)
        }
        Action::EditTapped(name) => {
            state.sheet.present(SheetState::new(
                SheetMode::Edit(name.clone()),
                state.mac_engines,
            ));
            sheet_effect_for(Some(name))
        }
        Action::SheetOpened { mode, result } => {
            if state.sheet.as_ref().map(|s| &s.mode) != Some(&mode) {
                return Effect::none();
            }
            let sheet_action = match result {
                Ok(r) => SheetAction::Loaded {
                    host: r.host,
                    names: r.names,
                    config: r.config,
                    running: r.running,
                    docker_target: r.docker_target,
                },
                Err(e) => SheetAction::LoadFailed(e.message),
            };
            Effect::send(Action::Sheet(PresentationAction::Presented(sheet_action)))
        }
        // The sheet asks the page for things that outlive it.
        Action::Sheet(PresentationAction::Presented(SheetAction::RetryTapped)) => {
            let name = match state.sheet.as_ref().map(|s| s.mode.clone()) {
                Some(SheetMode::Edit(n)) => Some(n),
                _ => None,
            };
            sheet_effect_for(name)
        }
        Action::Sheet(PresentationAction::Presented(SheetAction::Delegate(d))) => match d {
            SheetDelegate::Cancelled => {
                state.sheet.dismiss();
                Effect::none()
            }
            // The sheet's checks passed: it closes at once and the work shows in the list.
            SheetDelegate::Create(config) => {
                state.sheet.dismiss();
                start_create(state, config)
            }
            SheetDelegate::ApplyEdit(config) => {
                state.sheet.dismiss();
                let name = config.name.clone();
                state.row_errors.remove(&name);
                start_job(
                    state,
                    JobKind::EditMachine {
                        config: Box::new(config),
                    },
                );
                Effect::none()
            }
        },
        Action::Sheet(_) => Effect::none(),
        Action::JobsChanged(jobs) => jobs_changed(state, &jobs),
        Action::StopCreatingTapped => {
            if let Some(job) = state.creating_job() {
                state.question = Some(CreateQuestion::Stop(job.id));
            }
            Effect::none()
        }
        Action::KeepCreatingTapped => {
            state.question = None;
            Effect::none()
        }
        Action::StopCreatingConfirmed => {
            state.question = None;
            if let Some(job) = state.creating_job() {
                state.jobs.send(JobsAction::Cancel(job.id));
            }
            state.sync_jobs();
            // The partly made machine goes: read the list again.
            load(state)
        }
        Action::RetryJobTapped(id) => {
            let Some(job) = state.jobs.state().job(id).cloned() else {
                return Effect::none();
            };
            if job.leftover {
                state.question = Some(CreateQuestion::DeleteAndTryAgain(id));
                return Effect::none();
            }
            retry_job(state, id)
        }
        Action::DeleteAndTryAgainConfirmed => match state.question.take() {
            Some(CreateQuestion::DeleteAndTryAgain(id)) => retry_job(state, id),
            _ => Effect::none(),
        },
        Action::EditJobTapped(id) => {
            let Some(job) = state.jobs.state().job(id).cloned().filter(|j| j.can_edit()) else {
                return Effect::none();
            };
            let (config, new) = match job.kind {
                JobKind::CreateMachine { config, .. } => (*config, true),
                JobKind::EditMachine { config } => (*config, false),
                _ => return Effect::none(),
            };
            state.jobs.send(JobsAction::Dismiss(id));
            let name = config.name.clone();
            let mut sheet = SheetState::new(
                if new {
                    SheetMode::Create
                } else {
                    SheetMode::Edit(name.clone())
                },
                state.mac_engines,
            );
            sheet.typed = Some(config);
            state.sheet.present(sheet);
            sheet_effect_for((!new).then_some(name))
        }
        Action::DismissJobTapped(id) => {
            state.jobs.send(JobsAction::Dismiss(id));
            Effect::none()
        }
        Action::DetailLoaded {
            name,
            config,
            usage,
        } => {
            if state.selection.as_deref() == Some(name.as_str()) {
                state.detail.config = config;
                state.detail.usage = usage;
            }
            Effect::none()
        }
        Action::UsageReceived(u) => {
            state.detail.usage = Some(u);
            state.detail.history.push(u);
            if state.detail.history.len() > 150 {
                state.detail.history.remove(0);
            }
            Effect::none()
        }
        Action::LogsLoaded(logs) => {
            state.detail.logs = logs;
            state.detail.logs_loaded = true;
            Effect::none()
        }
        Action::TerminalOpened(Ok(h)) => {
            state.detail.session = Some(h);
            state.detail.terminal_exit = None;
            Effect::none()
        }
        Action::TerminalOpened(Err(e)) => {
            state.detail.terminal_error = Some(failure_text(&e));
            Effect::none()
        }
        Action::TerminalOutput(bytes) => {
            let text = strip_ansi(&String::from_utf8_lossy(&bytes));
            let lines = &mut state.detail.terminal_lines;
            for (i, part) in text.split('\n').enumerate() {
                if i == 0 && !lines.is_empty() {
                    lines.last_mut().unwrap().push_str(part);
                } else {
                    lines.push(part.to_string());
                }
            }
            if lines.len() > 500 {
                lines.drain(..lines.len() - 500);
            }
            Effect::none()
        }
        Action::TerminalEnded(code) => {
            state.detail.terminal_exit = Some(code.unwrap_or(0));
            Effect::none()
        }
        Action::TerminalInput(line) => {
            let Some(h) = state.detail.session.clone() else {
                return Effect::none();
            };
            Effect::fire_and_forget("terminal input", move |_deps| async move {
                let _ = h.0.write(format!("{line}\n").as_bytes()).await;
            })
        }
        Action::ReconnectTapped => {
            let Some(name) = state.selection.clone() else {
                return Effect::none();
            };
            state.detail.session = None;
            state.detail.terminal_lines.clear();
            state.detail.terminal_exit = None;
            state.detail.terminal_error = None;
            open_terminal(name)
        }
        Action::ShowContainersTapped(name) => {
            state.target.set(Some(TargetId::colima(&name)));
            Effect::fire_and_forget("open containers", move |deps| async move {
                let mut r = NavigationRequest::page(Page::Containers);
                r.target = Some(TargetId::colima(&name));
                deps.navigator.open(r);
            })
        }
        Action::UseForDockerTapped(name) => {
            Effect::run_with("use for docker", move |deps, send| async move {
                let ctx = if name == "default" {
                    "colima".to_string()
                } else {
                    format!("colima-{name}")
                };
                let r = deps
                    .clients
                    .system
                    .use_docker_context(&ctx)
                    .await
                    .map(|_| ctx);
                send.send(Action::DockerContextSet(r));
            })
        }
        Action::DockerContextSet(Ok(ctx)) => {
            state.docker_target = Some(ctx.clone());
            toast(state, format!("docker commands now use {ctx}"))
        }
        Action::DockerContextSet(Err(e)) => toast(state, failure_text(&e)),
        Action::DockerTargetLoaded(t) => {
            state.docker_target = t;
            Effect::none()
        }
        Action::KubernetesToggleTapped { name, on } => {
            let running = state
                .machine(&name)
                .is_some_and(|m| m.status == MachineStatus::Running);
            if running {
                state.kube_notice.present(KubeNotice { name, on });
                return Effect::none();
            }
            kubernetes_edit(state, &name, on)
        }
        Action::KubeNotice(PresentationAction::Dismiss) => {
            state.kube_notice.dismiss();
            Effect::none()
        }
        Action::KubeNotice(PresentationAction::Presented(KubeNoticeAction::Confirm)) => {
            let Some(n) = state.kube_notice.as_ref().cloned() else {
                return Effect::none();
            };
            state.kube_notice.dismiss();
            kubernetes_edit(state, &n.name, n.on)
        }
        Action::DockerBannerDismissed(name) => {
            if !state.docker_dismissed.contains(&name) {
                state.docker_dismissed.push(name);
            }
            Effect::none()
        }
        Action::ToastDismissed => {
            state.toast = None;
            Effect::none()
        }
        Action::Delegate(_) => Effect::none(),
    }
}

/// Create is pressed (after the sheet's checks): the machine is chosen and shown as it is made, and the job runs in the store.
fn start_create(state: &mut MachinesState, config: MachineConfig) -> Effect<Action> {
    let name = config.name.clone();
    state.row_errors.remove(&name);
    state.selection = Some(name.clone());
    state.target.set(Some(TargetId::colima(&name)));
    state.detail = DetailState::default();
    start_job(
        state,
        JobKind::CreateMachine {
            config: Box::new(config),
            delete_first: false,
        },
    );
    Effect::none()
}

fn start_job(state: &mut MachinesState, kind: JobKind) {
    let name = kind.title();
    state.jobs.send(JobsAction::Start {
        kind,
        target: TargetId::colima(&name),
        host_name: name,
    });
    state.sync_jobs();
}

fn retry_job(state: &mut MachinesState, id: JobId) -> Effect<Action> {
    let name = state.jobs.state().job(id).map(|j| j.kind.title());
    if let Some(name) = name {
        state.row_errors.remove(&name);
    }
    state.jobs.send(JobsAction::Retry(id));
    state.sync_jobs();
    Effect::none()
}

/// A job changed: the creating machine and its clock follow it; a job of this page that finished or failed since the last time reads the
/// list again, and a finished one says so.
fn jobs_changed(state: &mut MachinesState, jobs: &JobsState) -> Effect<Action> {
    state.sync_from(jobs);
    let now: BTreeSet<JobId> = jobs
        .rows(JobPage::Machines)
        .iter()
        .filter(|j| !j.is_running())
        .map(|j| j.id)
        .collect();
    // A job that runs again (Retry) is news again when it ends.
    state.jobs_seen.retain(|id| now.contains(id));
    let fresh: Vec<JobId> = now
        .into_iter()
        .filter(|id| !state.jobs_seen.contains(id))
        .collect();
    if fresh.is_empty() {
        return Effect::none();
    }
    let mut fx = vec![load(state)];
    let done = finished_ids(jobs, JobPage::Machines);
    for id in fresh {
        state.jobs_seen.insert(id);
        if let (true, Some(job)) = (done.contains(&id), jobs.job(id)) {
            fx.push(toast(state, job.line()));
        }
    }
    Effect::merge(fx)
}

fn kubernetes_edit(state: &MachinesState, name: &str, on: bool) -> Effect<Action> {
    let Some(mut config) = (state.selection.as_deref() == Some(name))
        .then(|| state.detail.config.clone())
        .flatten()
    else {
        return Effect::none();
    };
    config.kubernetes = on;
    if !on {
        config.kubernetes_version = None;
    }
    // The restart runs in the store, so it goes on while another page is open.
    state.jobs.send(JobsAction::Start {
        kind: JobKind::EditMachine {
            config: Box::new(config),
        },
        target: TargetId::colima(name),
        host_name: name.to_string(),
    });
    Effect::none()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R07 old-2: Kubernetes on or off (an Edit job) counts its seconds like a create, so the row and the steps never look frozen.
    #[test]
    fn machines_s34_an_edit_under_way_counts_its_time() {
        let mut s = MachinesState::new(Shared::new(None));
        assert_eq!(s.elapsed_of("default"), None);
        s.applying = Some(("default".into(), 75));
        assert_eq!(s.elapsed_of("default"), Some(75));
        assert_eq!(s.elapsed_of("work"), None);
        s.creating = Some("work".into());
        s.create_elapsed = 12;
        assert_eq!(s.elapsed_of("work"), Some(12));
    }
}
