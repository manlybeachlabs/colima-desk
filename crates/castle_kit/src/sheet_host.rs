// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The sheet host and the order of sheets. Mac twin: `Sheet.swift` (`KitSheetQueue`, `kitSheetHost`). One sheet at a time; a second
//! request waits, or, only when the caller says it replaces, sets the open one aside (not ended: it returns, with its input, when the
//! replacing one ends). The host dims the window with a scrim, grows the sheet from the middle on the floating transition and takes
//! it out on the exit spring; nothing under it can be reached (clicks are eaten, Tab is trapped inside the sheet), and focus returns to
//! where it was when the last sheet leaves.

use crate::test_id::TestIdExt as _;
use crate::{animate_to, motion, transition::Transition, Theme};
use castle_tokens::{MotionLevel, Spring};
use gpui::{div, prelude::*, AnyElement, App, ElementId, FocusHandle, Hsla, Window};

/// What the queue did with a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    /// Nothing was open: it is shown now.
    Shown,
    /// The same sheet is already open or waiting: nothing changes.
    Joined,
    /// Another sheet is open: this one waits its turn.
    Queued,
    /// It replaced the open sheet, which is set aside.
    Replaced { set_aside: usize },
}

/// The order of sheets: a pure value. The owner keeps each sheet's own state and asks the queue only who is on top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetQueue<K: PartialEq + Clone> {
    current: Option<K>,
    set_aside: Vec<K>,
    waiting: Vec<K>,
}

impl<K: PartialEq + Clone> Default for SheetQueue<K> {
    fn default() -> Self {
        Self {
            current: None,
            set_aside: Vec::new(),
            waiting: Vec::new(),
        }
    }
}

impl<K: PartialEq + Clone> SheetQueue<K> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn current(&self) -> Option<&K> {
        self.current.as_ref()
    }
    pub fn contains(&self, kind: &K) -> bool {
        self.current.as_ref() == Some(kind)
            || self.set_aside.contains(kind)
            || self.waiting.contains(kind)
    }
    pub fn request(&mut self, kind: K, replacing: bool) -> Disposition {
        let Some(open) = self.current.clone() else {
            self.current = Some(kind);
            return Disposition::Shown;
        };
        if open == kind {
            return Disposition::Joined;
        }
        if replacing {
            self.set_aside.retain(|k| *k != kind);
            self.waiting.retain(|k| *k != kind);
            self.set_aside.push(open);
            self.current = Some(kind);
            return Disposition::Replaced {
                set_aside: self.set_aside.len(),
            };
        }
        if self.contains(&kind) {
            return Disposition::Joined;
        }
        self.waiting.push(kind);
        Disposition::Queued
    }
    /// Ends `kind` for good (answered, cancelled, done). Returns the sheet on top afterwards.
    pub fn end(&mut self, kind: &K) -> Option<&K> {
        self.set_aside.retain(|k| k != kind);
        self.waiting.retain(|k| k != kind);
        if self.current.as_ref() == Some(kind) {
            self.current = self
                .set_aside
                .pop()
                .or_else(|| (!self.waiting.is_empty()).then(|| self.waiting.remove(0)));
        }
        self.current.as_ref()
    }
}

/// The scrim over the window (`color::SCRIM`: `Theme.swift:98`; the window must stay readable behind a sheet).
pub fn scrim(theme: &Theme) -> Hsla {
    theme.color(&castle_tokens::color::SCRIM)
}

/// How far the sheet is in (0 gone, 1 in): the scrim follows it and the sheet grows with the floating transition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HostFrame {
    pub scrim_opacity: f32,
    pub sheet_opacity: f32,
    pub sheet_scale: f32,
}

