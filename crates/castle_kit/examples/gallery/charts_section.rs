// Colima Desk's own: written for castle_kit (MIT).
//! The gallery section of the sparklines and small charts (KIT-008), every state: `gallery --section charts`.
//! In a window the live charts are fed ten points a second; pictures are of a fixed history.

use crate::forms_section::{cell, labelled, section};
use castle_kit::{
    charts::{
        format, indeterminate_meter, meter, LineChart, Series, Sparkline, StackedBar,
        StackedSegment, StatsCard,
    },
    text_style, ThemeExt as _,
};
use castle_tokens::{color, color::Tone, metrics, TextStyle};
use gpui::{div, prelude::*, px, Context, IntoElement, Render, Window};
use std::time::Duration;

/// 10 samples a second.
pub const RATE: f64 = 10.0;
pub const WINDOW: f64 = 120.0;

/// A believable CPU percentage at second `t`: a slow wave, a faster one and a spike now and then.
pub fn cpu_at(t: f64) -> f64 {
    let base = 28.0 + 14.0 * (t / 17.0).sin() + 6.0 * (t / 3.1).sin();
    let spike = if (t as i64) % 41 < 3 { 35.0 } else { 0.0 };
    (base + spike).clamp(0.0, 100.0)
}

pub fn memory_at(t: f64) -> f64 {
    (900.0 + 120.0 * (t / 40.0).sin() + t * 0.8) * 1_048_576.0
}

pub fn net_down_at(t: f64) -> f64 {
    (1.5 + 1.4 * (t / 9.0).sin().abs() + if (t as i64) % 23 < 4 { 6.0 } else { 0.0 }) * 1e6
}

pub struct ChartsGallery {
    cpu: Series,
    mem: Series,
    down: Series,
    up: Series,
    clock: f64,
    live: bool,
}

impl ChartsGallery {
    pub fn new(live: bool, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut s = Self {
            cpu: Series::new("CPU", Tone::Accent, WINDOW),
            mem: Series::new("Memory", Tone::Accent, WINDOW),
            down: Series::new("Download", Tone::Accent, WINDOW),
            up: Series::new("Upload", Tone::Orange, WINDOW),
            clock: 0.0,
            live,
        };
        // Two minutes of history.
        for i in 0..(WINDOW * RATE) as i64 {
            let t = i as f64 / RATE;
            s.feed(t);
        }
        if live {
            cx.spawn(async move |this, cx| loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                if this
                    .update(cx, |s, cx| {
                        let t = s.clock + 1.0 / RATE;
                        s.feed(t);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            })
            .detach();
        }
        s
    }
    fn feed(&mut self, t: f64) {
        self.clock = t;
        self.cpu.push(t, cpu_at(t));
        self.mem.push(t, memory_at(t));
        self.down.push(t, net_down_at(t));
        self.up.push(t, net_down_at(t + 7.0) * 0.25);
    }
}

impl Render for ChartsGallery {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let _ = self.live;

        // ----- sparklines ---------------------------------------------------------------------------------------------------------
        let vals =
            |f: fn(f64) -> f64| -> Vec<f32> { (0..40).map(|i| f(i as f64 * 1.5) as f32).collect() };
        let spark = |v: &[f32]| Sparkline::new(v).size(120.0, 28.0).max(100.0);
        let sparks = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(24.0))
            .p(px(16.0))
            .child(cell(
                "CPU, 0 to 100",
                &theme,
                spark(&vals(cpu_at)).build(&theme),
            ))
            .child(cell(
                "orange",
                &theme,
                spark(&vals(cpu_at)).tone(Tone::Orange).build(&theme),
            ))
            .child(cell(
                "green, no area",
                &theme,
                spark(&vals(cpu_at))
                    .tone(Tone::Green)
                    .area(false)
                    .build(&theme),
            ))
            .child(cell(
                "fits its data",
                &theme,
                Sparkline::new(&vals(|t| 800.0 + t * 3.0))
                    .size(120.0, 28.0)
                    .auto_range()
                    .build(&theme),
            ))
            .child(cell(
                "flat",
                &theme,
                Sparkline::new(&[5.0; 20])
                    .size(120.0, 28.0)
                    .max(100.0)
                    .build(&theme),
            ))
            .child(cell(
                "one value",
                &theme,
                Sparkline::new(&[40.0])
                    .size(120.0, 28.0)
                    .max(100.0)
                    .build(&theme),
            ))
            .child(cell(
                "none yet",
                &theme,
                Sparkline::new(&[]).size(120.0, 28.0).build(&theme),
            ))
            .child(cell(
                "in a cell (60 x 18)",
                &theme,
                spark(&vals(cpu_at))
                    .size(60.0, 18.0)
                    .stroke(1.25)
                    .build(&theme),
            ));
        let sparks = section("Sparkline", &theme, sparks);

