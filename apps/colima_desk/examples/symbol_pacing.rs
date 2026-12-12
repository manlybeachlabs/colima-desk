// Colima Desk's own: written for the v0.3 Rust app (MIT); the method is the kit's `table_pacing`.
//! The speed check of the Mac's symbols: a page of 40 icons drawn for the first time (every symbol asked of macOS), then a scroll
//! through 200 rows of five icons each with the cache warm; the time of every frame (build, layout and paint on the CPU,
//! `Window::draw`) is measured. The target is no frame over 17 ms once the cache is warm.
//!
//! ```text
//! cargo run --release -p colima_desk --features pictures --example symbol_pacing [-- --frames 600] [--lucide]
//! ```
//! `--lucide` keeps the SVG icons, for the comparison.

use castle_kit::{icon, register_fonts, Assets, Theme};
use castle_tokens::{color, Appearance};
use gpui::{
    div, point, prelude::*, px, size, Context, HeadlessAppContext, IntoElement, Render,
    ScrollHandle, Window,
};
use std::{sync::Arc, time::Instant};

const IDS: &[&str] = &[
    "refresh-cw",
    "trash",
    "plus",
    "search",
    "play-fill",
    "stop-fill",
    "copy",
    "terminal",
    "chevron-right",
    "settings",
    "folder",
    "globe",
    "layers",
    "server",
    "link",
    "info",
];

struct Host {
    scroll: ScrollHandle,
    rows: usize,
    first_page: bool,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let ink = theme.color(&color::TEXT2);
        if self.first_page {
            // 40 icons: the 16 ids at two sizes and a few more weights.
            return div()
                .size_full()
                .flex()
                .flex_wrap()
                .gap(px(8.0))
                .p(px(12.0))
                .children((0..40).map(|i| {
                    icon(IDS[i % IDS.len()], 16.0 + (i / IDS.len()) as f32 * 2.0, ink)
                        .point(13.0 + (i / IDS.len()) as f32)
                }))
                .into_any_element();
        }
        div()
            .id("rows")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children((0..self.rows).map(|r| {
                div()
                    .h(px(44.0))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(icon("layers", 24.0, ink).point(19.0).hierarchical())
                    .child(div().flex_1().child(format!("container-{r}")))
                    .child(icon("link", 16.0, ink).point(12.0))
                    .child(icon("stop-fill", 16.0, ink).point(12.0))
                    .child(icon("trash", 16.0, ink).point(12.0))
                    .child(icon("chevron-right", 12.0, ink).point(11.0))
            }))
            .into_any_element()
    }
}

fn main() {
    let mut frames = 600usize;
    let mut lucide = false;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--frames" => frames = it.next().and_then(|v| v.parse().ok()).unwrap_or(frames),
            "--lucide" => lucide = true,
            _ => {}
        }
    }
    if !lucide {
        colima_desk::symbols::install();
    }
    castle_kit::freeze_breath(Some(0.5));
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
    let open = |cx: &mut HeadlessAppContext, first_page: bool| {
        let scroll = ScrollHandle::new();
        let handle = scroll.clone();
        let window = cx
            .open_window(size(px(900.0), px(700.0)), move |_, app| {
                app.new(|_| Host {
                    scroll,
                    rows: 200,
                    first_page,
                })
            })
            .expect("window");
        let any: gpui::AnyWindowHandle = window.into();
        cx.simulate_window_scale_factor_change(any, 2.0);
        (any, handle)
    };
    let draw = |cx: &mut HeadlessAppContext, any: gpui::AnyWindowHandle| {
        let t = Instant::now();
        cx.update_window(any, |_, w, app| {
            w.refresh();
            w.draw(app).clear(app);
        })
        .unwrap();
        t.elapsed().as_secs_f64() * 1000.0
    };

    if !lucide {
        // What macOS costs for one symbol, asked directly 40 times (the first draw of a page pays this once per distinct symbol).
        let t = Instant::now();
        for i in 0..40 {
            let name = ["arrow.clockwise", "trash", "plus", "magnifyingglass"][i % 4];
            desk_platform::symbols::draw(&desk_platform::symbols::Draw {
                name,
                point: 13.0 + i as f32 * 0.1,
                weight: 0.0,
                scale: 2,
                paint: desk_platform::symbols::Paint::Monochrome([0.1, 0.1, 0.1, 1.0]),
                box_size: 24.0,
                pixel_scale: 2.0,
                rotation: 0.0,
            })
            .expect("symbol");
        }
        println!(
            "macOS draws 40 symbols in {:.2} ms",
            t.elapsed().as_secs_f64() * 1000.0
        );
    }
    let (page, _) = open(&mut cx, true);
    castle_kit::symbols::clear_cache();
    let cold = draw(&mut cx, page);
    let warm: Vec<f64> = (0..20).map(|_| draw(&mut cx, page)).collect();
    println!(
        "a page of 40 icons: first draw {cold:.2} ms (cache {} bitmaps, {} drawn by the system), then {:.2} ms",
        castle_kit::symbols::cached(),
        castle_kit::symbols::draws(),
        warm.iter().cloned().fold(0.0, f64::max)
    );

    let (any, scroll) = open(&mut cx, false);
    let first = draw(&mut cx, any);
    for _ in 0..5 {
        draw(&mut cx, any);
    }
    println!("200 rows: first draw {first:.2} ms");
    let total = 200.0 * 44.0 - 700.0;
    let mut times = Vec::with_capacity(frames);
    let (mut y, mut speed) = (0.0f32, 18.0f32);
    for f in 0..frames {
        if f % 100 == 0 {
            speed = [18.0, 60.0, 140.0, 400.0, 30.0, 90.0][(f / 100) % 6];
        }
        y = (y + speed) % total;
        scroll.set_offset(point(px(0.0), px(-y)));
        times.push(draw(&mut cx, any));
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pct = |p: f64| times[((times.len() as f64 * p) as usize).min(times.len() - 1)];
    let over = times.iter().filter(|t| **t > 17.0).count();
    println!(
        "scroll, {frames} frames ({}): p50 {:.2} ms, p95 {:.2} ms, p99 {:.2} ms, max {:.2} ms; {over} frames over 17 ms; {} bitmaps drawn by the system in all",
        if lucide { "Lucide" } else { "SF Symbols" },
        pct(0.50),
        pct(0.95),
        pct(0.99),
        times[times.len() - 1],
        castle_kit::symbols::draws()
    );
    if over > 0 {
        std::process::exit(1);
    }
}
