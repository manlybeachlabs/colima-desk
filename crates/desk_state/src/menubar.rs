// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The launcher panel and tray menu (docs/spec-linux-platform.md, `linux-S01`..`S18`; behaviour and words from docs/spec-menubar.md).
//!
//! One state for the tray icon, the tray's own menu and the panel window: the machines, how many containers run on each, what the icon
//! shows, whether the desktop has a tray at all, and the one notice Settings shows when it has none. The reducer is pure: it returns client
//! effects (list machines, start, stop) and leaves what only the app can do (open the window, quit) as [`HostCommand`]s in `outbox`.

use crate::Effect;
use desk_model::{DeskError, ErrorCode, Machine, MachineStatus, QuitMachines, TargetId};

/// At most this many machines show; the rest are "N more in Colima Desk…" (menubar-S14).
pub const MAX_MACHINES: usize = 8;
/// A name longer than this is shortened in the middle (`shortened` of the Swift menu).
pub const NAME_LIMIT: usize = 28;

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

/// One machine row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineRow {
    pub name: String,
    pub status: MachineStatus,
    /// Running containers, once read (`None` while unknown or when the machine does not run).
    pub running_containers: Option<usize>,
    /// The sentence of a failed start or stop; the row keeps its state (menubar-S09).
    pub problem: Option<String>,
}

/// The one-time notice of Settings when there is no tray (linux-S14).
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
    /// Hide the main window; the app stays in the tray.
    HideWindow,
}

