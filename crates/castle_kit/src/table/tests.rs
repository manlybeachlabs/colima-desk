// Colima Desk's own: written for castle_kit (MIT).
//! The table drawn in a test window and driven with real events: pointer, keys, drag. Elements are found by their test ids.

use super::*;
use crate::{test_id, EmptyState, MenuRow, Theme};
use castle_tokens::Appearance;
use gpui::{
    point, prelude::*, px, size, Context, Entity, IntoElement, Modifiers, MouseButton,
    MouseDownEvent, MouseUpEvent, Render, SharedString, TestAppContext, VisualTestContext, Window,
};
use std::{cell::RefCell, rc::Rc};

struct Host {
    state: Entity<TableState>,
    rows: Rc<[TableRow]>,
    events: Rc<RefCell<Vec<TableEvent>>>,
    menu: bool,
    empty: bool,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut t = Table::new("t", &self.state)
            .columns([
                Column::new("name", "Name").grow().min_width(100.0),
                Column::new("size", "Size").width(100.0).min_width(60.0),
            ])
            .rows(self.rows.clone())
            .cell(|key, col, _, cx| {
                if col == "name" {
                    text_cell(key.to_string(), cx)
                } else {
                    secondary_cell("1 MB", cx)
                }
            })
            .row_actions(|_, _| vec![RowAction::new("stop", "stop-fill", "Stop")]);
        if self.menu {
            t = t.context_menu(|_, _| vec![MenuRow::new("Stop"), MenuRow::new("Delete")]);
        }
        if self.empty {
            t = t.empty_state(EmptyState::new("e", "Nothing here"));
        }
        gpui::div().size_full().child(t)
    }
}

fn rows(n: usize) -> Rc<[TableRow]> {
    (0..n)
        .map(|i| {
            let r = TableRow::new(format!("r{i:05}"));
            match i * 3 / n.max(1) {
                0 => r.group("a"),
                1 => r.group("b"),
                _ => r.group("c"),
            }
        })
        .collect::<Vec<_>>()
        .into()
}

fn setup(
    cx: &mut TestAppContext,
    n: usize,
    menu: bool,
) -> (
    Entity<Host>,
    &mut VisualTestContext,
    Rc<RefCell<Vec<TableEvent>>>,
) {
    test_id::enable();
    cx.update(|app| app.set_global(Theme::new(Appearance::Light)));
    let events = Rc::new(RefCell::new(Vec::new()));
    let ev = events.clone();
    let (host, vcx) = cx.add_window_view(move |_, cx| {
        let state = cx.new(TableState::new);
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        let sink = ev.clone();
        cx.subscribe(&state, move |_, _, e: &TableEvent, _| {
            sink.borrow_mut().push(e.clone())
        })
        .detach();
        Host {
            state,
            rows: rows(n),
            events: ev.clone(),
            menu,
            empty: false,
        }
    });
    vcx.simulate_resize(size(px(600.0), px(400.0)));
    vcx.run_until_parked();
    let _ = &host.read_with(vcx, |h, _| h.events.clone());
    (host, vcx, events)
}

fn bounds(id: &str) -> Option<(f32, f32, f32, f32)> {
    test_id::snapshot()
        .into_iter()
        .rev()
        .find(|e| e.id == id)
        .map(|e| (e.x, e.y, e.w, e.h))
}

fn centre(id: &str) -> gpui::Point<gpui::Pixels> {
    let (x, y, w, h) = bounds(id).unwrap_or_else(|| panic!("{id} is not drawn"));
    point(px(x + w / 2.0), px(y + h / 2.0))
}

fn redraw(vcx: &mut VisualTestContext) {
    vcx.run_until_parked();
    // The table of ids remembers elements that were drawn in earlier frames; start the frame clean.
    let window = vcx.update(|w, _| w.window_handle().window_id().as_u64());
    test_id::clear_window(window);
    vcx.update(|w, _| w.refresh());
    vcx.run_until_parked();
}

