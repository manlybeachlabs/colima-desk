// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Mac's menu bar: the app menu (About, Check for Updates…, Settings… ⌘,, Services, Hide, Quit ⌘Q), File (New Container… ⌘N, Open in
//! New Window ⌘I, Connection Manager ⇧⌘1, Open Connection… ⇧⌘K, Migrate from Docker Desktop…, Close Window ⌘W), Edit, View (the pages
//! with their keys, the sidebar),
//! Machine and Container (acting on the selected row, greyed when none: `desk_ui::shell::page_menu`) and Window (Minimize, Zoom), as the
//! Swift app has them (`Sources/ColimaDesk/RootMenus.swift`, `Sources/FeatureShell/Commands.swift`).
//!
//! The menu items are GPUI actions. Each acts on the Colima Desk window that is in front through [`Shell::run_command`], the same
//! door the keys of the window use, so a key and its menu item cannot disagree. The keys are the window's own chords
//! (`desk_ui::shell::page_chord` and the others), so the menu draws them as ⌘1, ⌃⌘S and so on.
//!
//! Other systems have no menu bar to fill: [`install`] does nothing there (the keys of the window work as before).

use crate::app::Ctl;
use castle_kit::gpui_base::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
use castle_kit::key_chord::{KeyChord, Platform};
use desk_state::help::HelpItem;
use desk_state::shell::ShellPage;
use desk_ui::shell::page_menu::{self, PageCommand};
use desk_ui::shell::{page_chord, settings_chord, sidebar_chord, Command, Shell};
use desk_ui::PageId;
use gpui::{
    actions, Action, App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, WindowHandle,
};
use std::rc::Rc;

actions!(
    colima_desk_menu,
    [
        AboutColimaDesk,
        CheckForUpdates,
        OpenSettings,
        QuitColimaDesk,
        HideColimaDesk,
        HideOthers,
        ShowAll,
        OpenInNewWindow,
        CloseWindow,
        MinimizeWindow,
        ZoomWindow,
        ToggleSidebar,
        OpenConnectionManager,
        OpenConnection,
        ShowContainers,
        ShowVolumes,
        ShowImages,
        ShowNetworks,
        ShowPods,
        ShowServices,
        ShowMachines,
        ShowMonitor,
        ShowCommands,
        ShowConnections,
        MigrateFromDockerDesktop,
        HelpColimaDesk,
        HelpColimaDocs,
        HelpReportBug,
        HelpRequestFeature,
        HelpShowLogs,
        HelpCopyDiagnostics,
    ]
);

/// A menu item of an action that is already boxed (`MenuItem::action` takes the action itself).
fn boxed_item(name: &'static str, action: Box<dyn Action>) -> MenuItem {
    MenuItem::Action {
        name: name.into(),
        action,
        os_action: None,
        checked: false,
        disabled: false,
    }
}

/// The item of a command of the page on show (the Machine and Container menus, File > New Container…). It is greyed whenever the window
/// has no handler for its action: the shell adds one only while the page can take the command.
fn page_item(command: PageCommand) -> MenuItem {
    boxed_item(command.title(), command.action())
}

