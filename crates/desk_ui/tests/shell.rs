// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The shell's view cases (docs/test-cases-shell.md CASE-SHELL-60..68): sidebar, chip and menu, shortcuts, fold, toolbar.

use castle_kit::key_chord::Platform;
use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_state::shell::ShellPage;
use desk_ui::{shell, PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, Entity, Modifiers, TestAppContext, VisualTestContext};

fn open<'a>(
    cx: &'a mut TestAppContext,
    world: &str,
    state: Option<&str>,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    test_id::enable();
    cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
    let w = World::load(world).unwrap();
    let env = ShellEnv {
        clients: w.clients(),
        world: WorldInfo {
            name: w.name().to_string(),
            summary: w.summary(),
        },
        target: None,
        state: state.map(String::from),
    };
    let (shell, cx) =
        cx.add_window_view(move |window, cx| Shell::new(env, PageId::Containers, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    cx.run_until_parked();
    cx.run_until_parked();
    (shell, cx)
}

fn ids(cx: &mut VisualTestContext) -> Vec<test_id::Entry> {
    // Forget what an earlier draw put in the table, so an id that is gone is absent.
    let window = cx.windows().last().unwrap().window_id().as_u64();
    test_id::clear_window(window);
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    cx.run_until_parked();
    test_id::snapshot_window(window)
}

fn press(cx: &mut VisualTestContext, id: &str) {
    let e = ids(cx)
        .into_iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is not drawn"));
    cx.simulate_click(
        gpui::point(px(e.x + e.w / 2.0), px(e.y + e.h / 2.0)),
        Modifiers::default(),
    );
    cx.run_until_parked();
}

#[gpui::test]
fn case_shell_60_view_sidebar_groups_rows_and_ids(cx: &mut TestAppContext) {
    let (_s, vcx) = open(cx, "remote", None);
    let table = ids(vcx);
    let has = |id: &str| table.iter().any(|e| e.id == id);
    for page in [
        "containers",
        "volumes",
        "images",
        "networks",
        "pods",
        "services",
        "machines",
        "connections",
        "monitor",
        "commands",
        "about",
        "settings",
    ] {
        assert!(has(&format!("sidebar.{page}")), "sidebar.{page}");
    }
    // One row per SSH host and cluster, with the words of its reachability as text.
    for name in ["prod-1", "staging-2", "eks-staging", "gke-prod"] {
        assert!(has(&format!("shell.conn.{name}")), "shell.conn.{name}");
    }
    let down = table
        .iter()
        .find(|e| e.id == "shell.conn.staging-2")
        .unwrap();
    assert!(!down.text.is_empty());
    // About sits above Settings.
    let y = |id: &str| table.iter().find(|e| e.id == id).unwrap().y;
    assert!(y("sidebar.about") < y("sidebar.settings"));
    // Volumes before Images (the Swift app's order).
    assert!(y("sidebar.volumes") < y("sidebar.images"));
}

#[test]
fn case_shell_61_view_chords_per_platform() {
    for platform in [Platform::Linux, Platform::Mac] {
        let all = shell::all_chords(platform);
        // Ten pages (Connections on 0), Settings, the sidebar fold and Open in New Window.
        assert_eq!(all.len(), 13);
        let mut seen = std::collections::HashSet::new();
        for (chord, _) in &all {
            assert!(
                seen.insert(chord.display(platform)),
                "{} twice",
                chord.display(platform)
            );
            if platform == Platform::Linux {
                assert!(
                    !shell::reserved_on_linux(chord),
                    "{}",
                    chord.display(platform)
                );
            }
        }
    }
    let go = |p: ShellPage, platform| shell::page_chord(p).unwrap().display(platform);
    assert_eq!(go(ShellPage::Containers, Platform::Linux), "Ctrl+1");
    assert_eq!(go(ShellPage::Containers, Platform::Mac), "⌘1");
    assert_eq!(go(ShellPage::Settings, Platform::Linux), "Ctrl+,");
    assert_eq!(
        shell::sidebar_chord(Platform::Mac).display(Platform::Mac),
        "⌃⌘S"
    );
    assert_eq!(
        shell::sidebar_chord(Platform::Linux).display(Platform::Linux),
        "Ctrl+B"
    );
}

#[gpui::test]
fn case_shell_61_view_keys_show_pages(cx: &mut TestAppContext) {
    let (s, vcx) = open(cx, "busy-20", None);
    let platform = Platform::current();
    for (page, want) in [
        (ShellPage::Volumes, PageId::Volumes),
        (ShellPage::Machines, PageId::Machines),
        (ShellPage::Settings, PageId::Settings),
        (ShellPage::Containers, PageId::Containers),
    ] {
        vcx.simulate_keystrokes(shell::page_chord(page).unwrap().binding(platform).as_str());
        vcx.run_until_parked();
        assert_eq!(s.read_with(vcx, |s, _| s.page()), want);
        assert!(ids(vcx)
            .iter()
            .any(|e| e.id == format!("page.{}", want.id())));
    }
    // The fold chord.
    vcx.simulate_keystrokes(shell::sidebar_chord(platform).binding(platform).as_str());
    assert!(!s.read_with(vcx, |s, _| s.state().sidebar_open));
}

#[gpui::test]
fn case_shell_62_view_chip_and_menu_are_drawn(cx: &mut TestAppContext) {
    let (_s, vcx) = open(cx, "remote", None);
    let chip = ids(vcx)
        .into_iter()
        .find(|e| e.id == "toolbar.target")
        .unwrap();
    assert_eq!(chip.text, "default");
    assert!(!ids(vcx).iter().any(|e| e.id == "toolbar.target.menu"));
    press(vcx, "toolbar.target");
    let table = ids(vcx);
    for id in [
        "toolbar.target.menu",
        "toolbar.target.default",
        "toolbar.target.work",
        "toolbar.target.prod-1",
        "toolbar.target.gke-prod",
        "toolbar.target.new-machine",
        "toolbar.target.manage",
    ] {
        assert!(table.iter().any(|e| e.id == id), "{id}");
    }
    // Escape closes it.
    vcx.simulate_keystrokes("escape");
    assert!(!ids(vcx).iter().any(|e| e.id == "toolbar.target.menu"));
}

#[gpui::test]
fn case_shell_63_view_choosing_in_the_menu_rebuilds_the_page(cx: &mut TestAppContext) {
    let (s, vcx) = open(cx, "remote", None);
    press(vcx, "toolbar.target");
    press(vcx, "toolbar.target.prod-1");
    let t = s.read_with(vcx, |s, _| s.target()).unwrap();
    assert_eq!(t.as_str(), "docker/ssh://deploy@prod-1");
    let table = ids(vcx);
    assert_eq!(
        table
            .iter()
            .find(|e| e.id == "toolbar.target")
            .unwrap()
            .text,
        "prod-1"
    );
    assert!(!table.iter().any(|e| e.id == "toolbar.target.menu"));
    assert!(table
        .iter()
        .any(|e| e.id == "shell.toast" && e.text == "Showing prod-1"));
    assert!(table.iter().any(|e| e.id == "page.containers"));
    // A cluster in the sidebar opens Pods on it.
    press(vcx, "shell.conn.kind-dev");
    assert_eq!(s.read_with(vcx, |s, _| s.page()), PageId::Pods);
    assert!(ids(vcx).iter().any(|e| e.id == "page.pods"));
}

#[gpui::test]
fn case_shell_66_view_toggle_folds_the_sidebar(cx: &mut TestAppContext) {
    let (s, vcx) = open(cx, "busy-20", None);
    press(vcx, "shell.toggle");
    assert!(!s.read_with(vcx, |s, _| s.state().sidebar_open));
    let table = ids(vcx);
    assert!(!table.iter().any(|e| e.id == "sidebar.containers"));
    assert!(
        table.iter().any(|e| e.id == "shell.toggle"),
        "the toggle stays in the toolbar"
    );
    press(vcx, "shell.toggle");
    assert!(ids(vcx).iter().any(|e| e.id == "sidebar.containers"));
}

#[gpui::test]
fn case_shell_68_view_toolbar_slots_and_every_state_draws(cx: &mut TestAppContext) {
    for state in shell::STATES {
        let (_s, vcx) = open(cx, "remote", Some(state));
        let table = ids(vcx);
        for id in ["toolbar", "toolbar.title", "toolbar.target"] {
            assert!(table.iter().any(|e| e.id == id), "{state}: {id}");
        }
        let chip = table.iter().find(|e| e.id == "toolbar.target").unwrap();
        match *state {
            "loading" => assert_eq!(chip.text, "Loading…"),
            "targets-failed" => assert_eq!(chip.text, "Machines unavailable"),
            "unreachable" => assert!(chip.text.contains('·'), "{}", chip.text),
            "toast" => assert!(table.iter().any(|e| e.id == "shell.toast")),
            "chip-open" | "picker-open" | "picker-other-app" | "picker-differs-open"
            | "many-machines" => assert!(table.iter().any(|e| e.id == "toolbar.target.menu")),
            "chip-same" | "picker-creating" => assert!(
                table.iter().any(|e| e.id == "toolbar.docker"),
                "{state}: the docker tag"
            ),
            "chip-other-app" => assert!(table
                .iter()
                .any(|e| e.id == "toolbar.docker" && e.text.contains("not Colima"))),
            "chip-waiting" | "long-name" | "badges" => {}
            "sidebar-hidden" => assert!(!table.iter().any(|e| e.id == "sidebar.containers")),
            _ => unreachable!(),
        }
    }
    let (_s, vcx) = open(cx, "empty", None);
    // A world with machines but nothing else still has a chip.
    assert!(ids(vcx).iter().any(|e| e.id == "toolbar.target"));
}

#[gpui::test]
fn case_shell_69_view_a_page_fills_the_toolbar_slots(cx: &mut TestAppContext) {
    // The placeholder page uses `PageEnv::toolbar` as a real page does: a subtitle and a round button.
    let (s, vcx) = open(cx, "busy-20", None);
    let table = ids(vcx);
    let sub = table.iter().find(|e| e.id == "toolbar.subtitle").expect("subtitle");
    assert_eq!(sub.text, "4 rows");
    assert!(table.iter().any(|e| e.id == "toolbar.actions"));
    // The subtitle sits under the title, after the picker's label; the round button is at 356 from the content's left.
    let y = |id: &str| table.iter().find(|e| e.id == id).unwrap().y;
    assert!(y("toolbar.subtitle") > y("toolbar.title"));
    assert!(table.iter().any(|e| e.id == "toolbar.open-window"));
    // Another page builds its own slots: Settings has no row buttons.
    s.update_in(vcx, |s, window, cx| s.show(PageId::Settings, window, cx));
    vcx.run_until_parked();
    let table = ids(vcx);
    assert!(!table.iter().any(|e| e.id == "toolbar.actions" || e.id == "toolbar.open-window"));
}

#[gpui::test]
fn case_shell_70_view_the_docker_chip_opens_its_popover_and_use_switches_the_context(
    cx: &mut TestAppContext,
) {
    let (s, vcx) = open(cx, "two-running", Some("chip-other-app"));
    assert!(ids(vcx).iter().any(|e| e.id == "toolbar.docker"));
    press(vcx, "toolbar.docker");
    let table = ids(vcx);
    let sentence = table.iter().find(|e| e.id == "toolbar.docker.sentence").expect("sentence");
    assert!(sentence.text.contains("don't use Colima"), "{}", sentence.text);
    press(vcx, "toolbar.docker.use");
    let table = ids(vcx);
    assert!(!table.iter().any(|e| e.id == "toolbar.docker.menu"), "the popover closes");
    let docker = s.read_with(vcx, |s, _| s.state().docker.clone());
    assert_eq!(docker, desk_state::shell::DockerTarget::Colima("default".into()));
    assert!(table
        .iter()
        .any(|e| e.id == "shell.toast" && e.text == "docker commands now go to default."));
}

#[gpui::test]
fn case_shell_71_view_a_page_opens_another_through_the_shells_navigator(cx: &mut TestAppContext) {
    let (s, vcx) = open(cx, "busy-20", None);
    // What a page's effect does with `Deps::live(..).with_navigator(env.toolbar.navigator())`.
    let nav = s.read_with(vcx, |s, _| s.navigator());
    nav.open(desk_state::NavigationRequest::page(desk_state::Page::Machines));
    vcx.run_until_parked();
    assert_eq!(s.read_with(vcx, |s, _| s.page()), PageId::Machines);
}
