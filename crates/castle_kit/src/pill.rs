// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! A small static label in a tone: "Needs you", "main", "+12". Not interactive. Swift twin: `Badge` (`Components.swift:14-36`).

use crate::{icon, text_style, Theme};
use castle_tokens::{
    metrics::{S4, S8},
    size, TextStyle,
};
use gpui::{div, prelude::*, px, Div, FontWeight};

/// The tone of a pill or a badge (`Tone`, `Theme.swift:119`): green, accent, gray, orange, red.
pub use castle_tokens::color::Tone;

/// The pill's height (`minHeight: 20`, `Components.swift:32`).
pub const HEIGHT: f32 = size::BADGE;

/// A static label: caption semibold, 20 high, 8 at the sides (`CastleSpace.s`), the tone's soft wash on a capsule, an optional icon of 10 pt in front.
pub fn pill(text: &str, tone: Tone, glyph: Option<&'static str>, theme: &Theme) -> Div {
    let ink = theme.color(tone.ink());
    let mut row = div()
        .h(px(HEIGHT))
        .px(px(S8))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(S4))
        .rounded_full()
        .bg(theme.color(tone.soft()))
        .flex_none();
    if let Some(name) = glyph {
        row = row.child(
            icon(name, 10.0, ink)
                .point(10.0)
                .weight(crate::symbols::Weight::Semibold),
        );
    }
    row.child(
        text_style(div(), TextStyle::Caption)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(ink)
            .whitespace_nowrap()
            .child(text.to_string()),
    )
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
