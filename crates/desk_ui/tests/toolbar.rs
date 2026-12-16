// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Every page's title, subtitle and buttons live in the window's toolbar row (`docs/test-cases-toolbar.md`). Each test opens the shell on a
//! page in a window of the test platform and reads the layout bounds of the ids the toolbar draws.

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, Entity, TestAppContext, VisualTestContext};

/// The toolbar row's height (`shell::toolbar::HEIGHT`).
const ROW: f32 = 52.0;
/// The sidebar's width, open.
const SIDEBAR: f32 = 169.0;

fn open<'a>(
    cx: &'a mut TestAppContext,
    page: PageId,
    world: &str,
    state: Option<&str>,
    window: (f32, f32),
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
    cx.simulate_resize(size(px(window.0), px(window.1)));
    for _ in 0..25 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // The table keeps what earlier frames drew (a chip that is gone stays in it): forget all of it and draw one more frame.
    let window_id = cx.update(|window, _| window.window_handle().window_id().as_u64());
    test_id::clear_window(window_id);
    CURRENT.with(|c| c.set(window_id));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    (shell, cx)
}

thread_local! {
    /// The window the last `open` made: `snapshot` reads only its table (the others hold what earlier pages drew).
    static CURRENT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn snapshot() -> Vec<test_id::Entry> {
    test_id::snapshot_window(CURRENT.with(|c| c.get()))
}

fn find<'a>(table: &'a [test_id::Entry], id: &str) -> Option<&'a test_id::Entry> {
    table.iter().rev().find(|e| e.id == id)
}

/// The parts of the toolbar that have a width of their own, found by id: the picker label, the docker chip, the page's count, the
/// button groups, the tabs, the search field, the open-window button. `prefix` is the page's test id prefix.
fn parts<'a>(table: &'a [test_id::Entry], prefix: &str) -> Vec<&'a test_id::Entry> {
    let mut out = Vec::new();
    for id in [
        "toolbar.subtitle",
        "toolbar.list",
        "toolbar.actions",
        "toolbar.tail",
        "toolbar.open-window",
    ] {
        if let Some(e) = find(table, id) {
            out.push(e);
        }
    }
    for id in [format!("{prefix}-tabs"), format!("{prefix}-search")] {
        // Below 1100 pt Machines draws its tabs over the detail, under the row (r07 M1): only a part in the row is the toolbar's.
        if let Some(e) = find(table, &id).filter(|e| e.y < ROW) {
            out.push(e);
        }
    }
    out
}

/// Whole toolbar checks: every part inside the row and the window, none over another, the first button never under the title block.
fn assert_fits(table: &[test_id::Entry], prefix: &str, window: (f32, f32), what: &str) {
    if std::env::var("TBR_DUMP").is_ok() {
        for e in table.iter().filter(|e| e.y < ROW && e.x >= SIDEBAR - 1.0) {
            eprintln!(
                "{what}: {:30} x {:7.1}..{:7.1} y {:5.1}..{:5.1} {:?}",
                e.id,
                e.x,
                e.x + e.w,
                e.y,
                e.y + e.h,
                e.text
            );
        }
    }
    if std::env::var("TBR_DUMP").is_ok() {
        for e in table
            .iter()
            .filter(|e| e.id.ends_with("-tabs") || e.id.ends_with("-tab-info"))
        {
            eprintln!("{what}: {} w {}", e.id, e.w);
        }
    }
    let row = find(table, "toolbar").unwrap_or_else(|| panic!("{what}: no toolbar row"));
    assert!(
        row.h <= ROW + 0.5,
        "{what}: the toolbar row is {} high",
        row.h
    );
    let left = row.x;
    let right = (left + row.w).min(window.0);
    let all = parts(table, prefix);
    assert!(!all.is_empty(), "{what}: the toolbar draws nothing");
    for e in &all {
        assert!(
            e.x >= left - 0.5 && e.x + e.w <= right + 0.5,
            "{what}: {} is cut by the window: x {} to {} in {left} to {right}",
            e.id,
            e.x,
            e.x + e.w
        );
        assert!(
            e.y >= row.y - 0.5 && e.y + e.h <= row.y + ROW + 0.5,
            "{what}: {} is cut by the row: y {} to {}",
            e.id,
            e.y,
            e.y + e.h
        );
    }
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            let across = a.x < b.x + b.w - 0.5 && b.x < a.x + a.w - 0.5;
            let down = a.y < b.y + b.h - 0.5 && b.y < a.y + a.h - 0.5;
            assert!(
                !(across && down),
                "{what}: {} ({}..{}) is over {} ({}..{})",
                a.id,
                a.x,
                a.x + a.w,
                b.id,
                b.x,
                b.x + b.w
            );
        }
    }
    // Each button of the page (`<prefix>-<name>`) stands inside the row too.
    for e in table.iter().filter(|e| {
        e.id.starts_with(&format!("{prefix}-"))
            && e.y < ROW
            && e.h > 0.0
            && !e.id.contains("-row-")
            && e.x >= left - 1.0
    }) {
        assert!(
            e.x + e.w <= right + 0.5 && e.y + e.h <= ROW + 0.5,
            "{what}: {} is cut: x {}..{}, y {}..{}",
            e.id,
            e.x,
            e.x + e.w,
            e.y,
            e.y + e.h
        );
    }
}

