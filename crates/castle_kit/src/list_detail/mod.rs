// Colima Desk's own: written for castle_kit (MIT).
//! The list-and-detail page (KIT-005), after `Sources/CastleDesign/ListDetailPage.swift`: the list in a 352-point column, a hairline, and
//! the detail pane (a tab bar above the tab's content) that says "No Selection" until a row is chosen. The column keeps its width when
//! the window is resized; the detail takes the rest.
//!
//! Keys, with the focus in the list or on the tab bar: **Tab** moves from the list to the tab bar (when a detail is open) and **Shift+Tab**
//! or **Esc** back to the list; with the tab bar focused **Left** and **Right** change tab, **Home** and **End** go to the first and last;
//! **Ctrl+1** to **Ctrl+9** (**Cmd** on a Mac) pick a tab from anywhere on the page.
//!
//! Test ids for resource `containers`: `containers-list`, `containers-detail`, `containers-detail-empty`, `containers-tabs`,
//! `containers-tab-<tab id>`.

use crate::{
    test_id::TestIdExt as _, text_segmented_regular, text_style, TextSegment, ThemeExt as _,
};
use castle_tokens::{color, TextStyle};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, ElementId, Entity, EventEmitter, FocusHandle,
    IntoElement, SharedString, Window,
};
use std::rc::Rc;

/// The list column's width (`ListDetailPage.listWidth`).
pub const LIST_WIDTH: f32 = 352.0;

/// The list column's width as drawn: the design's, times the text scale (a desktop whose text is bigger than the design's needs the room
/// for the same words), to a whole point.
pub fn list_width() -> f32 {
    castle_tokens::scaled(LIST_WIDTH).round()
}
/// The tab bar's band over the detail.
pub const TAB_BAND: f32 = 44.0;
/// Empty detail words.
pub const NO_SELECTION: &str = "No Selection";

/// One tab of the detail: its id (`info`, `logs`) and its title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailTab {
    pub id: SharedString,
    pub title: SharedString,
}

impl DetailTab {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
        }
    }
}

/// What the page hears from the list-and-detail layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListDetailEvent {
    /// The chosen tab changed (a press, an arrow, Ctrl+digit): its index.
    TabChanged(usize),
}

/// Keeps a page's chosen tab (its state) and the tab bar's ([`ListDetailState`]) in step, without a loop. Both change: the bar when a
/// person presses a key or a tab, the page's state when its reducer moves the tab. Each tells the other, and the two messages can cross:
/// a key sets the bar to 3 (and queues `TabChanged(3)`), a deferred action of the page runs before that event is heard and, seeing the
/// bar differ from its own state (2), sets the bar back to 2 (and queues `TabChanged(2)`). Both events are then heard, each undoes the
/// other, and the window spins forever (the freeze of `keys-containers-tabs` on Linux). So: the bar is only moved when the page's state
/// moved since the two last agreed ([`TabSync::follow`]), and an event is answered with the bar's tab now, not the one the event
/// carries ([`TabSync::heard`]), so every event that waits says the same thing.
#[derive(Debug, Default)]
pub struct TabSync {
    agreed: usize,
}

impl TabSync {
    pub fn new() -> Self {
        Self::default()
    }

    /// The bar's `TabChanged` was heard: the tab the page's state should take (`state_tab`: its index now), or `None` when it has it
    /// already. The bar's own tab is read, not the event's, so a stale event asks for nothing different from the latest one.
    pub fn heard(
        &mut self,
        bar: &Entity<ListDetailState>,
        state_tab: usize,
        cx: &App,
    ) -> Option<usize> {
        let now = bar.read(cx).tab();
        self.agreed = now;
        (now != state_tab).then_some(now)
    }

    /// The page's state may have moved: the bar follows it, but only when the state's tab changed since they last agreed. A tab the bar
    /// got from a person and the page has not heard yet is left alone.
    pub fn follow(&mut self, bar: &Entity<ListDetailState>, state_tab: usize, cx: &mut App) {
        if state_tab == self.agreed {
            return;
        }
        self.agreed = state_tab;
        if bar.read(cx).tab() != state_tab {
            bar.update(cx, |s, cx| s.set_tab(state_tab, cx));
        }
    }
}

/// The tab chosen and the handles that say where the keyboard is. The page makes one with `cx.new(ListDetailState::new)`.
pub struct ListDetailState {
    tab: usize,
    pub(crate) tabs_focus: FocusHandle,
    list_focus: Option<FocusHandle>,
}

