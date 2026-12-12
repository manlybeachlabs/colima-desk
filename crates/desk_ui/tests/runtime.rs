// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The runtime's cases (docs/test-cases-skeleton.md, CASE-SKEL-10 to 15): a page's effects end with the page, the shell hands every page
//! its one shared target, the reason for "no target" reaches the page, and the host client reaches the clipboard.
//!
//! The stream count is process-wide (`desk_fakes::open_streams`), so these tests take one lock and run one after the other.

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_state::shell::{ShellAction, ShellPage};
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, Entity, TestAppContext, VisualTestContext};
use std::sync::Mutex;
use std::time::Duration;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn env_of(world: &World, target: Option<&str>) -> ShellEnv {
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
    world: &str,
    page: PageId,
    target: Option<&str>,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    test_id::enable();
    // The fake world answers a stream from a thread of its own.
    cx.executor().allow_parking();
    cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
    let world = World::load(world).unwrap();
    let env = env_of(&world, target);
    let (shell, cx) = cx.add_window_view(move |window, cx| Shell::new(env, page, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(cx);
    (shell, cx)
}

/// Lets the app run until the number of open streams stops changing (answers come from threads, so a plain `run_until_parked` is not enough).
fn settle(cx: &mut VisualTestContext) -> usize {
    let mut last = usize::MAX;
    let mut steady = 0;
    for _ in 0..200 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(25));
        cx.simulate_resize(size(px(1280.0), px(800.0)));
        let now = desk_fakes::open_streams();
        if now == last {
            steady += 1;
            if steady >= 8 {
                break;
            }
        } else {
            steady = 0;
            last = now;
        }
    }
    desk_fakes::open_streams()
}

fn show(shell: &Entity<Shell>, page: ShellPage, cx: &mut VisualTestContext) -> usize {
    shell.update(cx, |s, cx| s.act(ShellAction::ShowPage(page), cx));
    settle(cx)
}

#[gpui::test]
fn case_skel_10_a_page_that_goes_takes_its_streams_with_it(cx: &mut TestAppContext) {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (shell, cx) = open(cx, "busy-20", PageId::Containers, Some("colima/default"));
    let containers = settle(cx);
    assert!(
        containers > 0,
        "the Containers page opens its engine streams"
    );
    let images = show(&shell, ShellPage::Images, cx);
    // Six round trips between the two pages, as the review measured on a real host: the open streams must not pile up.
    for _ in 0..6 {
        show(&shell, ShellPage::Containers, cx);
        show(&shell, ShellPage::Images, cx);
    }
    let after = show(&shell, ShellPage::Images, cx);
    assert_eq!(
        after, images,
        "Images alone held {images} streams; after 6 round trips {after} are open (Containers alone held {containers})"
    );
    // Away from every page that streams: nothing of the pages is left, only what the shell itself holds.
    let none = show(&shell, ShellPage::About, cx);
    assert!(
        none <= images,
        "{none} streams on About, {images} on Images"
    );
}

#[gpui::test]
fn case_skel_11_a_runner_stops_what_it_started_when_it_is_dropped(cx: &mut TestAppContext) {
    use desk_state::Effect;
    use desk_ui::runtime::EffectRunner;
    struct Owner {
        runner: Option<EffectRunner<()>>,
    }
    impl gpui::Render for Owner {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            gpui::div()
        }
    }
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    cx.executor().allow_parking();
    let world = World::load("busy-20").unwrap();
    let clients = world.clients();
    let (owner, vcx) = cx.add_window_view(|_, _| Owner {
        runner: Some(EffectRunner::new(clients.clone())),
    });
    let before = desk_fakes::open_streams();
    owner.update(vcx, |this, cx| {
        let target = desk_model::TargetId::new("colima/default");
        let stream = Effect::run_with("hold a stream", move |deps, _send| async move {
            let rx = deps.clients.containers.events(&target).await.unwrap();
            while rx.recv().await.is_ok() {}
        });
        if let Some(runner) = this.runner.as_mut() {
            runner.run_effect(stream, cx, |_, _: (), _| {});
        }
    });
    for _ in 0..20 {
        vcx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        desk_fakes::open_streams(),
        before + 1,
        "the effect holds a stream"
    );
    // The owner lets go of its runner, as a page view does when the shell drops it.
    owner.update(vcx, |this, _| this.runner = None);
    let after = settle(vcx);
    assert_eq!(after, before, "the stream is closed with the runner");
}

#[gpui::test]
fn case_skel_12_an_effect_copies_to_the_clipboard_through_the_host_client(cx: &mut TestAppContext) {
    use desk_state::Effect;
    use desk_ui::runtime::EffectRunner;
    struct Owner {
        runner: EffectRunner<()>,
    }
    impl gpui::Render for Owner {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            gpui::div()
        }
    }
    let world = World::load("busy-20").unwrap();
    let clients = world.clients();
    let (owner, vcx) = cx.add_window_view(|_, _| Owner {
        runner: EffectRunner::new(clients.clone()),
    });
    owner.update(vcx, |this, cx| {
        // An effect runs off the window's thread; the clipboard belongs to it: the host carries the request over.
        let copy = Effect::run_with("copy", |deps, _send| async move {
            deps.host.copy("shop-web-1".to_string());
        });
        this.runner.run_effect(copy, cx, |_, _: (), _| {});
    });
    for _ in 0..20 {
        vcx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
    let copied = vcx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(copied.as_deref(), Some("shop-web-1"));
}