        // ----- the live charts ---------------------------------------------------------------------------------------------------
        let now = self.clock;
        let cpu_card = StatsCard::new(
            "stats",
            "cpu",
            "CPU",
            format::percent(cpu_at(now)),
            WINDOW,
            cx,
        )
        .series(&self.cpu)
        .fixed_top(100.0)
        .now(now)
        .build();
        let mem_card = StatsCard::new(
            "stats",
            "memory",
            "Memory",
            format::memory_in_use(memory_at(now) as i64),
            WINDOW,
            cx,
        )
        .series(&self.mem)
        .minimum_top(1_073_741_824.0)
        .axis_label(|v| format::memory_in_use(v as i64))
        .now(now)
        .build();
        let net_card = StatsCard::new(
            "stats",
            "network",
            "Network",
            format!(
                "{} down · {} up",
                format::speed(net_down_at(now)),
                format::speed(net_down_at(now + 7.0) * 0.25)
            ),
            WINDOW,
            cx,
        )
        .series(&self.down)
        .series(&self.up)
        .minimum_top(1e6)
        .axis_label(|v| {
            if v <= 0.0 {
                "0".to_string()
            } else {
                format::speed(v)
            }
        })
        .now(now)
        .build();
        let empty = Series::new("CPU", Tone::Accent, WINDOW);
        let empty_card = StatsCard::new("stats", "empty", "CPU", "—", WINDOW, cx)
            .series(&empty)
            .fixed_top(100.0)
            .build();
        let minute = LineChart::new(60.0)
            .series(&self.cpu)
            .fixed_top(100.0)
            .now(now)
            .build(&theme);
        let cards = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .p(px(16.0))
            .child(cpu_card)
            .child(mem_card)
            .child(net_card)
            .child(labelled("no samples yet", &theme, empty_card))
            .child(labelled(
                "a one minute window (bare chart)",
                &theme,
                div().p(px(16.0)).child(minute),
            ));
        let cards = section(
            "Live line chart and stats card (10 points a second)",
            &theme,
            cards,
        );

        // ----- stacked bar and meters -----------------------------------------------------------------------------------------------
        let disk = StackedBar::new(
            "disk",
            vec![
                StackedSegment::new("Images", 12_300_000_000, Tone::Accent),
                StackedSegment::new("Containers", 2_100_000_000, Tone::Orange),
                StackedSegment::new("Volumes", 6_400_000_000, Tone::Green),
                StackedSegment::new("Build cache", 3_000_000_000, Tone::Gray),
            ],
        )
        .total(64_000_000_000)
        .free_label("Free")
        .build(&theme);
        let full = StackedBar::new(
            "disk-full",
            vec![
                StackedSegment::new("Images", 40_000_000_000, Tone::Accent),
                StackedSegment::new("Volumes", 23_000_000_000, Tone::Green),
            ],
        )
        .total(64_000_000_000)
        .free_label("Free")
        .build(&theme);
        let tiny = StackedBar::new(
            "disk-tiny",
            vec![
                StackedSegment::new("Images", 48_000_000, Tone::Accent),
                StackedSegment::new("Containers", 0, Tone::Orange),
            ],
        )
        .total(64_000_000_000)
        .free_label("Free")
        .build(&theme);
        let bars = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(16.0))
            .child(labelled(
                "disk use with its legend",
                &theme,
                div().px(px(16.0)).child(disk),
            ))
            .child(labelled(
                "nearly full",
                &theme,
                div().px(px(16.0)).child(full),
            ))
            .child(labelled(
                "a small use stays visible; an empty kind has no slice",
                &theme,
                div().px(px(16.0)).child(tiny),
            ));
        let bars = section("Stacked bar", &theme, bars);

        let meters = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(16.0))
            .child(labelled(
                "0 %",
                &theme,
                div().px(px(16.0)).child(meter(0.0, 6.0, &theme)),
            ))
            .child(labelled(
                "38 %",
                &theme,
                div().px(px(16.0)).child(meter(0.38, 6.0, &theme)),
            ))
            .child(labelled(
                "100 %",
                &theme,
                div().px(px(16.0)).child(meter(1.0, 6.0, &theme)),
            ))
            .child(labelled(
                "no known amount",
                &theme,
                div()
                    .px(px(16.0))
                    .child(indeterminate_meter("meter-indet", 6.0, &theme)),
            ));
        let meters = section("Meter", &theme, meters);

        // ----- the figures --------------------------------------------------------------------------------------------------------
        let rows: Vec<(&str, String)> = vec![
            ("memory in use, 0 bytes", format::memory_in_use(0)),
            ("memory in use, 48 MiB", format::memory_in_use(48 << 20)),
            ("memory in use, 512 MiB", format::memory_in_use(512 << 20)),
            ("memory in use, 1 GiB", format::memory_in_use(1 << 30)),
            ("memory in use, 1.5 GiB", format::memory_in_use(3 << 29)),
            ("memory setting, 512 MiB", format::memory_mebibytes(512)),
            ("memory setting, 4096 MiB", format::memory_mebibytes(4096)),
            ("disk, 64 000 000 000", format::disk(64_000_000_000)),
            ("disk, 12 300 000", format::disk(12_300_000)),
            ("disk, 500 000", format::disk(500_000)),
            ("disk, 0", format::disk(0)),
            ("speed, 33.4 MB/s", format::speed(33_400_000.0)),
            ("speed, 800 KB/s", format::speed(800_000.0)),
            ("count, 1240", format::count(1240)),
            ("percent, 41.6", format::percent(41.6)),
            ("time, 42 s", format::clock(42)),
        ];
        let figures =
            div()
                .flex()
                .flex_col()
                .p(px(16.0))
                .gap(px(4.0))
                .children(rows.into_iter().map(|(k, v)| {
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(12.0))
                        .child(
                            text_style(div(), TextStyle::Caption)
                                .w(px(200.0))
                                .text_color(theme.color(&color::TEXT3))
                                .child(k),
                        )
                        .child(
                            text_style(div(), TextStyle::Body)
                                .text_color(theme.color(&color::TEXT))
                                .child(v),
                        )
                }));
        let figures = section(
            "Figures (MB below 1 GB, no trailing zeros)",
            &theme,
            figures,
        );

        div()
            .size_full()
            .bg(theme.color(&color::PAGE))
            .p(px(metrics::S24))
            .flex()
            .flex_row()
            .items_start()
            .gap(px(metrics::S16))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::S16))
                    .w(px(600.0))
                    .flex_none()
                    .child(cards),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::S16))
                    .w(px(600.0))
                    .flex_none()
                    .child(sparks)
                    .child(bars)
                    .child(meters)
                    .child(figures),
            )
    }
}
