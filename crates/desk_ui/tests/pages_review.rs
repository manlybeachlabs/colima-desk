// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Cases of the review fixes on the Images, Networks, Pods, Machines and Commands pages (`docs/test-cases-review-fixes.md`).

use castle_kit::test_id;
use castle_kit::Theme;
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
    let mut quiet = 0;
    for _ in 0..400 {
        cx.run_until_parked();
        cx.simulate_resize(size(px(1280.0), px(800.0)));
        if desk_ui::runtime::pending() == 0 {
            quiet += 1;
            if quiet >= 3 {
                break;
            }
        } else {
            quiet = 0;
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    let window = cx.update(|w, _| w.window_handle().window_id().as_u64());
    test_id::clear_window(window);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
}

fn ids(cx: &mut VisualTestContext) -> Vec<test_id::Entry> {
    settle(cx);
    let window = cx.update(|w, _| w.window_handle().window_id().as_u64());
    test_id::snapshot_window(window)
}

fn entry<'a>(table: &'a [test_id::Entry], id: &str) -> &'a test_id::Entry {
    table
        .iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is not drawn"))
}

/// Pods · the status of a crash-looping pod is written whole, not "Crash…kOff" (review M6).
#[gpui::test]
fn pods_s91_the_status_word_is_not_cut(cx: &mut TestAppContext) {
    let (_s, vcx) = open(cx, PageId::Pods, "k8s-on", None);
    let table = ids(vcx);
    let words: Vec<&test_id::Entry> = table
        .iter()
        .filter(|e| e.id.starts_with("pods.status-word."))
        .collect();
    assert!(!words.is_empty(), "no pod status is drawn");
    let crash = words
        .iter()
        .find(|e| e.text.starts_with("Crash"))
        .expect("the world has a crash-looping pod");
    assert_eq!(crash.text, "CrashLoopBackOff");
}

/// Images · a delete button on an image a container uses is grey and says so (review L4).
#[gpui::test]
fn images_s92_delete_is_grey_on_an_image_in_use(cx: &mut TestAppContext) {
    let (_s, vcx) = open(cx, PageId::Images, "busy-20", None);
    let table = ids(vcx);
    let deletes: Vec<&test_id::Entry> = table
        .iter()
        .filter(|e| e.id.starts_with("images-row-") && e.id.ends_with("-delete"))
        .collect();
    assert!(!deletes.is_empty(), "no delete button is drawn");
    assert!(
        deletes.iter().all(|e| !e.enabled),
        "an in-use image can be deleted"
    );
}

/// Networks · the delete button of a built-in network (bridge, host, none) is drawn grey; a user network's is live (review L4).
#[gpui::test]
fn networks_s91_delete_is_grey_on_a_built_in_network(cx: &mut TestAppContext) {
    let (_s, vcx) = open(cx, PageId::Networks, "busy-20", None);
    let table = ids(vcx);
    let deletes: Vec<&test_id::Entry> = table
        .iter()
        .filter(|e| e.id.starts_with("networks-row-") && e.id.ends_with("-delete"))
        .collect();
    assert_eq!(
        deletes.iter().filter(|e| !e.enabled).count(),
        3,
        "bridge, host and none"
    );
    assert!(
        deletes.iter().any(|e| e.enabled),
        "a user network can be deleted"
    );
}

/// Commands · the DOCKER_HOST line is in a chip like the other commands (review L6).
#[gpui::test]
fn commands_s91_the_docker_host_line_is_in_a_chip(cx: &mut TestAppContext) {
    let (_s, vcx) = open(cx, PageId::Commands, "busy-20", None);
    let table = ids(vcx);
    let chip = entry(&table, "commands.socket-chip");
    let value = entry(&table, "commands.socket-value");
    assert!(value.text.starts_with("DOCKER_HOST=unix:///"));
    assert!(chip.x <= value.x && chip.x + chip.w >= value.x + value.w - 0.5);
}

/// Machines · `--state error` on a world that lists machines draws the error page (review, "States not reached" 2).
#[gpui::test]
fn machines_s91_state_error_draws_the_error_page(cx: &mut TestAppContext) {
    let (_s, vcx) = open(cx, PageId::Machines, "busy-20", Some("error"));
    let table = ids(vcx);
    assert!(table.iter().any(|e| e.id == "machines-error"));
    assert!(table.iter().any(|e| e.id == "machines-retry"));
}
