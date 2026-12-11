// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Machine menu of the Mac acts on the page's selected machine (`shell::page_menu`): which commands it can take, and doing them
//! through the page's own reducer, as the row's buttons do.

use super::page::MachinesView;
use crate::shell::page_menu::PageCommand;
use desk_model::MachineStatus;
use desk_state::machines::{Action, RowAction};
use gpui::Context;

impl MachinesView {
    /// Whether the selected machine can take the command now (New and Refresh need only the list).
    pub(crate) fn menu_enabled(&self, command: PageCommand) -> bool {
        let loaded =
            self.state.has_loaded && !self.state.colima_missing && self.state.error.is_none();
        match command {
            PageCommand::NewMachine | PageCommand::RefreshMachines => loaded,
            PageCommand::StartMachine => self
                .status()
                .is_some_and(|s| matches!(s, MachineStatus::Stopped | MachineStatus::Error)),
            PageCommand::StopMachine | PageCommand::RestartMachine => {
                self.status() == Some(MachineStatus::Running)
            }
            PageCommand::DeleteMachine => self.status().is_some(),
            _ => false,
        }
    }

    fn status(&self) -> Option<MachineStatus> {
        self.state.selected().map(|m| m.status)
    }

    pub(crate) fn menu_run(&mut self, command: PageCommand, cx: &mut Context<Self>) {
        let Some(name) = self.state.selection.clone() else {
            match command {
                PageCommand::NewMachine => self.dispatch(Action::NewTapped, cx),
                PageCommand::RefreshMachines => self.dispatch(Action::RetryTapped, cx),
                _ => {}
            }
            return;
        };
        let row = |action| Action::RowAction {
            name: name.clone(),
            action,
        };
        let action = match command {
            PageCommand::NewMachine => Action::NewTapped,
            PageCommand::RefreshMachines => Action::RetryTapped,
            PageCommand::StartMachine => row(RowAction::Start),
            PageCommand::StopMachine => row(RowAction::Stop),
            PageCommand::RestartMachine => row(RowAction::Restart),
            PageCommand::DeleteMachine => Action::DeleteTapped(name.clone()),
            _ => return,
        };
        self.dispatch(action, cx);
    }
}
