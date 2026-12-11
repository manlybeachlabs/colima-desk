// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The fleet cases of the Connections page (docs/test-cases-connections-fleet.md): the ids of every fleet state, and a run by clicks.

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
    // The fake world answers from threads of its own.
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

fn text_of(cx: &mut VisualTestContext, id: &str) -> String {
    ids(cx)
        .iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is not drawn"))
        .text
        .clone()
}

#[gpui::test]
fn connections_s42_fleet_ids_are_drawn(cx: &mut TestAppContext) {
    for state in desk_ui::connections::STATES
        .iter()
        .filter(|s| s.starts_with("fleet-"))
    {
        let (_shell, vcx) = open(cx, "remote", Some(state));
        let want: &[&str] = match *state {
            "fleet-select" => &[
                "connections.selection.count",
                "connections.check.prod-1",
                "connections.selection.run",
            ],
            "fleet-run-prune" | "fleet-run-pull" | "fleet-run-restart" => {
                &["connections.run.run", "connections.run.kind.prune"]
            }
            "fleet-prod-ask" => &["connections.run.confirm"],
            "fleet-banner-down" => &["connections.watch.staging-2"],
            "fleet-banner-back" => &["connections.watch.prod-1"],
            // A run is a row above the table (job 1 of the window); Details opens the per-target sheet.
            "fleet-progress" => &["connections.job.1", "connections.job.1.cancel"],
            "fleet-failed" => &[
                "connections.job.1",
                "connections.job.1.details",
                "connections.job.1.retry",
                "connections.job.1.dismiss",
            ],
            "fleet-done" | "fleet-cancelled" => &[
                "connections.job.1",
                "connections.job.1.details",
                "connections.job.1.dismiss",
            ],
            _ => &["connections.run.summary", "connections.run.row.prod-1.done"],
        };
        if matches!(
            *state,
            "fleet-progress" | "fleet-failed" | "fleet-done" | "fleet-cancelled"
        ) {
            assert!(
                !has(vcx, "connections.run.summary"),
                "state {state}: the run does not block the page with a sheet"
            );
        }
        let table = ids(vcx);
        for id in want {
            assert!(
                table.iter().any(|e| e.id == *id),
                "state {state}: {id} is not drawn"
            );
        }
    }
}

#[gpui::test]
fn connections_s33_select_with_the_toolbar_and_the_checkbox(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "remote", None);
    assert!(
        !has(vcx, "connections.check.prod-1"),
        "no checkbox column until selecting"
    );
    click(vcx, "connections-select");
    assert!(has(vcx, "connections.check.prod-1"));
    assert_eq!(text_of(vcx, "connections.selection.count"), "0 selected");
    click(vcx, "connections.check.prod-1");
    click(vcx, "connections.check.build-box");
    assert_eq!(text_of(vcx, "connections.selection.count"), "2 selected");
    assert!(
        has(vcx, "connections-run"),
        "the toolbar offers Run on 2 connections"
    );
    click(vcx, "connections.check.build-box");
    assert_eq!(text_of(vcx, "connections.selection.count"), "1 selected");
    click(vcx, "connections.selection.all");
    assert_eq!(text_of(vcx, "connections.selection.count"), "7 selected");
    click(vcx, "connections.selection.done");
    assert!(
        gone(vcx, "connections.check.prod-1"),
        "Done takes the column away"
    );
}

#[gpui::test]
fn connections_s35_run_prune_closes_the_sheet_at_once_and_the_row_says_the_summary(
    cx: &mut TestAppContext,
) {
    let (shell, vcx) = open(cx, "remote", None);
    click(vcx, "connections-select");
    for n in ["build-box", "lab-tls", "staging-2"] {
        click(vcx, &format!("connections.check.{n}"));
    }
    click(vcx, "connections.selection.run");
    assert!(has(vcx, "connections.run.run"), "the Run sheet opens");
    click(vcx, "connections.run.run");
    // At once: no sheet, and the run is a row above the table.
    assert!(gone(vcx, "connections.run.run"));
    assert!(!has(vcx, "connections.run.summary"));
    // The run ends by itself on the fake world; the row says the summary and offers Details.
    for _ in 0..100 {
        if has(vcx, "connections.job.1.details") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(
        text_of(vcx, "connections.job.1"),
        "Prune images on 3 connections — 2 done, 1 failed: staging-2: Connection timed out after 10 s"
    );
    assert!(has(vcx, "connections.job.1.retry"));
    // Another page meanwhile, then back: the row is still there (the run belongs to the window, not to the page).
    shell.update_in(vcx, |s, window, cx| {
        s.show(desk_ui::PageId::Images, window, cx)
    });
    settle(vcx);
    assert!(has(vcx, "page.images"));
    shell.update_in(vcx, |s, window, cx| {
        s.show(desk_ui::PageId::Connections, window, cx)
    });
    settle(vcx);
    assert!(has(vcx, "page.connections"));
    assert!(has(vcx, "connections.job.1.details"), "the row is back");
    // Details opens the per-target sheet; Done closes it.
    click(vcx, "connections.job.1.details");
    assert_eq!(
        text_of(vcx, "connections.run.summary"),
        "2 done, 1 failed: staging-2: Connection timed out after 10 s"
    );
    click(vcx, "connections.run.done");
    assert!(gone(vcx, "connections.run.done"));
    // Dismiss takes the row away.
    click(vcx, "connections.job.1.dismiss");
    assert!(gone(vcx, "connections.job.1"));
}

#[gpui::test]
fn connections_s38_a_prod_host_asks_before_the_run(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "remote", None);
    click(vcx, "connections-select");
    click(vcx, "connections.check.prod-1");
    click(vcx, "connections.check.build-box");
    click(vcx, "connections.selection.run");
    click(vcx, "connections.run.run");
    assert!(
        has(vcx, "connections.run.confirm"),
        "prod-1 is tagged prod: a second question"
    );
    assert!(!has(vcx, "connections.jobs"), "nothing runs yet");
    click(vcx, "connections.run.confirm-cancel");
    assert!(gone(vcx, "connections.run.confirm"));
    assert!(!has(vcx, "connections.jobs"));
}

fn click_with(cx: &mut VisualTestContext, id: &str, modifiers: Modifiers) {
    std::thread::sleep(std::time::Duration::from_millis(100));
    let table = ids(cx);
    let e = table
        .iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is not drawn"));
    cx.simulate_click(
        gpui::point(px(e.x + e.w / 2.0), px(e.y + e.h / 2.0)),
        modifiers,
    );
    settle(cx);
}

#[gpui::test]
fn connections_s33_shift_and_ctrl_click_tick_rows_of_the_list(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "remote", None);
    assert!(!has(vcx, "connections.selection.count"));
    click(vcx, "connections-row-prod-1");
    assert!(
        !has(vcx, "connections.selection.count"),
        "one row is the page's own selection"
    );
    // Shift from prod-1 to lab-tls: the four rows between, in the order of the list (prod, prod, ci, lab).
    click_with(
        vcx,
        "connections-row-lab-tls",
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    assert_eq!(text_of(vcx, "connections.selection.count"), "4 selected");
    assert!(
        has(vcx, "connections.check.gke-prod"),
        "the checkbox column shows by itself"
    );
    // Ctrl adds one more.
    click_with(
        vcx,
        "connections-row-staging-2",
        Modifiers {
            control: true,
            ..Default::default()
        },
    );
    assert_eq!(text_of(vcx, "connections.selection.count"), "5 selected");
    assert!(
        has(vcx, "connections-run"),
        "the toolbar offers Run on 5 connections"
    );
}
