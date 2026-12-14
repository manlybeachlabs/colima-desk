//! The Migrate from Docker Desktop run in the window's jobs (job mac3): the copy as background work over the fake worlds `migrate*`
//! (`docs/test-cases-migrate-rs.md`). Never reaches a real Docker Desktop, Docker or Colima.

use desk_fakes::World;
use desk_model::*;
use desk_state::jobs::DONE_FOR;
use desk_state::migrate::{MigrateState, MigrationRequest, Outcome, StepState};
use desk_state::{Deps, Job, JobKind, JobPage, JobPhase, Jobs, JobsAction};
use std::time::Duration;

fn request(world: &World) -> MigrationRequest {
    let clients = world.clients();
    let socket = match futures_lite::future::block_on(clients.migration.find()) {
        DockerDesktopStatus::Running { socket } => socket,
        other => panic!("{other:?}"),
    };
    let inventory = futures_lite::future::block_on(clients.migration.inventory(&socket)).unwrap();
    let names = futures_lite::future::block_on(clients.migration.target_names("default")).unwrap();
    let state = MigrateState {
        phase: desk_state::migrate::Phase::Ready,
        socket: Some(socket),
        inventory: Some(inventory),
        machine: Some("default".into()),
        machines: vec!["default".into()],
        target_names: names,
        ..MigrateState::default()
    };
    state.request().unwrap()
}

fn start(jobs: &Jobs, request: MigrationRequest) {
    jobs.send(JobsAction::Start {
        kind: JobKind::Migrate {
            request: Box::new(request),
        },
        target: TargetId::colima("default"),
        host_name: "default".into(),
    });
}

