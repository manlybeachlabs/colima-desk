// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The launcher panel and tray menu (docs/spec-linux-platform.md, `linux-S25`..`S18`; behaviour and words from docs/spec-menubar.md).
//!
//! One state for the tray icon, the tray's own menu and the panel window: the machines, how many containers run on each, what the icon
//! shows, whether the desktop has a tray at all, and the one notice Settings shows when it has none. The reducer is pure: it returns client
//! effects (list machines, start, stop) and leaves what only the app can do (open the window, quit) as [`HostCommand`]s in `outbox`.

use crate::{Effect, Reduce, Reducer};
use desk_model::{DeskError, ErrorCode, Machine, MachineStatus, QuitMachines, TargetId};

/// The first item of the menu while an update is downloaded and ready (menubar-S38).
pub const UPDATE_READY_LABEL: &str = "Update Ready: Install and Relaunch…";

/// At most this many machines show; the rest are "N more in Colima Desk…" (menubar-S14).
pub const MAX_MACHINES: usize = 8;
/// A name longer than this is shortened in the middle (`shortened` of the Swift menu).
pub const NAME_LIMIT: usize = 28;
/// At most this many saved connections show (favourites first, then the ones used last); "Connection Manager…" reaches the rest
/// (menubar-S37).
pub const MAX_CONNECTIONS: usize = 5;

/// How a saved connection answers, as its row in the menu says it (menubar-S37).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionState {
    Connected,
    Checking,
    NotAnswering,
    SignInNeeded,
}

impl ConnectionState {
    pub fn words(self) -> &'static str {
        match self {
            ConnectionState::Connected => "Connected",
            ConnectionState::Checking => "Checking…",
            ConnectionState::NotAnswering => "Not answering",
            ConnectionState::SignInNeeded => "Sign in needed",
        }
    }
}

/// A saved connection that is not a Colima machine (a remote Docker host, a local engine, a Kubernetes cluster): its row in the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionRow {
    pub id: TargetId,
    pub name: String,
    pub state: ConnectionState,
    pub favourite: bool,
    pub last_used: Option<desk_model::Timestamp>,
}

impl ConnectionRow {
    /// The row of a connection of the list, `None` for a Colima machine (the Machines section has those).
    pub fn of(status: &desk_model::ConnectionStatus) -> Option<Self> {
        use desk_model::Reachability;
        if matches!(
            status.connection.kind,
            desk_model::TargetKind::Colima { .. }
        ) {
            return None;
        }
        let state = match &status.reachability {
            Reachability::Reachable { .. } => ConnectionState::Connected,
            Reachability::Connecting => ConnectionState::Checking,
            Reachability::Unreachable { error, .. } if error.code == ErrorCode::KubeAuthExpired => {
                ConnectionState::SignInNeeded
            }
            Reachability::Unreachable { .. } => ConnectionState::NotAnswering,
        };
        Some(Self {
            id: status.connection.id(),
            name: status.connection.name.clone(),
            state,
            favourite: status.connection.favourite,
            last_used: status.connection.last_used,
        })
    }
}

/// The saved connections in the menu's order: favourites first, then the one used last, then by name; at most [`MAX_CONNECTIONS`].
pub fn menu_connections(list: &[desk_model::ConnectionStatus]) -> Vec<ConnectionRow> {
    let mut rows: Vec<ConnectionRow> = list.iter().filter_map(ConnectionRow::of).collect();
    rows.sort_by(|a, b| {
        b.favourite
            .cmp(&a.favourite)
            .then(b.last_used.cmp(&a.last_used))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    rows.truncate(MAX_CONNECTIONS);
    rows
}

/// Whether the desktop has a tray (a StatusNotifierWatcher with a host). Decided by `desk_platform` and sent in as an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TrayAvailability {
    /// Not asked yet.
    #[default]
    Unknown,
    Available,
    Missing,
}

/// The icon state of the tray (menubar-S01..S04).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconState {
    Running,
    Changing,
    Stopped,
    Error,
}

impl IconState {
    /// What a screen reader and the tooltip say.
    pub fn description(self) -> &'static str {
        match self {
            IconState::Running => "Colima running",
            IconState::Changing => "Colima changing state",
            IconState::Stopped => "Colima stopped",
            IconState::Error => "Colima error",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Phase {
    /// Nothing read yet.
    #[default]
    Idle,
    Loading,
    Loaded,
    Failed {
        message: String,
        not_installed: bool,
    },
}

/// A running container as the panel lists it (menubar-S24): the name, its Compose project, its published TCP ports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningContainer {
    pub name: String,
    pub project: Option<String>,
    pub ports: Vec<u16>,
}

/// At most this many projects and lone containers show per machine; the rest are "N more in Colima Desk…" (menubar-S26).
pub const MAX_CONTAINER_ENTRIES: usize = 10;

/// One entry of the Containers section: a Compose project (its running containers inside) or a lone container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContainerEntry {
    Project {
        name: String,
        containers: Vec<RunningContainer>,
    },
    Container(RunningContainer),
}

impl ContainerEntry {
    pub fn label(&self) -> String {
        match self {
            ContainerEntry::Project { name, .. } => shortened(name, NAME_LIMIT),
            ContainerEntry::Container(c) => shortened(&c.name, NAME_LIMIT),
        }
    }

    /// The quiet words after the label: "5 running" for a project, "localhost:8080" for a container that publishes a port.
    pub fn detail(&self) -> Option<String> {
        match self {
            ContainerEntry::Project { containers, .. } => {
                Some(format!("{} running", containers.len()))
            }
            ContainerEntry::Container(c) => c.ports.first().map(|p| format!("localhost:{p}")),
        }
    }

    /// How many running containers the entry stands for.
    pub fn count(&self) -> usize {
        match self {
            ContainerEntry::Project { containers, .. } => containers.len(),
            ContainerEntry::Container(_) => 1,
        }
    }
}

/// What the Containers section says of one running machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineContainers {
    pub machine: String,
    /// Projects by name, then lone containers by name; at most [`MAX_CONTAINER_ENTRIES`].
    pub entries: Vec<ContainerEntry>,
    /// The running containers not listed.
    pub more: usize,
    /// The list is not read yet (a machine that runs, no answer so far).
    pub unknown: bool,
}

/// One machine row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineRow {
    pub name: String,
    pub status: MachineStatus,
    /// Running containers, once read (`None` while unknown or when the machine does not run).
    pub running_containers: Option<usize>,
    /// The running containers themselves, as last read (menubar-S24).
    pub containers: Vec<RunningContainer>,
    /// The sentence of a failed start or stop; the row keeps its state (menubar-S09).
    pub problem: Option<String>,
}

/// The one-time notice of Settings when there is no tray (linux-S38).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Notice {
    #[default]
    Hidden,
    Showing,
    /// The person pressed Dismiss; never shown again.
    Dismissed,
}

