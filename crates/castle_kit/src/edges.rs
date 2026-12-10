// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The kit's edges: `kit_edge` (a stroke just inside a shape, 1 pt, or 2 pt on a full card edge) and the chrome of a text field
//! (`field_chrome`). Mac twin: `Components/Edges.swift` (`kitEdge`, `kitFieldChrome`).

use crate::{animate_to, reduce_motion::motion, Theme, ThemeExt as _};
use castle_tokens::{color, size, ColorToken, Spring};
use gpui::{div, prelude::*, px, App, Div, ElementId, Window};

/// How strongly an edge draws: `Full` for a control's edge, `Soft` (0.6) for a whole card that must read apart without becoming the
/// loudest line of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeEmphasis {
    Full,
    Soft,
}

impl EdgeEmphasis {
    pub fn opacity(self) -> f32 {
        match self {
            EdgeEmphasis::Full => 1.0,
            EdgeEmphasis::Soft => 0.6,
        }
    }
}

/// The stroke width: 2 pt when full and on a card-radius shape, else 1 pt (`Edges.swift:35`).
pub fn edge_width(emphasis: EdgeEmphasis, card_radius: bool) -> f32 {
    if emphasis == EdgeEmphasis::Full && card_radius { size::FOCUS_RING } else { size::CONTRAST_STROKE }
}

/// The opacity an edge draws at: off is 0; Increase Contrast draws every edge at full strength.
pub fn edge_opacity(on: bool, emphasis: EdgeEmphasis, increased_contrast: bool) -> f32 {
    if !on {
        0.0
    } else if increased_contrast {
        1.0
    } else {
        emphasis.opacity()
    }
}

/// An edge laid over a shape of `radius` (put it as a child of a `relative` box; it takes no room and no clicks). It eases on `snappy`
/// when `on` changes. `key` must be unique on screen.
#[allow(clippy::too_many_arguments)]
pub fn kit_edge(key: impl Into<ElementId>, on: bool, token: &ColorToken, emphasis: EdgeEmphasis, radius: f32, theme: &Theme, window: &mut Window, cx: &mut App) -> Div {
    let scale = window.scale_factor();
    let target = edge_opacity(on, emphasis, theme.increased_contrast);
    let level = animate_to(key, target, target, Spring::Snappy, motion(cx).speed, window, cx);
    let card = (radius - 10.0).abs() < f32::EPSILON;
    div().absolute().inset_0().rounded(px(radius)).border(px(crate::pixel::snap_line(edge_width(emphasis, card), scale))).border_color(theme.color(token)).opacity(level)
}

/// The numbers of a field's chrome.
pub mod field {
    use castle_tokens::{metrics::S8, size};
    pub const MIN_HEIGHT: f32 = size::CONTROL_REGULAR;
    pub const PAD_X: f32 = S8;
    /// A several-line field has 6 pt above and below (`s8 - 2`).
    pub const PAD_Y_MULTI: f32 = S8 - 2.0;
    pub const RADIUS: f32 = 6.0;
}

/// The look a field draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FieldLook {
    pub focused: bool,
    pub multiline: bool,
    pub disabled: bool,
    pub borderless: bool,
    /// The approval card's flat grey well. Off (the default) is the Mac `KitTextField`: clear with a hairline, a sunken fill and the accent edge only while focused.
    pub card: bool,
}

/// The box of a field: padding, minimum height, radius, and what it draws. The newest Mac `KitFieldChrome` (`Edges.swift:53-78`): a
/// sunken fill with the ground-hover tint over it and no line at rest; a 1 pt accent edge while focused (Increase Contrast keeps the
/// same edge). Disabled fades to the one disabled opacity. The edge here is on or off at once; [`animated_field_chrome`] fades it on
/// `snappy` like the Mac.
pub fn field_chrome(look: FieldLook, scale: f32, theme: &Theme) -> Div {
    field_chrome_at(look, if look.focused && !look.disabled { 1.0 } else { 0.0 }, scale, theme)
}

/// [`field_chrome`] whose focus edge fades: the level moves toward focused on `snappy` under `key` (unique on screen).
pub fn animated_field_chrome(key: impl Into<ElementId>, look: FieldLook, window: &mut Window, cx: &mut App) -> Div {
    let target = if look.focused && !look.disabled { 1.0 } else { 0.0 };
    let level = animate_to(key, target, target, Spring::Snappy, motion(cx).speed, window, cx);
    field_chrome_at(look, level, window.scale_factor(), &cx.theme())
}

fn field_chrome_at(look: FieldLook, edge_level: f32, scale: f32, theme: &Theme) -> Div {
    let mut el = div().relative().w_full().min_h(px(field::MIN_HEIGHT)).flex().flex_row().gap(px(castle_tokens::metrics::S8));
    el = if look.multiline { el.items_start().py(px(field::PAD_Y_MULTI)) } else { el.items_center() };
    if look.borderless {
        return el;
    }
    let radius = px(field::RADIUS);
    el = el.px(px(field::PAD_X)).rounded(radius);
    let width = px(crate::pixel::snap_line(size::CONTRAST_STROKE, scale));
    if look.card {
        el = el.bg(theme.color(&color::CARD2));
        // The hover tint over the sunken fill, and the accent edge on top: both take no room and no clicks.
        el = el.child(div().absolute().inset_0().rounded(radius).bg(theme.color(&color::HOVER)));
    } else {
        // Plain: a hairline at rest; the sunken fill and the accent edge arrive together with focus.
        el = el.child(div().absolute().inset_0().rounded(radius).bg(theme.color(&color::CARD2)).opacity(edge_level));
        el = el.child(div().absolute().inset_0().rounded(radius).border(width).border_color(theme.color(&color::SEP)));
    }
    if edge_level > 0.0 {
        el = el.child(div().absolute().inset_0().rounded(radius).border(width).border_color(theme.color(&color::ACCENT)).opacity(edge_level));
    }
    if look.disabled { el.opacity(castle_tokens::DISABLED_OPACITY) } else { el }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_is_plain_unless_it_asks_for_the_card_look() {
        assert!(!FieldLook::default().card, "C10-M1: the default is the Mac KitTextField (clear, hairline)");
    }

    #[test]
    fn a_full_edge_on_a_card_is_two_points_else_one() {
        assert_eq!(edge_width(EdgeEmphasis::Full, true), 2.0);
        assert_eq!(edge_width(EdgeEmphasis::Full, false), 1.0);
        assert_eq!(edge_width(EdgeEmphasis::Soft, true), 1.0);
    }

    #[test]
    fn soft_is_sixty_percent_and_increased_contrast_forces_full() {
        assert_eq!(edge_opacity(true, EdgeEmphasis::Soft, false), 0.6);
        assert_eq!(edge_opacity(true, EdgeEmphasis::Soft, true), 1.0);
        assert_eq!(edge_opacity(false, EdgeEmphasis::Full, true), 0.0);
    }
}
