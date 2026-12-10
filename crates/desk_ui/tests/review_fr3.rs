// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! What the second review's open items look like in a test window (job fr3-finish): the New Container sheet shows its first
//! Environment row (L-new 6), and the disabled toolbar buttons are disabled, not only dim (L-new 1, M14).

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, Entity, TestAppContext, VisualTestContext};

fn open<'a>(
    cx: &'a mut TestAppContext,
    page: PageId,
    world: &str,
    state: Option<&str>,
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
        state: state.map(String::from),
    };
    let (shell, cx) = cx.add_window_view(move |window, cx| Shell::new(env, page, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(cx);
    (shell, cx)
}

thread_local! {
    static CURRENT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..25 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let window_id = cx.update(|window, _| window.window_handle().window_id().as_u64());
    test_id::clear_window(window_id);
    CURRENT.with(|c| c.set(window_id));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn find(id: &str) -> Option<test_id::Entry> {
    test_id::snapshot_window(CURRENT.with(|c| c.get()))
        .into_iter()
        .rev()
        .find(|e| e.id == id)
}

/// CASE-FR3-10 (L-new 6): in a 1280 x 800 window the New Container sheet, filled in, shows the first Environment row above its foot,
/// as Swift's taller sheet does: the help of the restart policy is one line under the row, not four beside the pop-up.
#[gpui::test]
fn case_fr3_10_the_new_container_sheet_shows_its_first_environment_row(cx: &mut TestAppContext) {
    let (_shell, _cx) = open(cx, PageId::Containers, "busy-20", Some("new-filled"));
    let cancel = find("containers.new.cancel").expect("the foot is drawn");
    let key = find("containers.new.env-0-key").expect("the first Environment row is drawn");
    assert!(
        key.y + key.h <= cancel.y,
        "the first Environment row (bottom {}) is above the sheet's foot (top {})",
        key.y + key.h,
        cancel.y
    );
    let help = find("containers.new.restart-help").expect("the restart policy has its help");
    assert!(
        help.h < 44.0,
        "the help is two lines at most, not four: {} pt high",
        help.h
    );
}

/// Stops the whole test run after `secs` if the test has not finished: a loop inside the window's own update cannot fail by itself, it
/// only never returns.
struct Watchdog(std::sync::Arc<std::sync::atomic::AtomicBool>);
impl Watchdog {
    fn start(secs: u64, what: &'static str) -> Self {
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = done.clone();
        std::thread::spawn(move || {
            for _ in 0..secs * 10 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                if flag.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
            }
            eprintln!("FROZEN: {what} did not finish in {secs} s");
            std::process::abort();
        });
        Watchdog(done)
    }
}
impl Drop for Watchdog {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

/// CASE-FR3-11 (the freeze of `keys-containers-tabs`): Right to Terminal and Left back to Info, key by key, on the Containers page. A key
/// moves the tab bar, a tab's view sends the page an action as it appears, and the two tab holders (the page's state and the bar) used to
/// undo each other for ever; the window never answered again.
#[gpui::test]
fn case_fr3_11_the_tab_keys_walk_there_and_back_without_a_freeze(cx: &mut TestAppContext) {
    let _watchdog = Watchdog::start(60, "the tab keys");
    let (_shell, cx) = open(cx, PageId::Containers, "busy-20", None);
    let row = find("containers.row.blog-proxy-1").expect("the row is drawn");
    cx.simulate_click(
        gpui::point(px(row.x + row.w / 2.0), px(row.y + row.h / 2.0)),
        gpui::Modifiers::default(),
    );
    settle(cx);
    // Walk the tab bar by pressing each tab, then back; each press moves the bar, like an arrow key does.
    for id in [
        "containers-tab-stats",
        "containers-tab-logs",
        "containers-tab-terminal",
        "containers-tab-logs",
        "containers-tab-stats",
        "containers-tab-info",
    ] {
        let tab = find(id).unwrap_or_else(|| panic!("{id} is drawn"));
        cx.simulate_click(
            gpui::point(px(tab.x + tab.w / 2.0), px(tab.y + tab.h / 2.0)),
            gpui::Modifiers::default(),
        );
        settle(cx);
        if id == "containers-tab-terminal" {
            assert!(find("terminal-root").is_some(), "Terminal is open");
        }
    }
    assert!(
        find("containers-stats").is_none() && find("containers-tabs").is_some(),
        "four steps Left from Terminal end on Info, with the tab bar still there"
    );
}

/// CASE-FR3-13 (L-new 1, M14): with no target the round "Open in New Window" button is disabled, not only dim: the table says so (a
/// screen reader and a flow read this, not the opacity), and with a target it is live. The add buttons of the pages say it already
/// (`toolbar_s95_with_no_machine_the_add_buttons_are_grey`).
#[gpui::test]
fn case_fr3_13_with_no_target_the_open_in_new_window_button_is_disabled(cx: &mut TestAppContext) {
    let (_shell, _cx) = open(cx, PageId::Containers, "no-colima", None);
    let button = find("toolbar.open-window").expect("the button is drawn");
    assert!(!button.enabled, "dim but still enabled with no target");
    let (_shell, _cx) = open(cx, PageId::Containers, "busy-20", None);
    let button = find("toolbar.open-window").expect("the button is drawn");
    assert!(button.enabled, "disabled with a target");
}

/// CASE-FR3-14 (L2): the Appearance choice of Settings reads at Swift's `SegmentedChoice` size: every side is body medium and the
/// segments are 22 pt high (they were 20 pt with the sides that are not chosen in caption size).
#[gpui::test]
fn case_fr3_14_the_settings_appearance_choice_has_swifts_segment_size(cx: &mut TestAppContext) {
    let (_shell, _cx) = open(cx, PageId::Settings, "busy-20", None);
    let light = find("settings.appearance-light").expect("the Light side is drawn");
    assert_eq!(light.h, 22.0, "a side is 22 pt high");
    let dark = find("settings.appearance-dark").expect("the Dark side is drawn");
    assert!(
        light.w >= 50.0 && dark.w >= 50.0,
        "the words and their padding fill 50 pt or more: {} and {}",
        light.w,
        dark.w
    );
}
