// Colima Desk's own: written for the v0.3 Rust app (MIT); the method is the kit gallery's `shoot.rs`.
//! The headless draw: GPUI's `HeadlessAppContext` renders the shell with the real renderer into a texture at any scale.

use crate::{check_state, Spec};
use anyhow::{anyhow, Context as _, Result};
use castle_kit::{register_fonts, Assets, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::menubar::PanelView;
use desk_ui::{Shell, ShellEnv, WorldInfo};
use gpui::{px, size, AnyWindowHandle, AppContext as _, HeadlessAppContext};
use image::RgbaImage;
use std::{path::Path, sync::Arc, time::Duration};

/// The most frames the motion clock runs before a picture.
const SETTLE_LIMIT: usize = 90;
/// The longest the effects of a page may take to answer (real time) before the picture is taken anyway.
const EFFECT_WAIT: Duration = Duration::from_secs(5);

/// A picture with one flat colour has nothing drawn: every pixel equals the first one.
pub fn looks_drawn(img: &RgbaImage) -> bool {
    let first = img.get_pixel(0, 0);
    img.pixels().any(|p| p != first)
}

pub fn save(img: &RgbaImage, path: &Path) -> Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
    }
    img.save(path)
        .map_err(|e| anyhow!("writing {}: {e}", path.display()))
}

/// A headless GPUI app with the bundled fonts, the kit and the theme of `appearance`.
fn headless_context(appearance: Appearance) -> Result<HeadlessAppContext> {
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
        // Pictures are drawn in Inter at the design's size, the same on every machine (the baselines); `COLIMA_DESK_FONT=<family>` and
        // `COLIMA_DESK_TEXT_SCALE=<n>` draw them as the app draws on a desktop with that UI font ("Ubuntu Sans" and 1.128 for Ubuntu).
        if let Some(family) = std::env::var("COLIMA_DESK_FONT")
            .ok()
            .filter(|f| !f.trim().is_empty())
        {
            castle_kit::use_text_family(app.text_system(), Some(&family));
        }
        castle_kit::gpui_base::init(app);
        app.set_global(Theme::new(appearance));
        Ok(())
    })?;
    Ok(cx)
}

/// The window the update picture of `state` needs, in points: measured, with the window's own text, as the app sizes its window
/// (`desk_ui::updates::UpdateView::wanted_size`).
pub fn measure_update_window(state: &str) -> Result<(u32, u32)> {
    let mut cx = headless_context(Appearance::Light)?;
    let first = size(
        px(desk_ui::updates::WINDOW_SIZE.0),
        px(desk_ui::updates::WINDOW_SIZE.1),
    );
    let name = state.to_string();
    let handle = cx
        .open_window(first, move |window, app| {
            desk_ui::updates::picture_view(&name, window, app).expect("a state of the window")
        })
        .map_err(|e| anyhow!("{e:#}"))?;
    cx.run_until_parked();
    let any: AnyWindowHandle = handle.into();
    let wanted = cx.update_window(any, |root, window, app| {
        let view = root
            .downcast::<desk_ui::updates::UpdateView>()
            .expect("the update view");
        view.read(app).wanted_size(window)
    })?;
    Ok((wanted.0.ceil() as u32, wanted.1.ceil() as u32))
}

