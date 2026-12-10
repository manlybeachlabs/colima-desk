// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The device-pixel grid (quality bar §1). At 125 %, 150 % and 175 % a point is not a whole number of device pixels, so a ring and
//! the dot inside it, a hairline or an icon edge that lands on x.5 blurs, and two concentric shapes can sit one pixel off each
//! other. Everything here is plain numbers (no GPUI) so it can be tested at every scale without a window.
//!
//! Rule of use: take the centre of the box once, snap it with [`concentric`], and draw every part from that centre.

use castle_tokens::metrics::size;
use std::cell::Cell;

/// The one rounding rule of the kit: to the nearest whole device pixel, an exact half going toward zero, as GPUI does
/// (`gpui-pre util.rs` `round_half_toward_zero`), so a size we snap is the size GPUI would lay out.
pub fn round_dp(device: f32) -> f32 {
    if device >= 0.0 {
        (device - 0.5).ceil()
    } else {
        (device + 0.5).floor()
    }
}

/// `points` as whole device pixels at `scale`.
pub fn dp(points: f32, scale: f32) -> f32 {
    round_dp(points * scale)
}

/// Rounds a length in points to a whole number of device pixels.
pub fn snap(v: f32, scale: f32) -> f32 {
    round_dp(v * scale) / scale.max(0.1)
}

/// Snaps a point.
pub fn snap_point(p: (f32, f32), scale: f32) -> (f32, f32) {
    (snap(p.0, scale), snap(p.1, scale))
}

/// Snaps a box given by origin and size: both edges land on device pixels, so the size is a whole number of device pixels too
/// (snapping the size alone would leave the far edge on a half pixel). A box never snaps to nothing.
pub fn snap_rect(origin: (f32, f32), size: (f32, f32), scale: f32) -> ((f32, f32), (f32, f32)) {
    let (x0, y0) = snap_point(origin, scale);
    let (x1, y1) = snap_point((origin.0 + size.0, origin.1 + size.1), scale);
    let min = 1.0 / scale;
    ((x0, y0), ((x1 - x0).max(min), (y1 - y0).max(min)))
}

/// One device pixel in points: the width of every separator, card edge and field border at this scale.
pub fn hairline(scale: f32) -> f32 {
    1.0 / scale.max(0.5)
}

/// A line width in points as whole device pixels, never less than one: a 1.5 pt ring at 100 % is two pixels, at 200 % three.
pub fn snap_line(width: f32, scale: f32) -> f32 {
    round_dp(width * scale).max(1.0) / scale.max(0.1)
}

/// The parity rule of the kit: `want` device pixels, moved down by one when needed so it has the same parity as `outer` (both even or
/// both odd). The inner part only ever shrinks, never below one pixel (it grows only when it is one pixel already).
pub fn same_parity(outer: f32, want: f32) -> f32 {
    if (outer as i64 - want as i64).rem_euclid(2) == 0 {
        want
    } else if want > 1.0 {
        want - 1.0
    } else {
        want + 1.0
    }
}

/// The size in points nearest `size` that is whole device pixels with the parity of `container` (shrinking on a mismatch), so
/// centred in the container the gap is the same on both sides.
pub fn fit_parity(size: f32, container: f32, scale: f32) -> f32 {
    let c = dp(container, scale);
    same_parity(c, dp(size, scale).max(1.0)) / scale.max(0.1)
}

/// The offset that centres a box of `size` in `container` (whole device pixels of the same parity, see [`fit_parity`]).
pub fn centre_offset(container: f32, size: f32, scale: f32) -> f32 {
    (dp(container, scale) - dp(size, scale)) / 2.0 / scale.max(0.1)
}

/// A concentric inner part: of an outer shape of `outer_pt` points, a part inset by `inset_pt` points on every side. Returns
/// (outer, inset, inner) in points, all whole device pixels, with `inner = outer - 2 x inset` (so the same parity as the outer).
pub fn inset_concentric(outer_pt: f32, inset_pt: f32, scale: f32) -> (f32, f32, f32) {
    let outer = dp(outer_pt, scale);
    let inset = dp(inset_pt, scale).min(((outer - 1.0) / 2.0).floor().max(0.0));
    let inner = outer - 2.0 * inset;
    (outer / scale, inset / scale, inner / scale)
}

/// Two circles (or squares) that share one centre on the device grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Concentric {
    /// The shared centre, in points; it is a whole device pixel for even sizes and a pixel's middle for odd sizes, so every edge of
    /// both shapes is a whole device pixel.
    pub centre: (f32, f32),
    /// Outer and inner diameters in points (whole device pixels of the same parity).
    pub outer: f32,
    pub inner: f32,
}

impl Concentric {
    /// The outer or inner box as (origin, size) in points.
    pub fn rect(&self, diameter: f32) -> ((f32, f32), (f32, f32)) {
        (
            (
                self.centre.0 - diameter / 2.0,
                self.centre.1 - diameter / 2.0,
            ),
            (diameter, diameter),
        )
    }
    /// The gap between the shapes in device pixels (the same on every side).
    pub fn gap_device(&self, scale: f32) -> f32 {
        (self.outer - self.inner) * scale / 2.0
    }
}

