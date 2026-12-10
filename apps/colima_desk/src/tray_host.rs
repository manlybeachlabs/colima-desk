// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The tray icon and its launcher panel, from the app's side: one [`MenuBarState`] (the reducer of `desk_state::menubar`) drawn as the tray
//! menu and, on a click, as the panel window. The system's tray service (a StatusNotifierItem on Linux) reports clicks and whether a
//! tray host exists at all; with none, the window stays and closing it quits (`Ctl::window_closed`).

use desk_model::DeskClients;
use desk_platform::host::{start_tray, TrayHandle};
use desk_platform::tray::{TrayEntry, TrayEvent, TrayIcon, TrayOptions, TrayState};
use desk_state::menubar::{
    reduce, HostCommand, IconState, MenuBarAction, MenuBarState, MenuEntry, TrayAvailability,
};
use desk_ui::menubar::{initial_state, open_panel, PanelHost};
use desk_ui::runtime::EffectRunner;
use gpui::{prelude::*, App, Context, Entity, Task, WindowHandle};
use std::cell::Cell;
use std::rc::Rc;

pub use desk_state::menubar::TrayAvailability as Availability;

pub type Command = Rc<dyn Fn(HostCommand, &mut App)>;

pub struct TrayHost {
    state: MenuBarState,
    runner: EffectRunner<MenuBarAction>,
    tray: Option<Box<dyn TrayHandle>>,
    clients: DeskClients,
    command: Command,
    availability: Rc<Cell<TrayAvailability>>,
    panel: Option<WindowHandle<desk_ui::menubar::PanelView>>,
    _events: Option<Task<()>>,
}

fn icon_of(icon: IconState) -> TrayIcon {
    match icon {
        IconState::Running => TrayIcon::Running,
        IconState::Changing => TrayIcon::Changing,
        IconState::Stopped => TrayIcon::Stopped,
        IconState::Error => TrayIcon::Error,
    }
}

fn entry_of(entry: &MenuEntry) -> TrayEntry {
    match entry {
        MenuEntry::Header(text) => TrayEntry::Header(text.clone()),
        MenuEntry::Item { id, label, enabled } => TrayEntry::Item {
            id: id.clone(),
            label: label.clone(),
            enabled: *enabled,
        },
        MenuEntry::Submenu { label, items } => TrayEntry::Submenu {
            label: label.clone(),
            items: items.iter().map(entry_of).collect(),
        },
        MenuEntry::Separator => TrayEntry::Separator,
    }
}

/// What the tray shows for a menubar state: the icon, the tooltip a screen reader says, and the menu.
pub fn tray_state_of(state: &MenuBarState) -> TrayState {
    TrayState {
        icon: icon_of(state.icon()),
        tooltip: state.icon().description().to_string(),
        menu: state.menu().iter().map(entry_of).collect(),
    }
}

fn availability_of(a: desk_platform::tray::Availability) -> TrayAvailability {
    match a {
        desk_platform::tray::Availability::Available => TrayAvailability::Available,
        desk_platform::tray::Availability::Missing => TrayAvailability::Missing,
    }
}

impl TrayHost {
    /// Starts the tray service of this system. `availability` is kept current for the app (it decides what closing the window does).
    pub fn start(
        clients: DeskClients,
        command: Command,
        availability: Rc<Cell<TrayAvailability>>,
        notice_dismissed: bool,
        cx: &mut App,
    ) -> Entity<TrayHost> {
        cx.new(|cx| {
            let (tx, rx) = async_channel::unbounded();
            let state = initial_state(notice_dismissed);
            let tray = start_tray(tx, tray_state_of(&state), TrayOptions::default());
            let none = tray.is_none();
            let mut this = TrayHost {
                runner: EffectRunner::new(clients.clone()),
                state,
                tray,
                clients,
                command,
                availability,
                panel: None,
                _events: None,
            };
            if none {
                // This system has no tray service: say so once, so the window stays and closing it quits.
                this.act(MenuBarAction::TrayChecked(TrayAvailability::Missing), cx);
            }
            this._events = Some(cx.spawn(async move |this, cx| {
                while let Ok(event) = rx.recv().await {
                    if this.update(cx, |t, cx| t.on_event(event, cx)).is_err() {
                        break;
                    }
                }
            }));
            this
        })
    }