/// Draws one picture of `spec`. Fails when the world or state is unknown, or when the picture is one flat colour.
pub fn picture(spec: &Spec) -> Result<RgbaImage> {
    if let Some(state) = &spec.state {
        if spec.update {
            if !desk_ui::updates::STATES.contains(&state.as_str()) {
                return Err(anyhow!(
                    "The update window has no state \"{state}\"; its states are {}",
                    desk_ui::updates::STATES.join(", ")
                ));
            }
        } else if spec.panel {
            if !desk_ui::menubar::STATES.contains(&state.as_str()) {
                return Err(anyhow!(
                    "The tray panel has no state \"{state}\"; its states are {}",
                    desk_ui::menubar::STATES.join(", ")
                ));
            }
        } else {
            check_state(spec.page, state).map_err(|e| anyhow!(e))?;
        }
    }
    let world = World::load(&spec.world).map_err(|e| anyhow!(e))?;
    let env = ShellEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: spec.target.clone(),
        state: spec.state.clone(),
    };
    let appearance = spec.appearance;
    let mut cx = headless_context(appearance)?;
    let page = spec.page;
    let window_size = size(px(spec.size.0 as f32), px(spec.size.1 as f32));
    let any: AnyWindowHandle = if spec.update {
        // The Software Update window, alone: its content at its own fixed size.
        let state = spec.state.clone().unwrap_or_else(|| "found".into());
        cx.open_window(window_size, move |window, app| {
            desk_ui::updates::picture_view(&state, window, app).expect("a state of the window")
        })
        .map_err(|e| anyhow!("{e:#}"))?
        .into()
    } else if spec.panel {
        // The tray's launcher panel, alone in a window of its own size (it has no sidebar and no toolbar).
        let clients = env.clients.clone();
        let state = spec.state.clone();
        cx.open_window(window_size, move |window, app| {
            let panel = app.new(|cx| PanelView::new(clients, state.as_deref(), None, window, cx));
            app.new(|_| Desk { panel })
        })
        .map_err(|e| anyhow!("{e:#}"))?
        .into()
    } else {
        cx.open_window(window_size, move |window, app| {
            app.new(|cx| Shell::new(env, page, window, cx))
        })
        .map_err(|e| anyhow!("{e:#}"))?
        .into()
    };
    cx.simulate_window_scale_factor_change(any, spec.scale);

    // The page's effects (loading its lists) answer on other threads: wait for them, then let the motion clock run to rest.
    let started = std::time::Instant::now();
    let frame = Duration::from_micros(16_667);
    let mut quiet = 0;
    for i in 0..(2 + SETTLE_LIMIT + 600) {
        if i >= 2 {
            cx.advance_clock(frame);
        }
        let ran = cx.update_window(any, |_, window, app| {
            window.refresh();
            window.draw(app).clear(app);
            window.simulate_next_frame(app)
        })?;
        cx.run_until_parked();
        let waiting = desk_ui::runtime::pending() > 0 && started.elapsed() < EFFECT_WAIT;
        if waiting {
            std::thread::sleep(Duration::from_millis(5));
            quiet = 0;
            continue;
        }
        if i >= 3 && ran == 0 {
            quiet += 1;
            if quiet >= 2 {
                break;
            }
        }
    }
    // `COLIMA_DESK_SHOOT_PRESS=x,y` (points) holds the mouse down at that place: the picture of a pressed button.
    if let Some((x, y)) = std::env::var("COLIMA_DESK_SHOOT_PRESS")
        .ok()
        .and_then(|v| {
            v.split_once(',')
                .map(|(a, b)| (a.trim().parse::<f32>(), b.trim().parse::<f32>()))
        })
        .and_then(|(a, b)| Some((a.ok()?, b.ok()?)))
    {
        let at = gpui::point(px(x), px(y));
        cx.update_window(any, |_, window, app| {
            window.dispatch_event(
                gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                    position: at,
                    pressed_button: None,
                    modifiers: gpui::Modifiers::default(),
                }),
                app,
            );
            window.dispatch_event(
                gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                    button: gpui::MouseButton::Left,
                    position: at,
                    modifiers: gpui::Modifiers::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                app,
            );
        })?;
        for _ in 0..12 {
            cx.advance_clock(frame);
            cx.update_window(any, |_, window, app| {
                window.refresh();
                window.draw(app).clear(app);
                window.simulate_next_frame(app)
            })?;
            cx.run_until_parked();
        }
    }
    let img = cx
        .capture_screenshot(any)
        .context("render_to_image failed")?;
    if !looks_drawn(&img) {
        return Err(anyhow!(
            "the picture of {} is one flat colour: nothing was drawn",
            spec.page.id()
        ));
    }
    Ok(img)
}

/// What stands behind the tray panel in a picture: the desktop, a flat colour, with the panel at its top.
struct Desk {
    panel: gpui::Entity<PanelView>,
}

impl gpui::Render for Desk {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use castle_kit::ThemeExt as _;
        use gpui::{div, prelude::*};
        div()
            .size_full()
            .p(px(24.0))
            .flex()
            .items_start()
            .justify_center()
            .bg(cx.theme().color(&castle_tokens::color::FILL2))
            .child(
                div()
                    .w(px(desk_ui::menubar::PANEL_WIDTH))
                    .child(self.panel.clone()),
            )
    }
}