/// What the app must do that a reducer cannot (the app drains `outbox` after each action).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostCommand {
    OpenWindow,
    OpenSettings,
    /// The Machines page, with `machine` selected when it is named (the "N more" row passes `None`).
    OpenMachines(Option<String>),
    /// The main window comes forward with "Stop <machine>?" and its running containers (menubar-S33).
    AskStop {
        machine: String,
        running: usize,
    },
    /// Quit; the app's own quit question decides about running machines (menubar-S17, S36).
    Quit,
    /// Close the panel window.
    ClosePanel,
    /// Open a saved connection's window, or bring it forward (menubar-S37).
    OpenConnection(TargetId),
    /// Open the Connection Manager (menubar-S37).
    OpenManager,
    /// Hide the main window; the app stays in the tray.
    HideWindow,
    /// "Check for Updates…": the Software Update window opens and checks (menubar-S34, updates-S02).
    CheckForUpdates,
    /// "Update Ready: Install and Relaunch…": the Software Update window opens on the downloaded update (menubar-S38).
    OpenUpdate,
}

/// What closing the last window does (linux-S37).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseOutcome {
    /// There is a tray: the window goes, the app stays.
    HideToTray,
    /// No tray: the app quits (or asks first, as Settings says).
    Quit,
    AskThenQuit,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MenuBarState {
    pub phase: Phase,
    pub machines: Vec<MachineRow>,
    /// The saved connections that are not Colima machines, in the menu's order (menubar-S37).
    pub connections: Vec<ConnectionRow>,
    /// A machine start/stop the person asked for and the client has not answered.
    pub busy: Vec<String>,
    pub tray: TrayAvailability,
    pub notice: Notice,
    pub panel_open: bool,
    /// The version of an update that is downloaded and ready to install (menubar-S38); `None`: none. The item at the top of the menu.
    pub update_ready: Option<String>,
    /// Commands for the app, in order. The app takes them with [`MenuBarState::take_outbox`].
    pub outbox: Vec<HostCommand>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MenuBarAction {
    /// The panel or the tray menu opened: read the machines again (menubar-S10).
    Opened,
    /// The panel closed (focus loss, Escape, an action).
    Closed,
    RetryPressed,
    MachinesRead(Result<Vec<Machine>, DeskError>),
    /// The saved connections were read (menubar-S37); a failed read keeps the rows on show.
    ConnectionsRead(Vec<ConnectionRow>),
    /// A saved connection's row: its window opens (menubar-S37).
    ConnectionPressed(TargetId),
    /// "Connection Manager…" (menubar-S37).
    ManagerPressed,
    /// The running containers of a machine, counted (menubar-S22); a failure leaves the count unknown.
    ContainersRead {
        machine: String,
        result: Result<Vec<RunningContainer>, DeskError>,
    },
    /// A container or project of the Containers section: the window opens on the Containers page (menubar-S27).
    ContainerPressed {
        machine: String,
        name: String,
    },
    /// "Check for Updates…" (menubar-S34): the Software Update window opens and checks.
    CheckForUpdatesPressed,
    /// The updater has an update ready to install (its version), or no longer has one (menubar-S38).
    UpdateReadyChanged(Option<String>),
    /// "Update Ready: Install and Relaunch…" (menubar-S38): the Software Update window opens on it.
    UpdateReadyPressed,
    StartPressed(String),
    StopPressed(String),
    /// A machine start or stop finished.
    Changed {
        machine: String,
        result: Result<(), DeskError>,
    },
    OpenPressed,
    SettingsPressed,
    MorePressed,
    /// "Open in Colima Desk" in a machine's submenu: the Machines page with it selected.
    OpenMachinePressed(String),
    QuitPressed,
    /// `desk_platform` found out whether the desktop has a tray (at start, and again when a watcher comes or goes).
    TrayChecked(TrayAvailability),
    NoticeDismissed,
}

impl MenuBarState {
    /// A fresh state; `notice_dismissed` is the saved choice of Settings (linux-S38).
    pub fn new(notice_dismissed: bool) -> Self {
        Self {
            notice: if notice_dismissed {
                Notice::Dismissed
            } else {
                Notice::Hidden
            },
            ..Self::default()
        }
    }

    pub fn take_outbox(&mut self) -> Vec<HostCommand> {
        std::mem::take(&mut self.outbox)
    }

    fn not_installed(&self) -> bool {
        matches!(
            self.phase,
            Phase::Failed {
                not_installed: true,
                ..
            }
        )
    }

    /// The icon (menubar-S01..S04): an error wins, then changing, then running.
    pub fn icon(&self) -> IconState {
        let failed = matches!(&self.phase, Phase::Failed { .. }) && !self.not_installed();
        if failed
            || self
                .machines
                .iter()
                .any(|m| m.status == MachineStatus::Error || m.problem.is_some())
        {
            IconState::Error
        } else if !self.busy.is_empty() || self.machines.iter().any(|m| m.status.is_busy()) {
            IconState::Changing
        } else if self
            .machines
            .iter()
            .any(|m| m.status == MachineStatus::Running)
        {
            IconState::Running
        } else {
            IconState::Stopped
        }
    }

    /// The first line (menubar-S22).
    pub fn header(&self) -> String {
        match &self.phase {
            Phase::Idle | Phase::Loading if self.machines.is_empty() => {
                return "Looking for machines…".into()
            }
            Phase::Failed {
                not_installed: true,
                ..
            } => return "Colima not installed".into(),
            Phase::Failed { .. } => return "Colima could not be read".into(),
            _ => {}
        }
        if self.machines.is_empty() {
            return "No machines yet".into();
        }
        if let Some(m) = self.machines.iter().find(|m| m.status.is_busy()) {
            let what = if m.status == MachineStatus::Starting {
                "starting"
            } else {
                "stopping"
            };
            return format!("{} {what}…", shortened(&m.name, NAME_LIMIT));
        }
        let running: Vec<&MachineRow> = self
            .machines
            .iter()
            .filter(|m| m.status == MachineStatus::Running)
            .collect();
        let base = match running.len() {
            0 => return "No machine running".into(),
            1 => format!("{} running", shortened(&running[0].name, NAME_LIMIT)),
            n => format!("{n} machines running"),
        };
        match running
            .iter()
            .map(|m| m.running_containers)
            .sum::<Option<usize>>()
        {
            Some(1) => format!("{base} · 1 container"),
            Some(n) => format!("{base} · {n} containers"),
            None => base,
        }
    }

    /// The machine rows that show, and how many are left out (menubar-S14).
    pub fn visible_machines(&self) -> (&[MachineRow], usize) {
        let shown = self.machines.len().min(MAX_MACHINES);
        (&self.machines[..shown], self.machines.len() - shown)
    }

    /// The Containers section (menubar-S24 to S29): for each running machine, its Compose projects by name, then its lone containers by
    /// name, ten entries at most. Stopped machines, paused containers and Kubernetes' own (`k8s_*`) are not listed.
    pub fn containers_section(&self) -> Vec<MachineContainers> {
        self.machines
            .iter()
            .filter(|m| m.status == MachineStatus::Running)
            .map(|m| {
                let mut projects: std::collections::BTreeMap<&str, Vec<RunningContainer>> =
                    Default::default();
                let mut lone: Vec<&RunningContainer> = vec![];
                for c in m.containers.iter().filter(|c| !c.name.starts_with("k8s_")) {
                    match &c.project {
                        Some(p) => projects.entry(p.as_str()).or_default().push(c.clone()),
                        None => lone.push(c),
                    }
                }
                lone.sort_by(|a, b| a.name.cmp(&b.name));
                let mut all: Vec<ContainerEntry> = projects
                    .into_iter()
                    .map(|(name, mut containers)| {
                        containers.sort_by(|a, b| a.name.cmp(&b.name));
                        ContainerEntry::Project {
                            name: name.to_string(),
                            containers,
                        }
                    })
                    .collect();
                all.extend(
                    lone.into_iter()
                        .map(|c| ContainerEntry::Container(c.clone())),
                );
                let more = all
                    .iter()
                    .skip(MAX_CONTAINER_ENTRIES)
                    .map(ContainerEntry::count)
                    .sum();
                all.truncate(MAX_CONTAINER_ENTRIES);
                MachineContainers {
                    machine: m.name.clone(),
                    entries: all,
                    more,
                    unknown: m.running_containers.is_none(),
                }
            })
            .collect()
    }

    /// The words of a machine's state in its row (menubar-S05).
    pub fn state_word(&self, row: &MachineRow) -> &'static str {
        match row.status {
            MachineStatus::Running => "Running",
            MachineStatus::Stopped => "Stopped",
            MachineStatus::Starting => "Starting…",
            MachineStatus::Stopping => "Stopping…",
            MachineStatus::Error => "Error",
        }
    }

    /// True when Start or Stop may show for the machine: never while it is busy (menubar-S08).
    pub fn can_change(&self, row: &MachineRow) -> bool {
        !row.status.is_busy() && !self.busy.contains(&row.name)
    }

    /// What closing the last window does (linux-S37); `quit` is Settings > General "When quitting with machines running".
    pub fn close_outcome(&self, quit: QuitMachines) -> CloseOutcome {
        match self.tray {
            TrayAvailability::Available => CloseOutcome::HideToTray,
            _ => {
                let running = self.machines.iter().any(|m| m.status.is_busy())
                    || self
                        .machines
                        .iter()
                        .any(|m| m.status == MachineStatus::Running);
                if running && quit == QuitMachines::Ask {
                    CloseOutcome::AskThenQuit
                } else {
                    CloseOutcome::Quit
                }
            }
        }
    }

    /// The notice Settings > General shows, if any (linux-S38). It reads this; "Dismiss" sends [`MenuBarAction::NoticeDismissed`].
    pub fn settings_notice(&self) -> Option<&'static str> {
        (self.notice == Notice::Showing).then_some(NO_TRAY_NOTICE)
    }

    /// The panel's and the tray menu's items, in the order of linux-S29 and S06.
    pub fn menu(&self) -> Vec<MenuEntry> {
        let mut out = vec![];
        // An update that is ready comes first (menubar-S38).
        if self.update_ready.is_some() {
            out.push(MenuEntry::Item {
                id: "menubar-update-ready".into(),
                label: UPDATE_READY_LABEL.into(),
                enabled: true,
            });
            out.push(MenuEntry::Separator);
        }
        out.extend([
            MenuEntry::Header(self.header()),
            MenuEntry::Item {
                id: "menubar-open".into(),
                label: "Open Colima Desk".into(),
                enabled: true,
            },
            MenuEntry::Separator,
        ]);
        match &self.phase {
            Phase::Idle | Phase::Loading if self.machines.is_empty() => {
                out.push(MenuEntry::Header("Looking for machines…".into()))
            }
            Phase::Failed {
                message,
                not_installed,
            } => {
                out.push(MenuEntry::Header(if *not_installed {
                    desk_model::install_colima_words().into()
                } else {
                    message.clone()
                }));
                out.push(MenuEntry::Item {
                    id: "menubar-retry".into(),
                    label: if *not_installed {
                        "Check Again"
                    } else {
                        "Try Again"
                    }
                    .into(),
                    enabled: true,
                });
            }
            _ if self.machines.is_empty() => out.push(MenuEntry::Header("No machines yet".into())),
            _ => {
                out.push(MenuEntry::Header("Machines".into()));
                let (rows, hidden) = self.visible_machines();
                for row in rows {
                    let name = shortened(&row.name, NAME_LIMIT);
                    let mut items = vec![];
                    if let Some(problem) = &row.problem {
                        items.push(MenuEntry::Header(problem.clone()));
                    }
                    if self.can_change(row) {
                        let (verb, suffix) = if row.status == MachineStatus::Running {
                            ("Stop", "stop")
                        } else {
                            ("Start", "start")
                        };
                        items.push(MenuEntry::Item {
                            id: format!("menubar-machine-{}-{suffix}", row.name),
                            label: verb.into(),
                            enabled: true,
                        });
                    }
                    items.push(MenuEntry::Item {
                        id: format!("menubar-machine-{}-open", row.name),
                        label: "Open in Colima Desk".into(),
                        enabled: true,
                    });
                    out.push(MenuEntry::Submenu {
                        label: format!("{name} · {}", self.state_word(row)),
                        items,
                    });
                }
                if hidden > 0 {
                    out.push(MenuEntry::Item {
                        id: "menubar-machines-more".into(),
                        label: format!("{hidden} more in Colima Desk…"),
                        enabled: true,
                    });
                }
            }
        }
        out.extend(self.containers_menu());
        out.extend(self.connections_menu());
        out.push(MenuEntry::Separator);
        out.push(MenuEntry::Item {
            id: "menubar-updates".into(),
            label: "Check for Updates…".into(),
            enabled: true,
        });
        out.push(MenuEntry::Item {
            id: "menubar-settings".into(),
            label: "Settings…".into(),
            enabled: true,
        });
        out.push(MenuEntry::Item {
            id: "menubar-quit".into(),
            label: "Quit Colima Desk".into(),
            enabled: true,
        });
        out
    }

    /// The Connections section (menubar-S37): the saved hosts, engines and clusters with their state, then "Connection Manager…".
    fn connections_menu(&self) -> Vec<MenuEntry> {
        let mut out = vec![MenuEntry::Separator];
        if !self.connections.is_empty() {
            out.push(MenuEntry::Header("Connections".into()));
            for c in &self.connections {
                out.push(MenuEntry::Item {
                    id: format!("menubar-connection-{}", c.id.as_str()),
                    label: format!("{} · {}", shortened(&c.name, NAME_LIMIT), c.state.words()),
                    enabled: true,
                });
            }
        }
        out.push(MenuEntry::Item {
            id: "menubar-manager".into(),
            label: "Connection Manager…".into(),
            enabled: true,
        });
        out
    }

    /// The Containers section as menu entries (menubar-S24 to S29); empty when no machine runs.
    fn containers_menu(&self) -> Vec<MenuEntry> {
        let sections = self.containers_section();
        let several = sections.len() > 1;
        let mut out = vec![];
        for section in sections {
            if out.is_empty() {
                out.push(MenuEntry::Separator);
            }
            out.push(MenuEntry::Header(if several {
                format!("Containers on {}", shortened(&section.machine, NAME_LIMIT))
            } else {
                "Containers".into()
            }));
            if section.entries.is_empty() {
                out.push(MenuEntry::Header(
                    if section.unknown {
                        "Updating…"
                    } else {
                        "No containers running"
                    }
                    .into(),
                ));
                continue;
            }
            let item = |machine: &str, c: &RunningContainer| MenuEntry::Item {
                id: format!("menubar-container-{machine}/{}", c.name),
                label: match c.ports.first() {
                    Some(p) => format!("{} · localhost:{p}", shortened(&c.name, NAME_LIMIT)),
                    None => shortened(&c.name, NAME_LIMIT),
                },
                enabled: true,
            };
            for entry in &section.entries {
                out.push(match entry {
                    ContainerEntry::Project { name, containers } => MenuEntry::Submenu {
                        label: format!(
                            "{} · {} running",
                            shortened(name, NAME_LIMIT),
                            containers.len()
                        ),
                        items: containers
                            .iter()
                            .map(|c| item(&section.machine, c))
                            .collect(),
                    },
                    ContainerEntry::Container(c) => item(&section.machine, c),
                });
            }
            if section.more > 0 {
                out.push(MenuEntry::Item {
                    id: "menubar-containers-more".into(),
                    label: format!("{} more in Colima Desk…", section.more),
                    enabled: true,
                });
            }
        }
        out
    }

    /// The action a tray menu item id stands for (the same ids as [`MenuBarState::menu`]); `None` for an id the menu does not have.
    pub fn action_for(&self, id: &str) -> Option<MenuBarAction> {
        match id {
            "menubar-open" => return Some(MenuBarAction::OpenPressed),
            "menubar-settings" => return Some(MenuBarAction::SettingsPressed),
            "menubar-quit" => return Some(MenuBarAction::QuitPressed),
            "menubar-retry" => return Some(MenuBarAction::RetryPressed),
            "menubar-machines-more" => return Some(MenuBarAction::MorePressed),
            "menubar-containers-more" => return Some(MenuBarAction::OpenPressed),
            "menubar-updates" => return Some(MenuBarAction::CheckForUpdatesPressed),
            "menubar-update-ready" => return Some(MenuBarAction::UpdateReadyPressed),
            "menubar-manager" => return Some(MenuBarAction::ManagerPressed),
            _ => {}
        }
        if let Some(id) = id.strip_prefix("menubar-connection-") {
            return self
                .connections
                .iter()
                .find(|c| c.id.as_str() == id)
                .map(|c| MenuBarAction::ConnectionPressed(c.id.clone()));
        }
        if let Some(rest) = id.strip_prefix("menubar-container-") {
            let (machine, name) = rest.split_once('/')?;
            return Some(MenuBarAction::ContainerPressed {
                machine: machine.to_string(),
                name: name.to_string(),
            });
        }
        let rest = id.strip_prefix("menubar-machine-")?;
        for row in &self.machines {
            if let Some(verb) = rest
                .strip_prefix(row.name.as_str())
                .and_then(|r| r.strip_prefix('-'))
            {
                return match verb {
                    "open" => Some(MenuBarAction::OpenMachinePressed(row.name.clone())),
                    "start" => Some(MenuBarAction::StartPressed(row.name.clone())),
                    "stop" => Some(MenuBarAction::StopPressed(row.name.clone())),
                    _ => None,
                };
            }
        }
        None
    }
}

