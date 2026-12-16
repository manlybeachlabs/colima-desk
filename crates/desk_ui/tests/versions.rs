// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! E6 of the explore test of beta.3: Settings and About say the version the app is (`0.3.0-beta.3` in that package), not the package's
//! "0.3.0 (1)". The packaging script builds with `COLIMA_DESK_VERSION=<version>`; run this file with it set to see the match
//! (`COLIMA_DESK_VERSION=0.3.0-beta.3 cargo test -p desk_ui --test versions`).

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, TestAppContext};

fn text_of(cx: &mut TestAppContext, page: PageId, id: &str) -> String {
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
    let (_shell, cx) = cx.add_window_view(move |window, cx| Shell::new(env, page, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    let window_id = cx.update(|window, _| window.window_handle().window_id().as_u64());
    // The pages read their state first ("settings.loading"): draw until the row is there.
    let mut table = Vec::new();
    for _ in 0..100 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
        table = test_id::snapshot_window(window_id);
        if table.iter().any(|e| e.id == id) {
            break;
        }
    }
    table
        .iter()
        .rev()
        .find(|e| e.id == id)
        .unwrap_or_else(|| {
            let ids: Vec<_> = table.iter().map(|e| e.id.as_str()).collect();
            panic!("no {id} in {ids:?}")
        })
        .text
        .clone()
}

#[gpui::test]
fn case_about_13_the_app_version_is_the_packaged_one(cx: &mut TestAppContext) {
    let version = desk_ui::about::app_version();
    match std::env::var("COLIMA_DESK_VERSION") {
        Ok(v) if !v.trim().is_empty() => assert_eq!(version, v.trim()),
        _ => assert_eq!(version, env!("CARGO_PKG_VERSION")),
    }
    let line = text_of(cx, PageId::About, "about.version-line");
    // The packaged app names its build (the commit) after the version (R07 old-3); a plain cargo build has none.
    let shown = match desk_ui::about::app_build() {
        Some(b) => format!("Version {version} (build {b}) · "),
        None => format!("Version {version} · "),
    };
    assert!(line.starts_with(&shown), "About says: {line}");
    assert!(!line.contains("(1)"), "no made-up build number: {line}");
}

#[gpui::test]
fn case_set_59_the_updates_row_says_the_app_version(cx: &mut TestAppContext) {
    let version = desk_ui::about::app_version();
    let row = text_of(cx, PageId::Settings, "settings.updates-version");
    assert!(
        row.contains(&format!("Colima Desk {version}")) && !row.contains("(1)"),
        "Settings says: {row}"
    );
}
