// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Lucide icons (ISC) by Lucide file name; see `assets/icons/MAP.md` for the Blitz-to-Lucide names.

use gpui::{px, svg, Hsla, Pixels, Styled, Svg};

/// A name of an embedded icon, such as `"panel-left"`.
pub type Icon = &'static str;

/// An icon of `size` points drawn in `color`. Lucide icons are 24x24 line drawings with `currentColor`.
pub fn icon(name: Icon, size: f32, color: Hsla) -> Svg {
    let path = format!("icons/{name}.svg");
    svg()
        .path(path)
        .size(px(size))
        .flex_none()
        .text_color(color)
}

/// Helper for call sites that already hold pixels.
pub fn icon_px(name: Icon, size: Pixels, color: Hsla) -> Svg {
    icon(name, size.into(), color)
}
