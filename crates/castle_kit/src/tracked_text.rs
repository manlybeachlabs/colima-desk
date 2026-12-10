// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! One line of text with the extra letter spacing of the Mac's `heading` and `pageTitle` styles (-0.2 pt). GPUI's text elements have no
//! letter spacing, but a shaped line gives every glyph's position and `Window::paint_glyph` draws one glyph, so this element shapes the
//! line and paints each glyph `index * tracking` points to the side of where the shaper put it. Single line only, no selection: use it for
//! page titles and headings, never for body text. Mac twin: `Tokens/Typography.swift` (`.tracking`).

use crate::text::weight_of;
use castle_tokens::{FontFamily, TextStyle};
use gpui::{
    px, size, App, Bounds, Element, ElementId, FontStyle, GlobalElementId, Hsla,
    InspectorElementId, LayoutId, Pixels, ShapedLine, SharedString, Style, TextRun, Window,
};

/// A line of `text` in `style`, drawn with that style's tracking. `color` defaults to the text colour inherited from the parent.
pub fn tracked_text(text: impl Into<SharedString>, style: TextStyle) -> TrackedText {
    TrackedText {
        text: text.into(),
        style,
        color: None,
    }
}

pub struct TrackedText {
    text: SharedString,
    style: TextStyle,
    color: Option<Hsla>,
}

impl TrackedText {
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

/// How far glyph number `index` (counting from 0) moves for `tracking` points of extra spacing.
pub fn glyph_shift(index: usize, tracking: f32) -> f32 {
    index as f32 * tracking
}

/// The line's width once `glyphs` glyphs are spaced by `tracking`: each gap changes, the line's ends do not.
pub fn tracked_width(natural: f32, glyphs: usize, tracking: f32) -> f32 {
    natural + glyphs.saturating_sub(1) as f32 * tracking
}

fn glyph_count(line: &ShapedLine) -> usize {
    line.runs.iter().map(|r| r.glyphs.len()).sum()
}

/// What `request_layout` made: the shaped line, kept for `paint`.
pub struct Shaped {
    line: ShapedLine,
    color: Hsla,
}

impl Element for TrackedText {
    type RequestLayoutState = Shaped;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Shaped) {
        let style = self.style;
        let family = match style.family() {
            FontFamily::Text => "Inter",
            FontFamily::Mono => "JetBrains Mono",
        };
        let weight = weight_of(style.weight());
        let color = self.color.unwrap_or_else(|| window.text_style().color);
        let font = gpui::Font {
            family: SharedString::from(family),
            features: gpui::FontFeatures::default(),
            fallbacks: None,
            weight,
            style: FontStyle::Normal,
        };
        let run = TextRun {
            len: self.text.len(),
            font,
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line =
            window
                .text_system()
                .shape_line(self.text.clone(), px(style.size()), &[run], None);
        let width = tracked_width(f32::from(line.width), glyph_count(&line), style.tracking());
        let s = Style {
            size: size(px(width).into(), px(style.line_height()).into()),
            flex_shrink: 0.0,
            ..Default::default()
        };
        let id = window.request_layout(s, [], cx);
        (id, Shaped { line, color })
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Shaped,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Shaped,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) {
        let line = &state.line;
        let line_height = px(self.style.line_height());
        // The baseline sits where `ShapedLine::paint` puts it: the line's ascent below the half of the spare height above the glyphs.
        let pad_top = (line_height - line.ascent - line.descent) / 2.0;
        let baseline = bounds.origin.y + pad_top + line.ascent;
        let tracking = self.style.tracking();
        let mut n = 0usize;
        for run in &line.runs {
            for glyph in &run.glyphs {
                let at = gpui::point(
                    bounds.origin.x + glyph.position.x + px(glyph_shift(n, tracking)),
                    baseline + glyph.position.y,
                );
                let drawn = if glyph.is_emoji {
                    window.paint_emoji(at, run.font_id, glyph.id, line.font_size)
                } else {
                    window.paint_glyph(at, run.font_id, glyph.id, line.font_size, state.color)
                };
                drawn.ok();
                n += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_glyph_moves_by_its_index_times_the_tracking() {
        assert_eq!(glyph_shift(0, -0.2), 0.0, "the first glyph stays");
        assert!((glyph_shift(10, -0.2) + 2.0).abs() < 1e-6);
        assert_eq!(glyph_shift(7, 0.0), 0.0);
    }

    #[test]
    fn the_line_shrinks_by_the_gaps_only() {
        assert!((tracked_width(100.0, 11, -0.2) - 98.0).abs() < 1e-4);
        assert_eq!(tracked_width(0.0, 0, -0.2), 0.0);
        assert_eq!(tracked_width(10.0, 1, -0.2), 10.0);
    }
}
