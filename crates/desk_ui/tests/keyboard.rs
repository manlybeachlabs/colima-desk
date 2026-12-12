// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Keyboard use of the window (shell-S60, review finding H7): Tab walks the sidebar rows, the toolbar buttons and the page's controls and
//! draws the focus ring; Enter and Space press the focused row; Up, Down and Return work in a list. Each test opens the shell in a window
//! of the test platform, starts the app's own keyboard setup (`desk_ui::init`), and reads `focused` from the ids table.

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, Entity, TestAppContext, VisualTestContext};

fn open<'a>(
    cx: &'a mut TestAppContext,
    page: PageId,
    world: &str,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| {
        // The same start the app makes: the kit's keyboard setup is part of it.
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
    for _ in 0..4 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(10));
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

/// The ids that report `focused` after the last frame.
fn focused() -> Vec<String> {
    table()
        .into_iter()
        .filter(|e| e.focused)
        .map(|e| e.id)
        .collect()
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

/// Presses Tab until `id` has the keyboard (at most `limit` times); the ids it passed.
fn tab_to(cx: &mut VisualTestContext, id: &str, limit: usize) -> Vec<String> {
    let mut seen = Vec::new();
    for _ in 0..limit {
        press(cx, "tab");
        let now = focused();
        seen.extend(now.clone());
        if now.iter().any(|f| f == id) {
            return seen;
        }
    }
    panic!("Tab never reached {id}; it passed {seen:?}");
}

/// CASE-SHELL-73: Tab walks the sidebar rows, one at a time, from the top.
#[gpui::test]
fn case_shell_73_tab_walks_the_sidebar_rows_and_shows_the_ring(cx: &mut TestAppContext) {
    let (_shell, cx) = open(cx, PageId::Images, "busy-20");
    assert!(focused().is_empty() || !focused().iter().any(|f| f.starts_with("sidebar.")));
    let seen = tab_to(cx, "sidebar.networks", 40);
    for id in ["sidebar.containers", "sidebar.volumes", "sidebar.images"] {
        assert!(seen.iter().any(|s| s == id), "Tab passed {id}: {seen:?}");
    }
    // One stop at a time: the ids table never says two things are focused.
    assert_eq!(focused().len(), 1, "one focused element: {:?}", focused());
    // The ring is drawn after Tab (never after a click).
    let rows = table();
    assert!(
        cx.update(|_, cx| castle_kit::keyboard_navigation::is_navigating(cx)),
        "Tab turns keyboard navigation on"
    );
    assert!(rows.iter().any(|e| e.id == "sidebar.networks" && e.focused));
}

/// CASE-SHELL-74: Enter and Space on a focused sidebar row show its page.
#[gpui::test]
fn case_shell_74_enter_and_space_press_the_focused_row(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx, PageId::Images, "busy-20");
    tab_to(cx, "sidebar.volumes", 40);
    press(cx, "enter");
    assert_eq!(shell.read_with(cx, |s, _| s.page()), PageId::Volumes);
    tab_to(cx, "sidebar.networks", 40);
    press(cx, "space");
    assert_eq!(shell.read_with(cx, |s, _| s.page()), PageId::Networks);
}

/// CASE-SHELL-73: the toolbar's buttons are Tab stops too.
#[gpui::test]
fn case_shell_73_the_toolbar_buttons_are_tab_stops(cx: &mut TestAppContext) {
    let (_shell, cx) = open(cx, PageId::Images, "busy-20");
    let seen = tab_to(cx, "toolbar.open-window", 60);
    assert!(
        seen.iter().any(|s| s == "shell.switcher"),
        "the connection switcher is a stop: {seen:?}"
    );
    assert!(
        seen.iter().any(|s| s == "shell.toggle"),
        "the sidebar toggle is a stop: {seen:?}"
    );
}

/// What the detail pane of the chosen image shows: the containers that use it (their ids differ from image to image).
fn detail_signature() -> Option<Vec<String>> {
    let t = table();
    t.iter().find(|e| e.id == "images-details")?;
    Some(
        t.into_iter()
            .map(|e| e.id)
            .filter(|id| id.starts_with("images-user-"))
            .collect(),
    )
}

