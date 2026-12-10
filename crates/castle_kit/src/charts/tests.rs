// Colima Desk's own: written for castle_kit (MIT).
//! The charts under a real window: the labels of the time axis stay inside the chart whatever its width ("now" is never clipped), and
//! the card and the stacked bar draw their parts.

use super::{LineChart, Series, StackedBar, StackedSegment};
use crate::{Theme, ThemeExt as _};
use castle_tokens::{color::Tone, Appearance};
use gpui::{
    div, prelude::*, px, Context, IntoElement, Render, TestAppContext, VisualTestContext, Window,
};

struct Rig {
    width: f32,
    window_secs: f64,
    series: Series,
}

impl Render for Rig {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let chart = LineChart::new(self.window_secs)
            .series(&self.series)
            .fixed_top(100.0)
            .build(&theme);
        let bar = StackedBar::new(
            "bar",
            vec![
                StackedSegment::new("Images", 10_000_000_000, Tone::Accent),
                StackedSegment::new("Volumes", 30_000_000_000, Tone::Green),
            ],
        )
        .total(100_000_000_000)
        .free_label("Free")
        .build(&theme);
        div()
            .w(px(self.width))
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(div().w_full().child(chart))
            .child(bar)
    }
}

fn rig(
    cx: &mut TestAppContext,
    width: f32,
    window_secs: f64,
    points: usize,
) -> &mut VisualTestContext {
    cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
    let mut series = Series::new("CPU", Tone::Accent, window_secs);
    for i in 0..points {
        series.push(i as f64 / 10.0, 30.0 + 20.0 * (i as f64 / 40.0).sin());
    }
    let (_v, vcx) = cx.add_window_view(move |_, _| Rig {
        width,
        window_secs,
        series,
    });
    for _ in 0..3 {
        vcx.update(|w, _| w.refresh());
        vcx.run_until_parked();
    }
    vcx
}

#[gpui::test]
fn now_is_inside_the_chart_at_every_width(cx: &mut TestAppContext) {
    for width in [180.0, 240.0, 400.0, 900.0] {
        let vcx = rig(cx, width, 120.0, 1200);
        let chart = vcx.debug_bounds("chart").expect("the chart drew");
        let now = vcx.debug_bounds("chart-time-now").expect("now drew");
        let left = vcx
            .debug_bounds("chart-time-2 min")
            .expect("the left label drew");
        assert!(
            now.right() <= chart.right() + px(0.5),
            "width {width}: now ends at {} past the chart's {}",
            now.right(),
            chart.right()
        );
        assert!(
            left.left() >= chart.left() - px(0.5),
            "width {width}: the left label starts inside"
        );
        assert!(
            left.right() < now.left(),
            "width {width}: the labels do not overlap"
        );
    }
}

#[gpui::test]
fn the_middle_label_is_centred_on_its_mark(cx: &mut TestAppContext) {
    let vcx = rig(cx, 600.0, 120.0, 1200);
    let mid = vcx
        .debug_bounds("chart-time-1 min")
        .expect("the middle label drew");
    let chart = vcx.debug_bounds("chart").unwrap();
    // The plot is the chart without the 48 pt axis column; its middle is the mark.
    let plot_mid = chart.left() + (chart.size.width - px(super::line::AXIS_WIDTH)) / 2.0;
    assert!(
        (mid.center().x - plot_mid).abs() < px(1.5),
        "{:?} vs {:?}",
        mid.center().x,
        plot_mid
    );
}

#[gpui::test]
fn an_empty_chart_and_a_single_point_draw(cx: &mut TestAppContext) {
    for n in [0, 1, 2] {
        let vcx = rig(cx, 400.0, 120.0, n);
        assert!(vcx.debug_bounds("chart").is_some(), "{n} points");
    }
}
