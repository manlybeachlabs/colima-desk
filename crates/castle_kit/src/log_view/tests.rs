// Colima Desk's own: written for castle_kit (MIT).
//! The log view: the pure buffer and search rules, then the view drawn in a test window and driven with real events.

use super::*;
use crate::{test_id, Theme};
use castle_tokens::Appearance;
use gpui::{
    div, point, prelude::*, px, size, Context, Entity, IntoElement, Modifiers, Render,
    TestAppContext, VisualTestContext, Window,
};
use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

fn entries(n: usize) -> Vec<LogEntry> {
    (0..n)
        .map(|i| {
            LogEntry::new(format!(
                "line {i} {}",
                if i % 10 == 0 { "needle" } else { "hay" }
            ))
        })
        .collect()
}

// ---- pure

#[test]
fn the_buffer_keeps_the_newest_lines_and_numbers_stay_put() {
    let mut b = LogBuffer::with_capacity(100);
    assert_eq!(b.push(entries(100)), 0);
    assert_eq!(
        b.push(entries(10)),
        0,
        "up to a tenth over the capacity is kept"
    );
    assert_eq!(
        b.push(entries(1)),
        11,
        "past it the lines over the capacity drop in one go"
    );
    assert_eq!(b.len(), 100);
    assert_eq!(b.dropped, 11);
    assert_eq!(b.lines()[0].id, 11);
    assert_eq!(b.index_of(11), Some(0));
    assert_eq!(b.index_of(10), None);
    assert_eq!(b.index_of(110), Some(99));
    assert_eq!(b.index_of(111), None);
}

#[test]
fn search_finds_every_match_ignoring_case_and_counts_them() {
    let mut b = LogBuffer::default();
    b.push(entries(100));
    b.push([LogEntry::new("Needle NEEDLE needle")]);
    b.set_query("NeEdLe");
    assert_eq!(b.matches().len(), 10 + 3);
    assert_eq!(
        b.summary().as_deref(),
        Some("13 of 13"),
        "the newest match is the marked one"
    );
    assert_eq!(b.matches_in(100).len(), 3);
    assert_eq!(
        b.matches_in(100)[1],
        MatchRef {
            id: 100,
            start: 7,
            end: 13
        }
    );
    b.set_query("zzz");
    assert_eq!(b.summary().as_deref(), Some("No matches"));
    assert_eq!(b.next_match(), None);
    b.set_query("");
    assert_eq!(b.summary(), None);
}

#[test]
fn next_and_previous_wrap_round() {
    let mut b = LogBuffer::default();
    b.push(entries(30));
    b.set_query("needle"); // lines 0, 10, 20; marked: the last
    assert_eq!(b.current_index(), Some(2));
    assert_eq!(b.next_match(), Some(0), "after the last comes the first");
    assert_eq!(b.summary().as_deref(), Some("1 of 3"));
    assert_eq!(b.previous_match(), Some(20));
    assert_eq!(b.previous_match(), Some(10));
}

#[test]
fn lines_that_arrive_while_a_search_is_on_are_searched_and_dropped_matches_go() {
    let mut b = LogBuffer::with_capacity(20);
    b.push(entries(20));
    b.set_query("needle");
    assert_eq!(b.matches().len(), 2);
    b.push(entries(2)); // line 20 is a match; nothing is trimmed yet (capacity + a tenth)
    assert_eq!(b.matches().len(), 3);
    b.push(entries(30));
    assert!(
        b.matches().iter().all(|m| b.index_of(m.id).is_some()),
        "no match points at a dropped line"
    );
    assert!(b.current_match().is_some());
}

