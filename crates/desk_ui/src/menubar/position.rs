// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Where the panel opens (linux-S31).

use gpui::{point, px, Bounds, Pixels, Point, Size};

/// The panel is 320 points wide.
pub const PANEL_WIDTH: f32 = 320.0;
/// The gap to the screen's edge, and to the pointer.
pub const PANEL_MARGIN: f32 = 8.0;

/// The top-left corner of the panel of size `panel`, for a click at `pointer` (screen points) on a screen of bounds `screen`.
///
/// * With a pointer, the panel's top edge is under it when the pointer is in the top half of the screen (a top bar) and its bottom edge
///   is above it otherwise (a bottom panel), centred on the pointer and kept `PANEL_MARGIN` inside the screen.
/// * With no pointer (`None`, or the `0, 0` some desktops send), the panel sits at the top right, `PANEL_MARGIN` from the edges.
pub fn panel_origin(
    pointer: Option<(f32, f32)>,
    screen: Bounds<Pixels>,
    panel: Size<Pixels>,
) -> Point<Pixels> {
    let (left, top) = (f32::from(screen.origin.x), f32::from(screen.origin.y));
    let (width, height) = (f32::from(screen.size.width), f32::from(screen.size.height));
    let (pw, ph) = (f32::from(panel.width), f32::from(panel.height));
    let clamp_x = |x: f32| {
        x.clamp(
            left + PANEL_MARGIN,
            (left + width - pw - PANEL_MARGIN).max(left + PANEL_MARGIN),
        )
    };
    let clamp_y = |y: f32| {
        y.clamp(
            top + PANEL_MARGIN,
            (top + height - ph - PANEL_MARGIN).max(top + PANEL_MARGIN),
        )
    };
    match pointer.filter(|&(x, y)| !(x == 0.0 && y == 0.0)) {
        Some((x, y)) => {
            let below = y - top < height / 2.0;
            let y = if below {
                y + PANEL_MARGIN
            } else {
                y - ph - PANEL_MARGIN
            };
            point(px(clamp_x(x - pw / 2.0)), px(clamp_y(y)))
        }
        None => point(px(clamp_x(left + width)), px(top + PANEL_MARGIN)),
    }
}
