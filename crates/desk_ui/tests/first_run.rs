// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! First run in a window of the test platform, on the fake worlds (owner round 4, job fr1): the app opens on the engine that runs with no
//! question, and every button of the page changes the page or says something. On beta.7 Use and Skip for Now did nothing. With a window
//! per connection (docs/spec-connections-ia.md) a jump to an engine that is not Colima's asks the app for that engine's window
//! ([`asks`]); the cases then open that window and look at it.

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, Entity, TestAppContext, VisualTestContext};
use std::time::Duration;

struct Opened<'a> {
    shell: Entity<Shell>,
    cx: &'a mut VisualTestContext,
}

fn open<'a>(cx: &'a mut TestAppContext, world: &str, state: Option<&str>) -> Opened<'a> {
    open_on(cx, world, state, None, PageId::FirstRun)
}

/// The window of `target`'s connection on `page`.
fn open_on<'a>(
    cx: &'a mut TestAppContext,
    world: &str,
    state: Option<&str>,
    target: Option<&str>,
    page: PageId,
) -> Opened<'a> {
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| {
        cx.set_global(Theme::new(Appearance::Light));
        desk_ui::init(cx, Appearance::Light).expect("the kit starts");
        cx.set_global(desk_ui::manager::ConnectionOpener(std::rc::Rc::new(
            |ask, _| ASKS.with(|a| a.borrow_mut().push(ask)),
        )));
    });
    let world = World::load(world).unwrap().with_delay(Duration::ZERO);
    let env = ShellEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: target.map(String::from),
        state: state.map(String::from),
    };
    let (shell, cx) = cx.add_window_view(move |window, cx| Shell::new(env, page, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(cx);
    Opened { shell, cx }
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..12 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(15));
    }
    let window_id = cx.update(|window, _| window.window_handle().window_id().as_u64());
    test_id::clear_window(window_id);
    CURRENT.with(|c| c.set(window_id));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

