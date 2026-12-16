// Colima Desk's own: written for castle_kit (MIT).
//! A thin scroll indicator over a scrolling box: a rounded thumb at the right edge that says where the view is in a long list or a
//! log, and that the pointer can drag or click (a click on the track jumps there). It draws only while the content is taller than
//! the box. Put it as the last child of a `relative()` parent that also holds the scrolling element, and give it that element's
//! `ScrollHandle` (for a `uniform_list`, the handle's `base_handle`) or `ListState`.
//!
//! It reads the handle when it paints, after the scrolling element laid out in the same frame, so the thumb never lags a frame.

use gpui::{
    canvas, fill, point, prelude::*, px, size, Bounds, DispatchPhase, ElementId, Entity, Hsla,
    ListState, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollHandle,
    Window,
};

/// What the indicator follows: a scrolling div or `uniform_list` (its `ScrollHandle`), or a `list` of rows of their own heights
/// (its `ListState`: the log view).
#[derive(Clone)]
pub enum ScrollSource {
    Handle(ScrollHandle),
    List(ListState),
}

impl From<ScrollHandle> for ScrollSource {
    fn from(h: ScrollHandle) -> Self {
        Self::Handle(h)
    }
}

impl From<ListState> for ScrollSource {
    fn from(l: ListState) -> Self {
        Self::List(l)
    }
}

impl ScrollSource {
    /// How far the content can move, in points.
    fn max(&self) -> f32 {
        match self {
            Self::Handle(h) => f32::from(h.max_offset().y),
            Self::List(l) => f32::from(l.max_offset_for_scrollbar().y),
        }
    }
    /// How far the content has moved, in points (0 at the top).
    fn offset(&self) -> f32 {
        match self {
            Self::Handle(h) => -f32::from(h.offset().y),
            Self::List(l) => -f32::from(l.scroll_px_offset_for_scrollbar().y),
        }
    }
    fn set(&self, to: f32) {
        match self {
            Self::Handle(h) => {
                let x = h.offset().x;
                h.set_offset(point(x, px(-to)));
            }
            Self::List(l) => l.set_offset_from_scrollbar(point(px(0.0), px(-to))),
        }
    }
    fn drag(&self, on: bool) {
        if let Self::List(l) = self {
            if on {
                l.scrollbar_drag_started();
            } else {
                l.scrollbar_drag_ended();
            }
        }
    }
}

/// The thumb's width.
pub const WIDTH: f32 = 6.0;
/// The room between the thumb and the box's right, top and bottom edges.
pub const INSET: f32 = 3.0;
/// The shortest thumb, so a very long log still has one the pointer can take.
pub const MIN_THUMB: f32 = 28.0;
/// The width at the right edge that takes the pointer (wider than the thumb, so it is easy to hit).
pub const HIT_WIDTH: f32 = 14.0;

/// Where the thumb sits in a track of `track` points for a box `viewport` points tall whose content can move `max` points and has
/// moved `offset` points: `(top, height)` from the track's top, or `None` when the content fits.
pub fn thumb(track: f32, viewport: f32, max: f32, offset: f32) -> Option<(f32, f32)> {
    if max <= 0.5 || viewport <= 0.0 || track <= 0.0 {
        return None;
    }
    let height = (track * viewport / (viewport + max)).clamp(MIN_THUMB.min(track), track);
    let travel = (track - height).max(0.0);
    let top = travel * (offset / max).clamp(0.0, 1.0);
    Some((top, height))
}

/// The offset for a thumb whose top is at `top` in the track: the inverse of [`thumb`].
pub fn offset_for(track: f32, height: f32, max: f32, top: f32) -> f32 {
    let travel = (track - height).max(0.0);
    if travel <= 0.0 {
        return 0.0;
    }
    (top.clamp(0.0, travel) / travel) * max
}

