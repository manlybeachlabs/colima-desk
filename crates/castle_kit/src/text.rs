// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The type styles on GPUI elements.

use castle_tokens::{FontFamily, TextStyle};
use gpui::{px, FontWeight, Styled};

/// Maps a CSS-style weight to GPUI's.
pub fn weight_of(css: u16) -> FontWeight {
    match css {
        0..=450 => FontWeight::NORMAL,
        451..=550 => FontWeight::MEDIUM,
        551..=650 => FontWeight::SEMIBOLD,
        _ => FontWeight::BOLD,
    }
}

/// A line height in points as whole device pixels at `scale` (T-M1): at 125, 150 and 175 % a token such as 13 or 15 is a half pixel,
/// and with GPUI's half-leading every baseline of a wrapped paragraph then lands on a half pixel and blurs.
pub fn snapped_line_height(points: f32, scale: f32) -> f32 {
    crate::pixel::snap(points, scale)
}

/// [`snapped_line_height`] at the window's scale as last noted (`pixel::note_scale`; 1 before the first paint).
pub fn line_px(points: f32) -> f32 {
    snapped_line_height(points, crate::pixel::current_scale())
}

/// Sets family, size and weight of one style.
pub trait TextStyleExt: Styled + Sized {
    fn text_style(mut self, style: TextStyle) -> Self {
        let family = match style.family() {
            FontFamily::Text => "Inter",
            FontFamily::Mono => "JetBrains Mono",
        };
        let weight = style.weight();
        self = self
            .font_family(family)
            .text_size(px(style.size()))
            .line_height(px(line_px(style.line_height())))
            .font_weight(weight_of(weight));
        self
    }
}

impl<T: Styled + Sized> TextStyleExt for T {}

/// The extra tracking of a style in points (none in Colima Desk: every style is 0). GPUI text has no letter spacing; [`crate::tracked_text`] paints glyphs with one if a style ever needs it.
pub fn tracking(style: TextStyle) -> f32 {
    style.tracking()
}

/// Free function twin of [`TextStyleExt::text_style`].
pub fn text_style<E: Styled + Sized>(el: E, style: TextStyle) -> E {
    el.text_style(style)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_token_line_height_is_whole_device_pixels() {
        for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0] {
            for style in TextStyle::ALL {
                for h in [style.line_height(), 15.0, 18.0, 20.0] {
                    let device = snapped_line_height(h, scale) * scale;
                    assert!(
                        (device - device.round()).abs() < 1e-3,
                        "{h} at {scale} gives {device} device pixels"
                    );
                    assert!(
                        (snapped_line_height(h, scale) - h).abs() <= 0.5 / scale + 1e-4,
                        "snapping moves a line at most half a device pixel"
                    );
                }
            }
        }
    }

    #[test]
    fn no_style_carries_tracking() {
        for style in TextStyle::ALL {
            assert_eq!(tracking(style), 0.0);
        }
    }

    #[test]
    fn weights() {
        assert_eq!(weight_of(400), FontWeight::NORMAL);
        assert_eq!(weight_of(600), FontWeight::SEMIBOLD);
        assert_eq!(weight_of(700), FontWeight::BOLD);
    }
}
