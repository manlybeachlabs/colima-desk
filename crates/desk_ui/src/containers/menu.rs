// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Container menu of the Mac acts on the page's selected rows (`shell::page_menu`): which commands the selection can take, and doing
//! them through the page's own reducer (`Act` with no keys means the selection).

use super::page::ContainersView;
use crate::shell::page_menu::PageCommand;
use desk_model::{ContainerAction, ContainerState};
use desk_state::containers::ContainersAction;
use desk_state::containers_tabs::{files::FilesAction, stats::StatsAction, TabsAction};
use gpui::Context;

impl ContainersView {
    /// Whether the selection can take the command now (a New Container… needs only the page).
    pub(crate) fn menu_enabled(&self, command: PageCommand) -> bool {
        if command == PageCommand::NewContainer {
            return self.screen.is_none();
        }
        // A command of a detail tab is on while that tab shows (Swift `RootCommands.isEnabled`).
        if let Some(tab) = command.tab() {
            return self.screen.is_none() && self.state.tab == tab && self.state.tabs.is_some();
        }
        let keys = self.state.selection.ids();
        let selected = self.state.containers_of(&keys);
        let any = |f: fn(ContainerState) -> bool| selected.iter().any(|c| f(c.state));
        match command {
            PageCommand::StartContainer => any(|s| !s.is_running() && s != ContainerState::Paused),
            PageCommand::StopContainer | PageCommand::RestartContainer => {
                any(|s| s.is_running() || s == ContainerState::Paused)
            }
            PageCommand::PauseContainer => any(|s| s == ContainerState::Running),
            PageCommand::ResumeContainer => any(|s| s == ContainerState::Paused),
            _ => false,
        }
    }

    pub(crate) fn menu_run(&mut self, command: PageCommand, cx: &mut Context<Self>) {
        let action = match command {
            PageCommand::NewContainer => {
                self.dispatch(ContainersAction::OpenNew(None), cx);
                return;
            }
            PageCommand::StartContainer => ContainerAction::Start,
            PageCommand::StopContainer => ContainerAction::Stop,
            PageCommand::RestartContainer => ContainerAction::Restart,
            PageCommand::PauseContainer => ContainerAction::Pause,
            PageCommand::ResumeContainer => ContainerAction::Unpause,
            PageCommand::StatsTogglePause => {
                self.dispatch(
                    ContainersAction::Tabs(TabsAction::Stats(StatsAction::TogglePause)),
                    cx,
                );
                return;
            }
            PageCommand::FilesEnclosingFolder => {
                self.dispatch(
                    ContainersAction::Tabs(TabsAction::Files(FilesAction::Up)),
                    cx,
                );
                return;
            }
            PageCommand::FilesCopyPath => {
                self.dispatch(
                    ContainersAction::Tabs(TabsAction::Files(FilesAction::CopyPath)),
                    cx,
                );
                return;
            }
            PageCommand::FilesDownload => {
                self.dispatch(
                    ContainersAction::Tabs(TabsAction::Files(FilesAction::Download)),
                    cx,
                );
                return;
            }
            // The log view is the kit's widget: it does these (find, next, previous, save, clear) itself.
            PageCommand::LogsFind
            | PageCommand::LogsNext
            | PageCommand::LogsPrevious
            | PageCommand::LogsSave
            | PageCommand::LogsClear => {
                cx.emit(super::tabs::TabCommand(command));
                return;
            }
            _ => return,
        };
        self.dispatch(
            ContainersAction::Act {
                keys: vec![],
                action,
            },
            cx,
        );
    }
}
