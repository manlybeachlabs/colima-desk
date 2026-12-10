// Colima Desk's own: written for castle_kit (MIT).
//! The live line chart with a time window, and the stats card around it (Swift `StatsCard`). Time runs left to right and ends at "now" at the
//! right edge; the left edge says how far back ("2 min"). The labels hang from their marks so "now" is never cut by the plot's edge.
//! The y axis is at the right with three labels (0, middle, top), the lines are 1.5 pt with a 12 % area, smoothed monotone.
//!
//! ```ignore
//! let cpu = Series::new("CPU", Tone::Accent, 120.0); // page state; cpu.push(seconds, percent) at each sample
//! StatsCard::new("stats", "cpu", "CPU", "41 %").series(&cpu).fixed_top(100.0).build(window, cx)
//! ```

use super::{
    format,
    geometry::{decimate, label_anchor, monotone, plot_points, time_marks, y_top, LabelAnchor},
    series::Series,
    spark::paint_series,
};
use crate::{test_id::TestIdExt as _, text_style, Theme, ThemeExt as _};
use castle_tokens::{color, TextStyle};
use gpui::{
    canvas, div, point, prelude::*, px, relative, AnyElement, App, Bounds, Hsla, PathBuilder,
    Pixels, SharedString,
};
use std::rc::Rc;

pub const PLOT_HEIGHT: f32 = 110.0;
/// The room at the right of the plot for the y labels.
pub const AXIS_WIDTH: f32 = 48.0;
const LABEL_HEIGHT: f32 = 14.0;

pub type AxisLabel = Rc<dyn Fn(f64) -> String>;

struct Line {
    tone_colour: &'static color::ColorToken,
    points: Vec<(f64, f64)>,
}

pub struct LineChart {
    lines: Vec<Line>,
    window_secs: f64,
    now: Option<f64>,
    minimum_top: f64,
    fixed_top: Option<f64>,
    height: f32,
    axis_label: AxisLabel,
}

impl LineChart {
    pub fn new(window_secs: f64) -> Self {
        Self {
            lines: Vec::new(),
            window_secs,
            now: None,
            minimum_top: 0.0,
            fixed_top: None,
            height: PLOT_HEIGHT,
            axis_label: Rc::new(format::percent),
        }
    }
    pub fn series(mut self, s: &Series) -> Self {
        self.lines.push(Line {
            tone_colour: s.tone.color(),
            points: s.points().collect(),
        });
        self
    }
    /// The time at the right edge. Default: the newest sample of any series. Give the clock to keep the line gliding between samples.
    pub fn now(mut self, seconds: f64) -> Self {
        self.now = Some(seconds);
        self
    }
    pub fn minimum_top(mut self, v: f64) -> Self {
        self.minimum_top = v;
        self
    }
    /// A fixed top of the scale (100 for a percentage).
    pub fn fixed_top(mut self, v: f64) -> Self {
        self.fixed_top = Some(v);
        self
    }
    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }
    /// The words of a y label ("42 %", "250 MB").
    pub fn axis_label(mut self, f: impl Fn(f64) -> String + 'static) -> Self {
        self.axis_label = Rc::new(f);
        self
    }

    fn newest(&self) -> f64 {
        self.now.unwrap_or_else(|| {
            self.lines
                .iter()
                .filter_map(|l| l.points.last().map(|p| p.0))
                .fold(f64::MIN, f64::max)
        })
    }
    fn top(&self) -> f64 {
        let max = self
            .lines
            .iter()
            .flat_map(|l| l.points.iter().map(|p| p.1))
            .fold(0.0, f64::max);
        y_top(max, self.minimum_top, self.fixed_top)
    }

    pub fn build(self, theme: &Theme) -> AnyElement {
        let window_secs = self.window_secs;
        let now = if self.newest() == f64::MIN {
            0.0
        } else {
            self.newest()
        };
        let top = self.top();
        let h = self.height;
        let marks = time_marks(window_secs);
        let grid = theme.color(&color::SEP);
        let hair = crate::pixel::current_hairline();
        let ticks = [0.0, 0.5, 1.0];

        let lines: Vec<(Hsla, Vec<(f64, f64)>)> = self
            .lines
            .iter()
            .map(|l| (theme.color(l.tone_colour), l.points.clone()))
            .collect();
        let marks_paint = marks.clone();
        let plot = canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, _, window, _| {
                let w = f32::from(bounds.size.width);
                let (ox, oy) = (bounds.origin.x, bounds.origin.y);
                // The grid: a line at each y tick and at each time mark.
                let mut paint_line = |a: (f32, f32), b: (f32, f32)| {
                    let mut p = PathBuilder::stroke(px(hair));
                    p.move_to(point(ox + px(a.0), oy + px(a.1)));
                    p.line_to(point(ox + px(b.0), oy + px(b.1)));
                    if let Ok(path) = p.build() {
                        window.paint_path(path, grid);
                    }
                };
                for f in ticks {
                    let y = (h * (1.0 - f)).clamp(hair / 2.0, h - hair / 2.0);
                    paint_line((0.0, y), (w, y));
                }
                for m in &marks_paint {
                    let x = (((m + window_secs) / window_secs) as f32 * w)
                        .clamp(hair / 2.0, w - hair / 2.0);
                    // The time marks are dashed (2 on, 3 off), the value lines solid, as the Swift chart draws them.
                    let mut y = 0.0;
                    while y < h {
                        paint_line((x, y), (x, (y + 2.0).min(h)));
                        y += 5.0;
                    }
                }
                for (colour, pts) in &lines {
                    let xy = plot_points(pts.iter().copied(), now, window_secs, top, w, h);
                    // At most two points per device column are worth drawing.
                    let smooth = decimate(
                        &monotone(&decimate(&xy, (w as usize * 2).max(16)), 3),
                        (w as usize * 3).max(32),
                    );
                    paint_series(window, bounds, &smooth, h, 1.5, true, *colour);
                }
            },
        )
        .size_full();

        // The y labels: top, middle, bottom, each kept inside the column.
        let mut axis = div().relative().w(px(AXIS_WIDTH)).h(px(h)).flex_none();
        for f in ticks {
            let y = ((h * (1.0 - f)) - LABEL_HEIGHT / 2.0).clamp(0.0, h - LABEL_HEIGHT);
            axis = axis.child(
                text_style(div(), TextStyle::Caption)
                    .absolute()
                    .top(px(y))
                    .left(px(6.0))
                    .h(px(LABEL_HEIGHT))
                    .whitespace_nowrap()
                    .text_color(theme.color(&color::TEXT3))
                    .child((self.axis_label)(top * f as f64)),
            );
        }

        // The time labels under the plot, hung from their marks.
        let mut times = div()
            .relative()
            .h(px(LABEL_HEIGHT + 4.0))
            .mt(px(4.0))
            .mr(px(AXIS_WIDTH));
        for m in marks {
            let frac = ((m + window_secs) / window_secs) as f32;
            let label = text_style(div(), TextStyle::Caption)
                .debug_selector({
                    let key = format!("chart-time-{}", format::time_label(m));
                    move || key
                })
                .whitespace_nowrap()
                .text_color(theme.color(&color::TEXT3))
                .child(format::time_label(m));
            let slot = match label_anchor(m, window_secs) {
                LabelAnchor::Trailing => div().absolute().right_0().top_0().child(label),
                LabelAnchor::Leading => div().absolute().left_0().top_0().child(label),
                LabelAnchor::Centre => div()
                    .absolute()
                    .left(relative(frac))
                    .top_0()
                    .w_0()
                    .flex()
                    .justify_center()
                    .child(label),
            };
            times = times.child(slot);
        }

        div()
            .debug_selector(|| "chart".to_string())
            .flex()
            .flex_col()
            .w_full()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .w_full()
                    .h(px(h))
                    .child(div().flex_1().min_w_0().h(px(h)).child(plot))
                    .child(axis),
            )
            .child(times)
            .into_any_element()
    }
}

