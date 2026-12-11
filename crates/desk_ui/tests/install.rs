// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The install page in a window of the test platform, on the fake `no-colima-*` worlds (`docs/test-cases-install-colima.md`): where it
//! shows (Machines, an SSH host's notice, the first run), what it says, and that the cluster notice does not offer an install. Nothing
//! is ever installed: the fake world's steps only pretend.

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, Entity, TestAppContext, VisualTestContext};

struct Opened<'a> {
    #[allow(dead_code)]
    shell: Entity<Shell>,
    cx: &'a mut VisualTestContext,
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    page: PageId,
    world: &str,
    target: Option<&str>,
) -> Opened<'a> {
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| {
        cx.set_global(Theme::new(Appearance::Light));
        desk_ui::init(cx, Appearance::Light).expect("the kit starts");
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
    Opened { shell, cx }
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
}

fn find(id: &str) -> Option<test_id::Entry> {
    test_id::snapshot_window(CURRENT.with(|c| c.get()))
        .into_iter()
        .rev()
        .find(|e| e.id == id)
}

fn ids() -> Vec<String> {
    test_id::snapshot_window(CURRENT.with(|c| c.get()))
        .into_iter()
        .map(|e| e.id)
        .collect()
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let row = find(id).unwrap_or_else(|| panic!("the element {id} ({:?})", ids()));
    cx.simulate_click(
        gpui::point(px(row.x + row.w / 2.0), px(row.y + row.h / 2.0)),
        gpui::Modifiers::none(),
    );
    settle(cx);
}

/// install-S11: Machines on a computer without Colima is the install page (what was found, the steps, Install Colima).
#[gpui::test]
fn install_s11_machines_without_colima_shows_the_install_page(app: &mut TestAppContext) {
    let _o = open(app, PageId::Machines, "no-colima-apt-linux", None);
    assert!(find("machines-not-installed").is_some(), "{:?}", ids());
    assert!(find("install.page").is_some(), "{:?}", ids());
    assert_eq!(
        find("install.title").unwrap().text,
        "Colima is not installed"
    );
    // Every step is on the page with its command, and the buttons are the design's.
    assert!(find("install.step-1").is_some());
    assert!(find("install.step-1-command").is_some());
    assert_eq!(find("install.primary").unwrap().text, "Install Colima");
    assert!(find("install.copy-commands").is_some());
    assert!(find("install.check-again").is_some());
    // Nothing was run: no output area, no Retry, no Create a Machine.
    assert!(find("install.output").is_none());
    assert!(find("install.retry").is_none());
    assert!(find("install.create-machine").is_none());
}

/// install-S11: an SSH host without Colima names the host on the title and the button; a password for sudo means a terminal.
#[gpui::test]
fn install_s11_machines_on_a_host_without_colima_shows_the_install_page_for_that_host(
    app: &mut TestAppContext,
) {
    let _o = open(
        app,
        PageId::Machines,
        "no-colima-remote-sudo-linux",
        Some("docker/ssh://deploy@nas"),
    );
    assert!(find("machines.notice.no-colima").is_some(), "{:?}", ids());
    assert!(find("install.page").is_some(), "{:?}", ids());
    assert!(
        find("install.title").unwrap().text.contains("nas"),
        "{}",
        find("install.title").unwrap().text
    );
    assert_eq!(
        find("install.primary").unwrap().text,
        "Install in a Terminal…"
    );
}

/// install-S12: the first run without Colima has Install… on the Colima row; it opens the steps, and Back returns to the engines.
#[gpui::test]
fn install_s12_first_run_without_colima_has_an_install_button_that_opens_the_steps(
    app: &mut TestAppContext,
) {
    let Opened { cx, .. } = open(app, PageId::FirstRun, "no-colima-apt-linux", None);
    assert!(find("first-run.install").is_some(), "{:?}", ids());
    click(cx, "first-run.install");
    assert!(find("install.page").is_some(), "{:?}", ids());
    assert!(find("install.step-1").is_some());
    click(cx, "first-run.install-back");
    assert!(find("install.page").is_none());
    assert!(find("first-run.install").is_some());
}

/// install-S19: Machines on a cluster says it is a cluster and offers no install (a cluster has no Colima to install).
#[gpui::test]
fn install_s19_machines_on_a_cluster_says_it_is_a_cluster(app: &mut TestAppContext) {
    let _o = open(app, PageId::Machines, "remote", Some("kube/kind-dev"));
    let notice = find("machines.notice.no-colima").unwrap_or_else(|| panic!("{:?}", ids()));
    assert_eq!(notice.text, "kind-dev is a cluster");
    assert!(find("install.page").is_none());
    assert!(find("install.primary").is_none());
}

/// install-S22: the page's named states are the ones the Machines page and the first run list (`castle_render --state`).
#[test]
fn install_s22_the_install_states_are_named_by_the_machines_page() {
    for state in desk_ui::install::STATES {
        assert!(
            desk_ui::machines::STATES.contains(state),
            "machines lacks {state}"
        );
        assert!(
            desk_ui::first_run::STATES.contains(state),
            "first run lacks {state}"
        );
    }
}
