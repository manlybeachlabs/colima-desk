// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The focus ring of every kit control and the focus edge of cursor lists. Mac twin: `Components/InteractionState.swift:42-89`.
//! The ring is 2 pt of accent, 1 pt outside the shape (its corner radius + 3, so it is concentric), eased on `snappy`. It shows only
//! while the keyboard navigates (Tab on, mouse down off), or when a gallery forces it.

use crate::{
    keyboard_navigation::is_navigating, motion_state::animate_to, reduce_motion::motion, Theme,
};
use castle_tokens::{color, size, Spring};
use gpui::{div, prelude::*, px, App, Div, ElementId, FocusHandle, Stateful, Window};

/// The gap between the shape and the ring (1) plus the ring (2): how far the ring's outer edge is from the shape.
pub const RING_OUTSET: f32 = size::FOCUS_RING + 1.0;

/// Whether a control with this focus handle draws its ring now: it has focus and the keyboard is moving focus, or the gallery forces it.
pub fn ring_visible(handle: &FocusHandle, forced: bool, window: &Window, cx: &App) -> bool {
    forced || (handle.is_focused(window) && is_navigating(cx))
}

/// The ring as a child to put in a `relative()` parent (the control): an absolute box `RING_OUTSET` larger on every side. `radius` is the
/// control's own corner radius (a capsule passes half its height). `key` must be unique on screen.
pub fn focus_ring(
    key: impl Into<ElementId>,
    shown: bool,
    radius: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let level = animate_to(
        key,
        if shown { 1.0 } else { 0.0 },
        if shown { 1.0 } else { 0.0 },
        Spring::Snappy,
        motion(cx).speed,
        window,
        cx,
    );
    let accent = theme.color(&color::ACCENT);
    // Outset and stroke are whole device pixels, so the ring's edges stay crisp at 125 % and 175 % (K-M1 lows).
    let scale = window.scale_factor();
    let outset = crate::pixel::snap(RING_OUTSET, scale);
    div()
        .debug_selector(|| "focus-ring".to_string())
        .absolute()
        .top(px(-outset))
        .left(px(-outset))
        .right(px(-outset))
        .bottom(px(-outset))
        .rounded(px(radius + outset))
        .border(px(crate::pixel::snap_line(size::FOCUS_RING, scale)))
        .border_color(accent)
        .opacity(level)
}

/// The card-level focus edge: 1 pt of accent just inside the shape, for an item a list or board marks with its own cursor (one Tab
/// stop for the whole list). Nothing is drawn outside the item's frame. Put it in a `relative()` parent.
pub fn focus_edge(
    key: impl Into<ElementId>,
    on: bool,
    radius: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let level = animate_to(
        key,
        if on { 1.0 } else { 0.0 },
        if on { 1.0 } else { 0.0 },
        Spring::Snappy,
        motion(cx).speed,
        window,
        cx,
    );
    div()
        .absolute()
        .inset_0()
        .rounded(px(radius))
        .border(px(crate::pixel::snap_line(
            size::CONTRAST_STROKE,
            window.scale_factor(),
        )))
        .border_color(theme.color(&color::ACCENT))
        .opacity(level)
}

/// Makes a control a focus stop: reachable by Tab and by a click. The ring shows only while navigating by keyboard (see [`ring_visible`]).
pub fn focus_stop<E: InteractiveElement + StatefulInteractiveElement>(
    el: E,
    handle: &FocusHandle,
) -> E {
    // The tab stop lives on the handle itself when the element tracks one it was given (GPUI `div.rs:2346`).
    el.track_focus(&handle.clone().tab_stop(true))
}

/// Makes `root` a keyboard stop with the kit's focus ring (shown after Tab, never after a click, or when `forced`), for controls that draw
/// their own body. A disabled control is no stop and has no ring. `id` must be unique on screen.
#[allow(clippy::too_many_arguments)]
pub fn with_focus_ring(
    root: Stateful<Div>,
    id: impl Into<ElementId>,
    radius: f32,
    disabled: bool,
    forced: bool,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id: ElementId = id.into();
    if disabled {
        return root;
    }
    let handle = keyed_focus_handle(ElementId::from((id.clone(), "focus")), window, cx);
    let shown = ring_visible(&handle, forced, window, cx);
    let ring = focus_ring(
        ElementId::from((id, "ring")),
        shown,
        radius,
        theme,
        window,
        cx,
    );
    focus_stop(root, &handle).child(ring)
}