/// What closing the last window does (linux-S13).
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
    /// A machine start/stop the person asked for and the client has not answered.
    pub busy: Vec<String>,
    pub tray: TrayAvailability,
    pub notice: Notice,
    pub panel_open: bool,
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
    /// The running containers of a machine, counted (menubar-S22); a failure leaves the count unknown.
    ContainersRead {
        machine: String,
        result: Result<usize, DeskError>,
    },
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
    /// A fresh state; `notice_dismissed` is the saved choice of Settings (linux-S14).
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

    /// What closing the last window does (linux-S13); `quit` is Settings > General "When quitting with machines running".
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

    /// The notice Settings > General shows, if any (linux-S14). It reads this; "Dismiss" sends [`MenuBarAction::NoticeDismissed`].
    pub fn settings_notice(&self) -> Option<&'static str> {
        (self.notice == Notice::Showing).then_some(NO_TRAY_NOTICE)
    }

    /// The panel's and the tray menu's items, in the order of linux-S05 and S06.
    pub fn menu(&self) -> Vec<MenuEntry> {
        let mut out = vec![
            MenuEntry::Header(self.header()),
            MenuEntry::Item {
                id: "menubar-open".into(),
                label: "Open Colima Desk".into(),
                enabled: true,
            },
            MenuEntry::Separator,
        ];
        match &self.phase {
            Phase::Idle | Phase::Loading if self.machines.is_empty() => {
                out.push(MenuEntry::Header("Looking for machines…".into()))
            }
            Phase::Failed {
                message,
                not_installed,
            } => {
                out.push(MenuEntry::Header(if *not_installed {
                    "Install it with Homebrew: brew install colima".into()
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
        out.push(MenuEntry::Separator);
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

    /// The action a tray menu item id stands for (the same ids as [`MenuBarState::menu`]); `None` for an id the menu does not have.
    pub fn action_for(&self, id: &str) -> Option<MenuBarAction> {
        match id {
            "menubar-open" => return Some(MenuBarAction::OpenPressed),
            "menubar-settings" => return Some(MenuBarAction::SettingsPressed),
            "menubar-quit" => return Some(MenuBarAction::QuitPressed),
            "menubar-retry" => return Some(MenuBarAction::RetryPressed),
            "menubar-machines-more" => return Some(MenuBarAction::MorePressed),
            _ => {}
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

fn load() -> Vec<Effect<MenuBarAction>> {
    vec![Effect::run_one("read the machines", |clients| async move {
        MenuBarAction::MachinesRead(clients.machines.list().await)
    })]
}

fn count_containers(machine: String) -> Effect<MenuBarAction> {
    Effect::run_one("count the running containers", move |clients| async move {
        let result = clients
            .containers
            .list(&TargetId::colima(&machine))
            .await
            .map(|list| list.iter().filter(|c| c.state.is_running()).count());
        MenuBarAction::ContainersRead { machine, result }
    })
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
            load()
        }
        Closed => {
            state.panel_open = false;
            vec![]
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
                row.running_containers = result.ok();
            }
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
            vec![Effect::run_one(
                "start a machine",
                move |clients| async move {
                    let result = clients.machines.start(&TargetId::colima(&name)).await;
                    Changed {
                        machine: name,
                        result,
                    }
                },
            )]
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
            vec![Effect::run_one(
                "stop a machine",
                move |clients| async move {
                    let result = clients.machines.stop(&TargetId::colima(&name)).await;
                    Changed {
                        machine: name,
                        result,
                    }
                },
            )]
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
    use super::*;
    use crate::testing::TestStore;
    use desk_fakes::World;

    fn store(world: &str) -> TestStore<MenuBarState, MenuBarAction> {
        let clients = World::load(world).unwrap().clients();
        TestStore::new(MenuBarState::default(), reduce, clients)
    }

    fn row<'a>(s: &'a MenuBarState, name: &str) -> &'a MachineRow {
        s.machines.iter().find(|m| m.name == name).unwrap()
    }

    #[test]
    fn linux_s06_the_panel_loads_and_the_header_counts_containers() {
        let mut s = store("busy-20");
        s.send_no_run(MenuBarAction::Opened);
        assert_eq!(s.state.phase, Phase::Loading);
        assert_eq!(s.state.header(), "Looking for machines…");
        s.state = MenuBarState::default();
        s.send(MenuBarAction::Opened);
        assert_eq!(s.state.phase, Phase::Loaded);
        assert_eq!(s.state.machines.len(), 2);
        let running = row(&s.state, "default").running_containers.unwrap();
        assert!(running > 0);
        assert_eq!(
            s.state.header(),
            format!("default running · {running} containers")
        );
        assert_eq!(s.state.menu()[3], MenuEntry::Header("Machines".to_string()));
        match &s.state.menu()[4] {
            MenuEntry::Submenu { label, .. } => assert_eq!(label, "default · Running"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn linux_s06_the_header_words_for_every_case() {
        let mut s = store("two-running");
        s.send(MenuBarAction::Opened);
        assert!(s.state.header().starts_with("2 machines running · "));
        let mut s = store("all-stopped");
        s.send(MenuBarAction::Opened);
        assert_eq!(s.state.header(), "No machine running");
        let mut s = store("empty");
        s.send(MenuBarAction::Opened);
        assert_eq!(s.state.header(), "No machines yet");
        let mut s = store("no-colima");
        s.send(MenuBarAction::Opened);
        assert_eq!(s.state.header(), "Colima not installed");
        assert!(s.state.menu().iter().any(|e| matches!(e,
            MenuEntry::Item { label, .. } if label == "Check Again")));
        assert_eq!(s.state.icon(), IconState::Stopped);
    }

    #[test]
    fn linux_s06_more_than_eight_machines_show_eight_and_a_more_row() {
        let mut state = MenuBarState {
            phase: Phase::Loaded,
            ..Default::default()
        };
        for i in 0..11 {
            state.machines.push(MachineRow {
                name: format!("m{i}"),
                status: MachineStatus::Stopped,
                running_containers: None,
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
    }

    #[test]
    fn linux_s02_the_icon_state_follows_the_machines() {
        let mut s = store("busy-20");
        s.send(MenuBarAction::Opened);
        assert_eq!(s.state.icon(), IconState::Running);
        assert_eq!(s.state.icon().description(), "Colima running");
        s.send_no_run(MenuBarAction::StartPressed("work".into()));
        assert_eq!(s.state.icon(), IconState::Changing);
        assert_eq!(s.state.icon().description(), "Colima changing state");
        let mut s = store("all-stopped");
        s.send(MenuBarAction::Opened);
        assert_eq!(s.state.icon(), IconState::Stopped);
        // reading the machines fails: the icon shows an error
        let mut s = store("error");
        s.send(MenuBarAction::Opened);
        assert!(matches!(s.state.phase, Phase::Failed { .. }));
        assert_eq!(s.state.icon(), IconState::Error);
    }

    #[test]
    fn linux_s09_start_shows_starting_then_the_real_state() {
        let mut s = store("busy-20");
        s.send(MenuBarAction::Opened);
        assert_eq!(row(&s.state, "work").status, MachineStatus::Stopped);
        let effects = s.send_no_run(MenuBarAction::StartPressed("work".into()));
        assert_eq!(effects.len(), 1);
        assert_eq!(row(&s.state, "work").status, MachineStatus::Starting);
        assert_eq!(s.state.state_word(row(&s.state, "work")), "Starting…");
        // no Start or Stop while it is busy (menubar-S08)
        assert!(!s.state.can_change(row(&s.state, "work")));
        assert!(s
            .send_no_run(MenuBarAction::StartPressed("work".into()))
            .is_empty());
        // a fresh store runs the start on the fake and reads the list again
        let mut s = store("busy-20");
        s.send(MenuBarAction::Opened);
        s.send(MenuBarAction::StartPressed("work".into()));
        assert!(!s.state.busy.contains(&"work".to_string()));
        assert_eq!(row(&s.state, "work").status, MachineStatus::Running);
        assert_eq!(s.state.state_word(row(&s.state, "work")), "Running");
    }

    #[test]
    fn linux_s09_a_failed_start_keeps_the_state_and_says_why() {
        let mut s = store("busy-20");
        s.send(MenuBarAction::Opened);
        s.send_no_run(MenuBarAction::StartPressed("work".into()));
        s.send_no_run(MenuBarAction::Changed {
            machine: "work".into(),
            result: Err(DeskError {
                code: ErrorCode::CommandFailed,
                message: "The VM did not start".into(),
                recovery: None,
            }),
        });
        assert_eq!(
            row(&s.state, "work").problem.as_deref(),
            Some("The VM did not start")
        );
        assert_eq!(s.state.icon(), IconState::Error);
        // pressing Start again tries again
        let effects = s.send_no_run(MenuBarAction::StartPressed("work".into()));
        assert_eq!(effects.len(), 1);
        assert_eq!(row(&s.state, "work").problem, None);
    }

    #[test]
    fn linux_s10_stop_with_containers_asks_first() {
        let mut s = store("busy-20");
        s.send(MenuBarAction::Opened);
        let running = row(&s.state, "default").running_containers.unwrap();
        let effects = s.send_no_run(MenuBarAction::StopPressed("default".into()));
        assert!(effects.is_empty());
        assert_eq!(
            s.state.take_outbox(),
            vec![
                HostCommand::AskStop {
                    machine: "default".into(),
                    running
                },
                HostCommand::ClosePanel
            ]
        );
        assert_eq!(row(&s.state, "default").status, MachineStatus::Running);
        // no running container: Stop acts at once
        let mut s = store("busy-20");
        s.send(MenuBarAction::Opened);
        s.state.machines[0].running_containers = Some(0);
        let effects = s.send_no_run(MenuBarAction::StopPressed("default".into()));
        assert_eq!(effects.len(), 1);
        assert_eq!(row(&s.state, "default").status, MachineStatus::Stopping);
    }

    #[test]
    fn linux_s11_open_settings_and_quit_are_events_for_the_app() {
        let mut state = MenuBarState::default();
        reduce(&mut state, MenuBarAction::OpenPressed);
        reduce(&mut state, MenuBarAction::SettingsPressed);
        reduce(&mut state, MenuBarAction::QuitPressed);
        assert_eq!(
            state.take_outbox(),
            vec![
                HostCommand::OpenWindow,
                HostCommand::ClosePanel,
                HostCommand::OpenSettings,
                HostCommand::ClosePanel,
                HostCommand::ClosePanel,
                HostCommand::Quit
            ]
        );
        assert!(state.take_outbox().is_empty());
    }

    #[test]
    fn linux_s05_the_menu_ids_map_back_to_actions() {
        let mut s = store("busy-20");
        s.send(MenuBarAction::Opened);
        assert_eq!(
            s.state.action_for("menubar-machine-work-start"),
            Some(MenuBarAction::StartPressed("work".into()))
        );
        assert_eq!(
            s.state.action_for("menubar-machine-default-stop"),
            Some(MenuBarAction::StopPressed("default".into()))
        );
        assert_eq!(
            s.state.action_for("menubar-machine-default-open"),
            Some(MenuBarAction::OpenMachinePressed("default".into()))
        );
        assert_eq!(
            s.state.action_for("menubar-quit"),
            Some(MenuBarAction::QuitPressed)
        );
        assert_eq!(s.state.action_for("menubar-nope"), None);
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
        ids(&s.state.menu(), &mut all);
        assert!(all.len() >= 6);
        for id in all {
            assert!(s.state.action_for(&id).is_some(), "{id}");
        }
        // the order of S05: header, Open, machines, Settings, Quit
        let menu = s.state.menu();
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
    fn linux_s13_closing_without_a_tray_never_hides() {
        let mut s = store("busy-20");
        s.send(MenuBarAction::Opened);
        reduce(
            &mut s.state,
            MenuBarAction::TrayChecked(TrayAvailability::Available),
        );
        assert_eq!(
            s.state.close_outcome(QuitMachines::Ask),
            CloseOutcome::HideToTray
        );
        reduce(
            &mut s.state,
            MenuBarAction::TrayChecked(TrayAvailability::Missing),
        );
        assert_eq!(
            s.state.close_outcome(QuitMachines::Ask),
            CloseOutcome::AskThenQuit
        );
        assert_eq!(
            s.state.close_outcome(QuitMachines::Stop),
            CloseOutcome::Quit
        );
        assert_eq!(
            s.state.close_outcome(QuitMachines::KeepRunning),
            CloseOutcome::Quit
        );
        // nothing running: quits at once (menubar-S18)
        let mut empty = MenuBarState::default();
        reduce(
            &mut empty,
            MenuBarAction::TrayChecked(TrayAvailability::Missing),
        );
        assert_eq!(empty.close_outcome(QuitMachines::Ask), CloseOutcome::Quit);
        // a tray that was never asked about is not trusted either
        assert_eq!(
            MenuBarState::default().close_outcome(QuitMachines::Stop),
            CloseOutcome::Quit
        );
    }

    #[test]
    fn linux_s14_the_notice_shows_once() {
        let mut state = MenuBarState::new(false);
        assert_eq!(state.settings_notice(), None);
        reduce(
            &mut state,
            MenuBarAction::TrayChecked(TrayAvailability::Missing),
        );
        assert_eq!(state.settings_notice(), Some(NO_TRAY_NOTICE));
        reduce(&mut state, MenuBarAction::NoticeDismissed);
        assert_eq!(state.settings_notice(), None);
        reduce(
            &mut state,
            MenuBarAction::TrayChecked(TrayAvailability::Missing),
        );
        assert_eq!(state.settings_notice(), None, "never again after Dismiss");
        // a saved dismissal survives a restart
        let mut state = MenuBarState::new(true);
        reduce(
            &mut state,
            MenuBarAction::TrayChecked(TrayAvailability::Missing),
        );
        assert_eq!(state.settings_notice(), None);
        // with a tray it never shows, and a tray that appears later withdraws it (S15)
        let mut state = MenuBarState::new(false);
        reduce(
            &mut state,
            MenuBarAction::TrayChecked(TrayAvailability::Missing),
        );
        reduce(
            &mut state,
            MenuBarAction::TrayChecked(TrayAvailability::Available),
        );
        assert_eq!(state.settings_notice(), None);
        assert_eq!(state.tray, TrayAvailability::Available);
    }
}