/// The pages of the View menu, in the order of their keys (`ShellPage::NUMBERED`), each with the action its item sends.
fn pages() -> [(ShellPage, &'static str, Box<dyn gpui::Action>); 10] {
    [
        (
            ShellPage::Containers,
            "Containers",
            Box::new(ShowContainers),
        ),
        (ShellPage::Volumes, "Volumes", Box::new(ShowVolumes)),
        (ShellPage::Images, "Images", Box::new(ShowImages)),
        (ShellPage::Networks, "Networks", Box::new(ShowNetworks)),
        (ShellPage::Pods, "Pods", Box::new(ShowPods)),
        (ShellPage::Services, "Services", Box::new(ShowServices)),
        (ShellPage::Machines, "Machines", Box::new(ShowMachines)),
        (
            ShellPage::Monitor,
            "Activity Monitor",
            Box::new(ShowMonitor),
        ),
        (ShellPage::Commands, "Commands", Box::new(ShowCommands)),
        (
            ShellPage::Connections,
            "Connections",
            Box::new(ShowConnections),
        ),
    ]
}

/// The key of every item, as the window's own chord (`None`: the item has no key).
fn chords() -> Vec<(Box<dyn gpui::Action>, KeyChord)> {
    let mut list: Vec<(Box<dyn gpui::Action>, KeyChord)> = vec![
        (Box::new(OpenSettings), settings_chord()),
        (Box::new(QuitColimaDesk), KeyChord::cmd("q")),
        (Box::new(HideColimaDesk), KeyChord::cmd("h")),
        (Box::new(HideOthers), KeyChord::cmd("h").option()),
        (Box::new(OpenInNewWindow), KeyChord::cmd("i")),
        (Box::new(CloseWindow), KeyChord::cmd("w")),
        (Box::new(MinimizeWindow), KeyChord::cmd("m")),
        (Box::new(ToggleSidebar), sidebar_chord(Platform::current())),
        // ia-S39: both open the Connection Manager.
        (Box::new(OpenConnectionManager), KeyChord::cmd("1").shift()),
        (Box::new(OpenConnection), KeyChord::cmd("k").shift()),
        // Colima Desk Help is ⌘? (the Swift app's key).
        (Box::new(HelpColimaDesk), KeyChord::cmd("?")),
    ];
    for (page, _, action) in pages() {
        if let Some(chord) = page_chord(page) {
            list.push((action, chord));
        }
    }
    list
}

/// The menu bar. `None` of the kit's own words are made here: titles are the Swift app's.
pub fn menus() -> Vec<Menu> {
    let view_pages = pages()
        .into_iter()
        .map(|(_, title, action)| boxed_item(title, action))
        .collect::<Vec<_>>();
    vec![
        Menu::new("Colima Desk").items([
            MenuItem::action("About Colima Desk", AboutColimaDesk),
            MenuItem::action("Check for Updates…", CheckForUpdates),
            MenuItem::separator(),
            MenuItem::action("Settings…", OpenSettings),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Colima Desk", HideColimaDesk),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Colima Desk", QuitColimaDesk),
        ]),
        Menu::new("File").items([
            page_item(PageCommand::NewContainer),
            page_item(PageCommand::PullImage),
            page_item(PageCommand::ImportImage),
            page_item(PageCommand::PruneImages),
            page_item(PageCommand::NewVolume),
            page_item(PageCommand::PruneVolumes),
            page_item(PageCommand::NewNetwork),
            page_item(PageCommand::PruneNetworks),
            MenuItem::action("Open in New Window", OpenInNewWindow),
            MenuItem::separator(),
            MenuItem::action("Connection Manager", OpenConnectionManager),
            MenuItem::action("Open Connection…", OpenConnection),
            MenuItem::separator(),
            // Opens the Migrate from Docker Desktop sheet over the window in front (`Shell::run_command`).
            MenuItem::action("Migrate from Docker Desktop…", MigrateFromDockerDesktop),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("View").items(
            [MenuItem::action("Toggle Sidebar", ToggleSidebar)]
                .into_iter()
                .chain([MenuItem::separator()])
                .chain(view_pages),
        ),
        Menu::new("Machine").items(
            [
                PageCommand::NewMachine,
                PageCommand::StartMachine,
                PageCommand::StopMachine,
                PageCommand::RestartMachine,
                PageCommand::DeleteMachine,
                PageCommand::RefreshMachines,
                PageCommand::CopyDockerContext,
            ]
            .map(page_item),
        ),
        Menu::new("Container").items(
            [
                PageCommand::StartContainer,
                PageCommand::StopContainer,
                PageCommand::RestartContainer,
                PageCommand::PauseContainer,
                PageCommand::ResumeContainer,
                PageCommand::StatsTogglePause,
                PageCommand::FilesEnclosingFolder,
                PageCommand::FilesCopyPath,
                PageCommand::FilesDownload,
                PageCommand::LogsFind,
                PageCommand::LogsNext,
                PageCommand::LogsPrevious,
                PageCommand::LogsSave,
                PageCommand::LogsClear,
                PageCommand::ShowPodLogs,
                PageCommand::DeletePod,
                PageCommand::OpenPodTerminal,
            ]
            .map(page_item),
        ),
        Menu::new("Window").items([
            MenuItem::action("Minimize", MinimizeWindow),
            MenuItem::action("Zoom", ZoomWindow),
        ]),
        // The Help menu of the Swift app: the project's pages and Colima's, each in the browser, then Show Logs (the app's log folder) and
        // Copy Diagnostics (versions only).
        Menu::new("Help").items([
            MenuItem::action("Colima Desk Help", HelpColimaDesk),
            MenuItem::action("Colima Documentation", HelpColimaDocs),
            MenuItem::action("Report a Bug", HelpReportBug),
            MenuItem::action("Request a Feature", HelpRequestFeature),
            MenuItem::separator(),
            MenuItem::action("Show Logs", HelpShowLogs),
            MenuItem::action("Copy Diagnostics", HelpCopyDiagnostics),
        ]),
    ]
}

/// The Colima Desk window in front: the active window when it is one, else the main window.
fn front(ctl: &Ctl, cx: &mut App) -> Option<WindowHandle<Shell>> {
    cx.active_window()
        .and_then(|w| w.downcast::<Shell>())
        .or_else(|| ctl.main_window(cx))
}

/// Sets the menu bar and the keys beside its items, and handles the items. Does nothing off the Mac.
pub fn install(ctl: &Rc<Ctl>, cx: &mut App) {
    if !Platform::current().is_mac() {
        return;
    }
    let bindings: Vec<KeyBinding> = chords()
        .into_iter()
        .filter_map(|(action, chord)| {
            KeyBinding::load(
                &chord.binding(Platform::current()),
                action,
                None,
                false,
                None,
                cx,
            )
            .ok()
        })
        .collect();
    cx.bind_keys(bindings);
    // The keys of the page commands: bound in their page's key context, so ⇧⌘R restarts the machine on Machines and the container on
    // Containers.
    let page_bindings: Vec<KeyBinding> = PageCommand::ALL
        .into_iter()
        .filter_map(|command| {
            let context = match command.page() {
                Some(page) => Some(Rc::new(
                    gpui::KeyBindingContextPredicate::parse(page_menu::key_context(page)).ok()?,
                )),
                None => None,
            };
            KeyBinding::load(
                &command.chord()?.binding(Platform::current()),
                command.action(),
                context,
                false,
                None,
                cx,
            )
            .ok()
        })
        .collect();
    cx.bind_keys(page_bindings);
    cx.set_menus(menus());

    // A page of the View menu, and the keys beside them.
    macro_rules! page {
        ($action:ty, $page:expr) => {{
            let ctl = ctl.clone();
            cx.on_action(move |_: &$action, cx: &mut App| {
                run(&ctl, cx, Command::Page($page));
            });
        }};
    }
    page!(ShowContainers, ShellPage::Containers);
    page!(ShowVolumes, ShellPage::Volumes);
    page!(ShowImages, ShellPage::Images);
    page!(ShowNetworks, ShellPage::Networks);
    page!(ShowPods, ShellPage::Pods);
    page!(ShowServices, ShellPage::Services);
    page!(ShowMachines, ShellPage::Machines);
    page!(ShowMonitor, ShellPage::Monitor);
    page!(ShowCommands, ShellPage::Commands);
    page!(ShowConnections, ShellPage::Connections);
    macro_rules! command {
        ($action:ty, $command:expr) => {{
            let ctl = ctl.clone();
            cx.on_action(move |_: &$action, cx: &mut App| run(&ctl, cx, $command));
        }};
    }
    command!(ToggleSidebar, Command::ToggleSidebar);
    for open in [0, 1] {
        let ctl = ctl.clone();
        if open == 0 {
            cx.on_action(move |_: &OpenConnectionManager, cx: &mut App| ctl.open_manager(cx));
        } else {
            cx.on_action(move |_: &OpenConnection, cx: &mut App| ctl.open_manager(cx));
        }
    }
    command!(OpenInNewWindow, Command::OpenInNewWindow);
    command!(MigrateFromDockerDesktop, Command::MigrateFromDockerDesktop);

    // The pages that live in the app's own window rather than the shell's key table: About and Settings, with a window opened for them
    // when only the tray was left.
    {
        let ctl = ctl.clone();
        cx.on_action(move |_: &AboutColimaDesk, cx: &mut App| {
            ctl.open_main(Some(PageId::About), cx)
        });
    }
    {
        let ctl = ctl.clone();
        cx.on_action(move |_: &OpenSettings, cx: &mut App| {
            ctl.open_main(Some(PageId::Settings), cx)
        });
    }
    {
        // The update status and its button live in Settings > General > Updates: the item opens it and starts the check.
        let ctl = ctl.clone();
        cx.on_action(move |_: &CheckForUpdates, cx: &mut App| ctl.check_for_updates(cx));
    }
    // The Help menu: the window in front does it (its toast says Copy Diagnostics copied); with no window the links and Show Logs
    // still work, and Copy Diagnostics opens the main window first.
    macro_rules! help {
        ($action:ty, $item:expr) => {{
            let ctl = ctl.clone();
            cx.on_action(move |_: &$action, cx: &mut App| help(&ctl, cx, $item));
        }};
    }
    help!(HelpColimaDesk, HelpItem::Help);
    help!(HelpColimaDocs, HelpItem::ColimaDocs);
    help!(HelpReportBug, HelpItem::ReportBug);
    help!(HelpRequestFeature, HelpItem::RequestFeature);
    help!(HelpShowLogs, HelpItem::ShowLogs);
    help!(HelpCopyDiagnostics, HelpItem::CopyDiagnostics);
    cx.on_action(|_: &QuitColimaDesk, cx: &mut App| cx.quit());
    cx.on_action(|_: &HideColimaDesk, cx: &mut App| cx.hide());
    cx.on_action(|_: &HideOthers, cx: &mut App| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx: &mut App| cx.unhide_other_apps());
    // On the window in front, once the update that took the key is over (see `run`).
    cx.on_action(|_: &CloseWindow, cx: &mut App| {
        on_front_window(cx, |window| window.remove_window())
    });
    cx.on_action(|_: &MinimizeWindow, cx: &mut App| {
        on_front_window(cx, |window| window.minimize_window())
    });
    cx.on_action(|_: &ZoomWindow, cx: &mut App| on_front_window(cx, |window| window.zoom_window()));
}

/// A Help item: on the window in front; with none, a link opens at once, Show Logs shows the folder, and Copy Diagnostics brings the
/// main window back to do it.
fn help(ctl: &Rc<Ctl>, cx: &mut App, item: HelpItem) {
    if front(ctl, cx).is_none() {
        match (item, item.url()) {
            (_, Some(url)) => return desk_ui::open_link(cx, &url),
            (HelpItem::ShowLogs, _) => return desk_ui::applog::reveal(cx),
            _ => ctl.open_main(None, cx),
        }
    }
    run(ctl, cx, Command::Help(item));
}

/// Does `f` to the window in front (any of the app's windows), after the current update.
fn on_front_window(cx: &mut App, f: impl FnOnce(&mut gpui::Window) + 'static) {
    cx.defer(move |cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, _| f(window));
        }
    });
}

