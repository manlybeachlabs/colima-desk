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
use crate::{case_path, Effect, Shared};
use desk_model::*;
use std::collections::BTreeMap;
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

/// A create once Create is pressed: the form becomes the steps of the create.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Form,
    Creating,
    Failed(DeskError),
}

/// A question asked over the sheet.
#[derive(Clone, Debug, PartialEq)]
pub enum Confirm {
    StopCreating,
    DeleteAndTryAgain,
    /// The one notice before Kubernetes turns on or off for a running machine.
    Kubernetes {
        turning_on: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheetState {
    pub mode: SheetMode,
    pub config: MachineConfig,
    pub original: Option<MachineConfig>,
    pub host: Option<HostResources>,
    pub existing_names: Vec<String>,
    pub load: SheetLoad,
    pub is_saving: bool,
    pub save_error: Option<String>,
    /// Edit only: the machine runs now (a save restarts it, else starts it).
    pub machine_running: bool,
    pub new_mount_path: String,
    pub advanced_open: bool,
    pub phase: Phase,
    pub confirm: Option<Confirm>,
    pub leftover: bool,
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
            is_saving: false,
            save_error: None,
            machine_running: false,
            new_mount_path: String::new(),
            advanced_open: false,
            phase: Phase::Form,
            confirm: None,
            leftover: false,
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
        match &self.phase {
            Phase::Form => if self.is_new() {
                "New Machine"
            } else {
                "Edit Machine"
            }
            .into(),
            Phase::Creating => format!("Creating {}", self.config.name),
            Phase::Failed(_) => format!("Couldn't create {}", self.config.name),
        }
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
            && !self.is_saving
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
    Saved(String),
    Cancelled,
    Create(MachineConfig),
    Hide(String),
    StopCreating(String),
    TryAgain {
        config: MachineConfig,
        delete_first: bool,
    },
    /// A running machine's Kubernetes changed and the notice was confirmed: the page runs the edit.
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
    /// The page reports the end of the create.
    CreateFinished {
        error: Option<DeskError>,
        leftover: bool,
    },
    HideTapped,
    StopCreatingTapped,
    KeepCreatingTapped,
    StopCreatingConfirmed,
    TryAgainTapped,
    DeleteAndTryAgainConfirmed,
    CloseTapped,
    SaveTapped,
    KubernetesConfirmed,
    Saved,
    SaveFailed(String),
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
            } else {
                // A small Mac brings the defaults down (S39).
                s.config.cpus = s.config.cpus.min(host.cpu_count.max(1));
                s.config.memory_gib = s
                    .config
                    .memory_gib
                    .min(((host.memory_bytes / GIB) as f64).max(1.0));
                s.config.activate = s.existing_names.is_empty();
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
        CreateFinished { error, leftover } => {
            match error {
                None => {
                    let name = s.config.name.clone();
                    return Effect::send(Delegate(SheetDelegate::Saved(name)));
                }
                Some(e) => {
                    s.phase = Phase::Failed(e);
                    s.leftover = leftover;
                }
            }
            Effect::none()
        }
        HideTapped => Effect::send(Delegate(SheetDelegate::Hide(s.config.name.clone()))),
        StopCreatingTapped => {
            s.confirm = Some(Confirm::StopCreating);
            Effect::none()
        }
        KeepCreatingTapped => {
            s.confirm = None;
            Effect::none()
        }
        StopCreatingConfirmed => {
            s.confirm = None;
            Effect::send(Delegate(SheetDelegate::StopCreating(s.config.name.clone())))
        }
        TryAgainTapped => {
            if s.leftover {
                s.confirm = Some(Confirm::DeleteAndTryAgain);
                Effect::none()
            } else {
                s.phase = Phase::Creating;
                Effect::send(Delegate(SheetDelegate::TryAgain {
                    config: s.config.clone(),
                    delete_first: false,
                }))
            }
        }
        DeleteAndTryAgainConfirmed => {
            s.confirm = None;
            s.phase = Phase::Creating;
            Effect::send(Delegate(SheetDelegate::TryAgain {
                config: s.config.clone(),
                delete_first: true,
            }))
        }
        CloseTapped | CancelTapped => {
            if s.phase == Phase::Creating {
                s.confirm = Some(Confirm::StopCreating);
                return Effect::none();
            }
            Effect::send(Delegate(SheetDelegate::Cancelled))
        }
        SaveTapped => {
            if !s.can_save() {
                return Effect::none();
            }
            if s.is_new() {
                s.phase = Phase::Creating;
                return Effect::send(Delegate(SheetDelegate::Create(s.config.clone())));
            }
            if let Some(on) = s.kubernetes_changed() {
                s.confirm = Some(Confirm::Kubernetes { turning_on: on });
                return Effect::none();
            }
            s.is_saving = true;
            s.save_error = None;
            Effect::none() // the page runs the edit and answers Saved or SaveFailed
        }
        KubernetesConfirmed => {
            s.confirm = None;
            Effect::send(Delegate(SheetDelegate::ApplyEdit(s.config.clone())))
        }
        Saved => Effect::send(Delegate(SheetDelegate::Saved(s.config.name.clone()))),
        SaveFailed(m) => {
            s.is_saving = false;
            s.save_error = Some(m);
            Effect::none()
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
    pub detail: DetailState,
    pub toast: Option<String>,
    /// Seconds since the create the page runs began (for "0:07").
    pub create_elapsed: u64,
    /// The name of the create the page runs (it outlives the sheet).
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

impl MachinesState {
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
            detail: DetailState::default(),
            toast: None,
            create_elapsed: 0,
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
    /// S35: the machine runs while docker commands go to another app, and Not now was not pressed for it.
    pub fn docker_elsewhere(&self, name: &str) -> Option<&str> {
        let target = self.docker_target.as_deref()?;
        let m = self.machine(name)?;
        (m.status == MachineStatus::Running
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
    CreateFinished {
        name: String,
        result: Result<(), DeskError>,
        leftover: bool,
    },
    EditFinished {
        name: String,
        result: Result<(), DeskError>,
    },
    Tick,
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
    Ticker,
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

fn ticker() -> Effect<Action> {
    Effect::run_with("create clock", |deps, send| async move {
        loop {
            deps.clock.sleep(Duration::from_secs(1)).await;
            send.send(Action::Tick);
        }
    })
    .cancellable(CancelID::Ticker, true)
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
            Effect::merge([load(state), ops, docker])
        }
        Action::OnDisappear => Effect::merge([
            Effect::cancel(CancelID::Target),
            Effect::cancel(CancelID::Operations),
            Effect::cancel(CancelID::Usage),
            Effect::cancel(CancelID::Logs),
            Effect::cancel(CancelID::Terminal),
            Effect::cancel(CancelID::Ticker),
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
        Action::Sheet(PresentationAction::Presented(SheetAction::SaveTapped)) => {
            // The child already marked it saving (an edit); run the edit.
            let Some(s) = state.sheet.as_ref() else {
                return Effect::none();
            };
            if s.is_new() || !s.is_saving {
                return Effect::none();
            }
            run_edit(s.config.clone(), true)
        }
        Action::Sheet(PresentationAction::Presented(SheetAction::Delegate(d))) => match d {
            SheetDelegate::Cancelled => {
                state.sheet.dismiss();
                Effect::none()
            }
            SheetDelegate::Saved(name) => {
                state.sheet.dismiss();
                state.creating = None;
                let text = if state.machines.is_empty() {
                    format!("{name} is ready. docker commands now use it.")
                } else {
                    format!("{name} is ready")
                };
                Effect::merge([
                    toast(state, text),
                    load(state),
                    Effect::cancel(CancelID::Ticker),
                ])
            }
            SheetDelegate::Hide(_) => {
                state.sheet.dismiss();
                Effect::none()
            }
            SheetDelegate::Create(config)
            | SheetDelegate::TryAgain {
                config,
                delete_first: false,
            } => run_create(state, config, false),
            SheetDelegate::TryAgain {
                config,
                delete_first: true,
            } => run_create(state, config, true),
            SheetDelegate::StopCreating(name) => {
                state.sheet.dismiss();
                state.creating = None;
                let id = state.op_of(&name).map(|o| o.id.clone());
                Effect::merge([
                    Effect::cancel(CancelID::Ticker),
                    Effect::run_with("stop create", move |deps, send| async move {
                        if let Some(id) = id {
                            let _ = deps.clients.operations.cancel(&id).await;
                        }
                        let _ = deps
                            .clients
                            .machines
                            .delete(&TargetId::colima(&name), true)
                            .await;
                        send.send(Action::RetryTapped);
                    }),
                ])
            }
            SheetDelegate::ApplyEdit(config) => {
                state.sheet.dismiss();
                run_edit(config, false)
            }
        },
        Action::Sheet(_) => Effect::none(),
        Action::CreateFinished {
            name,
            result,
            leftover,
        } => {
            let mut fx = vec![load(state)];
            if state.sheet.is_presented() {
                let a = match &result {
                    Ok(()) => SheetAction::CreateFinished {
                        error: None,
                        leftover: false,
                    },
                    Err(e) => SheetAction::CreateFinished {
                        error: Some(e.clone()),
                        leftover,
                    },
                };
                fx.push(Effect::send(Action::Sheet(PresentationAction::Presented(
                    a,
                ))));
            } else {
                state.creating = None;
                fx.push(Effect::cancel(CancelID::Ticker));
                match result {
                    Ok(()) => {
                        let text = format!("{name} is ready");
                        fx.push(toast(state, text));
                    }
                    Err(e) => {
                        let text = failure_text(&e);
                        state.row_errors.insert(name, text.clone());
                        fx.push(toast(state, text));
                    }
                }
            }
            Effect::merge(fx)
        }
        Action::EditFinished { name, result } => match result {
            Ok(()) => {
                if state.sheet.is_presented() {
                    Effect::send(Action::Sheet(PresentationAction::Presented(
                        SheetAction::Saved,
                    )))
                } else {
                    Effect::merge([load(state), toast(state, format!("{name} is ready"))])
                }
            }
            Err(e) => {
                let text = failure_text(&e);
                if state.sheet.is_presented() {
                    Effect::send(Action::Sheet(PresentationAction::Presented(
                        SheetAction::SaveFailed(text),
                    )))
                } else {
                    state.row_errors.insert(name, text.clone());
                    toast(state, text)
                }
            }
        },
        Action::Tick => {
            state.create_elapsed += 1;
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

fn run_create(
    state: &mut MachinesState,
    config: MachineConfig,
    delete_first: bool,
) -> Effect<Action> {
    let name = config.name.clone();
    state.creating = Some(name.clone());
    state.creating_config = Some(config.clone());
    state.create_elapsed = 0;
    state.row_errors.remove(&name);
    state.selection = Some(name.clone());
    state.target.set(Some(TargetId::colima(&name)));
    state.detail = DetailState::default();
    let run = Effect::run_with("create machine", move |deps, send| async move {
        if delete_first {
            let _ = deps
                .clients
                .machines
                .delete(&TargetId::colima(&name), true)
                .await;
        }
        let result = deps.clients.machines.create(config).await.map(|_| ());
        let leftover = if result.is_err() {
            deps.clients
                .machines
                .list()
                .await
                .map(|l| l.iter().any(|m| m.name == name))
                .unwrap_or(false)
        } else {
            false
        };
        send.send(Action::CreateFinished {
            name,
            result,
            leftover,
        });
    });
    Effect::merge([run, ticker()])
}

fn run_edit(config: MachineConfig, _from_sheet: bool) -> Effect<Action> {
    let name = config.name.clone();
    Effect::run_with("edit machine", move |deps, send| async move {
        let result = deps.clients.machines.edit(config).await;
        send.send(Action::EditFinished { name, result });
    })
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
    run_edit(config, false)
}
