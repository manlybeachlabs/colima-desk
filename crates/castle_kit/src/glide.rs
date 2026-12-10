// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Motion off the pixel grid (RUI-FIX4-MOTION, MO-1 and MO-2; first tried by RUI-POLISH-B). GPUI snaps every box, glyph and icon
//! to whole device pixels when it paints, so a box that animates its position through `.top(px(..))`, or through a layout offset,
//! moves in whole-pixel steps: a slow settle sits on one pixel for several frames and then jumps. [`glide`] paints its child
//! moved (and, for [`glide_scaled`], scaled about an anchor) by the vendored GPUI's `Window::with_paint_transform`, which is
//! applied to the scene's primitives *after* the snapping and is not rounded. Layout and hitboxes stay where they were. At
//! rest (no move, scale 1) it is the plain child, so the settled frame is pixel-exact (QUALITY-BAR §1). Use it for the sheet, the
//! toast, the menu and the pill, never for a resting layout.

use gpui::{
    point, AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Pixels, Window,
};

/// `child` painted moved by `(dx, dy)` points, without snapping the move to device pixels.
pub fn glide(dx: f32, dy: f32, child: impl IntoElement) -> Glide {
    Glide {
        dx,
        dy,
        scale: 1.0,
        anchor: (0.5, 0.5),
        child: child.into_any_element(),
    }
}

/// `child` painted scaled by `scale` about `anchor` (fractions of its own box: `(0.5, 0.0)` is the top edge's middle) and then
/// moved by `(dx, dy)` points. The Mac's `.scale(scale:anchor:)` (`KitTransition.floating`, `.appear`).
pub fn glide_scaled(
    scale: f32,
    anchor: (f32, f32),
    dx: f32,
    dy: f32,
    child: impl IntoElement,
) -> Glide {
    Glide {
        dx,
        dy,
        scale,
        anchor,
        child: child.into_any_element(),
    }
}

pub struct Glide {
    dx: f32,
    dy: f32,
    scale: f32,
    anchor: (f32, f32),
    child: AnyElement,
}

impl Element for Glide {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let about = point(
            bounds.origin.x + bounds.size.width * self.anchor.0,
            bounds.origin.y + bounds.size.height * self.anchor.1,
        );
        let child = &mut self.child;
        window.with_paint_transform(self.scale, about, self.dx, self.dy, |window| {
            child.paint(window, cx)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{div, hsla, px, Context, ParentElement, Render, Styled, TestAppContext};

    /// Which way to move the probe box.
    #[derive(Clone, Copy)]
    enum Way {
        /// `.top(px(dy))`, as the kit did before POLISH-B.
        Top,
        /// [`glide`].
        Glide,
        /// [`glide_scaled`] about the top middle with this scale.
        Scaled(f32),
    }

    thread_local! {
        /// The offset the strip test steps through (0 for every other test).
        static HOST_DY: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    }

    struct Host(Way, f32);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let dy = self.1 + HOST_DY.with(|d| d.get());
            let probe = || {
                div()
                    .w(px(20.0))
                    .h(px(20.0))
                    .bg(hsla(0.6, 0.5, 0.5, 1.0))
                    .border_1()
                    .border_color(hsla(0.0, 0.0, 0.0, 1.0))
                    .rounded(px(4.0))
            };
            let moved = match self.0 {
                Way::Top => div()
                    .relative()
                    .top(px(dy))
                    .child(probe())
                    .into_any_element(),
                Way::Glide => glide(0.0, dy, probe()).into_any_element(),
                Way::Scaled(s) => glide_scaled(s, (0.5, 0.0), 0.0, dy, probe()).into_any_element(),
            };
            div()
                .size_full()
                .child(div().pl(px(10.0)).pt(px(10.0)).child(moved))
        }
    }

    /// The probe quad as painted: (left, top, width, height, corner radius, border) in device pixels. The scene is what the GPU
    /// draws, after GPUI's snapping; the layout bounds would not show the snap.
    fn painted(cx: &mut TestAppContext, way: Way, scale: f32, dy: f32) -> [f32; 6] {
        let (_view, vcx) = cx.add_window_view(move |_, _| Host(way, dy));
        vcx.simulate_scale_factor_change(scale);
        vcx.update(|window, _| window.refresh());
        vcx.run_until_parked();
        vcx.update(|window, _| {
            let q = window
                .painted_quads()
                .into_iter()
                .find(|q| q.bounds.size.width.0 > 10.0 && q.bounds.size.width.0 < 100.0 * scale)
                .expect("probe quad");
            [
                q.bounds.origin.x.0,
                q.bounds.origin.y.0,
                q.bounds.size.width.0,
                q.bounds.size.height.0,
                q.corner_radii.top_left.0,
                q.border_widths.top.0,
            ]
        })
    }

    #[gpui::test]
    fn a_top_offset_steps_by_whole_device_pixels_in_the_scene(cx: &mut TestAppContext) {
        // 0.3 pt at 150 % is 0.45 device pixels: `top` rounds it away, so the painted quad does not move at all.
        let rest = painted(cx, Way::Top, 1.5, 0.0)[1];
        let moved = painted(cx, Way::Top, 1.5, 0.3)[1];
        assert!(
            (moved - moved.round()).abs() < 1e-3,
            "on a whole pixel: {moved}"
        );
        assert!((moved - rest).abs() < 1.0, "{moved} {rest}");
    }

