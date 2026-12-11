// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The window runs the root reducer, and the second review's shell items (docs/test-cases-shell-root.md, CASE-SHELL-90 to 96):
//! TQ1 (one reducer), N1 (the keyboard after the page goes), N4 (the Add sheet asked for), N8 (a changed connection reaches the
//! sidebar), O4 (every row opens, with a notice where the host cannot show the page), N15 (the chip on Connections) and L-new 7 (the check on every page).
//! Each test opens the shell in a window of the test platform, starts the app's own keyboard setup and reads the ids table.

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_model::{Connection, DockerEndpoint, SshDestination, TargetId, TargetKind};
use desk_state::app::Page;
use desk_state::deps::NavigationRequest;
use desk_state::shell::{NoTarget, ShellAction};
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, Entity, TestAppContext, VisualTestContext};

struct Opened<'a> {
    shell: Entity<Shell>,
    cx: &'a mut VisualTestContext,
    world: World,
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    page: PageId,
    world: &str,
    target: Option<&str>,
) -> Opened<'a> {
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| {
        cx.set_global(Theme::new(Appearance::Light));
        desk_ui::init(cx, Appearance::Light).expect("the kit starts");
    });
    let world = World::load(world).unwrap();
    let env = ShellEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: target.map(String::from),
        state: None,
    };
    let (shell, cx) = cx.add_window_view(move |window, cx| Shell::new(env, page, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(cx);
    Opened { shell, cx, world }
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..10 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let window_id = cx.update(|window, _| window.window_handle().window_id().as_u64());
    test_id::clear_window(window_id);
    CURRENT.with(|c| c.set(window_id));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

thread_local! {
    static CURRENT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn table() -> Vec<test_id::Entry> {
    test_id::snapshot_window(CURRENT.with(|c| c.get()))
}

fn find(id: &str) -> Option<test_id::Entry> {
    table().into_iter().rev().find(|e| e.id == id)
}

fn focused() -> Vec<String> {
    table()
        .into_iter()
        .filter(|e| e.focused)
        .map(|e| e.id)
        .collect()
}

/// The page chord of a digit on this platform: Ctrl+<digit> on Linux and Windows, ⌘<digit> on the Mac.
fn chord(digit: &str) -> String {
    if castle_kit::key_chord::Platform::current().is_mac() {
        format!("cmd-{digit}")
    } else {
        format!("ctrl-{digit}")
    }
}

/// The sidebar chord: Ctrl+B, or ⌃⌘S on the Mac.
fn toggle() -> String {
    if castle_kit::key_chord::Platform::current().is_mac() {
        "ctrl-cmd-s".into()
    } else {
        "ctrl-b".into()
    }
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn page_of(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> PageId {
    shell.read_with(cx, |s, _| s.page())
}

fn target_of(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<TargetId> {
    shell.read_with(cx, |s, _| s.target())
}

fn prod() -> TargetId {
    TargetId::new("docker/ssh://deploy@prod-1")
}

/// CASE-SHELL-90 (TQ1): the window holds the root's state and its reducer does the root's work: `--target` is chosen by the root (no
/// toast), and an empty list is explained by the root.
#[gpui::test]
fn case_shell_90_view_the_window_runs_the_root_reducer(app: &mut TestAppContext) {
    {
        let Opened { shell, cx, .. } = open(
            app,
            PageId::Containers,
            "remote",
            Some("docker/ssh://deploy@prod-1"),
        );
        shell.read_with(cx, |s, _| {
            let root = s.root();
            assert_eq!(
                root.shell.target_id(),
                Some(prod()),
                "the root chose --target"
            );
            assert_eq!(root.start_target, None, "once");
            assert_eq!(root.shell.toast, None, "a start, not a choice");
            assert!(!root.shell.targets.is_empty());
        });
    }
    let Opened { shell, cx, .. } = open(app, PageId::Containers, "empty", None);
    shell.read_with(cx, |s, _| {
        assert_eq!(
            s.root().shell.no_target(),
            Some(NoTarget::NoMachine),
            "the root asked Colima why the list is empty"
        );
    });
}

/// CASE-SHELL-91 (N8): a changed connection reaches the sidebar and the chip's menu at once; no restart, no page change.
#[gpui::test]
fn case_shell_91_view_adding_a_host_puts_a_row_in_the_sidebar(cx: &mut TestAppContext) {
    let Opened { shell, cx, world } = open(cx, PageId::Connections, "remote", None);
    assert!(find("shell.conn.deploy-10-0-0-9").is_none());
    let host = Connection::new(
        "deploy@10.0.0.9",
        TargetKind::Docker {
            endpoint: DockerEndpoint::Ssh {
                destination: SshDestination::alias("deploy@10.0.0.9"),
                socket: None,
            },
        },
    );
    futures_lite::future::block_on(world.clients().connections.add(host)).unwrap();
    // What the Connections page does when it says "added": it asks through the window's navigator.
    shell.read_with(cx, |s, _| {
        s.navigator().open(NavigationRequest::refresh_targets())
    });
    settle(cx);
    assert!(
        find("shell.conn.deploy-10-0-0-9").is_some(),
        "a sidebar row"
    );
    assert_eq!(page_of(&shell, cx), PageId::Connections, "the page stays");
    // The chip's menu lists it too.
    shell.update(cx, |s, cx| s.act(ShellAction::PickerTapped, cx));
    settle(cx);
    assert!(
        find("toolbar.target.deploy-10-0-0-9").is_some(),
        "a row in the chip menu"
    );
}

/// Clicks the sidebar row `id` in the middle.
fn click_row(cx: &mut VisualTestContext, id: &str) {
    let row = find(id).unwrap_or_else(|| panic!("the row {id}"));
    cx.simulate_click(
        gpui::point(px(row.x + row.w / 2.0), px(row.y + row.h / 2.0)),
        gpui::Modifiers::none(),
    );
    settle(cx);
}

/// CASE-SHELL-92 (O4): every row opens its page. One the chosen host cannot show opens with a full-page notice that says why and
/// what to do; the page and the target stay what the person chose; no row is dimmed.
#[gpui::test]
fn case_shell_92_view_every_row_opens_and_a_page_the_host_cannot_show_says_why(
    cx: &mut TestAppContext,
) {
    let Opened { shell, cx, .. } = open(
        cx,
        PageId::Containers,
        "remote",
        Some("docker/ssh://deploy@prod-1"),
    );
    assert_eq!(target_of(&shell, cx), Some(prod()));
    for (row, page, id, title, primary) in [
        (
            "machines",
            PageId::Machines,
            "machines.notice.no-colima",
            "This host has no Colima",
            "Install Colima",
        ),
        (
            "commands",
            PageId::Commands,
            "commands.notice.no-colima",
            "This host has no Colima",
            "Install Colima",
        ),
        (
            "pods",
            PageId::Pods,
            "pods.notice.no-kubernetes",
            "Kubernetes is not running on this host",
            "Switch host",
        ),
        (
            "services",
            PageId::Services,
            "services.notice.no-kubernetes",
            "Kubernetes is not running on this host",
            "Switch host",
        ),
    ] {
        click_row(cx, &format!("sidebar.{row}"));
        assert_eq!(page_of(&shell, cx), page, "{row} opens");
        assert_eq!(
            target_of(&shell, cx),
            Some(prod()),
            "the target stays on {row}"
        );
        let notice = find(id).unwrap_or_else(|| panic!("the notice {id}"));
        assert_eq!(notice.text, title);
        let button = find(&format!("{row}.notice.primary")).expect("the main button");
        assert_eq!(button.text, primary);
        assert!(
            find("shell.toast").is_none_or(|t| !t.text.contains("is not")),
            "no refusal toast"
        );
        // The toolbar of the page behind it is gone: the notice is the page.
        assert!(
            find("toolbar.actions").is_none(),
            "no page buttons over a notice"
        );
    }
    // A chord opens it the same way (Ctrl+7 is Machines).
    press(cx, &chord("1"));
    assert_eq!(page_of(&shell, cx), PageId::Containers);
    assert!(
        find("machines.notice.no-colima").is_none(),
        "a page the host can show has no notice"
    );
    press(cx, &chord("7"));
    assert_eq!(page_of(&shell, cx), PageId::Machines);
    assert!(find("machines.notice.no-colima").is_some());
    // Machines also offers Switch host: it opens the list of connections, and choosing a host keeps the person on the page.
    assert!(find("toolbar.target.prod-1").is_none(), "the list is shut");
    click_row(cx, "machines.notice.secondary");
    assert!(
        find("toolbar.target.prod-1").is_some(),
        "Switch host opens the list of connections"
    );
    assert_eq!(page_of(&shell, cx), PageId::Machines, "and the page stays");
}

/// CASE-SHELL-92 (O4) on the Linux world with Colima (the machine `default` is chosen): Machines and Commands are the real pages, and
/// Pods and Services open and say Kubernetes is off for the machine (as the Swift app's do). No notice anywhere; the target stays.
#[gpui::test]
fn case_shell_92_view_a_colima_machine_on_linux_shows_every_page_without_a_notice(
    cx: &mut TestAppContext,
) {
    let Opened { shell, cx, .. } = open(cx, PageId::Containers, "busy-20-linux", None);
    let target = target_of(&shell, cx);
    assert_eq!(target, Some(TargetId::colima("default")));
    for (row, page, id) in [
        ("machines", PageId::Machines, "page.machines"),
        ("commands", PageId::Commands, "page.commands"),
        ("pods", PageId::Pods, "page.pods"),
        ("services", PageId::Services, "page.services"),
    ] {
        click_row(cx, &format!("sidebar.{row}"));
        assert_eq!(page_of(&shell, cx), page, "{row} opens");
        assert_eq!(target_of(&shell, cx), target, "the target stays");
        assert!(find(id).is_some(), "the page {id}");
        assert!(
            !table().iter().any(|e| e.id.contains(".notice.")),
            "a Colima machine has no notice"
        );
    }
}

/// CASE-SHELL-92 (O4) on the Linux remote world: the same pages on an SSH host open with their notices, and going back to a Colima
/// machine from "Switch host" shows the real page.
#[gpui::test]
fn case_shell_92_view_a_linux_host_on_ssh_opens_every_page_with_a_notice(cx: &mut TestAppContext) {
    let Opened { shell, cx, .. } = open(
        cx,
        PageId::Containers,
        "remote-linux",
        Some("docker/ssh://deploy@prod-1"),
    );
    let target = target_of(&shell, cx);
    assert_eq!(target, Some(prod()));
    for (row, page, id) in [
        ("machines", PageId::Machines, "machines.notice.no-colima"),
        ("commands", PageId::Commands, "commands.notice.no-colima"),
        ("pods", PageId::Pods, "pods.notice.no-kubernetes"),
        (
            "services",
            PageId::Services,
            "services.notice.no-kubernetes",
        ),
    ] {
        click_row(cx, &format!("sidebar.{row}"));
        assert_eq!(page_of(&shell, cx), page, "{row} opens");
        assert_eq!(target_of(&shell, cx), target, "the target stays");
        assert!(find(id).is_some(), "the notice {id}");
    }
    // Choosing a Colima machine while a notice is up brings the page itself, with no second click.
    click_row(cx, "sidebar.machines");
    shell.update(cx, |s, cx| {
        s.act(ShellAction::SelectTarget(TargetId::colima("default")), cx)
    });
    settle(cx);
    assert_eq!(page_of(&shell, cx), PageId::Machines);
    assert!(find("machines.notice.no-colima").is_none());
    assert!(find("page.machines").is_some());
}

/// CASE-SHELL-92 (O4): the window starts on a page the host cannot show (`--page machines --target prod-1`): the notice is there and
/// the target is the one asked for.
#[gpui::test]
fn case_shell_92_view_the_window_may_start_on_a_notice(cx: &mut TestAppContext) {
    let Opened { shell, cx, .. } = open(
        cx,
        PageId::Machines,
        "remote",
        Some("docker/ssh://deploy@prod-1"),
    );
    assert_eq!(target_of(&shell, cx), Some(prod()));
    assert!(
        find("machines.notice.no-colima").is_some(),
        "{:?}",
        table().iter().map(|e| e.id.clone()).collect::<Vec<_>>()
    );
}

/// CASE-SHELL-93 (N4): the Connections page asked for its Add sheet opens on it.
#[gpui::test]
fn case_shell_93_view_the_add_ask_opens_the_sheet(app: &mut TestAppContext) {
    {
        let Opened { shell, cx, .. } = open(app, PageId::Containers, "remote", None);
        shell.read_with(cx, |s, _| {
            s.navigator()
                .open(NavigationRequest::page(Page::Connections).with_selection("add"))
        });
        settle(cx);
        assert_eq!(page_of(&shell, cx), PageId::Connections);
        assert!(
            find("connections.sheet.tab.kubernetes").is_some(),
            "the Add sheet is open"
        );
    }
    // A plain visit does not open it.
    let Opened { cx, .. } = open(app, PageId::Containers, "remote", None);
    press(cx, &chord("0"));
    assert!(find("page.connections").is_some());
    assert!(find("connections.sheet.tab.kubernetes").is_none());
}

/// CASE-SHELL-94 (N1): when the page goes, the window takes the keyboard, so the next chord works.
#[gpui::test]
fn case_shell_94_view_focus_goes_to_the_window_when_the_page_goes(cx: &mut TestAppContext) {
    let Opened { shell, cx, .. } = open(cx, PageId::Volumes, "busy-20", None);
    // Tab to a page button (the `+` of Volumes is the first of the page's own stops after the chip).
    let mut on_page_button = false;
    for _ in 0..30 {
        press(cx, "tab");
        if focused().iter().any(|f| f == "volumes-new") {
            on_page_button = true;
            break;
        }
    }
    assert!(on_page_button, "Tab reaches volumes-new: {:?}", focused());
    press(cx, &chord("3"));
    assert_eq!(page_of(&shell, cx), PageId::Images);
    assert_eq!(
        focused(),
        vec!["shell.root".to_string()],
        "the window has the keyboard"
    );
    // A chord after a chord works, as many times as it is pressed.
    for (digit, page) in [
        ("2", PageId::Volumes),
        ("1", PageId::Containers),
        ("3", PageId::Images),
        ("4", PageId::Networks),
    ] {
        let keys = chord(digit);
        press(cx, &keys);
        assert_eq!(page_of(&shell, cx), page, "{keys}");
        // The window has the keyboard, or the new page's own root does when it takes it as it is built (the Containers list, as on
        // Swift); never a control of the page that went.
        let f = focused();
        assert!(
            f == ["shell.root"] || f == [format!("page.{}", page_of(&shell, cx).id())],
            "after {keys}: {f:?}"
        );
    }
    // The sidebar folds: the row that had the keyboard goes; the window takes it and the next chord works.
    press(cx, &toggle());
    assert!(find("sidebar.containers").is_none());
    assert_eq!(focused(), vec!["shell.root".to_string()], "after Ctrl+B");
    press(cx, &chord("1"));
    assert_eq!(page_of(&shell, cx), PageId::Containers);
    press(cx, &toggle());
    assert!(find("sidebar.containers").is_some());
    press(cx, &chord("3"));
    assert_eq!(page_of(&shell, cx), PageId::Images);
}

/// CASE-SHELL-94 (N1): the same from the Containers list, where the review saw six chord round trips stop after the first.
#[gpui::test]
fn case_shell_94_view_a_chord_after_a_chord_works_from_the_containers_list(
    cx: &mut TestAppContext,
) {
    let Opened { shell, cx, .. } = open(cx, PageId::Containers, "busy-20", None);
    for _ in 0..6 {
        press(cx, &chord("3"));
        assert_eq!(page_of(&shell, cx), PageId::Images);
        press(cx, &chord("1"));
        assert_eq!(page_of(&shell, cx), PageId::Containers);
    }
}

/// CASE-SHELL-95 (N15): the Connections toolbar has the target chip, as every other page does.
#[gpui::test]
fn case_shell_95_view_the_connections_toolbar_has_the_target_chip(cx: &mut TestAppContext) {
    let Opened { cx, .. } = open(cx, PageId::Connections, "remote", None);
    let chip = find("toolbar.target").expect("the chip is on the Connections page");
    assert_eq!(chip.text, "default");
    // It opens the menu.
    cx.simulate_click(
        gpui::point(px(chip.x + chip.w / 2.0), px(chip.y + chip.h / 2.0)),
        gpui::Modifiers::none(),
    );
    settle(cx);
    assert!(find("toolbar.target.menu").is_some());
}

/// CASE-SHELL-96 (L-new 7): the check of the chosen connection shows on every page.
#[gpui::test]
fn case_shell_96_view_the_check_of_the_chosen_connection_shows_on_every_page(
    cx: &mut TestAppContext,
) {
    for page in [
        PageId::Containers,
        PageId::Images,
        PageId::Volumes,
        PageId::Networks,
        PageId::Monitor,
        PageId::Connections,
    ] {
        let Opened { .. } = open(cx, page, "remote", Some("docker/ssh://deploy@prod-1"));
        assert!(
            find("shell.conn.prod-1.chosen").is_some(),
            "{}: the chosen connection has its check",
            page.id()
        );
    }
}

/// CASE-SHELL-97 (O5): the window's title is the page and the app's name, and follows the page.
#[gpui::test]
fn case_shell_97_view_the_window_title_follows_the_page(cx: &mut TestAppContext) {
    let Opened { shell, cx, .. } = open(cx, PageId::Containers, "busy-20", None);
    let title =
        |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.window_title().to_string());
    assert_eq!(title(cx), "Containers — Colima Desk");
    press(cx, &chord("3"));
    assert_eq!(title(cx), "Images — Colima Desk");
    press(cx, &chord("8"));
    assert_eq!(title(cx), "Activity Monitor — Colima Desk");
    // A page that shows a notice is still the page the person opened.
    press(cx, &chord("5"));
    assert_eq!(title(cx), "Pods — Colima Desk");
}

/// CASE-SHELL-98 (O4, owner picture 01): the Commands page of a host with no Colima installed offers Install Colima, which opens
/// Colima's install page, and Check Again beside it.
#[gpui::test]
fn case_shell_98_view_the_commands_page_without_colima_has_an_install_button(
    cx: &mut TestAppContext,
) {
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    {
        let opened = opened.clone();
        cx.update(|cx| {
            cx.set_global(desk_ui::LinkOpener(std::rc::Rc::new(move |url: &str| {
                opened.borrow_mut().push(url.to_string());
                Ok(())
            })))
        });
    }
    let Opened { cx, .. } = open(cx, PageId::Commands, "no-colima-linux", None);
    let screen = find("commands.not-installed").unwrap_or_else(|| {
        panic!(
            "the not-installed screen: {:?}",
            table().iter().map(|e| e.id.clone()).collect::<Vec<_>>()
        )
    });
    assert_eq!(screen.text, "Colima is not installed");
    let check = find("commands.not-installed.secondary").expect("Check Again");
    assert_eq!(check.text, "Check Again");
    let install = find("commands.not-installed.primary").expect("Install Colima");
    assert_eq!(install.text, "Install Colima");
    assert!(install.x > check.x, "the suggested action ends the row");
    cx.simulate_click(
        gpui::point(
            px(install.x + install.w / 2.0),
            px(install.y + install.h / 2.0),
        ),
        gpui::Modifiers::none(),
    );
    settle(cx);
    assert_eq!(
        *opened.borrow(),
        vec![desk_state::shell::COLIMA_INSTALL_URL.to_string()]
    );
}

/// CASE-SHELL-98: the Machines page of a host with no Colima installed has an Install Colima button off the Mac (the Mac's own is
/// Homebrew's, the Swift page).
#[gpui::test]
fn case_shell_98_view_the_machines_page_without_colima_has_an_install_button(
    cx: &mut TestAppContext,
) {
    let _opened = open(cx, PageId::Machines, "no-colima-linux", None);
    assert!(
        find("machines-not-installed").is_some(),
        "the not-installed page"
    );
    let id = if std::env::consts::OS == "macos" {
        "machines-tools-install"
    } else {
        "machines-install-colima"
    };
    assert!(find(id).is_some(), "{id}");
    assert!(find("machines-check-again").is_some());
}