/// The pages that have buttons in the toolbar, with the world and the named state that gives their main look (and a second one with
/// the detail open, which adds tabs and buttons).
const PAGES: &[(PageId, &str, &str, Option<&str>)] = &[
    (PageId::Containers, "containers", "busy-20", None),
    (
        PageId::Containers,
        "containers",
        "busy-20",
        Some("selected"),
    ),
    (PageId::Images, "images", "busy-20", None),
    (PageId::Images, "images", "busy-20", Some("list-selected")),
    (PageId::Volumes, "volumes", "busy-20", None),
    (PageId::Volumes, "volumes", "busy-20", Some("selected")),
    (PageId::Networks, "networks", "busy-20", None),
    (PageId::Pods, "pods", "k8s-on", None),
    (PageId::Pods, "pods", "k8s-on", Some("pod-selected")),
    (PageId::Services, "services", "k8s-on", None),
    (PageId::Machines, "machines", "busy-20", None),
    (
        PageId::Machines,
        "machines",
        "busy-20",
        Some("list-selected-stopped"),
    ),
    (PageId::Connections, "connections", "remote", None),
    (PageId::Monitor, "monitor", "busy-20", None),
];

/// `only_plain`: skip the states with tabs in the row (the detail open; the Machines page opens on its first machine). Their tabs, the
/// lead button and the round buttons of the chosen item need a window of 960 and more.
fn every_page_fits(cx: &mut TestAppContext, window: (f32, f32), only_plain: bool) {
    for (page, prefix, world, state) in PAGES {
        if only_plain && (state.is_some() || *page == PageId::Machines) {
            continue;
        }
        let (_shell, vcx) = open(cx, *page, world, *state, window);
        let table = snapshot();
        let what = format!("{} {:?} at {}x{}", page.id(), state, window.0, window.1);
        assert_fits(&table, prefix, window, &what);
        let _ = vcx;
    }
}

#[gpui::test]
fn case_tbr_01_the_title_shows_once_in_the_toolbar(cx: &mut TestAppContext) {
    for (page, prefix, world, state) in PAGES {
        let (_shell, _vcx) = open(cx, *page, world, *state, (1280.0, 800.0));
        let table = snapshot();
        let titles = table
            .iter()
            .filter(|e| e.id == "toolbar.title" || e.id == format!("{prefix}-title"))
            .count();
        assert_eq!(
            titles,
            1,
            "{}: the title is drawn {titles} times",
            page.id()
        );
        // The page's own content starts under the row.
        let first_row = table
            .iter()
            .filter(|e| e.id.starts_with(&format!("{prefix}.row.")) || e.id.contains("-row-"))
            .map(|e| e.y)
            .fold(f32::MAX, f32::min);
        assert!(
            first_row >= ROW - 0.5,
            "{}: a row starts at {first_row}, inside the toolbar row",
            page.id()
        );
    }
}

