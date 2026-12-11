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
        jobs: Default::default(),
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

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..6 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Presses the element with this id (a click at its centre).
fn press(cx: &mut VisualTestContext, id: &str) {
    let table = ids(cx);
    let e = table
        .iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is not drawn"))
        .clone();
    cx.simulate_click(
        gpui::point(px(e.x + e.w / 2.0), px(e.y + e.h / 2.0)),
        Modifiers::default(),
    );
    settle(cx);
}

#[gpui::test]
fn case_ctrlist_91_keys_on_the_focused_page_do_not_crash_it(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "busy-20", "colima/default", None);
    // Every one of these used to panic inside the key handler (it made the search field's editor there).
    for key in [
        "down", "down", "up", "tab", "escape", "ctrl-f", "escape", "ctrl-a", "x",
    ] {
        vcx.simulate_keystrokes(key);
        settle(vcx);
    }
    let table = ids(vcx);
    assert!(
        table.iter().any(|e| e.id.starts_with("containers.row.")),
        "the page is gone after the keys"
    );
}

#[gpui::test]
fn case_ctrlist_92_the_empty_state_names_the_target(cx: &mut TestAppContext) {
    // An SSH host with no containers: the words use the host the toolbar chip shows, not a machine called default.
    let (_shell, vcx) = open(cx, "remote", "docker/ssh://deploy@prod-1", Some("empty"));
    let table = ids(vcx);
    let e = table
        .iter()
        .find(|e| e.id == "containers.empty")
        .unwrap_or_else(|| {
            panic!(
                "no empty state; drawn: {:?}",
                table
                    .iter()
                    .filter(|e| e.id.contains("contain"))
                    .map(|e| (&e.id, &e.text))
                    .collect::<Vec<_>>()
            )
        });
    assert_eq!(e.text, "No containers on prod-1");
}

#[gpui::test]
fn case_ctrlist_94_a_row_has_no_cpu_figure(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "busy-20", "colima/default", None);
    let table = ids(vcx);
    assert!(table.iter().any(|e| e.id.starts_with("containers.row.")));
    assert!(!table.iter().any(|e| e.id.ends_with("-cpu")));
}

#[gpui::test]
fn case_ctrlist_95_the_error_screen_and_the_no_machine_buttons(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "busy-20", "colima/default", Some("error"));
    let table = ids(vcx);
    assert!(table.iter().any(|e| e.id == "containers.error"));
    let primary = table
        .iter()
        .find(|e| e.id == "containers.screen.primary")
        .expect("Try Again");
    assert_eq!(primary.text, "Try Again");
}

#[gpui::test]
fn case_ctrlist_95_customize_stands_left_of_create_default_machine(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "busy-20", "colima/default", Some("no-machine"));
    let table = ids(vcx);
    let x = |id: &str| table.iter().find(|e| e.id == id).unwrap().x;
    assert!(x("containers.screen.secondary") < x("containers.screen.primary"));
}