/// CASE-SHELL-75: in a list Down and Up move the selection (a list is one Tab stop).
#[gpui::test]
fn case_shell_75_down_and_up_move_the_selection_in_the_images_list(cx: &mut TestAppContext) {
    let (_shell, cx) = open(cx, PageId::Images, "busy-20");
    tab_to(cx, "images-table", 80);
    assert_eq!(detail_signature(), None, "nothing chosen yet");
    press(cx, "down");
    let first = detail_signature().expect("Down chooses the first image");
    press(cx, "down");
    let second = detail_signature().expect("a second image");
    assert_ne!(first, second, "Down moves on");
    press(cx, "up");
    assert_eq!(detail_signature(), Some(first), "Up goes back");
}

/// CASE-SHELL-74: Enter and Space on the connection switcher open its popover once (not open and shut again), Esc closes it.
#[gpui::test]
fn case_shell_74_enter_and_space_open_the_switcher_once(cx: &mut TestAppContext) {
    let (_shell, cx) = open(cx, PageId::Images, "busy-20");
    tab_to(cx, "shell.switcher", 40);
    press(cx, "enter");
    assert!(
        table().iter().any(|e| e.id == "shell.switcher-menu"),
        "Enter opens the popover"
    );
    press(cx, "escape");
    assert!(
        !table().iter().any(|e| e.id == "shell.switcher-menu"),
        "Esc closes it"
    );
    press(cx, "space");
    assert!(
        table().iter().any(|e| e.id == "shell.switcher-menu"),
        "Space opens it"
    );
}

/// CASE-SHELL-76 (review finding H1 and H7): no key crashes any page. Each page opens on the busy world, takes Tab through every stop it
/// has and then the keys of a list and of a form, and still shows its own page and its toolbar.
fn survives_the_keys(cx: &mut TestAppContext, page: PageId) {
    // First run leaves by itself when an engine runs (owner round 4), so it is swept on the world where nothing runs.
    let world = if page == PageId::FirstRun {
        "engines-stopped"
    } else {
        "busy-20"
    };
    let (shell, cx) = open(cx, page, world);
    // The first keys, before any Tab: the page that opened with the keyboard (Containers did crash here, review finding H1).
    for key in ["down", "a", "up", "enter"] {
        press(cx, key);
    }
    // Past the sidebar and the toolbar, into the page (a page with no stop of its own leaves the keyboard on the last toolbar button).
    for _ in 0..40 {
        press(cx, "tab");
        let now = focused();
        let chrome = |id: &String| {
            id.starts_with("sidebar.") || id.starts_with("shell.") || id.starts_with("toolbar")
        };
        if now.iter().any(|id| !chrome(id)) {
            break;
        }
    }
    for key in [
        "down",
        "down",
        "up",
        "home",
        "end",
        "left",
        "right",
        "enter",
        "space",
        "escape",
        "shift-tab",
        "pagedown",
        "pageup",
        "a",
        "backspace",
    ] {
        press(cx, key);
    }
    // Return on a connection's row opens that connection (shell-S60), so the Connections page may have moved on; Return on a button of
    // first run (Start default, Skip for Now) leaves it, which is what the button does; any other page stays.
    if page != PageId::Connections && page != PageId::FirstRun {
        assert_eq!(shell.read_with(cx, |s, _| s.page()), page, "the page stays");
    }
    assert!(
        table().iter().any(|e| e.id == "toolbar"),
        "the toolbar is still drawn"
    );
}

macro_rules! key_sweep {
    ($($name:ident: $page:ident,)*) => {$(
        #[gpui::test]
        fn $name(cx: &mut TestAppContext) {
            survives_the_keys(cx, PageId::$page);
        }
    )*};
}

