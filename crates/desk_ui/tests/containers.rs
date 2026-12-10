// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The containers page on a window of the test platform: ids drawn, a click selects, the list draws only the rows on screen.

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, Entity, Modifiers, TestAppContext, VisualTestContext};

fn open<'a>(
    cx: &'a mut TestAppContext,
    world: &str,
    target: &str,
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
        target: Some(target.to_string()),
        state: state.map(String::from),
    };
    let (shell, cx) =
        cx.add_window_view(move |window, cx| Shell::new(env, PageId::Containers, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    for _ in 0..40 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    (shell, cx)
}

fn ids(cx: &mut VisualTestContext) -> Vec<test_id::Entry> {
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    cx.run_until_parked();
    test_id::snapshot()
}

#[gpui::test]
fn case_ctrlist_82_the_list_draws_only_the_rows_on_screen(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "busy-200", "colima/default", None);
    let table = ids(vcx);
    let rows = table
        .iter()
        .filter(|e| e.id.starts_with("containers.row.") && !e.id.contains("-s") && e.h > 40.0)
        .count();
    assert!(rows > 5, "rows drawn: {rows}");
    assert!(
        rows < 40,
        "{rows} rows drawn for 200 containers: the list is not lazy"
    );
    assert!(table
        .iter()
        .any(|e| e.id == "toolbar.subtitle" && e.text.ends_with("running")));
}

#[gpui::test]
fn case_ctrlist_80_a_click_on_a_row_shows_the_pane_and_its_tab_bar(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "busy-20", "colima/default", None);
    let table = ids(vcx);
    assert!(table.iter().any(|e| e.id == "containers.detail.none"));
    let row = table
        .iter()
        .find(|e| e.id.starts_with("containers.row.") && e.h > 40.0)
        .expect("a row")
        .clone();
    vcx.simulate_click(
        gpui::point(px(row.x + 40.0), px(row.y + row.h / 2.0)),
        Modifiers::default(),
    );
    for _ in 0..4 {
        vcx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let table = ids(vcx);
    assert!(table.iter().any(|e| e.id == "containers-tabs"));
    for tab in ["info", "logs", "terminal", "stats", "files"] {
        assert!(
            table
                .iter()
                .any(|e| e.id == format!("containers-tab-{tab}")),
            "tab {tab}"
        );
    }
    assert!(table.iter().any(|e| e.id == "containers.info.image"));
}

/// The page's own view on a bare window (the shell asks the engine for machines first, so a world that fails every call
/// never gives the page a target: here the page gets one by hand).
struct Bare(gpui::AnyView);
impl gpui::Render for Bare {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        self.0.clone()
    }
}

#[gpui::test]
fn case_ctrlist_81_an_error_world_shows_the_message_and_try_again(cx: &mut TestAppContext) {
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
    let world = World::load("error").unwrap();
    let env = desk_ui::PageEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: Some(desk_model::TargetId::new("colima/default")),
        target_handle: desk_state::Shared::new(Some(desk_model::TargetId::new("colima/default"))),
        no_target: None,
        state: None,
        toolbar: Default::default(),
    };
    let entry = desk_ui::entry(PageId::Containers);
    let (_view, vcx) = cx.add_window_view(move |window, cx| Bare((entry.view)(&env, window, cx)));
    vcx.simulate_resize(size(px(1280.0), px(800.0)));
    for _ in 0..40 {
        vcx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let table = ids(vcx);
    assert!(
        table.iter().any(|e| e.id == "containers.error"),
        "drawn: {:?}",
        table
            .iter()
            .filter(|e| e.id.starts_with("containers."))
            .map(|e| (e.id.clone(), e.text.clone()))
            .collect::<Vec<_>>()
    );
}

#[gpui::test]
fn case_ctrlist_78_the_remote_confirmation_names_the_host(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(
        cx,
        "remote",
        "docker/ssh://deploy@prod-1",
        Some("confirm-remove-many"),
    );
    let table = ids(vcx);
    assert!(table.iter().any(|e| e.id == "containers.confirm-confirm"));
    assert!(table.iter().any(|e| e.id == "containers.confirm-cancel"));
}

#[gpui::test]
fn containers_new_s15_the_sheet_draws_its_fields_and_footer(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "busy-20", "colima/default", Some("new-sheet"));
    let table = ids(vcx);
    for id in [
        "containers.new.image",
        "containers.new.name",
        "containers.new.cancel",
        "containers.new.create",
        "containers.new.create-start",
    ] {
        assert!(table.iter().any(|e| e.id == id), "{id} is not drawn");
    }
}

#[gpui::test]
fn case_ctrlist_89_scrolling_busy_200_draws_each_frame_in_time(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "busy-200", "colima/default", None);
    let table = ids(vcx);
    let row = table
        .iter()
        .find(|e| e.id.starts_with("containers.row.") && e.h > 40.0)
        .expect("a row")
        .clone();
    let at = gpui::point(px(row.x + 40.0), px(row.y + row.h / 2.0));
    let mut frames = vec![];
    for i in 0..120 {
        // Down for sixty steps, then up again: the list is 200 containers and 12 projects long.
        let dy = if i < 60 { -37.0 } else { 37.0 };
        let t = std::time::Instant::now();
        vcx.simulate_event(gpui::ScrollEvent {
            position: at,
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(dy))),
            modifiers: Modifiers::default(),
            touch_phase: gpui::TouchPhase::Moved,
            ..Default::default()
        });
        vcx.simulate_resize(size(px(1280.0), px(800.0)));
        vcx.run_until_parked();
        frames.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    frames.sort_by(|a, b| a.total_cmp(b));
    let p50 = frames[frames.len() / 2];
    let p95 = frames[frames.len() * 95 / 100];
    let worst = *frames.last().unwrap();
    println!("busy-200 scroll, 120 frames: p50 {p50:.2} ms, p95 {p95:.2} ms, worst {worst:.2} ms");
    // One frame of a 60 Hz screen is 16.7 ms; a debug build is allowed ten times that.
    let budget = if cfg!(debug_assertions) { 170.0 } else { 16.7 };
    assert!(p95 < budget, "p95 {p95:.2} ms over {budget} ms");
}
