// Colima Desk's own: written for the v0.3 Rust app (MIT); the method is `castle_render`'s `shoot.rs` (GPUI's `render_to_image`).
//! Pictures of the Docker permission page, light and dark, in each of its states, with no window:
//!
//! ```text
//! cargo run -p desk_ui --example permissions_pictures -- tmp/snaps
//! → tmp/snaps/permissions.<state>/linux-<light|dark>-1280x800.png
//! ```
//!
//! `castle_render` draws registered pages only; this page has no sidebar item, so it has its own small tool.

use castle_kit::{register_fonts, Assets, Theme};
use castle_tokens::Appearance;
use desk_ui::permissions::{fixture, PermissionsView, STATES};
use gpui::{prelude::*, px, size, AnyWindowHandle, HeadlessAppContext};
use std::{path::PathBuf, sync::Arc, time::Duration};

fn main() {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "tmp/snaps".into()),
    );
    for state in STATES {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let facts = fixture(state).unwrap();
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
                app.set_global(Theme::new(appearance));
            });
            let window = cx
                .open_window(size(px(1280.0), px(800.0)), move |_, app| {
                    app.new(|_| PermissionsView::with_facts(facts))
                })
                .expect("window");
            let any: AnyWindowHandle = window.into();
            cx.simulate_window_scale_factor_change(any, 2.0);
            for i in 0..40 {
                if i >= 2 {
                    cx.advance_clock(Duration::from_micros(16_667));
                }
                let _ = cx.update_window(any, |_, window, app| {
                    window.refresh();
                    window.draw(app).clear(app);
                    window.simulate_next_frame(app)
                });
                cx.run_until_parked();
            }
            let img = cx.capture_screenshot(any).expect("render_to_image");
            let first = *img.get_pixel(0, 0);
            assert!(
                img.pixels().any(|p| *p != first),
                "the picture is one flat colour"
            );
            let name = if appearance.is_dark() {
                "dark"
            } else {
                "light"
            };
            let path = out
                .join(format!("permissions.{state}"))
                .join(format!("linux-{name}-1280x800.png"));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            img.save(&path).expect("save");
            println!("{}", path.display());
        }
    }
}
