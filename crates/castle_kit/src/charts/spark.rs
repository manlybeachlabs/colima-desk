// Colima Desk's own: written for castle_kit (MIT).
//! The sparkline: a small line of the last values, no axes, for a card or a table cell (`Sparkline::new(&values).tone(Tone::Accent)`).
//! Values are evenly spaced across the width, the newest at the right. By default the scale starts at zero so a flat 3 % does not look like a
//! storm; `.auto_range()` fits the data instead. A soft area under the line (12 % of the tone) is on by default.

use super::geometry::{decimate, monotone};
use crate::Theme;
use castle_tokens::color::Tone;
use gpui::{
    canvas, div, point, prelude::*, px, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Window,
};

pub struct Sparkline {
    values: Vec<f32>,
    tone: Tone,
    width: f32,
    height: f32,
    stroke: f32,
    area: bool,
    max: Option<f32>,
    from_zero: bool,
}

impl Sparkline {
    pub fn new(values: &[f32]) -> Self {
        Self {
            values: values.to_vec(),
            tone: Tone::Accent,
            width: 80.0,
            height: 24.0,
            stroke: 1.5,
            area: true,
            max: None,
            from_zero: true,
        }
    }
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.width = width;
        self.height = height;
        self
    }
    pub fn stroke(mut self, points: f32) -> Self {
        self.stroke = points;
        self
    }
    pub fn area(mut self, on: bool) -> Self {
        self.area = on;
        self
    }
    /// The value at the top (100 for a percentage).
    pub fn max(mut self, max: f32) -> Self {
        self.max = Some(max);
        self
    }
    /// Fit the scale to the data (min to max) instead of starting at zero.
    pub fn auto_range(mut self) -> Self {
        self.from_zero = false;
        self
    }

    /// The plot points in a `width` by `height` box, y down (what is drawn).
    pub fn plot(&self) -> Vec<(f32, f32)> {
        let n = self.values.len();
        if n == 0 {
            return Vec::new();
        }
        let hi = self
            .max
            .unwrap_or_else(|| self.values.iter().copied().fold(f32::MIN, f32::max));
        let lo = if self.from_zero {
            0.0
        } else {
            self.values.iter().copied().fold(f32::MAX, f32::min)
        };
        let span = (hi - lo).max(f32::EPSILON);
        // Keep the stroke inside the box.
        let pad = self.stroke / 2.0;
        let (w, h) = (self.width, self.height - 2.0 * pad);
        self.values
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let x = if n == 1 {
                    w
                } else {
                    w * i as f32 / (n - 1) as f32
                };
                (x, pad + h - ((v - lo) / span).clamp(0.0, 1.0) * h)
            })
            .collect()
    }

    pub fn build(self, theme: &Theme) -> impl IntoElement {
        let colour = theme.color(self.tone.color());
        let pts = self.plot();
        let (w, h, stroke, area) = (self.width, self.height, self.stroke, self.area);
        let smooth = decimate(&monotone(&pts, 4), (w as usize * 2).max(16));
        div().w(px(w)).h(px(h)).flex_none().child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    paint_series(window, bounds, &smooth, h, stroke, area, colour)
                },
            )
            .size_full(),
        )
    }
}

/// Paints a line (and the soft area under it) from plot points in the box `bounds` of height `h`.
pub(crate) fn paint_series(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    pts: &[(f32, f32)],
    h: f32,
    stroke: f32,
    area: bool,
    colour: Hsla,
) {
    if pts.is_empty() {
        return;
    }
    let (ox, oy) = (bounds.origin.x, bounds.origin.y);
    let at = |p: (f32, f32)| point(ox + px(p.0), oy + px(p.1));
    if pts.len() == 1 {
        // One sample: a dot.
        let mut b = PathBuilder::fill();
        let c = at(pts[0]);
        let r = px(stroke);
        b.move_to(point(c.x - r, c.y));
        b.line_to(point(c.x, c.y - r));
        b.line_to(point(c.x + r, c.y));
        b.line_to(point(c.x, c.y + r));
        b.close();
        if let Ok(p) = b.build() {
            window.paint_path(p, colour);
        }
        return;
    }
    if area {
        let mut b = PathBuilder::fill();
        b.move_to(point(ox + px(pts[0].0), oy + px(h)));
        for &p in pts {
            b.line_to(at(p));
        }
        b.line_to(point(ox + px(pts[pts.len() - 1].0), oy + px(h)));
        b.close();
        if let Ok(p) = b.build() {
            window.paint_path(
                p,
                Hsla {
                    a: colour.a * 0.12,
                    ..colour
                },
            );
        }
    }
    let mut b = PathBuilder::stroke(px(stroke));
    b.move_to(at(pts[0]));
    for &p in &pts[1..] {
        b.line_to(at(p));
    }
    if let Ok(p) = b.build() {
        window.paint_path(p, colour);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_value_is_at_the_right_and_a_higher_value_is_higher() {
        let s = Sparkline::new(&[0.0, 50.0, 100.0])
            .size(100.0, 20.0)
            .max(100.0)
            .stroke(2.0);
        let p = s.plot();
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].0, 0.0);
        assert_eq!(p[2].0, 100.0);
        assert!(p[2].1 < p[1].1 && p[1].1 < p[0].1);
        // The stroke stays inside the box.
        assert!(p.iter().all(|q| q.1 >= 1.0 && q.1 <= 19.0));
    }

    #[test]
    fn a_flat_line_does_not_divide_by_zero() {
        let p = Sparkline::new(&[5.0, 5.0, 5.0]).auto_range().plot();
        assert!(p.iter().all(|q| q.1.is_finite()));
    }

    #[test]
    fn nothing_or_one_value_is_fine() {
        assert!(Sparkline::new(&[]).plot().is_empty());
        assert_eq!(Sparkline::new(&[3.0]).plot().len(), 1);
    }
}
