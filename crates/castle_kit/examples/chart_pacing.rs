// Colima Desk's own: written for castle_kit (MIT).
//! The pacing check of the live charts: three stats cards (CPU, memory, network with two lines) are fed ten samples a second for a minute
//! at 60 frames a second (3,600 frames), and the time of every frame (build, layout and paint on the CPU, `Window::draw`) is measured.
//! The target is 95 percent of frames under 16.7 ms.
//!
//! ```text
//! cargo run --release -p castle_kit --features pictures --example chart_pacing [-- --seconds 60 --window 120]
//! ```
//!
//! It draws headless with the real renderer's scene building; what it leaves out is the GPU present, which the display link paces.

use castle_kit::{
    charts::{format, Series, StatsCard},
    register_fonts, Assets, Theme,
};
use castle_tokens::{color::Tone, Appearance};
use gpui::{
    div, prelude::*, px, size, Context, Entity, HeadlessAppContext, IntoElement, Render, Window,
};
use std::{sync::Arc, time::Instant};

struct Data {
    cpu: Series,
    mem: Series,
    down: Series,
    up: Series,
    clock: f64,
    window: f64,
}

impl Data {
    fn feed(&mut self) {
        let t = self.clock;
        let cpu = 28.0
            + 14.0 * (t / 17.0).sin()
            + 6.0 * (t / 3.1).sin()
            + if (t as i64) % 41 < 3 { 35.0 } else { 0.0 };
        self.cpu.push(t, cpu);
        self.mem
            .push(t, (900.0 + 120.0 * (t / 40.0).sin() + t) * 1_048_576.0);
        let down = (1.5 + 1.4 * (t / 9.0).sin().abs()) * 1e6;
        self.down.push(t, down);
        self.up.push(t, down * 0.2 * (1.0 + (t * 3.0).sin().abs()));
    }
}

struct Host {
    data: Entity<Data>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let d = self.data.read(cx);
        let (window, now) = (d.window, d.clock);
        let cpu = StatsCard::new("p", "cpu", "CPU", "41 %", window, cx)
            .series(&d.cpu)
            .fixed_top(100.0)
            .now(now)
            .build();
        let mem = StatsCard::new("p", "mem", "Memory", "1.2 GB", window, cx)
            .series(&d.mem)
            .axis_label(|v| format::memory_in_use(v as i64))
            .now(now)
            .build();
        let net = StatsCard::new("p", "net", "Network", "2 MB/s", window, cx)
            .series(&d.down)
            .series(&d.up)
            .axis_label(format::speed)
            .now(now)
            .build();
        div()
            .size_full()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(cpu)
            .child(mem)
            .child(net)
    }
}

fn main() {
    let mut seconds = 60usize;
    let mut window_secs = 120.0f64;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--seconds" => seconds = it.next().and_then(|v| v.parse().ok()).unwrap_or(seconds),
            "--window" => {
                window_secs = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(window_secs)
            }
            _ => {}
        }
    }
    let platform = gpui_platform::current_platform(true);
    let mut cx = HeadlessAppContext::with_platform(
        platform.text_system(),
        Arc::new(Assets),
        gpui_platform::current_headless_renderer,
    );
    cx.update(|app| {
        register_fonts(app).expect("fonts");
        castle_kit::gpui_base::init(app);
        app.set_global(Theme::new(Appearance::Light));
    });
    let mut data_out = None;
    let win = cx
        .open_window(size(px(640.0), px(800.0)), |_, app| {
            let data = app.new(|_| {
                let mut d = Data {
                    cpu: Series::new("CPU", Tone::Accent, window_secs),
                    mem: Series::new("Memory", Tone::Accent, window_secs),
                    down: Series::new("Download", Tone::Accent, window_secs),
                    up: Series::new("Upload", Tone::Orange, window_secs),
                    clock: 0.0,
                    window: window_secs,
                };
                // A full window of history, ten samples a second.
                for i in 0..(window_secs * 10.0) as i64 {
                    d.clock = i as f64 / 10.0;
                    d.feed();
                }
                d
            });
            data_out = Some(data.clone());
            app.new(|_| Host { data })
        })
        .expect("window");
    let data = data_out.unwrap();
    let any: gpui::AnyWindowHandle = win.into();
    cx.simulate_window_scale_factor_change(any, 2.0);
    let draw = |cx: &mut HeadlessAppContext| {
        let t = Instant::now();
        cx.update_window(any, |_, w, app| {
            w.refresh();
            w.draw(app).clear(app);
        })
        .unwrap();
        t.elapsed().as_secs_f64() * 1000.0
    };
    for _ in 0..5 {
        draw(&mut cx);
    }
    let frames = seconds * 60;
    let mut times = Vec::with_capacity(frames);
    for f in 0..frames {
        // The clock runs smoothly (1/60 s a frame); a sample arrives every sixth frame.
        cx.update(|app| {
            data.update(app, |d, _| {
                d.clock += 1.0 / 60.0;
                if f % 6 == 0 {
                    d.feed();
                }
            })
        });
        times.push(draw(&mut cx));
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pct = |p: f64| times[((times.len() as f64 * p) as usize).min(times.len() - 1)];
    let under = times.iter().filter(|t| **t < 16.7).count() as f64 / times.len() as f64 * 100.0;
    println!(
        "{seconds} s at 10 samples a second ({} points a line), {frames} frames: p50 {:.2} ms, p95 {:.2} ms, p99 {:.2} ms, max {:.2} ms; {under:.1}% of frames under 16.7 ms",
        (window_secs * 10.0) as i64,
        pct(0.50),
        pct(0.95),
        pct(0.99),
        times[times.len() - 1]
    );
    if under < 95.0 {
        std::process::exit(1);
    }
}
