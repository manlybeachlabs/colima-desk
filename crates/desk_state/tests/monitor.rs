// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Activity Monitor's reducer (`desk_state::monitor`) tested as the Swift `MonitorFeatureTests` are: `TcaStore`, the fake worlds,
//! the test clock. Every action of `MonitorAction` is named here or in the unit tests beside the reducer. The case ids are in
//! `docs/test-cases-monitor.md` (CASE-MONITOR-34 to 42).

use async_trait::async_trait;
use desk_model::*;
use desk_state::app::Page;
use desk_state::monitor::*;
use desk_state::{Deps, Exhaustivity, NavigationRequest, Navigator, Reduce, Shared, TcaStore};
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Store = TcaStore<MonitorState, MonitorAction>;

/// The two sample streams of a target, scripted: each opens with one sample, then stays open and quiet (the producer's sender is
/// kept here, so the stream does not end until the test says so with [`Scripted::end`]).
#[derive(Default)]
struct Scripted {
    held: Mutex<Vec<Box<dyn std::any::Any + Send>>>,
    asked: Mutex<Vec<String>>,
}

impl Scripted {
    fn end(&self) {
        self.held.lock().unwrap().clear();
    }
    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

fn sample(id: &str, seconds: i64, cpu: f64, net: i64) -> ContainerStats {
    ContainerStats {
        container_id: id.into(),
        time: Timestamp::from_timestamp(1_796_115_600 + seconds, 0).unwrap(),
        cpu_percent: cpu,
        memory_bytes: 100 << 20,
        memory_limit_bytes: 1 << 30,
        network_rx_bytes: net,
        network_tx_bytes: 0,
        block_read_bytes: 0,
        block_write_bytes: 0,
        pids: 3,
    }
}

#[async_trait]
impl Stats for Scripted {
    async fn container(
        &self,
        _target: &TargetId,
        _id: &str,
    ) -> DeskResult<EventStream<ContainerStats>> {
        Err(DeskError::new(ErrorCode::NotBuiltYet, "not scripted"))
    }
    async fn all(&self, target: &TargetId) -> DeskResult<EventStream<Vec<ContainerStats>>> {
        self.asked.lock().unwrap().push(format!("all {target}"));
        let (tx, rx) = async_channel::unbounded();
        tx.try_send(Ok(vec![sample("c-web", 0, 12.0, 1000)]))
            .unwrap();
        self.held.lock().unwrap().push(Box::new(tx));
        Ok(rx)
    }
    async fn machine(&self, target: &TargetId) -> DeskResult<EventStream<VmUsage>> {
        self.asked.lock().unwrap().push(format!("machine {target}"));
        let (tx, rx) = async_channel::unbounded();
        tx.try_send(Ok(VmUsage {
            cpu_percent: 33.0,
            memory_used_bytes: 2 << 30,
            memory_total_bytes: 8 << 30,
            ..Default::default()
        }))
        .unwrap();
        self.held.lock().unwrap().push(Box::new(tx));
        Ok(rx)
    }
}

fn world_text(name: &str, colima_installed: bool) -> String {
    let text = std::fs::read_to_string(format!(
        "{}/../../fixtures/worlds/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    if colima_installed {
        text
    } else {
        text.replace("\"colima_installed\": true", "\"colima_installed\": false")
    }
}

fn clients(name: &str, colima_installed: bool) -> (DeskClients, Arc<Scripted>) {
    let mut c = desk_fakes::World::from_json(&world_text(name, colima_installed))
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients();
    let scripted = Arc::new(Scripted::default());
    c.stats = scripted.clone();
    (c, scripted)
}

fn store_on(
    c: DeskClients,
    target: Option<TargetId>,
    nav: &Navigator,
) -> (Store, Shared<Option<TargetId>>) {
    let shared = Shared::new(target);
    let deps = Deps::test()
        .with_clients(c)
        .with_test_clock()
        .with_navigator(nav.clone());
    (
        TcaStore::with_reducer(MonitorState::new(shared.clone()), Reduce::new(reduce), deps),
        shared,
    )
}

fn ssh_host(c: &DeskClients, name: &str) -> TargetId {
    futures_lite::future::block_on(c.connections.list())
        .unwrap()
        .into_iter()
        .find(|s| s.connection.name == name)
        .unwrap()
        .connection
        .id()
}

/// A visit: appear, targets load, the two streams of every running target give their first sample. Not exhaustive: which
/// target's samples come first is the fake world's business; the states it ends in are what the tests look at.
fn visit(store: &mut Store) {
    store.exhaustivity(Exhaustivity::Off);
    store.send(MonitorAction::OnAppear, |_| {});
    store.receive_where(|a| matches!(a, MonitorAction::TargetsLoaded { .. }), |_| {});
    store.skip_received();
}

fn leave(store: &mut Store) {
    store.send(MonitorAction::OnDisappear, |_| {});
    store.finish();
}

// ---- the page's life -------------------------------------------------------------------------------------------------------------

#[test]
fn case_monitor_34_a_visit_loads_samples_and_stops_everything_when_the_page_goes() {
    let (c, scripted) = clients("two-running", true);
    let (mut store, _) = store_on(c, None, &Navigator::new());
    visit(&mut store);
    assert_eq!(store.state().phase, Phase::Loaded);
    assert!(store.state().samples >= 2, "usage and stats came in");
    assert!(
        scripted.asked().iter().any(|a| a.starts_with("machine ")),
        "{:?}",
        scripted.asked()
    );
    // The poll and the chart clock are running: a second later the chart has taken a point.
    store.advance(Duration::from_secs(1));
    store.skip_received();
    assert_eq!(store.state().history.len(), 1);
    // Leaving the page cancels the poll, the chart clock, the target watch and every stream; the store has nothing left in flight.
    leave(&mut store);
    let (samples, points) = (store.state().samples, store.state().history.len());
    store.advance(Duration::from_secs(60));
    store.skip_received();
    assert_eq!(
        (store.state().samples, store.state().history.len()),
        (samples, points),
        "nothing runs after the page went away"
    );
}

#[test]
fn case_monitor_35_the_poll_reads_the_targets_again_every_ten_seconds() {
    let (c, _) = clients("two-running", true);
    let (mut store, _) = store_on(c, None, &Navigator::new());
    visit(&mut store);
    store.advance(Duration::from_secs(10));
    store.receive_where(|a| matches!(a, MonitorAction::PollTick), |_| {});
    store.receive_where(|a| matches!(a, MonitorAction::TargetsLoaded { .. }), |_| {});
    leave(&mut store);
}

#[test]
fn case_monitor_36_samples_fill_the_rows_and_a_dead_stream_goes_to_dashes() {
    let (c, scripted) = clients("two-running", true);
    let (mut store, _) = store_on(c, None, &Navigator::new());
    visit(&mut store);
    let rows = store.state().rows();
    let running = rows.iter().find(|r| r.running()).unwrap().clone();
    assert!(
        running.figures.is_some(),
        "the usage sample filled the machine"
    );
    assert_eq!(running.containers.len(), 1, "one container sampled");
    // An id the page has no name for is asked again, once (ContainersLoaded), and the row takes the name.
    store.skip_received();
    // The streams end: the figures go to dashes and the list is read again.
    scripted.end();
    store.advance(Duration::from_millis(300));
    store.receive_where(|a| matches!(a, MonitorAction::StreamEnded(_)), |_| {});
    store.skip_received();
    let after = store.state().rows();
    assert!(
        after
            .iter()
            .filter(|r| r.running())
            .all(|r| r.figures.is_none() || r.containers.is_empty()),
        "{after:?}"
    );
    leave(&mut store);
}

#[test]
fn case_monitor_37_refresh_starts_over_and_opening_a_row_goes_through_the_navigator() {
    let nav = Navigator::new();
    let (c, _) = clients("two-running", true);
    let (mut store, _) = store_on(c, None, &nav);
    visit(&mut store);
    store.send(MonitorAction::RefreshTapped, |_| {});
    store.receive_where(|a| matches!(a, MonitorAction::TargetsLoaded { .. }), |_| {});
    store.skip_received();
    // Open with nothing selected does nothing; with a machine selected it opens the Machines page.
    store.send(MonitorAction::OpenTapped, |_| {});
    let machine = store
        .state()
        .rows()
        .into_iter()
        .find(|r| r.is_colima)
        .unwrap();
    let id = machine_row_id(&machine.id);
    store.send(MonitorAction::RowSelected(Some(id.clone())), move |s| {
        s.selection = Some(id)
    });
    store.send(MonitorAction::OpenTapped, |_| {});
    store.skip_received();
    assert_eq!(
        nav.opened(),
        vec![NavigationRequest::page(Page::Machines).with_selection(machine.name)]
    );
    leave(&mut store);
}

#[test]
fn case_monitor_38_the_engine_off_buttons_go_to_the_machines_page() {
    let nav = Navigator::new();
    let (c, _) = clients("all-stopped", true);
    let (mut store, _) = store_on(c, None, &nav);
    store.exhaustivity(Exhaustivity::Off);
    store.send(MonitorAction::OnAppear, |_| {});
    store.receive_where(|a| matches!(a, MonitorAction::TargetsLoaded { .. }), |_| {});
    assert!(matches!(
        store.state().engine_off(),
        Some(EngineOff::Stopped { .. })
    ));
    store.send(
        MonitorAction::EngineOffTapped(EngineOffTap::Machines),
        |_| {},
    );
    store.send(
        MonitorAction::EngineOffTapped(EngineOffTap::CheckAgain),
        |_| {},
    );
    store.send(
        MonitorAction::EngineOffTapped(EngineOffTap::Customize),
        |_| {},
    );
    store.skip_received();
    assert_eq!(
        nav.opened(),
        vec![
            NavigationRequest::page(Page::Machines),
            NavigationRequest::page(Page::Machines),
            NavigationRequest::page(Page::Machines).with_selection("new?name=default"),
        ]
    );
    // Start starts the stopped machine (the fake world says it is running afterwards).
    store.send(MonitorAction::EngineOffTapped(EngineOffTap::Start), |_| {});
    store.skip_received();
    leave(&mut store);
}

// ---- the target (H4) -------------------------------------------------------------------------------------------------------------

/// H4: Colima is not installed and the page's target is a Docker engine. The page shows that engine's containers in one group named
/// after the target; it never reports "Can't read the machines" for a missing `colima list`.
#[test]
fn case_monitor_39_a_docker_target_without_colima_is_one_group_of_its_containers() {
    let (c, scripted) = clients("remote", false);
    let target = ssh_host(&c, "prod-1");
    let (mut store, _) = store_on(c, Some(target.clone()), &Navigator::new());
    visit(&mut store);
    let s = store.state();
    assert_eq!(s.phase, Phase::Loaded, "no error for a missing Colima");
    assert_eq!(s.engine_off(), None);
    assert_eq!(s.targets.len(), 1, "one group: {:?}", s.targets);
    assert_eq!(s.targets[0].id, target);
    assert_eq!(s.targets[0].name, "prod-1", "named after the target");
    assert!(!s.targets[0].is_colima);
    assert_eq!(
        s.targets[0].containers.len(),
        1,
        "its containers were sampled"
    );
    assert_eq!(
        scripted.asked(),
        vec![format!("all {target}")],
        "only this engine was watched, no machine usage stream"
    );
    leave(&mut store);
}

/// H4 again, at the load: a Docker target does not read the machines at all, so a failing `colima list` cannot fail the page.
#[test]
fn case_monitor_40_colima_missing_with_no_chosen_target_is_zero_machines_not_an_error() {
    let (c, _) = clients("remote", false);
    let (mut store, _) = store_on(c, None, &Navigator::new());
    visit(&mut store);
    let s = store.state();
    assert_eq!(s.phase, Phase::Loaded);
    assert!(s.targets.iter().all(|t| !t.is_colima), "{:?}", s.targets);
    assert!(!s.targets.is_empty(), "the Docker hosts still show");
    leave(&mut store);
}

#[test]
fn case_monitor_41_a_real_failure_of_the_machine_list_is_still_an_error() {
    let c = desk_fakes::World::from_json(&world_text("error", true))
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients();
    let (mut store, _) = store_on(c, None, &Navigator::new());
    store.exhaustivity(Exhaustivity::Off);
    store.send(MonitorAction::OnAppear, |_| {});
    store.receive_where(|a| matches!(a, MonitorAction::LoadFailed(_)), |_| {});
    assert!(matches!(store.state().phase, Phase::Failed(_)));
    store.skip_received();
    store.send(MonitorAction::OnDisappear, |_| {});
    store.finish();
}

#[test]
fn case_monitor_42_a_new_target_reads_the_page_again_for_it() {
    let (c, _) = clients("remote", true);
    let prod = ssh_host(&c, "prod-1");
    let (mut store, shared) = store_on(c, None, &Navigator::new());
    visit(&mut store);
    assert!(store.state().targets.iter().any(|t| t.is_colima));
    // The shell chooses another target through the shared handle: the page hears it and reads again for that one.
    shared.set(Some(prod.clone()));
    store.receive(MonitorAction::TargetChanged(Some(prod.clone())), |s| {
        s.targets.clear();
        s.selection = None;
        s.history.clear();
        s.phase = Phase::Loading;
    });
    store.receive_where(|a| matches!(a, MonitorAction::TargetsLoaded { .. }), |_| {});
    store.skip_received();
    assert_eq!(store.state().targets.len(), 1);
    assert_eq!(store.state().targets[0].id, prod);
    leave(&mut store);
}

// ---- samples, one action at a time -----------------------------------------------------------------------------------------------

/// `StatsSampled` for ids the page has no names for asks the target for its containers once (`ContainersLoaded`); the rows then carry
/// the containers' names.
#[test]
fn case_monitor_43_unknown_ids_are_named_from_the_container_list() {
    let (c, _) = clients("two-running", true);
    let target = TargetId::colima("default");
    let listed = futures_lite::future::block_on(c.containers.list(&target)).unwrap();
    let first = listed
        .iter()
        .find(|c| c.state.is_running())
        .unwrap()
        .clone();
    let (mut store, _) = store_on(c, None, &Navigator::new());
    store.exhaustivity(Exhaustivity::Off);
    // The target is in the table (loaded, not watched: the streams stay out of this test).
    let row = TargetRow {
        id: target.clone(),
        name: "default".into(),
        is_colima: true,
        status: MachineStatus::Running,
        cpus: 4,
        figures: None,
        containers: vec![],
    };
    store.send(
        MonitorAction::TargetsLoaded {
            targets: vec![row],
            colima_installed: true,
        },
        |_| {},
    );
    store.skip_in_flight();
    let list = vec![sample(&first.id, 0, 5.0, 100)];
    store.send(
        MonitorAction::StatsSampled {
            target: target.clone(),
            list: list.clone(),
            at: 1.0,
        },
        |_| {},
    );
    let short: String = first.id.chars().take(12).collect();
    assert_eq!(store.state().targets[0].containers[0].name, short);
    store.receive_where(
        |a| matches!(a, MonitorAction::ContainersLoaded { .. }),
        |_| {},
    );
    assert_eq!(store.state().targets[0].containers[0].name, first.name);
    // The usage of the machine fills its own row; a sample for a target that is not in the table is ignored.
    store.send(
        MonitorAction::UsageSampled {
            target: target.clone(),
            usage: VmUsage {
                cpu_percent: 40.0,
                memory_used_bytes: 1 << 30,
                memory_total_bytes: 4 << 30,
                ..Default::default()
            },
            at: 1.0,
        },
        |_| {},
    );
    assert_eq!(store.state().targets[0].figures.unwrap().cpu, 40.0);
    let samples = store.state().samples;
    store.send(
        MonitorAction::StatsSampled {
            target: TargetId::colima("gone"),
            list,
            at: 2.0,
        },
        |_| {},
    );
    assert_eq!(store.state().samples, samples);
    store.skip_in_flight();
}

/// `StreamEnded` of a target the page is watching: its figures go to dashes and the list is read again.
#[test]
fn case_monitor_44_a_stream_that_ends_clears_the_row_and_reads_the_list_again() {
    let (c, _) = clients("two-running", true);
    let (mut store, _) = store_on(c, None, &Navigator::new());
    visit(&mut store);
    let target = store
        .state()
        .targets
        .iter()
        .find(|t| t.running())
        .unwrap()
        .id
        .clone();
    store.send(MonitorAction::StreamEnded(target.clone()), |_| {});
    let row = store
        .state()
        .targets
        .iter()
        .find(|t| t.id == target)
        .unwrap();
    assert!(row.figures.is_none() && row.containers.is_empty());
    store.receive_where(|a| matches!(a, MonitorAction::TargetsLoaded { .. }), |_| {});
    // The ended target's streams are not started again by the reload (only a stop and a start, or Refresh, does that).
    let row = store
        .state()
        .targets
        .iter()
        .find(|t| t.id == target)
        .unwrap();
    assert!(row.figures.is_none());
    store.skip_received();
    leave(&mut store);
}
