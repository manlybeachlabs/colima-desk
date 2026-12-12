// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Pod items of the Container menu (docs/test-cases-mac.md CASE-MAC-17): on while Pods shows a selected pod, off on other pages and
//! with no pod selected, and Show Pod Logs and Open Pod Terminal open the pod's tabs.

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::shell::page_menu::PageCommand;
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
    cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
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

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..40 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let window = cx.update(|w, _| w.window_handle().window_id().as_u64());
    test_id::clear_window(window);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
}

fn drawn(cx: &mut VisualTestContext, id: &str) -> bool {
    settle(cx);
    let window = cx.update(|w, _| w.window_handle().window_id().as_u64());
    test_id::snapshot_window(window).iter().any(|e| e.id == id)
}

const POD_ITEMS: [PageCommand; 3] = [
    PageCommand::ShowPodLogs,
    PageCommand::DeletePod,
    PageCommand::OpenPodTerminal,
];

fn on(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<bool> {
    POD_ITEMS
        .map(|c| shell.update(cx, |s, cx| s.page_command_enabled(c, cx)))
        .to_vec()
}

#[gpui::test]
fn case_mac_17_the_pod_items_are_on_with_a_pod_selected_and_open_its_tabs(cx: &mut TestAppContext) {
    // A pod is selected on Pods: all three are on.
    let (shell, vcx) = open(cx, PageId::Pods, "k8s-on", Some("pod-selected"));
    assert_eq!(on(&shell, vcx), [true, true, true]);
    shell.update(vcx, |s, cx| {
        s.run_page_command(PageCommand::ShowPodLogs, cx)
    });
    assert!(drawn(vcx, "pods.logs"));
    shell.update(vcx, |s, cx| {
        s.run_page_command(PageCommand::OpenPodTerminal, cx)
    });
    assert!(drawn(vcx, "pods.terminal"));
}

#[gpui::test]
fn case_mac_17_the_pod_items_are_off_with_no_pod_selected_and_on_other_pages(
    cx: &mut TestAppContext,
) {
    let (shell, vcx) = open(cx, PageId::Pods, "k8s-on", None);
    assert_eq!(on(&shell, vcx), [false, false, false]);
    let (shell, vcx) = open(cx, PageId::Containers, "busy-20", Some("selected"));
    assert_eq!(on(&shell, vcx), [false, false, false]);
}
