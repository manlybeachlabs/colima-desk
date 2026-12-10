// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The current appearance as a GPUI global, and the conversion from token colours to GPUI colours.

use castle_tokens::{Appearance, ColorToken, Rgba};
use gpui::{App, Global, Hsla};

/// Which appearance the window draws in, and whether Increase Contrast is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub appearance: Appearance,
    pub increased_contrast: bool,
}

impl Global for Theme {}

impl Theme {
    pub fn new(appearance: Appearance) -> Self {
        Self {
            appearance,
            increased_contrast: false,
        }
    }

    /// The appearance with the system's Increase Contrast setting (see [`system_increased_contrast`]).
    pub fn system(appearance: Appearance) -> Self {
        Self {
            appearance,
            increased_contrast: system_increased_contrast(),
        }
    }

    pub fn is_dark(&self) -> bool {
        self.appearance.is_dark()
    }

    /// A token colour in the current appearance.
    pub fn color(&self, token: &ColorToken) -> Hsla {
        rgba_of(token.value(self.appearance, self.increased_contrast))
    }
}

/// Whether the person turned on Increase Contrast, as the platform layer reported it (`reduce_motion::set_system_high_contrast`);
/// `CASTLE_CONTRAST=1` forces it on any system, `0` forces it off. The kit reads no operating-system setting itself.
pub fn system_increased_contrast() -> bool {
    if let Ok(v) = std::env::var("CASTLE_CONTRAST") {
        return v == "1";
    }
    crate::reduce_motion::system_high_contrast()
}

/// A token colour as a GPUI colour (straight, not premultiplied alpha).
pub fn rgba_of(c: Rgba) -> Hsla {
    let [r, g, b, a] = c.to_f32();
    gpui::Rgba { r, g, b, a }.into()
}

/// `cx.theme()` and `cx.color(&token)` on the app context.
pub trait ThemeExt {
    fn theme(&self) -> Theme;
    fn color(&self, token: &ColorToken) -> Hsla {
        self.theme().color(token)
    }
}

impl ThemeExt for App {
    fn theme(&self) -> Theme {
        *self.global::<Theme>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use castle_tokens::color;

    #[test]
    fn token_colors_convert_with_alpha() {
        let t = Theme::new(Appearance::Dark);
        let h = t.color(&color::SEP);
        assert!((h.a - 0.10).abs() < 1e-6);
        assert!((h.l - 1.0).abs() < 1e-3, "white in dark");
        let g = Theme::new(Appearance::Light).color(&color::CARD);
        assert!((g.l - 1.0).abs() < 1e-6 && g.a == 1.0);
    }

    #[test]
    fn contrast_changes_the_value() {
        let normal = Theme::new(Appearance::Light);
        let high = Theme {
            increased_contrast: true,
            ..normal
        };
        assert_ne!(normal.color(&color::SEP).a, high.color(&color::SEP).a);
    }
}