/// The frame at `progress`, going `entering` or leaving. Leaving is opacity alone on the exit spring.
pub fn host_frame(progress: f32, entering: bool, level: MotionLevel) -> HostFrame {
    let f = if entering {
        Transition::Floating.frame(progress, level)
    } else {
        Transition::Floating.frame_out(progress, level)
    };
    HostFrame {
        scrim_opacity: progress.clamp(0.0, 1.0),
        sheet_opacity: f.opacity,
        sheet_scale: f.scale,
    }
}

/// Moves Tab inside `trap`: asks the window for the next (or previous) stop until focus is inside the sheet again (at most 64 asks,
/// the stops are a ring). Call it from the sheet's Tab handler after the window moved focus.
pub fn keep_focus_inside(trap: &FocusHandle, backwards: bool, window: &mut Window, cx: &mut App) {
    for _ in 0..64 {
        if trap.contains_focused(window, cx) {
            return;
        }
        if backwards {
            window.focus_prev(cx)
        } else {
            window.focus_next(cx)
        }
    }
}

/// Puts the keyboard inside the sheet when nothing in it has it yet: on its first Tab stop, else on the sheet's own frame. Called
/// once the sheet has drawn (its stops are known then).
pub fn place_focus(trap: &FocusHandle, window: &mut Window, cx: &mut App) {
    // A stop inside already has the keyboard (the panel's own frame having it does not count: it holds it only until the stops are known).
    if trap.contains_focused(window, cx) && !trap.is_focused(window) {
        return;
    }
    trap.focus(window, cx);
    window.focus_next(cx);
    if !trap.contains_focused(window, cx) {
        trap.focus(window, cx);
    }
}

/// Puts the keyboard on the first stop of a panel drawn by [`modal_keys`] with `key`, once, when its content arrives after the panel
/// opened (a sheet that first reads the Mac and then shows its fields). Call it on every frame the content is drawn.
pub fn focus_content_once(key: impl Into<ElementId>, window: &mut Window, cx: &mut App) {
    let key: ElementId = key.into();
    let done = window.use_keyed_state(
        ElementId::from((key.clone(), "content-placed")),
        cx,
        |_, _| false,
    );
    if *done.read(cx) {
        return;
    }
    done.update(cx, |d, _| *d = true);
    let trap = crate::focus_ring::keyed_focus_handle(ElementId::from((key, "trap")), window, cx);
    window.on_next_frame(move |window, cx| {
        trap.focus(window, cx);
        window.focus_next(cx);
        if !trap.contains_focused(window, cx) {
            trap.focus(window, cx);
        }
    });
}

