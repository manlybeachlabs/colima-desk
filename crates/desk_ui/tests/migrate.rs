// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! File > Migrate from Docker Desktop… by clicks on the fake worlds `migrate`, `migrate-not-running` and `migrate-fail-one`
//! (docs/test-cases-migrate.md CASE-MIG-*): the sheet, the copy as a row under the toolbar, its Details and Try Again. Docker Desktop
//! here is a fake; the owner's is never reached.

use castle_kit::test_id;
use castle_kit::Theme;
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::shell::Command;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, Entity, Modifiers, TestAppContext, VisualTestContext};

/// `state`: a named state of the shell; any state gives the window's jobs a clock that stands still (a finished row stays, as in the
/// pictures; the test executor would run a real clock's seconds at once), and `migrate` opens the sheet as the menu item does.
fn open<'a>(
    cx: &'a mut TestAppContext,
    world: &str,
    state: Option<&str>,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
    let world = World::load(world).unwrap();
    let env = ShellEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: None,
        state: state.map(String::from),
    };
    let (shell, cx) =
        cx.add_window_view(move |window, cx| Shell::new(env, PageId::Connections, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(cx);
    (shell, cx)
}

fn settle(cx: &mut VisualTestContext) {
    let mut quiet = 0;
    for _ in 0..40 {
        cx.run_until_parked();
        cx.simulate_resize(size(px(1280.0), px(800.0)));
        if desk_ui::runtime::pending() == 0 {
            quiet += 1;
            if quiet >= 3 {
                break;
            }
        } else {
            quiet = 0;
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    let window = cx.update(|w, _| w.window_handle().window_id().as_u64());
    test_id::clear_window(window);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
}

fn ids(cx: &mut VisualTestContext) -> Vec<test_id::Entry> {
    settle(cx);
    let window = cx.update(|w, _| w.window_handle().window_id().as_u64());
    test_id::snapshot_window(window)
}

fn has(cx: &mut VisualTestContext, id: &str) -> bool {
    ids(cx).iter().any(|e| e.id == id)
}

/// The id is drawn within `secs` seconds (a sheet springs in, and a copy takes its time, in real time).
fn appears(cx: &mut VisualTestContext, id: &str, secs: u64) -> bool {
    for _ in 0..secs * 25 {
        if has(cx, id) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    false
}

fn gone(cx: &mut VisualTestContext, id: &str) -> bool {
    for _ in 0..100 {
        if !has(cx, id) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    false
}

fn text_of(cx: &mut VisualTestContext, id: &str) -> String {
    ids(cx)
        .iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is not drawn"))
        .text
        .clone()
}

fn click(cx: &mut VisualTestContext, id: &str) {
    assert!(appears(cx, id, 5), "{id} is not drawn");
    // A sheet springs in on real time: let it come to rest, so the button is where the table says.
    std::thread::sleep(std::time::Duration::from_millis(500));
    let table = ids(cx);
    let e = table
        .iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is not drawn"));
    cx.simulate_click(
        gpui::point(px(e.x + e.w / 2.0), px(e.y + e.h / 2.0)),
        Modifiers::default(),
    );
    settle(cx);
}

/// What the menu item does: the command goes to the window.
fn open_sheet(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update(cx, |s, cx| {
        s.run_command(Command::MigrateFromDockerDesktop, cx)
    });
    settle(cx);
}

/// The row of the copy under the toolbar says `words` within 15 seconds.
fn row_says(cx: &mut VisualTestContext, words: &str) -> bool {
    for _ in 0..375 {
        if appears(cx, "migrate.job.1", 1) && text_of(cx, "migrate.job.1").contains(words) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    false
}

#[gpui::test]
fn case_mig_03_the_sheet_has_the_machine_the_three_switches_and_the_words(cx: &mut TestAppContext) {
    let (shell, vcx) = open(cx, "migrate", None);
    open_sheet(&shell, vcx);
    assert!(appears(vcx, "migrate-copy", 10));
    for id in [
        "migrate-machine",
        "migrate-kind-images",
        "migrate-kind-volumes",
        "migrate-kind-containers",
        "migrate-untouched",
        "migrate-cancel",
    ] {
        assert!(has(vcx, id), "{id} is not drawn");
    }
    // What the machine has already is skipped, by name, and a bind mount warns.
    assert!(text_of(vcx, "migrate-skipped").starts_with("Already on default, so skipped: "));
    assert!(has(vcx, "migrate-warnings"));
    // Cancel closes it and starts nothing.
    click(vcx, "migrate-cancel");
    assert!(gone(vcx, "migrate-copy"));
    assert!(!has(vcx, "migrate.job.1"));
}

#[gpui::test]
fn case_mig_01_a_docker_desktop_that_is_not_running_says_so_and_check_again_asks_again(
    cx: &mut TestAppContext,
) {
    let (shell, vcx) = open(cx, "migrate-not-running", None);
    open_sheet(&shell, vcx);
    assert!(appears(vcx, "migrate-not-running", 10));
    assert_eq!(
        text_of(vcx, "migrate-not-running"),
        "Docker Desktop is not running Open Docker Desktop, then Check Again."
    );
    assert!(has(vcx, "migrate-check-again"));
    assert!(!has(vcx, "migrate-copy"));
    click(vcx, "migrate-check-again");
    // It is still not running: the same words come back.
    assert!(appears(vcx, "migrate-not-running", 10));
}

#[gpui::test]
fn case_mig_04_copy_closes_the_sheet_and_the_copy_goes_on_as_a_row_that_ends_done(
    cx: &mut TestAppContext,
) {
    let (_shell, vcx) = open(cx, "migrate", Some("migrate"));
    // Copy waits for what Docker Desktop has: the switches are the sign that it was read.
    assert!(appears(vcx, "migrate-kind-images", 15));
    click(vcx, "migrate-copy");
    assert!(gone(vcx, "migrate-copy"));
    // The person can work: the page is there and the row is under the toolbar.
    assert!(has(vcx, "page.connections"));
    assert!(
        row_says(vcx, "Copied to default."),
        "{}",
        text_of(vcx, "migrate.job.1")
    );
    assert!(text_of(vcx, "migrate.job.1").contains("items copied"));
    // Details opens the steps and the result; Done closes it; Dismiss takes the row away.
    click(vcx, "migrate.job.1.details");
    assert!(appears(vcx, "migrate-result-title", 5));
    assert_eq!(text_of(vcx, "migrate-result-title"), "Copied to default");
    assert!(has(vcx, "migrate-step-1-done"));
    click(vcx, "migrate-done");
    assert!(gone(vcx, "migrate-result-title"));
    click(vcx, "migrate.job.1.dismiss");
    assert!(gone(vcx, "migrate.job.1"));
}

#[gpui::test]
fn case_mig_10_one_that_fails_is_told_in_plain_words_and_try_again_copies_only_that_one(
    cx: &mut TestAppContext,
) {
    let (_shell, vcx) = open(cx, "migrate-fail-one", Some("migrate"));
    // Copy waits for what Docker Desktop has: the switches are the sign that it was read.
    assert!(appears(vcx, "migrate-kind-images", 15));
    click(vcx, "migrate-copy");
    assert!(
        row_says(vcx, "with problems"),
        "{}",
        text_of(vcx, "migrate.job.1")
    );
    click(vcx, "migrate.job.1.details");
    assert!(appears(vcx, "migrate-failed-1", 5));
    let line = text_of(vcx, "migrate-failed-1");
    assert!(line.contains("was not copied"), "{line}");
    assert!(has(vcx, "migrate-failed-1-what-to-do"));
    // Docker's own message is under Details, not in the first words.
    assert!(!has(vcx, "migrate-failed-1-details"));
    click(vcx, "migrate-failed-1-details-toggle");
    assert!(appears(vcx, "migrate-failed-1-details", 5));
    assert!(text_of(vcx, "migrate-failed-1-details").contains("write too long"));
    // Try Again closes the sheet and the row runs again; the fake fails only once.
    click(vcx, "migrate-try-again");
    assert!(
        row_says(vcx, "Copied to default."),
        "{}",
        text_of(vcx, "migrate.job.1")
    );
}

/// CASE-IA-46 (ia-S68): Docker Desktop and OrbStack both answer: the sheet heads with "Copy from", Docker Desktop first; choosing
/// OrbStack reads it and the words name it.
#[gpui::test]
fn case_ia_46_the_sheet_offers_docker_desktop_and_orbstack(cx: &mut TestAppContext) {
    let (shell, vcx) = open(cx, "migrate-both-linux", None);
    open_sheet(&shell, vcx);
    assert!(appears(vcx, "migrate-copy", 10));
    assert!(has(vcx, "migrate-source"));
    assert!(text_of(vcx, "migrate-untouched").starts_with("Docker Desktop is only read."));
    click(vcx, "migrate-source");
    assert!(appears(vcx, "migrate-source-menu", 5));
    // The row of OrbStack: the Linux menu names its rows by their words, the Mac's by their number.
    let row = if has(vcx, "linux.menu.orbstack") {
        "linux.menu.orbstack"
    } else {
        "migrate-source-option-1"
    };
    click(vcx, row);
    assert!(appears(vcx, "migrate-copy", 10));
    let mut said = String::new();
    for _ in 0..100 {
        if has(vcx, "migrate-untouched") {
            said = text_of(vcx, "migrate-untouched");
            if said.starts_with("OrbStack") {
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    assert!(said.starts_with("OrbStack is only read."), "{said}");
}