/// Runs `command` on the window in front, or on the main window the tray opens when none is in front. An action handler runs while the
/// window that took the key is being updated, so the work is deferred until that update is over (updating the same window from inside
/// it fails and the command would be lost).
fn run(ctl: &Rc<Ctl>, cx: &mut App, command: Command) {
    let ctl = ctl.clone();
    cx.defer(move |cx| match front(&ctl, cx) {
        Some(handle) => {
            let _ = handle.update(cx, |shell, _window, cx| shell.run_command(command, cx));
        }
        None => {
            if let Command::Page(page) = command {
                if let Some(page) = PageId::from_id(page.id()) {
                    ctl.open_main(Some(page), cx);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every menu item that has a key shows the window's own chord, so the menu and the window cannot disagree, and none of the
    /// chords of the menu is bound twice.
    #[test]
    fn case_wire_74_the_menu_keys_are_the_windows_chords_and_none_is_bound_twice() {
        let mut seen = std::collections::HashSet::new();
        for (_, chord) in chords() {
            let text = chord.binding(Platform::Mac);
            assert!(seen.insert(text.clone()), "{text} is bound twice");
        }
        // The ones the owner named: Settings… ⌘, and Quit ⌘Q.
        assert!(seen.contains("cmd-,"));
        assert!(seen.contains("cmd-q"));
        assert!(seen.contains("cmd-1"));
        // Toggle Sidebar is ⌃⌘S on the Mac and Ctrl+B elsewhere (`sidebar_chord`): the chord of the system the test runs on.
        let sidebar = if Platform::current().is_mac() {
            "ctrl-cmd-s"
        } else {
            "cmd-b"
        };
        assert!(seen.contains(sidebar), "{sidebar} missing: {seen:?}");
    }

    #[test]
    fn case_wire_75_the_menu_bar_has_the_swift_apps_menus_in_order() {
        let names: Vec<String> = menus().into_iter().map(|m| m.name.to_string()).collect();
        assert_eq!(
            names,
            [
                "Colima Desk",
                "File",
                "Edit",
                "View",
                "Machine",
                "Container",
                "Window",
                "Help"
            ]
        );
    }

    fn titles(menu: &str) -> Vec<String> {
        menus()
            .into_iter()
            .find(|m| m.name.as_ref() == menu)
            .unwrap()
            .items
            .into_iter()
            .map(|i| match i {
                MenuItem::Action { name, .. } => name.to_string(),
                MenuItem::Separator => "-".into(),
                _ => "?".into(),
            })
            .collect()
    }

    #[test]
    fn case_mac_14_the_help_menu_has_every_item_of_the_swift_app_with_a_line_before_show_logs() {
        let swift: Vec<&str> = HelpItem::ALL.iter().map(|i| i.title()).collect();
        let mut want: Vec<&str> = swift[..4].to_vec();
        want.push("-");
        want.extend(&swift[4..]);
        assert_eq!(titles("Help"), want);
        // Colima Desk Help has the Swift app's key, ⌘?.
        assert!(chords()
            .iter()
            .any(|(a, c)| a.partial_eq(&HelpColimaDesk) && c.binding(Platform::Mac) == "cmd-?"));
    }

    #[test]
    fn case_mac_15_the_file_menu_keeps_migrate_between_its_lines() {
        let file = titles("File");
        let at = file
            .iter()
            .position(|t| t == "Migrate from Docker Desktop…")
            .unwrap();
        assert_eq!(file[at - 1], "-");
        assert_eq!(file[at + 1], "-");
        assert_eq!(file[at + 2], "Close Window");
    }
}
