// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The four surfaces (`SurfaceLevel`): fill, hairline, radius and shadow layers.

use crate::theme::{rgba_of, Theme};
use castle_tokens::{metrics::size, shadow::SurfaceLevel, Radius};
use gpui::{black, point, px, App, BoxShadow, Hsla, Pixels, Styled};

/// GPUI shadows for a level (nearest layer first).
pub fn shadows(level: SurfaceLevel, dark: bool) -> Vec<BoxShadow> {
    level
        .shadow(dark)
        .into_iter()
        .map(|l| BoxShadow {
            color: Hsla {
                a: l.opacity,
                ..black()
            },
            offset: point(px(0.0), px(l.y)),
            blur_radius: px(l.radius),
            spread_radius: px(0.0),
            inset: false,
        })
        .collect()
}

/// The radius in pixels (capsule: a very large one, which GPUI clamps to a half of the shorter side).
pub fn radius_px(r: Radius) -> Pixels {
    px(crate::system_look::radius_points(r).unwrap_or(10_000.0))
}

/// How far a corner of `radius` points is smoothed towards the Mac's continuous corner (RUI-KIT-SQ1). The Mac draws every radius
/// continuous; against a circular corner the difference is under 0.26 device pixels at 6 and 10 points (invisible) and up to 0.94 at the
/// paper radius of 18, so the smoothing ramps from 0 at the card radius to full at the paper radius and stays there above (0.6 brings the worst error to 0.49 px).
pub fn corner_smoothing_for(radius_points: f32) -> f32 {
    if radius_points >= CAPSULE_FROM {
        return 0.0;
    }
    if let Some(forced) = forced_smoothing() {
        return if radius_points >= CARD_RADIUS {
            forced
        } else {
            0.0
        };
    }
    // A ramp from the card radius to the paper radius, so a radius that grows (a pane morphing) never jumps.
    PAPER_SMOOTHING * ((radius_points - CARD_RADIUS) / (PAPER_RADIUS - CARD_RADIUS)).clamp(0.0, 1.0)
}

/// `CASTLE_CORNER_SMOOTHING=<0..1>` forces the smoothing of every radius from the card radius up (0 = the circular corners of before), read once:
/// for pictures that compare the two (`tools/sq1/corners.py`).
fn forced_smoothing() -> Option<f32> {
    static FORCED: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    *FORCED.get_or_init(|| {
        std::env::var("CASTLE_CORNER_SMOOTHING")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .map(|v| v.clamp(0.0, 1.0))
    })
}

/// The smoothing of the paper radius.
pub const PAPER_SMOOTHING: f32 = 0.6;
/// The smoothing starts above the control radius (8) and is full from the container radius (22): the corners SwiftUI draws `.continuous`.
const CARD_RADIUS: f32 = 8.0;
const PAPER_RADIUS: f32 = 22.0;
/// A radius from here on is a capsule (round ends): a smoothed corner would not fit, so it stays circular.
const CAPSULE_FROM: f32 = 1000.0;

/// Sets a token radius and its corner smoothing together.
pub trait RoundedRadiusExt: Styled + Sized {
    fn rounded_radius(self, r: Radius) -> Self {
        self.rounded(radius_px(r))
            .corner_smoothing(corner_smoothing_for(
                crate::system_look::radius_points(r).unwrap_or(10_000.0),
            ))
    }
}

impl<T: Styled + Sized> RoundedRadiusExt for T {}

/// Styles an element as one surface level: fill, radius, shadow and hairline.
pub trait SurfaceExt: Styled + Sized {
    fn surface(self, level: SurfaceLevel, theme: &Theme) -> Self {
        let mut s = self
            .bg(theme.color(level.fill()))
            .rounded_radius(level.radius());
        let layers = shadows(level, theme.is_dark());
        if !layers.is_empty() {
            s = s.shadow(layers);
        }
        if let Some(stroke) = level.stroke() {
            let width = if theme.increased_contrast {
                crate::pixel::snap_line(size::CONTRAST_STROKE, crate::pixel::current_scale())
            } else {
                crate::pixel::current_hairline()
            };
            s = s.border_color(theme.color(stroke)).border(px(width));
        }
        s
    }
}

impl<T: Styled + Sized> SurfaceExt for T {}

/// Free function twin of [`SurfaceExt::surface`] for call chains that start with `div()`.
pub fn surface<E: Styled + Sized>(el: E, level: SurfaceLevel, cx: &App) -> E {
    use crate::theme::ThemeExt;
    el.surface(level, &cx.theme())
}

/// A hairline colour as GPUI colour, for dividers.
pub fn hairline(theme: &Theme) -> Hsla {
    rgba_of(theme.get_hairline())
}

impl Theme {
    fn get_hairline(&self) -> castle_tokens::Rgba {
        castle_tokens::color::SEP.value(self.appearance, self.increased_contrast)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floating_has_two_shadow_layers() {
        assert_eq!(shadows(SurfaceLevel::Popover, false).len(), 2);
        assert!(shadows(SurfaceLevel::Page, true).is_empty());
    }

    #[test]
    fn only_the_paper_radius_is_smoothed() {
        assert_eq!(corner_smoothing_for(0.0), 0.0);
        assert_eq!(corner_smoothing_for(6.0), 0.0);
        assert_eq!(corner_smoothing_for(8.0), 0.0);
        assert_eq!(corner_smoothing_for(22.0), PAPER_SMOOTHING);
        assert_eq!(corner_smoothing_for(28.0), PAPER_SMOOTHING);
        assert!(corner_smoothing_for(14.0) > 0.0 && corner_smoothing_for(14.0) < PAPER_SMOOTHING);
        assert_eq!(corner_smoothing_for(10_000.0), 0.0);
    }

    #[test]
    fn capsule_radius_is_huge() {
        assert!(radius_px(Radius::Capsule) > px(1000.0));
        assert_eq!(radius_px(Radius::Card), px(14.0));
    }
}
