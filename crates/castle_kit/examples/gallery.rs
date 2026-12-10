// Colima Desk's own: written for castle_kit (MIT).
//! The gallery: every component of the kit in every state, in the look of `castle_tokens`.
//!
//! ```text
//! cargo run -p castle_kit --example gallery                       # a window; press D to flip light and dark
//! cargo run -p castle_kit --example gallery -- --dark            # starts dark
//! cargo run -p castle_kit --features pictures --example gallery -- --shoot tmp/gallery-light.png --scale 2
//! cargo run -p castle_kit --features pictures --example gallery -- --shoot tmp/gallery-dark.png --dark --scale 2
//! cargo run -p castle_kit --features pictures --example gallery -- --shoot-pair tmp/gallery-both.png --scale 2
//! ```
//!
//! `--shoot` draws headless (GPUI's `Window::render_to_image`), writes the picture and quits; no window opens.

#[path = "gallery/page.rs"]
mod page;
#[cfg(feature = "pictures")]
#[path = "gallery/shoot.rs"]
mod shoot;

use castle_kit::{register_fonts, Assets, Theme};
use castle_tokens::Appearance;
use gpui::{prelude::*, px, size, App, Bounds, WindowBounds, WindowOptions};

/// The window and the pictures are this many points wide and tall: wide enough for two columns of sections.
pub const WIDTH: f32 = 1280.0;
pub const HEIGHT: f32 = 2540.0;

struct Args {
    dark: bool,
    shoot: Option<String>,
    shoot_pair: Option<String>,
    scale: f32,
}

fn parse() -> Args {
    let mut a = Args {
        dark: false,
        shoot: None,
        shoot_pair: None,
        scale: 2.0,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--dark" => a.dark = true,
            "--light" => a.dark = false,
            "--shoot" => a.shoot = it.next(),
            "--shoot-pair" => a.shoot_pair = it.next(),
            "--scale" => a.scale = it.next().and_then(|v| v.parse().ok()).unwrap_or(2.0),
            "--help" | "-h" => {
                println!(
                    "gallery [--dark] [--shoot <file.png> [--scale n]] [--shoot-pair <file.png>]"
                );
                std::process::exit(0);
            }
            other => {
                eprintln!("gallery: unknown argument {other}");
                std::process::exit(2);
            }
        }
    }
    a
}

fn main() {
    let args = parse();
    if args.shoot.is_some() || args.shoot_pair.is_some() {
        #[cfg(feature = "pictures")]
        {
            if let Err(e) = shoot::run(
                args.shoot.as_deref(),
                args.shoot_pair.as_deref(),
                args.dark,
                args.scale,
            ) {
                eprintln!("gallery: {e:#}");
                std::process::exit(1);
            }
            return;
        }
        #[cfg(not(feature = "pictures"))]
        {
            eprintln!("gallery: --shoot needs the feature: cargo run -p castle_kit --features pictures --example gallery -- --shoot <file.png>");
            std::process::exit(2);
        }
    }
    let appearance = if args.dark {
        Appearance::Dark
    } else {
        Appearance::Light
    };
    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            register_fonts(cx).expect("the bundled fonts");
            castle_kit::gpui_base::init(cx);
            cx.set_global(Theme::system(appearance));
            let bounds = Bounds::centered(None, size(px(WIDTH.min(1280.0)), px(900.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            };
            cx.open_window(options, |_, cx| cx.new(page::Gallery::new))
                .expect("the gallery window");
            cx.activate(true);
        });
}