key_sweep! {
    case_shell_76_images_survives_the_keys: Images,
    case_shell_76_volumes_survives_the_keys: Volumes,
    case_shell_76_networks_survives_the_keys: Networks,
    case_shell_76_pods_survives_the_keys: Pods,
    case_shell_76_services_survives_the_keys: Services,
    case_shell_76_machines_survives_the_keys: Machines,
    case_shell_76_connections_survives_the_keys: Connections,
    case_shell_76_monitor_survives_the_keys: Monitor,
    case_shell_76_commands_survives_the_keys: Commands,
    case_shell_76_settings_survives_the_keys: Settings,
    case_shell_76_about_survives_the_keys: About,
    case_shell_76_first_run_survives_the_keys: FirstRun,
}

/// Containers used to panic on any key (finding H1: `on_key` made the search editor outside a render); the page now keeps the editor.
#[gpui::test]
fn case_shell_76_containers_survives_the_keys(cx: &mut TestAppContext) {
    survives_the_keys(cx, PageId::Containers);
}

/// CASE-SHELL-61 (review finding M8): the spec and the code give the same page to every digit. The spec's S61 names the pages after
/// Ctrl+1 to Ctrl+9 in order and the page of Ctrl+0; the chords of the window must say the same.
#[test]
fn case_shell_61_the_spec_and_the_code_give_every_digit_the_same_page() {
    use desk_ui::shell::{command_for, Command};
    let spec = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/spec-shell.md"
    ))
    .unwrap();
    let at = spec
        .find("Scenario: shell-S61")
        .expect("S61 is in the spec");
    let block = &spec[at..spec[at..]
        .find("Scenario: shell-S66")
        .map(|n| at + n)
        .unwrap()];
    // "Then Containers, Volumes, ... and Commands show in that order" and "And Ctrl+0 shows Connections".
    let order = block
        .lines()
        .find(|l| l.trim_start().starts_with("Then ") && l.contains("show in that order"))
        .expect("the order line");
    let names: Vec<String> = order
        .trim_start()
        .trim_start_matches("Then ")
        .split(" show in that order")
        .next()
        .unwrap()
        .replace(" and ", ", ")
        .split(", ")
        .map(|n| n.trim().to_string())
        .collect();
    let zero = block
        .split("Ctrl+0 shows ")
        .nth(1)
        .and_then(|t| t.split([' ', '(']).next())
        .expect("the Ctrl+0 line");
    let platform = castle_kit::key_chord::Platform::Linux;
    let title_of_digit = |d: char| {
        let text: &'static str = match d {
            '0' => "ctrl-0",
            '1' => "ctrl-1",
            '2' => "ctrl-2",
            '3' => "ctrl-3",
            '4' => "ctrl-4",
            '5' => "ctrl-5",
            '6' => "ctrl-6",
            '7' => "ctrl-7",
            '8' => "ctrl-8",
            _ => "ctrl-9",
        };
        let k = gpui::Keystroke::parse(text).unwrap();
        match command_for(&k, platform) {
            Some(Command::Page(p)) => desk_ui::PageId::from_id(p.id())
                .unwrap()
                .title()
                .to_string(),
            other => panic!("Ctrl+{d} is {other:?}, not a page"),
        }
    };
    assert_eq!(names.len(), 9, "the spec names nine pages: {names:?}");
    for (i, name) in names.iter().enumerate() {
        let digit = char::from_digit(i as u32 + 1, 10).unwrap();
        assert_eq!(&title_of_digit(digit), name, "Ctrl+{digit}");
    }
    assert_eq!(title_of_digit('0'), zero, "Ctrl+0");
}

/// CASE-SHELL-75: the Containers list is a Tab stop (it was reached only by a click before).
#[gpui::test]
fn case_shell_75_the_containers_list_is_a_tab_stop(cx: &mut TestAppContext) {
    let (_shell, cx) = open(cx, PageId::Containers, "busy-20");
    tab_to(cx, "page.containers", 40);
}

/// CASE-SHELL-75: the Activity Monitor list is a Tab stop.
#[gpui::test]
fn case_shell_75_the_monitor_list_is_a_tab_stop(cx: &mut TestAppContext) {
    let (_shell, cx) = open(cx, PageId::Monitor, "busy-20");
    tab_to(cx, "page.monitor", 40);
}
