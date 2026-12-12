// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Machine and Container menus of the Mac (and the File menu's New Container…): the commands of the page on show, acting on its
//! selected row. Twin of the Swift app's `MachinesCommands` and `ContainersCommands` (`RootCommands.isEnabled`).
//!
//! Each command is a GPUI action. The shell registers a command's handler on its root only while the page on show can take it (the
//! right page, a row selected that the command fits), so the menu item is greyed exactly when the handler is missing: no second
//! list of what is on. The keys are the Swift app's, bound in the page's key context (`⇧⌘R` is Restart Machine on Machines and Restart
//! Container on Containers).

use castle_kit::key_chord::KeyChord;
use desk_state::containers::Tab;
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
        CopyDockerContext,
        StatsTogglePause,
        FilesEnclosingFolder,
        FilesCopyPath,
        FilesDownload,
        LogsFind,
        LogsNext,
        LogsPrevious,
        LogsSave,
        LogsClear,
        PullImage,
        ImportImage,
        PruneImages,
        NewVolume,
        PruneVolumes,
        NewNetwork,
        PruneNetworks,
        ShowPodLogs,
        DeletePod,
        OpenPodTerminal,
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
    CopyDockerContext,
    StatsTogglePause,
    FilesEnclosingFolder,
    FilesCopyPath,
    FilesDownload,
    LogsFind,
    LogsNext,
    LogsPrevious,
    LogsSave,
    LogsClear,
    PullImage,
    ImportImage,
    PruneImages,
    NewVolume,
    PruneVolumes,
    NewNetwork,
    PruneNetworks,
    /// Container menu, on Pods with a pod selected: the pod's Logs tab, its delete question, its Terminal tab.
    ShowPodLogs,
    DeletePod,
    OpenPodTerminal,
}

impl PageCommand {
    pub const ALL: [PageCommand; 32] = [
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
        PageCommand::CopyDockerContext,
        PageCommand::StatsTogglePause,
        PageCommand::FilesEnclosingFolder,
        PageCommand::FilesCopyPath,
        PageCommand::FilesDownload,
        PageCommand::LogsFind,
        PageCommand::LogsNext,
        PageCommand::LogsPrevious,
        PageCommand::LogsSave,
        PageCommand::LogsClear,
        PageCommand::PullImage,
        PageCommand::ImportImage,
        PageCommand::PruneImages,
        PageCommand::NewVolume,
        PageCommand::PruneVolumes,
        PageCommand::NewNetwork,
        PageCommand::PruneNetworks,
        PageCommand::ShowPodLogs,
        PageCommand::DeletePod,
        PageCommand::OpenPodTerminal,
    ];

    /// The page the command belongs to; `None` for a command of every page (Copy Docker Context Command).
    pub fn page(self) -> Option<ShellPage> {
        match self {
            Self::CopyDockerContext => None,
            Self::NewMachine
            | Self::StartMachine
            | Self::StopMachine
            | Self::RestartMachine
            | Self::DeleteMachine
            | Self::RefreshMachines => Some(ShellPage::Machines),
            Self::PullImage | Self::ImportImage | Self::PruneImages => Some(ShellPage::Images),
            Self::NewVolume | Self::PruneVolumes => Some(ShellPage::Volumes),
            Self::NewNetwork | Self::PruneNetworks => Some(ShellPage::Networks),
            Self::ShowPodLogs | Self::DeletePod | Self::OpenPodTerminal => Some(ShellPage::Pods),
            _ => Some(ShellPage::Containers),
        }
    }

    /// The detail tab of a container a command acts on (Stats, Files, Logs); `None` for a command of the whole page.
    pub fn tab(self) -> Option<Tab> {
        match self {
            Self::StatsTogglePause => Some(Tab::Stats),
            Self::FilesEnclosingFolder | Self::FilesCopyPath | Self::FilesDownload => {
                Some(Tab::Files)
            }
            Self::LogsFind
            | Self::LogsNext
            | Self::LogsPrevious
            | Self::LogsSave
            | Self::LogsClear => Some(Tab::Logs),
            _ => None,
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
            Self::CopyDockerContext => "Copy Docker Context Command",
            Self::StatsTogglePause => "Pause or Resume Stats",
            Self::FilesEnclosingFolder => "Enclosing Folder",
            Self::FilesCopyPath => "Copy File Path",
            Self::FilesDownload => "Download File",
            Self::LogsFind => "Find in Logs",
            Self::LogsNext => "Next Match",
            Self::LogsPrevious => "Previous Match",
            Self::LogsSave => "Save Logs…",
            Self::LogsClear => "Clear Logs",
            Self::PullImage => "Pull Image…",
            Self::ImportImage => "Import Image…",
            Self::PruneImages => "Prune Unused Images…",
            Self::NewVolume => "New Volume",
            Self::PruneVolumes => "Prune Unused Volumes…",
            Self::NewNetwork => "New Network",
            Self::PruneNetworks => "Prune Unused Networks…",
            Self::ShowPodLogs => "Show Pod Logs",
            Self::DeletePod => "Delete Pod",
            Self::OpenPodTerminal => "Open Pod Terminal",
        }
    }

