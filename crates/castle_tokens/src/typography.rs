//! Type. Port of `CastleScale` (`CastleScale.swift:7-47`): six sizes; weights 400 body, 500 labels and row names, 600 titles and
//! primary buttons. The Swift app uses the system font. The Rust app asks the desktop for its UI font once at start
//! (`desk_platform::font`: GNOME's `font-name`, else fontconfig's `system-ui` on Linux; the system font on the Mac) and calls
//! [`set_text_family`] with the answer; Inter (bundled, OFL-1.1) is what it falls back to when the desktop names nothing or the
//! family is not installed. Code stays in JetBrains Mono (bundled). Nothing else in the app names a family: every text goes through
//! [`FontFamily::name`].

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::RwLock;

/// The bundled text font: the family when the desktop names none, or one that is not installed.
pub const FALLBACK_TEXT_FAMILY: &str = "Inter";

/// The name GPUI gives the platform's own UI font (SF Pro on the Mac); see `gpui::font_name_with_fallbacks`.
pub const SYSTEM_UI_FAMILY: &str = ".SystemUIFont";

/// The text family in use. Leaked on the (rare) set, so [`FontFamily::name`] can stay `&'static str`.
static TEXT_FAMILY: RwLock<&'static str> = RwLock::new(FALLBACK_TEXT_FAMILY);

/// The size of the body text the design is drawn for: 13 points, the Mac's system size.
pub const DESIGN_BODY_SIZE: f32 = 13.0;

/// How much bigger or smaller than the design every text (not code) is drawn, as `f32` bits; 0 until first asked or set.
static TEXT_SCALE: AtomicU32 = AtomicU32::new(0);

/// The environment variable that sets the scale when the app has not (a test run at the size a desktop draws: `COLIMA_DESK_TEXT_SCALE=1.13
/// cargo test -p desk_ui`).
pub const TEXT_SCALE_ENV: &str = "COLIMA_DESK_TEXT_SCALE";

/// The scale that makes the body text as big as the desktop's own UI text (`desktop_body_px`, in pixels): Ubuntu's 11 pt at 96 dpi is
/// 14.67 px, so its apps' text is 1.13 times the 13 of the design. Kept between 0.9 and 1.4 so an odd setting cannot break the layout.
pub fn scale_for_desktop_body(desktop_body_px: f32) -> f32 {
    if desktop_body_px.is_finite() && desktop_body_px > 0.0 {
        (desktop_body_px / DESIGN_BODY_SIZE).clamp(0.9, 1.4)
    } else {
        1.0
    }
}

/// Sets the text scale for the rest of the run (call once at start, with the family).
pub fn set_text_scale(scale: f32) {
    let scale = if scale.is_finite() {
        scale.clamp(0.9, 1.4)
    } else {
        1.0
    };
    TEXT_SCALE.store(scale.to_bits(), Ordering::Relaxed);
}

/// The text scale in use now (1 unless the desktop's text is bigger or smaller than the design's).
pub fn text_scale() -> f32 {
    let bits = TEXT_SCALE.load(Ordering::Relaxed);
    if bits != 0 {
        return f32::from_bits(bits);
    }
    let from_env = std::env::var(TEXT_SCALE_ENV)
        .ok()
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|s| s.is_finite())
        .map_or(1.0, |s| s.clamp(0.9, 1.4));
    TEXT_SCALE.store(from_env.to_bits(), Ordering::Relaxed);
    from_env
}

/// `points` of the design as text of this run draws it: `points` times the text scale (for a size a kit part sets by hand).
pub fn scaled(points: f32) -> f32 {
    points * text_scale()
}

/// Which family the text uses: `wanted` (what the desktop's UI font is called) when it is the system font or `installed` says the
/// family is there, else Inter. Pure, so a test can try every case.
pub fn resolve_text_family(wanted: Option<&str>, installed: impl Fn(&str) -> bool) -> String {
    match wanted.map(str::trim).filter(|w| !w.is_empty()) {
        Some(w) if w == SYSTEM_UI_FAMILY || installed(w) => w.to_string(),
        _ => FALLBACK_TEXT_FAMILY.to_string(),
    }
}

/// Sets the text family for the rest of the run (call once at start, before the first window).
pub fn set_text_family(family: &str) {
    let chosen: &'static str = if family == FALLBACK_TEXT_FAMILY {
        FALLBACK_TEXT_FAMILY
    } else {
        Box::leak(family.to_string().into_boxed_str())
    };
    *TEXT_FAMILY.write().unwrap_or_else(|e| e.into_inner()) = chosen;
}

/// The text family in use now.
pub fn text_family() -> &'static str {
    *TEXT_FAMILY.read().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontFamily {
    /// The text font: the desktop's UI font, else Inter ([`text_family`]).
    Text,
    /// JetBrains Mono.
    Mono,
}

impl FontFamily {
    pub fn name(self) -> &'static str {
        match self {
            FontFamily::Text => text_family(),
            FontFamily::Mono => "JetBrains Mono",
        }
    }
}

/// The six sizes by name (`CastleScale.Name`), each with the weights the design uses, plus mono.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextStyle {
    /// 11: section labels, pills, the line under a row.
    Caption,
    /// 11, semibold: badges, group titles (`Components.swift:29`, `:212`).
    CaptionSemibold,
    /// 13: rows, buttons, the sidebar, sheet text.
    Body,
    /// 13, medium: labels and row names.
    BodyMedium,
    /// 13, semibold: primary buttons.
    BodySemibold,
    /// 15: a sheet's lead line, a card value.
    Callout,
    /// 15, semibold.
    CalloutSemibold,
    /// 19, medium: the state word of a page head.
    StateWord,
    /// 20, semibold: a sheet title, an error title, a page title.
    Title,
    /// 28: a welcome screen.
    LargeTitle,
    /// 12 mono: code, paths, hashes (Rust-side: Swift uses the system's monospaced font).
    Mono,
}