/// The host. `current` is the sheet on top (`None` when none), `build` draws the sheet of a kind. The host keeps the last kind while
/// the sheet leaves, so it is drawn on the exit spring. Returns the overlay, or `None` when nothing shows. Put the result as the last
/// child of the window root (it fills it).
pub fn sheet_host<K: Clone + 'static>(
    key: impl Into<ElementId>,
    current: Option<K>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    build: impl Fn(&K, &mut Window, &mut App) -> AnyElement,
) -> Option<AnyElement> {
    let key: ElementId = key.into();
    let last = window.use_keyed_state(ElementId::from((key.clone(), "last")), cx, |_, _| None::<K>);
    if let Some(k) = &current {
        last.update(cx, |l, _| *l = Some(k.clone()));
    }
    let entering = current.is_some();
    let level = motion(cx);
    let spring = if entering {
        Spring::FloatingIn
    } else {
        Spring::Exit
    };
    // K-M7: focus goes back at once when the last sheet starts to leave (the Mac does it with the exit), not after the fade.
    if !entering && last.read(cx).is_some() {
        restore_focus(key.clone(), window, cx);
    }
    let progress = animate_to(
        ElementId::from((key.clone(), "progress")),
        0.0,
        if entering { 1.0 } else { 0.0 },
        spring,
        level.speed,
        window,
        cx,
    );
    if !entering && progress <= 0.001 {
        // The last sheet is gone: the keyboard goes back to where it was when the first one opened.
        if last.read(cx).is_some() {
            last.update(cx, |l, _| *l = None);
        }
        return None;
    }
    let kind = last.read(cx).clone()?;
    let frame = host_frame(progress, entering, level.effective());
    let sheet = build(&kind, window, cx);
    // Focus returns to where it was: remembered when the first sheet opens, restored when the last one is gone.
    let before = window.use_keyed_state(ElementId::from((key.clone(), "return-to")), cx, |_, _| {
        None::<FocusHandle>
    });
    if entering && before.read(cx).is_none() {
        let f = window.focused(cx);
        before.update(cx, |b, _| *b = f);
    }
    let trap =
        crate::focus_ring::keyed_focus_handle(ElementId::from((key.clone(), "trap")), window, cx);
    // The keyboard goes into the sheet when it opens: its own first focus (a field, Cancel) when it asked for one, else the first stop
    // of the sheet. Without it focus stays on the button that opened the sheet, Tab walks the page under the scrim and typing is lost.
    let placed = window.use_keyed_state(ElementId::from((key.clone(), "placed")), cx, |_, _| false);
    if entering && !*placed.read(cx) {
        placed.update(cx, |p, _| *p = true);
        let trap = trap.clone();
        window.on_next_frame(move |window, cx| place_focus(&trap, window, cx));
    } else if !entering && *placed.read(cx) {
        placed.update(cx, |p, _| *p = false);
    }
    let (next, prev) = (trap.clone(), trap.clone());
    // A leaving sheet lets clicks through to the window (`.allowsHitTesting(current != nil)`, K-M7).
    let scrim_alpha = scrim(theme).a * frame.scrim_opacity;
    Some(
        div()
            .id(ElementId::from((key, "host")))
            .track_focus(&trap)
            // Tab goes round the sheet's own stops and never out to the window under it.
            .on_action(
                move |_: &crate::keyboard_navigation::FocusNextStop, window, cx| {
                    window.focus_next(cx);
                    keep_focus_inside(&next, false, window, cx);
                    cx.stop_propagation();
                },
            )
            .on_action(
                move |_: &crate::keyboard_navigation::FocusPrevStop, window, cx| {
                    window.focus_prev(cx);
                    keep_focus_inside(&prev, true, window, cx);
                    cx.stop_propagation();
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .when(entering, |d| {
                d.occlude()
                    .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            })
            .flex()
            .items_center()
            .justify_center()
            .bg(Hsla {
                a: scrim(theme).a * frame.scrim_opacity,
                ..scrim(theme)
            })
            .child(crate::glide::glide_scaled(
                frame.sheet_scale,
                crate::popover::anchor::CENTER,
                0.0,
                0.0,
                div().relative().opacity(frame.sheet_opacity).child(sheet),
            ))
            // The ids table says how dark the scrim is drawn (`0.22` in light when the sheet is in), so a flow can tell a live window
            // that dims from one that does not (q2 N3).
            .test_id("sheet.scrim")
            .text(format!("{scrim_alpha:.2}"))
            .into_any_element(),
    )
}

/// Makes `el` (a panel that hangs over the window: the target picker, a menu) keyboard-modal while it is drawn: the keyboard goes into
/// it when it opens (its first Tab stop), Tab and Shift+Tab stay inside, Up and Down move between its stops, and where the keyboard
/// was is remembered (`arrows` is for a menu: a form's fields and sliders keep Up and Down). Call [`modal_closed`] with the same `key` on the frames where the panel is not drawn: that gives the keyboard
/// back. Escape and the choice itself are the panel owner's.
pub fn modal_keys(
    el: gpui::Stateful<gpui::Div>,
    key: impl Into<ElementId>,
    arrows: bool,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Stateful<gpui::Div> {
    let key: ElementId = key.into();
    let trap =
        crate::focus_ring::keyed_focus_handle(ElementId::from((key.clone(), "trap")), window, cx);
    let placed = window.use_keyed_state(ElementId::from((key.clone(), "placed")), cx, |_, _| false);
    // Element state lives only while it is used frame after frame: read where the keyboard was on every frame the panel is open.
    let before = window.use_keyed_state(ElementId::from((key, "return-to")), cx, |_, _| {
        None::<FocusHandle>
    });
    let _ = before.read(cx);
    if !*placed.read(cx) {
        placed.update(cx, |p, _| *p = true);
        let f = window.focused(cx);
        before.update(cx, |b, _| *b = f);
        // The panel itself has the keyboard from this frame (so Escape works at once); the first stop inside takes it when
        // the frame is drawn and the stops are known.
        trap.focus(window, cx);
        let first = trap.clone();
        // Once this frame has been drawn, so the panel's stops are known.
        window.defer(cx, move |window, cx| place_focus(&first, window, cx));
    }
    let (next, prev) = (trap.clone(), trap.clone());
    el.track_focus(&trap)
        .on_action(
            move |_: &crate::keyboard_navigation::FocusNextStop, window, cx| {
                window.focus_next(cx);
                keep_focus_inside(&next, false, window, cx);
                cx.stop_propagation();
            },
        )
        .on_action(
            move |_: &crate::keyboard_navigation::FocusPrevStop, window, cx| {
                window.focus_prev(cx);
                keep_focus_inside(&prev, true, window, cx);
                cx.stop_propagation();
            },
        )
        .on_key_down({
            let trap = trap.clone();
            move |e, window, cx| {
                if !arrows || e.keystroke.modifiers.modified() {
                    return;
                }
                match e.keystroke.key.as_str() {
                    "down" => {
                        window.focus_next(cx);
                        keep_focus_inside(&trap, false, window, cx);
                        cx.stop_propagation();
                    }
                    "up" => {
                        window.focus_prev(cx);
                        keep_focus_inside(&trap, true, window, cx);
                        cx.stop_propagation();
                    }
                    _ => {}
                }
            }
        })
}

/// The panel of [`modal_keys`] is not drawn: the keyboard goes back to where it was when the panel opened.
pub fn modal_closed(key: impl Into<ElementId>, window: &mut Window, cx: &mut App) {
    let key: ElementId = key.into();
    let placed = window.use_keyed_state(ElementId::from((key.clone(), "placed")), cx, |_, _| false);
    if *placed.read(cx) {
        placed.update(cx, |p, _| *p = false);
        restore_focus(key, window, cx);
    }
}

/// Gives focus back to where it was when the last sheet left (the host calls it itself when its sheet has gone).
pub fn restore_focus(key: impl Into<ElementId>, window: &mut Window, cx: &mut App) {
    let key: ElementId = key.into();
    let before = window.use_keyed_state(ElementId::from((key, "return-to")), cx, |_, _| {
        None::<FocusHandle>
    });
    if let Some(handle) = before.update(cx, |b, _| b.take()) {
        handle.focus(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use castle_tokens::Appearance;
    use gpui::px;

    #[test]
    fn one_at_a_time_and_a_second_waits() {
        let mut q = SheetQueue::new();
        assert_eq!(q.request("rename", false), Disposition::Shown);
        assert_eq!(q.request("rename", false), Disposition::Joined);
        assert_eq!(q.request("quit", false), Disposition::Queued);
        assert_eq!(q.request("quit", false), Disposition::Joined);
        assert_eq!(q.current(), Some(&"rename"));
        assert_eq!(
            q.end(&"rename"),
            Some(&"quit"),
            "the waiting sheet comes next"
        );
        assert_eq!(q.end(&"quit"), None);
    }

    #[test]
    fn a_replacing_request_sets_the_open_sheet_aside_and_it_returns() {
        let mut q = SheetQueue::new();
        q.request("settings", false);
        q.request("later", false);
        assert_eq!(
            q.request("bypass", true),
            Disposition::Replaced { set_aside: 1 }
        );
        assert_eq!(q.current(), Some(&"bypass"));
        assert!(q.contains(&"settings") && q.contains(&"later"));
        assert_eq!(
            q.end(&"bypass"),
            Some(&"settings"),
            "the set-aside one returns before the waiting one"
        );
        assert_eq!(q.end(&"settings"), Some(&"later"));
    }

    #[test]
    fn ending_a_sheet_that_is_not_on_top_just_removes_it() {
        let mut q = SheetQueue::new();
        q.request(1, false);
        q.request(2, false);
        q.request(3, false);
        assert_eq!(q.end(&2), Some(&1));
        assert_eq!(q.end(&1), Some(&3));
    }

    #[test]
    fn the_scrim_is_stronger_in_dark_and_the_leave_is_opacity_only() {
        assert!(scrim(&Theme::new(Appearance::Dark)).a > scrim(&Theme::new(Appearance::Light)).a);
        let coming = host_frame(0.0, true, MotionLevel::Normal);
        assert_eq!((coming.sheet_opacity, coming.sheet_scale), (0.0, 0.96));
        let leaving = host_frame(0.5, false, MotionLevel::Normal);
        assert_eq!((leaving.sheet_opacity, leaving.sheet_scale), (0.5, 1.0));
        let none = host_frame(0.5, true, MotionLevel::None);
        assert_eq!(none.sheet_scale, 1.0);
    }

    use gpui::{Context, Render, TestAppContext};
    use std::{cell::Cell, rc::Rc};

    /// A window with an outside Tab stop and a sheet host showing a sheet of two buttons.
    struct Rig {
        rescued: Rc<Cell<u32>>,
        outside: gpui::FocusHandle,
    }

    impl Render for Rig {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = *cx.global::<Theme>();
            let n = self.rescued.clone();
            let host = sheet_host("rig-host", Some(1u8), &theme, window, cx, move |_, _, _| {
                let n = n.clone();
                crate::Sheet::new("rig-sheet", "Rename", crate::SheetWidth::Form)
                    .focus(crate::SheetFocus::Cancel)
                    .buttons(vec![
                        crate::SheetButton::new(
                            "Cancel",
                            crate::SheetRole::Cancel,
                            move |_, _, _| n.set(n.get() + 1),
                        ),
                        crate::SheetButton::new("Rename", crate::SheetRole::Action, |_, _, _| {})
                            .default_button(true),
                    ])
                    .into_any_element()
            });
            div()
                .size_full()
                .keyboard_navigation()
                .child(crate::focus_stop(
                    div().id("outside").size(px(40.0)),
                    &self.outside,
                ))
                .children(host)
        }
    }
    use crate::keyboard_navigation::KeyboardNavigationRoot as _;

    #[gpui::test]
    fn tab_stays_inside_the_sheet_and_esc_answers_cancel(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Theme::new(Appearance::Light));
            crate::keyboard_navigation::install(cx);
        });
        let rescued = Rc::new(Cell::new(0));
        let r = rescued.clone();
        let (view, vcx) = cx.add_window_view(move |_, cx| Rig {
            rescued: r,
            outside: cx.focus_handle(),
        });
        vcx.run_until_parked();
        let outside = view.read_with(vcx, |v, _| v.outside.clone());
        let in_sheet = |vcx: &mut gpui::VisualTestContext| {
            vcx.update(|w, cx| w.focused(cx).is_some_and(|f| f != outside))
        };
        assert!(in_sheet(vcx), "first focus is a sheet button (Cancel)");
        // Tab five times: focus never leaves the sheet for the stop under it.
        for _ in 0..5 {
            vcx.simulate_keystrokes("tab");
            assert!(in_sheet(vcx), "focus escaped to the window under the sheet");
        }
        vcx.simulate_keystrokes("shift-tab");
        assert!(in_sheet(vcx));
        vcx.simulate_keystrokes("escape");
        assert_eq!(rescued.get(), 1, "Esc pressed Cancel");
    }
}
