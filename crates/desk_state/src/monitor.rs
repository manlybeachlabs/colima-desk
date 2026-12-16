// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Activity Monitor page's state. Twin of `Sources/FeatureMonitor`: targets (Colima machines and Docker hosts) and the containers
//! running on them, with figures that refresh while the page is open; sort, fold, pause, update frequency and Stop (which asks first).
//!
//! Every target has two streams while it runs: its usage (Colima machines) and its containers' stats. Both are cancellable by the target.
//! Samples carry the clock's time (`deps.clock.now()`), so the update frequency and the chart history are tested with the test clock.

use crate::app::Page;
use crate::deps::NavigationRequest;
use crate::{Deps, Effect, Shared};
use desk_model::{
    Container, ContainerAction, ContainerStats, DeskError, ErrorCode, Machine, MachineStatus,
    Reachability, TargetId, TargetKind, VmUsage,
};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

/// The figures of one row.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Figures {
    /// Percent; a machine's is of all its CPUs, a container's of one CPU.
    pub cpu: f64,
    pub memory_bytes: i64,
    /// Memory the row may use (machine memory, container limit); 0 when unknown.
    pub memory_limit_bytes: i64,
    pub network_bytes_per_second: f64,
    pub disk_bytes_per_second: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Column {
    Name,
    Cpu,
    Memory,
    Network,
    Disk,
}

impl Column {
    pub const ALL: [Column; 5] = [
        Column::Name,
        Column::Cpu,
        Column::Memory,
        Column::Network,
        Column::Disk,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Column::Name => "Name",
            Column::Cpu => "CPU",
            Column::Memory => "Memory",
            Column::Network => "Network",
            Column::Disk => "Disk",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Column::Name => "name",
            Column::Cpu => "cpu",
            Column::Memory => "memory",
            Column::Network => "network",
            Column::Disk => "disk",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub column: Column,
    pub ascending: bool,
}

/// How often the figures change on screen (Update Frequency): the streams sample about once a second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Frequency {
    EverySecond,
    EveryTwoSeconds,
    EveryFiveSeconds,
}