thread_local! {
    static CURRENT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static ASKS: std::cell::RefCell<Vec<desk_ui::manager::Ask>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Whether the window asked the app for the window of `target` on Overview (ia-S58).
fn asked_for(target: &str) -> bool {
    use desk_state::shell::{ConnId, ShellPage};
    ASKS.with(|a| {
        a.borrow().iter().any(|ask| {
            *ask == desk_ui::manager::Ask::Open {
                conn: ConnId::Target(desk_model::TargetId::new(target)),
                page: Some(ShellPage::Overview),
            }
        })
    })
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

fn page(o: &mut Opened) -> PageId {
    o.shell.read_with(o.cx, |s, _| s.page())
}

fn target(o: &mut Opened) -> Option<String> {
    o.shell
        .read_with(o.cx, |s, _| s.target().map(|t| t.as_str().to_string()))
}

/// The owner's computer with kiri running: the app is on kiri's Containers, with no picker and no Use button, and the shell's target
/// is kiri (the connection switcher names it).
#[gpui::test]
fn case_fr1_25_kiri_runs_the_app_opens_on_it_without_a_question(app: &mut TestAppContext) {
    let _o = open(app, "engines-kiri", None);
    assert!(
        asked_for(KIRI),
        "kiri's window is asked for: {:?}",
        ASKS.with(|a| a.borrow().clone())
    );
    let mut o = open_on(app, "engines-kiri", None, Some(KIRI), PageId::Containers);
    assert_eq!(page(&mut o), PageId::Containers, "{:?}", ids());
    assert_eq!(target(&mut o).as_deref(), Some(KIRI));
    assert!(find("first-run.engines").is_none() && find("first-run.steps").is_none());
}

const KIRI: &str = "docker/unix:///Users/name/.kiri/run/docker.sock";
const LINUX_KIRI: &str = "docker/unix:///home/quin/.kiri/run/docker.sock";

/// Nothing runs: the Mac page is Swift's three steps, one green button (Start default), the other engines with names and hints, and
/// no button that cannot do anything.
#[gpui::test]
fn case_fr1_26_nothing_runs_the_page_says_what_to_do(app: &mut TestAppContext) {
    let o = open(app, "engines-stopped", None);
    let _ = &o.shell;
    for id in [
        "first-run.steps",
        "first-run.step-colima",
        "first-run.step-machine",
        "first-run.step-docker",
        "first-run.start",
        "first-run.check-again",
        "first-run.add-remote",
        "first-run.skip",
        "first-run.others",
    ] {
        assert!(find(id).is_some(), "{id} in {:?}", ids());
    }
    assert_eq!(find("first-run.start").unwrap().text, "Start default");
    // Four other engines, each by its own name, none with a Use button.
    let rows: Vec<_> = ids()
        .into_iter()
        .filter(|i| i.starts_with("first-run.row-"))
        .collect();
    assert_eq!(rows.len(), 4, "{rows:?}");
    // Each says its real name, the socket and what to do (the list order: Docker, OrbStack, arcbox, kiri).
    let said = |n: usize| find(&rows[n]).unwrap().text;
    assert!(
        said(1).starts_with("OrbStack · ") && said(1).ends_with("Open OrbStack, then Check Again"),
        "{}",
        said(1)
    );
    assert!(
        said(3).starts_with("kiri · ") && said(3).ends_with("Open kiri, then Check Again"),
        "{}",
        said(3)
    );
    assert!(said(0).contains("System Docker socket"), "{}", said(0));
    assert!(ids()
        .iter()
        .all(|i| !i.starts_with("first-run.use-") || i == "first-run.use-colima"));
    assert!(find("first-run.lead")
        .unwrap()
        .text
        .contains("Colima runs Docker"));
}

/// Start default: the stopped machine starts and the app opens on it.
#[gpui::test]
fn case_fr1_27_button_start_default_opens_the_app_on_the_machine(app: &mut TestAppContext) {
    let mut o = open(app, "engines-stopped", None);
    click(o.cx, "first-run.start");
    assert_eq!(page(&mut o), PageId::Overview, "{:?}", ids());
    assert_eq!(target(&mut o).as_deref(), Some("colima/default"));
}

/// Skip for Now: the page is left (Overview, ia-S58), first run is done.
#[gpui::test]
fn case_fr1_28_button_skip_leaves_the_page(app: &mut TestAppContext) {
    let mut o = open(app, "engines-stopped", None);
    click(o.cx, "first-run.skip");
    assert_eq!(page(&mut o), PageId::Overview, "{:?}", ids());
}

/// Add a Remote Host…: Connections, on its Add sheet.
#[gpui::test]
fn case_fr1_29_button_add_a_remote_host_opens_connections(app: &mut TestAppContext) {
    let mut o = open(app, "engines-stopped", None);
    click(o.cx, "first-run.add-remote");
    assert_eq!(page(&mut o), PageId::Connections, "{:?}", ids());
}

/// Check Again: the page reads again and stays when nothing runs.
#[gpui::test]
fn case_fr1_30_button_check_again_reads_again(app: &mut TestAppContext) {
    let mut o = open(app, "engines-stopped", None);
    click(o.cx, "first-run.check-again");
    assert_eq!(page(&mut o), PageId::FirstRun);
    assert!(find("first-run.steps").is_some(), "{:?}", ids());
}

/// No machine: Create Default Machine makes it and the app opens on it; Customize… opens Machines.
#[gpui::test]
fn case_fr1_31_button_create_default_opens_the_app_on_the_new_machine(app: &mut TestAppContext) {
    let mut o = open(app, "empty", None);
    assert_eq!(
        find("first-run.create-default").unwrap().text,
        "Create Default Machine"
    );
    assert!(find("first-run.create-caption")
        .unwrap()
        .text
        .contains("about 300 MB to download"));
    click(o.cx, "first-run.create-default");
    assert_eq!(page(&mut o), PageId::Overview, "{:?}", ids());
    assert_eq!(target(&mut o).as_deref(), Some("colima/default"));
}

#[gpui::test]
fn case_fr1_32_button_customize_opens_machines(app: &mut TestAppContext) {
    let mut o = open(app, "empty", None);
    click(o.cx, "first-run.customize");
    assert_eq!(page(&mut o), PageId::Machines, "{:?}", ids());
}

/// Colima missing on a Mac with Homebrew: the green button is Install with Homebrew, and it opens the steps; Back returns.
#[gpui::test]
fn case_fr1_33_button_install_with_homebrew_opens_the_steps(app: &mut TestAppContext) {
    let o = open(app, "no-colima-brew", None);
    assert_eq!(
        find("first-run.install").unwrap().text,
        "Install with Homebrew"
    );
    assert!(find("first-run.step-colima").is_some() && find("first-run.done-colima").is_none());
    click(o.cx, "first-run.install");
    assert!(find("install.page").is_some(), "{:?}", ids());
    click(o.cx, "first-run.install-back");
    assert!(find("install.page").is_none());
    assert!(find("first-run.install").is_some());
}

/// Linux: the same rule on the engine list; the Colima machine row has the Start button.
#[gpui::test]
fn case_fr1_34_linux_lists_the_engines_and_starts_the_machine(app: &mut TestAppContext) {
    let mut o = open(app, "engines-stopped-linux", None);
    assert!(find("first-run.engines").is_some(), "{:?}", ids());
    assert!(find("first-run.steps").is_none());
    click(o.cx, "first-run.start");
    assert_eq!(page(&mut o), PageId::Overview, "{:?}", ids());
}

/// Linux with kiri running: straight to Containers on kiri.
#[gpui::test]
fn case_fr1_35_linux_kiri_runs_the_app_opens_on_it(app: &mut TestAppContext) {
    let _o = open(app, "engines-kiri-linux", None);
    assert!(asked_for(LINUX_KIRI));
    let mut o = open_on(
        app,
        "engines-kiri-linux",
        None,
        Some(LINUX_KIRI),
        PageId::Containers,
    );
    assert_eq!(page(&mut o), PageId::Containers, "{:?}", ids());
    assert_eq!(target(&mut o).as_deref(), Some(LINUX_KIRI));
}

/// A message on the page shows (the toast), at the foot over the content.
#[gpui::test]
fn case_fr1_36_a_message_shows_on_the_page(app: &mut TestAppContext) {
    let _o = open(app, "engines-stopped", Some("toast"));
    let toast = find("page.toast").unwrap_or_else(|| panic!("{:?}", ids()));
    assert!(
        toast.text.contains("Couldn't start default"),
        "{}",
        toast.text
    );
    assert!(toast.y > 400.0 && toast.y + toast.h < 800.0, "{toast:?}");
}

/// Use Colima: the click says something, whether the switch worked or not (here the world has no Colima context, so it says why).
#[gpui::test]
fn case_fr1_37_button_use_colima_says_what_happened(app: &mut TestAppContext) {
    let o = open(app, "engines-stopped", Some("docker-not-colima"));
    assert!(find("first-run.use-colima").is_some(), "{:?}", ids());
    click(o.cx, "first-run.use-colima");
    let toast = find("page.toast").unwrap_or_else(|| panic!("{:?}", ids()));
    assert!(
        toast
            .text
            .starts_with("Could not switch the Docker context"),
        "{}",
        toast.text
    );
}

/// The app is opening on a Colima machine that runs: the three steps are done and Get Started waits (it is not a question).
#[gpui::test]
fn case_fr1_38_all_ready_shows_the_steps_done_and_get_started_waiting(app: &mut TestAppContext) {
    let _o = open(app, "busy-20", Some("all-ready"));
    for id in [
        "first-run.done-colima",
        "first-run.done-machine",
        "first-run.done-docker",
        "first-run.get-started",
        "first-run.opening",
    ] {
        assert!(find(id).is_some(), "{id} in {:?}", ids());
    }
    assert_eq!(
        find("first-run.opening").unwrap().text,
        "Opening Colima · default…"
    );
}

// ---- fr2: the defects the explore test of fr1 found --------------------------------------------------------------------------------

/// The ids two elements drew in the last frame (the table keeps the later one, so a press would reach only that one).
fn duplicate_ids() -> Vec<String> {
    test_id::duplicate_ids(CURRENT.with(|c| c.get()))
}

/// Linux, nothing runs, two stopped Colima machines (`default` and `work`): each row has its own Start id; the plain `first-run.start`
/// is the page's one main action and starts `default`, not the other machine (F2: both rows were `first-run.start` and a press
/// started `work`).
#[gpui::test]
fn case_set_62_every_row_start_has_its_own_id_and_the_main_one_starts_default(
    app: &mut TestAppContext,
) {
    let mut o = open(app, "all-stopped-linux", None);
    assert!(find("first-run.engines").is_some(), "{:?}", ids());
    let starts: Vec<String> = ids()
        .into_iter()
        .filter(|i| i.starts_with("first-run.start"))
        .collect();
    assert_eq!(
        starts,
        [
            "first-run.start-default",
            "first-run.start",
            "first-run.start-work"
        ],
        "{starts:?}"
    );
    assert!(duplicate_ids().is_empty(), "{:?}", duplicate_ids());
    click(o.cx, "first-run.start");
    assert_eq!(target(&mut o).as_deref(), Some("colima/default"));
}

#[gpui::test]
fn case_set_62_the_start_of_another_row_starts_that_machine(app: &mut TestAppContext) {
    let mut o = open(app, "all-stopped-linux", None);
    click(o.cx, "first-run.start-work");
    assert_eq!(target(&mut o).as_deref(), Some("colima/work"));
}

/// Every page of the first run, in every state it has, draws no id twice.
#[gpui::test]
fn case_set_62_no_screen_has_two_elements_with_one_id(app: &mut TestAppContext) {
    for world in [
        "all-stopped-linux",
        "engines-stopped",
        "empty",
        "no-colima-brew",
    ] {
        let _o = open(app, world, None);
        assert!(duplicate_ids().is_empty(), "{world}: {:?}", duplicate_ids());
    }
    // The install states draw the steps over a world without Colima (`install.rs` has their own cases).
    for state in desk_ui::first_run::STATES
        .iter()
        .filter(|s| !s.starts_with("install-"))
    {
        let _o = open(app, "engines-stopped", Some(state));
        assert!(
            duplicate_ids().is_empty(),
            "state {state}: {:?}",
            duplicate_ids()
        );
    }
}

/// Nothing runs and Skip for Now: the window opens on Colima's `default` (stopped, with its own Start), not on a Docker engine nobody
/// chose (F1).
#[gpui::test]
fn case_set_57_skip_with_nothing_running_lands_on_the_stopped_machine(app: &mut TestAppContext) {
    let mut o = open(app, "engines-stopped", None);
    click(o.cx, "first-run.skip");
    assert_eq!(page(&mut o), PageId::Overview, "{:?}", ids());
    assert_eq!(target(&mut o).as_deref(), Some("colima/default"));
    // (The fake world answers for a stopped machine, so the stopped screen itself is checked on the live backend, in the flow
    // `first-run-skip` over the fake tools, and by `case_set_57_the_stopped_machine_page_starts_the_machine` in desk_state.)
    assert!(duplicate_ids().is_empty(), "{:?}", duplicate_ids());
}

/// A stopped engine that is not a Colima machine is named and told what to do; no word "machine" for it, and no Start of ours.
#[test]
fn case_set_57_a_stopped_docker_engine_names_itself_on_the_containers_page() {
    use desk_ui::screens::{is_colima_machine, not_running, Go};
    let arcbox = "docker/unix:///Users/me/.arcbox/run/docker.sock";
    let sc = not_running("containers.engine-off", arcbox);
    assert_eq!(sc.title, "arcbox is not running");
    assert_eq!(sc.line, "Open arcbox, then Try Again");
    assert!(matches!(sc.primary, Some((ref label, Go::Reload)) if label == "Try Again"));
    for target in [
        arcbox,
        "docker/unix:///var/run/docker.sock",
        "docker/unix:///Users/me/.orbstack/run/docker.sock",
        "docker/ssh://deploy@prod-1",
    ] {
        let sc = not_running("x", target);
        assert!(
            !sc.title.to_lowercase().contains("machine")
                && !sc.line.to_lowercase().contains("machine"),
            "{target}: {} / {}",
            sc.title,
            sc.line
        );
        assert!(!is_colima_machine(target));
    }
    assert!(is_colima_machine("colima/work"));
}

/// Start default on the first run: the window opens on the machine and its toolbar says it runs. The shell had read its targets
/// while the machine was stopped, so the engine label kept "default · Stopped" (a note that also took the room of "This Mac ·" in the
/// subtitle of Containers, fr2 F4).
#[gpui::test]
fn case_fr2_08_after_start_default_the_toolbar_says_the_machine_runs(app: &mut TestAppContext) {
    let mut o = open(app, "engines-stopped", None);
    click(o.cx, "first-run.start");
    assert_eq!(page(&mut o), PageId::Overview, "{:?}", ids());
    let engine = find("toolbar.engine").unwrap_or_else(|| panic!("{:?}", ids()));
    assert_eq!(engine.text, "default", "{engine:?}");
    assert!(find("shell.connection-line")
        .unwrap()
        .text
        .starts_with("› default"));
}

/// The owner's q14m computer rebuilt (system socket, arcbox, kiri running, orbstack, Colima's default stopped): the app opens on kiri's
/// Containers with no question, no picker and no Start to press.
#[gpui::test]
fn case_set_65_the_owners_four_sockets_open_on_the_running_kiri(app: &mut TestAppContext) {
    let _o = open(app, "engines-kiri", None);
    assert!(asked_for(KIRI));
    let mut o = open_on(app, "engines-kiri", None, Some(KIRI), PageId::Containers);
    assert_eq!(page(&mut o), PageId::Containers, "{:?}", ids());
    assert_eq!(target(&mut o).as_deref(), Some(KIRI));
    for gone in ["first-run.engines", "first-run.steps", "first-run.start"] {
        assert!(find(gone).is_none(), "{gone} in {:?}", ids());
    }
    assert!(duplicate_ids().is_empty(), "{:?}", duplicate_ids());
}

/// The Mac's no-colima world with one more engine on the computer, the arcbox Docker context, which does not answer.
fn no_colima_with_arcbox_down() -> World {
    let text = include_str!("../../../fixtures/worlds/no-colima.json").replace(
        "\"remote\": []",
        r#""remote": [{"connection": {"name": "arcbox", "kind": {"kind": "docker", "endpoint": {"transport": "unix", "path": "/Users/name/.arcbox/run/docker.sock"}}, "group": null, "tags": [], "favourite": false}, "reachability": {"state": "unreachable", "error": {"code": "docker-unreachable", "message": "Cannot reach Docker", "recovery": null}, "since": "2026-12-01T09:00:00Z"}, "last_seen": null, "engine_info": null, "kube_version": null, "namespaces": []}]"#,
    );
    World::from_json(&text).expect("the world reads")
}

fn open_world<'a>(cx: &'a mut TestAppContext, world: World) -> Opened<'a> {
    open_world_on(cx, world, None, PageId::FirstRun)
}