impl EventEmitter<ListDetailEvent> for ListDetailState {}

impl ListDetailState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            tab: 0,
            tabs_focus: cx.focus_handle(),
            list_focus: None,
        }
    }
    pub fn tab(&self) -> usize {
        self.tab
    }
    pub fn set_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            cx.emit(ListDetailEvent::TabChanged(tab));
        }
        cx.notify();
    }
    /// The list's focus handle (the table's `TableState::focus_handle`), so Shift+Tab and Esc can return to it.
    pub fn set_list_focus(&mut self, handle: FocusHandle) {
        self.list_focus = Some(handle);
    }
    pub fn tabs_focus_handle(&self) -> &FocusHandle {
        &self.tabs_focus
    }
}

/// The next tab for a key on the tab bar: Left, Right, Home, End. `None` for any other key.
pub fn tab_after_key(key: &str, current: usize, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    match key {
        "left" => Some(current.saturating_sub(1)),
        "right" => Some((current + 1).min(count - 1)),
        "home" => Some(0),
        "end" => Some(count - 1),
        _ => None,
    }
}

/// The tab a Ctrl+digit picks (`"1"` is the first); `None` for a digit with no tab.
pub fn tab_for_digit(key: &str, count: usize) -> Option<usize> {
    let n: usize = key.parse().ok()?;
    (n >= 1 && n <= count.min(9)).then(|| n - 1)
}

/// One tab's width in the bar (the Swift segmented control in the toolbar, `containers.selected`: 73 pt a tab) and the track's padding.
const TAB_WIDTH: f32 = 73.0;
const TAB_INSET: f32 = 4.0;

/// How wide `tab_bar` is for `count` tabs, in points (each segment is the same width): what a toolbar keeps free for it.
pub fn tab_bar_width(count: usize) -> f32 {
    TAB_WIDTH * count as f32 + 2.0 * TAB_INSET
}

/// The tab bar as one element: put it in the pane (the default of [`ListDetail`]) or hand it to `PageToolbar::tabs` (the Swift app's
/// place for it, centred over the detail in the toolbar row). Ids `<id>-tabs` and `<id>-tab-<tab id>`.
pub fn tab_bar(
    id: &str,
    state: &Entity<ListDetailState>,
    tabs: &[DetailTab],
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme();
    let (chosen, tabs_focus) = {
        let s = state.read(cx);
        (
            s.tab.min(tabs.len().saturating_sub(1)),
            s.tabs_focus.clone(),
        )
    };
    let titles: Vec<TextSegment> = tabs
        .iter()
        .map(|t| TextSegment::new(t.title.to_string()).test_id(format!("{id}-tab-{}", t.id)))
        .collect();
    let pick_state = state.clone();
    let bar = text_segmented_regular(
        ElementId::from(SharedString::from(format!("{id}-tabs"))),
        &titles,
        chosen,
        false,
        &theme,
        window,
        cx,
        Rc::new(move |ix, window, cx| {
            pick_state.update(cx, |s, cx| {
                // The keyboard stays where it is when it is already in the bar (the segmented control's own stop): pulling it out to
                // the frame around it left Left and Right with nobody to hear them (q2 N5).
                if !s.tabs_focus.contains_focused(window, cx) {
                    window.focus(&s.tabs_focus, cx);
                }
                s.set_tab(ix, cx);
            });
        }),
    );
    let key_state = state.clone();
    let count = tabs.len();
    div()
        .id(ElementId::from(SharedString::from(format!(
            "{id}-tabs-focus"
        ))))
        .track_focus(&tabs_focus)
        // The arrows are taken here, before the segmented control's own (which wraps round): the detail's tabs stop at the ends, and a
        // click that left the keyboard on this frame has its arrows too.
        .capture_key_down(move |ev, _window, cx| {
            if ev.keystroke.modifiers.modified() {
                return;
            }
            let tab = key_state.read(cx).tab;
            if let Some(ix) = tab_after_key(ev.keystroke.key.as_str(), tab, count) {
                key_state.update(cx, |s, cx| s.set_tab(ix, cx));
                cx.stop_propagation();
            }
        })
        .flex()
        .w(px(tab_bar_width(tabs.len())))
        // In a narrow toolbar the segments get narrower rather than run over the buttons after them.
        .flex_shrink(1.0)
        .min_w_0()
        .child(bar)
        .test_id(format!("{id}-tabs"))
        .into_any_element()
}