#[test]
fn ansi_codes_become_runs_and_strip_cleanly() {
    let runs = ansi_runs("\u{1b}[31mred\u{1b}[0m plain \u{1b}[1;32mbold green\u{1b}[0m\u{1b}[2K");
    assert_eq!(runs.len(), 3);
    assert_eq!(
        runs[0],
        AnsiRun {
            text: "red".into(),
            colour: Some(AnsiColour::Red),
            bold: false
        }
    );
    assert_eq!(runs[1].colour, None);
    assert!(runs[2].bold && runs[2].colour == Some(AnsiColour::Green));
    assert_eq!(ansi_strip("\u{1b}[31mred\u{1b}[0m plain"), "red plain");
    assert_eq!(ansi_strip("no codes"), "no codes");
}

#[test]
fn a_row_is_time_service_then_text_and_hits_move_onto_it() {
    let e = LogEntry::new("WARN slow query")
        .at("03:26:50.000")
        .from_service("web");
    let hit = MatchRef {
        id: 0,
        start: 5,
        end: 9,
    };
    let r = row_text(&e, "WARN slow query", true, false, &[hit]);
    assert_eq!(r.text, "03:26:50.000  web | WARN slow query");
    assert_eq!(&r.text[r.time.clone().unwrap()], "03:26:50.000");
    assert_eq!(&r.text[r.source.clone().unwrap()], "web |");
    assert_eq!(&r.text[r.hits[0].clone()], "slow");
    let r = row_text(&e, "WARN slow query", false, false, &[]);
    assert_eq!(
        r.text, "web | WARN slow query",
        "Time off leaves the time out"
    );
}

#[test]
fn export_writes_the_selection_or_everything() {
    let mut b = LogBuffer::default();
    b.push([
        LogEntry::new("a").at("t1"),
        LogEntry::new("\u{1b}[31mb\u{1b}[0m").at("t2"),
        LogEntry::new("c"),
    ]);
    let none = BTreeSet::new();
    assert_eq!(b.export_text(&none, true, true, None), "t1  a\nt2  b\nc");
    assert_eq!(b.export_text(&none, true, false, None), "a\nb\nc");
    let sel: BTreeSet<u64> = [1].into();
    assert_eq!(b.export_text(&sel, true, true, None), "t2  b");
    assert_eq!(b.export_text(&sel, false, false, None), "a\nb\nc");
}

// ---- drawn

struct Host {
    state: Entity<LogViewState>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(LogToolbar::new("logs", &self.state))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(LogView::new("logs", &self.state)),
            )
    }
}

fn setup(
    cx: &mut TestAppContext,
    lines: usize,
) -> (
    Entity<Host>,
    &mut VisualTestContext,
    Rc<RefCell<Vec<LogEvent>>>,
) {
    test_id::enable();
    cx.update(|app| {
        app.set_global(Theme::new(Appearance::Light));
    });
    let events = Rc::new(RefCell::new(Vec::new()));
    let ev = events.clone();
    let (host, vcx) = cx.add_window_view(move |window, cx| {
        gpui_base::init(cx);
        let state = cx.new(|cx| LogViewState::new(window, cx));
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        let sink = ev.clone();
        cx.subscribe(&state, move |_, _, e: &LogEvent, _| {
            sink.borrow_mut().push(e.clone())
        })
        .detach();
        state.update(cx, |s, cx| {
            s.set_stream(StreamState::Streaming, cx);
            s.push(entries(lines), cx);
        });
        Host { state }
    });
    vcx.simulate_resize(size(px(1100.0), px(500.0)));
    vcx.run_until_parked();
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
    let window = vcx.update(|w, _| w.window_handle().window_id().as_u64());
    test_id::clear_window(window);
    vcx.update(|w, _| w.refresh());
    vcx.run_until_parked();
}

fn state(host: &Entity<Host>, vcx: &mut VisualTestContext) -> Entity<LogViewState> {
    host.read_with(vcx, |h, _| h.state.clone())
}