#[gpui::test]
fn containers_new_s28_a_port_row_has_a_tcp_udp_choice_that_reaches_the_container(
    cx: &mut TestAppContext,
) {
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
    let world = World::load("busy-20").unwrap();
    let clients = world.clients();
    let env = ShellEnv {
        clients: clients.clone(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: Some("colima/default".to_string()),
        state: Some("new-filled".to_string()),
    };
    let (_shell, vcx) =
        cx.add_window_view(move |window, cx| Shell::new(env, PageId::Containers, window, cx));
    vcx.simulate_resize(size(px(1280.0), px(800.0)));
    for _ in 0..40 {
        vcx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let table = ids(vcx);
    for id in [
        "containers.new.port-0-proto",
        "containers.new.port-0-proto.tcp",
        "containers.new.port-0-proto.udp",
    ] {
        assert!(table.iter().any(|e| e.id == id), "{id} is not drawn");
    }
    press(vcx, "containers.new.port-0-proto.udp");
    press(vcx, "containers.new.create");
    for _ in 0..40 {
        vcx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let list = futures_lite::future::block_on(
        clients
            .containers
            .list(&desk_model::TargetId::colima("default")),
    )
    .unwrap();
    let db = list
        .iter()
        .find(|c| c.name == "db")
        .expect("the container the sheet made");
    assert!(
        db.ports
            .iter()
            .any(|p| p.container_port == 5432 && p.proto == "udp"),
        "ports: {:?}",
        db.ports
    );
}

#[gpui::test]
fn containers_new_s29_the_sheet_draws_its_rows_pop_ups_and_help_button(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "busy-20", "colima/default", Some("new-filled"));
    let table = ids(vcx);
    for id in [
        "containers.new.image",
        "containers.new.platform",
        "containers.new.name",
        "containers.new.remove-after-stop",
        "containers.new.restart",
        "containers.new.port-0-host",
        "containers.new.port-add",
        "containers.new.help",
        "containers.new.cancel",
        "containers.new.create-start",
    ] {
        assert!(table.iter().any(|e| e.id == id), "{id} is not drawn");
    }
    // The pop-ups are one control each, not a bar of segments.
    assert!(!table
        .iter()
        .any(|e| e.id.starts_with("containers.new.restart.")));
}

#[gpui::test]
fn case_ctrlist_78_the_delete_question_has_cancel_and_delete_side_by_side(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "busy-20", "colima/default", Some("delete-confirm"));
    let table = ids(vcx);
    let cancel = table
        .iter()
        .find(|e| e.id == "containers.confirm-cancel")
        .unwrap();
    let delete = table
        .iter()
        .find(|e| e.id == "containers.confirm-confirm")
        .unwrap();
    assert_eq!(delete.text, "Delete");
    assert!((cancel.y - delete.y).abs() < 4.0, "the buttons are stacked");
    assert!(cancel.x < delete.x);
}

/// Clicks the first container row and waits for its pane.
fn pick_first(cx: &mut VisualTestContext) {
    let row = ids(cx)
        .into_iter()
        .find(|e| e.id.starts_with("containers.row.") && e.h > 40.0)
        .expect("a row");
    cx.simulate_click(
        gpui::point(px(row.x + 40.0), px(row.y + row.h / 2.0)),
        Modifiers::default(),
    );
    settle(cx);
}

#[gpui::test]
fn case_ctrlist_97_the_logs_tab_streams_through_the_pages_child_and_the_files_tab_replaces_it(
    cx: &mut TestAppContext,
) {
    let (_shell, vcx) = open(cx, "busy-20", "colima/default", None);
    pick_first(vcx);
    press(vcx, "containers-tab-logs");
    settle(vcx);
    let table = ids(vcx);
    assert!(
        table.iter().any(|e| e.id == "containers.logs"),
        "the Logs tab is drawn"
    );
    // The page's child opened the stream and its lines reached the kit's view: rows are drawn.
    assert!(
        table.iter().any(|e| e.id.starts_with("logs-row-")),
        "no log line is drawn"
    );
    // Another tab: the page's child is made again for it and the Files tab is drawn (the id list keeps the ids of earlier frames, so
    // only what is drawn now can be asked for).
    press(vcx, "containers-tab-files");
    settle(vcx);
    let table = ids(vcx);
    assert!(
        table.iter().any(|e| e.id == "containers-files"),
        "the Files tab is drawn"
    );
}

#[gpui::test]
fn case_ctrlist_99_the_info_tab_is_grouped_like_the_swift_app(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, "busy-20", "colima/default", None);
    pick_first(vcx);
    let table = ids(vcx);
    let text = |id: &str| {
        table
            .iter()
            .rev()
            .find(|e| e.id == id)
            .unwrap_or_else(|| panic!("{id} is not drawn"))
            .text
            .clone()
    };
    // The Swift `ContainerInfo` rows: name, id, image, status, health in words, restarts, created as a date with its time.
    assert!(!text("containers.info.name").is_empty());
    assert!(!text("containers.info.id").is_empty());
    assert!(!text("containers.info.image").is_empty());
    let health = text("containers.info.health");
    assert!(
        health == "No health check" || health.chars().next().is_some_and(char::is_uppercase),
        "health: {health}"
    );
    assert!(text("containers.info.created").contains(" at "));
    // Names and ids can be copied; status and restarts cannot.
    assert!(table.iter().any(|e| e.id == "containers.info.name-copy"));
    assert!(!table.iter().any(|e| e.id == "containers.info.status-copy"));
}

/// The ids of this window only, after the last frame (the global table keeps the frames of other windows and tests).
fn ids_w(cx: &mut VisualTestContext) -> Vec<test_id::Entry> {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.simulate_resize(size(px(1280.0), px(800.0)));
    }
    let window = cx.update(|w, _| w.window_handle().window_id().as_u64());
    test_id::clear_window(window);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    test_id::snapshot_window(window)
}

