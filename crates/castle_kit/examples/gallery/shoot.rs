// Colima Desk's own: written for castle_kit (MIT); the method is Blitz's `shoot.rs` and `headless.rs` (render_to_image).
//! Pictures without a window: GPUI's `HeadlessAppContext` draws the gallery with the real renderer into a texture at any scale.

use crate::page::Gallery;
use anyhow::{anyhow, Context as _, Result};
use castle_kit::{register_fonts, Assets, Theme};
use castle_tokens::Appearance;
use gpui::{px, size, AnyWindowHandle, AppContext as _, HeadlessAppContext};
use image::RgbaImage;
use std::{path::Path, sync::Arc, time::Duration};

/// The most frames the motion clock runs before a picture.
const SETTLE_LIMIT: usize = 90;

/// A picture with nothing drawn would be one flat colour.
fn looks_drawn(img: &RgbaImage) -> bool {
    let first = img.get_pixel(0, 0);
    img.pixels().step_by(997).any(|p| p != first)
}

fn save(img: &RgbaImage, path: &Path) -> Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
    }
    img.save(path)
        .map_err(|e| anyhow!("writing {}: {e}", path.display()))
}

/// One picture of the gallery at `scale` in `appearance`.
fn picture(appearance: Appearance, scale: f32, section: Option<&str>) -> Result<RgbaImage> {
    // Two pictures of the same screen are the same bytes: nothing breathes or turns.
    castle_kit::freeze_breath(Some(0.5));
    let platform = gpui_platform::current_platform(true);
    let mut cx = HeadlessAppContext::with_platform(
        platform.text_system(),
        Arc::new(Assets),
        gpui_platform::current_headless_renderer,
    );
    cx.update(|app| -> Result<()> {
        register_fonts(app).context("registering the bundled fonts")?;
        castle_kit::gpui_base::init(app);
        app.set_global(Theme::new(appearance));
        Ok(())
    })?;
    let table = section == Some("table");
    let forms = section == Some("forms");
    let charts = section == Some("charts");
    let u6 = section
        .filter(|s| crate::kit_u6_section::is_section(s))
        .map(String::from);
    let height = if let Some(name) = &u6 {
        crate::kit_u6_section::height_of(name)
    } else if table {
        crate::TABLE_HEIGHT
    } else if forms {
        crate::FORMS_HEIGHT
    } else if charts {
        crate::CHARTS_HEIGHT
    } else {
        crate::HEIGHT
    };
    let window = cx
        .open_window(size(px(crate::WIDTH), px(height)), move |window, app| {
            if let Some(name) = &u6 {
                let view: gpui::AnyView = match name.as_str() {
                    "logs" => app
                        .new(|cx| crate::kit_u6_section::LogsGallery::new(window, cx))
                        .into(),
                    "terminal" => app
                        .new(|cx| crate::kit_u6_section::TerminalGallery::new(window, cx))
                        .into(),
                    _ => app
                        .new(|cx| crate::kit_u6_section::FilesGallery::new(window, cx))
                        .into(),
                };
                app.new(|_| crate::table_section::Root(view))
            } else if forms {
                let v = app.new(|cx| crate::forms_section::FormsGallery::new(window, cx));
                app.new(|_| crate::table_section::Root(v.into()))
            } else if charts {
                let v = app.new(|cx| crate::charts_section::ChartsGallery::new(false, window, cx));
                app.new(|_| crate::table_section::Root(v.into()))
            } else if table {
                {
                    let v = app.new(|cx| crate::table_section::TableGallery::new(window, cx));
                    app.new(|_| crate::table_section::Root(v.into()))
                }
            } else {
                {
                    let v = app.new(Gallery::new);
                    app.new(|_| crate::table_section::Root(v.into()))
                }
            }
        })
        .map_err(|e| anyhow!("{e:#}"))?;
    let any: AnyWindowHandle = window.into();
    cx.simulate_window_scale_factor_change(any, scale);
    let frame = Duration::from_micros(16_667);
    // Two frames: the first one measures text, the second one lays out with the measures. Then run the clock until everything is at rest.
    for i in 0..(2 + SETTLE_LIMIT) {
        if i >= 2 {
            cx.advance_clock(frame);
        }
        let ran = cx.update_window(any, |_, window, app| {
            window.refresh();
            window.draw(app).clear(app);
            window.simulate_next_frame(app)
        })?;
        cx.run_until_parked();
        if i >= 3 && ran == 0 {
            break;
        }
    }
    let img = cx
        .capture_screenshot(any)
        .context("render_to_image failed")?;
    if !looks_drawn(&img) {
        return Err(anyhow!("the picture is one flat colour: nothing was drawn"));
    }
    Ok(img)
}

pub fn run(
    single: Option<&str>,
    pair: Option<&str>,
    dark: bool,
    scale: f32,
    section: Option<&str>,
) -> Result<()> {
    if let Some(path) = single {
        let img = picture(
            if dark {
                Appearance::Dark
            } else {
                Appearance::Light
            },
            scale,
            section,
        )?;
        save(&img, Path::new(path))?;
        println!("{path}: {}x{} px", img.width(), img.height());
    }
    if let Some(path) = pair {
        let light = picture(Appearance::Light, scale, section)?;
        let dark = picture(Appearance::Dark, scale, section)?;
        let gap = 0u32;
        let mut both = RgbaImage::new(
            light.width() + gap + dark.width(),
            light.height().max(dark.height()),
        );
        image::imageops::replace(&mut both, &light, 0, 0);
        image::imageops::replace(&mut both, &dark, (light.width() + gap) as i64, 0);
        save(&both, Path::new(path))?;
        println!(
            "{path}: {}x{} px (light left, dark right)",
            both.width(),
            both.height()
        );
    }
    Ok(())
}
