// Colima Desk's own: written for the v0.3 Rust app (MIT); the method is castle_render's `shoot.rs`.
//! Draws the launcher panel headless, like `castle_render` does a page:
//! `cargo run -p desk_ui --example menubar_render -- <world> <light|dark> <out.png> [height]`

use castle_kit::{register_fonts, Assets, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::menubar::PanelView;
use gpui::{px, size, AppContext as _, HeadlessAppContext};
use std::{sync::Arc, time::Duration};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (world, look, out) = (&args[1], &args[2], &args[3]);
    let appearance = if look == "dark" {
        Appearance::Dark
    } else {
        Appearance::Light
    };
    let height: f32 = args.get(4).and_then(|h| h.parse().ok()).unwrap_or(300.0);
    let clients = World::load(world).expect("world").clients();
    castle_kit::freeze_breath(Some(0.5));
    let platform = gpui_platform::current_platform(true);
    let mut cx = HeadlessAppContext::with_platform(
        platform.text_system(),
        Arc::new(Assets),
        gpui_platform::current_headless_renderer,
    );
    cx.update(|app| {
        register_fonts(app).unwrap();
        castle_kit::gpui_base::init(app);
        app.set_global(Theme::new(appearance));
    });
    let window = cx
        .open_window(size(px(344.0), px(height)), move |window, app| {
            app.new(|cx| PanelView::new(clients, None, None, window, cx))
        })
        .unwrap();
    let any: gpui::AnyWindowHandle = window.into();
    cx.simulate_window_scale_factor_change(any, 2.0);
    let frame = Duration::from_micros(16_667);
    for i in 0..60 {
        if i >= 2 {
            cx.advance_clock(frame);
        }
        let _ = cx.update_window(any, |_, w, app| {
            w.refresh();
            w.draw(app).clear(app);
            w.simulate_next_frame(app)
        });
        cx.run_until_parked();
        if desk_ui::runtime::pending() > 0 {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let img = cx.capture_screenshot(any).expect("screenshot");
    if let Some(dir) = std::path::Path::new(out).parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    img.save(out).unwrap();
    println!("{out}: {}x{}", img.width(), img.height());
}