/// The layout. `ListDetail::new("containers", &state).list(table).detail(Some(pane)).tabs(tabs)`: pass `None` as the detail when nothing is
/// selected (the pane says "No Selection" and has no tab bar).
#[derive(IntoElement)]
pub struct ListDetail {
    id: SharedString,
    state: Entity<ListDetailState>,
    list: Option<AnyElement>,
    detail: Option<AnyElement>,
    tabs: Vec<DetailTab>,
    list_width: f32,
    empty: SharedString,
    tabs_in_pane: bool,
    wide_list: bool,
}

impl ListDetail {
    pub fn new(id: impl Into<SharedString>, state: &Entity<ListDetailState>) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            list: None,
            detail: None,
            tabs: Vec::new(),
            list_width: list_width(),
            empty: SharedString::from(NO_SELECTION),
            tabs_in_pane: true,
            wide_list: false,
        }
    }
    /// The list column's content (a search row and a [`Table`](crate::table::Table), say).
    pub fn list(mut self, list: impl IntoElement) -> Self {
        self.list = Some(list.into_any_element());
        self
    }
    /// The detail's content for the chosen tab; `None` when nothing is selected.
    pub fn detail(mut self, detail: Option<impl IntoElement>) -> Self {
        self.detail = detail.map(|d| d.into_any_element());
        self
    }
    /// The tabs of the detail. With none, the detail has no tab bar.
    pub fn tabs(mut self, tabs: impl IntoIterator<Item = DetailTab>) -> Self {
        self.tabs = tabs.into_iter().collect();
        self
    }
    /// Draws the tab bar over the detail (default). A page that puts it in its toolbar row (`PageToolbar::tabs`) turns this off.
    pub fn tabs_in_pane(mut self, on: bool) -> Self {
        self.tabs_in_pane = on;
        self
    }
    pub fn list_width(mut self, points: f32) -> Self {
        self.list_width = points;
        self
    }
    /// The detail shows nothing (no selection): the list takes the room and the detail keeps a narrow band for its line, so names are
    /// not cut beside an empty pane (r07 M5). Off by default; a selection gives the detail its room back.
    pub fn wide_list(mut self, on: bool) -> Self {
        self.wide_list = on;
        self
    }
    /// The words of the empty detail (default "No Selection").
    pub fn empty_text(mut self, text: impl Into<SharedString>) -> Self {
        self.empty = text.into();
        self
    }
}

impl RenderOnce for ListDetail {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let ListDetail {
            id,
            state,
            list,
            detail,
            tabs,
            list_width,
            empty,
            tabs_in_pane,
            wide_list,
        } = self;
        let has_detail = detail.is_some();
        let wide = wide_list;
        let count = tabs.len();

