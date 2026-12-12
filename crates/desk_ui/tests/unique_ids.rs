// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The sweep of fr2 F2: on every page, in every state the page can draw, no two elements share a test id. The table keeps only the later
//! element of two with one id, so a press by that id (the driver's, or an `expectText`) silently reaches one of them: on the first run
//! both Colima rows were `first-run.start` and a press started `work` instead of `default`.

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, TestAppContext};
use std::time::Duration;

fn duplicates_of(
    app: &mut TestAppContext,
    world: &str,
    page: PageId,
    state: Option<&str>,
) -> Vec<String> {
    test_id::enable();
    app.executor().allow_parking();
    app.update(|cx| {
        cx.set_global(Theme::new(Appearance::Light));
        desk_ui::init(cx, Appearance::Light).expect("the kit starts");
    });
    let world = World::load(world).unwrap().with_delay(Duration::ZERO);
    let env = ShellEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: None,
        state: state.map(String::from),
    };
    let (_shell, cx) = app.add_window_view(move |window, cx| Shell::new(env, page, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    for _ in 0..12 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(15));
    }
    let window = cx.update(|window, _| window.window_handle().window_id().as_u64());
    test_id::clear_window(window);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    test_id::duplicate_ids(window)
}

/// Every page, in its first state, over the busy fake world (the lists have rows). The named states need worlds of their own and have
/// their own cases (first run: `case_fr2_05_no_screen_has_two_elements_with_one_id`).
#[gpui::test]
fn case_fr2_05_every_page_draws_each_id_once(app: &mut TestAppContext) {
    let mut found: Vec<String> = vec![];
    for page in PageId::ALL {
        let dup = duplicates_of(app, "busy-20", page, None);
        if !dup.is_empty() {
            found.push(format!("{}: {}", page.id(), dup.join(", ")));
        }
    }
    assert!(found.is_empty(), "ids drawn twice:\n{}", found.join("\n"));
}
