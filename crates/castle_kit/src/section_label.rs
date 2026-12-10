// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The one group label ("Projects", "Chats"): 12 semibold in the section-label ink, sentence case, no tracking.
//! Port of `BlitzKit/Components/SectionLabel.swift`.

use crate::{text_style, Theme};
use castle_tokens::{color, TextStyle};
use gpui::{div, prelude::*, px, FontWeight, IntoElement};

/// A label with an optional count after it (regular weight, tertiary ink).
pub fn section_label(title: &str, count: Option<usize>, theme: &Theme) -> impl IntoElement {
    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(castle_tokens::metrics::S4))
        .line_height(px(crate::text::line_px(16.0)))
        .child(
            text_style(div(), TextStyle::Caption)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.color(&color::TEXT2))
                .whitespace_nowrap()
                .child(title.to_string()),
        );
    if let Some(n) = count {
        row = row.child(
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(&color::TEXT3))
                .font_features(gpui::FontFeatures(std::sync::Arc::new(vec![(
                    "tnum".to_string(),
                    1,
                )])))
                .child(n.to_string()),
        );
    }
    row
}