/// The id is gone within two seconds (a sheet leaves on its exit spring, which runs in real time).
fn gone(cx: &mut VisualTestContext, id: &str) -> bool {
    for _ in 0..100 {
        if !ids_w(cx).iter().any(|e| e.id == id) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    false
}

fn click_id(vcx: &mut VisualTestContext, id: &str) {
    // A sheet springs in on real time: let it come to rest, so the button is where the table says.
    std::thread::sleep(std::time::Duration::from_millis(500));
    let table = ids_w(vcx);
    let e = table
        .iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is not drawn"))
        .clone();
    vcx.simulate_click(
        gpui::point(px(e.x + e.w / 2.0), px(e.y + e.h / 2.0)),
        Modifiers::default(),
    );
    for _ in 0..10 {
        vcx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
}

fn job_row_case(cx: &mut TestAppContext, state: &str, words: &str, has: &[&str], has_not: &[&str]) {
    let (_shell, vcx) = open(cx, "busy-20", "colima/default", Some(state));
    let table = ids_w(vcx);
    let row = table
        .iter()
        .find(|e| e.id == "containers.job.1")
        .unwrap_or_else(|| panic!("{state}: no job row"));
    assert_eq!(row.text, words, "{state}");
    for b in has {
        assert!(
            table
                .iter()
                .any(|e| e.id == format!("containers.job.1.{b}")),
            "{state}: {b} is not drawn"
        );
    }
    for b in has_not {
        assert!(
            !table
                .iter()
                .any(|e| e.id == format!("containers.job.1.{b}")),
            "{state}: {b} is drawn"
        );
    }
    // The sheet is not there: the work is in the list.
    assert!(!table.iter().any(|e| e.id == "containers.new.image"));
}

#[gpui::test]
fn containers_new_s31_a_row_in_progress_has_its_words_and_cancel(cx: &mut TestAppContext) {
    job_row_case(
        cx,
        "new-job-pulling",
        "web — Pulling nginx:1.27 · 52 of 120 MB",
        &["cancel"],
        &["retry", "edit", "dismiss"],
    );
}

#[gpui::test]
fn containers_new_s31_a_row_that_is_starting_says_starting(cx: &mut TestAppContext) {
    job_row_case(
        cx,
        "new-job-creating",
        "web — Starting…",
        &["cancel"],
        &["retry", "edit"],
    );
}

#[gpui::test]
fn containers_new_s31_a_failed_row_has_the_reason_retry_and_edit(cx: &mut TestAppContext) {
    job_row_case(
        cx,
        "new-job-failed",
        "web — Docker could not create the container. Check the image and try again",
        &["retry", "edit", "dismiss"],
        &["cancel"],
    );
}

#[gpui::test]
fn containers_new_s31_a_start_that_failed_has_retry_and_no_edit(cx: &mut TestAppContext) {
    job_row_case(
        cx,
        "new-job-start-failed",
        "web — web was created but did not start. Port 8080 is already in use",
        &["retry", "dismiss"],
        &["edit", "cancel"],
    );
}

#[gpui::test]
fn containers_new_s31_a_done_row_says_what_was_made(cx: &mut TestAppContext) {
    job_row_case(
        cx,
        "new-job-done",
        "web — Started web",
        &["dismiss"],
        &["cancel", "retry", "edit"],
    );
}

#[gpui::test]
fn containers_new_s32_create_closes_the_sheet_at_once_and_the_row_survives_a_visit_to_another_page(
    cx: &mut TestAppContext,
) {
    let (_shell, vcx) = open(cx, "busy-20", "colima/default", Some("new-filled"));
    assert!(ids_w(vcx).iter().any(|e| e.id == "containers.new.image"));
    click_id(vcx, "containers.new.create");
    // At once: no sheet, and the work is a row in the list.
    assert!(gone(vcx, "containers.new.image"));
    let table = ids_w(vcx);
    assert!(
        !table.iter().any(|e| e.id == "containers.new.image"),
        "{:?}",
        table
            .iter()
            .filter(|e| e.id.starts_with("containers.new.create"))
            .map(|e| (e.id.clone(), e.enabled, e.x, e.y, e.w, e.h))
            .collect::<Vec<_>>()
    );
    assert!(table.iter().any(|e| e.id == "containers.job.1"));
    // Another page meanwhile, then back: the row is there.
    click_id(vcx, "sidebar.images");
    assert!(ids_w(vcx).iter().any(|e| e.id == "page.images"));
    click_id(vcx, "sidebar.containers");
    let table = ids_w(vcx);
    assert!(table.iter().any(|e| e.id == "page.containers"));
    let row = table
        .iter()
        .find(|e| e.id == "containers.job.1")
        .expect("the row is back");
    assert!(
        row.text.starts_with("db — "),
        "the row is called by its name: {}",
        row.text
    );
}

#[gpui::test]
fn containers_new_s33_the_sidebar_counts_the_jobs_running_for_a_page(cx: &mut TestAppContext) {
    use desk_state::{JobKind, JobsAction};
    let (shell, vcx) = open(cx, "busy-20", "colima/default", None);
    let jobs = shell.read_with(vcx, |s, _| s.jobs());
    let start = |kind| JobsAction::Start {
        kind,
        target: desk_model::TargetId::colima("default"),
        host_name: "default".into(),
    };
    // Work that never ends in this test: the engine is slow, the manual store of the picture is not used here.
    jobs.send(start(JobKind::PullImage {
        reference: "a:1".into(),
    }));
    jobs.send(start(JobKind::PullImage {
        reference: "b:1".into(),
    }));
    jobs.send(start(JobKind::NewVolume { name: "v".into() }));
    let table = ids_w(vcx);
    // Whichever of them have not finished yet count on their own page's item; none counts on Containers.
    assert!(!table.iter().any(|e| e.id == "shell.running.containers"));
    let running_images = jobs.running(desk_state::JobPage::Images);
    assert_eq!(
        table
            .iter()
            .find(|e| e.id == "shell.running.images")
            .map(|e| e.text.clone()),
        (running_images > 0).then(|| running_images.to_string())
    );
}
