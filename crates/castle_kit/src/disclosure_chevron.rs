// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The disclosure chevron: a 9 pt `chevron.right` in a 12 pt box that turns a quarter when its group opens, on `smooth`
//! (`DisclosureChevron` in `BlitzKit/Components/Marks.swift:100-107`). The sidebar's project and section headers swap
//! `chevron.right` / `chevron.down` in the 10 pt slot instead (`Sidebar/SidebarParts.swift:98,147-152`, on `settle`).

use crate::{animate_to, pixel, Theme};
use castle_tokens::{color, icon as icon_size, Spring};
use gpui::{div, prelude::*, px, svg, App, ElementId, IntoElement, Transformation, Window};
use std::f32::consts::FRAC_PI_2;

/// The chevron's 9 pt glyph in a `slot` pt box on a snapped origin, so its edges do not blur at 125 % or 175 % (K-H1). The glyph keeps
/// its whole-device-pixel size (no parity shrink: that made it one pixel small at 125 and 150 %, KIT-L1); in an odd gap it sits a
/// device pixel to one side, crisp. While it swaps (`opacity` under 1, not turning) it also grows from 85 %, as `.symbolEffect(.replace)`.
/// The scale is the window's as last noted (`pixel::note_scale`).
fn placed(
    path: &'static str,
    slot: f32,
    tint: gpui::Hsla,
    turn: f32,
    opacity: f32,
    hover: Option<(gpui::SharedString, gpui::Hsla)>,
) -> gpui::Div {
    let scale = pixel::current_scale();
    let side = pixel::dp(icon_size::CHEVRON, scale) / scale.max(0.1);
    let at = pixel::snap((slot - side) / 2.0, scale);
    if hover.is_none() && crate::symbols::installed() {
        // The Mac draws the system's chevron (`.font(.system(size: 9, weight: .semibold))`, turned by the same amount).
        let name = if path.contains("down") {
            "chevron.down"
        } else {
            "chevron.right"
        };
        let glyph = crate::icon("chevron-right", icon_size::CHEVRON, tint)
            .symbol(name)
            .point(9.0)
            .weight(crate::symbols::Weight::Semibold)
            .rotate(turn * 90.0);
        return div()
            .absolute()
            .inset_0()
            .opacity(opacity)
            .flex()
            .items_center()
            .justify_center()
            .child(glyph);
    }
    let mut glyph = svg()
        .path(path)
        .absolute()
        .top(px(at))
        .left(px(at))
        .size(px(side))
        .text_color(tint);
    if let Some((group, color)) = hover {
        glyph = glyph.group_hover(group, move |s| s.text_color(color));
    }
    let transform = if turn == 0.0 {
        let s = 0.85 + 0.15 * opacity;
        Transformation::scale(gpui::size(s, s))
    } else {
        Transformation::rotate(gpui::radians(turn * FRAC_PI_2))
    };
    div()
        .absolute()
        .inset_0()
        .opacity(opacity)
        .child(glyph.with_transformation(transform))
}

fn slot_box(slot: f32) -> gpui::Div {
    div().relative().size(px(slot)).flex_none()
}

/// A chevron in its 12 pt box. One that is first drawn already open or closed does not animate; one whose group changes while
/// it is on screen turns on `smooth` (slowed by `speed`) and keeps its speed if the group changes again mid-turn.
pub fn disclosure_chevron(
    open: bool,
    id: impl Into<ElementId>,
    speed: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let tint = theme.color(&color::TEXT3);
    let target = if open { 1.0 } else { 0.0 };
    let turn = animate_to(id, target, target, Spring::Smooth, speed, window, cx);
    pixel::note_scale(window.scale_factor());
    slot_box(icon_size::SMALL).child(placed(
        "icons/chevron-right-sf.svg",
        icon_size::SMALL,
        tint,
        turn,
        1.0,
        None,
    ))
}

/// A chevron turned by `turn` (0 closed, 1 open), for a caller that moves the number itself on an `Animated` spring (the
/// transcript's steps: GPUI's `with_spring` does not keep speed when the target changes). `tint` is the resting colour; with
/// `hover` it takes the second colour while the pointer is over the named group (a step row's chevron turns secondary).
pub fn disclosure_chevron_at(
    turn: f32,
    tint: gpui::Hsla,
    hover: Option<(gpui::SharedString, gpui::Hsla)>,
) -> impl IntoElement {
    slot_box(icon_size::SMALL).child(placed(
        "icons/chevron-right-sf.svg",
        icon_size::SMALL,
        tint,
        turn,
        1.0,
        hover,
    ))
}

/// How visible the old and the new glyph are while a swap is `progress` (0 to 1) along: the old one leaves in the first 40 %,
/// the new one comes in over the rest (`.symbolEffect(.replace)`: the old leaves first, the new starts a little before it is gone).
pub fn replace_levels(progress: f32) -> (f32, f32) {
    let p = progress.clamp(0.0, 1.0);
    (
        (1.0 - p / 0.4).clamp(0.0, 1.0),
        ((p - 0.3) / 0.7).clamp(0.0, 1.0),
    )
}

/// A header's chevron: `chevron.down` open, `chevron.right` folded, swapped with a crossfade (not turned), 9 pt in the 10 pt slot
/// (`SidebarParts.swift:147-152`, `.contentTransition(.symbolEffect(.replace))`, animated with the row's fold on `settle`, `:98`).
/// `id` keeps the swap's place.
pub fn symbol_chevron(
    open: bool,
    id: impl Into<ElementId>,
    speed: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let slot = icon_size::SMALL - 2.0;
    let target = if open { 1.0 } else { 0.0 };
    let progress = animate_to(id, target, target, Spring::Settle, speed, window, cx);
    pixel::note_scale(window.scale_factor());
    let tint = theme.color(&color::TEXT3);
    // Going open the right chevron is the old glyph and the down one the new; going closed it is the other way round.
    let (old_level, new_level) = replace_levels(if open { progress } else { 1.0 - progress });
    let (right_level, down_level) = if open {
        (old_level, new_level)
    } else {
        (new_level, old_level)
    };
    slot_box(slot)
        .child(placed(
            "icons/chevron-right-sf.svg",
            slot,
            tint,
            0.0,
            right_level,
            None,
        ))
        .child(placed(
            "icons/chevron-down-sf.svg",
            slot,
            tint,
            0.0,
            down_level,
            None,
        ))
}

/// A still `chevron.right` / `chevron.down` in the 10 pt slot, with no swap motion (a submenu row's trailing chevron).
pub fn still_chevron(open: bool, theme: &Theme) -> impl IntoElement {
    let slot = icon_size::SMALL - 2.0;
    let path = if open {
        "icons/chevron-down-sf.svg"
    } else {
        "icons/chevron-right-sf.svg"
    };
    slot_box(slot).child(placed(
        path,
        slot,
        theme.color(&color::TEXT3),
        0.0,
        1.0,
        None,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swap_hands_over_from_the_old_glyph_to_the_new() {
        assert_eq!(replace_levels(0.0), (1.0, 0.0));
        assert_eq!(replace_levels(1.0), (0.0, 1.0));
        let (old, new) = replace_levels(0.35);
        assert!(
            old < 0.2 && new < 0.1,
            "the old one is nearly gone before the new is seen: {old} {new}"
        );
    }
}
