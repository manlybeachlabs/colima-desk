// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Connection Manager window (docs/spec-connections-ia.md ia-S26 to S37; cases CASE-IA-21 and 22) in a window of the test platform,
//! on the fake worlds: both panes with their ids, the rows, Sign in, the keys, the search, the empty state and Add on a found engine.

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_state::shell::{ConnId, ShellPage};
use desk_ui::manager::{Ask, ManagerEnv, ManagerView};
use desk_ui::WorldInfo;
use gpui::{px, size, Entity, TestAppContext, VisualTestContext};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

thread_local! {
    static CURRENT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static ASKS: RefCell<Vec<Ask>> = const { RefCell::new(Vec::new()) };
}

fn open(cx: &mut TestAppContext, world: World) -> (Entity<ManagerView>, &mut VisualTestContext) {
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| {
        cx.set_global(Theme::new(Appearance::Light));
        desk_ui::init(cx, Appearance::Light).expect("the kit starts");
        cx.set_global(desk_ui::manager::ConnectionOpener(Rc::new(|ask, _| {
            ASKS.with(|a| a.borrow_mut().push(ask))
        })));
    });
    let world = world.with_delay(Duration::ZERO);
    let env = ManagerEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
    };
    let (view, cx) = cx.add_window_view(move |window, cx| ManagerView::new(env, window, cx));
    cx.simulate_resize(size(px(900.0), px(600.0)));
    settle(cx);
    (view, cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..12 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(15));
    }
    let window_id = cx.update(|window, _| window.window_handle().window_id().as_u64());
    test_id::clear_window(window_id);
    CURRENT.with(|c| c.set(window_id));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn table() -> Vec<test_id::Entry> {
    test_id::snapshot_window(CURRENT.with(|c| c.get()))
}

fn ids() -> Vec<String> {
    table().into_iter().map(|e| e.id).collect()
}

fn find(id: &str) -> Option<test_id::Entry> {
    table().into_iter().rev().find(|e| e.id == id)
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let e = find(id).unwrap_or_else(|| panic!("{id} is drawn: {:?}", ids()));
    cx.simulate_click(
        gpui::point(px(e.x + e.w / 2.0), px(e.y + e.h / 2.0)),
        gpui::Modifiers::none(),
    );
    settle(cx);
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn asks() -> Vec<Ask> {
    ASKS.with(|a| a.borrow().clone())
}

/// CASE-IA-21 (ia-S26 to S31, S36): the manager draws its left pane (the name, the three actions, the checkbox) and its right pane (the
/// search, + New, This computer and Remote with a row each, Sign in on the cluster whose sign-in expired); Down and Return open the
/// highlighted connection; the search narrows the rows; + New opens the Add connection sheet over the window.
#[gpui::test]
fn case_ia_21_view_the_manager_draws_both_panes(app: &mut TestAppContext) {
    let (view, cx) = open(app, World::load("remote").unwrap());
    for id in [
        "manager",
        "manager.title",
        "manager.action.colima",
        "manager.action.local",
        "manager.action.remote",
        "manager.show-on-start",
        "manager.search",
        "manager.new",
        "manager.group.computer",
        "manager.group.remote",
        "manager.row.colima",
        "manager.row.prod-1",
        "manager.row.eks-staging",
        "manager.row.gke-prod.sign-in",
    ] {
        assert!(find(id).is_some(), "{id} in {:?}", ids());
    }
    assert!(find("manager.row.prod-1.sign-in").is_none());
    assert!(find("manager.empty").is_none());
    let colima = find("manager.row.colima").unwrap();
    assert!(
        colima.text.starts_with("Colima on this "),
        "{}",
        colima.text
    );
    assert!(colima.text.contains("2 machines"), "{}", colima.text);
    assert_eq!(find("manager.show-on-start").unwrap().text, "on");
    // The first row is highlighted; Down, then Return opens the next one.
    assert!(
        find("manager.row.colima").unwrap().focused
            || view.read_with(cx, |v, _| v.state().highlight.is_none())
    );
    press(cx, "down");
    press(cx, "enter");
    assert_eq!(
        asks().last(),
        Some(&Ask::Open {
            conn: ConnId::Target(desk_model::TargetId::new("docker/ssh://deploy@prod-1")),
            page: None
        }),
        "{:?}",
        asks()
    );
    // A double click opens a row too.
    let row = find("manager.row.colima").unwrap();
    let at = gpui::point(px(row.x + 40.0), px(row.y + row.h / 2.0));
    cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: at,
        modifiers: gpui::Modifiers::none(),
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseUpEvent {
        button: gpui::MouseButton::Left,
        position: at,
        modifiers: gpui::Modifiers::none(),
        click_count: 2,
    });
    settle(cx);
    assert_eq!(
        asks().last(),
        Some(&Ask::Open {
            conn: ConnId::Computer,
            page: None
        })
    );
    // The search.
    click(cx, "manager.search");
    cx.simulate_input("staging");
    settle(cx);
    assert!(find("manager.row.staging-2").is_some());
    assert!(find("manager.row.prod-1").is_none(), "{:?}", ids());
    // The checkbox is kept.
    click(cx, "manager.show-on-start");
    assert_eq!(find("manager.show-on-start").unwrap().text, "off");
    // + New: the Add connection sheet over the window, on its SSH tab.
    click(cx, "manager.new");
    assert!(view.read_with(cx, |v, _| v.add_open()));
    assert!(find("connections.sheet.tab.ssh").is_some(), "{:?}", ids());
}

/// CASE-IA-22 (ia-S33 to S35): a computer with Docker Desktop and no Colima: the empty state with the three actions as cards and
/// Docker Desktop found, with Add; Add moves it to This computer. "Run Colima on this computer" asks for Colima's first run.
#[gpui::test]
fn case_ia_22_view_the_empty_state_draws_the_cards(app: &mut TestAppContext) {
    let (view, cx) = open(app, World::load("desktop-only").unwrap());
    for id in [
        "manager.empty",
        "manager.card.colima",
        "manager.card.local",
        "manager.card.remote",
        "manager.group.found",
        "manager.found.docker-desktop",
        "manager.found.docker-desktop.add",
    ] {
        assert!(find(id).is_some(), "{id} in {:?}", ids());
    }
    assert!(find("manager.group.computer").is_none());
    click(cx, "manager.card.colima");
    assert_eq!(
        asks().last(),
        Some(&Ask::Open {
            conn: ConnId::Computer,
            page: Some(ShellPage::FirstRun)
        })
    );
    click(cx, "manager.found.docker-desktop.add");
    assert!(find("manager.empty").is_none(), "{:?}", ids());
    assert!(find("manager.row.docker-desktop").is_some(), "{:?}", ids());
    assert!(find("manager.found.docker-desktop").is_none());
    let added = view.read_with(cx, |v, _| v.state().settings.added_engines.clone());
    assert_eq!(added.len(), 1);
    // Nothing else on this computer: "Use an engine you already have" says so.
    click(cx, "manager.action.local");
    assert!(find("manager.found.none").is_some(), "{:?}", ids());
}