fn open_world_on<'a>(
    cx: &'a mut TestAppContext,
    world: World,
    target: Option<&str>,
    page: PageId,
) -> Opened<'a> {
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| {
        cx.set_global(Theme::new(Appearance::Light));
        desk_ui::init(cx, Appearance::Light).expect("the kit starts");
    });
    let world = world.with_delay(Duration::ZERO);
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

/// settings-S57: no Colima and one engine that does not run (arcbox). Skip for Now lands on that engine, whose page says
/// "arcbox is not running. Open arcbox, then Try Again.", never on "Colima is not installed"; the switcher names no Docker.
#[gpui::test]
fn case_set_57_skip_with_no_colima_lands_on_the_engine_that_does_not_run(app: &mut TestAppContext) {
    // Colima's window stays Colima's: Skip lands on its Overview, which says Colima is not installed (ia-S06, ia-S17); arcbox is a
    // connection of its own, and its window says it is not running.
    let arcbox = "docker/unix:///Users/name/.arcbox/run/docker.sock";
    let mut o = open_world(app, no_colima_with_arcbox_down());
    click(o.cx, "first-run.skip");
    assert_eq!(page(&mut o), PageId::Overview, "{:?}", ids());
    assert_eq!(target(&mut o), None);
    assert!(
        find("overview.empty").is_some_and(|e| e.text.contains("Colima is not installed")),
        "{:?}",
        ids()
    );
    let mut o = open_world_on(
        app,
        no_colima_with_arcbox_down(),
        Some(arcbox),
        PageId::Containers,
    );
    assert_eq!(page(&mut o), PageId::Containers, "{:?}", ids());
    assert_eq!(target(&mut o).as_deref(), Some(arcbox));
    let off = find("containers.engine-off").unwrap_or_else(|| panic!("{:?}", ids()));
    assert_eq!(off.text, "arcbox is not running");
    assert!(
        find("containers.screen.primary").is_some(),
        "Try Again: {:?}",
        ids()
    );
    let line = find("shell.connection-line").unwrap().text;
    assert!(
        !line.contains("Docker") && !line.contains("Colima"),
        "{line}"
    );
    assert!(duplicate_ids().is_empty(), "{:?}", duplicate_ids());
}