#[gpui::test]
fn a_hundred_thousand_lines_draw_only_the_rows_in_view(cx: &mut TestAppContext) {
    let (host, vcx, _) = setup(cx, 100_000);
    redraw(vcx);
    let rows = test_id::snapshot()
        .into_iter()
        .filter(|e| e.id.starts_with("logs-row-"))
        .map(|e| e.id)
        .collect::<BTreeSet<_>>();
    assert!(
        !rows.is_empty() && rows.len() < 120,
        "{} rows drawn",
        rows.len()
    );
    let st = state(&host, vcx);
    assert_eq!(st.read_with(vcx, |s, _| s.line_count()), 100_000);
    assert!(st.read_with(vcx, |s, _| s.is_following()));
    // Following: the newest line is the one at the bottom.
    assert!(
        rows.contains("logs-row-99999"),
        "the last line is drawn: {:?}",
        rows.iter().next_back()
    );
}

#[gpui::test]
fn following_sticks_to_the_bottom_until_the_person_scrolls_up(cx: &mut TestAppContext) {
    let (host, vcx, events) = setup(cx, 2000);
    redraw(vcx);
    let st = state(&host, vcx);
    // New lines keep the end in view.
    st.update(vcx, |s, cx| s.push(entries(50), cx));
    redraw(vcx);
    assert!(bounds("logs-row-2049").is_some(), "the newest line follows");
    // The wheel up: follow goes off and the page is told.
    vcx.simulate_event(gpui::ScrollEvent {
        position: point(px(500.0), px(300.0)),
        delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(300.0))),
        ..Default::default()
    });
    redraw(vcx);
    assert!(
        !st.read_with(vcx, |s, _| s.is_following()),
        "scrolling up pauses follow"
    );
    assert!(events.borrow().contains(&LogEvent::FollowChanged(false)));
    // While paused, new lines are counted, not shown.
    let before = st.read_with(vcx, |s, _| s.new_lines_while_paused());
    st.update(vcx, |s, cx| s.push(entries(7), cx));
    assert_eq!(
        st.read_with(vcx, |s, _| s.new_lines_while_paused()),
        before + 7
    );
    redraw(vcx);
    assert!(
        bounds("logs-new-lines").is_some(),
        "the footer says how many new lines there are"
    );
    // Follow: back to the end, the count resets.
    vcx.simulate_click(centre("logs-follow"), Modifiers::none());
    redraw(vcx);
    assert!(st.read_with(vcx, |s, _| s.is_following()));
    assert_eq!(st.read_with(vcx, |s, _| s.new_lines_while_paused()), 0);
    assert!(bounds("logs-row-2056").is_some());
}

#[gpui::test]
fn search_moves_the_mark_and_scrolls_to_it(cx: &mut TestAppContext) {
    let (host, vcx, events) = setup(cx, 3000);
    redraw(vcx);
    let st = state(&host, vcx);
    st.update(vcx, |s, cx| s.set_search("needle", cx));
    assert_eq!(
        st.read_with(vcx, |s, _| s.search_summary()),
        Some("300 of 300".into())
    );
    assert!(events.borrow().contains(&LogEvent::SearchChanged));
    for _ in 0..299 {
        st.update(vcx, |s, cx| s.previous_match(cx));
    }
    assert_eq!(
        st.read_with(vcx, |s, _| s.search_summary()),
        Some("1 of 300".into())
    );
    redraw(vcx);
    let top = st.read_with(vcx, |s, _| s.list_state().logical_scroll_top());
    assert!(
        bounds("logs-row-0").is_some(),
        "the first match (line 0) is scrolled into view; top = {top:?}"
    );
    assert!(
        !st.read_with(vcx, |s, _| s.is_following()),
        "looking at a match leaves the end"
    );
    st.update(vcx, |s, cx| s.next_match(cx));
    redraw(vcx);
    assert!(bounds("logs-row-10").is_some(), "next: line 10");
}

#[gpui::test]
fn the_search_field_drives_the_search(cx: &mut TestAppContext) {
    let (host, vcx, _) = setup(cx, 200);
    redraw(vcx);
    let st = state(&host, vcx);
    vcx.simulate_click(centre("logs-search"), Modifiers::none());
    vcx.simulate_input("hay");
    redraw(vcx);
    assert_eq!(st.read_with(vcx, |s, _| s.match_count()), 180);
    vcx.simulate_keystrokes("enter");
    assert_eq!(
        st.read_with(vcx, |s, _| s.search_summary()),
        Some("1 of 180".into()),
        "Enter goes to the next match"
    );
}