/// The centre for a shape of `diameter` points whose unsnapped centre is `centre`: an even number of device pixels puts the centre
/// on a pixel edge, an odd number on a pixel's middle.
fn snap_centre(centre: f32, device_diameter: i64, scale: f32) -> f32 {
    let c = centre * scale;
    let c = if device_diameter % 2 == 0 {
        round_dp(c)
    } else {
        c.floor() + 0.5
    };
    c / scale
}

/// Fits an inner shape in an outer one round one snapped centre. Both diameters become whole device pixels; if their parity differs
/// the inner one gives up one device pixel (to keep a ring's gap equal on all sides), never below one pixel.
pub fn concentric(centre: (f32, f32), outer: f32, inner: f32, scale: f32) -> Concentric {
    let o = dp(outer, scale).max(1.0) as i64;
    let mut i = dp(inner, scale).max(1.0) as i64;
    if (o - i) % 2 != 0 {
        i = if i > 1 { i - 1 } else { i + 1 };
    }
    Concentric {
        centre: (
            snap_centre(centre.0, o, scale),
            snap_centre(centre.1, o, scale),
        ),
        outer: o as f32 / scale,
        inner: i as f32 / scale,
    }
}

/// A single shape on its own snapped centre.
pub fn centred(centre: (f32, f32), diameter: f32, scale: f32) -> Concentric {
    concentric(centre, diameter, diameter, scale)
}

thread_local! {
    /// The scale noted outside a draw (`f32` bits; 0 is "not seen yet"). One per thread, so parallel tests do not share it.
    static SEEN_SCALE: Cell<f32> = const { Cell::new(0.0) };
}

/// Remembers a scale for code that runs outside a frame (event handlers, tests, a window that is only being opened). While a frame
/// is drawn, [`current_scale`] answers with the scale of the window being drawn and ignores this.
pub fn note_scale(scale: f32) {
    if scale.is_finite() && scale > 0.0 {
        SEEN_SCALE.with(|c| c.set(scale));
    }
}

/// The scale of the window being drawn (GPUI keeps it per draw, so two windows on screens of different scale each get their own);
/// outside a draw, the scale last noted (1 before any).
pub fn current_scale() -> f32 {
    if let Some(s) = gpui::draw_scale() {
        return s;
    }
    let s = SEEN_SCALE.with(Cell::get);
    if s > 0.0 {
        s
    } else {
        1.0
    }
}