pub const NO_TRAY_NOTICE: &str = "No system tray found. Colima Desk stays in your dock or launcher, and closing the window quits it. On GNOME, the AppIndicator extension adds a tray.";

/// One line of the tray menu or the panel, as data (the platform crate turns it into DBusMenu, the panel into rows).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    /// A disabled line of text.
    Header(String),
    Item {
        id: String,
        label: String,
        enabled: bool,
    },
    Submenu {
        label: String,
        items: Vec<MenuEntry>,
    },
    Separator,
}

/// A long name shortened in the middle (`shortened(_:limit:)` of the Swift menu).
pub fn shortened(name: &str, limit: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= limit {
        return name.to_string();
    }
    let head = (limit - 1) / 2 + 1;
    let tail = limit - 1 - head;
    let mut s: String = chars[..head].iter().collect();
    s.push('…');
    s.extend(&chars[chars.len() - tail..]);
    s
}

/// What can be cancelled: the read of the list, the count of one machine's containers, a start or stop of one machine.
#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Load,
    Connections,
    Count(String),
    Change(String),
}

/// Reads the saved connections (menubar-S37). A failed read sends nothing: the rows on show stay.
fn load_connections() -> Effect<MenuBarAction> {
    Effect::run_with("read the connections", |deps, send| async move {
        if let Ok(list) = deps.clients.connections.list().await {
            send.send(MenuBarAction::ConnectionsRead(menu_connections(&list)));
        }
    })
    .cancellable(CancelID::Connections, true)
}

