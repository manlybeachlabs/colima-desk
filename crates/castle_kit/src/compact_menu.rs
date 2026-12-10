// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! A compact menu in the look of a native Mac menu: 13 pt words, a check on the left, rows 22 pt high, the row under the pointer or
//! the keys in the accent fill with white ink, no fade (a native menu snaps: the caller draws it with no fade wrapper, P12). Mac twin: the `Menu { Button … }` of the add button
//! (`ChatBarView.swift:163-176`), the queue "…" (`FloatingParts.swift:134-145`) and the strip's Show All Tabs (`StripView.swift:297-310`).
//! The caller owns what is open, the cursor and what a pick does; this draws.

use crate::floating::FloatingSurfaceExt as _;
use crate::{icon, text_style, Theme};
use castle_tokens::{color, TextStyle};
use gpui::{div, prelude::*, px, App, ElementId, SharedString, Window};
use std::rc::Rc;

/// The measures of the compact menu.
pub mod metrics {
    /// The words (`TextStyle::Body`, 13 pt).
    pub const TYPE: f32 = 13.0;
    pub const ROW_HEIGHT: f32 = 22.0;
    /// Padding round the rows.
    pub const PADDING: f32 = 5.0;
    pub const PANEL_RADIUS: f32 = 10.0;
    pub const ROW_RADIUS: f32 = 5.0;
    /// The column for the check, on the left of every row.
    pub const CHECK_COLUMN: f32 = 16.0;
    pub const ICON: f32 = 13.0;
}

/// One row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompactItem {
    pub title: SharedString,
    /// An icon in front of the title (the add menu's rows).
    pub icon: Option<&'static str>,
    /// The check on the left.
    pub checked: bool,
    /// A quiet word after the title, at the right (a tab's state).
    pub detail: Option<SharedString>,
    /// Drawn in tertiary ink, never lit, and a press on it does nothing (an entry that needs Claude Code).
    pub disabled: bool,
    /// A hairline above the row (a native menu's separator).
    pub separator_before: bool,
    /// The letter the menu names for this row (`KitMenuEntry.letter` of the Mac); else it is taken from the words (KEY-69).
    pub letter: Option<char>,
    /// A destructive row takes D (a second one X) when no letter is named.
    pub destructive: bool,
}

impl CompactItem {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    /// An icon in front of the title (the Git tools menu, CF-M3).
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn separator_before(mut self, on: bool) -> Self {
        self.separator_before = on;
        self
    }

    /// Names the letter that chooses this row (KEY-69).
    pub fn letter(mut self, letter: char) -> Self {
        self.letter = Some(letter);
        self
    }

    /// A destructive row: D, else X, unless a letter is named.
    pub fn destructive(mut self, on: bool) -> Self {
        self.destructive = on;
        self
    }
}

/// KEY-69, the Mac's `KitMenuLetters.assign`: one upper-case ASCII letter (or none) per row, same order. A named letter wins; then a
/// destructive row takes D (a second one X); then the first letter of the first word, of a later word, then any letter of the words,
/// each letter once. A menu of fewer than two rows has none, and a disabled row has none.
#[allow(clippy::needless_range_loop)]
pub fn assign_letters(items: &[CompactItem]) -> Vec<Option<char>> {
    let mut out = vec![None; items.len()];
    if items.len() < 2 {
        return out;
    }
    let mut taken: Vec<char> = Vec::new();
    let mut give = |out: &mut Vec<Option<char>>, i: usize, c: Option<char>| -> bool {
        let Some(c) = c
            .map(|c| c.to_ascii_uppercase())
            .filter(|c| c.is_ascii_alphabetic())
        else {
            return false;
        };
        if taken.contains(&c) {
            return false;
        }
        taken.push(c);
        out[i] = Some(c);
        true
    };
    for (i, it) in items.iter().enumerate().filter(|(_, it)| !it.disabled) {
        if let Some(c) = it.letter {
            give(&mut out, i, Some(c));
        }
    }
    for (i, _) in items
        .iter()
        .enumerate()
        .filter(|(_, it)| !it.disabled && it.destructive)
    {
        if out[i].is_none() && !give(&mut out, i, Some('D')) {
            give(&mut out, i, Some('X'));
        }
    }
    let words: Vec<Vec<String>> = items
        .iter()
        .map(|it| {
            it.title
                .to_ascii_uppercase()
                .split(|c: char| !c.is_ascii_alphabetic())
                .filter(|w| !w.is_empty())
                .map(str::to_string)
                .collect()
        })
        .collect();
    let open = |out: &Vec<Option<char>>, i: usize| {
        out[i].is_none() && !items[i].disabled && !words[i].is_empty()
    };
    for i in 0..items.len() {
        if open(&out, i) {
            give(&mut out, i, words[i][0].chars().next());
        }
    }
    for i in 0..items.len() {
        if open(&out, i) {
            for w in words[i].iter().skip(1) {
                if give(&mut out, i, w.chars().next()) {
                    break;
                }
            }
        }
    }
    for i in 0..items.len() {
        if open(&out, i) {
            for c in words[i].concat().chars() {
                if give(&mut out, i, Some(c)) {
                    break;
                }
            }
        }
    }
    out
}

