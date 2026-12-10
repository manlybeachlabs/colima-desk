// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The composition root: builds the fake world, starts the kit, opens the window with the shell, starts the test driver when asked.
//! Job U1 owns this file after the skeleton job.

use crate::args::Args;
use castle_kit::Assets;
use desk_fakes::World;
use desk_ui::{Shell, ShellEnv, WorldInfo};
use gpui::{prelude::*, px, size, App, Bounds, WindowBounds, WindowOptions};
use std::time::Duration;

/// How long a step of a long fake call takes in the demo (start, stop, pull), so progress is visible.
const DEMO_DELAY: Duration = Duration::from_millis(400);

pub fn run(args: Args) -> Result<(), String> {
    let world = World::load(&args.world)?.with_delay(DEMO_DELAY);
    let env = ShellEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: args.target.clone(),
        state: args.state.clone(),
    };
    let ids = std::env::var("COLIMA_DESK_TEST_IDS")
        .ok()
        .filter(|v| !v.is_empty());
    if ids.is_some() {
        castle_kit::test_id::enable();
    }
    let (appearance, page, (w, h)) = (args.appearance, args.page, args.size);
    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            if let Err(e) = desk_ui::init(cx, appearance) {
                eprintln!("colima_desk: {e}");
                cx.quit();
                return;
            }
            let bounds = Bounds::centered(None, size(px(w as f32), px(h as f32)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(
                    px(desk_ui::MIN_SIZE.0 as f32),
                    px(desk_ui::MIN_SIZE.1 as f32),
                )),
                ..Default::default()
            };
            match cx.open_window(options, move |window, cx| {
                cx.new(|cx| Shell::new(env, page, window, cx))
            }) {
                Ok(window) => {
                    if let Some(target) = &ids {
                        crate::ids_socket::start(target, window, cx);
                    }
                }
                Err(e) => {
                    eprintln!("colima_desk: the window did not open: {e:#}");
                    cx.quit();
                    return;
                }
            }
            cx.activate(true);
        });
    Ok(())
}
