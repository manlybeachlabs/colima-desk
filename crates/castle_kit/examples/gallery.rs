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

#[path = "gallery/charts_section.rs"]
mod charts_section;
#[path = "gallery/forms_section.rs"]
mod forms_section;
#[path = "gallery/kit_u6_section.rs"]
mod kit_u6_section;
#[path = "gallery/page.rs"]
mod page;
#[path = "gallery/resource_list.rs"]
mod resource_list;
#[cfg(feature = "pictures")]
#[path = "gallery/shoot.rs"]
mod shoot;
#[path = "gallery/table_section.rs"]
mod table_section;

use castle_kit::{register_fonts, Assets, Theme};
use castle_tokens::Appearance;
use gpui::{prelude::*, px, size, App, Bounds, WindowBounds, WindowOptions};

/// The window and the pictures are this many points wide and tall: wide enough for two columns of sections.
pub const WIDTH: f32 = 1280.0;
pub const HEIGHT: f32 = 2540.0;
/// The height of the table section's picture.
pub const TABLE_HEIGHT: f32 = 2940.0;
/// The heights of the forms and charts sections' pictures.
pub const FORMS_HEIGHT: f32 = 2650.0;
pub const CHARTS_HEIGHT: f32 = 1500.0;

struct Args {
    dark: bool,
    shoot: Option<String>,
    shoot_pair: Option<String>,
    scale: f32,
    /// `--section table`: the data table, list-and-detail and toolbar section on its own.
    section: Option<String>,
}

fn parse() -> Args {
    let mut a = Args {
        dark: false,
        shoot: None,
        shoot_pair: None,
        scale: 2.0,
        section: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--dark" => a.dark = true,
            "--light" => a.dark = false,
            "--shoot" => a.shoot = it.next(),
            "--section" => a.section = it.next(),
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
                args.section.as_deref(),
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
            let table = args.section.as_deref() == Some("table");
            let section = args.section.clone();
            let u6 = args
                .section
                .clone()
                .filter(|s| kit_u6_section::is_section(s));
            cx.open_window(options, move |window, cx| {
                if let Some(name) = u6 {
                    let view: gpui::AnyView = match name.as_str() {
                        "logs" => cx
                            .new(|cx| kit_u6_section::LogsGallery::new(window, cx))
                            .into(),
                        "terminal" => cx
                            .new(|cx| kit_u6_section::TerminalGallery::new(window, cx))
                            .into(),
                        _ => cx
                            .new(|cx| kit_u6_section::FilesGallery::new(window, cx))
                            .into(),
                    };
                    cx.new(|_| table_section::Root(view))
                } else if section.as_deref() == Some("forms") {
                    let v = cx.new(|cx| forms_section::FormsGallery::new(window, cx));
                    cx.new(|_| table_section::Root(v.into()))
                } else if section.as_deref() == Some("charts") {
                    let v = cx.new(|cx| charts_section::ChartsGallery::new(true, window, cx));
                    cx.new(|_| table_section::Root(v.into()))
                } else if table {
                    let v = cx.new(|cx| table_section::TableGallery::new(window, cx));
                    cx.new(|_| table_section::Root(v.into()))
                } else {
                    let v = cx.new(page::Gallery::new);
                    cx.new(|_| table_section::Root(v.into()))
                }
            })
            .expect("the gallery window");
            cx.activate(true);
        });
}
