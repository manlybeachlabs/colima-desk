// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The window locked to one connection (docs/spec-connections-ia.md; it replaced the switcher of shell-S75 to S82): the head at the top
//! of the sidebar, the rows that fit, the machine picker that never changes the connection, the notice of a host that does not answer and
//! every row that opens. Each test opens the shell in a window of the test platform with the app's own keyboard setup and reads the ids
//! table.

use castle_kit::key_chord::Platform;
use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_model::TargetId;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, Entity, TestAppContext, VisualTestContext};
use std::cell::RefCell;
use std::rc::Rc;

fn open<'a>(
    cx: &'a mut TestAppContext,
    page: PageId,
    world: &str,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    open_on(cx, page, world, None)
}

/// The window of the connection of `target` (none: Colima on this computer). What it asks of the app is kept in [`ASKS`].
fn open_on<'a>(
    cx: &'a mut TestAppContext,
    page: PageId,
    world: &str,
    target: Option<&str>,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| {
        cx.set_global(Theme::new(Appearance::Light));
        desk_ui::init(cx, Appearance::Light).expect("the kit starts");
        cx.set_global(desk_ui::manager::ConnectionOpener(Rc::new(|ask, _| {
            ASKS.with(|a| a.borrow_mut().push(ask))
        })));
    });
    let world = World::load(world).unwrap();
    let env = ShellEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: target.map(String::from),
        state: None,
    };
    let (shell, cx) = cx.add_window_view(move |window, cx| Shell::new(env, page, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(cx);
    (shell, cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..10 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let window_id = cx.update(|window, _| window.window_handle().window_id().as_u64());
    test_id::clear_window(window_id);
    CURRENT.with(|c| c.set(window_id));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

thread_local! {
    static CURRENT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static ASKS: RefCell<Vec<desk_ui::manager::Ask>> = const { RefCell::new(Vec::new()) };
}

fn asks() -> Vec<desk_ui::manager::Ask> {
    ASKS.with(|a| a.borrow().clone())
}

fn table() -> Vec<test_id::Entry> {
    test_id::snapshot_window(CURRENT.with(|c| c.get()))
}

fn find(id: &str) -> Option<test_id::Entry> {
    table().into_iter().rev().find(|e| e.id == id)
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let e = find(id).unwrap_or_else(|| panic!("{id} is drawn"));
    cx.simulate_click(
        gpui::point(px(e.x + e.w / 2.0), px(e.y + e.h / 2.0)),
        gpui::Modifiers::none(),
    );
    settle(cx);
}

fn mac() -> bool {
    Platform::current().is_mac()
}

fn page_of(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> PageId {
    shell.read_with(cx, |s, _| s.page())
}

fn target_of(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<TargetId> {
    shell.read_with(cx, |s, _| s.target())
}

fn prod() -> TargetId {
    TargetId::new("docker/ssh://deploy@prod-1")
}

fn words(id: &str) -> String {
    find(id).unwrap_or_else(|| panic!("{id} is drawn")).text
}

/// CASE-IA-23 (ia-S09, ia-S12, ia-S14, ia-S18): the head names the window's connection and is no button; the sidebar has only the rows
/// that fit; picking the machine `work` changes the target, never the head or the title.
#[gpui::test]
fn case_ia_23_view_the_head_names_the_connection_and_rows_fit(app: &mut TestAppContext) {
    let (shell, cx) = open(app, PageId::Containers, "remote");
    let computer = if mac() {
        "Colima on this Mac"
    } else {
        "Colima on this computer"
    };
    assert_eq!(words("shell.connection-name"), computer);
    assert!(find("shell.switcher").is_none(), "no switcher button");
    assert!(find("shell.switcher-menu").is_none());
    for id in [
        "sidebar.containers",
        "sidebar.machines",
        "sidebar.monitor",
        "sidebar.commands",
    ] {
        assert!(find(id).is_some(), "{id}");
    }
    assert!(find("sidebar.pods").is_none(), "default runs no Kubernetes");
    assert!(find("sidebar.connections").is_none());
    let title = shell.read_with(cx, |s, _| s.window_title().to_string());
    assert_eq!(title, format!("{computer} — Containers"));
    // The machine picker: work, then the head and the title are the same.
    click(cx, "toolbar.engine");
    assert!(find("toolbar.engine.menu").is_some());
    assert!(
        find("toolbar.engine.prod-1").is_none(),
        "no host in the picker"
    );
    click(cx, "toolbar.engine.work");
    assert_eq!(target_of(&shell, cx), Some(TargetId::colima("work")));
    assert_eq!(words("shell.connection-name"), computer);
    assert_eq!(
        shell.read_with(cx, |s, _| s.window_title().to_string()),
        title
    );
    assert!(words("toolbar.engine").starts_with("work"));
    // A host's window: its name, the Docker rows and Activity Monitor; no picker, no Machines.
    let (_host, cx) = open_on(app, PageId::Containers, "remote", Some(prod().as_str()));
    assert!(words("shell.connection").starts_with("prod-1"));
    assert!(find("toolbar.engine").is_none());
    for (id, drawn) in [
        ("sidebar.containers", true),
        ("sidebar.monitor", true),
        ("sidebar.machines", false),
        ("sidebar.commands", false),
        ("sidebar.pods", false),
    ] {
        assert_eq!(find(id).is_some(), drawn, "{id}");
    }
    let _ = cx;
}

/// CASE-SHELL-116 (shell-S71, ia-S10): a host that does not answer opens every page with its notice (three buttons), and the page and
/// the connection stay; Switch Host… asks the app for the Connection Manager.
#[gpui::test]
fn case_shell_116_view_an_unreachable_host_gives_the_page_its_notice(app: &mut TestAppContext) {
    let staging = TargetId::new("docker/ssh://staging-2");
    let (shell, cx) = open_on(app, PageId::Containers, "remote", Some(staging.as_str()));
    assert_eq!(page_of(&shell, cx), PageId::Containers);
    assert!(words("shell.connection").starts_with("staging-2"));
    let title = find("containers.notice.unreachable").unwrap_or_else(|| {
        panic!(
            "the notice: {:?} {:?}",
            target_of(&shell, cx),
            table().iter().map(|e| e.id.clone()).collect::<Vec<_>>()
        )
    });
    assert_eq!(title.text, "staging-2 is unreachable");
    for id in [
        "containers.notice.unreachable.test-again",
        "containers.notice.unreachable.switch",
        "containers.notice.unreachable.edit",
    ] {
        assert!(find(id).is_some(), "{id}");
    }
    click(cx, "sidebar.images");
    assert!(find("images.notice.unreachable").is_some(), "Images too");
    click(cx, "images.notice.unreachable.switch");
    assert_eq!(asks().last(), Some(&desk_ui::manager::Ask::Manager));
    assert_eq!(target_of(&shell, cx), Some(staging), "the window stays");
    // The chords of the manager ask the same.
    ASKS.with(|a| a.borrow_mut().clear());
    press(cx, if mac() { "cmd-shift-k" } else { "ctrl-shift-k" });
    assert_eq!(asks(), [desk_ui::manager::Ask::Manager]);
}

/// CASE-SHELL-117 (shell-S82, ia-S18): every row the sidebar draws opens its page, on a host and on a cluster: never a refusal.
#[gpui::test]
fn case_shell_117_view_every_row_opens_its_page_on_a_host_and_a_cluster(app: &mut TestAppContext) {
    for target in [prod().as_str().to_string(), "kube/gke-prod".to_string()] {
        let (shell, cx) = open_on(app, PageId::Containers, "remote", Some(&target));
        let mut opened = 0;
        for page in desk_state::shell::ShellPage::NUMBERED {
            let id = format!("sidebar.{}", page.id());
            if find(&id).is_none() {
                continue;
            }
            click(cx, &id);
            opened += 1;
            assert_eq!(
                shell.read_with(cx, |s, _| s.page().id()),
                page.id(),
                "{target}: {} opens",
                page.id()
            );
            assert!(
                find("shell.toast").is_none_or(|t| !t.text.contains("not available")),
                "no refusal"
            );
        }
        assert!(opened >= 2, "{target}: {opened} rows");
    }
}
