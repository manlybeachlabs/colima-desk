// Colima Desk's own: written for castle_kit (MIT).
//! The stacked bar for disk use: one capsule split into what each kind holds (images, containers, volumes, cache), the rest in `fill`,
//! and a legend under it with a dot, the name and the size of each ("Images  12.3 GB"). Sizes are said through `charts::format::disk`.
//! Ids: `<id>`, `<id>-bar`, `<id>-segment-<n>`, `<id>-legend-<n>`, `<id>-free`.

use super::format;
use crate::{test_id::TestIdExt as _, text_style, Theme};
use castle_tokens::{color, color::Tone, TextStyle};
use gpui::{div, prelude::*, px, relative, AnyElement, SharedString};

#[derive(Clone, Debug)]
pub struct StackedSegment {
    pub label: SharedString,
    pub bytes: i64,
    pub tone: Tone,
    /// 1 for the tone itself; a lower number is a lighter shade, so two segments of one tone still differ.
    pub strength: f32,
}

impl StackedSegment {
    pub fn new(label: impl Into<SharedString>, bytes: i64, tone: Tone) -> Self {
        Self {
            label: label.into(),
            bytes: bytes.max(0),
            tone,
            strength: 1.0,
        }
    }
    pub fn strength(mut self, s: f32) -> Self {
        self.strength = s.clamp(0.2, 1.0);
        self
    }
}

pub struct StackedBar {
    id: SharedString,
    segments: Vec<StackedSegment>,
    total: Option<i64>,
    free_label: Option<SharedString>,
    height: f32,
    legend: bool,
}

/// The widths of the segments as fractions of the bar: each segment's share of `total` (the sum if none is given), the used ones
/// never over 1 together. A segment with bytes is at least 2 % wide so it can be seen.
pub fn shares(segments: &[StackedSegment], total: Option<i64>) -> Vec<f32> {
    let sum: i64 = segments.iter().map(|s| s.bytes).sum();
    let whole = total.unwrap_or(sum).max(sum).max(1) as f64;
    let mut out: Vec<f32> = segments
        .iter()
        .map(|s| {
            if s.bytes == 0 {
                0.0
            } else {
                ((s.bytes as f64 / whole) as f32).max(0.02)
            }
        })
        .collect();
    let used: f32 = out.iter().sum();
    if used > 1.0 {
        for v in &mut out {
            *v /= used;
        }
    }
    out
}

impl StackedBar {
    pub fn new(id: impl Into<SharedString>, segments: Vec<StackedSegment>) -> Self {
        Self {
            id: id.into(),
            segments,
            total: None,
            free_label: None,
            height: 10.0,
            legend: true,
        }
    }
    /// The disk's size: the bar is this wide, and what is not used is left empty. Without it the bar is full.
    pub fn total(mut self, bytes: i64) -> Self {
        self.total = Some(bytes);
        self
    }
    /// "Free" in the legend for the unused part.
    pub fn free_label(mut self, l: impl Into<SharedString>) -> Self {
        self.free_label = Some(l.into());
        self
    }
    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }
    pub fn legend(mut self, on: bool) -> Self {
        self.legend = on;
        self
    }

    pub fn build(self, theme: &Theme) -> AnyElement {
        let id = self.id.to_string();
        let widths = shares(&self.segments, self.total);
        let mut bar = div()
            .relative()
            .flex()
            .flex_row()
            .w_full()
            .h(px(self.height))
            .gap(px(1.0))
            .rounded_full()
            .bg(theme.color(&color::FILL))
            .overflow_hidden();
        for (i, (s, w)) in self.segments.iter().zip(&widths).enumerate() {
            if *w <= 0.0 {
                continue;
            }
            let mut c = theme.color(s.tone.color());
            c.a *= s.strength;
            bar = bar.child(
                div()
                    .h_full()
                    .flex_none()
                    .w(relative(*w))
                    .bg(c)
                    .test_id(format!("{id}-segment-{}", i + 1)),
            );
        }
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w_full()
            .child(bar.test_id(format!("{id}-bar")));
        if self.legend {
            let mut legend = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .w_full()
                .gap_x(px(16.0))
                .gap_y(px(4.0));
            let item = |dot: gpui::Hsla, label: SharedString, size: String, key: String| {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().size(px(8.0)).rounded_full().bg(dot))
                    .child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT2))
                            .whitespace_nowrap()
                            .child(label),
                    )
                    .child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT))
                            .font_features(gpui::FontFeatures(std::sync::Arc::new(vec![(
                                "tnum".to_string(),
                                1,
                            )])))
                            .whitespace_nowrap()
                            .child(size),
                    )
                    .test_id(key)
            };
            for (i, s) in self.segments.iter().enumerate() {
                let mut c = theme.color(s.tone.color());
                c.a *= s.strength;
                legend = legend.child(item(
                    c,
                    s.label.clone(),
                    format::disk(s.bytes),
                    format!("{id}-legend-{}", i + 1),
                ));
            }
            if let (Some(total), Some(label)) = (self.total, self.free_label.clone()) {
                let used: i64 = self.segments.iter().map(|s| s.bytes).sum();
                legend = legend.child(item(
                    theme.color(&color::FILL2),
                    label,
                    format::disk((total - used).max(0)),
                    format!("{id}-free"),
                ));
            }
            col = col.child(legend);
        }
        col.test_id(id).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(b: i64) -> StackedSegment {
        StackedSegment::new("x", b, Tone::Accent)
    }

    #[test]
    fn shares_are_fractions_of_the_disk() {
        let s = shares(&[seg(10), seg(30)], Some(100));
        assert!((s[0] - 0.1).abs() < 1e-6 && (s[1] - 0.3).abs() < 1e-6);
    }

    #[test]
    fn without_a_total_the_bar_is_full() {
        let s = shares(&[seg(10), seg(30)], None);
        assert!((s.iter().sum::<f32>() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_tiny_segment_stays_visible_and_the_sum_never_passes_one() {
        let s = shares(&[seg(1), seg(1000)], None);
        assert!(s[0] >= 0.02 * 0.97);
        assert!(s.iter().sum::<f32>() <= 1.0 + 1e-5);
        assert_eq!(shares(&[seg(0)], Some(10)), vec![0.0]);
    }
}
