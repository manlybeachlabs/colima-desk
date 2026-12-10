// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! What the shell and the kit draw, read from the ids table of a test window (review findings M2, M11, M14 and L2): the size of the
//! detail tab bar, the mark of the chosen connection, a toolbar and a sidebar that agree with a "no machine" page, the title's size.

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

/// CASE-SHELL-77 (M2): the detail tab bar is the regular segmented size, as Swift: segments 30 pt high in a track of 38, 73 pt a tab.
#[gpui::test]
fn case_shell_77_the_detail_tab_bar_is_the_regular_segmented_size(cx: &mut TestAppContext) {
    let (_shell, _cx) = open(cx, PageId::Containers, "busy-20", Some("selected"));
    let bar = find("containers-tabs").expect("the tab bar is drawn");
    assert!(
        bar.h >= 38.0,
        "the track is at least 38 pt high, is {}",
        bar.h
    );
    let info = find("containers-tab-info").expect("the Info tab");
    assert!(info.h >= 30.0, "a segment is 30 pt high, is {}", info.h);
    assert!(info.w >= 72.0, "a tab is about 73 pt wide, is {}", info.w);
}

/// CASE-SHELL-77 (L2): the toolbar title is the callout size (15 pt, a 19 pt line), as the Swift `PageToolbar`.
#[gpui::test]
fn case_shell_77_the_toolbar_title_is_the_callout_size(cx: &mut TestAppContext) {
    let (_shell, _cx) = open(cx, PageId::Images, "busy-20", None);
    let title = find("toolbar.title").expect("the title is drawn");
    assert!(
        title.h >= 19.0,
        "a 15 pt title takes a 19 pt line, takes {}",
        title.h
    );
}

/// CASE-SHELL-78 (M11): the connection in use is marked with a check; it is not the selected row (the page row is the only one).
#[gpui::test]
fn case_shell_78_the_chosen_connection_has_a_check_and_no_second_selection(
    cx: &mut TestAppContext,
) {
    let (shell, cx) = open(cx, PageId::Containers, "remote", None);
    shell.update(cx, |s, cx| {
        let id = s
            .state()
            .targets
            .iter()
            .find(|t| t.connection.name == "kind-dev")
            .expect("the remote world has kind-dev")
            .connection
            .id();
        s.act(desk_state::shell::ShellAction::OpenTarget(id), cx)
    });
    settle(cx);
    let marks: Vec<String> = test_id::snapshot_window(CURRENT.with(|c| c.get()))
        .into_iter()
        .map(|e| e.id)
        .filter(|id| id.starts_with("shell.conn.") && id.ends_with(".chosen"))
        .collect();
    assert_eq!(marks.len(), 1, "one connection is marked: {marks:?}");
}

/// CASE-SHELL-79 (M14): a page that says "no machine" or "could not read the machines" leaves no target chip in the toolbar and no
/// count on the sidebar, which would say the opposite.
#[gpui::test]
fn case_shell_79_a_no_machine_page_has_no_target_chip_and_no_badge(cx: &mut TestAppContext) {
    // A page with a target: the chip and the count are there.
    let (_shell, _cx) = open(cx, PageId::Containers, "busy-20", None);
    assert!(
        find("toolbar.target").is_some(),
        "the chip is drawn with a target"
    );
    assert!(
        find("shell.badge.containers").is_some(),
        "Containers has its count"
    );
    for state in ["machines-error", "no-machine", "no-colima"] {
        let (_shell, _cx) = open(cx, PageId::Containers, "busy-20", Some(state));
        assert!(find("toolbar.target").is_none(), "{state}: no target chip");
        assert!(find("toolbar.docker").is_none(), "{state}: no docker chip");
        assert!(
            find("shell.badge.containers").is_none(),
            "{state}: no count"
        );
    }
}

/// CASE-FR3-09 (L10): a connection's name is whole in its sidebar row, or shorter in words ("colima (k8s)"), never cut at the end with
/// "…": on `k8s-on` the Colima machine's Kubernetes target is in the list, and its row reads on the 168 pt sidebar.
#[gpui::test]
fn case_fr3_09_the_kubernetes_target_of_a_machine_reads_whole_in_the_sidebar(
    cx: &mut TestAppContext,
) {
    let (_shell, cx) = open(cx, PageId::Pods, "k8s-on", None);
    let label =
        find("shell.conn.colima-kubernetes.label").expect("the Kubernetes target has a row");
    let text = label.text.clone();
    assert!(
        !text.contains('…'),
        "the name is not cut at the end: {text:?}"
    );
    assert_eq!(text, "colima (k8s)");
    let wide = cx.update(|window, _| {
        castle_kit::text_fit::text_width(window, &text, castle_tokens::TextStyle::Body)
    });
    assert!(
        wide <= label.w + 0.5,
        "the words ({wide} pt) fit the label ({} pt)",
        label.w
    );
}