fn settle(jobs: &Jobs, exec: &desk_state::testing::ManualExecutor) {
    for _ in 0..600 {
        exec.run_until_stalled();
        if jobs.state().running_total() == 0 {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the copy did not end: {:?}", jobs.state().jobs);
}

fn the_job(jobs: &Jobs) -> Job {
    jobs.state().rows(JobPage::Migrate).remove(0)
}

#[test]
fn case_mig_04_a_copy_runs_as_background_work_and_ends_with_everything_copied() {
    let world = World::load("migrate").unwrap();
    let clients = world.clients();
    let deps = Deps::test().with_clients(clients.clone()).with_test_clock();
    let clock = deps.test_clock();
    let (jobs, exec) = Jobs::manual(deps);
    start(&jobs, request(&world));
    // The row is there at once, in progress, and it is not on a page's list (the window shows it under the toolbar).
    let job = the_job(&jobs);
    assert!(job.is_running());
    assert_eq!(job.title(), "Migrate from Docker Desktop");
    assert_eq!(job.page(), JobPage::Migrate);
    assert!(jobs.state().rows(JobPage::Containers).is_empty());
    assert_eq!(job.line(), "Copying images… 1 of 1");
    settle(&jobs, &exec);
    let job = the_job(&jobs);
    assert!(job.is_done());
    assert_eq!(
        job.line(),
        "Copied to default. 6 items copied. They are on the Containers, Images and Volumes pages. Checked: all 6 items are on default."
    );
    let run = job.migration.as_ref().unwrap();
    assert_eq!(run.copied_count(), 6);
    assert!(run.steps().iter().all(|s| s.state == StepState::Done));
    // The items are on the machine.
    let target = TargetId::colima("default");
    let containers = futures_lite::future::block_on(clients.containers.list(&target)).unwrap();
    for name in ["store-web-1", "store-db-1", "scratchpad"] {
        assert!(containers.iter().any(|c| c.name == name), "{name}");
    }
    // The pages that fill read their lists again; Machines does not.
    let seen = desk_state::jobs::finished_ids(&jobs.state(), JobPage::Containers);
    assert_eq!(seen, [job.id]);
    assert_eq!(
        desk_state::jobs::finished_ids(&jobs.state(), JobPage::Images),
        [job.id]
    );
    assert!(desk_state::jobs::finished_ids(&jobs.state(), JobPage::Machines).is_empty());
    // The row leaves by itself a while after (longer than a plain job's, so the result can be read).
    clock.advance(DONE_FOR * 3 + Duration::from_millis(1));
    exec.run_until_stalled();
    assert!(jobs.state().rows(JobPage::Migrate).is_empty());
}

#[test]
fn case_mig_05_cancel_stops_after_the_item_under_way_and_lists_what_was_not_copied() {
    let world = World::load("migrate").unwrap();
    let (jobs, exec) = Jobs::manual(Deps::test().with_clients(world.clients()).with_test_clock());
    start(&jobs, request(&world));
    jobs.send(JobsAction::Cancel(the_job(&jobs).id));
    // The row stays and says so; the item under way is not cut.
    let job = the_job(&jobs);
    assert!(job.is_running());
    assert_eq!(job.line(), "Stopping after this item…");
    settle(&jobs, &exec);
    let job = the_job(&jobs);
    let run = job.migration.as_ref().unwrap();
    assert_eq!(run.copied_count(), 1);
    assert!(run.was_cancelled());
    assert_eq!(run.not_copied().len(), 5);
    assert!(job.is_done());
    assert_eq!(
        job.line(),
        "Stopped copying to default. 1 of 6 items copied."
    );
    // Only the first item (the image) is on the machine.
    let target = TargetId::colima("default");
    let containers =
        futures_lite::future::block_on(world.clients().containers.list(&target)).unwrap();
    assert!(!containers.iter().any(|c| c.name == "scratchpad"));
}

#[test]
fn case_mig_06_one_item_fails_the_rest_go_on_and_the_row_says_what_to_do() {
    let world = World::load("migrate-fail-one").unwrap();
    let (jobs, exec) = Jobs::manual(Deps::test().with_clients(world.clients()).with_test_clock());
    start(&jobs, request(&world));
    settle(&jobs, &exec);
    let job = the_job(&jobs);
    assert!(job.is_failed());
    assert_eq!(
        job.line(),
        "Copied to default, with problems. 5 of 6 items copied. Checked: all 5 items are on default. Details shows what failed."
    );
    let run = job.migration.as_ref().unwrap();
    assert_eq!(run.failed_count(), 1);
    assert_eq!(run.copied_count(), 5);
    assert_eq!(
        run.outcomes["volumes/uploads"],
        Outcome::Failed("archive/tar: write too long".into())
    );
    let failures = run.failures();
    assert_eq!(
        failures[0].line,
        "uploads was not copied: a file in it is too large for the copy, or changed while it was copied."
    );
    // A failed row stays until it is dismissed, and the pages still read the lists (five items arrived).
    assert_eq!(
        desk_state::jobs::finished_ids(&jobs.state(), JobPage::Volumes),
        [job.id]
    );
    // A migration is not edited like a form.
    assert!(!job.can_edit());
}

#[test]
fn case_mig_10_retry_copies_only_the_failed_item_and_the_row_turns_green() {
    let world = World::load("migrate-fail-one").unwrap();
    let clients = world.clients();
    let (jobs, exec) = Jobs::manual(Deps::test().with_clients(clients.clone()).with_test_clock());
    start(&jobs, request(&world));
    settle(&jobs, &exec);
    let id = the_job(&jobs).id;
    jobs.send(JobsAction::Retry(id));
    let job = the_job(&jobs);
    assert!(job.is_running());
    // Only the failed item is under way again.
    assert_eq!(
        job.migration.as_ref().unwrap().current().unwrap().name(),
        "uploads"
    );
    assert_eq!(job.migration.as_ref().unwrap().copied_count(), 5);
    settle(&jobs, &exec);
    let job = the_job(&jobs);
    assert!(job.is_done(), "{:?}", job.phase);
    let run = job.migration.as_ref().unwrap();
    assert_eq!(run.copied_count(), 6);
    assert_eq!(run.failed_count(), 0);
    assert_eq!(
        job.line(),
        "Copied to default. 6 items copied. They are on the Containers, Images and Volumes pages. Checked: all 6 items are on default."
    );
    assert!(
        futures_lite::future::block_on(clients.volumes.list(&TargetId::colima("default")))
            .unwrap()
            .iter()
            .any(|v| v.name == "uploads")
    );
    // The phase is plain data: Done, not a leftover failure.
    assert!(matches!(job.phase, JobPhase::Done(_)));
}
