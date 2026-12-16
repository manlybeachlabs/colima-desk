// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The skeleton's cases (docs/test-cases-skeleton.md): the page registry, the shell with its sidebar, and the effect runner.

use castle_kit::test_id;
use castle_kit::Theme;
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::{runtime::EffectRunner, Group, PageId, Shell, ShellEnv, WorldInfo};
use gpui::{
    px, size, AppContext as _, Context, Entity, Modifiers, MouseButton, Render, TestAppContext,
    VisualTestContext, Window,
};

fn shell_env(world: &World, target: Option<&str>) -> ShellEnv {
    ShellEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: target.map(String::from),
        state: None,
    }
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    page: PageId,
    target: Option<&str>,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    test_id::enable();
    // A page with a live stream (Containers) is answered from threads of the fake world.
    cx.executor().allow_parking();
    cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
    let world = World::load("busy-20").unwrap();
    let env = shell_env(&world, target);
    let (shell, cx) = cx.add_window_view(move |window, cx| Shell::new(env, page, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    cx.run_until_parked();
    cx.run_until_parked();
    (shell, cx)
}

fn ids(cx: &mut VisualTestContext) -> Vec<test_id::Entry> {
    // The table of the window of this context: a draw has filled it.
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    cx.run_until_parked();
    test_id::snapshot()
}

#[test]
fn case_skel_01_every_page_has_one_id_a_title_and_an_entry() {
    let mut seen = std::collections::HashSet::new();
    for page in PageId::ALL {
        assert!(seen.insert(page.id()), "{} twice", page.id());
        assert_eq!(PageId::from_id(page.id()), Some(page));
        assert!(!page.title().is_empty());
        assert_eq!(desk_ui::entry(page).id, page);
    }
    // 14 pages, and the six kinds of a cluster of R07 (Workloads, Ingresses, ConfigMaps, Secrets, Nodes, Events).
    assert_eq!(seen.len(), 20);
    // Eleven pages (seventeen with R07's) sit in the sidebar groups; the first run is reached by `--page first_run` only, Connections by the switcher and Ctrl+0
    // (design O1; until the switcher lands it has one temporary row at the foot, outside the groups).
    let in_sidebar: usize = Group::ALL
        .iter()
        .map(|g| PageId::in_group(*g).count())
        .sum();
    assert_eq!(in_sidebar, 17);
    assert_eq!(PageId::FirstRun.group(), None);
    // Overview is the untitled first row (ia-S45), outside the groups.
    assert_eq!(PageId::Overview.group(), None);
    assert_eq!(PageId::Connections.group(), None);
}

#[gpui::test]
fn case_skel_02_every_page_draws_the_ids_it_declares(cx: &mut TestAppContext) {
    for page in PageId::ALL {
        let (_shell, vcx) = open(cx, page, None);
        let table = ids(vcx);
        for id in desk_ui::entry(page).driver_ids {
            assert!(
                table.iter().any(|e| e.id == *id),
                "page {}: the id {id} is declared but not drawn",
                page.id()
            );
        }
        let root = table
            .iter()
            .find(|e| e.id == format!("page.{}", page.id()))
            .expect("the page root id");
        assert_eq!(root.text, page.title());
    }
}

#[gpui::test]
fn case_skel_03_pressing_each_sidebar_item_shows_its_page(cx: &mut TestAppContext) {
    let (shell, vcx) = open(cx, PageId::Containers, None);
    for group in Group::ALL {
        for page in PageId::in_group(group) {
            let table = ids(vcx);
            // Only the rows that fit the connection are drawn (ia-S18): Pods and Services need a machine with Kubernetes.
            let fits = shell.read_with(vcx, |s, _| {
                desk_state::shell::ShellPage::from_id(page.id())
                    .is_some_and(|p| s.root().shell.page_fits(p))
            });
            if !fits {
                assert!(
                    !table
                        .iter()
                        .any(|e| e.id == format!("sidebar.{}", page.id())),
                    "sidebar.{} does not fit and is not drawn",
                    page.id()
                );
                continue;
            }
            let item = table
                .iter()
                .find(|e| e.id == format!("sidebar.{}", page.id()))
                .unwrap_or_else(|| panic!("sidebar.{} is not drawn", page.id()));
            let (x, y) = (item.x + item.w / 2.0, item.y + item.h / 2.0);
            vcx.simulate_click(gpui::point(px(x), px(y)), Modifiers::default());
            vcx.run_until_parked();
            let table = ids(vcx);
            assert!(
                table.iter().any(|e| e.id == format!("page.{}", page.id())),
                "after sidebar.{} the page.{} is not drawn",
                page.id(),
                page.id()
            );
            assert_eq!(shell.read_with(vcx, |s, _| s.page()), page);
        }
    }
    let _ = MouseButton::Left;
}

#[gpui::test]
fn case_skel_04_the_target_flag_chooses_the_target_once_loaded(cx: &mut TestAppContext) {
    let world = World::load("remote").unwrap();
    let targets = futures_lite::future::block_on(world.clients().connections.list()).unwrap();
    let wanted = targets
        .iter()
        .filter(|t| t.reachability.is_reachable())
        .nth(1)
        .expect("the remote world has two reachable targets");
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
    let env = shell_env(&world, Some(wanted.connection.id().as_str()));
    let (_shell, vcx) = cx.add_window_view(move |w, cx| Shell::new(env, PageId::Containers, w, cx));
    // A machine of this computer shows in the engine picker; a host or cluster is the connection the switcher names.
    let on_computer = desk_state::shell::ConnKind::of(&wanted.connection.kind)
        == desk_state::shell::ConnKind::Computer;
    let id = if on_computer {
        "toolbar.engine"
    } else {
        "shell.connection"
    };
    let chip = ids(vcx)
        .into_iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is drawn"));
    assert!(
        chip.text.starts_with(&wanted.connection.name),
        "{id} says {:?}, wanted {}",
        chip.text,
        wanted.connection.name
    );
}

struct Probe {
    got: Vec<u32>,
    runner: EffectRunner<u32>,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        gpui::div()
    }
}

