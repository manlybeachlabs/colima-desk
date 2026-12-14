// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! E5 of the explore test of beta.3: the head at the sidebar top (the switcher button before docs/spec-connections-ia.md, ia-S09) shows
//! "Colima on this computer" and its second line whole at the default window size, on the layout where the round toggle sits beside it
//! (Linux). The button's two lines are as wide as the glyphs of the longest
//! words the second line takes ("Docker 29.1 · no Colima", 23 characters at 11 pt, about 130 pt in Inter) need.

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, TestAppContext};

/// Inter at 13 pt semibold: "Colima on this computer" is about 160 pt; at 11 pt: "Docker 29.1 · no Colima" is about 130 pt.
const LONGEST_LINE: f32 = 132.0;
const NAME: f32 = 150.0;

#[gpui::test]
fn case_shell_118_the_switcher_button_shows_this_computer_and_its_line_whole(
    cx: &mut TestAppContext,
) {
    // The Linux layout (the toggle beside the button) on whatever machine runs the test.
    std::env::set_var("CASTLE_PLATFORM", "linux");
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
    let world = World::load("busy-20").unwrap();
    let env = ShellEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: None,
        state: None,
    };
    let (_shell, cx) =
        cx.add_window_view(move |window, cx| Shell::new(env, PageId::Containers, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    for _ in 0..10 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let window_id = cx.update(|window, _| window.window_handle().window_id().as_u64());
    let table = test_id::snapshot_window(window_id);
    let find = |id: &str| {
        table
            .iter()
            .rev()
            .find(|e| e.id == id)
            .unwrap_or_else(|| panic!("no {id}"))
    };
    let (name, line) = (find("shell.connection-name"), find("shell.connection-line"));
    assert_eq!(name.text, "Colima on this computer");
    assert!(
        name.w >= NAME && line.w >= LONGEST_LINE,
        "the head's lines are {} and {} wide; the words need {NAME} and {LONGEST_LINE}",
        name.w,
        line.w
    );
    // The head and the round toggle both stand inside the sidebar.
    let (button, toggle) = (find("shell.connection"), find("shell.toggle"));
    assert!(toggle.x + toggle.w <= 268.0 && button.x + button.w <= toggle.x);
}
