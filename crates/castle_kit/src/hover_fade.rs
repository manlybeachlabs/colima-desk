// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The kit's hover rule (M31): hover IN is immediate, hover OUT fades on `snappy`. Mac twin: `KitMotion.hoverAnimation`
//! (`Kit/Motion/Motion.swift`). GPUI's own `.hover()` style snaps both ways, so a fill that must fade out is drawn from a
//! small per-element clock kept under a key.

use crate::{
    reduce_motion::{motion, MotionMode},
    Animated,
};
use castle_tokens::Spring;
use gpui::{prelude::*, App, Div, ElementId, Hsla, Stateful, Window};
use std::time::Instant;

/// One element's hover fill: whether the pointer is on it and how much of the fill shows (1 in, easing to 0 out).
pub struct HoverFade {
    hovered: bool,
    level: Animated,
    last: Option<Instant>,
}

impl Default for HoverFade {
    fn default() -> Self {
        Self::new()
    }
}

impl HoverFade {
    pub fn new() -> Self {
        Self {
            hovered: false,
            level: Animated::new(0.0, Spring::Snappy),
            last: None,
        }
    }

    /// The pointer came or went. In snaps the fill on; out lets it ease away.
    pub fn set_hovered(&mut self, hovered: bool) {
        if hovered == self.hovered {
            return;
        }
        self.hovered = hovered;
        if hovered {
            self.level.snap(1.0);
        } else {
            self.level.retarget(0.0);
        }
    }

    pub fn is_hovered(&self) -> bool {
        self.hovered
    }

    /// How the fade travels (the window's motion level).
    pub fn set_mode(&mut self, mode: MotionMode) {
        self.level.set_mode(mode);
    }

    /// Moves the fade by the time since the last call and returns the fill's strength, 0 to 1.
    /// `speed` is the `--speed` factor (slows the fade out like every other motion).
    pub fn advance(&mut self, speed: f32) -> f32 {
        let now = Instant::now();
        let dt = self
            .last
            .map_or(0.0, |t| now.duration_since(t).as_secs_f32());
        self.last = if self.level.is_settled() {
            None
        } else {
            Some(now)
        };
        self.level.step(dt * speed.max(0.01));
        self.level.value
    }

    pub fn is_settled(&self) -> bool {
        self.level.is_settled()
    }
}

/// What a draw gets back: the strength of the fill and whether the pointer is on the element now.
#[derive(Clone, Copy, Debug)]
pub struct Hover {
    pub level: f32,
    pub hovered: bool,
}

fn with_alpha(c: Hsla, a: f32) -> Hsla {
    Hsla { a: c.a * a, ..c }
}

/// Gives `el` a hover fill of `fill` that appears at once and fades out on `snappy`. `key` must be unique among the elements on
/// screen. `forced` holds the hover on (pictures). Returns the element and the hover facts, so the caller can show its hover buttons.
pub fn hover_fade(
    el: Stateful<Div>,
    key: impl Into<ElementId>,
    fill: Hsla,
    speed: f32,
    forced: bool,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, Hover) {
    let state = window.use_keyed_state(key, cx, |_, _| HoverFade::new());
    let mode = motion(cx).mode();
    let (level, hovered, settled) = state.update(cx, |s, _| {
        s.set_mode(mode);
        if forced {
            s.hovered = true;
            s.level.snap(1.0);
        }
        let level = s.advance(speed);
        (level, s.hovered, s.is_settled())
    });
    if !settled {
        window.request_animation_frame();
    }
    let writer = state.clone();
    let el = el.bg(with_alpha(fill, level)).on_hover(move |h, _, cx| {
        let changed = writer.update(cx, |s, _| {
            let was = s.hovered;
            s.set_hovered(*h);
            was != *h
        });
        if changed {
            writer.update(cx, |_, cx| cx.notify());
        }
    });
    (el, Hover { level, hovered })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_in_is_immediate_and_out_fades() {
        let mut h = HoverFade::new();
        h.set_hovered(true);
        assert_eq!(h.advance(1.0), 1.0);
        h.set_hovered(false);
        assert_eq!(h.level.target, 0.0);
        assert!(h.level.value > 0.99, "still there on the first frame");
        for _ in 0..30 {
            h.level.step(1.0 / 60.0);
        }
        assert_eq!(h.level.value, 0.0);
    }
}