#[gpui::test]
fn case_skel_05_an_effect_runs_against_the_clients_and_its_action_comes_back(
    cx: &mut TestAppContext,
) {
    let world = World::load("busy-20").unwrap();
    let probe = cx.new(|_| Probe {
        got: vec![],
        runner: EffectRunner::new(world.clients()),
    });
    probe.update(cx, |p, cx| {
        let effects = vec![desk_state::Effect::run_one(
            "count targets",
            |c| async move { c.connections.list().await.unwrap().len() as u32 },
        )];
        // The runner is a field of the view; take it out for the call (a page's own view does the same through a method).
        let mut runner = std::mem::replace(&mut p.runner, EffectRunner::new(world.clients()));
        runner.run(effects, cx, |p: &mut Probe, n, _| p.got.push(n));
        p.runner = runner;
    });
    // The counter is process-wide and other tests run at the same time, so only "was counted" is asserted.
    assert!(desk_ui::runtime::pending() >= 1);
    cx.run_until_parked();
    probe.read_with(cx, |p, _| assert_eq!(p.got.len(), 1));
    probe.read_with(cx, |p, _| assert!(p.got[0] >= 2));
}

#[test]
fn case_skel_06_the_size_flag_refuses_a_window_under_the_minimum() {
    assert_eq!(desk_ui::parse_size("1280x800"), Ok((1280, 800)));
    assert_eq!(desk_ui::parse_size("900x600"), Ok((900, 600)));
    assert!(desk_ui::parse_size("899x600")
        .unwrap_err()
        .contains("smallest window"));
    assert!(desk_ui::parse_size("wide")
        .unwrap_err()
        .contains("not like 1280x800"));
    assert!(desk_ui::parse_appearance("sepia").is_err());
}
