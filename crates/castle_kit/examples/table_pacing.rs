// Colima Desk's own: written for castle_kit (MIT).
//! The pacing check of the data table: a 10,000-row table scrolls for a few seconds of frames and the time of every frame (build,
//! layout and paint on the CPU, `Window::draw`) is measured. The target is 95 percent of frames under 16.7 ms.
//!
//! ```text
//! cargo run --release -p castle_kit --features pictures --example table_pacing [-- --rows 10000 --frames 900]
//! ```
//!
//! It draws headless with the real renderer's scene building; what it leaves out is the GPU present, which the display link paces.

use castle_kit::{
    register_fonts,
    table::{secondary_cell, status_cell, text_cell, Column, Table, TableRow, TableState},
    Assets, StatusShape, Theme,
};
use castle_tokens::Appearance;
use gpui::{
    point, prelude::*, px, size, Context, Entity, HeadlessAppContext, IntoElement, Render, Window,
};
use std::{rc::Rc, sync::Arc, time::Instant};

struct Host {
    state: Entity<TableState>,
    rows: Rc<[TableRow]>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div().size_full().child(
            Table::new("p", &self.state)
                .columns([
                    Column::new("name", "Name").grow(),
                    Column::new("status", "Status").width(110.0),
                    Column::new("age", "Age").width(80.0),
                ])
                .rows(self.rows.clone())
                .cell(|key, col, _, cx| match col {
                    "name" => text_cell(key.to_string(), cx),
                    "status" => status_cell(format!("s{key}"), StatusShape::Dot, "Running", cx),
                    _ => secondary_cell("12d", cx),
                }),
        )
    }
}

fn main() {
    let mut rows_n = 10_000usize;
    let mut frames = 900usize;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--rows" => rows_n = it.next().and_then(|v| v.parse().ok()).unwrap_or(rows_n),
            "--frames" => frames = it.next().and_then(|v| v.parse().ok()).unwrap_or(frames),
            _ => {}
        }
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
    let rows: Rc<[TableRow]> = (0..rows_n)
        .map(|i| TableRow::new(format!("container-{i:05}")).group(format!("project-{}", i / 500)))
        .collect::<Vec<_>>()
        .into();
    let mut state_out = None;
    let window = cx
        .open_window(size(px(1100.0), px(800.0)), |_, app| {
            let state = app.new(TableState::new);
            state_out = Some(state.clone());
            app.new(|_| Host { state, rows })
        })
        .expect("window");
    let state = state_out.unwrap();
    let any: gpui::AnyWindowHandle = window.into();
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
    let scroll = cx.update(|app| state.read(app).scroll_handle().clone());
    let total_h = (rows_n + rows_n / 500) as f32 * castle_kit::table::ROW_HEIGHT;
    let mut times = Vec::with_capacity(frames);
    let mut y = 0.0f32;
    let mut speed = 18.0f32; // points a frame: a brisk trackpad flick; the speed changes so every stretch is met
    for f in 0..frames {
        if f % 150 == 0 {
            speed = [18.0, 60.0, 140.0, 400.0, 30.0, 90.0][(f / 150) % 6];
        }
        y = (y + speed) % (total_h - 800.0);
        scroll
            .0
            .borrow()
            .base_handle
            .set_offset(point(px(0.0), px(-y)));
        times.push(draw(&mut cx));
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pct = |p: f64| times[((times.len() as f64 * p) as usize).min(times.len() - 1)];
    let under = times.iter().filter(|t| **t < 16.7).count() as f64 / times.len() as f64 * 100.0;
    println!(
        "{rows_n} rows, {frames} frames: p50 {:.2} ms, p95 {:.2} ms, p99 {:.2} ms, max {:.2} ms; {under:.1}% of frames under 16.7 ms",
        pct(0.50),
        pct(0.95),
        pct(0.99),
        times[times.len() - 1]
    );
    if under < 95.0 {
        std::process::exit(1);
    }
}