/// The indicator for `handle`, in `ink`. `id` keeps the drag between frames; it is unique in the window.
pub fn scroll_indicator(
    id: impl Into<ElementId>,
    source: impl Into<ScrollSource>,
    ink: Hsla,
    window: &mut Window,
    cx: &mut gpui::App,
) -> impl IntoElement {
    // Where in the thumb the pointer took it, while a drag is on.
    let drag: Entity<Option<f32>> = window.use_keyed_state(id, cx, |_, _| None);
    let handle: ScrollSource = source.into();
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, cx| {
            let viewport = f32::from(bounds.size.height);
            let max = handle.max();
            let offset = handle.offset();
            let track = viewport - 2.0 * INSET;
            let Some((top, height)) = thumb(track, viewport, max, offset) else {
                return;
            };
            let right = bounds.origin.x + bounds.size.width;
            let track_top = bounds.origin.y + px(INSET);
            let dragging = drag.read(cx).is_some();
            let thumb_bounds = Bounds::new(
                point(right - px(INSET + WIDTH), track_top + px(top)),
                size(px(WIDTH), px(height)),
            );
            let hit = Bounds::new(
                point(right - px(HIT_WIDTH), bounds.origin.y),
                size(px(HIT_WIDTH), bounds.size.height),
            );
            let hovered = hit.contains(&window.mouse_position());
            // A move of the content redraws the view that holds it (as GPUI's own wheel does): a window refresh alone reuses the view's
            // last frame and the list would not move.
            let view = window.current_view();
            let alpha = if dragging || hovered { 0.55 } else { 0.3 };
            window.paint_quad(fill(thumb_bounds, ink.opacity(alpha)).corner_radii(px(WIDTH / 2.0)));

            let set_top = {
                let handle = handle.clone();
                move |new_top: f32| {
                    handle.set(offset_for(track, height, max, new_top));
                }
            };
            {
                let drag = drag.clone();
                let set_top = set_top.clone();
                let source = handle.clone();
                window.on_mouse_event(move |e: &MouseDownEvent, phase, _window, cx| {
                    if phase != DispatchPhase::Bubble
                        || e.button != MouseButton::Left
                        || !hit.contains(&e.position)
                    {
                        return;
                    }
                    let y = f32::from(e.position.y - track_top);
                    // On the thumb: take it where it was pressed. On the track: the thumb's middle jumps to the pointer.
                    let grab = if (top..=top + height).contains(&y) {
                        y - top
                    } else {
                        set_top(y - height / 2.0);
                        height / 2.0
                    };
                    source.drag(true);
                    drag.update(cx, |d, _| *d = Some(grab));
                    cx.stop_propagation();
                    cx.notify(view);
                });
            }
            {
                let drag = drag.clone();
                let source_move = handle.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let grab = *drag.read(cx);
                    match (grab, e.pressed_button) {
                        (Some(grab), Some(MouseButton::Left)) => {
                            set_top(f32::from(e.position.y - track_top) - grab);
                            cx.stop_propagation();
                            cx.notify(view);
                        }
                        (Some(_), _) => {
                            source_move.drag(false);
                            drag.update(cx, |d, _| *d = None)
                        }
                        // The thumb brightens under the pointer.
                        (None, _) => {
                            if hit.contains(&e.position) != hovered {
                                cx.notify(view);
                            }
                        }
                    }
                });
            }
            {
                let drag = drag.clone();
                let source = handle.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _window, cx| {
                    if phase == DispatchPhase::Bubble && drag.read(cx).is_some() {
                        source.drag(false);
                        drag.update(cx, |d, _| *d = None);
                        cx.notify(view);
                    }
                });
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_thumb_when_the_content_fits() {
        assert_eq!(thumb(400.0, 406.0, 0.0, 0.0), None);
    }

    #[test]
    fn the_thumb_is_the_share_of_the_content_the_box_shows() {
        // 400 of 1600 points show: a quarter of the track.
        let (top, h) = thumb(400.0, 400.0, 1200.0, 0.0).unwrap();
        assert_eq!((top, h), (0.0, 100.0));
        let (top, _) = thumb(400.0, 400.0, 1200.0, 1200.0).unwrap();
        assert_eq!(top, 300.0);
        let (top, _) = thumb(400.0, 400.0, 1200.0, 600.0).unwrap();
        assert_eq!(top, 150.0);
    }

    #[test]
    fn a_very_long_list_keeps_a_thumb_the_pointer_can_take() {
        // 1550 pods at 46 points.
        let (_, h) = thumb(500.0, 506.0, 1550.0 * 46.0, 0.0).unwrap();
        assert_eq!(h, MIN_THUMB);
    }

    #[test]
    fn dragging_the_thumb_moves_the_content_back_and_forth() {
        let (track, viewport, max) = (400.0, 400.0, 1200.0);
        for offset in [0.0, 300.0, 1200.0] {
            let (top, h) = thumb(track, viewport, max, offset).unwrap();
            assert!((offset_for(track, h, max, top) - offset).abs() < 0.01);
        }
        // Past either end it stops at the end.
        assert_eq!(offset_for(track, 100.0, max, -50.0), 0.0);
        assert_eq!(offset_for(track, 100.0, max, 900.0), max);
    }
}
