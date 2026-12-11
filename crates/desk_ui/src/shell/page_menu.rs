// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Machine and Container menus of the Mac (and the File menu's New Container…): the commands of the page on show, acting on its
//! selected row. Twin of the Swift app's `MachinesCommands` and `ContainersCommands` (`RootCommands.isEnabled`).
//!
//! Each command is a GPUI action. The shell registers a command's handler on its root only while the page on show can take it (the
//! right page, a row selected that the command fits), so the menu item is greyed exactly when the handler is missing: no second
//! list of what is on. The keys are the Swift app's, bound in the page's key context (`⇧⌘R` is Restart Machine on Machines and Restart
//! Container on Containers).

use castle_kit::key_chord::KeyChord;
use desk_state::shell::ShellPage;
use gpui::actions;

actions!(
    colima_desk_page_menu,
    [
        NewMachine,
        StartMachine,
        StopMachine,
        RestartMachine,
        DeleteMachine,
        RefreshMachines,
        NewContainer,
        StartContainer,
        StopContainer,
        RestartContainer,
        PauseContainer,
        ResumeContainer,
    ]
);

/// One command of the page on show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PageCommand {
    NewMachine,
    StartMachine,
    StopMachine,
    RestartMachine,
    DeleteMachine,
    RefreshMachines,
    NewContainer,
    StartContainer,
    StopContainer,
    RestartContainer,
    PauseContainer,
    ResumeContainer,
}

impl PageCommand {
    pub const ALL: [PageCommand; 12] = [
        PageCommand::NewMachine,
        PageCommand::StartMachine,
        PageCommand::StopMachine,
        PageCommand::RestartMachine,
        PageCommand::DeleteMachine,
        PageCommand::RefreshMachines,
        PageCommand::NewContainer,
        PageCommand::StartContainer,
        PageCommand::StopContainer,
        PageCommand::RestartContainer,
        PageCommand::PauseContainer,
        PageCommand::ResumeContainer,
    ];

    /// The page the command belongs to.
    pub fn page(self) -> ShellPage {
        match self {
            Self::NewMachine
            | Self::StartMachine
            | Self::StopMachine
            | Self::RestartMachine
            | Self::DeleteMachine
            | Self::RefreshMachines => ShellPage::Machines,
            _ => ShellPage::Containers,
        }
    }

    /// The menu item's words, as the Swift app's.
    pub fn title(self) -> &'static str {
        match self {
            Self::NewMachine => "New Machine…",
            Self::StartMachine => "Start Machine",
            Self::StopMachine => "Stop Machine",
            Self::RestartMachine => "Restart Machine",
            Self::DeleteMachine => "Delete Machine…",
            Self::RefreshMachines => "Refresh Machines",
            Self::NewContainer => "New Container…",
            Self::StartContainer => "Start Container",
            Self::StopContainer => "Stop Container",
            Self::RestartContainer => "Restart Container",
            Self::PauseContainer => "Pause Container",
            Self::ResumeContainer => "Resume Container",
        }
    }

    /// The Swift app's key of the item.
    pub fn chord(self) -> KeyChord {
        match self {
            Self::NewMachine | Self::NewContainer => KeyChord::cmd("n"),
            Self::StartMachine => KeyChord::cmd("r").option(),
            Self::StopMachine => KeyChord::cmd(".").option(),
            Self::RestartMachine | Self::RestartContainer => KeyChord::cmd("r").shift(),
            Self::DeleteMachine => KeyChord::cmd("backspace"),
            Self::RefreshMachines => KeyChord::cmd("r"),
            Self::StartContainer => KeyChord::cmd("s").shift(),
            Self::StopContainer => KeyChord::cmd("x").shift(),
            Self::PauseContainer => KeyChord::cmd("p").shift(),
            Self::ResumeContainer => KeyChord::cmd("u").shift(),
        }
    }

    pub fn action(self) -> Box<dyn gpui::Action> {
        match self {
            Self::NewMachine => Box::new(NewMachine),
            Self::StartMachine => Box::new(StartMachine),
            Self::StopMachine => Box::new(StopMachine),
            Self::RestartMachine => Box::new(RestartMachine),
            Self::DeleteMachine => Box::new(DeleteMachine),
            Self::RefreshMachines => Box::new(RefreshMachines),
            Self::NewContainer => Box::new(NewContainer),
            Self::StartContainer => Box::new(StartContainer),
            Self::StopContainer => Box::new(StopContainer),
            Self::RestartContainer => Box::new(RestartContainer),
            Self::PauseContainer => Box::new(PauseContainer),
            Self::ResumeContainer => Box::new(ResumeContainer),
        }
    }
}

/// The key context the shell's root has while `page` is on show: a binding with this context fires only there.
pub fn key_context(page: ShellPage) -> &'static str {
    match page {
        ShellPage::Machines => "ColimaMachines",
        ShellPage::Containers => "ColimaContainers",
        _ => "ColimaPage",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use castle_kit::key_chord::Platform;

    /// Two commands may share a key only on different pages (their key contexts keep them apart).
    #[test]
    fn case_mac_04_a_key_is_shared_only_by_commands_of_different_pages() {
        for a in PageCommand::ALL {
            for b in PageCommand::ALL {
                if a != b && a.chord().binding(Platform::Mac) == b.chord().binding(Platform::Mac) {
                    assert_ne!(a.page(), b.page(), "{a:?} and {b:?} share a key on one page");
                }
            }
        }
    }

    #[test]
    fn case_mac_05_the_swift_apps_keys_and_words_are_kept() {
        assert_eq!(PageCommand::StopMachine.chord().binding(Platform::Mac), "alt-cmd-.");
        assert_eq!(PageCommand::PauseContainer.title(), "Pause Container");
        assert_eq!(PageCommand::DeleteMachine.title(), "Delete Machine…");
        assert_eq!(PageCommand::ResumeContainer.chord().binding(Platform::Mac), "shift-cmd-u");
    }
}
