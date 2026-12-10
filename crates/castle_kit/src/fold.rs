// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Content that folds open and shut on a spring (RUI-FIX4-MOTION; the Mac's `.kitAnimation(.settle, value: isOpen)` on a group
//! of rows, and `KitTransition.collapse`): its height follows the spring and its opacity follows the height, the content stays
//! pinned to the top and is clipped, and nothing below jumps. [`fold`] measures the content's own height (one frame behind), so it
//! can fold to and from nothing. A folded one draws nothing at all. Reduced motion: opacity alone, at once for the height.

use crate::animate_to;
use crate::reduce_motion::motion;
use crate::transition::Transition;
use castle_tokens::Spring;
use gpui::{canvas, div, prelude::*, px, AnyElement, App, ElementId, IntoElement, Window};
use std::{cell::Cell, rc::Rc};

/// The share of its height a fold shows at spring position `p`, and the opacity (collapse: opacity follows the square).
pub fn fold_frame(p: f32, level: castle_tokens::MotionLevel) -> (f32, f32) {
    let f = Transition::Collapse.frame(p, level);
    (f.height, f.opacity)
}

/// `child` shown while `open`, folding in and out on `spring` under `key`. A fold that is drawn open does not play in.
pub fn fold(
    key: impl Into<ElementId>,
    open: bool,
    spring: Spring,
    child: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    fold_with_progress(key, open, spring, false, child, window, cx).0
}

/// [`fold`], and how far open it is (0 to 1, on the spring), for a neighbour that moves with it (a list that makes room for it).
/// `play_in` makes a fold that is first drawn open start shut and open on its spring (a card that arrives); without it the fold is
/// simply open.
pub fn fold_with_progress(
    key: impl Into<ElementId>,
    open: bool,
    spring: Spring,
    play_in: bool,
    child: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> (Option<AnyElement>, f32) {
    let key: ElementId = key.into();
    let m = motion(cx);
    let p = animate_to(
        ElementId::from((key.clone(), "p")),
        if open && !play_in { 1.0 } else { 0.0 },
        if open { 1.0 } else { 0.0 },
        spring,
        m.speed,
        window,
        cx,
    );
    if !open && p <= 0.001 {
        return (None, 0.0);
    }
    let natural = window.use_keyed_state(ElementId::from((key, "natural")), cx, |_, _| {
        Rc::new(Cell::new(0.0f32))
    });
    let natural = natural.read(cx).clone();
    let (height, opacity) = fold_frame(p, m.effective());
    let measured = natural.get();
    let write = natural.clone();
    let inner = div()
        .w_full()
        .relative()
        .opacity(opacity)
        .child(child)
        .child(
            canvas(
                move |b, _, _| write.set(f32::from(b.size.height)),
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        );
    let outer = div().w_full();
    // At rest it is the plain content, still measured so a fold has its height ready. Before the first measure the content shows
    // whole (it cannot be folded to a height not known yet).
    let moving = p < 0.999 || !open;
    (
        Some(if moving && measured > 0.0 {
            outer
                .overflow_hidden()
                .h(px(measured * height))
                .child(inner)
                .into_any_element()
        } else {
            outer.child(inner).into_any_element()
        }),
        p,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use castle_tokens::MotionLevel;

    #[test]
    fn a_fold_shows_height_and_opacity_together() {
        assert_eq!(fold_frame(0.0, MotionLevel::Normal), (0.0, 0.0));
        assert_eq!(fold_frame(1.0, MotionLevel::Normal), (1.0, 1.0));
        let (h, o) = fold_frame(0.5, MotionLevel::Normal);
        assert_eq!(
            (h, o),
            (0.5, 0.25),
            "opacity follows the square of the open share"
        );
    }

    #[test]
    fn reduced_motion_is_opacity_alone() {
        let (h, _) = fold_frame(0.5, MotionLevel::Reduced);
        assert_eq!(h, 1.0);
    }
}