impl Frequency {
    pub const ALL: [Frequency; 3] = [
        Frequency::EverySecond,
        Frequency::EveryTwoSeconds,
        Frequency::EveryFiveSeconds,
    ];
    pub fn seconds(self) -> f64 {
        match self {
            Frequency::EverySecond => 1.0,
            Frequency::EveryTwoSeconds => 2.0,
            Frequency::EveryFiveSeconds => 5.0,
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Frequency::EverySecond => "Every Second",
            Frequency::EveryTwoSeconds => "Every 2 Seconds",
            Frequency::EveryFiveSeconds => "Every 5 Seconds",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Frequency::EverySecond => "1",
            Frequency::EveryTwoSeconds => "2",
            Frequency::EveryFiveSeconds => "5",
        }
    }
    /// A sample that comes `elapsed` seconds after the last one shown is shown (a quarter second early counts: the streams drift).
    pub fn shows(self, elapsed: Option<f64>) -> bool {
        match (self, elapsed) {
            (Frequency::EverySecond, _) | (_, None) => true,
            (f, Some(e)) => e >= f.seconds() - 0.25,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ContainerRow {
    pub id: String,
    pub name: String,
    pub figures: Figures,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TargetRow {
    pub id: TargetId,
    /// "default", "work", or a host's name.
    pub name: String,
    /// A Colima machine (it has its own usage stream, Stop and a Machines page).
    pub is_colima: bool,
    pub status: MachineStatus,
    pub cpus: u32,
    /// None while stopped or before the first sample.
    pub figures: Option<Figures>,
    pub containers: Vec<ContainerRow>,
}

impl TargetRow {
    pub fn running(&self) -> bool {
        self.status == MachineStatus::Running
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Loading,
    Loaded,
    Failed(DeskError),
}

/// What Stop acts on.
#[derive(Clone, Debug, PartialEq)]
pub enum StopTarget {
    Machine {
        target: TargetId,
        name: String,
    },
    Container {
        target: TargetId,
        id: String,
        name: String,
    },
}

impl StopTarget {
    pub fn name(&self) -> &str {
        match self {
            StopTarget::Machine { name, .. } | StopTarget::Container { name, .. } => name,
        }
    }
    pub fn title(&self) -> String {
        format!("Stop {}?", self.name())
    }
    pub fn message(&self) -> &'static str {
        match self {
            StopTarget::Machine { .. } => "Its containers stop too, and docker commands that use it stop working until you start it again.",
            StopTarget::Container { .. } => "The container stops; start it again from Containers.",
        }
    }
}

/// A row id of the table: `m:<target>` or `c:<target>|<container>`.
pub fn machine_row_id(target: &TargetId) -> String {
    format!("m:{target}")
}
pub fn container_row_id(target: &TargetId, id: &str) -> String {
    format!("c:{target}|{id}")
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Totals {
    pub machines: usize,
    pub containers: usize,
    /// Percent of all CPUs of the running machines.
    pub cpu: f64,
    pub memory_bytes: i64,
    pub memory_limit_bytes: i64,
    pub network_bytes_per_second: f64,
    pub disk_bytes_per_second: f64,
}

/// What the page shows instead of its table when nothing runs (the engine-off state).
#[derive(Clone, Debug, PartialEq)]
pub enum EngineOff {
    NoColima,
    NoMachine,
    Stopped {
        machine: String,
        other_running: Option<String>,
    },
    Starting {
        machine: String,
    },
    Failed {
        machine: String,
    },
}

/// One point of the chart history: the totals at a second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HistoryPoint {
    /// Seconds on the clock.
    pub at: f64,
    pub cpu: f64,
    pub memory_bytes: i64,
    pub network: f64,
    pub disk: f64,
}

pub const HISTORY_SECONDS: f64 = 120.0;

/// The top of the CPU chart in percent and of the memory chart in bytes ([`MonitorState::chart_tops`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChartTops {
    pub cpu: f64,
    pub memory_bytes: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MonitorState {
    pub target: Shared<Option<TargetId>>,
    pub phase: Phase,
    pub colima_installed: bool,
    pub targets: Vec<TargetRow>,
    /// None: the table's own order (names).
    pub sort: Option<Sort>,
    pub folded: BTreeSet<TargetId>,
    pub selection: Option<String>,
    pub paused: bool,
    /// Not saved: every visit of the page starts at every second.
    pub frequency: Frequency,
    pub pending_stop: Option<StopTarget>,
    pub stopping: Option<StopTarget>,
    pub toast: Option<String>,
    /// Samples that came in; one number so a test can see the refresh.
    pub samples: u64,
    pub history: Vec<HistoryPoint>,
    shown_at: BTreeMap<String, f64>,
    previous: BTreeMap<String, ContainerStats>,
    names: BTreeMap<String, String>,
    watching: BTreeSet<TargetId>,
    ended: BTreeSet<TargetId>,
}

impl MonitorState {
    pub fn new(target: Shared<Option<TargetId>>) -> Self {
        Self {
            target,
            phase: Phase::Loading,
            colima_installed: true,
            targets: vec![],
            sort: None,
            folded: BTreeSet::new(),
            selection: None,
            paused: false,
            frequency: Frequency::EverySecond,
            pending_stop: None,
            stopping: None,
            toast: None,
            samples: 0,
            history: vec![],
            shown_at: BTreeMap::new(),
            previous: BTreeMap::new(),
            names: BTreeMap::new(),
            watching: BTreeSet::new(),
            ended: BTreeSet::new(),
        }
    }

    /// A target row first, containers in the sort order under it.
    pub fn rows(&self) -> Vec<TargetRow> {
        let mut rows = self.targets.clone();
        order(&mut rows, self.sort, |r| r.name.clone(), |r| r.figures);
        for r in rows.iter_mut() {
            order(
                &mut r.containers,
                self.sort,
                |c| c.name.clone(),
                |c| Some(c.figures),
            );
        }
        rows
    }

    pub fn totals(&self) -> Totals {
        let mut t = Totals::default();
        let (mut weight, mut cpus) = (0.0, 0.0);
        for row in self.targets.iter().filter(|r| r.running()) {
            t.machines += 1;
            t.containers += row.containers.len();
            if let Some(f) = row.figures {
                weight += f.cpu * f64::from(row.cpus.max(1));
                t.memory_bytes += f.memory_bytes;
                t.memory_limit_bytes += f.memory_limit_bytes;
            }
            cpus += f64::from(row.cpus.max(1));
            for c in &row.containers {
                t.network_bytes_per_second += c.figures.network_bytes_per_second;
                t.disk_bytes_per_second += c.figures.disk_bytes_per_second;
            }
        }
        t.cpu = if cpus > 0.0 { weight / cpus } else { 0.0 };
        t
    }

    /// Where the CPU and memory charts end (finding N10). CPU: 100 %, or the next hundred above what was seen (a host's containers
    /// can use several cores). Memory: the memory of the running machines, or, where the engine does not say (Docker, a remote host),
    /// the next whole gigabyte above what was seen; never zero, so the axis is in GB and not "0 MB" at every tick.
    pub fn chart_tops(&self) -> ChartTops {
        let t = self.totals();
        let seen_cpu = self.history.iter().map(|p| p.cpu).fold(t.cpu, f64::max);
        let seen_memory = self
            .history
            .iter()
            .map(|p| p.memory_bytes)
            .fold(t.memory_bytes, i64::max);
        const GIB: i64 = 1 << 30;
        let memory_bytes = if t.memory_limit_bytes > 0 {
            t.memory_limit_bytes.max(seen_memory)
        } else {
            ((seen_memory + GIB - 1) / GIB).max(1) * GIB
        };
        ChartTops {
            cpu: ((seen_cpu / 100.0).ceil().max(1.0)) * 100.0,
            memory_bytes,
        }
    }

    pub fn running_count(&self) -> usize {
        self.targets.iter().filter(|r| r.running()).count()
    }

    /// "2 machines running · 24 containers"; for a Docker or SSH target, which is not a machine, only "24 containers" (finding L-new 3).
    pub fn subtitle(&self) -> Option<String> {
        if self.phase != Phase::Loaded {
            return None;
        }
        let t = self.totals();
        let containers = format!(
            "{} {}",
            t.containers,
            if t.containers == 1 {
                "container"
            } else {
                "containers"
            }
        );
        let machines = self
            .targets
            .iter()
            .filter(|r| r.running() && r.is_colima)
            .count();
        if machines == 0 && t.machines > 0 {
            return Some(containers);
        }
        Some(format!(
            "{} {} running · {containers}",
            t.machines,
            if t.machines == 1 {
                "machine"
            } else {
                "machines"
            },
        ))
    }

    /// The engine-off state replaces the table when nothing runs (no machine, stopped, starting, failed, Colima missing).
    pub fn engine_off(&self) -> Option<EngineOff> {
        if self.phase != Phase::Loaded || self.running_count() > 0 {
            return None;
        }
        if !self.targets.is_empty() && self.targets.iter().all(|t| !t.is_colima) {
            // Only Docker engines or hosts: the table shows each with its state; nothing here asks for a Colima machine.
            return None;
        }
        if self.targets.is_empty() {
            return Some(if self.colima_installed {
                EngineOff::NoMachine
            } else {
                EngineOff::NoColima
            });
        }
        let first = self
            .targets
            .iter()
            .find(|t| t.is_colima)
            .or(self.targets.first())?;
        let machine = first.name.clone();
        Some(match first.status {
            MachineStatus::Starting => EngineOff::Starting { machine },
            MachineStatus::Error => EngineOff::Failed { machine },
            _ => EngineOff::Stopped {
                machine,
                other_running: None,
            },
        })
    }

    /// What Stop acts on: the selected running machine or container; none when nothing that runs is selected.
    pub fn stop_target(&self) -> Option<StopTarget> {
        let sel = self.selection.as_ref()?;
        if let Some(id) = sel.strip_prefix("m:") {
            let row = self.targets.iter().find(|r| r.id.as_str() == id)?;
            return (row.running() && row.is_colima).then(|| StopTarget::Machine {
                target: row.id.clone(),
                name: row.name.clone(),
            });
        }
        let rest = sel.strip_prefix("c:")?;
        let (tid, cid) = rest.split_once('|')?;
        let row = self.targets.iter().find(|r| r.id.as_str() == tid)?;
        let c = row.containers.iter().find(|c| c.id == cid)?;
        Some(StopTarget::Container {
            target: row.id.clone(),
            id: c.id.clone(),
            name: c.name.clone(),
        })
    }

    /// What Open does with the selected row.
    pub fn open_request(&self) -> Option<NavigationRequest> {
        let sel = self.selection.as_ref()?;
        if let Some(id) = sel.strip_prefix("m:") {
            let row = self.targets.iter().find(|r| r.id.as_str() == id)?;
            return Some(if row.is_colima {
                NavigationRequest::page(Page::Machines).with_selection(row.name.clone())
            } else {
                NavigationRequest::page(Page::Connections).with_selection(row.name.clone())
            });
        }
        let (tid, cid) = sel.strip_prefix("c:")?.split_once('|')?;
        Some(
            NavigationRequest::page(Page::Containers)
                .with_selection(cid)
                .with_target(TargetId::new(tid)),
        )
    }

    fn exists(&self, selection: &str) -> bool {
        self.targets.iter().any(|r| {
            selection == machine_row_id(&r.id)
                || r.containers
                    .iter()
                    .any(|c| selection == container_row_id(&r.id, &c.id))
        })
    }

    /// The rows in the order the table draws them (for the arrow keys).
    pub fn row_ids(&self) -> Vec<String> {
        let mut ids = vec![];
        for r in self.rows() {
            ids.push(machine_row_id(&r.id));
            if !self.folded.contains(&r.id) {
                ids.extend(r.containers.iter().map(|c| container_row_id(&r.id, &c.id)));
            }
        }
        ids
    }
}

fn value(f: Option<Figures>, column: Column) -> f64 {
    let Some(f) = f else { return -1.0 };
    match column {
        Column::Name => 0.0,
        Column::Cpu => f.cpu,
        Column::Memory => f.memory_bytes as f64,
        Column::Network => f.network_bytes_per_second,
        Column::Disk => f.disk_bytes_per_second,
    }
}

/// Natural order of names: "web-2" before "web-10", case blind.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn key(s: &str) -> Vec<(bool, String, u64)> {
        let mut out = vec![];
        let mut digits = String::new();
        let mut text = String::new();
        for ch in s.chars() {
            if ch.is_ascii_digit() {
                if !text.is_empty() {
                    out.push((false, std::mem::take(&mut text).to_lowercase(), 0));
                }
                digits.push(ch);
            } else {
                if !digits.is_empty() {
                    out.push((true, String::new(), digits.parse().unwrap_or(0)));
                    digits.clear();
                }
                text.push(ch);
            }
        }
        if !text.is_empty() {
            out.push((false, text.to_lowercase(), 0));
        }
        if !digits.is_empty() {
            out.push((true, String::new(), digits.parse().unwrap_or(0)));
        }
        out
    }
    key(a).cmp(&key(b))
}

fn order<T>(
    items: &mut [T],
    sort: Option<Sort>,
    name: impl Fn(&T) -> String,
    figures: impl Fn(&T) -> Option<Figures>,
) {
    match sort {
        None => items.sort_by(|a, b| natural_cmp(&name(a), &name(b))),
        Some(Sort {
            column: Column::Name,
            ascending,
        }) => items.sort_by(|a, b| {
            let o = natural_cmp(&name(a), &name(b));
            if ascending {
                o
            } else {
                o.reverse()
            }
        }),
        Some(Sort { column, ascending }) => items.sort_by(|a, b| {
            let (x, y) = (value(figures(a), column), value(figures(b), column));
            if x == y {
                return natural_cmp(&name(a), &name(b));
            }
            let o = x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal);
            if ascending {
                o
            } else {
                o.reverse()
            }
        }),
    }
}

/// Rate of a counter between two samples; 0 for the first sample or a counter that went back.
pub fn rate(now: i64, before: Option<i64>, seconds: f64) -> f64 {
    match before {
        Some(b) if now >= b && seconds > 0.0 => (now - b) as f64 / seconds,
        _ => 0.0,
    }
}

pub fn figures_of(now: &ContainerStats, before: Option<&ContainerStats>) -> Figures {
    let seconds = before
        .map(|b| (now.time - b.time).num_milliseconds() as f64 / 1000.0)
        .unwrap_or(0.0);
    Figures {
        cpu: now.cpu_percent,
        memory_bytes: now.memory_bytes,
        memory_limit_bytes: now.memory_limit_bytes,
        network_bytes_per_second: rate(
            now.network_rx_bytes + now.network_tx_bytes,
            before.map(|b| b.network_rx_bytes + b.network_tx_bytes),
            seconds,
        ),
        disk_bytes_per_second: rate(
            now.block_read_bytes + now.block_write_bytes,
            before.map(|b| b.block_read_bytes + b.block_write_bytes),
            seconds,
        ),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum MonitorAction {
    OnAppear,
    OnDisappear,
    /// The shell's chosen target changed (the shared handle): read the page again for it.
    TargetChanged(Option<TargetId>),
    TargetsLoaded {
        targets: Vec<TargetRow>,
        colima_installed: bool,
    },
    LoadFailed(DeskError),
    ContainersLoaded {
        target: TargetId,
        list: Vec<Container>,
    },
    UsageSampled {
        target: TargetId,
        usage: VmUsage,
        at: f64,
    },
    StatsSampled {
        target: TargetId,
        list: Vec<ContainerStats>,
        at: f64,
    },
    StreamEnded(TargetId),
    RetryTapped,
    RefreshTapped,
    HeaderTapped(Column),
    FoldToggled(TargetId),
    RowSelected(Option<String>),
    OpenTapped,
    PauseToggled,
    MoveSelection(i32),
    PollTick,
    /// Once a second: one point of the chart history.
    ChartTick(f64),
    FrequencyChosen(Frequency),
    StopTapped,
    StopConfirmed,
    StopCancelled,
    StopFinished {
        target: StopTarget,
        error: Option<DeskError>,
    },
    DismissToast,
    /// A button of the engine-off state.
    EngineOffTapped(EngineOffTap),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineOffTap {
    Start,
    CreateDefault,
    Customize,
    Machines,
    CheckAgain,
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Watch,
    Load,
    Poll,
    Chart,
    Target(TargetId),
    Toast,
}

const STREAM_POLL: Duration = Duration::from_millis(100);
const POLL_EVERY: Duration = Duration::from_secs(10);
const TOAST_FOR: Duration = Duration::from_secs(3);

fn is_stream_target(id: &TargetId) -> bool {
    !id.as_str().starts_with("kube/")
}

/// Whether the page's target is one engine that is not a Colima machine (a Docker socket, rootless Docker, Podman, a remote host).
/// The page then shows that engine's containers in one group named after the target and never asks Colima for its machines.
pub fn is_engine_target(target: &Option<TargetId>) -> bool {
    target
        .as_ref()
        .is_some_and(|t| !t.as_str().starts_with("colima/") && !t.as_str().starts_with("kube/"))
}

fn status_of(reachability: &Reachability) -> MachineStatus {
    if reachability.is_reachable() {
        MachineStatus::Running
    } else if matches!(reachability, Reachability::Connecting) {
        MachineStatus::Starting
    } else {
        MachineStatus::Stopped
    }
}

fn load(state: &MonitorState) -> Effect<MonitorAction> {
    let focus = state.target.get();
    Effect::run_with("load targets", move |deps, send| async move {
        let c = &deps.clients;
        let engine_only = is_engine_target(&focus);
        // A target that is not a Colima machine has no `colima list` to read. Colima missing is zero machines, not a failure
        // (the page still has Docker hosts to show); any other failure of the list is one.
        let machines: Vec<Machine> = if engine_only {
            vec![]
        } else {
            match c.machines.list().await {
                Ok(m) => m,
                Err(e) if e.code == ErrorCode::ColimaNotInstalled => vec![],
                Err(e) => {
                    send.send(MonitorAction::LoadFailed(e));
                    return;
                }
            }
        };
        let mut targets: Vec<TargetRow> = machines
            .into_iter()
            .map(|m| TargetRow {
                id: TargetId::colima(&m.name),
                name: m.name,
                is_colima: true,
                status: m.status,
                cpus: m.cpus,
                figures: None,
                containers: vec![],
            })
            .collect();
        // Docker hosts that are not Colima machines (remote hosts, local sockets) show with their reachability.
        if let Ok(list) = c.connections.list().await {
            for s in list {
                if !matches!(s.connection.kind, TargetKind::Docker { .. }) {
                    continue;
                }
                if engine_only && Some(s.connection.id()) != focus {
                    continue;
                }
                targets.push(TargetRow {
                    id: s.connection.id(),
                    name: s.connection.name.clone(),
                    is_colima: false,
                    status: status_of(&s.reachability),
                    cpus: 1,
                    figures: None,
                    containers: vec![],
                });
            }
        }
        // The chosen engine is not in the connection list (it could not be read): still one group, named after the target.
        if let (true, Some(id)) = (engine_only, &focus) {
            if targets.is_empty() {
                let name = id
                    .as_str()
                    .rsplit(['/', ':'])
                    .find(|p| !p.is_empty())
                    .unwrap_or("Docker")
                    .to_string();
                targets.push(TargetRow {
                    id: id.clone(),
                    name,
                    is_colima: false,
                    status: MachineStatus::Running,
                    cpus: 1,
                    figures: None,
                    containers: vec![],
                });
            }
        }
        // Colima is only asked about when the page is about machines.
        let colima_installed = engine_only || c.system.colima_path().await.ok().flatten().is_some();
        send.send(MonitorAction::TargetsLoaded {
            targets,
            colima_installed,
        });
    })
    .cancellable(CancelID::Load, true)
}

fn poll() -> Effect<MonitorAction> {
    Effect::run_with("poll", |deps, send| async move {
        loop {
            deps.clock.sleep(POLL_EVERY).await;
            send.send(MonitorAction::PollTick);
        }
    })
    .cancellable(CancelID::Poll, true)
}

fn chart_clock() -> Effect<MonitorAction> {
    Effect::run_with("chart clock", |deps, send| async move {
        loop {
            deps.clock.sleep(Duration::from_secs(1)).await;
            send.send(MonitorAction::ChartTick(deps.clock.now().as_secs_f64()));
        }
    })
    .cancellable(CancelID::Chart, true)
}

/// The next item of a stream, read by polling on the page's clock (a tenth of a second) rather than by waiting on the channel: a
/// stream's producer runs on its own thread, and waking a waiting task from it would make a headless run non-deterministic
/// (GPUI's test scheduler refuses wake-ups from other threads). None when the stream has closed.
async fn next_item<T>(rx: &async_channel::Receiver<T>, deps: &Deps) -> Option<T> {
    loop {
        match rx.try_recv() {
            Ok(item) => return Some(item),
            Err(async_channel::TryRecvError::Closed) => return None,
            Err(async_channel::TryRecvError::Empty) => deps.clock.sleep(STREAM_POLL).await,
        }
    }
}

fn watch(row: &TargetRow) -> Effect<MonitorAction> {
    let target = row.id.clone();
    let colima = row.is_colima;
    Effect::run_with("watch target", {
        let target = target.clone();
        move |deps, send| async move {
            let stats = &deps.clients.stats;
            let usage = if colima {
                stats.machine(&target).await.ok()
            } else {
                None
            };
            let all = stats.all(&target).await.ok();
            let (t1, s1, d1) = (target.clone(), send.clone(), deps.clone());
            let usage_loop = async move {
                if let Some(rx) = usage {
                    while let Some(Ok(u)) = next_item(&rx, &d1).await {
                        s1.send(MonitorAction::UsageSampled {
                            target: t1.clone(),
                            usage: u,
                            at: d1.clock.now().as_secs_f64(),
                        });
                    }
                }
            };
            let (t2, s2, d2) = (target.clone(), send.clone(), deps.clone());
            let all_loop = async move {
                if let Some(rx) = all {
                    while let Some(Ok(list)) = next_item(&rx, &d2).await {
                        s2.send(MonitorAction::StatsSampled {
                            target: t2.clone(),
                            list,
                            at: d2.clock.now().as_secs_f64(),
                        });
                    }
                }
            };
            futures_lite::future::zip(usage_loop, all_loop).await;
            send.send(MonitorAction::StreamEnded(target));
        }
    })
    .cancellable(CancelID::Target(target), true)
}

fn stop_all(state: &mut MonitorState) -> Effect<MonitorAction> {
    state.watching.clear();
    state.ended.clear();
    let mut effects = vec![
        Effect::cancel(CancelID::Load),
        Effect::cancel(CancelID::Poll),
        Effect::cancel(CancelID::Chart),
    ];
    effects.extend(
        state
            .targets
            .iter()
            .map(|t| Effect::cancel(CancelID::Target(t.id.clone()))),
    );
    Effect::merge(effects)
}

/// The sample of stream `key` shows now under the chosen frequency (and is then the last shown).
fn due(state: &mut MonitorState, key: String, at: f64) -> bool {
    if state.frequency == Frequency::EverySecond {
        return true;
    }
    let elapsed = state.shown_at.get(&key).map(|last| at - last);
    if !state.frequency.shows(elapsed) {
        return false;
    }
    state.shown_at.insert(key, at);
    true
}

pub fn reduce(state: &mut MonitorState, action: MonitorAction) -> Vec<Effect<MonitorAction>> {
    use MonitorAction as A;
    let effect = match action {
        A::OnAppear => {
            let watch_target =
                Effect::observe_shared("target changed", &state.target, A::TargetChanged)
                    .cancellable(CancelID::Watch, true);
            if state.paused {
                return vec![watch_target];
            }
            if state.targets.is_empty() {
                state.phase = Phase::Loading;
            }
            Effect::merge([watch_target, load(state), poll(), chart_clock()])
        }
        A::OnDisappear => Effect::merge([Effect::cancel(CancelID::Watch), stop_all(state)]),
        A::TargetChanged(_) => {
            // Another target: what was read for the old one goes, and the page reads again for the new one.
            state.targets.clear();
            state.selection = None;
            state.history.clear();
            state.phase = Phase::Loading;
            if state.paused {
                return vec![stop_all(state)];
            }
            Effect::merge([stop_all(state), load(state), poll(), chart_clock()])
        }
        A::RetryTapped => {
            state.phase = Phase::Loading;
            Effect::merge([stop_all(state), load(state), poll(), chart_clock()])
        }
        A::RefreshTapped => Effect::merge([stop_all(state), load(state), poll(), chart_clock()]),
        A::PollTick => {
            if state.paused {
                return vec![];
            }
            load(state)
        }
        A::TargetsLoaded {
            targets,
            colima_installed,
        } => {
            state.phase = Phase::Loaded;
            state.colima_installed = colima_installed;
            let known: BTreeMap<TargetId, TargetRow> = state
                .targets
                .iter()
                .map(|t| (t.id.clone(), t.clone()))
                .collect();
            state.targets = targets
                .into_iter()
                .map(|mut row| {
                    if row.running() && !state.ended.contains(&row.id) {
                        if let Some(old) = known.get(&row.id) {
                            row.figures = old.figures;
                            row.containers = old.containers.clone();
                        }
                    }
                    row
                })
                .collect();
            let ids: BTreeSet<TargetId> = state.targets.iter().map(|t| t.id.clone()).collect();
            if let Some(sel) = state.selection.clone() {
                if !state.exists(&sel) {
                    state.selection = None;
                }
            }
            state.folded = state.folded.intersection(&ids).cloned().collect();
            let running: BTreeSet<TargetId> = state
                .targets
                .iter()
                .filter(|t| t.running() && is_stream_target(&t.id))
                .map(|t| t.id.clone())
                .collect();
            // A target that stopped is forgotten; one that runs and is not watched (new, or started elsewhere) gets its streams.
            state.watching = state.watching.intersection(&running).cloned().collect();
            state.ended = state.ended.intersection(&running).cloned().collect();
            if state.paused {
                return vec![];
            }
            let to_watch: Vec<TargetId> = running
                .difference(&state.watching)
                .filter(|t| !state.ended.contains(*t))
                .cloned()
                .collect();
            state.watching.extend(to_watch.iter().cloned());
            Effect::merge(
                to_watch
                    .iter()
                    .filter_map(|id| state.targets.iter().find(|t| &t.id == id))
                    .map(watch)
                    .collect::<Vec<_>>(),
            )
        }
        A::LoadFailed(error) => {
            state.phase = Phase::Failed(error);
            Effect::none()
        }
        A::ContainersLoaded { target, list } => {
            for c in &list {
                state.names.insert(c.id.clone(), c.name.clone());
            }
            if let Some(row) = state.targets.iter_mut().find(|t| t.id == target) {
                for c in row.containers.iter_mut() {
                    if let Some(n) = state.names.get(&c.id) {
                        c.name = n.clone();
                    }
                }
            }
            Effect::none()
        }
        A::UsageSampled { target, usage, at } => {
            if state.paused || !state.targets.iter().any(|t| t.id == target) {
                return vec![];
            }
            if !due(state, format!("u:{target}"), at) {
                return vec![];
            }
            if let Some(row) = state.targets.iter_mut().find(|t| t.id == target) {
                let mut f = row.figures.unwrap_or_default();
                // A probe with no figure (no memory read) leaves the sum of the containers in place, never a 0 % and 0 MB row over
                // containers that use some (r07 M4).
                if usage.memory_used_bytes > 0 {
                    f.cpu = usage.cpu_percent;
                    f.memory_bytes = usage.memory_used_bytes;
                }
                if usage.memory_total_bytes > 0 {
                    f.memory_limit_bytes = usage.memory_total_bytes;
                }
                row.figures = Some(f);
            }
            state.samples += 1;
            Effect::none()
        }
        A::StatsSampled { target, list, at } => {
            if state.paused || !state.targets.iter().any(|t| t.id == target) {
                return vec![];
            }
            if !due(state, format!("s:{target}"), at) {
                return vec![];
            }
            let mut rows = vec![];
            let mut unknown = false;
            for sample in &list {
                let key = format!("{target}/{}", sample.container_id);
                let figures = figures_of(sample, state.previous.get(&key));
                state.previous.insert(key, sample.clone());
                if !state.names.contains_key(&sample.container_id) {
                    unknown = true;
                }
                rows.push(ContainerRow {
                    id: sample.container_id.clone(),
                    name: state
                        .names
                        .get(&sample.container_id)
                        .cloned()
                        .unwrap_or_else(|| sample.container_id.chars().take(12).collect()),
                    figures,
                });
            }
            let prefix = format!("{target}/");
            let live: BTreeSet<String> = list
                .iter()
                .map(|s| format!("{target}/{}", s.container_id))
                .collect();
            state
                .previous
                .retain(|k, _| !k.starts_with(&prefix) || live.contains(k));
            let (net, disk) = rows.iter().fold((0.0, 0.0), |(n, d), r| {
                (
                    n + r.figures.network_bytes_per_second,
                    d + r.figures.disk_bytes_per_second,
                )
            });
            if let Some(row) = state.targets.iter_mut().find(|t| t.id == target) {
                row.containers = rows;
                let mut f = row.figures.unwrap_or_default();
                f.network_bytes_per_second = net;
                f.disk_bytes_per_second = disk;
                if !row.is_colima || f.memory_bytes <= 0 {
                    // A host without a usage stream, or a machine whose probe has no figure yet: its figures are the sum of its
                    // containers (r07 M4).
                    f.cpu = row.containers.iter().map(|c| c.figures.cpu).sum::<f64>()
                        / f64::from(row.cpus.max(1));
                    f.memory_bytes = row.containers.iter().map(|c| c.figures.memory_bytes).sum();
                }
                row.figures = Some(f);
            }
            if let Some(sel) = state.selection.clone() {
                if !state.exists(&sel) {
                    state.selection = None;
                }
            }
            state.samples += 1;
            // An id with no name is asked for again a few samples later, never in parallel.
            if unknown {
                let t = target.clone();
                Effect::run_with("container names", move |deps, send| async move {
                    let list = deps.clients.containers.list(&t).await.unwrap_or_default();
                    send.send(MonitorAction::ContainersLoaded { target: t, list });
                })
                .cancellable(CancelID::Target(target), false)
            } else {
                Effect::none()
            }
        }
        A::StreamEnded(target) => {
            // A stream that dies: its figures go to dashes, the list is read again, and the streams are not restarted unless the
            // target stops and starts again (Refresh also tries again).
            if state.paused || !state.watching.contains(&target) {
                return vec![];
            }
            state.watching.remove(&target);
            state.ended.insert(target.clone());
            if let Some(row) = state.targets.iter_mut().find(|t| t.id == target) {
                row.figures = None;
                row.containers.clear();
            }
            if let Some(sel) = state.selection.clone() {
                if !state.exists(&sel) {
                    state.selection = None;
                }
            }
            Effect::merge([Effect::cancel(CancelID::Target(target)), load(state)])
        }
        A::HeaderTapped(column) => {
            // Name starts ascending, figures start with the biggest; a third press goes back to the table's own order.
            let first = column == Column::Name;
            state.sort = match state.sort {
                Some(s) if s.column == column => {
                    if s.ascending == first {
                        Some(Sort {
                            column,
                            ascending: !first,
                        })
                    } else {
                        None
                    }
                }
                _ => Some(Sort {
                    column,
                    ascending: first,
                }),
            };
            Effect::none()
        }
        A::FoldToggled(id) => {
            if !state.folded.remove(&id) {
                state.folded.insert(id.clone());
                if state
                    .selection
                    .as_deref()
                    .is_some_and(|s| s.starts_with(&format!("c:{id}|")))
                {
                    state.selection = Some(machine_row_id(&id));
                }
            }
            Effect::none()
        }
        A::RowSelected(id) => {
            state.selection = id;
            Effect::none()
        }
        A::OpenTapped => match state.open_request() {
            Some(request) => Effect::fire_and_forget("open", move |deps| async move {
                deps.navigator.open(request);
            }),
            None => Effect::none(),
        },
        A::PauseToggled => {
            state.paused = !state.paused;
            if state.paused {
                stop_all(state)
            } else {
                Effect::merge([load(state), poll(), chart_clock()])
            }
        }
        A::FrequencyChosen(f) => {
            state.frequency = f;
            state.shown_at.clear();
            Effect::none()
        }
        A::StopTapped => {
            state.pending_stop = state.stop_target();
            Effect::none()
        }
        A::StopCancelled => {
            state.pending_stop = None;
            Effect::none()
        }
        A::StopConfirmed => {
            let Some(target) = state.pending_stop.take() else {
                return vec![];
            };
            state.stopping = Some(target.clone());
            Effect::run_with("stop", move |deps, send| async move {
                let c = &deps.clients;
                let result = match &target {
                    StopTarget::Machine { target, .. } => c.machines.stop(target).await,
                    StopTarget::Container { target, id, .. } => {
                        c.containers.act(target, id, ContainerAction::Stop).await
                    }
                };
                send.send(MonitorAction::StopFinished {
                    target,
                    error: result.err(),
                });
            })
        }
        A::StopFinished { target, error } => {
            if state.stopping.as_ref() == Some(&target) {
                state.stopping = None;
            }
            state.toast = Some(match error {
                Some(e) => format!("Couldn't stop {}: {}", target.name(), e.message),
                None => format!("Stopped {}", target.name()),
            });
            Effect::merge([
                load(state),
                Effect::run_with("toast", |deps, send| async move {
                    deps.clock.sleep(TOAST_FOR).await;
                    send.send(MonitorAction::DismissToast);
                })
                .cancellable(CancelID::Toast, true),
            ])
        }
        A::DismissToast => {
            state.toast = None;
            Effect::none()
        }
        A::MoveSelection(step) => {
            let ids = state.row_ids();
            if ids.is_empty() {
                return vec![];
            }
            let current = state
                .selection
                .as_ref()
                .and_then(|s| ids.iter().position(|i| i == s));
            let next = match current {
                Some(i) => (i as i32 + step).clamp(0, ids.len() as i32 - 1) as usize,
                None if step > 0 => 0,
                None => ids.len() - 1,
            };
            state.selection = Some(ids[next].clone());
            Effect::none()
        }
        A::ChartTick(at) => {
            if state.paused || state.running_count() == 0 {
                return vec![];
            }
            let t = state.totals();
            state.history.push(HistoryPoint {
                at,
                cpu: t.cpu,
                memory_bytes: t.memory_bytes,
                network: t.network_bytes_per_second,
                disk: t.disk_bytes_per_second,
            });
            state.history.retain(|p| at - p.at <= HISTORY_SECONDS);
            Effect::none()
        }
        A::EngineOffTapped(tap) => {
            let machine = state.engine_off().and_then(|o| match o {
                EngineOff::Stopped { machine, .. } | EngineOff::Failed { machine } => Some(machine),
                _ => None,
            });
            match tap {
                EngineOffTap::Start => match machine {
                    Some(m) => Effect::run_with("start machine", move |deps, _send| async move {
                        let _ = deps.clients.machines.start(&TargetId::colima(&m)).await;
                    }),
                    None => Effect::none(),
                },
                EngineOffTap::CreateDefault | EngineOffTap::Customize => {
                    Effect::fire_and_forget("customize", |deps| async move {
                        deps.navigator.open(
                            NavigationRequest::page(Page::Machines)
                                .with_selection("new?name=default"),
                        );
                    })
                }
                EngineOffTap::Machines | EngineOffTap::CheckAgain => {
                    Effect::fire_and_forget("machines", |deps| async move {
                        deps.navigator.open(NavigationRequest::page(Page::Machines));
                    })
                }
            }
        }
    };
    vec![effect]
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::ErrorCode;

    fn fig(cpu: f64, mem: i64) -> Figures {
        Figures {
            cpu,
            memory_bytes: mem,
            memory_limit_bytes: 8 << 30,
            network_bytes_per_second: 10.0,
            disk_bytes_per_second: 5.0,
        }
    }

    fn container(id: &str, name: &str, cpu: f64) -> ContainerRow {
        ContainerRow {
            id: id.into(),
            name: name.into(),
            figures: fig(cpu, 100 << 20),
        }
    }

    fn row(name: &str, status: MachineStatus, containers: Vec<ContainerRow>) -> TargetRow {
        TargetRow {
            id: TargetId::colima(name),
            name: name.into(),
            is_colima: true,
            status,
            cpus: 4,
            figures: (status == MachineStatus::Running).then(|| fig(20.0, 2 << 30)),
            containers,
        }
    }

    fn state(rows: Vec<TargetRow>) -> MonitorState {
        let mut s = MonitorState::new(Shared::new(None));
        s.phase = Phase::Loaded;
        s.targets = rows;
        s
    }

    fn step(s: &mut MonitorState, a: MonitorAction) {
        let _ = reduce(s, a);
    }

    fn busy() -> MonitorState {
        state(vec![
            row(
                "work",
                MachineStatus::Running,
                vec![
                    container("c1", "web", 5.0),
                    container("c10", "db", 30.0),
                    container("c2", "api", 12.0),
                ],
            ),
            row(
                "default",
                MachineStatus::Running,
                vec![container("c3", "cache", 1.0)],
            ),
            row("idle", MachineStatus::Stopped, vec![]),
        ])
    }

    #[test]
    fn monitor_s01_the_page_loads_then_shows_the_table() {
        let mut s = MonitorState::new(Shared::new(None));
        assert_eq!(s.phase, Phase::Loading);
        assert_eq!(s.subtitle(), None);
        step(
            &mut s,
            MonitorAction::TargetsLoaded {
                targets: busy().targets,
                colima_installed: true,
            },
        );
        assert_eq!(s.phase, Phase::Loaded);
        assert_eq!(
            s.subtitle().as_deref(),
            Some("2 machines running · 4 containers")
        );
    }

    #[test]
    fn monitor_s03_containers_sit_under_their_running_machine() {
        let s = busy();
        let ids = s.row_ids();
        assert_eq!(ids.first().map(String::as_str), Some("m:colima/default"));
        assert!(ids.contains(&"c:colima/default|c3".to_string()));
        assert!(!ids.iter().any(|i| i.starts_with("c:colima/idle")));
    }

    #[test]
    fn monitor_s05_a_header_sorts_and_a_third_press_goes_back() {
        let mut s = busy();
        step(&mut s, MonitorAction::HeaderTapped(Column::Cpu));
        assert_eq!(
            s.sort,
            Some(Sort {
                column: Column::Cpu,
                ascending: false
            })
        );
        let names: Vec<_> = s
            .rows()
            .iter()
            .find(|r| r.name == "work")
            .unwrap()
            .containers
            .iter()
            .map(|c| c.name.clone())
            .collect();
        assert_eq!(names, ["db", "api", "web"], "the biggest first");
        step(&mut s, MonitorAction::HeaderTapped(Column::Cpu));
        assert_eq!(
            s.sort,
            Some(Sort {
                column: Column::Cpu,
                ascending: true
            })
        );
        step(&mut s, MonitorAction::HeaderTapped(Column::Cpu));
        assert_eq!(s.sort, None);
        step(&mut s, MonitorAction::HeaderTapped(Column::Name));
        assert_eq!(
            s.sort,
            Some(Sort {
                column: Column::Name,
                ascending: true
            })
        );
    }

    #[test]
    fn monitor_s05_names_sort_naturally() {
        use std::cmp::Ordering::*;
        assert_eq!(natural_cmp("web2", "web10"), Less);
        assert_eq!(
            natural_cmp("Api", "api"),
            natural_cmp("api", "Api").reverse()
        );
        assert_eq!(natural_cmp("a", "a"), Equal);
    }

    #[test]
    fn monitor_s06_a_fold_hides_the_containers_and_moves_the_selection_up() {
        let mut s = busy();
        let work = TargetId::colima("work");
        step(
            &mut s,
            MonitorAction::RowSelected(Some(container_row_id(&work, "c1"))),
        );
        step(&mut s, MonitorAction::FoldToggled(work.clone()));
        assert!(s.folded.contains(&work));
        assert_eq!(s.selection.as_deref(), Some("m:colima/work"));
        step(&mut s, MonitorAction::FoldToggled(work.clone()));
        assert!(s.folded.is_empty());
    }

    #[test]
    fn monitor_s07_the_totals_sum_what_runs() {
        let t = busy().totals();
        assert_eq!((t.machines, t.containers), (2, 4));
        assert_eq!(t.memory_bytes, 4 << 30);
        assert!((t.cpu - 20.0).abs() < 1e-9);
        assert!((t.network_bytes_per_second - 40.0).abs() < 1e-9);
    }

    #[test]
    fn monitor_s08_opening_a_row_goes_to_its_page() {
        let mut s = busy();
        step(
            &mut s,
            MonitorAction::RowSelected(Some("m:colima/work".into())),
        );
        assert_eq!(
            s.open_request(),
            Some(NavigationRequest::page(Page::Machines).with_selection("work"))
        );
        step(
            &mut s,
            MonitorAction::RowSelected(Some(container_row_id(&TargetId::colima("work"), "c1"))),
        );
        let r = s.open_request().unwrap();
        assert_eq!(r.page, Page::Containers);
        assert_eq!(r.selection.as_deref(), Some("c1"));
        step(&mut s, MonitorAction::RowSelected(None));
        assert_eq!(s.open_request(), None);
    }

    #[test]
    fn monitor_s09_pause_stops_samples_and_resume_reads_again() {
        let mut s = busy();
        step(&mut s, MonitorAction::PauseToggled);
        assert!(s.paused);
        let before = s.samples;
        step(
            &mut s,
            MonitorAction::UsageSampled {
                target: TargetId::colima("work"),
                usage: desk_model::VmUsage::default(),
                at: 1.0,
            },
        );
        assert_eq!(s.samples, before, "a paused page takes no samples");
        step(&mut s, MonitorAction::PauseToggled);
        assert!(!s.paused);
    }

    /// CASE-MONITOR-45 (r07 M4): a machine whose usage probe has no figure keeps its containers' sum, so the machine row and Total are
    /// never 0 % and 0 MB over containers that use some.
    #[test]
    fn case_monitor_45_a_probe_with_no_figure_keeps_the_containers_sum() {
        let mut s = state(vec![row(
            "work",
            MachineStatus::Running,
            vec![container("a", "web", 2.0), container("b", "db", 1.0)],
        )]);
        s.targets[0].figures = Some(fig(1.5, 200 << 20));
        step(
            &mut s,
            MonitorAction::UsageSampled {
                target: TargetId::colima("work"),
                usage: desk_model::VmUsage::default(),
                at: 1.0,
            },
        );
        let f = s.targets[0].figures.unwrap();
        assert_eq!((f.cpu, f.memory_bytes), (1.5, 200 << 20));
        assert_eq!(s.totals().memory_bytes, 200 << 20);
    }

    #[test]
    fn monitor_s10_nothing_running_is_an_engine_off_state() {
        let mut s = state(vec![row("default", MachineStatus::Stopped, vec![])]);
        assert_eq!(
            s.engine_off(),
            Some(EngineOff::Stopped {
                machine: "default".into(),
                other_running: None
            })
        );
        s.targets.clear();
        assert_eq!(s.engine_off(), Some(EngineOff::NoMachine));
        s.colima_installed = false;
        assert_eq!(s.engine_off(), Some(EngineOff::NoColima));
        s.targets = vec![row("default", MachineStatus::Starting, vec![])];
        assert_eq!(
            s.engine_off(),
            Some(EngineOff::Starting {
                machine: "default".into()
            })
        );
        s.targets = vec![row("default", MachineStatus::Error, vec![])];
        assert_eq!(
            s.engine_off(),
            Some(EngineOff::Failed {
                machine: "default".into()
            })
        );
        assert_eq!(busy().engine_off(), None);
    }

    #[test]
    fn monitor_s11_a_failure_shows_the_error_and_retry_loads_again() {
        let mut s = MonitorState::new(Shared::new(None));
        let e = DeskError::new(ErrorCode::Unknown, "no");
        step(&mut s, MonitorAction::LoadFailed(e.clone()));
        assert_eq!(s.phase, Phase::Failed(e));
        step(&mut s, MonitorAction::RetryTapped);
        assert_eq!(s.phase, Phase::Loading);
    }

    #[test]
    fn monitor_s22_arrow_keys_move_the_selection() {
        let mut s = busy();
        step(&mut s, MonitorAction::MoveSelection(1));
        assert_eq!(s.selection.as_deref(), Some("m:colima/default"));
        step(&mut s, MonitorAction::MoveSelection(1));
        assert_eq!(s.selection.as_deref(), Some("c:colima/default|c3"));
        for _ in 0..50 {
            step(&mut s, MonitorAction::MoveSelection(1));
        }
        assert_eq!(
            s.selection.as_deref(),
            s.row_ids().last().map(String::as_str),
            "stops at the last row"
        );
        step(&mut s, MonitorAction::MoveSelection(-100));
        assert_eq!(s.selection.as_deref(), Some("m:colima/default"));
    }

    #[test]
    fn monitor_s24_rates_come_from_two_samples() {
        assert_eq!(rate(200, Some(100), 2.0), 50.0);
        assert_eq!(rate(200, None, 2.0), 0.0);
        assert_eq!(rate(50, Some(100), 2.0), 0.0, "a counter that went back");
        assert_eq!(rate(200, Some(100), 0.0), 0.0);
    }

    #[test]
    fn monitor_s26_update_frequency_shows_every_nth_second() {
        assert!(Frequency::EverySecond.shows(Some(0.1)));
        assert!(!Frequency::EveryFiveSeconds.shows(Some(2.0)));
        assert!(Frequency::EveryFiveSeconds.shows(Some(4.8)));
        assert!(Frequency::EveryTwoSeconds.shows(None));
        let mut s = busy();
        step(
            &mut s,
            MonitorAction::FrequencyChosen(Frequency::EveryTwoSeconds),
        );
        assert_eq!(s.frequency, Frequency::EveryTwoSeconds);
    }

    #[test]
    fn monitor_s27_stop_asks_then_stops_and_says_so() {
        let mut s = busy();
        step(&mut s, MonitorAction::StopTapped);
        assert_eq!(s.pending_stop, None, "nothing selected, nothing to stop");
        step(
            &mut s,
            MonitorAction::RowSelected(Some("m:colima/work".into())),
        );
        step(&mut s, MonitorAction::StopTapped);
        let target = StopTarget::Machine {
            target: TargetId::colima("work"),
            name: "work".into(),
        };
        assert_eq!(s.pending_stop, Some(target.clone()));
        step(&mut s, MonitorAction::StopCancelled);
        assert_eq!(s.pending_stop, None);
        step(&mut s, MonitorAction::StopTapped);
        step(&mut s, MonitorAction::StopConfirmed);
        assert_eq!(s.stopping, Some(target.clone()));
        step(
            &mut s,
            MonitorAction::StopFinished {
                target: target.clone(),
                error: None,
            },
        );
        assert_eq!(s.stopping, None);
        assert_eq!(s.toast.as_deref(), Some("Stopped work"));
        step(&mut s, MonitorAction::DismissToast);
        assert_eq!(s.toast, None);
        step(
            &mut s,
            MonitorAction::StopFinished {
                target,
                error: Some(DeskError::new(ErrorCode::Unknown, "busy")),
            },
        );
        assert_eq!(s.toast.as_deref(), Some("Couldn't stop work: busy"));
    }

    #[test]
    fn monitor_s30_chart_history_follows_the_clock() {
        let mut s = busy();
        for t in 0..=130 {
            step(&mut s, MonitorAction::ChartTick(t as f64));
        }
        assert_eq!(s.history.len(), 121, "a window of 120 seconds");
        assert_eq!(s.history.first().map(|p| p.at), Some(10.0));
        step(&mut s, MonitorAction::PauseToggled);
        step(&mut s, MonitorAction::ChartTick(200.0));
        assert_eq!(
            s.history.last().map(|p| p.at),
            Some(130.0),
            "paused: no points"
        );
        let mut none = state(vec![row("default", MachineStatus::Stopped, vec![])]);
        step(&mut none, MonitorAction::ChartTick(1.0));
        assert!(none.history.is_empty());
    }

    #[test]
    fn monitor_s30_chart_axes_end_at_the_machine_memory_and_above_the_cpu_seen() {
        // A machine: the memory it has (8 GB in the fixture), CPU to 100 %.
        let mut machine = state(vec![row("work", MachineStatus::Running, vec![])]);
        machine.targets[0].figures = Some(Figures {
            memory_limit_bytes: 8 << 30,
            ..fig(20.0, 2 << 30)
        });
        let tops = machine.chart_tops();
        assert_eq!(tops.memory_bytes, 8 << 30);
        assert_eq!(tops.cpu, 100.0);
        // A Docker host says no memory limit and its containers use 1.25 cores of a host whose cores are not known: the axis is in
        // whole gigabytes above the use, and CPU goes to the next hundred, so the value is on the chart.
        let mut host = row("prod-1", MachineStatus::Running, vec![]);
        host.is_colima = false;
        host.cpus = 1;
        host.figures = Some(Figures {
            memory_limit_bytes: 0,
            ..fig(124.8, (2 << 30) + (400 << 20))
        });
        let tops = state(vec![host]).chart_tops();
        assert_eq!(tops.memory_bytes, 3 << 30, "2.4 GB reads on a 3 GB axis");
        assert_eq!(tops.cpu, 200.0);
        // Nothing runs: still an axis, never zero.
        let idle = state(vec![row("idle", MachineStatus::Stopped, vec![])]);
        assert_eq!(idle.chart_tops().memory_bytes, 1 << 30);
        assert_eq!(idle.chart_tops().cpu, 100.0);
    }

    #[test]
    fn monitor_s30_a_docker_target_is_not_a_machine_in_the_subtitle() {
        let mut host = row(
            "prod-1",
            MachineStatus::Running,
            vec![container("h1", "ci", 40.0), container("h2", "db", 2.0)],
        );
        host.is_colima = false;
        assert_eq!(
            state(vec![host]).subtitle().as_deref(),
            Some("2 containers")
        );
        assert_eq!(
            busy().subtitle().as_deref(),
            Some("2 machines running · 4 containers")
        );
    }

    #[test]
    fn monitor_s31_docker_host_rows() {
        let mut host = row(
            "build-box",
            MachineStatus::Running,
            vec![container("h1", "ci", 40.0)],
        );
        host.is_colima = false;
        host.id = TargetId::new("docker/ssh://build-box");
        let mut s = state(vec![host]);
        step(
            &mut s,
            MonitorAction::RowSelected(Some("m:docker/ssh://build-box".into())),
        );
        assert_eq!(s.stop_target(), None, "a host has no machine to stop");
        assert_eq!(
            s.open_request(),
            Some(NavigationRequest::page(Page::Connections).with_selection("build-box"))
        );
    }
}