    /// The Swift app's key of the item; `None` for the one that has none (Open Pod Terminal).
    pub fn chord(self) -> Option<KeyChord> {
        Some(match self {
            Self::OpenPodTerminal => return None,
            Self::ShowPodLogs => KeyChord::cmd("l"),
            Self::DeletePod => KeyChord::cmd("backspace"),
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
            Self::CopyDockerContext => KeyChord::cmd("d").option().shift(),
            Self::StatsTogglePause => KeyChord::cmd("p").option(),
            Self::FilesEnclosingFolder => KeyChord::cmd("[").option(),
            Self::FilesCopyPath => KeyChord::cmd("c").option(),
            Self::FilesDownload => KeyChord::cmd("d").shift(),
            Self::LogsFind => KeyChord::cmd("f"),
            Self::LogsNext => KeyChord::cmd("g"),
            Self::LogsPrevious => KeyChord::cmd("g").shift(),
            Self::LogsSave => KeyChord::cmd("s"),
            Self::LogsClear => KeyChord::cmd("k"),
            Self::PullImage | Self::NewVolume | Self::NewNetwork => KeyChord::cmd("n"),
            Self::ImportImage => KeyChord::cmd("i").shift(),
            Self::PruneImages | Self::PruneVolumes | Self::PruneNetworks => {
                KeyChord::cmd("k").shift()
            }
        })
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
            Self::CopyDockerContext => Box::new(CopyDockerContext),
            Self::StatsTogglePause => Box::new(StatsTogglePause),
            Self::FilesEnclosingFolder => Box::new(FilesEnclosingFolder),
            Self::FilesCopyPath => Box::new(FilesCopyPath),
            Self::FilesDownload => Box::new(FilesDownload),
            Self::LogsFind => Box::new(LogsFind),
            Self::LogsNext => Box::new(LogsNext),
            Self::LogsPrevious => Box::new(LogsPrevious),
            Self::LogsSave => Box::new(LogsSave),
            Self::LogsClear => Box::new(LogsClear),
            Self::PullImage => Box::new(PullImage),
            Self::ImportImage => Box::new(ImportImage),
            Self::PruneImages => Box::new(PruneImages),
            Self::NewVolume => Box::new(NewVolume),
            Self::PruneVolumes => Box::new(PruneVolumes),
            Self::NewNetwork => Box::new(NewNetwork),
            Self::PruneNetworks => Box::new(PruneNetworks),
            Self::ShowPodLogs => Box::new(ShowPodLogs),
            Self::DeletePod => Box::new(DeletePod),
            Self::OpenPodTerminal => Box::new(OpenPodTerminal),
        }
    }
}

/// The key context the shell's root has while `page` is on show: a binding with this context fires only there.
pub fn key_context(page: ShellPage) -> &'static str {
    match page {
        ShellPage::Machines => "ColimaMachines",
        ShellPage::Containers => "ColimaContainers",
        ShellPage::Images => "ColimaImages",
        ShellPage::Volumes => "ColimaVolumes",
        ShellPage::Networks => "ColimaNetworks",
        ShellPage::Pods => "ColimaPods",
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
                let key = |c: PageCommand| c.chord().map(|k| k.binding(Platform::Mac));
                if a != b && key(a).is_some() && key(a) == key(b) {
                    assert!(
                        a.page().is_some() && b.page().is_some() && a.page() != b.page(),
                        "{a:?} and {b:?} share a key on one page"
                    );
                }
            }
        }
    }

    #[test]
    fn case_mac_05_the_swift_apps_keys_and_words_are_kept() {
        assert_eq!(
            PageCommand::StopMachine
                .chord()
                .unwrap()
                .binding(Platform::Mac),
            "alt-cmd-."
        );
        assert_eq!(PageCommand::PauseContainer.title(), "Pause Container");
        assert_eq!(PageCommand::DeleteMachine.title(), "Delete Machine…");
        assert_eq!(
            PageCommand::ResumeContainer
                .chord()
                .unwrap()
                .binding(Platform::Mac),
            "shift-cmd-u"
        );
    }

    #[test]
    fn case_mac_16_the_pod_items_have_the_swift_apps_words_and_keys() {
        assert_eq!(PageCommand::ShowPodLogs.title(), "Show Pod Logs");
        assert_eq!(PageCommand::DeletePod.title(), "Delete Pod");
        assert_eq!(PageCommand::OpenPodTerminal.title(), "Open Pod Terminal");
        let key = |c: PageCommand| c.chord().map(|k| k.binding(Platform::Mac));
        assert_eq!(key(PageCommand::ShowPodLogs).as_deref(), Some("cmd-l"));
        assert_eq!(
            key(PageCommand::DeletePod).as_deref(),
            Some("cmd-backspace")
        );
        assert_eq!(key(PageCommand::OpenPodTerminal), None);
        for c in [
            PageCommand::ShowPodLogs,
            PageCommand::DeletePod,
            PageCommand::OpenPodTerminal,
        ] {
            assert_eq!(c.page(), Some(ShellPage::Pods));
        }
    }
}