/// A control's focus handle kept under `key`, made on first use.
pub fn keyed_focus_handle(
    key: impl Into<ElementId>,
    window: &mut Window,
    cx: &mut App,
) -> FocusHandle {
    let key = key.into();
    let handle = window
        .use_keyed_state(key.clone(), cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone();
    crate::test_id::register_focus(&key, &handle);
    handle
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{keyboard_navigation::is_navigating, Button, ButtonRole, ButtonSize, PreviewState};
    use castle_tokens::Appearance;
    use gpui::{Context, IntoElement, Render, TestAppContext};

    /// A box that hugs one button, so the box's frame is the button's.
    struct Rig {
        forced: PreviewState,
        disabled: bool,
    }

    impl Render for Rig {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let b = Button::new("rig-b", ButtonRole::Secondary)
                .size(ButtonSize::Regular)
                .label("Open")
                .forced(self.forced)
                .disabled(self.disabled)
                .build(window, cx);
            crate::keyboard_navigation::navigation_root()
                .p(px(20.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .child(div().debug_selector(|| "rig-box".to_string()).child(b)),
                )
        }
    }

    fn rig(
        cx: &mut TestAppContext,
        forced: PreviewState,
        disabled: bool,
    ) -> &mut gpui::VisualTestContext {
        cx.update(|cx| {
            cx.set_global(Theme::new(Appearance::Light));
            crate::keyboard_navigation::install(cx);
        });
        let (_v, vcx) = cx.add_window_view(move |_, _| Rig { forced, disabled });
        for _ in 0..3 {
            vcx.update(|w, _| w.refresh());
            vcx.run_until_parked();
        }
        vcx
    }

    #[gpui::test]
    fn the_ring_is_three_points_outside_the_button_and_two_points_thick(cx: &mut TestAppContext) {
        let vcx = rig(cx, PreviewState::FOCUSED, false);
        let (b, r) = (
            vcx.debug_bounds("rig-box").unwrap(),
            vcx.debug_bounds("focus-ring").unwrap(),
        );
        assert!(
            (f32::from(b.left() - r.left()) - RING_OUTSET).abs() < 0.5
                && (f32::from(r.right() - b.right()) - RING_OUTSET).abs() < 0.5
        );
        assert!(
            (f32::from(b.top() - r.top()) - RING_OUTSET).abs() < 0.5
                && (f32::from(r.bottom() - b.bottom()) - RING_OUTSET).abs() < 0.5
        );
        assert_eq!(b.size.height, px(30.0), "the regular button is 30 tall");
    }

    #[gpui::test]
    fn a_tab_press_turns_the_rule_on_and_a_mouse_down_off(cx: &mut TestAppContext) {
        let vcx = rig(cx, PreviewState::NONE, false);
        assert!(!vcx.update(|_, cx| is_navigating(cx)));
        vcx.simulate_keystrokes("a");
        assert!(
            !vcx.update(|_, cx| is_navigating(cx)),
            "a letter leaves the rule off"
        );
        vcx.simulate_keystrokes("tab");
        assert!(vcx.update(|_, cx| is_navigating(cx)), "Tab turns it on");
        vcx.update(|_, cx| crate::keyboard_navigation::note_mouse_down(cx));
        assert!(
            !vcx.update(|_, cx| is_navigating(cx)),
            "a mouse down turns it off"
        );
    }

    #[gpui::test]
    fn tab_reaches_an_enabled_button_but_skips_a_disabled_one(cx: &mut TestAppContext) {
        let vcx = rig(cx, PreviewState::NONE, false);
        vcx.simulate_keystrokes("tab");
        assert!(
            vcx.update(|w, cx| w.focused(cx).is_some()),
            "Tab focuses the button"
        );
        let vcx = rig(cx, PreviewState::NONE, true);
        vcx.simulate_keystrokes("tab");
        assert!(
            vcx.update(|w, cx| w.focused(cx).is_none()),
            "a disabled button is not a tab stop"
        );
    }

    #[test]
    fn the_ring_lies_three_points_outside_the_shape() {
        assert_eq!(RING_OUTSET, 3.0);
    }
}