/// One stats card: title, the current value, a chart of the window, a legend when there are two lines (the container and machine Stats tabs).
/// Ids: `<prefix>-<id>` for the card, `<prefix>-<id>-value` for its value.
pub struct StatsCard {
    prefix: SharedString,
    id: SharedString,
    title: SharedString,
    value: SharedString,
    chart: LineChart,
    legend: Vec<(Hsla, SharedString)>,
    theme: Theme,
}

impl StatsCard {
    pub fn new(
        prefix: impl Into<SharedString>,
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        value: impl Into<SharedString>,
        window_secs: f64,
        cx: &App,
    ) -> Self {
        Self {
            prefix: prefix.into(),
            id: id.into(),
            title: title.into(),
            value: value.into(),
            chart: LineChart::new(window_secs),
            legend: Vec::new(),
            theme: cx.theme(),
        }
    }
    pub fn series(mut self, s: &Series) -> Self {
        self.legend
            .push((self.theme.color(s.tone.color()), s.name.clone()));
        self.chart = self.chart.series(s);
        self
    }
    pub fn fixed_top(mut self, v: f64) -> Self {
        self.chart = self.chart.fixed_top(v);
        self
    }
    pub fn minimum_top(mut self, v: f64) -> Self {
        self.chart = self.chart.minimum_top(v);
        self
    }
    pub fn now(mut self, seconds: f64) -> Self {
        self.chart = self.chart.now(seconds);
        self
    }
    pub fn axis_label(mut self, f: impl Fn(f64) -> String + 'static) -> Self {
        self.chart = self.chart.axis_label(f);
        self
    }
    pub fn build(self) -> AnyElement {
        let theme = self.theme.clone();
        let mut head = div()
            .flex()
            .flex_row()
            .items_baseline()
            .justify_between()
            .child(
                text_style(div(), TextStyle::BodyMedium)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.color(&color::TEXT))
                    .child(self.title.clone()),
            );
        if self.legend.len() > 1 {
            let mut legend = div().flex().flex_row().items_center().gap(px(12.0));
            for (c, name) in &self.legend {
                legend = legend.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(div().size(px(6.0)).rounded_full().bg(*c))
                        .child(
                            text_style(div(), TextStyle::Caption)
                                .text_color(theme.color(&color::TEXT2))
                                .child(name.clone()),
                        ),
                );
            }
            head = head.child(legend);
        }
        let id = format!("{}-{}", self.prefix, self.id);
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .w_full()
            .p(px(castle_tokens::metrics::S12))
            .rounded(px(castle_tokens::metrics::RADIUS_CARD))
            .bg(theme.color(&color::CARD))
            .border(px(crate::pixel::current_hairline()))
            .border_color(theme.color(&color::SEP))
            .child(head)
            .child(
                text_style(div(), TextStyle::Callout)
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.color(&color::TEXT))
                    .font_features(gpui::FontFeatures(std::sync::Arc::new(vec![(
                        "tnum".to_string(),
                        1,
                    )])))
                    .whitespace_nowrap()
                    .child(self.value)
                    .test_id(format!("{id}-value")),
            )
            .child(div().pt(px(8.0)).child(self.chart.build(&theme)))
            .test_id(id)
            .into_any_element()
    }
}