        let pane: AnyElement = match detail {
            Some(content) => {
                let mut pane = div().size_full().flex().flex_col().min_w_0();
                if count > 0 && tabs_in_pane {
                    let bar = tab_bar(&id, &state, &tabs, window, cx);
                    pane = pane.child(
                        div()
                            .flex_none()
                            .h(px(TAB_BAND))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(bar),
                    );
                }
                pane.child(div().flex_1().min_h_0().child(content))
                    .into_any_element()
            }
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p(px(castle_tokens::size::PAGE_MARGIN))
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT2))
                        .text_center()
                        .child(empty.clone())
                        .test_id(format!("{id}-detail-empty"))
                        .text(empty),
                )
                .into_any_element(),
        };

        let key_state = state.clone();
        div()
            .id(ElementId::from(SharedString::from(format!("{id}-page"))))
            .size_full()
            .flex()
            .flex_row()
            .on_key_down(move |ev, window, cx| {
                let m = ev.keystroke.modifiers;
                let key = ev.keystroke.key.as_str();
                let (tab, tabs_focused, in_tabs, list_focus, tabs_focus) = {
                    let s = key_state.read(cx);
                    (
                        s.tab,
                        s.tabs_focus.is_focused(window),
                        s.tabs_focus.contains_focused(window, cx),
                        s.list_focus.clone(),
                        s.tabs_focus.clone(),
                    )
                };
                // Ctrl+digit picks a detail tab only while the tab bar has the keyboard. Anywhere else in the page (the list) it is the
                // shell's page chord (spec-shell S61), so it must reach the shell (q3 R1).
                if in_tabs && (m.control || m.platform) && !m.shift {
                    if let Some(ix) = tab_for_digit(key, count) {
                        key_state.update(cx, |s, cx| s.set_tab(ix, cx));
                        cx.stop_propagation();
                        return;
                    }
                }
                if tabs_focused {
                    if let Some(ix) = tab_after_key(key, tab, count) {
                        key_state.update(cx, |s, cx| s.set_tab(ix, cx));
                        cx.stop_propagation();
                        return;
                    }
                    if key == "escape" || (key == "tab" && m.shift) || key == "down" {
                        if let Some(l) = list_focus {
                            window.focus(&l, cx);
                            cx.stop_propagation();
                        }
                        return;
                    }
                }
                if key == "tab" && !m.shift && has_detail && count > 0 && !tabs_focused {
                    window.focus(&tabs_focus, cx);
                    cx.stop_propagation();
                }
            })
            .child({
                // Nothing selected: the list takes the room and the empty detail keeps a narrow band for its line, so names are not cut
                // beside an empty pane (r07 M5). A selection gives the detail its room back.
                let column = div().h_full().flex().flex_col().overflow_hidden();
                let column = if wide {
                    column.flex_1().min_w(px(list_width))
                } else {
                    column.flex_none().w(px(list_width))
                };
                column.children(list).test_id(format!("{id}-list"))
            })
            .child(
                div()
                    .flex_none()
                    .w(px(castle_tokens::size::HAIRLINE))
                    .h_full()
                    .bg(theme.color(&color::SEP)),
            )
            .child({
                let pane_box = div().min_w_0().h_full();
                let pane_box = if wide {
                    pane_box.flex_none().w(px(EMPTY_DETAIL_WIDTH))
                } else {
                    pane_box.flex_1()
                };
                pane_box.child(pane).test_id(format!("{id}-detail"))
            })
    }
}