#[gpui::test]
fn case_tbr_02_the_toolbar_fits_at_1040_by_680(cx: &mut TestAppContext) {
    every_page_fits(cx, (1040.0, 680.0), false);
}

#[gpui::test]
fn case_tbr_03_the_toolbar_fits_at_1280_by_800(cx: &mut TestAppContext) {
    every_page_fits(cx, (1280.0, 800.0), false);
}

#[gpui::test]
fn case_tbr_04_a_narrow_window_folds_buttons_into_a_menu(cx: &mut TestAppContext) {
    // The app's least size is 900x600: every page fits there, and with tabs in the row from 960.
    every_page_fits(cx, (900.0, 600.0), true);
    every_page_fits(cx, (960.0, 640.0), false);
    // Below it the Activity Monitor's five buttons fold into a "…" menu and still stand inside the row. The sidebar is 268 wide (the
    // connection switcher's two lines), so 739 leaves the page the 471 points that 701 left it beside the 230 sidebar of before E5.
    let (_shell, _vcx) = open(cx, PageId::Monitor, "busy-20", None, (739.0, 600.0));
    let table = snapshot();
    assert_fits(&table, "monitor", (739.0, 600.0), "monitor at 739");
    assert!(
        find(&table, "monitor-overflow").is_some(),
        "at 739 the monitor buttons are behind a \"…\" menu"
    );
}

#[gpui::test]
fn case_tbr_05_the_overflow_menu_runs_the_button(cx: &mut TestAppContext) {
    let (_shell, vcx) = open(cx, PageId::Images, "busy-20", None, (659.0, 600.0));
    let table = snapshot();
    let more = find(&table, "images-overflow").expect("the \"…\" button");
    vcx.simulate_click(
        gpui::point(px(more.x + more.w / 2.0), px(more.y + more.h / 2.0)),
        gpui::Modifiers::default(),
    );
    vcx.run_until_parked();
    let table = snapshot();
    assert!(
        find(&table, "images-overflow-menu").is_some(),
        "the menu opens under the button"
    );
}

#[gpui::test]
fn case_tbr_06_the_subtitle_is_the_pages_count(cx: &mut TestAppContext) {
    for (page, world, state, text) in [
        (PageId::Containers, "busy-20", None, "14 running"),
        (PageId::Images, "busy-20", None, "12 images · 3.5 GB"),
        (PageId::Networks, "busy-20", None, "4 networks"),
    ] {
        let (_shell, _vcx) = open(cx, page, world, state, (1280.0, 800.0));
        let table = snapshot();
        let sub = find(&table, "toolbar.subtitle")
            .unwrap_or_else(|| panic!("{}: no subtitle", page.id()));
        assert_eq!(sub.text, text, "{}", page.id());
    }
}

#[gpui::test]
fn case_tbr_07_the_logs_bar_fits_a_narrow_pane(cx: &mut TestAppContext) {
    let (_shell, _vcx) = open(
        cx,
        PageId::Containers,
        "busy-20",
        Some("logs-following"),
        (1040.0, 680.0),
    );
    let table = snapshot();
    let bar = find(&table, "logs-search")
        .expect("the Logs bar's search field")
        .clone();
    let right = SIDEBAR + 0.0 + 1040.0 - SIDEBAR;
    for id in ["logs-follow", "logs-copy", "logs-more"] {
        let e = find(&table, id).unwrap_or_else(|| panic!("{id} is not drawn"));
        assert!(
            e.x + e.w <= right + 0.5 && e.x >= bar.x,
            "{id} is cut: x {}..{} in the window to {right}",
            e.x,
            e.x + e.w
        );
    }
    for id in ["logs-time", "logs-save"] {
        assert!(
            find(&table, id).is_none(),
            "{id} is in the \"…\" menu at this width"
        );
    }
}
