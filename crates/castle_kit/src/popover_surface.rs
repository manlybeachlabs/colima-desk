// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The surface of a panel that floats over the window (Mac twin: `PopoverSurface` in BlitzKit): the usage card, the "i" note and the
//! Other options menu stand on it. Floating fill, ring and shadows from [`crate::floating`], radius card, and a padding the
//! caller picks (8 for the usage card, 4 for a menu, 12 for a note). It only draws the surface; placement and motion are the
//! [`crate::Popover`]'s.

use crate::{floating::floating_panel, Theme};
use castle_tokens::Radius;
use gpui::{prelude::*, px, Div};

/// The padding of a note ("i") on the Mac (`PopoverSurface` default).
pub const NOTE_PADDING: f32 = 12.0;

/// A floating surface of `width` points with `padding` all round.
pub fn popover_surface(theme: &Theme, width: f32, padding: f32, scale: f32) -> Div {
    floating_panel(theme, Radius::Card, scale)
        .w(px(width))
        .p(px(padding))
        .flex()
        .flex_col()
}