#[gpui::test]
fn click_ctrl_click_and_shift_click_select_lines_and_copy_writes_them(cx: &mut TestAppContext) {
    let (host, vcx, events) = setup(cx, 60);
    redraw(vcx);
    let st = state(&host, vcx);
    // The bottom rows are in view (following).
    vcx.simulate_click(centre("logs-row-55"), Modifiers::none());
    vcx.simulate_click(
        centre("logs-row-57"),
        Modifiers {
            shift: true,
            ..Modifiers::none()
        },
    );
    redraw(vcx);
    assert_eq!(
        st.read_with(vcx, |s, _| s
            .selection()
            .iter()
            .copied()
            .collect::<Vec<_>>()),
        vec![55, 56, 57]
    );
    let secondary = Modifiers::control();
    vcx.simulate_click(centre("logs-row-56"), secondary);
    assert_eq!(
        st.read_with(vcx, |s, _| s
            .selection()
            .iter()
            .copied()
            .collect::<Vec<_>>()),
        vec![55, 57]
    );
    st.update(vcx, |s, cx| s.copy(cx));
    assert_eq!(
        vcx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("line 55 hay\nline 57 hay")
    );
    assert!(events.borrow().contains(&LogEvent::Copied));
    // With nothing selected, Copy writes every line.
    st.update(vcx, |s, cx| {
        s.clear_selection(cx);
        s.copy(cx)
    });
    let all = vcx.read_from_clipboard().and_then(|c| c.text()).unwrap();
    assert_eq!(all.lines().count(), 60);
}

#[gpui::test]
fn wrap_text_size_and_switches_change_the_view_and_tell_the_page(cx: &mut TestAppContext) {
    let (host, vcx, events) = setup(cx, 20);
    let st = state(&host, vcx);
    st.update(vcx, |s, cx| s.set_text_size(40.0, cx));
    assert_eq!(
        st.read_with(vcx, |s, _| s.text_size()),
        24.0,
        "clamped to 24"
    );
    st.update(vcx, |s, cx| {
        s.actual_size(cx);
        s.smaller(cx);
    });
    assert_eq!(st.read_with(vcx, |s, _| s.text_size()), 11.0);
    redraw(vcx);
    vcx.simulate_click(centre("logs-wrap"), Modifiers::none());
    assert!(!st.read_with(vcx, |s, _| s.wraps()));
    vcx.simulate_click(centre("logs-time"), Modifiers::none());
    assert!(!st.read_with(vcx, |s, _| s.shows_timestamps()));
    vcx.simulate_click(centre("logs-colours"), Modifiers::none());
    assert!(st.read_with(vcx, |s, _| s.renders_colours()));
    assert!(
        events
            .borrow()
            .iter()
            .filter(|e| **e == LogEvent::ViewChanged)
            .count()
            >= 5
    );
}

#[gpui::test]
fn the_toolbar_asks_the_page_to_save_and_clear_and_reconnect(cx: &mut TestAppContext) {
    let (host, vcx, events) = setup(cx, 3);
    redraw(vcx);
    let st = state(&host, vcx);
    vcx.simulate_click(centre("logs-save"), Modifiers::none());
    assert!(events.borrow().contains(&LogEvent::SaveRequested(
        "line 0 needle\nline 1 hay\nline 2 hay".into()
    )));
    vcx.simulate_click(centre("logs-clear"), Modifiers::none());
    assert!(events.borrow().contains(&LogEvent::ClearRequested));
    st.update(vcx, |s, cx| s.set_stream(StreamState::Ended, cx));
    redraw(vcx);
    assert!(bounds("logs-ended-note").is_some());
    vcx.simulate_click(centre("logs-reconnect"), Modifiers::none());
    assert!(events.borrow().contains(&LogEvent::ReconnectRequested));
}