impl TextStyle {
    pub const ALL: [TextStyle; 11] = [
        TextStyle::Caption,
        TextStyle::CaptionSemibold,
        TextStyle::Body,
        TextStyle::BodyMedium,
        TextStyle::BodySemibold,
        TextStyle::Callout,
        TextStyle::CalloutSemibold,
        TextStyle::StateWord,
        TextStyle::Title,
        TextStyle::LargeTitle,
        TextStyle::Mono,
    ];

    /// The design's size, before the text scale.
    pub const fn design_size(self) -> f32 {
        match self {
            TextStyle::Caption | TextStyle::CaptionSemibold => 11.0,
            TextStyle::Body | TextStyle::BodyMedium | TextStyle::BodySemibold => 13.0,
            TextStyle::Callout | TextStyle::CalloutSemibold => 15.0,
            TextStyle::StateWord => 19.0,
            TextStyle::Title => 20.0,
            TextStyle::LargeTitle => 28.0,
            TextStyle::Mono => 12.0,
        }
    }

    /// The size in points as drawn: the design's, times the text scale (code is not scaled).
    pub fn size(self) -> f32 {
        match self {
            TextStyle::Mono => self.design_size(),
            _ => scaled(self.design_size()),
        }
    }

    /// CSS-style weight: 400 regular, 500 medium, 600 semibold.
    pub const fn weight(self) -> u16 {
        match self {
            TextStyle::Caption
            | TextStyle::Body
            | TextStyle::Callout
            | TextStyle::LargeTitle
            | TextStyle::Mono => 400,
            TextStyle::BodyMedium | TextStyle::StateWord => 500,
            TextStyle::CaptionSemibold
            | TextStyle::BodySemibold
            | TextStyle::CalloutSemibold
            | TextStyle::Title => 600,
        }
    }

    /// One line's height in points: the system font sets about 1.2 times the size, rounded up to a whole point.
    pub const fn design_line_height(self) -> f32 {
        match self {
            TextStyle::Caption | TextStyle::CaptionSemibold => 14.0,
            TextStyle::Body | TextStyle::BodyMedium | TextStyle::BodySemibold => 16.0,
            TextStyle::Callout | TextStyle::CalloutSemibold => 19.0,
            TextStyle::StateWord => 24.0,
            TextStyle::Title => 25.0,
            TextStyle::LargeTitle => 34.0,
            TextStyle::Mono => 16.0,
        }
    }

    /// One line's height as drawn: the design's, times the text scale, to a whole point (code is not scaled).
    pub fn line_height(self) -> f32 {
        match self {
            TextStyle::Mono => self.design_line_height(),
            _ => scaled(self.design_line_height()).round(),
        }
    }

    pub const fn tracking(self) -> f32 {
        0.0
    }

    pub const fn family(self) -> FontFamily {
        match self {
            TextStyle::Mono => FontFamily::Mono,
            _ => FontFamily::Text,
        }
    }

    /// The Swift way to ask for it: `Font.castle(.body, .medium)`.
    pub const fn swift_name(self) -> &'static str {
        match self {
            TextStyle::Caption => "caption",
            TextStyle::CaptionSemibold => "caption, semibold",
            TextStyle::Body => "body",
            TextStyle::BodyMedium => "body, medium",
            TextStyle::BodySemibold => "body, semibold",
            TextStyle::Callout => "callout",
            TextStyle::CalloutSemibold => "callout, semibold",
            TextStyle::StateWord => "stateWord, medium",
            TextStyle::Title => "title, semibold",
            TextStyle::LargeTitle => "largeTitle",
            TextStyle::Mono => "(monospaced)",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_font_is_used_when_it_is_installed() {
        assert_eq!(
            resolve_text_family(Some("Ubuntu Sans"), |f| f == "Ubuntu Sans"),
            "Ubuntu Sans"
        );
    }

    #[test]
    fn a_family_that_is_not_installed_falls_back_to_inter() {
        assert_eq!(
            resolve_text_family(Some("Segoe UI"), |_| false),
            FALLBACK_TEXT_FAMILY
        );
        assert_eq!(
            resolve_text_family(None, |_| true),
            FALLBACK_TEXT_FAMILY,
            "a desktop that names nothing"
        );
        assert_eq!(
            resolve_text_family(Some("  "), |_| true),
            FALLBACK_TEXT_FAMILY
        );
    }

    #[test]
    fn the_system_font_needs_no_install_check() {
        assert_eq!(
            resolve_text_family(Some(SYSTEM_UI_FAMILY), |_| false),
            SYSTEM_UI_FAMILY
        );
    }

    #[test]
    fn the_scale_follows_the_desktop_body_text_and_stays_sane() {
        assert!((scale_for_desktop_body(14.0 + 2.0 / 3.0) - 1.1282).abs() < 1e-3);
        assert_eq!(scale_for_desktop_body(13.0), 1.0);
        assert_eq!(scale_for_desktop_body(40.0), 1.4, "capped");
        assert_eq!(scale_for_desktop_body(4.0), 0.9, "capped");
        assert_eq!(scale_for_desktop_body(f32::NAN), 1.0);
        assert_eq!(scale_for_desktop_body(-3.0), 1.0);
    }

    #[test]
    fn code_stays_in_jetbrains_mono_whatever_the_text_family() {
        assert_eq!(TextStyle::Mono.family().name(), "JetBrains Mono");
        assert_eq!(TextStyle::Body.family().name(), text_family());
    }
}
