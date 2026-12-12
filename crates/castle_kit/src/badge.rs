// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! A count or a word in a small capsule. A change of a count rolls its digits. `prominent` fills it with the tone's ink. Mac twin:
//! `SidebarBadge` (`Navigation.swift:6-17`).

use crate::{count::rolling_number, icon, pill::Tone, symbols, text_style, Theme};
use castle_tokens::{color, size, TextStyle};
use gpui::{div, prelude::*, px, App, Div, ElementId, FontFeatures, FontWeight, Window};

/// The least size of a count capsule (`minWidth: 18, minHeight: 18`, `Navigation.swift:13`).
pub const MIN_SIZE: f32 = size::COUNT;
/// The room at each side (`s4 + 1`).
pub const PAD_X: f32 = 5.0;

fn shell(tone: Tone, prominent: bool, theme: &Theme) -> Div {
    let fill = if prominent {
        // The sidebar count is a red capsule with white digits (`Navigation.swift:14`, `#d93025`); other tones fill with their colour.
        theme.color(match tone {
            Tone::Red => &color::SIDEBAR_BADGE,
            Tone::Gray => &color::TEXT3,
            t => t.color(),
        })
    } else {
        theme.color(tone.soft())
    };
    div()
        .min_w(px(MIN_SIZE))
        .min_h(px(MIN_SIZE))
        .px(px(PAD_X))
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(fill)
        .flex_none()
}

fn ink(tone: Tone, prominent: bool, theme: &Theme) -> gpui::Hsla {
    if prominent {
        theme.color(&color::ACCENT_INK)
    } else {
        theme.color(tone.ink())
    }
}

/// A badge with a number; the digits roll when it changes. `key` must be unique on screen.
pub fn count_badge(
    key: impl Into<ElementId>,
    value: u64,
    tone: Tone,
    prominent: bool,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    shell(tone, prominent, theme).child(rolling_number(
        key,
        value,
        TextStyle::Caption,
        ink(tone, prominent, theme),
        Some(FontWeight::SEMIBOLD),
        window,
        cx,
    ))
}

/// A badge with a word.
pub fn text_badge(text: &str, tone: Tone, prominent: bool, theme: &Theme) -> Div {
    let words = text_style(div(), TextStyle::Caption)
        .font_weight(FontWeight::SEMIBOLD)
        .font_features(FontFeatures(std::sync::Arc::new(vec![(
            "tnum".to_string(),
            1,
        )])))
        .text_color(ink(tone, prominent, theme))
        .whitespace_nowrap()
        .child(text.to_string());
    shell(tone, prominent, theme).child(words)
}

/// A badge with a word and, in front of it, a system symbol (`Label(word, systemImage:)` with `.titleAndIcon`, caption semibold). The
/// symbol exists only where a symbol provider is installed (the Mac); without one this is [`text_badge`], so Linux is unchanged.
pub fn text_badge_with_symbol(
    text: &str,
    symbol: &'static str,
    tone: Tone,
    prominent: bool,
    theme: &Theme,
) -> Div {
    if !symbols::installed() {
        return text_badge(text, tone, prominent, theme);
    }
    let words = text_style(div(), TextStyle::Caption)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink(tone, prominent, theme))
        .whitespace_nowrap()
        .child(text.to_string());
    let mark = icon(symbol, 11.0, ink(tone, prominent, theme))
        .point(11.0)
        .weight(symbols::Weight::Semibold);
    shell(tone, prominent, theme)
        .gap(px(4.0))
        .child(mark)
        .child(words)
}

/// The words of a toolbar badge: the number, or "99+".
pub fn badge_text(count: u32) -> String {
    if count > 99 {
        "99+".to_string()
    } else {
        count.to_string()
    }
}

/// The badge on the corner of a toolbar glyph (bell, inspector): a prominent capsule, 16 pt high on whole device pixels so both
/// ends are true half circles, padding 5 (`s4 + 1`) and tabular digits like [`count_badge`]. Orange (`Tone::Orange`) when something
/// needs the person, the accent for a plain count, grey (`Tone::Gray`, the inspector's) for a quiet one. It is static: the
/// toolbar draws it inside a closure that has no window, so it does not roll its digits (use [`count_badge`] where it may).
pub fn toolbar_badge(count: u32, tone: Tone, scale: f32, theme: &Theme) -> Div {
    let height = crate::pixel::snap(MIN_SIZE, scale);
    let fill = if tone == Tone::Gray {
        &color::TEXT3
    } else if tone == Tone::Red {
        &color::SIDEBAR_BADGE
    } else {
        tone.color()
    };
    text_style(div(), TextStyle::Caption)
        .min_w(px(height))
        .h(px(height))
        .px(px(crate::pixel::snap(PAD_X, scale)))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(theme.color(fill))
        .text_color(theme.color(&color::ACCENT_INK))
        .font_weight(FontWeight::SEMIBOLD)
        .font_features(FontFeatures(std::sync::Arc::new(vec![(
            "tnum".to_string(),
            1,
        )])))
        .flex_none()
        .child(badge_text(count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_than_ninety_nine_reads_99_plus() {
        assert_eq!(badge_text(3), "3");
        assert_eq!(badge_text(99), "99");
        assert_eq!(badge_text(100), "99+");
    }
}
