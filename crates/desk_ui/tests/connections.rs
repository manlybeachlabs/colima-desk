// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Connections page cases (docs/test-cases-connections.md): the ids it draws, every named state, and the Add path by clicks.

use castle_kit::test_id;
use castle_kit::Theme;
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, Entity, Modifiers, TestAppContext, VisualTestContext};

fn open<'a>(
    cx: &'a mut TestAppContext,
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
    let (shell, cx) =
        cx.add_window_view(move |window, cx| Shell::new(env, PageId::Connections, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(cx);
    (shell, cx)
}

fn settle(cx: &mut VisualTestContext) {
    // Effects run on the background executor: wait for them like the picture tool does.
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
    // The table of ids remembers elements of earlier frames; start the last frame clean.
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

fn click(cx: &mut VisualTestContext, id: &str) {
    // A sheet springs in on real time: let it come to rest, so the button is where the table says.
    std::thread::sleep(std::time::Duration::from_millis(500));
    let table = ids(cx);
    let e = table
        .iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is not drawn"));
    cx.simulate_click(
        gpui::point(px(e.x + e.w / 2.0), px(e.y + e.h / 2.0)),
        Modifiers::default(),
    );
    settle(cx);
}

/// The id is gone within two seconds (a sheet leaves on its exit spring, which runs in real time).
fn gone(cx: &mut VisualTestContext, id: &str) -> bool {
    for _ in 0..100 {
        if !has(cx, id) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    false
}

fn has(cx: &mut VisualTestContext, id: &str) -> bool {
    ids(cx).iter().any(|e| e.id == id)
}

#[gpui::test]
fn connections_s29_ids_are_drawn(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "remote", None);
    for id in [
        "page.connections",
        "connections-add",
        "connections-refresh",
        "connections-search",
        "connections.tag.all",
        "connections-list",
        "connections.detail",
        "connections.detail.edit",
        "connections.detail.test",
        "connections.detail.remove",
        "connections-row-prod-1",
        "connections-row-gke-prod",
        "connections-row-prod-1-star",
    ] {
        assert!(has(vcx, id), "{id} is declared but not drawn");
    }
    let table = ids(vcx);
    let status = table
        .iter()
        .find(|e| e.id == "connections.detail.status")
        .unwrap();
    assert_eq!(status.text, "Reachable");
}

#[gpui::test]
fn connections_s30_every_state_draws(cx: &mut TestAppContext) {
    for state in desk_ui::connections::STATES {
        eprintln!("DBGS {state}");
        let (_shell, vcx) = open(cx, "remote", Some(state));
        let table = ids(vcx);
        assert!(
            table.iter().any(|e| e.id == "page.connections"),
            "state {state}: the page is not drawn"
        );
        let want = match *state {
            "loading" => "connections.loading",
            "error" | "empty" => "page.connections",
            "remove-confirm" => "connections.alert.remove",
            "edit" => "connections.edit.save",
            "no-match" => "connections.no-match",
            "banner" => "connections.banner",
            "unreachable" | "token-expired" => "connections.detail.error",
            s if s.starts_with("add-") => "connections.sheet.add",
            _ => "connections-row-prod-1",
        };
        assert!(
            table.iter().any(|e| e.id == want),
            "state {state}: {want} is not drawn"
        );
    }
}

#[gpui::test]
fn connections_s22_add_ssh(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "remote", None);
    assert!(!has(vcx, "connections-row-nas"));
    click(vcx, "connections-add");
    assert!(has(vcx, "connections.sheet.tab.kubernetes"));
    click(vcx, "connections.sheet.host.nas");
    click(vcx, "connections.sheet.test");
    let table = ids(vcx);
    let result = table
        .iter()
        .find(|e| e.id == "connections.sheet.test-result")
        .expect("the test result");
    assert!(result.text.contains("Docker 28.4.0"), "{}", result.text);
    click(vcx, "connections.sheet.add");
    assert!(!has(vcx, "connections.sheet.add"), "the sheet should close");
    assert!(has(vcx, "connections-row-nas"));
}

#[gpui::test]
fn connections_s12_remove_confirm_and_cancel(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "remote", None);
    click(vcx, "connections.detail.remove");
    assert!(has(vcx, "connections.alert.remove"));
    click(vcx, "connections.alert.cancel");
    assert!(has(vcx, "connections-row-prod-1"));
    click(vcx, "connections.detail.remove");
    click(vcx, "connections.alert.remove");
    assert!(gone(vcx, "connections.alert.remove"));
    assert!(gone(vcx, "connections-row-prod-1"));
}
