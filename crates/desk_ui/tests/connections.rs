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
        "connections.search",
        "connections.tag.all",
        "connections-list",
        "connections.detail",
        "connections.detail.edit",
        "connections.detail.test",
        "connections.detail.use",
        "connections.detail.more",
        "connections.group",
        "connections.sort",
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
        // The states of the management of many hosts are made on the world of 54 connections.
        let many = [
            "sort-status",
            "sort-used",
            "group-kind",
            "group-none",
            "chip-unreachable",
            "chip-ci",
            "search",
            "select-nas",
            "select-prod-db",
            "menu-more",
            "menu-group",
            "menu-sort",
            "copied",
            "terminal",
            "edit-hand",
            "edit-config",
            "edit-tls",
            "duplicate",
            "duplicate-same",
            "remove-many",
            "remove-many-prod",
            "select-several",
            "add-ssh-ticked",
            "add-ssh-ticked-tested",
            "add-ssh-filter",
        ]
        .contains(state);
        let (_shell, vcx) = open(
            cx,
            if many { "busy-54-linux" } else { "remote" },
            Some(state),
        );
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
            "menu-more" => "connections.detail.more-menu",
            "menu-group" => "connections.group-menu",
            "menu-sort" => "connections.sort-menu",
            "copied" | "terminal" => "connections.detail.info",
            "edit-hand" | "edit-config" | "edit-tls" | "duplicate" | "duplicate-same" => {
                "connections.edit.save"
            }
            "remove-many" | "remove-many-prod" => "connections.alert.remove",
            "add-ssh-ticked" | "add-ssh-ticked-tested" | "add-ssh-filter" => {
                "connections.sheet.add"
            }
            "sort-status" | "sort-used" | "group-kind" | "group-none" | "chip-unreachable"
            | "chip-ci" | "search" | "select-several" => "connections-list",
            "select-nas" | "select-prod-db" => "connections.detail",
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
        .find(|e| e.id == "connections.sheet.result.nas")
        .expect("the test result beside the host");
    assert!(result.text.contains("Reachable"), "{}", result.text);
    click(vcx, "connections.sheet.add");
    assert!(!has(vcx, "connections.sheet.add"), "the sheet should close");
    assert!(has(vcx, "connections-row-nas"));
}

#[gpui::test]
fn connections_s12_remove_confirm_and_cancel(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "remote", None);
    // Remove… sits in the detail's ⋯ menu.
    click(vcx, "connections.detail.more");
    click(vcx, "linux.menu.remove");
    assert!(has(vcx, "connections.alert.remove"));
    click(vcx, "connections.alert.cancel");
    assert!(has(vcx, "connections-row-prod-1"));
    click(vcx, "connections.detail.more");
    click(vcx, "linux.menu.remove");
    click(vcx, "connections.alert.remove");
    assert!(gone(vcx, "connections.alert.remove"));
    assert!(gone(vcx, "connections-row-prod-1"));
}

#[gpui::test]
fn connections_s56_many_hosts_states_draw(cx: &mut TestAppContext) {
    // 54 connections: the table draws the rows that are on screen, not all of them.
    let (_shell, vcx) = open(cx, "busy-54-linux", None);
    let table = ids(vcx);
    let rows = table
        .iter()
        .filter(|e| e.id.starts_with("connections-row-") && !e.id.ends_with("-star"))
        .count();
    assert!(rows >= 8, "the first screen has rows: {rows}");
    assert!(rows < 30, "only the rows on screen are drawn: {rows} of 54");
    for id in [
        "connections.search",
        "connections.tag.all",
        "connections.group",
        "connections.sort",
        "connections-list",
    ] {
        assert!(table.iter().any(|e| e.id == id), "{id} is not drawn");
    }
    // The chips show their counts.
    let all = table
        .iter()
        .find(|e| e.id == "connections.tag.all")
        .unwrap();
    assert!(all.text.contains("All 54"), "{}", all.text);
    // Each state of the page draws on the world of 54.
    for state in [
        "sort-status",
        "group-kind",
        "menu-more",
        "edit-config",
        "remove-many-prod",
        "add-ssh-ticked",
    ] {
        let (_shell, vcx) = open(cx, "busy-54-linux", Some(state));
        assert!(has(vcx, "page.connections"), "{state}: no page");
    }
}
