// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The connection switcher in the window (shell-S75 to shell-S82, J1 of the v0.3 UX design): the button at the top of the sidebar, its
//! popover, the filter, the chords, the page that stays, and the notice of a host that does not answer. Each test opens the shell in a
//! window of the test platform with the app's own keyboard setup and reads the ids table.

use castle_kit::key_chord::Platform;
use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_model::TargetId;
use desk_ui::shell::{all_chords, command_for, host_chord, switcher_chord, Command};
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, Entity, Keystroke, TestAppContext, VisualTestContext};

fn open<'a>(
    cx: &'a mut TestAppContext,
    page: PageId,
    world: &str,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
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
        target: None,
        state: None,
    };
    let (shell, cx) = cx.add_window_view(move |window, cx| Shell::new(env, page, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(cx);
    (shell, cx)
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

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn type_text(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    settle(cx);
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let e = find(id).unwrap_or_else(|| panic!("{id} is drawn"));
    cx.simulate_click(
        gpui::point(px(e.x + e.w / 2.0), px(e.y + e.h / 2.0)),
        gpui::Modifiers::none(),
    );
    settle(cx);
}

fn mac() -> bool {
    Platform::current().is_mac()
}

/// The chord that opens the switcher in the keys of `simulate_keystrokes`.
fn open_keys() -> &'static str {
    if mac() {
        "cmd-shift-o"
    } else {
        "ctrl-shift-o"
    }
}

/// The chord of the n-th connection in the keys of `simulate_keystrokes`.
fn host_keys(n: u8) -> String {
    if mac() {
        format!("ctrl-cmd-{n}")
    } else {
        format!("ctrl-shift-{n}")
    }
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

fn words(id: &str) -> String {
    find(id).unwrap_or_else(|| panic!("{id} is drawn")).text
}

/// CASE-SHELL-112 (shell-S75, S77): the button at the top of the sidebar names the connection and how it is; a click opens the popover
/// with the filter focused and a row per connection; Escape shuts it again.
#[gpui::test]
fn case_shell_112_view_the_button_opens_the_popover_with_the_filter_focused(
    app: &mut TestAppContext,
) {
    let (_shell, cx) = open(app, PageId::Containers, "remote");
    let button = find("shell.switcher").expect("the switcher button is on every page");
    let name = if mac() { "This Mac" } else { "This computer" };
    assert!(button.text.starts_with(name), "{}", button.text);
    assert!(
        button.text.contains('·'),
        "a second line follows the name: {}",
        button.text
    );
    assert!(
        button.x < 230.0 && button.y < 60.0,
        "the button is at the top of the sidebar: {button:?}"
    );
    assert!(find("shell.switcher-menu").is_none(), "shut at first");
    click(cx, "shell.switcher");
    assert!(
        find("shell.switcher-menu").is_some(),
        "a click opens the popover"
    );
    for id in [
        "shell.switcher.computer",
        "shell.switcher.prod-1",
        "shell.switcher.gke-prod",
        "shell.switcher.add-host",
        "shell.switcher.manage",
    ] {
        assert!(find(id).is_some(), "{id} is a row of the popover");
    }
    assert!(
        find("shell.switcher-filter").is_some_and(|f| f.focused),
        "the filter has the keyboard"
    );
    press(cx, "escape");
    assert!(find("shell.switcher-menu").is_none(), "Escape shuts it");
}

/// CASE-SHELL-113 (shell-S77, S78, S63): typing filters the rows; Down and Return choose the highlighted one; the page stays and the
/// button names the new connection.
#[gpui::test]
fn case_shell_113_view_the_filter_narrows_and_return_chooses_keeping_the_page(
    app: &mut TestAppContext,
) {
    let (shell, cx) = open(app, PageId::Images, "remote");
    press(cx, open_keys());
    assert!(
        find("shell.switcher-menu").is_some(),
        "the chord opens the popover"
    );
    type_text(cx, "prod");
    assert!(find("shell.switcher.prod-1").is_some());
    assert!(
        find("shell.switcher.build-box").is_none(),
        "the filter hides the rest"
    );
    // The first match is highlighted; Return chooses it.
    assert_eq!(words("shell.switcher-highlight"), "prod-1");
    press(cx, "enter");
    assert!(
        find("shell.switcher-menu").is_none(),
        "choosing shuts the popover"
    );
    assert_eq!(target_of(&shell, cx), Some(prod()));
    assert_eq!(page_of(&shell, cx), PageId::Images, "the page stays");
    assert!(
        words("shell.switcher").starts_with("prod-1"),
        "{}",
        words("shell.switcher")
    );
    assert_eq!(words("shell.toast"), "Showing prod-1");
}

/// CASE-SHELL-114 (shell-S78): the chord of a number chooses that connection without opening the popover, and every chord the
/// switcher adds is distinct from the others and not a reserved Linux key.
#[gpui::test]
fn case_shell_114_view_the_host_chords_choose_the_numbered_connection(app: &mut TestAppContext) {
    let (shell, cx) = open(app, PageId::Containers, "remote");
    let before = target_of(&shell, cx);
    // 1 is This computer, 2 the first favourite or host.
    press(cx, &host_keys(2));
    assert!(
        find("shell.switcher-menu").is_none(),
        "a chord does not open the popover"
    );
    assert_ne!(
        target_of(&shell, cx),
        before,
        "the second connection is chosen"
    );
    assert_eq!(page_of(&shell, cx), PageId::Containers, "the page stays");
    press(cx, &host_keys(1));
    assert!(
        words("shell.switcher").starts_with(if mac() { "This Mac" } else { "This computer" }),
        "1 is This computer"
    );
    // A number past the list does nothing.
    let at = target_of(&shell, cx);
    press(cx, &host_keys(9));
    assert_eq!(target_of(&shell, cx), at);
}

/// CASE-SHELL-114: the chords as the platforms send them: a US layout sends the shifted symbol, an AZERTY layout the digit with Shift.
#[gpui::test]
fn case_shell_114_the_chords_match_both_layouts_and_clash_with_no_page_chord() {
    for platform in [Platform::Linux, Platform::Mac] {
        let all = all_chords(platform);
        for n in 1..=9u8 {
            let chord = host_chord(n, platform);
            let count = all.iter().filter(|(c, _)| *c == chord).count();
            assert_eq!(count, 1, "{} is bound once", chord.display(platform));
        }
        assert!(all
            .iter()
            .any(|(c, cmd)| *c == switcher_chord() && *cmd == Command::OpenSwitcher));
    }
    let linux = |s: &'static str| command_for(&Keystroke::parse(s).unwrap(), Platform::Linux);
    // AZERTY: the digit with Shift; US: the digit's own key reports the digit with Shift (gpui keeps the key and the modifier).
    assert_eq!(linux("ctrl-shift-2"), Some(Command::Host(2)));
    assert_eq!(
        linux("ctrl-shift-@"),
        Some(Command::Host(2)),
        "a shifted US symbol is its key plus Shift"
    );
    assert_eq!(linux("ctrl-shift-o"), Some(Command::OpenSwitcher));
    // What X11 and Wayland really send on a US layout: the symbol with Ctrl, the Shift dropped (gpui's `keystroke_from_xkb`), for each of 1 to 9.
    for (n, symbol) in "!@#$%^&*(".chars().enumerate() {
        let keystroke = Keystroke {
            modifiers: gpui::Modifiers::control(),
            key: symbol.to_string(),
            key_char: Some(symbol.to_string()),
        };
        assert_eq!(
            command_for(&keystroke, Platform::Linux),
            Some(Command::Host(n as u8 + 1)),
            "Ctrl+Shift+{} sent as Ctrl and {symbol}",
            n + 1
        );
    }
    // UK, German, Spanish and Nordic keyboards type other symbols on Shift+2 and Shift+3.
    for (symbol, n) in [("\"", 2u8), ("£", 3), ("§", 3)] {
        let keystroke = Keystroke {
            modifiers: gpui::Modifiers::control(),
            key: symbol.to_string(),
            key_char: Some(symbol.to_string()),
        };
        assert_eq!(
            command_for(&keystroke, Platform::Linux),
            Some(Command::Host(n))
        );
        assert_eq!(command_for(&keystroke, Platform::Mac), None);
    }
    // Ctrl+<digit> is still the page.
    assert!(!matches!(linux("ctrl-2"), Some(Command::Host(_))));
    let mac_cmd = |s: &'static str| command_for(&Keystroke::parse(s).unwrap(), Platform::Mac);
    assert_eq!(mac_cmd("ctrl-cmd-3"), Some(Command::Host(3)));
    assert_eq!(mac_cmd("cmd-shift-o"), Some(Command::OpenSwitcher));
    assert!(
        !matches!(mac_cmd("cmd-shift-3"), Some(Command::Host(_))),
        "⌘⇧3 is the Mac's screenshot"
    );
}

/// CASE-SHELL-115 (shell-S77): an address typed in the filter is offered as a new host; Return opens Connections on its Add sheet
/// with the address ready.
#[gpui::test]
fn case_shell_115_view_an_address_in_the_filter_opens_the_add_sheet(app: &mut TestAppContext) {
    let (shell, cx) = open(app, PageId::Containers, "remote");
    press(cx, open_keys());
    type_text(cx, "deploy@203.0.113.7");
    assert!(
        find("shell.switcher.add").is_some(),
        "the address is offered as a host"
    );
    assert!(find("shell.switcher.prod-1").is_none());
    press(cx, "enter");
    assert_eq!(page_of(&shell, cx), PageId::Connections);
    shell.read_with(cx, |s, _| {
        assert!(
            s.root().shell.open_add.is_some(),
            "the Add sheet is asked for"
        );
        assert_eq!(
            s.root().shell.add_address.as_deref(),
            Some("deploy@203.0.113.7")
        );
    });
    // A word that is no address and matches nothing says so and offers nothing.
    let (_shell, cx) = open(app, PageId::Containers, "remote");
    press(cx, open_keys());
    type_text(cx, "no such thing");
    assert!(find("shell.switcher.note").is_some_and(|n| n.text == "No connection matches"));
    assert!(find("shell.switcher.add").is_none());
}

/// CASE-SHELL-116 (shell-S71, S79): a host that does not answer opens every page with its notice (three buttons), and the page and the
/// connection stay; Switch Host… opens the popover.
#[gpui::test]
fn case_shell_116_view_an_unreachable_host_gives_the_page_its_notice(app: &mut TestAppContext) {
    let (shell, cx) = open(app, PageId::Containers, "remote");
    click(cx, "shell.switcher");
    click(cx, "shell.switcher.staging-2");
    assert_eq!(page_of(&shell, cx), PageId::Containers, "the page stays");
    assert!(words("shell.switcher").starts_with("staging-2"));
    let title = find("containers.notice.unreachable").expect("the notice");
    assert_eq!(title.text, "staging-2 is unreachable");
    for id in [
        "containers.notice.unreachable.test-again",
        "containers.notice.unreachable.switch",
        "containers.notice.unreachable.edit",
    ] {
        assert!(find(id).is_some(), "{id}");
    }
    // The other engine pages say the same.
    press(
        cx,
        &if mac() {
            "cmd-3".to_string()
        } else {
            "ctrl-3".to_string()
        },
    );
    assert!(find("images.notice.unreachable").is_some(), "Images too");
    click(cx, "images.notice.unreachable.switch");
    assert!(
        find("shell.switcher-menu").is_some(),
        "Switch Host… opens the popover"
    );
    // Choosing This computer clears the notice and leaves the page.
    click(cx, "shell.switcher.computer");
    assert!(find("images.notice.unreachable").is_none());
    assert_eq!(page_of(&shell, cx), PageId::Images);
}

/// CASE-SHELL-117 (shell-S82): every row of the sidebar is clickable whatever the connection: a click shows the page, never a refusal.
#[gpui::test]
fn case_shell_117_view_every_row_opens_its_page_on_a_host_and_a_cluster(app: &mut TestAppContext) {
    let (shell, cx) = open(app, PageId::Containers, "remote");
    for connection in ["shell.switcher.prod-1", "shell.switcher.gke-prod"] {
        click(cx, "shell.switcher");
        click(cx, connection);
        // The sidebar has no Connections row (the switcher's Manage Connections… and ⌘0 open that page).
        for page in desk_state::shell::ShellPage::NUMBERED
            .into_iter()
            .filter(|p| *p != desk_state::shell::ShellPage::Connections)
        {
            click(cx, &format!("sidebar.{}", page.id()));
            assert_eq!(
                shell.read_with(cx, |s, _| s.page().id()),
                page.id(),
                "{connection}: {} opens",
                page.id()
            );
            assert!(
                find("shell.toast").is_none_or(|t| !t.text.contains("not available")),
                "no refusal"
            );
        }
    }
}