    #[gpui::test]
    fn a_glide_moves_the_painted_quad_by_the_exact_fraction(cx: &mut TestAppContext) {
        let rest = painted(cx, Way::Glide, 1.5, 0.0);
        for dy in [0.1_f32, 0.3, 0.5, 7.77] {
            let q = painted(cx, Way::Glide, 1.5, dy);
            assert!(
                (q[1] - (rest[1] + dy * 1.5)).abs() < 1e-3,
                "painted top {} for dy {dy}, rest {}",
                q[1],
                rest[1]
            );
            assert_eq!(
                (q[0], q[2], q[3]),
                (rest[0], rest[2], rest[3]),
                "only the vertical position moves"
            );
        }
        let q = painted(cx, Way::Glide, 1.5, 0.1);
        assert!(
            (q[1] - q[1].round()).abs() > 0.01,
            "a move of 0.15 device pixels is painted off the grid: {}",
            q[1]
        );
    }

    #[gpui::test]
    fn a_settled_glide_is_the_plain_frame(cx: &mut TestAppContext) {
        let plain = painted(cx, Way::Top, 1.5, 0.0);
        assert_eq!(plain, painted(cx, Way::Glide, 1.5, 0.0));
        assert_eq!(plain, painted(cx, Way::Scaled(1.0), 1.5, 0.0));
    }

    #[gpui::test]
    fn a_scale_is_about_the_anchor_and_scales_the_corners_and_the_border(cx: &mut TestAppContext) {
        let rest = painted(cx, Way::Glide, 2.0, 0.0);
        let q = painted(cx, Way::Scaled(0.92), 2.0, 0.0);
        let s = 0.92;
        assert!(
            (q[2] - rest[2] * s).abs() < 1e-3 && (q[3] - rest[3] * s).abs() < 1e-3,
            "size {q:?} {rest:?}"
        );
        // The top edge's middle stays where it was.
        let (mid_rest, mid) = (rest[0] + rest[2] / 2.0, q[0] + q[2] / 2.0);
        assert!(
            (mid - mid_rest).abs() < 1e-3,
            "the anchor stays: {mid} {mid_rest}"
        );
        assert!(
            (q[1] - rest[1]).abs() < 1e-3,
            "the top edge stays: {} {}",
            q[1],
            rest[1]
        );
        assert!((q[4] - rest[4] * s).abs() < 1e-3, "radius scales");
        assert!((q[5] - rest[5] * s).abs() < 1e-3, "border scales");
    }

    /// The frame strip (QUALITY-BAR §5): a box rising 24 pt on a decelerating path, one row per 60 Hz frame, at 150 %, read from
    /// the painted scene. `top` is the old way, `glide` the new one. Run with `--nocapture` to see the strip in device pixels.
    #[gpui::test]
    fn frame_strip_at_150_percent(cx: &mut TestAppContext) {
        const FRAMES: usize = 24;
        let rise = |f: usize| 24.0 * (1.0 - f as f32 / FRAMES as f32).powi(3);
        let strip = |cx: &mut TestAppContext, way: Way| -> Vec<f32> {
            let (_view, vcx) = cx.add_window_view(move |_, _| Host(way, 0.0));
            vcx.simulate_scale_factor_change(1.5);
            (0..=FRAMES)
                .map(|f| {
                    HOST_DY.with(|d| d.set(rise(f)));
                    vcx.update(|window, _| window.refresh());
                    vcx.run_until_parked();
                    vcx.update(|window, _| {
                        window
                            .painted_quads()
                            .into_iter()
                            .find(|q| q.bounds.size.width.0 > 10.0)
                            .expect("probe")
                            .bounds
                            .origin
                            .y
                            .0
                    })
                })
                .collect()
        };
        let (old, new) = (strip(cx, Way::Top), strip(cx, Way::Glide));
        println!("frame  dy(pt)  top(device px)  glide(device px)");
        for f in 0..=FRAMES {
            println!(
                "{f:>5}  {:>6.2}  {:>14.2}  {:>16.2}",
                rise(f),
                old[f],
                new[f]
            );
        }
        let steps = |v: &[f32]| v.windows(2).filter(|w| (w[1] - w[0]).abs() > 1e-3).count();
        assert!(
            old.iter().all(|y| (y - y.round()).abs() < 1e-3),
            "top paints on whole device pixels: {old:?}"
        );
        assert!(
            steps(&new) > steps(&old),
            "the glide moves on more frames: {} against {}",
            steps(&new),
            steps(&old)
        );
        assert!(
            new.iter().any(|y| (y - y.round()).abs() > 0.05),
            "the glide leaves the grid"
        );
        let exact = |f: usize| new[FRAMES] + rise(f) * 1.5;
        assert!(
            (0..=FRAMES).all(|f| (new[f] - exact(f)).abs() < 0.01),
            "the glide follows the path exactly"
        );
        assert!(
            (0..=FRAMES).any(|f| (old[f] - exact(f)).abs() > 0.3),
            "top is off the path by a visible part of a pixel"
        );
        assert_eq!(old[FRAMES], new[FRAMES], "the settled frame is the same");
    }
}