#[gpui::test]
fn empty_and_error_states_say_so(cx: &mut TestAppContext) {
    let (host, vcx, _) = setup(cx, 0);
    redraw(vcx);
    assert!(bounds("logs-empty").is_some(), "no lines: the empty state");
    let st = state(&host, vcx);
    st.update(vcx, |s, cx| {
        s.set_stream(StreamState::Failed("Docker is not answering".into()), cx)
    });
    redraw(vcx);
    assert!(bounds("logs-error").is_some() && bounds("logs-empty").is_none());
    // Copy, Save and Clear are off without lines: a click does nothing.
    let (host, vcx, events) = setup(cx, 0);
    let _ = host;
    redraw(vcx);
    vcx.simulate_click(centre("logs-save"), Modifiers::none());
    assert!(events.borrow().is_empty());
}

#[gpui::test]
fn a_project_filters_lines_by_service_and_the_older_lines_note_appears(cx: &mut TestAppContext) {
    let (host, vcx, _) = setup(cx, 0);
    let st = state(&host, vcx);
    st.update(vcx, |s, cx| {
        s.push(
            (0..30).map(|i| LogEntry::new(format!("l{i}")).from_service(["web", "db"][i % 2])),
            cx,
        );
    });
    assert_eq!(
        st.read_with(vcx, |s, _| s.members().to_vec()),
        vec!["web", "db"]
    );
    st.update(vcx, |s, cx| s.set_service_filter(Some("db".into()), cx));
    assert_eq!(st.read_with(vcx, |s, _| s.shown_count()), 15);
    st.update(vcx, |s, cx| {
        s.push(
            [
                LogEntry::new("new web").from_service("web"),
                LogEntry::new("new db").from_service("db"),
            ],
            cx,
        )
    });
    assert_eq!(st.read_with(vcx, |s, _| s.shown_count()), 16);
    assert_eq!(
        st.read_with(vcx, |s, _| s.export_text(false).lines().count()),
        16
    );
    st.update(vcx, |s, cx| s.set_service_filter(None, cx));
    assert_eq!(st.read_with(vcx, |s, _| s.shown_count()), 32);
}

fn said(id: &str) -> String {
    test_id::snapshot()
        .into_iter()
        .rev()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is not drawn"))
        .text
}

/// The four switches of the Logs bar are icons with no words on them: each says what it does and whether it is on, in its accessible
/// label (the ids table's text), and the bar's icon-only controls all have tooltip words (the audit of `tooltip.rs`).
#[gpui::test]
fn case_tip_03_the_logs_switches_say_what_they_do_and_whether_they_are_on(cx: &mut TestAppContext) {
    crate::tooltip::audit_icon_only(true);
    let (host, vcx, _events) = setup(cx, 20);
    let window = vcx.update(|w, _| w.window_handle().window_id().as_u64());
    assert_eq!(
        crate::tooltip::icon_only_without_tip(window),
        Vec::<String>::new(),
        "every icon-only control of the Logs bar has tooltip words"
    );
    crate::tooltip::audit_icon_only(false);
    assert_eq!(said("logs-follow"), "Follow new lines: on");
    assert_eq!(said("logs-time"), "Timestamps: on");
    assert_eq!(said("logs-wrap"), "Wrap long lines: on");
    assert_eq!(said("logs-colours"), "Colours: off");
    let st = state(&host, vcx);
    vcx.simulate_click(centre("logs-follow"), Modifiers::none());
    redraw(vcx);
    assert!(!st.read_with(vcx, |s, _| s.is_following()));
    assert_eq!(said("logs-follow"), "Follow new lines: off");
    vcx.simulate_click(centre("logs-follow"), Modifiers::none());
    redraw(vcx);
    assert_eq!(said("logs-follow"), "Follow new lines: on");
}
