// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The launcher panel and tray menu (docs/spec-linux-platform.md, `linux-S25`..`S18`; behaviour and words from docs/spec-menubar.md).
//!
//! One state for the tray icon, the tray's own menu and the panel window: the machines, how many containers run on each, what the icon
//! shows, whether the desktop has a tray at all, and the one notice Settings shows when it has none. The reducer is pure: it returns client
//! effects (list machines, start, stop) and leaves what only the app can do (open the window, quit) as [`HostCommand`]s in `outbox`.

use crate::{Effect, Reduce, Reducer};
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
    /// Hide the main window; the app stays in the tray.
    HideWindow,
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

/// What can be cancelled: the read of the list, the count of one machine's containers, a start or stop of one machine.
#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Load,
    Count(String),
    Change(String),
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
                .map(|list| list.iter().filter(|c| c.state.is_running()).count());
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
            load()
        }
        Closed => {
            state.panel_open = false;
            // What the panel was still reading is not wanted any more.
            let mut gone = vec![Effect::cancel(CancelID::Load)];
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
                result: Ok(0),
            },
            |s| {
                let r = s.machines.iter_mut().find(|m| m.name == "default").unwrap();
                r.running_containers = Some(0);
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