/// settings-S57, the other half: no Colima and no engine at all; Skip for Now keeps Colima's "Colima is not installed" page.
#[gpui::test]
fn case_set_57_skip_with_no_colima_and_no_engine_keeps_the_not_installed_page(
    app: &mut TestAppContext,
) {
    let mut o = open(app, "no-colima", None);
    click(o.cx, "first-run.skip");
    assert_eq!(page(&mut o), PageId::Overview, "{:?}", ids());
    assert_eq!(target(&mut o), None);
    assert!(find("containers.engine-off").is_none(), "{:?}", ids());
    let missing = find("overview.empty").unwrap_or_else(|| panic!("{:?}", ids()));
    assert!(
        missing.text.contains("Colima is not installed"),
        "{}",
        missing.text
    );
    assert!(duplicate_ids().is_empty(), "{:?}", duplicate_ids());
}

/// settings-S65: with kiri running the sidebar switcher reads "This Mac" (or "This computer") and, under it, "kiri": the engine by its
/// own name, not "Docker · not Colima".
#[gpui::test]
fn case_set_65_the_switcher_button_names_kiri(app: &mut TestAppContext) {
    // kiri's own window: its head names kiri, with its Docker (ia-S02, ia-S09).
    for (world, kiri) in [("engines-kiri", KIRI), ("engines-kiri-linux", LINUX_KIRI)] {
        let o = open_on(app, world, None, Some(kiri), PageId::Containers);
        let _ = &o.shell;
        let name = find("shell.connection-name").unwrap_or_else(|| panic!("{world}: {:?}", ids()));
        assert_eq!(name.text, "kiri", "{world}");
        let line = find("shell.connection-line").unwrap();
        assert!(!line.text.contains("Colima"), "{world}: {}", line.text);
    }
}