    pub fn on_event(&mut self, event: TrayEvent, cx: &mut Context<Self>) {
        match event {
            TrayEvent::Availability(a) => {
                self.act(MenuBarAction::TrayChecked(availability_of(a)), cx)
            }
            TrayEvent::TogglePanel { x, y } => self.toggle_panel(x, y, cx),
            TrayEvent::OpenWindow => (self.command)(HostCommand::OpenWindow, cx),
            TrayEvent::Menu(id) => {
                if let Some(action) = self.state.action_for(&id) {
                    self.act(action, cx);
                }
            }
            TrayEvent::MenuAboutToShow => self.act(MenuBarAction::Opened, cx),
        }
    }

    /// Sends an action: the reducer, its effects against the clients, the commands only the app can carry out, and the tray redrawn.
    pub fn act(&mut self, action: MenuBarAction, cx: &mut Context<Self>) {
        let effects = reduce(&mut self.state, action);
        self.runner
            .run(effects, cx, |this, action, cx| this.act(action, cx));
        self.availability.set(self.state.tray);
        for command in self.state.take_outbox() {
            if command != HostCommand::ClosePanel {
                (self.command)(command, cx);
            }
        }
        if let Some(tray) = &self.tray {
            tray.update(tray_state_of(&self.state));
        }
        cx.notify();
    }

    fn toggle_panel(&mut self, x: i32, y: i32, cx: &mut Context<Self>) {
        if let Some(panel) = self.panel.take() {
            if panel
                .update(cx, |_, window, _| window.remove_window())
                .is_ok()
            {
                return;
            }
        }
        let command = self.command.clone();
        let host = PanelHost::new(move |c, cx| command(c, cx));
        let pointer = (x != 0 || y != 0).then_some((x as f32, y as f32));
        match open_panel(cx, self.clients.clone(), pointer, host) {
            Ok(handle) => self.panel = Some(handle),
            Err(e) => eprintln!("colima_desk: the tray panel did not open: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::{Machine, MachineStatus};

    #[test]
    fn case_wire_70_the_tray_shows_the_menubar_state_icon_tooltip_and_menu() {
        let mut state = MenuBarState::new(false);
        let _ = reduce(
            &mut state,
            MenuBarAction::MachinesRead(Ok(vec![machine("default", MachineStatus::Running)])),
        );
        let tray = tray_state_of(&state);
        assert_eq!(tray.icon, TrayIcon::Running);
        assert_eq!(tray.tooltip, "Colima running");
        let ids: Vec<String> = flat_ids(&tray.menu);
        assert!(ids.contains(&"menubar-open".to_string()), "{ids:?}");
        assert!(ids.contains(&"menubar-machine-default-stop".to_string()));
        assert!(ids.contains(&"menubar-quit".to_string()));
    }

    #[test]
    fn case_wire_71_without_a_tray_host_the_state_says_missing_so_the_window_stays() {
        let mut state = MenuBarState::new(false);
        let _ = reduce(
            &mut state,
            MenuBarAction::TrayChecked(TrayAvailability::Missing),
        );
        assert_eq!(state.tray, TrayAvailability::Missing);
        assert_eq!(
            state.close_outcome(desk_model::QuitMachines::Ask),
            desk_state::menubar::CloseOutcome::Quit
        );
    }

    #[test]
    fn case_wire_72_with_a_tray_host_closing_the_window_hides_to_the_tray() {
        let mut state = MenuBarState::new(false);
        let _ = reduce(
            &mut state,
            MenuBarAction::TrayChecked(TrayAvailability::Available),
        );
        assert_eq!(
            state.close_outcome(desk_model::QuitMachines::Ask),
            desk_state::menubar::CloseOutcome::HideToTray
        );
    }

    fn flat_ids(entries: &[TrayEntry]) -> Vec<String> {
        let mut out = vec![];
        for e in entries {
            match e {
                TrayEntry::Item { id, .. } => out.push(id.clone()),
                TrayEntry::Submenu { items, .. } => out.extend(flat_ids(items)),
                _ => {}
            }
        }
        out
    }

    fn machine(name: &str, status: MachineStatus) -> Machine {
        Machine::new(name, status)
    }
}