/// The hairline for the window being drawn; with no scale known yet it is the Mac token (half a point, one device pixel at 2x).
pub fn current_hairline() -> f32 {
    if let Some(s) = gpui::draw_scale() {
        return hairline(s);
    }
    let s = SEEN_SCALE.with(Cell::get);
    if s > 0.0 {
        hairline(s)
    } else {
        size::HAIRLINE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALES: [f32; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];

    fn is_whole(v: f32, scale: f32) -> bool {
        let d = v * scale;
        (d - d.round()).abs() < 1e-3
    }

    #[test]
    fn snapped_lengths_are_whole_device_pixels() {
        for s in SCALES {
            for i in 0..200 {
                let v = i as f32 * 0.137;
                assert!(is_whole(snap(v, s), s), "scale {s} value {v}");
            }
        }
    }

    #[test]
    fn a_snapped_rect_has_both_edges_on_the_grid() {
        for s in SCALES {
            for i in 0..100 {
                let o = (i as f32 * 0.31, i as f32 * 0.17);
                let (po, ps) = snap_rect(o, (14.0, 10.3), s);
                assert!(
                    is_whole(po.0, s)
                        && is_whole(po.1, s)
                        && is_whole(po.0 + ps.0, s)
                        && is_whole(po.1 + ps.1, s),
                    "scale {s}"
                );
                assert!(ps.0 > 0.0 && ps.1 > 0.0);
            }
        }
    }

    #[test]
    fn a_hairline_is_one_device_pixel() {
        for s in SCALES {
            assert!((hairline(s) * s - 1.0).abs() < 1e-5);
        }
        assert_eq!(
            snap_line(1.5, 1.0),
            1.0,
            "a half goes toward zero, as GPUI rounds"
        );
        assert_eq!(snap_line(1.6, 1.0), 2.0);
        assert!(
            (snap_line(0.2, 2.0) - 0.5).abs() < 1e-6,
            "never under one pixel"
        );
    }

    #[test]
    fn concentric_shapes_have_equal_gaps_on_every_side() {
        for s in SCALES {
            for (outer, inner) in [(12.0, 6.0), (14.0, 7.0), (16.0, 9.0), (12.0, 7.0)] {
                for k in 0..60 {
                    let centre = (10.0 + k as f32 * 0.113, 30.0 + k as f32 * 0.277);
                    let c = concentric(centre, outer, inner, s);
                    let (oo, os) = c.rect(c.outer);
                    let (io, is) = c.rect(c.inner);
                    // Every edge is a whole device pixel.
                    for v in [
                        oo.0,
                        oo.1,
                        oo.0 + os.0,
                        oo.1 + os.1,
                        io.0,
                        io.1,
                        io.0 + is.0,
                        io.1 + is.1,
                    ] {
                        assert!(is_whole(v, s), "scale {s} {outer}/{inner}: edge {v}");
                    }
                    // Left, right, top and bottom gaps are the same number of device pixels.
                    let gaps = [
                        io.0 - oo.0,
                        (oo.0 + os.0) - (io.0 + is.0),
                        io.1 - oo.1,
                        (oo.1 + os.1) - (io.1 + is.1),
                    ];
                    for g in gaps {
                        assert!(
                            ((g * s) - (gaps[0] * s)).abs() < 1e-3,
                            "scale {s} {outer}/{inner}: gaps {gaps:?}"
                        );
                    }
                    assert!(
                        ((gaps[0] * s).round() - gaps[0] * s).abs() < 1e-3,
                        "gap is a whole number of pixels"
                    );
                    assert_eq!(
                        (c.outer * s).round() as i64 % 2,
                        (c.inner * s).round() as i64 % 2,
                        "same parity"
                    );
                }
            }
        }
    }

    #[test]
    fn the_needs_you_mark_keeps_its_gap_at_every_scale() {
        // Ring 12 pt, dot 6 pt: the gap stays within one device pixel of the ideal 3 pt.
        for s in SCALES {
            let c = concentric((7.0, 7.0), 12.0, 6.0, s);
            assert!(
                (c.gap_device(s) - 3.0 * s).abs() <= 1.0,
                "scale {s}: gap {}",
                c.gap_device(s)
            );
        }
    }

    #[test]
    fn one_rounding_rule_halves_go_toward_zero() {
        assert_eq!(round_dp(2.5), 2.0);
        assert_eq!(round_dp(3.5), 3.0);
        assert_eq!(round_dp(2.51), 3.0);
        assert_eq!(round_dp(0.0), 0.0);
        assert_eq!(snap(10.0, 1.25), 12.0 / 1.25);
    }

    #[test]
    fn one_parity_rule_the_inner_part_shrinks() {
        // A 7 pt dot in a 16 pt slot at 150 %: 10.5 -> 10, slot 24, same parity, no change; at 125 %: 8.75 -> 9, slot 20: shrinks to 8.
        assert_eq!(same_parity(24.0, 10.0), 10.0);
        assert_eq!(same_parity(20.0, 9.0), 8.0);
        assert_eq!(
            same_parity(20.0, 1.0),
            2.0,
            "a one-pixel part grows by one rather than vanish"
        );
        for s in SCALES {
            let slot = dp(16.0, s);
            let d = fit_parity(7.0, 16.0, s) * s;
            assert!(
                (d - d.round()).abs() < 1e-3 && (slot - d.round()) as i64 % 2 == 0,
                "scale {s}"
            );
            assert!(d.round() <= (7.0 * s).round() + 1e-3, "never grows");
        }
    }

    #[test]
    fn the_noted_scale_is_per_thread() {
        // Two windows on screens of different scale are drawn one after the other on one thread; the fallback is per thread so
        // parallel tests (and, later, a window on its own thread) never read each other's value (N2).
        note_scale(2.0);
        let other = std::thread::spawn(|| {
            note_scale(1.25);
            current_scale()
        })
        .join()
        .unwrap();
        assert_eq!(other, 1.25);
        assert_eq!(current_scale(), 2.0);
    }

    #[test]
    fn a_draw_answers_with_the_scale_of_its_own_window() {
        use gpui::{div, prelude::*, Context, Render, TestAppContext, Window};
        use std::{cell::Cell, rc::Rc};
        struct Probe(Rc<Cell<(f32, f32)>>);
        impl Render for Probe {
            fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                // Noted scale deliberately wrong: the draw's own scale must win.
                note_scale(7.0);
                self.0.set((current_scale(), window.scale_factor()));
                div()
            }
        }
        let mut cx = TestAppContext::single();
        let seen = Rc::new(Cell::new((0.0, 0.0)));
        let s2 = seen.clone();
        let (_, vcx) = cx.add_window_view(|_, _| Probe(s2));
        vcx.run_until_parked();
        let (current, window) = seen.get();
        assert!(
            window > 0.0 && current == window,
            "render saw {current}, the window is {window}"
        );
    }

    #[test]
    fn the_seen_scale_gives_the_hairline() {
        note_scale(1.5);
        assert!((current_hairline() * 1.5 - 1.0).abs() < 1e-5);
        note_scale(0.0); // ignored
        assert!((current_hairline() * 1.5 - 1.0).abs() < 1e-5);
    }
}