fn selected(host: &Entity<Host>, vcx: &mut VisualTestContext) -> Vec<String> {
    host.read_with(vcx, |h, cx| {
        h.state
            .read(cx)
            .selection()
            .keys_in(&h.rows)
            .iter()
            .map(|k| k.to_string())
            .collect()
    })
}

fn click(vcx: &mut VisualTestContext, id: &str, mods: Modifiers) {
    let p = centre(id);
    vcx.simulate_click(p, mods);
    redraw(vcx);
}

#[gpui::test]
fn pointer_selects_one_ranges_and_toggles(cx: &mut TestAppContext) {
    let (host, vcx, events) = setup(cx, 100, false);
    click(vcx, "t-row-r00001", Modifiers::default());
    assert_eq!(selected(&host, vcx), ["r00001"]);
    click(vcx, "t-row-r00004", Modifiers::shift());
    assert_eq!(
        selected(&host, vcx),
        ["r00001", "r00002", "r00003", "r00004"]
    );
    click(vcx, "t-row-r00006", Modifiers::control());
    assert_eq!(selected(&host, vcx).len(), 5);
    click(vcx, "t-row-r00002", Modifiers::control());
    assert!(!selected(&host, vcx).contains(&"r00002".to_string()));
    click(vcx, "t-row-r00005", Modifiers::default());
    assert_eq!(selected(&host, vcx), ["r00005"]);
    assert!(events.borrow().contains(&TableEvent::SelectionChanged));
}

#[gpui::test]
fn keys_move_extend_and_reach_the_ends(cx: &mut TestAppContext) {
    let (host, vcx, _) = setup(cx, 100, false);
    click(vcx, "t-row-r00001", Modifiers::default());
    vcx.simulate_keystrokes("down");
    redraw(vcx);
    assert_eq!(selected(&host, vcx), ["r00002"]);
    vcx.simulate_keystrokes("shift-down shift-down");
    redraw(vcx);
    assert_eq!(selected(&host, vcx), ["r00002", "r00003", "r00004"]);
    vcx.simulate_keystrokes("end");
    redraw(vcx);
    assert_eq!(selected(&host, vcx), ["r00099"]);
    vcx.simulate_keystrokes("home");
    redraw(vcx);
    assert_eq!(selected(&host, vcx), ["r00000"]);
    vcx.simulate_keystrokes("pagedown");
    redraw(vcx);
    let after = selected(&host, vcx);
    assert!(
        after[0].as_str() > "r00003",
        "a page moves several rows: {after:?}"
    );
    vcx.simulate_keystrokes("ctrl-a");
    redraw(vcx);
    assert_eq!(selected(&host, vcx).len(), 100);
    vcx.simulate_keystrokes("escape");
    redraw(vcx);
    assert!(selected(&host, vcx).is_empty());
}

#[gpui::test]
fn only_the_rows_in_view_are_built(cx: &mut TestAppContext) {
    let (_host, _vcx, _) = setup(cx, 10_000, false);
    let drawn = test_id::snapshot()
        .iter()
        .filter(|e| e.id.starts_with("t-row-") && !e.id.ends_with("-stop"))
        .count();
    assert!(drawn > 5 && drawn < 40, "{drawn} rows built for 10,000");
}

