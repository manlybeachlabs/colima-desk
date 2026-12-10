// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! A small static label in a tone: "Needs you", "main", "+12". Not interactive (use the filter chip for that). Mac twin:
//! `Components/Pills.swift` `Pill` and `KitTone` (`Tokens/KitColor.swift:226`).

use crate::{icon, text_style, Theme};
use castle_tokens::{color, metrics::{S4, S8}, size, ColorToken, TextStyle};
use gpui::{div, prelude::*, px, Div, FontWeight};

/// The tone of a pill or a badge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Attention,
    Danger,
    Success,
}

impl Tone {
    pub const ALL: [Tone; 5] = [Tone::Neutral, Tone::Accent, Tone::Attention, Tone::Danger, Tone::Success];

    /// The words' colour: neutral is `inkSecondary`.
    pub fn ink(self) -> &'static ColorToken {
        match self {
            Tone::Neutral => &color::TEXT2,
            Tone::Accent => &color::ACCENT,
            Tone::Attention => &color::ORANGE,
            Tone::Danger => &color::RED,
            Tone::Success => &color::GREEN,
        }
    }

    /// The soft fill behind the words: neutral is `groundSelected`.
    pub fn soft(self) -> &'static ColorToken {
        match self {
            Tone::Neutral => &color::LIST_SELECTED,
            Tone::Accent => &color::ACCENT_SOFT,
            Tone::Attention => &color::ORANGE_BG,
            Tone::Danger => &color::RED_BG,
            Tone::Success => &color::GREEN_BG,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tone::Neutral => "neutral",
            Tone::Accent => "accent",
            Tone::Attention => "attention",
            Tone::Danger => "danger",
            Tone::Success => "success",
        }
    }
}

/// The pill's height (`controlSmall - 4`).
pub const HEIGHT: f32 = size::CONTROL_SMALL - 4.0;

/// A static label: caption medium, 20 high, 8 at the sides, the tone's soft fill on a capsule, an optional icon of 10 pt in front.
pub fn pill(text: &str, tone: Tone, glyph: Option<&'static str>, theme: &Theme) -> Div {
    let ink = theme.color(tone.ink());
    let mut row = div().h(px(HEIGHT)).px(px(S8)).flex().flex_row().items_center().gap(px(S4)).rounded_full().bg(theme.color(tone.soft())).flex_none();
    if let Some(name) = glyph {
        row = row.child(icon(name, 10.0, ink));
    }
    row.child(text_style(div(), TextStyle::Caption).font_weight(FontWeight::MEDIUM).text_color(ink).whitespace_nowrap().child(text.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tone_has_its_own_ink_and_soft_fill() {
        let inks: Vec<_> = Tone::ALL.iter().map(|t| t.ink().swift).collect();
        let softs: Vec<_> = Tone::ALL.iter().map(|t| t.soft().swift).collect();
        for list in [inks, softs] {
            let mut sorted = list.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(sorted.len(), list.len());
        }
        assert_eq!(HEIGHT, 20.0);
    }
}
