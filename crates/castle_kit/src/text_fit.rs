// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Measuring text and cutting it in the middle: the one place for both (P20). GPUI has no middle cut of its own
//! (SwiftUI's `.truncationMode(.middle)`), and it has no "how wide is this" call except shaping a line, so every kit part that
//! needs a width asks here.

use crate::text::weight_of;
use castle_tokens::TextStyle;
use gpui::{px, FontStyle, SharedString, TextRun, Window};

/// How wide `text` is when GPUI shapes it in `style` (family, size and weight of the type style), in points.
pub fn text_width(window: &Window, text: &str, style: TextStyle) -> f32 {
    let family = style.family().name();
    let font = gpui::Font {
        family: SharedString::from(family),
        features: gpui::FontFeatures::default(),
        fallbacks: None,
        weight: weight_of(style.weight()),
        style: FontStyle::Normal,
    };
    let run = TextRun {
        len: text.len(),
        font,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(
        window
            .text_system()
            .shape_line(
                SharedString::from(text.to_string()),
                px(style.size()),
                &[run],
                None,
            )
            .width,
    )
}

/// How many lines `text` takes when GPUI wraps it in `style` at `width` points (a hard line break counts; an empty text is one line).
pub fn text_lines(window: &Window, text: &str, style: TextStyle, width: f32) -> usize {
    if text.is_empty() {
        return 1;
    }
    let font = gpui::Font {
        family: SharedString::from(style.family().name()),
        features: gpui::FontFeatures::default(),
        fallbacks: None,
        weight: weight_of(style.weight()),
        style: FontStyle::Normal,
    };
    let run = TextRun {
        len: text.len(),
        font,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_text(
            SharedString::from(text.to_string()),
            px(style.size()),
            &[run],
            Some(px(width)),
            None,
        )
        .map(|lines| {
            lines
                .iter()
                .map(|line| line.wrap_boundaries().len() + 1)
                .sum::<usize>()
        })
        .unwrap_or(1)
        .max(1)
}

/// `text` cut in the middle with an ellipsis until it is no wider than `max` points in `style`.
pub fn fit_middle(window: &Window, text: &str, style: TextStyle, max: f32) -> String {
    cut_middle(text, max, |t| text_width(window, t, style))
}

/// The middle cut itself, with the width measure passed in (so it is testable without a window). It keeps the most characters
/// that still fit, the head one longer than the tail when the count is odd. A text under four characters, or a `max` of 0 or
/// less, is returned whole.
pub fn cut_middle(text: &str, max: f32, width_of: impl Fn(&str) -> f32) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() < 4 || max <= 0.0 || width_of(text) <= max {
        return text.to_string();
    }
    let build = |keep: usize| -> String {
        let (head, tail) = (keep.div_ceil(2), keep / 2);
        let mut s: String = chars[..head].iter().collect();
        s.push('\u{2026}');
        s.extend(&chars[chars.len() - tail..]);
        s
    };
    // The width grows with `keep`, so a binary search finds the most that fits.
    let (mut lo, mut hi) = (1usize, chars.len() - 1);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width_of(&build(mid)) <= max {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    build(lo)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ten_a_letter(t: &str) -> f32 {
        t.chars().count() as f32 * 10.0
    }

    #[test]
    fn a_short_text_is_whole() {
        assert_eq!(cut_middle("short", 160.0, ten_a_letter), "short");
        assert_eq!(
            cut_middle("abc", 1.0, ten_a_letter),
            "abc",
            "under four characters stays whole"
        );
    }

    #[test]
    fn a_long_text_is_cut_in_the_middle_to_fit_and_keeps_its_ends() {
        let cut = cut_middle(
            "feature/very-long-branch-name-for-the-demo",
            160.0,
            ten_a_letter,
        );
        assert!(
            ten_a_letter(&cut) <= 160.0 && cut.contains('\u{2026}'),
            "{cut}"
        );
        assert!(
            cut.starts_with("feature/") && cut.ends_with("demo"),
            "{cut}"
        );
        assert_eq!(cut.chars().count(), 16, "the most that fits: {cut}");
    }

    #[test]
    fn a_text_of_wide_letters_is_measured_not_counted() {
        let wide = |t: &str| {
            t.chars()
                .map(|c| if c == 'W' { 20.0 } else { 10.0 })
                .sum::<f32>()
        };
        let cut = cut_middle("WWWWWWWWWWWWWWWWWWWW", 100.0, wide);
        assert!(wide(&cut) <= 100.0, "{cut}");
    }
}