#[gpui::test]
fn a_header_press_sorts_and_turns_round(cx: &mut TestAppContext) {
    let (host, vcx, events) = setup(cx, 20, false);
    click(vcx, "t-col-name", Modifiers::default());
    click(vcx, "t-col-name", Modifiers::default());
    click(vcx, "t-col-size", Modifiers::default());
    let sorts: Vec<Sort> = events
        .borrow()
        .iter()
        .filter_map(|e| match e {
            TableEvent::SortChanged(s) => Some(s.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        sorts
            .iter()
            .map(|s| (s.column.to_string(), s.dir))
            .collect::<Vec<_>>(),
        [
            ("name".to_string(), SortDir::Ascending),
            ("name".to_string(), SortDir::Descending),
            ("size".to_string(), SortDir::Ascending)
        ]
    );
    let held = host.read_with(vcx, |h, cx| h.state.read(cx).sort().cloned());
    assert_eq!(held.map(|s| s.column.to_string()), Some("size".to_string()));
}

#[gpui::test]
fn dragging_a_column_edge_resizes_and_keeps_the_least_width(cx: &mut TestAppContext) {
    let (host, vcx, _) = setup(cx, 20, false);
    let (x, y, w, h) = bounds("t-col-size-resize").expect("the size column's grip");
    let from = point(px(x + w / 2.0), px(y + h / 2.0));
    vcx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for dx in [-10.0, -20.0, 25.0, 40.0] {
        vcx.simulate_mouse_move(
            point(from.x + px(dx), from.y),
            MouseButton::Left,
            Modifiers::default(),
        );
        redraw(vcx);
    }
    vcx.simulate_mouse_up(
        point(from.x + px(40.0), from.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    redraw(vcx);
    let wide = host.read_with(vcx, |h, cx| h.state.read(cx).dragged_width("size"));
    // The column grows when its right edge moves right; the edge was at the table's right side, so the movement is clipped but non-zero.
    let wide = wide.expect("a width was set");
    assert!(wide > 100.0, "grew from 100 to {wide}");
    // Far to the left: not under the least width.
    vcx.simulate_mouse_down(
        centre("t-col-size-resize"),
        MouseButton::Left,
        Modifiers::default(),
    );
    let p = centre("t-col-size-resize");
    vcx.simulate_mouse_move(
        point(p.x - px(300.0), p.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    redraw(vcx);
    vcx.simulate_mouse_move(
        point(p.x - px(400.0), p.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    redraw(vcx);
    let narrow = host
        .read_with(vcx, |h, cx| h.state.read(cx).dragged_width("size"))
        .unwrap();
    assert_eq!(narrow, 60.0, "the least width holds");
    vcx.simulate_mouse_up(p, MouseButton::Left, Modifiers::default());
}

#[gpui::test]
fn a_group_header_folds_its_rows(cx: &mut TestAppContext) {
    let (host, vcx, events) = setup(cx, 30, false);
    assert!(bounds("t-row-r00002").is_some());
    click(vcx, "t-group-a", Modifiers::default());
    assert!(bounds("t-row-r00002").is_none(), "folded rows are gone");
    assert!(bounds("t-group-b").is_some());
    assert!(events.borrow().iter().any(|e| matches!(
        e,
        TableEvent::GroupToggled {
            collapsed: true,
            ..
        }
    )));
    // Keys skip the folded rows.
    click(vcx, "t-row-r00010", Modifiers::default());
    vcx.simulate_keystrokes("up");
    redraw(vcx);
    let now = selected(&host, vcx);
    assert_eq!(now.len(), 1);
    click(vcx, "t-group-a", Modifiers::default());
    assert!(bounds("t-row-r00002").is_some(), "opened again");
}

#[gpui::test]
fn a_right_click_opens_the_menu_and_a_pick_reports_the_row(cx: &mut TestAppContext) {
    let (host, vcx, events) = setup(cx, 30, true);
    let p = centre("t-row-r00003");
    vcx.simulate_event(MouseDownEvent {
        button: MouseButton::Right,
        position: p,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    vcx.simulate_event(MouseUpEvent {
        button: MouseButton::Right,
        position: p,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    redraw(vcx);
    assert_eq!(
        selected(&host, vcx),
        ["r00003"],
        "the row under the pointer is selected"
    );
    assert!(bounds("t-menu").is_some(), "the menu is open");
    // The second row sits under the first: a click there picks it.
    let (mx, my, mw, _) = bounds("t-menu").unwrap();
    vcx.simulate_click(
        point(px(mx + mw / 2.0), px(my + 4.0 + 28.0 + 14.0)),
        Modifiers::default(),
    );
    redraw(vcx);
    assert!(
        events
            .borrow()
            .iter()
            .any(|e| matches!(e, TableEvent::MenuPick { index: 1, keys } if keys.len() == 1)),
        "{:?}",
        events.borrow()
    );
    assert!(bounds("t-menu").is_none(), "a pick closes the menu");
    // Open again; Escape closes it.
    let p = centre("t-row-r00003");
    vcx.simulate_event(MouseDownEvent {
        button: MouseButton::Right,
        position: p,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    redraw(vcx);
    assert!(bounds("t-menu").is_some());
    vcx.simulate_keystrokes("escape");
    redraw(vcx);
    assert!(bounds("t-menu").is_none());
}

#[gpui::test]
fn no_rows_show_the_empty_state(cx: &mut TestAppContext) {
    let (host, vcx, _) = setup(cx, 0, false);
    host.update(vcx, |h, cx| {
        h.empty = true;
        cx.notify();
    });
    redraw(vcx);
    assert!(bounds("t-empty").is_some());
    assert!(bounds("t-row-r00000").is_none());
}

#[gpui::test]
fn hover_actions_show_on_the_hovered_row(cx: &mut TestAppContext) {
    let (host, vcx, _) = setup(cx, 30, false);
    assert!(bounds("t-row-r00004-stop").is_none());
    let key: SharedString = "r00004".into();
    host.read_with(vcx, |h, _| h.state.clone())
        .update(vcx, |s, cx| s.set_hovered(Some(key), cx));
    redraw(vcx);
    assert!(bounds("t-row-r00004-stop").is_some());
}

#[gpui::test]
fn a_click_under_the_rows_clears_the_selection(cx: &mut TestAppContext) {
    // Three rows in a 400 pt window leave room below them.
    let (host, vcx, _) = setup(cx, 3, false);
    click(vcx, "t-row-r00001", Modifiers::default());
    assert_eq!(selected(&host, vcx), ["r00001"]);
    vcx.simulate_click(point(px(300.0), px(380.0)), Modifiers::default());
    redraw(vcx);
    assert!(selected(&host, vcx).is_empty());
}

#[gpui::test]
fn the_menu_takes_the_arrow_keys_and_enter(cx: &mut TestAppContext) {
    let (host, vcx, events) = setup(cx, 30, true);
    let p = centre("t-row-r00003");
    vcx.simulate_event(MouseDownEvent {
        button: MouseButton::Right,
        position: p,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    redraw(vcx);
    assert!(bounds("t-menu").is_some());
    // The keys go to the menu, not to the rows under it.
    vcx.simulate_keystrokes("down down enter");
    redraw(vcx);
    assert_eq!(selected(&host, vcx), ["r00003"], "the rows did not move");
    assert!(
        events
            .borrow()
            .iter()
            .any(|e| matches!(e, TableEvent::MenuPick { index: 1, .. })),
        "{:?}",
        events.borrow()
    );
    assert!(bounds("t-menu").is_none());
}

/// A table whose one column grows and whose rows keep a button (a star) on them, as the Connections list.
struct StarHost {
    state: Entity<TableState>,
}

impl Render for StarHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let long = "84 ms · Kubernetes v1.31.4-eks-aeac579 · 6 pods in the namespaces it can see and then some more words";
        let t = Table::new("t", &self.state)
            .columns([Column::new("name", "Name").grow()])
            .rows([TableRow::new("r1")])
            .header(false)
            .actions_always(true)
            .cell(move |_, _, _, _| {
                use crate::test_id::TestIdExt as _;
                gpui::div()
                    .w_full()
                    .truncate()
                    .child(long)
                    .test_id("cell.text")
                    .into_any_element()
            })
            .row_actions(|_, _| vec![RowAction::new("star", "star", "Favourite")]);
        gpui::div().size_full().child(t)
    }
}

/// Review finding L10 / the Connections row ("6 p" cut mid-word, no ellipsis): in a row that keeps a button, a growing last column ends
/// before the button, so its words are cut with an ellipsis and not hidden under the button.
#[gpui::test]
fn a_growing_cell_ends_before_the_buttons_that_stay_on_its_row(cx: &mut TestAppContext) {
    test_id::enable();
    cx.update(|app| app.set_global(Theme::new(Appearance::Light)));
    let (_host, vcx) = cx.add_window_view(|_, cx| StarHost {
        state: cx.new(TableState::new),
    });
    vcx.simulate_resize(size(px(500.0), px(300.0)));
    redraw(vcx);
    let (cx0, _, cw, _) = bounds("cell.text").expect("the cell is drawn");
    let (sx, _, _, _) = bounds("t-row-r1-star").expect("the star stays on the row");
    assert!(
        cx0 + cw <= sx,
        "the text box (to {}) ends before the star (at {sx})",
        cx0 + cw
    );
}

/// Return and Space on the cursor row open it (`Activate`), as a double click does.
#[gpui::test]
fn return_and_space_activate_the_cursor_row(cx: &mut TestAppContext) {
    let (_host, vcx, events) = setup(cx, 10, false);
    click(vcx, "t-row-r00002", Modifiers::default());
    events.borrow_mut().clear();
    vcx.simulate_keystrokes("enter");
    redraw(vcx);
    assert!(events
        .borrow()
        .contains(&TableEvent::Activate("r00002".into())));
    events.borrow_mut().clear();
    vcx.simulate_keystrokes("space");
    redraw(vcx);
    assert!(events
        .borrow()
        .contains(&TableEvent::Activate("r00002".into())));
}

/// A list is one Tab stop: Tab from outside reaches it, and the ids table says it is focused.
#[gpui::test]
fn the_list_is_a_tab_stop_and_reports_focus(cx: &mut TestAppContext) {
    let (_host, vcx, _) = setup(cx, 10, false);
    crate::keyboard_navigation::install(&mut vcx.app.borrow_mut());
    vcx.simulate_keystrokes("tab");
    redraw(vcx);
    let focused = test_id::snapshot()
        .into_iter()
        .any(|e| e.id == "t-table" && e.focused);
    assert!(focused, "Tab reaches the list");
}

/// R08: the wheel over the rows scrolls a long list (an occluding row kept the wheel from it), and the scroll indicator, dragged,
/// moves it too.
#[gpui::test]
fn case_krm_31_the_wheel_over_the_rows_and_the_indicator_scroll_a_long_list(
    cx: &mut TestAppContext,
) {
    use gpui::{MouseMoveEvent, ScrollDelta};
    let (host, vcx, _) = setup(cx, 300, false);
    let offset = |host: &Entity<Host>, vcx: &mut VisualTestContext| {
        host.read_with(vcx, |h, cx| {
            -f32::from(
                h.state
                    .read(cx)
                    .scroll_handle()
                    .0
                    .borrow()
                    .base_handle
                    .offset()
                    .y,
            )
        })
    };
    assert_eq!(offset(&host, vcx), 0.0);
    let over_row = centre("t-row-r00002");
    vcx.simulate_event(MouseMoveEvent {
        position: over_row,
        pressed_button: None,
        modifiers: Modifiers::default(),
    });
    vcx.simulate_event(gpui::ScrollEvent {
        position: over_row,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-300.0))),
        ..Default::default()
    });
    redraw(vcx);
    let after_wheel = offset(&host, vcx);
    assert!(
        after_wheel > 100.0,
        "the wheel over a row scrolls the list: {after_wheel}"
    );

    // The indicator sits at the list's right edge: press near the bottom of its track and the list jumps near its end.
    let (x, y, w, h) = bounds("t-rows").expect("the list is drawn");
    let at = point(px(x + w - 5.0), px(y + h - 10.0));
    vcx.simulate_event(MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    vcx.simulate_event(MouseUpEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    redraw(vcx);
    let after_jump = offset(&host, vcx);
    assert!(
        after_jump > after_wheel * 4.0,
        "a press low on the track moves the list near its end: {after_jump}"
    );
}
