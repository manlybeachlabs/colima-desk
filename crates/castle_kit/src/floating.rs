// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The floating surface, opaque on every platform: menus, popovers, toasts and sheets stand on it. The Swift app lets the system draw
//! these; here they are one solid fill (`color::POPOVER`, or `SHEET` for a sheet), a hairline and soft shadows, so they look alike
//! everywhere. Colima Desk uses glass only for the navigation layer, drawn as the palette's opaque glass fill (`color::GLASS_OPAQUE`).

use crate::{
    surface::{shadows, RoundedRadiusExt, SurfaceExt},
    theme::{rgba_of, Theme},
};
use castle_tokens::{color, metrics::size, shadow::SurfaceLevel, Radius};
use gpui::{div, prelude::*, px, Div, Hsla, Pixels};

/// The fill of a floating surface in this appearance. Never translucent.
pub fn floating_fill(theme: &Theme) -> Hsla {
    theme.color(&color::POPOVER)
}

/// A floating surface of radius `radius` at window scale `scale`: fill, ring (1 device pixel, the contrast stroke under Increase Contrast) and shadows. Blocks the pointer from
/// reaching what is under it.
pub fn floating_panel(theme: &Theme, radius: Radius, scale: f32) -> Div {
    let width = if theme.increased_contrast {
        crate::pixel::snap_line(size::CONTRAST_STROKE, scale)
    } else {
        crate::pixel::hairline(scale)
    };
    div()
        .bg(floating_fill(theme))
        .rounded_radius(radius)
        .shadow(shadows(SurfaceLevel::Popover, theme.is_dark()))
        .border(px(width))
        .border_color(rgba_of(
            color::SEP.value(theme.appearance, theme.increased_contrast),
        ))
        .occlude()
}

/// A sheet's surface: the `sheet` fill, the corner macOS draws for a sheet (26), the hairline that shows in dark and soft shadows.
pub fn sheet_panel(theme: &Theme, scale: f32) -> Div {
    let width = if theme.increased_contrast {
        crate::pixel::snap_line(size::CONTRAST_STROKE, scale)
    } else {
        crate::pixel::hairline(scale)
    };
    div()
        .bg(theme.color(&color::SHEET))
        .rounded_radius(Radius::System)
        .shadow(shadows(SurfaceLevel::Sheet, theme.is_dark()))
        .border(px(width))
        .border_color(rgba_of(
            color::SHEET_EDGE.value(theme.appearance, theme.increased_contrast),
        ))
        .occlude()
}

/// The floating surface on any element that takes children, for callers that set their own radius.
pub trait FloatingSurfaceExt: Styled + Sized {
    fn floating_surface(self, theme: &Theme, radius: f32) -> Self {
        self.surface(SurfaceLevel::Popover, theme)
            .rounded(Pixels::from(radius))
            .corner_smoothing(crate::surface::corner_smoothing_for(radius))
    }
}

impl<T: Styled + Sized> FloatingSurfaceExt for T {}

#[cfg(test)]
mod tests {
    use super::*;
    use castle_tokens::Appearance;

    #[test]
    fn the_floating_fill_is_solid_on_every_appearance() {
        for appearance in [Appearance::Light, Appearance::Dark] {
            for contrast in [false, true] {
                let theme = Theme {
                    appearance,
                    increased_contrast: contrast,
                };
                assert_eq!(floating_fill(&theme).a, 1.0, "{appearance:?} contrast {contrast}: a floating surface never lets the window through");
            }
        }
    }

    #[test]
    fn light_is_white_and_dark_is_the_sheet_grey() {
        let light = floating_fill(&Theme::new(Appearance::Light));
        let dark = floating_fill(&Theme::new(Appearance::Dark));
        assert!(light.l > 0.99);
        assert!(
            dark.l > 0.15 && dark.l < 0.2,
            "#2A2B30, got lightness {}",
            dark.l
        );
    }
}
