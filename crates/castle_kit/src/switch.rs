// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The on/off switch: a 40 by 24 capsule track that is `fill2` when off and the accent when on, with a 20 pt knob (`segmentChosen`)
//! that slides on `snappy`. A hover darkens the off track a little, the keyboard focus draws the kit ring, a disabled switch fades to
//! 0.45. The label is not drawn (put the words beside it). Swift twin: `CastleSwitch` (`Forms/FormRows.swift:160-172`).

use crate::{animate_to, hover_fade, motion, with_focus_ring, Theme};
use castle_tokens::{color, Spring, DISABLED_OPACITY};
use gpui::{
    black, div, point, prelude::*, px, white, App, BoxShadow, ElementId, Hsla, Stateful, Window,
};

pub const TRACK_WIDTH: f32 = 40.0;
pub const TRACK_HEIGHT: f32 = 24.0;
/// The room between the knob and the track's edge.
pub const KNOB_INSET: f32 = 2.0;

pub fn knob_size() -> f32 {
    TRACK_HEIGHT - 2.0 * KNOB_INSET
}

/// How far the knob has travelled (0 off, 1 on): its left edge in points from the track's left.
pub fn knob_left(t: f32) -> f32 {
    KNOB_INSET + (TRACK_WIDTH - 2.0 * KNOB_INSET - knob_size()) * t
}

fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    Hsla {
        h: a.h + (b.h - a.h) * t,
        s: a.s + (b.s - a.s) * t,
        l: a.l + (b.l - a.l) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// The knob's fill. macOS 14 and 15 draw it white in both appearances (the dim `segmentChosen` grey of dark is the design's for 26+).
pub fn knob_fill(theme: &Theme) -> Hsla {
    if crate::system_look::before_tahoe() {
        white()
    } else {
        theme.color(&color::SEGMENT_CHOSEN)
    }
}

/// The system's soft shadow under the knob on macOS 14 and 15 (the flat path only; none elsewhere).
pub fn knob_shadow() -> Vec<BoxShadow> {
    if !crate::system_look::before_tahoe() {
        return Vec::new();
    }
    vec![BoxShadow {
        color: Hsla { a: 0.22, ..black() },
        offset: point(px(0.0), px(1.0)),
        blur_radius: px(2.0),
        spread_radius: px(0.0),
        inset: false,
    }]
}

/// What a switch is told to show besides its value.
#[derive(Clone, Copy, Default)]
pub struct SwitchState {
    pub disabled: bool,
    /// Holds the hover and the focus on for a picture.
    pub forced_hover: bool,
    pub forced_focus: bool,
}

/// The switch. `on_toggle` gets the value it wants to change to. `id` must be unique on screen.
#[allow(clippy::too_many_arguments)]
pub fn kit_switch(
    id: impl Into<ElementId>,
    on: bool,
    state: SwitchState,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    on_toggle: crate::interaction::Toggle,
) -> Stateful<gpui::Div> {
    let id: ElementId = id.into();
    let speed = motion(cx).speed;
    let target = if on { 1.0 } else { 0.0 };
    let scale = window.scale_factor();
    // Track, inset and knob are whole device pixels, so the knob has the same gap on every side at 100 to 200 % (quality bar §1).
    let (track_h, inset, knob_d) = crate::pixel::inset_concentric(TRACK_HEIGHT, KNOB_INSET, scale);
    let track_w = crate::pixel::snap(TRACK_WIDTH, scale);
    let t = animate_to(
        ElementId::from((id.clone(), "knob")),
        target,
        target,
        Spring::Snappy,
        speed,
        window,
        cx,
    );
    let track_fill = mix(theme.color(&color::FILL2), theme.color(&color::ACCENT), t);
    let track = div()
        .id(ElementId::from((id.clone(), "hover")))
        .absolute()
        .inset_0()
        .rounded_full();
    let (track, hover) = hover_fade(
        track,
        ElementId::from((id.clone(), "fade")),
        theme.color(&color::HOVER),
        speed,
        state.forced_hover,
        window,
        cx,
    );
    // The hover tint shows on the off track only.
    let track = track.opacity((1.0 - t) * if state.disabled { 0.0 } else { 1.0 });
    let _ = hover;
    let knob = div()
        .absolute()
        .top(px(inset))
        .left(px(inset + (track_w - 2.0 * inset - knob_d) * t))
        .size(px(knob_d))
        .rounded_full()
        .bg(knob_fill(theme))
        .shadow(knob_shadow());
    let root = div()
        .id(id.clone())
        .relative()
        .w(px(track_w))
        .h(px(track_h))
        .flex_none()
        .rounded_full()
        .bg(track_fill)
        .opacity(if state.disabled {
            DISABLED_OPACITY
        } else {
            1.0
        })
        .child(track)
        .child(knob);
    let root = if state.disabled {
        root
    } else {
        root.cursor_pointer()
            .on_click(move |_, w, cx| on_toggle(!on, w, cx))
    };
    with_focus_ring(
        root,
        id,
        TRACK_HEIGHT / 2.0,
        state.disabled,
        state.forced_focus,
        theme,
        window,
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_knob_is_twenty_and_runs_from_two_to_eighteen() {
        assert_eq!(knob_size(), 20.0);
        assert_eq!(knob_left(0.0), 2.0);
        assert_eq!(knob_left(1.0), TRACK_WIDTH - 2.0 - 20.0);
        assert_eq!(knob_left(0.5), (knob_left(0.0) + knob_left(1.0)) / 2.0);
    }
}