fn load() -> Vec<Effect<MenuBarAction>> {
    vec![
        Effect::run_with("read the machines", |deps, send| async move {
            send.send(MenuBarAction::MachinesRead(
                deps.clients.machines.list().await,
            ));
        })
        .cancellable(CancelID::Load, true),
    ]
}

/// The host ports a container publishes over TCP, lowest first, each once.
fn running_tcp_ports(c: &desk_model::Container) -> Vec<u16> {
    let mut ports: Vec<u16> = c
        .ports
        .iter()
        .filter(|p| p.proto == "tcp")
        .filter_map(|p| p.host_port)
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

fn count_containers(machine: String) -> Effect<MenuBarAction> {
    let id = CancelID::Count(machine.clone());
    Effect::run_with(
        "count the running containers",
        move |deps, send| async move {
            let result = deps
                .clients
                .containers
                .list(&TargetId::colima(&machine))
                .await
                .map(|list| {
                    list.iter()
                        .filter(|c| c.state.is_running())
                        .map(|c| RunningContainer {
                            name: c.name.clone(),
                            project: c.compose_project.clone(),
                            ports: running_tcp_ports(c),
                        })
                        .collect()
                });
            send.send(MenuBarAction::ContainersRead { machine, result });
        },
    )
    .cancellable(id, true)
}

/// The panel's reducer, for a store: [`reduce`] as a `Reducer`.
pub fn reducer() -> impl Reducer<State = MenuBarState, Action = MenuBarAction> {
    Reduce::new(reduce)
}

pub fn reduce(state: &mut MenuBarState, action: MenuBarAction) -> Vec<Effect<MenuBarAction>> {
    use MenuBarAction::*;
    match action {
        Opened => {
            state.panel_open = true;
            // The rows (or the failure) already on show stay while the list is read again (menubar-S10).
            if state.machines.is_empty() {
                state.phase = Phase::Loading;
            }
            let mut effects = load();
            effects.push(load_connections());
            effects
        }
        ConnectionsRead(rows) => {
            state.connections = rows;
            vec![]
        }
        ConnectionPressed(id) => {
            state.outbox.push(HostCommand::OpenConnection(id));
            state.outbox.push(HostCommand::ClosePanel);
            vec![]
        }
        ManagerPressed => {
            state.outbox.push(HostCommand::OpenManager);
            state.outbox.push(HostCommand::ClosePanel);
            vec![]
        }
        Closed => {
            state.panel_open = false;
            // What the panel was still reading is not wanted any more.
            let mut gone = vec![
                Effect::cancel(CancelID::Load),
                Effect::cancel(CancelID::Connections),
            ];
            gone.extend(
                state
                    .machines
                    .iter()
                    .map(|m| Effect::cancel(CancelID::Count(m.name.clone()))),
            );
            gone
        }
        RetryPressed => {
            state.phase = Phase::Loading;
            load()
        }
        MachinesRead(Ok(list)) => {
            let old = std::mem::take(&mut state.machines);
            state.machines = list
                .iter()
                .map(|m| {
                    let before = old.iter().find(|o| o.name == m.name);
                    MachineRow {
                        name: m.name.clone(),
                        status: m.status,
                        running_containers: before
                            .filter(|_| m.status == MachineStatus::Running)
                            .and_then(|o| o.running_containers),
                        containers: before
                            .filter(|_| m.status == MachineStatus::Running)
                            .map(|o| o.containers.clone())
                            .unwrap_or_default(),
                        problem: before
                            .filter(|o| o.status == m.status)
                            .and_then(|o| o.problem.clone()),
                    }
                })
                .collect();
            state
                .busy
                .retain(|b| state.machines.iter().any(|m| &m.name == b));
            state.phase = Phase::Loaded;
            list.iter()
                .filter(|m| m.status == MachineStatus::Running)
                .map(|m| count_containers(m.name.clone()))
                .collect()
        }
        MachinesRead(Err(error)) => {
            state.phase = Phase::Failed {
                not_installed: error.code == ErrorCode::ColimaNotInstalled,
                message: error.message,
            };
            vec![]
        }
        ContainersRead { machine, result } => {
            if let Some(row) = state.machines.iter_mut().find(|m| m.name == machine) {
                match result {
                    Ok(list) => {
                        row.running_containers = Some(list.len());
                        row.containers = list;
                    }
                    // A failed read leaves the last list (menubar-S30) and the count unknown.
                    Err(_) => row.running_containers = None,
                }
            }
            vec![]
        }
        ContainerPressed { .. } => {
            state.outbox.push(HostCommand::OpenWindow);
            state.outbox.push(HostCommand::ClosePanel);
            vec![]
        }
        CheckForUpdatesPressed => {
            state.outbox.push(HostCommand::CheckForUpdates);
            state.outbox.push(HostCommand::ClosePanel);
            vec![]
        }
        UpdateReadyChanged(version) => {
            state.update_ready = version;
            vec![]
        }
        UpdateReadyPressed => {
            state.outbox.push(HostCommand::OpenUpdate);
            state.outbox.push(HostCommand::ClosePanel);
            vec![]
        }
        StartPressed(name) => {
            let Some(row) = state.machines.iter_mut().find(|m| m.name == name) else {
                return vec![];
            };
            if row.status.is_busy() || state.busy.contains(&name) {
                return vec![];
            }
            row.problem = None;
            row.status = MachineStatus::Starting;
            state.busy.push(name.clone());
            let id = CancelID::Change(name.clone());
            vec![
                Effect::run_with("start a machine", move |deps, send| async move {
                    let result = deps.clients.machines.start(&TargetId::colima(&name)).await;
                    send.send(Changed {
                        machine: name,
                        result,
                    });
                })
                .cancellable(id, false),
            ]
        }
        StopPressed(name) => {
            let Some(row) = state.machines.iter_mut().find(|m| m.name == name) else {
                return vec![];
            };
            if row.status.is_busy() || state.busy.contains(&name) {
                return vec![];
            }
            let running = row.running_containers.unwrap_or(0);
            if running > 0 {
                // A machine's stop ends all its containers: the main window asks first (menubar-S33).
                state.outbox.push(HostCommand::AskStop {
                    machine: name,
                    running,
                });
                state.outbox.push(HostCommand::ClosePanel);
                return vec![];
            }
            row.problem = None;
            row.status = MachineStatus::Stopping;
            state.busy.push(name.clone());
            let id = CancelID::Change(name.clone());
            vec![
                Effect::run_with("stop a machine", move |deps, send| async move {
                    let result = deps.clients.machines.stop(&TargetId::colima(&name)).await;
                    send.send(Changed {
                        machine: name,
                        result,
                    });
                })
                .cancellable(id, false),
            ]
        }
        Changed { machine, result } => {
            state.busy.retain(|b| b != &machine);
            if let (Err(error), Some(row)) = (
                &result,
                state.machines.iter_mut().find(|m| m.name == machine),
            ) {
                // The machine keeps its state; the row says why (menubar-S09). The read below confirms what it is.
                row.problem = Some(error.message.clone());
                row.status = match row.status {
                    MachineStatus::Starting => MachineStatus::Stopped,
                    MachineStatus::Stopping => MachineStatus::Running,
                    other => other,
                };
            }
            // Read again: the real state, and the container counts.
            load()
        }
        OpenPressed => {
            state.outbox.push(HostCommand::OpenWindow);
            state.outbox.push(HostCommand::ClosePanel);
            vec![]
        }
        SettingsPressed => {
            state.outbox.push(HostCommand::OpenSettings);
            state.outbox.push(HostCommand::ClosePanel);
            vec![]
        }
        MorePressed => {
            state.outbox.push(HostCommand::OpenMachines(None));
            state.outbox.push(HostCommand::ClosePanel);
            vec![]
        }
        OpenMachinePressed(name) => {
            state.outbox.push(HostCommand::OpenMachines(Some(name)));
            state.outbox.push(HostCommand::ClosePanel);
            vec![]
        }
        QuitPressed => {
            state.outbox.push(HostCommand::ClosePanel);
            state.outbox.push(HostCommand::Quit);
            vec![]
        }
        TrayChecked(availability) => {
            state.tray = availability;
            state.notice = match (availability, state.notice) {
                (TrayAvailability::Missing, Notice::Hidden) => Notice::Showing,
                (TrayAvailability::Available, Notice::Showing) => Notice::Hidden,
                (_, other) => other,
            };
            vec![]
        }
        NoticeDismissed => {
            state.notice = Notice::Dismissed;
            vec![]
        }
    }
}

#[cfg(test)]
mod tests {
    //! The panel's reducer on `TcaStore`, as the Swift `MenuBarFeatureTests` use `TestStore`: every send names what changed. A flow that
    //! reads a whole world turns exhaustivity off for the read, then back on.
    use super::*;
    use crate::{Deps, Exhaustivity, TcaStore};
    use desk_fakes::World;
    use std::time::Duration;

    type Store = TcaStore<MenuBarState, MenuBarAction>;

    fn store_with(world: &str, state: MenuBarState) -> Store {
        let clients = World::load(world)
            .unwrap()
            .with_delay(Duration::ZERO)
            .clients();
        TcaStore::with_reducer(state, reducer(), Deps::test().with_clients(clients))
    }

    fn store(world: &str) -> Store {
        store_with(world, MenuBarState::default())
    }

    /// The panel opened and its machines read (the read is not the subject: exhaustivity is off for it, then on).
    fn opened(world: &str) -> Store {
        let mut s = store(world);
        s.exhaustivity(Exhaustivity::Off);
        s.send(MenuBarAction::Opened, |_| {});
        s.skip_received();
        s.exhaustivity(Exhaustivity::On);
        s
    }

    /// What the effects of the last send answered, handled without asserting it (the answer is not the subject).
    fn settle(s: &mut Store) {
        s.exhaustivity(Exhaustivity::Off);
        s.skip_received();
        s.exhaustivity(Exhaustivity::On);
    }

    fn row<'a>(s: &'a MenuBarState, name: &str) -> &'a MachineRow {
        s.machines.iter().find(|m| m.name == name).unwrap()
    }

    #[test]
    fn linux_s30_the_panel_loads_and_the_header_counts_containers() {
        let mut s = store("busy-20");
        s.send(MenuBarAction::Opened, |s| {
            s.panel_open = true;
            s.phase = Phase::Loading;
        });
        assert_eq!(s.state().header(), "Looking for machines…");
        s.exhaustivity(Exhaustivity::Off);
        s.receive_where(|a| matches!(a, MenuBarAction::MachinesRead(Ok(_))), |_| {});
        s.skip_received();
        s.exhaustivity(Exhaustivity::On);
        s.finish();
        let state = s.state();
        assert_eq!(state.phase, Phase::Loaded);
        assert_eq!(state.machines.len(), 2);
        let running = row(state, "default").running_containers.unwrap();
        assert!(running > 0);
        assert_eq!(
            state.header(),
            format!("default running · {running} containers")
        );
        assert_eq!(state.menu()[3], MenuEntry::Header("Machines".to_string()));
        match &state.menu()[4] {
            MenuEntry::Submenu { label, .. } => assert_eq!(label, "default · Running"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn linux_s30_the_header_words_for_every_case() {
        let s = opened("two-running");
        assert!(s.state().header().starts_with("2 machines running · "));
        let s = opened("all-stopped");
        assert_eq!(s.state().header(), "No machine running");
        let s = opened("empty");
        assert_eq!(s.state().header(), "No machines yet");
        let s = opened("no-colima");
        assert_eq!(s.state().header(), "Colima not installed");
        assert!(s.state().menu().iter().any(|e| matches!(e,
            MenuEntry::Item { label, .. } if label == "Check Again")));
        assert_eq!(s.state().icon(), IconState::Stopped);
    }

    #[test]
    fn linux_s30_more_than_eight_machines_show_eight_and_a_more_row() {
        let mut state = MenuBarState {
            phase: Phase::Loaded,
            ..Default::default()
        };
        for i in 0..11 {
            state.machines.push(MachineRow {
                name: format!("m{i}"),
                status: MachineStatus::Stopped,
                running_containers: None,
                containers: vec![],
                problem: None,
            });
        }
        assert_eq!(state.visible_machines().0.len(), 8);
        assert!(state.menu().iter().any(|e| matches!(e,
            MenuEntry::Item { label, .. } if label == "3 more in Colima Desk…")));
        let long = "a-very-long-machine-name-that-keeps-going-and-going";
        let short = shortened(long, NAME_LIMIT);
        assert_eq!(short.chars().count(), NAME_LIMIT);
        assert!(short.contains('…'));
        // "N more" opens the Machines page and closes the panel
        let mut s = store_with("busy-20", state);
        s.send(MenuBarAction::MorePressed, |s| {
            s.outbox = vec![HostCommand::OpenMachines(None), HostCommand::ClosePanel];
        });
        s.finish();
    }

    #[test]
    fn linux_s26_the_icon_state_follows_the_machines() {
        let mut s = opened("busy-20");
        assert_eq!(s.state().icon(), IconState::Running);
        assert_eq!(s.state().icon().description(), "Colima running");
        s.send(MenuBarAction::StartPressed("work".into()), |s| {
            let r = s.machines.iter_mut().find(|m| m.name == "work").unwrap();
            r.status = MachineStatus::Starting;
            s.busy.push("work".into());
        });
        assert_eq!(s.state().icon(), IconState::Changing);
        assert_eq!(s.state().icon().description(), "Colima changing state");
        settle(&mut s);
        let s = opened("all-stopped");
        assert_eq!(s.state().icon(), IconState::Stopped);
        // reading the machines fails: the icon shows an error
        let s = opened("error");
        assert!(matches!(s.state().phase, Phase::Failed { .. }));
        assert_eq!(s.state().icon(), IconState::Error);
    }

    #[test]
    fn linux_s30_the_panel_lists_projects_then_lone_containers_of_each_running_machine() {
        // review N14: Swift's tray has a Containers section (menubar-S24 to S29); linux-S30 takes it for parity.
        let s = opened("busy-20");
        let sections = s.state().containers_section();
        assert_eq!(sections.len(), 1, "the running machine only, not `work`");
        assert_eq!(sections[0].machine, "default");
        let labels: Vec<String> = sections[0].entries.iter().map(|e| e.label()).collect();
        assert_eq!(
            labels,
            ["blog", "metrics", "shop", "cache", "dev-ubuntu", "docs"]
        );
        let details: Vec<Option<String>> = sections[0].entries.iter().map(|e| e.detail()).collect();
        assert_eq!(details[2].as_deref(), Some("5 running"));
        assert_eq!(details[3].as_deref(), Some("localhost:6380"));
        assert_eq!(sections[0].more, 0);
        // A machine that is stopped lists nothing.
        let s = opened("all-stopped");
        assert!(s.state().containers_section().is_empty());
    }

    #[test]
    fn linux_s30_check_for_updates_opens_the_software_update_window() {
        // menubar-S34: Check for Updates… no longer says its answer in a line; the Software Update window opens and checks.
        let mut s = opened("busy-20");
        s.send(MenuBarAction::CheckForUpdatesPressed, |s| {
            s.outbox = vec![HostCommand::CheckForUpdates, HostCommand::ClosePanel]
        });
        s.finish();
    }

    #[test]
    fn menubar_s38_an_update_that_is_ready_is_the_first_item_and_opens_the_window() {
        let mut s = opened("busy-20");
        assert!(!s
            .state()
            .menu()
            .iter()
            .any(|e| matches!(e, MenuEntry::Item { id, .. } if id == "menubar-update-ready")));
        s.send(
            MenuBarAction::UpdateReadyChanged(Some("0.3.2".into())),
            |s| s.update_ready = Some("0.3.2".into()),
        );
        let menu = s.state().menu();
        assert_eq!(
            menu[0],
            MenuEntry::Item {
                id: "menubar-update-ready".into(),
                label: "Update Ready: Install and Relaunch…".into(),
                enabled: true
            }
        );
        assert_eq!(menu[1], MenuEntry::Separator);
        let pressed = s.state().action_for("menubar-update-ready").unwrap();
        assert_eq!(pressed, MenuBarAction::UpdateReadyPressed);
        s.send(pressed, |s| {
            s.outbox = vec![HostCommand::OpenUpdate, HostCommand::ClosePanel]
        });
        // installed, skipped or applied: the item goes
        s.send(MenuBarAction::UpdateReadyChanged(None), |s| {
            s.update_ready = None
        });
        assert!(!s
            .state()
            .menu()
            .iter()
            .any(|e| matches!(e, MenuEntry::Item { id, .. } if id == "menubar-update-ready")));
        s.finish();
    }

    #[test]
    fn linux_s33_start_shows_starting_then_the_real_state() {
        let mut s = opened("busy-20");
        assert_eq!(row(s.state(), "work").status, MachineStatus::Stopped);
        s.send(MenuBarAction::StartPressed("work".into()), |s| {
            let r = s.machines.iter_mut().find(|m| m.name == "work").unwrap();
            r.status = MachineStatus::Starting;
            s.busy.push("work".into());
        });
        assert_eq!(s.state().state_word(row(s.state(), "work")), "Starting…");
        // no Start or Stop while it is busy (menubar-S08): a second press changes nothing and starts nothing
        assert!(!s.state().can_change(row(s.state(), "work")));
        s.exhaustivity(Exhaustivity::Off); // the first Start's answer is already waiting
        s.send(MenuBarAction::StartPressed("work".into()), |_| {});
        assert_eq!(s.state().busy, vec!["work".to_string()]);
        s.exhaustivity(Exhaustivity::On);
        // the client answers, the list is read again
        settle(&mut s);
        s.finish();
        assert!(!s.state().busy.contains(&"work".to_string()));
        assert_eq!(row(s.state(), "work").status, MachineStatus::Running);
        assert_eq!(s.state().state_word(row(s.state(), "work")), "Running");
    }

    #[test]
    fn linux_s33_a_failed_start_keeps_the_state_and_says_why() {
        // The state a Start leaves while the client works: work is Starting and busy.
        let mut start = opened("busy-20").state().clone();
        let r = start
            .machines
            .iter_mut()
            .find(|m| m.name == "work")
            .unwrap();
        r.status = MachineStatus::Starting;
        start.busy.push("work".into());
        let mut s = store_with("busy-20", start);
        let error = DeskError {
            code: ErrorCode::CommandFailed,
            message: "The VM did not start".into(),
            recovery: None,
        };
        s.send(
            MenuBarAction::Changed {
                machine: "work".into(),
                result: Err(error),
            },
            |s| {
                s.busy.clear();
                let r = s.machines.iter_mut().find(|m| m.name == "work").unwrap();
                r.status = MachineStatus::Stopped;
                r.problem = Some("The VM did not start".into());
            },
        );
        assert_eq!(
            row(s.state(), "work").problem.as_deref(),
            Some("The VM did not start")
        );
        assert_eq!(s.state().icon(), IconState::Error);
        // the list is read again to confirm what the machine is
        settle(&mut s);
        // pressing Start again tries again, and clears the problem
        s.send(MenuBarAction::StartPressed("work".into()), |s| {
            let r = s.machines.iter_mut().find(|m| m.name == "work").unwrap();
            r.status = MachineStatus::Starting;
            r.problem = None;
            s.busy.push("work".into());
        });
        settle(&mut s);
    }

    #[test]
    fn linux_s34_stop_with_containers_asks_first() {
        let mut s = opened("busy-20");
        let running = row(s.state(), "default").running_containers.unwrap();
        s.send(MenuBarAction::StopPressed("default".into()), |s| {
            s.outbox = vec![
                HostCommand::AskStop {
                    machine: "default".into(),
                    running,
                },
                HostCommand::ClosePanel,
            ];
        });
        assert_eq!(row(s.state(), "default").status, MachineStatus::Running);
        s.finish();
        // no running container: Stop acts at once
        let mut s = opened("busy-20");
        s.send(
            MenuBarAction::ContainersRead {
                machine: "default".into(),
                result: Ok(vec![]),
            },
            |s| {
                let r = s.machines.iter_mut().find(|m| m.name == "default").unwrap();
                r.running_containers = Some(0);
                r.containers = vec![];
            },
        );
        s.send(MenuBarAction::StopPressed("default".into()), |s| {
            let r = s.machines.iter_mut().find(|m| m.name == "default").unwrap();
            r.status = MachineStatus::Stopping;
            s.busy.push("default".into());
        });
        assert_eq!(row(s.state(), "default").status, MachineStatus::Stopping);
        settle(&mut s);
    }

    #[test]
    fn linux_s35_open_settings_and_quit_are_events_for_the_app() {
        let mut s = store("busy-20");
        s.send(MenuBarAction::OpenPressed, |s| {
            s.outbox
                .extend([HostCommand::OpenWindow, HostCommand::ClosePanel])
        });
        s.send(MenuBarAction::SettingsPressed, |s| {
            s.outbox
                .extend([HostCommand::OpenSettings, HostCommand::ClosePanel])
        });
        s.send(MenuBarAction::QuitPressed, |s| {
            s.outbox
                .extend([HostCommand::ClosePanel, HostCommand::Quit])
        });
        s.send(MenuBarAction::OpenMachinePressed("work".into()), |s| {
            s.outbox.extend([
                HostCommand::OpenMachines(Some("work".into())),
                HostCommand::ClosePanel,
            ])
        });
        assert_eq!(s.state().outbox.len(), 8);
        s.finish();
    }

    #[test]
    fn linux_s29_the_menu_ids_map_back_to_actions() {
        let s = opened("busy-20");
        let state = s.state();
        assert_eq!(
            state.action_for("menubar-machine-work-start"),
            Some(MenuBarAction::StartPressed("work".into()))
        );
        assert_eq!(
            state.action_for("menubar-machine-default-stop"),
            Some(MenuBarAction::StopPressed("default".into()))
        );
        assert_eq!(
            state.action_for("menubar-machine-default-open"),
            Some(MenuBarAction::OpenMachinePressed("default".into()))
        );
        assert_eq!(
            state.action_for("menubar-quit"),
            Some(MenuBarAction::QuitPressed)
        );
        assert_eq!(state.action_for("menubar-nope"), None);
        // every item the menu draws maps to an action
        fn ids(items: &[MenuEntry], out: &mut Vec<String>) {
            for e in items {
                match e {
                    MenuEntry::Item { id, .. } => out.push(id.clone()),
                    MenuEntry::Submenu { items, .. } => ids(items, out),
                    _ => {}
                }
            }
        }
        let mut all = vec![];
        ids(&state.menu(), &mut all);
        assert!(all.len() >= 6);
        for id in all {
            assert!(state.action_for(&id).is_some(), "{id}");
        }
        // the order of S05: header, Open, machines, Settings, Quit
        let menu = state.menu();
        assert!(matches!(menu.first(), Some(MenuEntry::Header(_))));
        assert!(matches!(&menu[1], MenuEntry::Item { id, .. } if id == "menubar-open"));
        assert!(
            matches!(&menu[menu.len() - 1], MenuEntry::Item { id, .. } if id == "menubar-quit")
        );
        assert!(
            matches!(&menu[menu.len() - 2], MenuEntry::Item { id, .. } if id == "menubar-settings")
        );
    }

    #[test]
    fn linux_s37_closing_without_a_tray_never_hides() {
        let mut s = opened("busy-20");
        s.send(
            MenuBarAction::TrayChecked(TrayAvailability::Available),
            |s| s.tray = TrayAvailability::Available,
        );
        assert_eq!(
            s.state().close_outcome(QuitMachines::Ask),
            CloseOutcome::HideToTray
        );
        s.send(MenuBarAction::TrayChecked(TrayAvailability::Missing), |s| {
            s.tray = TrayAvailability::Missing;
            s.notice = Notice::Showing;
        });
        assert_eq!(
            s.state().close_outcome(QuitMachines::Ask),
            CloseOutcome::AskThenQuit
        );
        assert_eq!(
            s.state().close_outcome(QuitMachines::Stop),
            CloseOutcome::Quit
        );
        assert_eq!(
            s.state().close_outcome(QuitMachines::KeepRunning),
            CloseOutcome::Quit
        );
        // nothing running: quits at once (menubar-S18)
        let mut empty = store("busy-20");
        empty.send(MenuBarAction::TrayChecked(TrayAvailability::Missing), |s| {
            s.tray = TrayAvailability::Missing;
            s.notice = Notice::Showing;
        });
        assert_eq!(
            empty.state().close_outcome(QuitMachines::Ask),
            CloseOutcome::Quit
        );
        // a tray that was never asked about is not trusted either
        assert_eq!(
            MenuBarState::default().close_outcome(QuitMachines::Stop),
            CloseOutcome::Quit
        );
    }

    #[test]
    fn linux_s38_the_notice_shows_once() {
        let missing = MenuBarAction::TrayChecked(TrayAvailability::Missing);
        let shows = |s: &mut MenuBarState| {
            s.tray = TrayAvailability::Missing;
            s.notice = Notice::Showing;
        };
        let mut s = store_with("busy-20", MenuBarState::new(false));
        assert_eq!(s.state().settings_notice(), None);
        s.send(missing.clone(), shows);
        assert_eq!(s.state().settings_notice(), Some(NO_TRAY_NOTICE));
        s.send(MenuBarAction::NoticeDismissed, |s| {
            s.notice = Notice::Dismissed
        });
        assert_eq!(s.state().settings_notice(), None);
        s.send(missing.clone(), |s| s.tray = TrayAvailability::Missing);
        assert_eq!(
            s.state().settings_notice(),
            None,
            "never again after Dismiss"
        );
        // a saved dismissal survives a restart
        let mut s = store_with("busy-20", MenuBarState::new(true));
        s.send(missing.clone(), |s| s.tray = TrayAvailability::Missing);
        assert_eq!(s.state().settings_notice(), None);
        // with a tray it never shows, and a tray that appears later withdraws it (S15)
        let mut s = store_with("busy-20", MenuBarState::new(false));
        s.send(missing, shows);
        s.send(
            MenuBarAction::TrayChecked(TrayAvailability::Available),
            |s| {
                s.tray = TrayAvailability::Available;
                s.notice = Notice::Hidden;
            },
        );
        assert_eq!(s.state().settings_notice(), None);
        assert_eq!(s.state().tray, TrayAvailability::Available);
    }

    /// The panel's own open and close are actions (the view used to write `panel_open` itself).
    #[test]
    fn menubar_s90_closed_is_an_action_and_the_panel_is_not_open_after_it() {
        let mut s = store("busy-20");
        s.send(MenuBarAction::Opened, |s| {
            s.panel_open = true;
            s.phase = Phase::Loading;
        });
        settle(&mut s);
        assert_eq!(s.state().phase, Phase::Loaded);
        s.send(MenuBarAction::Closed, |s| s.panel_open = false);
        s.finish();
        assert!(!s.state().panel_open);
    }

    #[test]
    fn menubar_s91_retry_reads_the_machines_again() {
        let mut s = opened("error");
        assert!(matches!(s.state().phase, Phase::Failed { .. }));
        s.send(MenuBarAction::RetryPressed, |s| s.phase = Phase::Loading);
        let error = match &s.state().phase {
            Phase::Loading => DeskError::new(ErrorCode::CommandFailed, ""),
            _ => unreachable!(),
        };
        let _ = error;
        s.exhaustivity(Exhaustivity::Off);
        s.receive_where(|a| matches!(a, MenuBarAction::MachinesRead(Err(_))), |_| {});
        s.exhaustivity(Exhaustivity::On);
        assert!(matches!(s.state().phase, Phase::Failed { .. }));
        s.finish();
    }

    /// The saved connections in the menu (R07-6): remote hosts and clusters with their state, never the Colima machines (they have
    /// their section), then "Connection Manager…"; a row opens its window.
    #[test]
    fn menubar_s37_the_menu_lists_the_saved_connections_and_opens_them() {
        let mut s = opened("remote");
        let rows = s.state().connections.clone();
        assert!(!rows.is_empty(), "the world has saved connections");
        assert!(rows.len() <= MAX_CONNECTIONS);
        assert!(rows.iter().all(|r| !r.id.as_str().starts_with("colima/")));
        let menu = s.state().menu();
        let at = menu
            .iter()
            .position(|e| *e == MenuEntry::Header("Connections".into()))
            .expect("a Connections header");
        let first = &rows[0];
        assert_eq!(
            menu[at + 1],
            MenuEntry::Item {
                id: format!("menubar-connection-{}", first.id.as_str()),
                label: format!("{} · {}", first.name, first.state.words()),
                enabled: true,
            }
        );
        assert!(
            matches!(&menu[at + 1 + rows.len()], MenuEntry::Item { id, label, .. }
            if id == "menubar-manager" && label == "Connection Manager…")
        );
        // A favourite comes first.
        assert!(rows[0].favourite || rows.iter().all(|r| !r.favourite));
        let id = format!("menubar-connection-{}", first.id.as_str());
        let pressed = s.state().action_for(&id).unwrap();
        assert_eq!(pressed, MenuBarAction::ConnectionPressed(first.id.clone()));
        s.send(pressed, |s| {
            s.outbox = vec![
                HostCommand::OpenConnection(first.id.clone()),
                HostCommand::ClosePanel,
            ]
        });
        let manager = s.state().action_for("menubar-manager").unwrap();
        s.send(manager, |s| {
            s.outbox
                .extend([HostCommand::OpenManager, HostCommand::ClosePanel])
        });
        s.finish();
    }

    /// With no saved connection the section is only "Connection Manager…"; the order is favourites, then the last used, then the name.
    #[test]
    fn menubar_s37_favourites_then_recent_and_the_manager_always() {
        let s = opened("busy-20");
        assert!(s.state().connections.is_empty());
        let menu = s.state().menu();
        assert!(!menu.contains(&MenuEntry::Header("Connections".into())));
        assert!(menu
            .iter()
            .any(|e| matches!(e, MenuEntry::Item { id, .. } if id == "menubar-manager")));
        use desk_model::{Connection, ConnectionStatus, DockerEndpoint, Reachability, TargetKind};
        let status = |name: &str, favourite: bool, used: Option<i64>| {
            let mut c = Connection::new(
                name,
                TargetKind::Docker {
                    endpoint: DockerEndpoint::Tcp {
                        url: format!("tcp://{name}:2376"),
                        tls: None,
                    },
                },
            );
            c.favourite = favourite;
            c.last_used = used.map(|s| desk_model::Timestamp::from_timestamp(s, 0).unwrap());
            ConnectionStatus {
                connection: c,
                reachability: Reachability::Connecting,
                engine_version: None,
                kube_version: None,
                containers: None,
                pods: None,
                last_seen: None,
            }
        };
        let list: Vec<_> = (0..8)
            .map(|i| status(&format!("h{i}"), i == 6, Some(i64::from(i) * 10)))
            .collect();
        let names: Vec<String> = menu_connections(&list)
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(names, ["h6", "h7", "h5", "h4", "h3"]);
    }

    #[test]
    fn menubar_s92_a_failed_count_leaves_the_number_unknown() {
        let mut s = opened("busy-20");
        let error = DeskError::new(ErrorCode::CommandFailed, "no answer");
        s.send(
            MenuBarAction::ContainersRead {
                machine: "default".into(),
                result: Err(error),
            },
            |s| {
                let r = s.machines.iter_mut().find(|m| m.name == "default").unwrap();
                r.running_containers = None;
            },
        );
        s.finish();
    }
}