fn second_target(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> desk_model::TargetId {
    let now = shell.read_with(cx, |s, _| s.target());
    shell.read_with(cx, |s, _| {
        s.state()
            .targets
            .iter()
            .map(|t| t.connection.id())
            .find(|id| Some(id) != now.as_ref() && id.as_str().starts_with("docker/"))
            .or_else(|| {
                s.state()
                    .targets
                    .iter()
                    .map(|t| t.connection.id())
                    .find(|id| Some(id) != now.as_ref())
            })
            .expect("the world has a second target")
    })
}

#[gpui::test]
fn case_skel_18_a_page_that_follows_the_target_is_kept_and_the_others_are_built_again(
    cx: &mut TestAppContext,
) {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (shell, cx) = open(cx, "remote", PageId::Images, Some("colima/default"));
    let before = shell.read_with(cx, |s, _| s.page_entity_id());
    let other = second_target(&shell, cx);
    shell.update(cx, |s, cx| {
        s.act(ShellAction::SelectTarget(other.clone()), cx)
    });
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.target()), Some(other.clone()));
    assert_eq!(
        shell.read_with(cx, |s, _| s.page_entity_id()),
        before,
        "Images reads the shell's handle and reloads on TargetChanged: it is not built again"
    );
    // Containers does not watch the handle: the shell builds it again for the new target.
    show(&shell, ShellPage::Containers, cx);
    let before = shell.read_with(cx, |s, _| s.page_entity_id());
    let back = desk_model::TargetId::colima("default");
    shell.update(cx, |s, cx| s.act(ShellAction::SelectTarget(back), cx));
    settle(cx);
    assert_ne!(shell.read_with(cx, |s, _| s.page_entity_id()), before);
}

/// settings-S61: the first run reads neither the target nor why there is none, so the shell does not build it again when the target
/// changes (the list of targets arrives, Colima answers, the person picks another engine). Built again, it went back to "Looking at
/// this computer…" and a press on Skip for Now in that moment landed on nothing (fr6, the dead Skip button on Linux).
#[gpui::test]
fn case_set_61_the_first_run_page_is_not_built_again_when_the_target_changes(
    cx: &mut TestAppContext,
) {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (shell, cx) = open(cx, "all-stopped-linux", PageId::FirstRun, None);
    let before = shell.read_with(cx, |s, _| s.page_entity_id());
    let other = second_target(&shell, cx);
    shell.update(cx, |s, cx| {
        s.act(ShellAction::SelectTarget(other.clone()), cx)
    });
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.target()), Some(other));
    assert_eq!(
        shell.read_with(cx, |s, _| s.page_entity_id()),
        before,
        "the first run page was built again when the target changed"
    );
}

fn drawn(cx: &mut VisualTestContext, prefix: &str) -> Vec<String> {
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    cx.run_until_parked();
    test_id::snapshot()
        .into_iter()
        .filter(|e| e.id.starts_with(prefix))
        .map(|e| e.id)
        .collect()
}

#[gpui::test]
fn case_skel_19_containers_and_images_draw_why_there_is_no_target_in_the_error_empty_and_no_colima_worlds(
    cx: &mut TestAppContext,
) {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    for (world, containers_screen, images_screen) in [
        ("error", "containers.machines-error", "images-error"),
        ("empty", "containers.no-machine", "images-engine-off"),
        ("no-colima", "containers.no-colima", "images-engine-off"),
    ] {
        test_id::enable();
        cx.executor().allow_parking();
        cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
        let w = World::load(world).unwrap();
        for (page, screen, prefix) in [
            (PageId::Containers, containers_screen, "containers."),
            (PageId::Images, images_screen, "images-"),
        ] {
            let env = env_of(&w, None);
            let (shell, vcx) =
                cx.add_window_view(move |window, cx| Shell::new(env, page, window, cx));
            vcx.simulate_resize(size(px(1280.0), px(800.0)));
            settle(vcx);
            let ids = drawn(vcx, prefix);
            assert!(
                ids.iter().any(|id| id == screen),
                "{world} on {page:?}: wanted {screen}, drawn {ids:?}, reason {:?}",
                shell.read_with(vcx, |s, _| s.state().no_target())
            );
        }
    }
}

#[gpui::test]
fn case_skel_10_no_page_leaves_a_stream_open_after_the_shell_moves_on(cx: &mut TestAppContext) {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (shell, cx) = open(cx, "k8s-on", PageId::About, Some("colima/default"));
    let rest = show(&shell, ShellPage::About, cx);
    let mut leaks = vec![];
    for page in ShellPage::NUMBERED.into_iter().chain([ShellPage::Settings]) {
        for _ in 0..2 {
            show(&shell, page, cx);
            show(&shell, ShellPage::About, cx);
        }
        let after = show(&shell, ShellPage::About, cx);
        if after != rest {
            leaks.push(format!("{}: {} open, {} at rest", page.id(), after, rest));
        }
    }
    assert!(leaks.is_empty(), "streams left open by pages: {leaks:?}");
}