/// The width of the detail while nothing is selected (r07 M5): room for its one line, the rest goes to the list.
pub const EMPTY_DETAIL_WIDTH: f32 = 280.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{test_id, Theme};
    use castle_tokens::Appearance;
    use gpui::{point, px, size, Modifiers, Render, TestAppContext, VisualTestContext};

    struct Host {
        state: Entity<ListDetailState>,
        open: bool,
        wide: bool,
        list_focus: FocusHandle,
    }
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            ListDetail::new("c", &self.state)
                .list(
                    div()
                        .id("the-list")
                        .size_full()
                        .track_focus(&self.list_focus)
                        .child("list"),
                )
                .detail(self.open.then(|| div().child("detail")))
                .wide_list(self.wide)
                .tabs(["Info", "Logs", "Terminal"].map(|t| DetailTab::new(t.to_lowercase(), t)))
        }
    }

    fn setup(cx: &mut TestAppContext) -> (Entity<Host>, &mut VisualTestContext) {
        test_id::enable();
        cx.update(|app| app.set_global(Theme::new(Appearance::Light)));
        let (host, vcx) = cx.add_window_view(|_, cx| {
            let state = cx.new(ListDetailState::new);
            let list_focus = cx.focus_handle();
            state.update(cx, |s, _| s.set_list_focus(list_focus.clone()));
            Host {
                state,
                open: true,
                wide: false,
                list_focus,
            }
        });
        vcx.simulate_resize(size(px(900.0), px(500.0)));
        vcx.run_until_parked();
        (host, vcx)
    }

    fn bounds(id: &str) -> Option<(f32, f32, f32, f32)> {
        test_id::snapshot()
            .into_iter()
            .rev()
            .find(|e| e.id == id)
            .map(|e| (e.x, e.y, e.w, e.h))
    }

    fn redraw(vcx: &mut VisualTestContext) {
        vcx.run_until_parked();
        let w = vcx.update(|w, _| w.window_handle().window_id().as_u64());
        test_id::clear_window(w);
        vcx.update(|w, _| w.refresh());
        vcx.run_until_parked();
    }

    fn tab_of(host: &Entity<Host>, vcx: &mut VisualTestContext) -> usize {
        host.read_with(vcx, |h, cx| h.state.read(cx).tab())
    }

    #[gpui::test]
    fn the_list_keeps_its_width_and_the_detail_takes_the_rest(cx: &mut TestAppContext) {
        let (_host, vcx) = setup(cx);
        let (_, _, w, _) = bounds("c-list").unwrap();
        assert_eq!(w, LIST_WIDTH);
        vcx.simulate_resize(size(px(1400.0), px(500.0)));
        redraw(vcx);
        assert_eq!(
            bounds("c-list").unwrap().2,
            LIST_WIDTH,
            "a wider window gives the detail the room"
        );
        let (x, _, dw, _) = bounds("c-detail").unwrap();
        assert!((x + dw - 1400.0).abs() < 1.5);
    }

    #[gpui::test]
    fn nothing_selected_closes_the_detail(cx: &mut TestAppContext) {
        let (host, vcx) = setup(cx);
        assert!(bounds("c-tab-info").is_some());
        assert!(bounds("c-detail-empty").is_none());
        host.update(vcx, |h, cx| {
            h.open = false;
            cx.notify();
        });
        redraw(vcx);
        assert!(
            bounds("c-tab-info").is_none(),
            "no tab bar without a detail"
        );
        assert!(bounds("c-detail-empty").is_some());
    }

    #[gpui::test]
    fn with_nothing_selected_the_list_takes_the_room(cx: &mut TestAppContext) {
        let (host, vcx) = setup(cx);
        vcx.simulate_resize(size(px(1400.0), px(500.0)));
        host.update(vcx, |h, cx| {
            h.open = false;
            h.wide = true;
            cx.notify();
        });
        redraw(vcx);
        let (_, _, lw, _) = bounds("c-list").unwrap();
        let (_, _, dw, _) = bounds("c-detail").unwrap();
        assert_eq!(dw, EMPTY_DETAIL_WIDTH);
        assert!(lw > LIST_WIDTH + 400.0, "{lw}");
        // A selection gives the detail its room back.
        host.update(vcx, |h, cx| {
            h.open = true;
            h.wide = false;
            cx.notify();
        });
        redraw(vcx);
        assert_eq!(bounds("c-list").unwrap().2, LIST_WIDTH);
    }

    #[gpui::test]
    fn the_keyboard_moves_between_list_and_tabs(cx: &mut TestAppContext) {
        let (host, vcx) = setup(cx);
        // A tab press picks the tab.
        let (x, y, w, h) = bounds("c-tab-logs").unwrap();
        vcx.simulate_click(
            point(px(x + w / 2.0), px(y + h / 2.0)),
            Modifiers::default(),
        );
        redraw(vcx);
        assert_eq!(tab_of(&host, vcx), 1);
        // The press left the keyboard on the tab bar: arrows change tab.
        vcx.simulate_keystrokes("right");
        assert_eq!(tab_of(&host, vcx), 2);
        vcx.simulate_keystrokes("right");
        assert_eq!(tab_of(&host, vcx), 2, "stops at the last");
        vcx.simulate_keystrokes("home");
        assert_eq!(tab_of(&host, vcx), 0);
        // Ctrl+number on the tab bar.
        vcx.simulate_keystrokes("ctrl-3");
        assert_eq!(tab_of(&host, vcx), 2);
        vcx.simulate_keystrokes("ctrl-1");
        assert_eq!(tab_of(&host, vcx), 0);
        // From the list, Ctrl+number is the shell's page chord: the tab stays (q3 R1).
        let list = host.read_with(vcx, |h, _| h.list_focus.clone());
        vcx.update(|w, cx| w.focus(&list, cx));
        vcx.simulate_keystrokes("ctrl-3");
        assert_eq!(tab_of(&host, vcx), 0, "the list leaves Ctrl+3 to the shell");
        // Tab from the list goes to the tab bar; escape comes back to the list.
        let list_focus = host.read_with(vcx, |h, _| h.list_focus.clone());
        vcx.update(|w, cx| w.focus(&list_focus, cx));
        let on_tabs = |vcx: &mut VisualTestContext, host: &Entity<Host>| {
            let f = host.read_with(vcx, |h, cx| h.state.read(cx).tabs_focus.clone());
            vcx.update(|w, _| f.is_focused(w))
        };
        assert!(!on_tabs(vcx, &host));
        vcx.simulate_keystrokes("tab");
        assert!(on_tabs(vcx, &host), "Tab goes to the tab bar");
        vcx.simulate_keystrokes("escape");
        assert!(!on_tabs(vcx, &host), "Esc goes back to the list");
        assert!(vcx.update(|w, _| list_focus.is_focused(w)));
    }

    /// A page that keeps its own tab (`state_tab`) and the bar's in step, the way every page with a tab bar does. `naive` is the old
    /// two-way sync (each side copies the other's tab at once); otherwise it uses [`TabSync`]. `events` counts what the bar told it, and
    /// it stops answering after 200, so a loop ends the test instead of hanging it.
    struct Page {
        bar: Entity<ListDetailState>,
        sync: TabSync,
        state_tab: usize,
        events: usize,
        naive: bool,
    }
    impl Page {
        fn new(naive: bool, cx: &mut Context<Self>) -> Self {
            let bar = cx.new(ListDetailState::new);
            cx.subscribe(&bar, |this, _, ev: &ListDetailEvent, cx| {
                this.events += 1;
                if this.events > 200 {
                    return;
                }
                let ListDetailEvent::TabChanged(i) = ev;
                if this.naive {
                    if this.state_tab != *i {
                        this.state_tab = *i;
                        this.after(cx);
                    }
                } else if let Some(want) = this.sync.heard(&this.bar, this.state_tab, cx) {
                    this.state_tab = want;
                    this.after(cx);
                }
            })
            .detach();
            Page {
                bar,
                sync: TabSync::new(),
                state_tab: 0,
                events: 0,
                naive,
            }
        }
        /// What the page does after every action: the bar follows the state.
        fn after(&mut self, cx: &mut Context<Self>) {
            if self.naive {
                if self.bar.read(cx).tab() != self.state_tab {
                    let t = self.state_tab;
                    self.bar.update(cx, |s, cx| s.set_tab(t, cx));
                }
            } else {
                self.sync.follow(&self.bar, self.state_tab, cx);
            }
        }
    }

    /// A key moves the bar, and an action of the page that was deferred runs before the bar's event is heard (a new tab's view sends
    /// one as it appears).
    fn key_then_deferred_action(page: &Entity<Page>, cx: &mut TestAppContext, to: usize) {
        page.update(cx, |p, cx| {
            let bar = p.bar.clone();
            bar.update(cx, |s, cx| s.set_tab(to, cx));
            p.after(cx);
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn the_old_two_way_sync_never_settles_when_a_key_and_an_action_cross(cx: &mut TestAppContext) {
        let page = cx.new(|cx| Page::new(true, cx));
        key_then_deferred_action(&page, cx, 2);
        let events = page.read_with(cx, |p, _| p.events);
        assert!(events > 200, "the two undo each other: {events} events");
    }

    #[gpui::test]
    fn a_key_and_an_action_that_cross_settle_on_the_key(cx: &mut TestAppContext) {
        let page = cx.new(|cx| Page::new(false, cx));
        key_then_deferred_action(&page, cx, 2);
        page.read_with(cx, |p, cx| {
            assert!(p.events < 5, "{} events", p.events);
            assert_eq!(p.state_tab, 2, "the person's tab is the page's");
            assert_eq!(p.bar.read(cx).tab(), 2);
        });
    }

    #[gpui::test]
    fn a_tab_the_page_moves_reaches_the_bar_once(cx: &mut TestAppContext) {
        let page = cx.new(|cx| Page::new(false, cx));
        page.update(cx, |p, cx| {
            p.state_tab = 1;
            p.after(cx);
        });
        cx.run_until_parked();
        page.read_with(cx, |p, cx| {
            assert_eq!(p.bar.read(cx).tab(), 1);
            assert_eq!(p.state_tab, 1);
            assert!(p.events <= 1, "{} events", p.events);
        });
    }

    #[test]
    fn arrows_change_tab_and_stop_at_the_ends() {
        assert_eq!(tab_after_key("right", 0, 5), Some(1));
        assert_eq!(tab_after_key("right", 4, 5), Some(4));
        assert_eq!(tab_after_key("left", 0, 5), Some(0));
        assert_eq!(tab_after_key("home", 3, 5), Some(0));
        assert_eq!(tab_after_key("end", 0, 5), Some(4));
        assert_eq!(tab_after_key("x", 0, 5), None);
        assert_eq!(tab_after_key("left", 0, 0), None);
    }

    #[test]
    fn digits_pick_a_tab_that_exists() {
        assert_eq!(tab_for_digit("1", 5), Some(0));
        assert_eq!(tab_for_digit("5", 5), Some(4));
        assert_eq!(tab_for_digit("6", 5), None);
        assert_eq!(tab_for_digit("0", 5), None);
        assert_eq!(tab_for_digit("a", 5), None);
    }
}