/// The row a plain key chooses: a letter that a row owns, or a digit 1 to 9 for the choosable row at that place. A key with ⌘, ⌃ or ⌥ chooses
/// nothing (it does what it always did, so Ctrl+C still copies), nor does a menu of fewer than two rows, nor a disabled row.
pub fn letter_pick(key: &str, command_like: bool, items: &[CompactItem]) -> Option<usize> {
    if command_like || items.len() < 2 || key.chars().count() != 1 {
        return None;
    }
    let c = key.chars().next()?;
    if let Some(d) = c.to_digit(10).filter(|d| (1..=9).contains(d)) {
        // Digits count the rows that can be chosen (a section name is not one).
        return items
            .iter()
            .enumerate()
            .filter(|(_, it)| !it.disabled)
            .nth(d as usize - 1)
            .map(|(i, _)| i);
    }
    let c = c.to_ascii_uppercase();
    c.is_ascii_alphabetic()
        .then(|| assign_letters(items).iter().position(|l| *l == Some(c)))
        .flatten()
}

thread_local! {
    /// The rows of the compact menu drawn last: an open menu is the one on screen, so its key handler (`compact_key`, which only
    /// knows the row count) finds the letters here. Like the Mac, where the open menu answers whatever menu it is.
    static OPEN_ROWS: std::cell::RefCell<Vec<CompactItem>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Called with the row that was clicked or that the pointer came onto.
pub type RowHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// The menu. `cursor` is the lit row when no row has the keyboard (a picture, or a caller that draws the pointer's row itself).
/// Every choosable row is a keyboard stop: with the menu in a [`crate::Popover`] (which puts the keyboard into it when it opens), Down
/// and Up move between the rows, Return or Space picks the row that has the keyboard, a row's letter or a digit picks it too, and
/// Escape is the popover's. The row that has the keyboard (or is under the pointer) is the lit one.
#[allow(clippy::too_many_arguments)] // the menu, its two answers, and the window and app a keyboard stop needs
pub fn compact_menu(
    id: impl Into<ElementId>,
    items: &[CompactItem],
    cursor: Option<usize>,
    theme: &Theme,
    on_pick: RowHandler,
    on_hover: RowHandler,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Stateful<gpui::Div> {
    compact_menu_with(
        id, items, cursor, theme, on_pick, on_hover, None, window, cx,
    )
}

/// Called when the pointer leaves the whole menu: a native menu lights no row then.
pub type LeaveHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Sets whether the keys or the pointer are in the menu, and redraws only when that changed.
fn set_engaged(state: &gpui::Entity<bool>, on: bool, cx: &mut App) {
    state.update(cx, |now, cx| {
        if *now != on {
            *now = on;
            cx.notify();
        }
    });
}

/// The id the keyboard focus of the row `i` is registered under: the row's own test id (`linux.menu.<title>`) and `-focus`, so a flow's
/// `expectFocused linux.menu.every-second` finds it (see [`crate::test_id`]).
fn row_focus_key(item: &CompactItem) -> SharedString {
    SharedString::from(format!("{}-focus", crate::test_id::menu_id(&item.title)))
}

/// The menu, and `on_leave` for the pointer leaving it (P13: the lit row goes out, as in a native menu).
#[allow(clippy::too_many_arguments)] // the menu, its three answers, and the window and app a keyboard stop needs
pub fn compact_menu_with(
    id: impl Into<ElementId>,
    items: &[CompactItem],
    cursor: Option<usize>,
    theme: &Theme,
    on_pick: RowHandler,
    on_hover: RowHandler,
    on_leave: Option<LeaveHandler>,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Stateful<gpui::Div> {
    let id: ElementId = id.into();
    OPEN_ROWS.with(|r| *r.borrow_mut() = items.to_vec());
    let letters = assign_letters(items);
    // Whether the keys or the pointer are in the menu: a row that has the keyboard is lit only then, so a menu opened by a click
    // lights nothing until the pointer or a key moves in it (as a native menu), and one opened from a Tab stop lights its first row.
    let engaged = window.use_keyed_state(ElementId::from((id.clone(), "engaged")), cx, |_, cx| {
        crate::keyboard_navigation::is_navigating(cx)
    });
    let engaged_now = *engaged.read(cx);
    let handles: Vec<Option<gpui::FocusHandle>> = items
        .iter()
        .map(|it| {
            (!it.disabled)
                .then(|| crate::focus_ring::keyed_focus_handle(row_focus_key(it), window, cx))
        })
        .collect();
    let focused_row = handles
        .iter()
        .position(|h| h.as_ref().is_some_and(|h| h.is_focused(window)));
    let lit_row = match focused_row {
        Some(row) => engaged_now.then_some(row),
        None => cursor,
    };
    let mut menu = div()
        .id(id.clone())
        .debug_selector(|| format!("{id}"))
        // Floating glass when on (RUI-GLASS0), else the opaque floating surface.
        .floating_surface(theme, metrics::PANEL_RADIUS)
        .p(px(metrics::PADDING))
        .flex()
        .flex_col()
        .occlude();
    {
        // A letter or a digit picks its row, from whichever row has the keyboard.
        let (rows, pick) = (items.to_vec(), on_pick.clone());
        let engaged = engaged.clone();
        menu = menu.on_key_down(move |e, window, cx| {
            set_engaged(&engaged, true, cx);
            let k = &e.keystroke;
            if let Some(row) =
                letter_pick(&k.key, crate::key_chord::command_like(&k.modifiers), &rows)
            {
                pick(row, window, cx);
                cx.stop_propagation();
            }
        });
    }
    {
        let engaged = engaged.clone();
        menu = menu.on_hover(move |over, window, cx| {
            if !*over {
                set_engaged(&engaged, false, cx);
                if let Some(leave) = &on_leave {
                    leave(window, cx)
                }
            }
        });
    }
    for (i, item) in items.iter().enumerate() {
        let lit = lit_row == Some(i) && !item.disabled;
        // A lit row is accent with white ink in both appearances; the others read as ink and secondary ink.
        let (ink, quiet) = if lit {
            (gpui::white(), gpui::white().opacity(0.8))
        } else if item.disabled {
            (theme.color(&color::TEXT3), theme.color(&color::TEXT3))
        } else {
            (theme.color(&color::TEXT), theme.color(&color::TEXT2))
        };
        if item.separator_before && i > 0 {
            menu = menu.child(
                div()
                    .h(px(crate::pixel::hairline(crate::pixel::current_scale())))
                    .mx(px(castle_tokens::metrics::S4))
                    .my(px(castle_tokens::metrics::S4))
                    .flex_none()
                    .bg(theme.color(&color::SEP)),
            );
        }
        let disabled = item.disabled;
        let (pick, hover, press) = (on_pick.clone(), on_hover.clone(), on_pick.clone());
        let (hover_handle, hover_engaged) = (handles[i].clone(), engaged.clone());
        let mut row = text_style(
            div().id(SharedString::from(format!("{id}-{i}"))),
            TextStyle::Body,
        )
        .debug_selector(|| format!("{id}-{i}"))
        .h(px(metrics::ROW_HEIGHT))
        .flex_none()
        .px(px(4.0))
        .gap(px(6.0))
        .flex()
        .items_center()
        .rounded(px(metrics::ROW_RADIUS))
        .cursor_default()
        .text_size(px(metrics::TYPE))
        .text_color(ink)
        .when(lit, |d| d.bg(theme.color(&color::ACCENT_FILL)))
        .on_click(move |_, window, cx| {
            if !disabled {
                pick(i, window, cx)
            }
        })
        .on_hover(move |over, window, cx| {
            if *over && !disabled {
                // The pointer moves the keyboard to the row, so the keys go on from where it is.
                if let Some(h) = &hover_handle {
                    h.focus(window, cx);
                }
                set_engaged(&hover_engaged, true, cx);
                hover(i, window, cx)
            }
        });
        if let Some(handle) = &handles[i] {
            // Return or Space on the row picks it, once: on the press, before GPUI's own click (the same as the target chip's rows).
            row = crate::focus_ring::focus_stop(row, handle).capture_key_down(
                move |e, window, cx| {
                    if matches!(e.keystroke.key.as_str(), "enter" | "space")
                        && !e.keystroke.modifiers.modified()
                    {
                        press(i, window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                },
            );
        }
        row = row.child(
            div()
                .w(px(metrics::CHECK_COLUMN))
                .flex_none()
                .flex()
                .justify_center()
                .when(item.checked, |d| d.child(icon("check", 12.0, ink))),
        );
        if let Some(name) = item.icon {
            row = row.child(icon(name, metrics::ICON, ink));
        }
        row = row
            .child(div().min_w(px(0.0)).truncate().child(item.title.clone()))
            .child(div().flex_1().min_w(px(12.0)));
        if let Some(detail) = &item.detail {
            row = row.child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .pr(px(4.0))
                    .text_color(quiet)
                    .child(detail.clone()),
            );
        }
        if let Some(letter) = letters[i] {
            // KEY-69: one letter at the right edge of the row.
            row = row.child(
                div()
                    .flex_none()
                    .w(px(12.0))
                    .flex()
                    .justify_end()
                    .text_color(quiet)
                    .child(letter.to_string())
                    .debug_selector(|| format!("{id}-{i}-letter")),
            );
        }
        // The id a scenario presses the row by (`linux.menu.<slug>`), as for the kit's choice menu.
        menu = menu.child(
            crate::test_id::TestIdExt::test_id(row, crate::test_id::menu_id(&item.title))
                .text(item.title.clone())
                .enabled(!item.disabled),
        );
    }
    menu
}

/// The row after `from` in `step` direction (`1` down, `-1` up), wrapping; with none lit, down starts at the first and up at the last.
pub fn step_cursor(from: Option<usize>, step: isize, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match from {
        Some(at) => (at as isize + step).rem_euclid(len as isize) as usize,
        None if step > 0 => 0,
        None => len - 1,
    })
}

/// A key in an open compact menu: arrows, Return, Esc, and (KEY-69) the row's letter or a digit 1 to 9 for the choosable row at that place.
/// Same answers as the choice menu's, so the two menus feel the same; Esc is eaten by the menu. The letters are those of the menu on
/// screen (it has `len` rows), see [`assign_letters`].
pub fn compact_key(
    key: &str,
    command_like: bool,
    len: usize,
    cursor: Option<usize>,
) -> crate::choice_menu::MenuKey {
    let key_row = OPEN_ROWS.with(|r| {
        let rows = r.borrow();
        if rows.len() == len {
            letter_pick(key, command_like, &rows)
        } else {
            None
        }
    });
    match key_row {
        Some(row) => crate::choice_menu::MenuKey::Pick(row),
        None => crate::choice_menu::menu_key(key, command_like, len, cursor, |_| None),
    }
}

/// The compact menu grown in on the floating transition and out on the exit spring (see [`crate::choice_menu::grow_menu`]).
pub fn grow_compact(
    menu: impl IntoElement,
    key: impl Into<gpui::ElementId>,
    open: bool,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> Option<gpui::AnyElement> {
    crate::choice_menu::grow_menu(menu, key, open, true, window, cx)
}

/// The first half of a menu that stays on screen while it leaves (KIT-M2) for a caller that builds the menu itself: `now` is what
/// the menu shows while it is open (`None` once closed). The last `Some` is kept under `key`; the answer is what to draw and whether
/// the menu is open. `None` when it was never opened or has finished leaving. Finish with [`grow_kept`] under the same `key`.
pub fn keep_menu<T: Clone + 'static>(
    key: impl Into<gpui::ElementId>,
    now: Option<T>,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> Option<(T, bool)> {
    let key: gpui::ElementId = key.into();
    let held = window.use_keyed_state(gpui::ElementId::from((key, "held")), cx, |_, _| None::<T>);
    let open = now.is_some();
    if let Some(value) = now {
        held.update(cx, |h, _| *h = Some(value));
    }
    held.read(cx).clone().map(|v| (v, open))
}

/// The second half: grows `menu` in while `open` and out on the exit spring after; forgets the kept value once it has gone.
pub fn grow_kept<T: Clone + 'static>(
    menu: impl IntoElement,
    key: impl Into<gpui::ElementId>,
    open: bool,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> Option<gpui::AnyElement> {
    let key: gpui::ElementId = key.into();
    let grown = grow_compact(menu, key.clone(), open, window, cx);
    if grown.is_none() {
        let held =
            window.use_keyed_state(gpui::ElementId::from((key, "held")), cx, |_, _| None::<T>);
        held.update(cx, |h, _| *h = None);
    }
    grown
}

/// A compact menu that stays on screen while it leaves (KIT-M2). `now` is what the menu shows while it is open (`None` once the
/// owner closed it); the last `Some` is kept under `key` and drawn again, with `open = false`, until the exit spring is done.
/// `build` makes the menu from that value. Gives the value (to place the menu by it) and the grown menu; `None` once the menu has
/// gone, so the caller can `?` out of it.
pub fn grow_compact_held<T: Clone + 'static, M: IntoElement>(
    key: impl Into<gpui::ElementId>,
    now: Option<T>,
    build: impl FnOnce(T) -> M,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> Option<(T, gpui::AnyElement)> {
    let key: gpui::ElementId = key.into();
    let held = window.use_keyed_state(gpui::ElementId::from((key.clone(), "held")), cx, |_, _| {
        None::<T>
    });
    let open = now.is_some();
    if let Some(value) = now {
        held.update(cx, |h, _| *h = Some(value));
    }
    let value = held.read(cx).clone()?;
    let grown = grow_compact(build(value.clone()), key, open, window, cx);
    if grown.is_none() {
        held.update(cx, |h, _| *h = None);
    }
    grown.map(|g| (value, g))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Window;

    #[test]
    fn an_item_can_carry_an_icon() {
        assert_eq!(
            CompactItem::new("Copy link").icon("link").icon,
            Some("link")
        );
    }

    use crate::theme::Theme;
    use castle_tokens::Appearance;
    use gpui::{point, Modifiers, Render, TestAppContext};
    use std::cell::RefCell;

    /// A menu the test opens and closes through `open`.
    struct Held {
        open: bool,
    }

    impl Render for Held {
        fn render(
            &mut self,
            window: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let menu = grow_compact_held(
                "held",
                self.open.then_some(1u8),
                |_| div().debug_selector(|| "held-menu".to_string()).child("x"),
                window,
                cx,
            );
            div().size_full().children(menu.map(|(_, m)| m))
        }
    }

    /// KIT-M2: a menu that was closed is still drawn while it leaves, and gone when the exit spring is done.
    #[gpui::test]
    fn a_held_menu_stays_while_it_leaves_and_goes_after(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
        let (view, vcx) = cx.add_window_view(|_, _| Held { open: true });
        vcx.run_until_parked();
        assert!(vcx.debug_bounds("held-menu").is_some(), "open: drawn");
        // Let it finish growing in (the springs run on the real clock).
        for _ in 0..6 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            vcx.update(|w, _| w.refresh());
            vcx.run_until_parked();
        }
        view.update(vcx, |v, cx| {
            v.open = false;
            cx.notify();
        });
        vcx.run_until_parked();
        assert!(
            vcx.debug_bounds("held-menu").is_some(),
            "just closed: still drawn while it leaves"
        );
        for _ in 0..8 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            vcx.update(|w, _| w.refresh());
            vcx.run_until_parked();
        }
        assert!(
            vcx.debug_bounds("held-menu").is_none(),
            "the exit is over: gone"
        );
    }

    struct Host(Rc<RefCell<Vec<String>>>);

    impl Render for Host {
        fn render(
            &mut self,
            window: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let theme = *cx.global::<Theme>();
            let items = [CompactItem::new("One"), CompactItem::new("Two")];
            let (a, b) = (self.0.clone(), self.0.clone());
            let hover: RowHandler =
                Rc::new(move |i, _, _| a.borrow_mut().push(format!("hover {i}")));
            let leave: LeaveHandler = Rc::new(move |_, _| b.borrow_mut().push("leave".to_string()));
            div()
                .size_full()
                .child(
                    div()
                        .absolute()
                        .left(px(100.0))
                        .top(px(100.0))
                        .child(compact_menu_with(
                            "m",
                            &items,
                            None,
                            &theme,
                            Rc::new(|_, _, _| {}),
                            hover,
                            Some(leave),
                            window,
                            cx,
                        )),
                )
        }
    }

    #[gpui::test]
    fn the_pointer_leaving_the_menu_is_told_once_and_moving_between_rows_is_not_leaving(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
        let log = Rc::new(RefCell::new(Vec::new()));
        let l = log.clone();
        let (_view, vcx) = cx.add_window_view(move |_, _| Host(l));
        let (one, two) = (
            vcx.debug_bounds("m-0").unwrap(),
            vcx.debug_bounds("m-1").unwrap(),
        );
        vcx.simulate_mouse_move(one.center(), None, Modifiers::default());
        vcx.simulate_mouse_move(two.center(), None, Modifiers::default());
        assert!(
            !log.borrow().iter().any(|e| e == "leave"),
            "between rows is still inside: {:?}",
            log.borrow()
        );
        assert!(log.borrow().iter().any(|e| e == "hover 1"));
        vcx.simulate_mouse_move(point(px(900.0), px(600.0)), None, Modifiers::default());
        assert_eq!(
            log.borrow().iter().filter(|e| *e == "leave").count(),
            1,
            "{:?}",
            log.borrow()
        );
    }

    fn organize() -> Vec<CompactItem> {
        vec![
            CompactItem::new("Open the board"),
            CompactItem::new("Select sessions").letter('S'),
            CompactItem::new("New section").letter('N'),
            CompactItem::new("Add project").letter('A'),
        ]
    }

    /// KEY-69 (the Mac's MenuLettersTests): named letters win, the rest take the first free letter of their words.
    #[test]
    fn letters_follow_the_mac_rule() {
        assert_eq!(
            assign_letters(&organize()),
            vec![Some('O'), Some('S'), Some('N'), Some('A')]
        );
        let items = vec![
            CompactItem::new("Rename"),
            CompactItem::new("Remove"),
            CompactItem::new("Delete").destructive(true),
        ];
        let l = assign_letters(&items);
        assert_eq!((l[0], l[2]), (Some('R'), Some('D')));
        assert!(l[1].is_some() && l[1] != Some('R'));
        assert_eq!(
            assign_letters(&[CompactItem::new("Only")]),
            vec![None],
            "fewer than two rows: none"
        );
        let off = vec![
            CompactItem::new("Copy").disabled(true),
            CompactItem::new("Cut"),
        ];
        assert_eq!(
            assign_letters(&off),
            vec![None, Some('C')],
            "a disabled row has none"
        );
    }

    #[test]
    fn a_letter_or_digit_picks_and_a_command_key_does_not() {
        let rows = organize();
        assert_eq!(letter_pick("n", false, &rows), Some(2));
        assert_eq!(letter_pick("a", false, &rows), Some(3));
        assert_eq!(letter_pick("2", false, &rows), Some(1));
        assert_eq!(
            letter_pick("n", true, &rows),
            None,
            "Ctrl, Alt or Cmd held: the key keeps its job"
        );
        assert_eq!(letter_pick("z", false, &rows), None);
        assert_eq!(letter_pick("9", false, &rows), None);
        assert_eq!(letter_pick("nn", false, &rows), None);
    }

    /// KEY-69 end to end: the menu draws one letter at the right of each row and `compact_key` picks by it.
    #[gpui::test]
    fn the_open_menu_shows_its_letters_and_answers_them(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
        let (_view, vcx) = cx.add_window_view(|_, _| LetterHost);
        let one = vcx.debug_bounds("lm-0").unwrap();
        let letter = vcx
            .debug_bounds("lm-1-letter")
            .expect("a row shows its letter");
        assert!(
            letter.right() <= one.right() && letter.left() > one.center().x,
            "the letter sits at the right edge"
        );
        assert_eq!(
            compact_key("n", false, 4, None),
            crate::choice_menu::MenuKey::Pick(2)
        );
        assert_eq!(
            compact_key("n", true, 4, None),
            crate::choice_menu::MenuKey::Ignore
        );
        assert_eq!(
            compact_key("down", false, 4, None),
            crate::choice_menu::MenuKey::Move(Some(0))
        );
    }

    struct LetterHost;

    impl Render for LetterHost {
        fn render(
            &mut self,
            window: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let theme = *cx.global::<Theme>();
            div()
                .size_full()
                .child(
                    div()
                        .absolute()
                        .left(px(100.0))
                        .top(px(100.0))
                        .child(compact_menu(
                            "lm",
                            &organize(),
                            None,
                            &theme,
                            Rc::new(|_, _, _| {}),
                            Rc::new(|_, _, _| {}),
                            window,
                            cx,
                        )),
                )
        }
    }

    #[test]
    fn cursor_wraps_both_ways() {
        assert_eq!(step_cursor(None, 1, 3), Some(0));
        assert_eq!(step_cursor(None, -1, 3), Some(2));
        assert_eq!(step_cursor(Some(2), 1, 3), Some(0));
        assert_eq!(step_cursor(Some(0), -1, 3), Some(2));
        assert_eq!(step_cursor(None, 1, 0), None);
    }

    /// A real layout: rows are 22 pt apart and the panel is its rows and 5 pt of padding on each side (a native menu's size).
    #[gpui::test]
    fn rows_are_laid_out_at_the_native_menu_size(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
        let (_view, vcx) = cx.add_window_view(|_, _| Host(Rc::new(RefCell::new(Vec::new()))));
        let (menu, one, two) = (
            vcx.debug_bounds("m").unwrap(),
            vcx.debug_bounds("m-0").unwrap(),
            vcx.debug_bounds("m-1").unwrap(),
        );
        assert_eq!(f32::from(one.size.height), 22.0);
        assert_eq!(f32::from(two.top() - one.top()), 22.0);
        let tall = f32::from(menu.size.height);
        assert!(
            (tall - 54.0).abs() <= 1.0,
            "two rows and 5 pt of padding on each side (plus the hairline): {tall}"
        );
        assert!(
            f32::from(one.left() - menu.left()) >= 5.0 && f32::from(one.left() - menu.left()) < 6.0,
            "rows start after the padding"
        );
    }

    struct Probe;
    impl gpui::Render for Probe {
        fn render(
            &mut self,
            window: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let items = vec![
                CompactItem::new("For 30 minutes".to_string()),
                CompactItem::new("Until tomorrow 08:00".to_string()),
            ];
            compact_menu_with(
                "probe-compact",
                &items,
                None,
                &Theme::new(castle_tokens::Appearance::Light),
                Rc::new(|_, _, _| {}),
                Rc::new(|_, _, _| {}),
                None,
                window,
                cx,
            )
        }
    }

    /// A row of a pop-up menu is in the ids table as `linux.menu.<slug>` (the Do not disturb choices are pressed by it).
    #[gpui::test]
    fn a_pop_up_row_is_in_the_ids_table(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::new(castle_tokens::Appearance::Light)));
        crate::test_id::enable();
        let (_, cx) = cx.add_window_view(|_, _| Probe);
        cx.simulate_resize(gpui::size(px(600.0), px(500.0)));
        cx.run_until_parked();
        let all = crate::test_id::snapshot();
        let row = all
            .iter()
            .find(|e| e.id == "linux.menu.for-30-minutes")
            .expect("the row is named by its title");
        assert!(row.w > 0.0 && row.enabled && row.text == "For 30 minutes");
    }

    /// Draws a few frames (the popover places the keyboard on the frame after it opens).
    fn settle(vcx: &mut gpui::VisualTestContext, view: &gpui::Entity<Opener>) {
        for _ in 0..4 {
            std::thread::sleep(std::time::Duration::from_millis(30));
            view.update(vcx, |_, cx| cx.notify());
            vcx.simulate_resize(gpui::size(px(600.0), px(500.0)));
            vcx.run_until_parked();
        }
    }

    /// A button that opens a popover with a three-row compact menu, and what the menu did.
    struct Opener {
        open: Rc<std::cell::Cell<bool>>,
        picked: Rc<RefCell<Vec<usize>>>,
    }

    impl Render for Opener {
        fn render(
            &mut self,
            window: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let theme = *cx.global::<Theme>();
            let items = [
                CompactItem::new("Every Second"),
                CompactItem::new("Every 2 Seconds"),
                CompactItem::new("Every 5 Seconds"),
            ];
            let (open, picked) = (self.open.clone(), self.picked.clone());
            let menu = compact_menu(
                "fm",
                &items,
                None,
                &theme,
                Rc::new(move |i, _, _| {
                    picked.borrow_mut().push(i);
                    open.set(false)
                }),
                Rc::new(|_, _, _| {}),
                window,
                cx,
            );
            let close = self.open.clone();
            let popover = crate::popover::Popover::new("fp", self.open.get())
                .on_close(move |_, _, _| close.set(false))
                .padding(0.0)
                .content(menu)
                .build(&theme, window, cx);
            let handle = crate::focus_ring::keyed_focus_handle("opener-focus", window, cx);
            div().size_full().child(
                div()
                    .relative()
                    .w(px(80.0))
                    .h(px(24.0))
                    .child(crate::focus_ring::focus_stop(
                        div().id("opener").size_full(),
                        &handle,
                    ))
                    .children(popover),
            )
        }
    }

    /// R2: the keyboard goes into an open menu (its first row has it), Down and Up move between the rows, Return picks the row that has
    /// the keyboard, a row's letter picks it, and Escape closes the menu and gives the keyboard back to the button.
    #[gpui::test]
    fn an_open_menu_takes_the_keyboard_and_gives_it_back(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Theme::new(Appearance::Light));
            crate::test_id::enable();
            crate::keyboard_navigation::install(cx);
        });
        let (open, picked) = (
            Rc::new(std::cell::Cell::new(false)),
            Rc::new(RefCell::new(Vec::new())),
        );
        let (o, p) = (open.clone(), picked.clone());
        let (view, vcx) = cx.add_window_view(move |_, _| Opener { open: o, picked: p });
        vcx.run_until_parked();
        vcx.simulate_keystrokes("tab");
        let button = vcx
            .update(|w, cx| w.focused(cx))
            .expect("Tab reaches the button");
        let on_row = |vcx: &mut gpui::VisualTestContext, title: &str| {
            let id = crate::test_id::menu_id(title);
            vcx.update(|w, _| {
                crate::test_id::registered_focus(&id).is_some_and(|f| f.is_focused(w))
            })
        };
        open.set(true);
        settle(vcx, &view);
        assert!(
            on_row(vcx, "Every Second"),
            "the menu took the keyboard on its first row"
        );
        vcx.simulate_keystrokes("down");
        assert!(on_row(vcx, "Every 2 Seconds"), "Down moved to the next row");
        vcx.simulate_keystrokes("down");
        vcx.simulate_keystrokes("up");
        assert!(on_row(vcx, "Every 2 Seconds"), "Up moved back");
        vcx.simulate_keystrokes("escape");
        assert!(!open.get(), "Escape closed it");
        settle(vcx, &view);
        assert_eq!(
            vcx.update(|w, cx| w.focused(cx)),
            Some(button.clone()),
            "the keyboard is back on the button"
        );
        open.set(true);
        settle(vcx, &view);
        vcx.simulate_keystrokes("down down enter");
        assert_eq!(*picked.borrow(), vec![2], "Return picked the third row");
        settle(vcx, &view);
        open.set(true);
        settle(vcx, &view);
        vcx.simulate_keystrokes("space");
        assert_eq!(
            picked.borrow().last(),
            Some(&0),
            "Space picked the row that had the keyboard"
        );
    }
}
