// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! One animated number per element, kept under a key between frames (M30). Unlike GPUI's `with_spring`, it is an [`Animated`]:
//! when the target changes mid-flight the speed carries over. The first frame starts at `initial`, so an element that is drawn
//! already open does not move; one that is drawn at 0 with a target of 1 plays in.

use crate::reduce_motion::motion;
use crate::Animated;
use castle_tokens::Spring;
use gpui::{App, ElementId, Window};
use std::time::{Duration, Instant};

/// The longest time one frame may advance an animation. A frame that comes late (the machine stalled, the window was behind
/// another, a long layout) would otherwise carry the spring most of the way in one step: the card jumps to the end instead
/// of moving. Late frames now move it a little and the rest follows on the next ones.
const MAX_FRAME_STEP: Duration = Duration::from_millis(50);

/// The seconds one frame advances the spring by, given the real time since the previous frame.
pub(crate) fn frame_step(since_last: Duration) -> f32 {
    since_last.min(MAX_FRAME_STEP).as_secs_f32()
}

thread_local! {
    /// Tests only: while set, the frame clock of this thread is this instant, moved by [`advance_manual_clock`] and by nothing
    /// else: a test can say how much time passes between frames instead of racing the real clock.
    static MANUAL_NOW: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

fn now() -> Instant {
    MANUAL_NOW.with(|c| c.get()).unwrap_or_else(Instant::now)
}

/// Tests only: this thread's animations read a clock that stands still until [`advance_manual_clock`] moves it.
pub fn use_manual_clock() {
    MANUAL_NOW.with(|c| c.set(Some(Instant::now())));
}

/// Tests only: moves this thread's manual clock on (no effect on the real one).
pub fn advance_manual_clock(by: Duration) {
    MANUAL_NOW.with(|c| c.set(c.get().map(|t| t + by)));
}

struct Clock {
    value: Animated,
    last: Option<Instant>,
}

/// The value of the number under `key` right now, moving toward `target` on `spring` (slowed by `speed`).
/// Asks for another frame while it moves.
pub fn animate_to(
    key: impl Into<ElementId>,
    initial: f32,
    target: f32,
    spring: Spring,
    speed: f32,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let mode = motion(cx).mode();
    let state = window.use_keyed_state(key, cx, |_, _| Clock {
        value: Animated::new(initial, spring),
        last: None,
    });
    let (value, settled) = state.update(cx, |c, _| {
        c.value.set_mode(mode);
        if (c.value.target - target).abs() > f32::EPSILON {
            c.value.retarget(target);
        }
        let now = now();
        let dt = c.last.map_or(0.0, |t| frame_step(now.duration_since(t)));
        c.last = if c.value.is_settled() {
            None
        } else {
            Some(now)
        };
        c.value.step(dt * speed.max(0.01));
        (c.value.value, c.value.is_settled())
    });
    if !settled {
        window.request_animation_frame();
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_frame_moves_the_spring_by_at_most_one_step() {
        assert_eq!(frame_step(Duration::from_millis(16)), 0.016);
        assert_eq!(
            frame_step(Duration::from_secs(3)),
            MAX_FRAME_STEP.as_secs_f32()
        );
        assert_eq!(frame_step(Duration::ZERO), 0.0);
    }
}
