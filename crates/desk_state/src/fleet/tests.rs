// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Reducer tests of the fleet feature on the remote fake world (`docs/test-cases-connections-fleet.md`). Exhaustive: every action an
//! effect sends is received and the state change it makes is written out.

use super::*;
use crate::binding;
use crate::testing::{Exhaustivity, TcaStore};
use crate::Deps;
use async_trait::async_trait;
use desk_model::*;
use futures_lite::future::block_on;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Store = TcaStore<FleetState, FleetAction>;
type A = FleetAction;

fn world() -> DeskClients {
    desk_fakes::World::load("remote")
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients()
}

fn rows_of(clients: &DeskClients) -> Vec<ConnectionStatus> {
    block_on(clients.connections.list())
        .unwrap()
        .into_iter()
        .filter(|r| !is_machine(r))
        .collect()
}

fn id(name: &str) -> TargetId {
    block_on(world().connections.list())
        .unwrap()
        .iter()
        .find(|r| r.connection.name == name)
        .unwrap()
        .connection
        .id()
}

/// A store over the loaded rows (what the first poll leaves), with clients and a recording notifier.
fn store_with(clients: DeskClients) -> (Store, RecordingNotifier) {
    let notifier = RecordingNotifier::new();
    let state = FleetState {
        rows: rows_of(&clients),
        ..FleetState::default()
    };
    let deps = Deps::test()
        .with_clients(clients)
        .with_test_clock()
        .with_notifier(Arc::new(notifier.clone()));
    (TcaStore::with_reducer(state, reducer(), deps), notifier)
}

fn store() -> (Store, RecordingNotifier) {
    store_with(world())
}

fn ids(names: &[&str]) -> Vec<TargetId> {
    names.iter().map(|n| id(n)).collect()
}

#[test]
fn connections_s33_selection_ctrl_shift_and_done() {
    let (mut s, _) = store();
    // Ctrl on a row starts selecting and ticks it.
    s.send(A::Toggled(id("build-box")), |st| {
        st.selecting = true;
        st.selected = ids(&["build-box"]);
        st.anchor = Some(id("build-box"));
    });
    // Shift on the list selects a range: the list tells which rows are selected now.
    s.send(
        A::SelectionSet(ids(&["build-box", "lab-tls", "staging-2"])),
        |st| {
            st.selected = ids(&["build-box", "lab-tls", "staging-2"]);
            st.anchor = Some(id("staging-2"));
        },
    );
    // Ctrl again takes one out.
    s.send(A::Toggled(id("lab-tls")), |st| {
        st.selected = ids(&["build-box", "staging-2"]);
        st.anchor = Some(id("lab-tls"));
    });
    s.send(A::SelectDonePressed, |st| {
        st.selecting = false;
        st.selected.clear();
        st.anchor = None;
    });
    // Two rows selected by the list's own Shift start selecting by themselves.
    s.send(
        A::SelectionSet(ids(&["prod-1", "build-box", "lab-tls"])),
        |st| {
            st.selecting = true;
            st.selected = ids(&["prod-1", "build-box", "lab-tls"]);
            st.anchor = Some(id("lab-tls"));
        },
    );
    assert_eq!(
        s.state().run_button().as_deref(),
        Some("Run on 3 connections")
    );
    assert_eq!(s.state().selection_text(), "3 selected");
    s.send(A::SelectNonePressed, |st| {
        st.selected.clear();
        st.anchor = None;
    });
    assert_eq!(s.state().run_button(), None);
    s.finish();
}

#[test]
fn connections_s34_run_sheet_needs_a_complete_choice() {
    let (mut s, _) = store();
    s.send(A::SelectAllPressed(ids(&["build-box", "lab-tls"])), |st| {
        st.selecting = true;
        st.selected = ids(&["build-box", "lab-tls"]);
    });
    let targets: Vec<FleetTarget> = s
        .state()
        .rows
        .iter()
        .filter(|r| ["build-box", "lab-tls"].contains(&r.connection.name.as_str()))
        .map(|r| FleetTarget::of(&r.connection))
        .collect();
    s.send(A::RunOnPressed, |st| {
        st.choose.present(ChooseSheet::new(targets.clone()));
    });
    assert_eq!(
        s.state().choose.as_ref().unwrap().run_title(),
        "Run on 2 connections"
    );
    // Pull needs an image name.
    s.send(
        A::choose(ChooseAction::Binding(binding!(
            ChooseSheet,
            kind,
            OpKind::PullImage
        ))),
        |st| st.choose.as_mut().unwrap().kind = OpKind::PullImage,
    );
    assert_eq!(s.state().choose.as_ref().unwrap().op(), None);
    s.send(A::choose(ChooseAction::RunTapped), |_| {});
    assert!(
        s.state().choose.is_presented(),
        "Run with no image name does nothing"
    );
    s.send(
        A::choose(ChooseAction::Binding(binding!(
            ChooseSheet,
            reference,
            "nginx 1".to_string()
        ))),
        |st| st.choose.as_mut().unwrap().reference = "nginx 1".into(),
    );
    assert!(s.state().choose.as_ref().unwrap().problem().is_some());
    s.send(
        A::choose(ChooseAction::Binding(binding!(
            ChooseSheet,
            reference,
            "nginx:1.27".to_string()
        ))),
        |st| st.choose.as_mut().unwrap().reference = "nginx:1.27".into(),
    );
    assert_eq!(
        s.state().choose.as_ref().unwrap().op(),
        Some(FleetOp::PullImage {
            reference: "nginx:1.27".into()
        })
    );
    // Restart needs a name or a label.
    s.send(
        A::choose(ChooseAction::Binding(binding!(
            ChooseSheet,
            kind,
            OpKind::RestartContainers
        ))),
        |st| st.choose.as_mut().unwrap().kind = OpKind::RestartContainers,
    );
    assert_eq!(s.state().choose.as_ref().unwrap().op(), None);
    s.send(
        A::choose(ChooseAction::Binding(binding!(
            ChooseSheet,
            restart_by,
            RestartBy::Label
        ))),
        |st| st.choose.as_mut().unwrap().restart_by = RestartBy::Label,
    );
    s.send(
        A::choose(ChooseAction::Binding(binding!(
            ChooseSheet,
            label,
            "tier=front".to_string()
        ))),
        |st| st.choose.as_mut().unwrap().label = "tier=front".into(),
    );
    assert_eq!(
        s.state().choose.as_ref().unwrap().op(),
        Some(FleetOp::RestartContainers {
            selector: ContainerSelector::Label {
                key: "tier".into(),
                value: Some("front".into())
            }
        })
    );
    s.send(A::Choose(PresentationAction::Dismiss), |st| {
        st.choose.dismiss()
    });
    s.finish();
}

/// Ticks the named connections and opens the Run sheet over them, as a person would.
fn open_sheet(s: &mut Store, names: &[&str]) -> Vec<FleetTarget> {
    let want = ids(names);
    let w = want.clone();
    s.send(A::SelectAllPressed(want), move |st| {
        st.selecting = true;
        st.selected = w;
    });
    let targets: Vec<FleetTarget> = s
        .state()
        .rows
        .iter()
        .filter(|r| names.contains(&r.connection.name.as_str()))
        .map(|r| FleetTarget::of(&r.connection))
        .collect();
    let t = targets.clone();
    s.send(A::RunOnPressed, move |st| {
        st.choose.present(ChooseSheet::new(t))
    });
    targets
}

/// A store whose page follows the app's jobs (over a manual executor the test steps with `settle`). Exhaustivity is off: the jobs'
/// own actions are tested in `jobs.rs`; here what counts is the page's state and the job rows it shows.
fn store_with_jobs(clients: DeskClients) -> (Store, Arc<crate::testing::ManualExecutor>) {
    let deps = Deps::test()
        .with_clients(clients.clone())
        .with_test_clock()
        .with_notifier(Arc::new(RecordingNotifier::new()));
    let (jobs, exec) = Jobs::manual(deps.clone());
    let state = FleetState {
        rows: rows_of(&clients),
        ..FleetState::default()
    }
    .with_jobs(jobs);
    let mut store = TcaStore::with_reducer(state, reducer(), deps);
    store.exhaustivity(Exhaustivity::Off);
    (store, exec)
}

/// Steps the jobs' executor and the page's until `done` holds.
fn settle(
    s: &mut Store,
    exec: &crate::testing::ManualExecutor,
    done: impl Fn(&FleetState) -> bool,
) {
    for _ in 0..200 {
        exec.run_until_stalled();
        s.skip_received();
        if done(s.state()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn connections_s35_run_closes_the_sheet_at_once_and_the_run_is_a_row_above_the_table() {
    let (mut s, exec) = store_with_jobs(world());
    s.send(A::OnAppear, |_| {});
    open_sheet(&mut s, &["build-box", "lab-tls"]);
    s.send(A::choose(ChooseAction::RunTapped), |_| {});
    // The sheet is gone before any work has run; the row says what runs.
    assert!(!s.state().choose.is_presented());
    assert!(!s.state().progress.is_presented());
    let rows = s.state().job_rows();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].is_running());
    assert_eq!(rows[0].title(), "Prune images on 2 connections");
    assert_eq!(rows[0].line(), "0 of 2 done");
    assert!(rows[0].can_cancel());
    // The work runs on each host with its own result; the row says the summary and the list is read again.
    let id = rows[0].id;
    settle(&mut s, &exec, |st| {
        st.job_rows().iter().all(|j| j.is_done())
    });
    let row = s.state().job_rows()[0].clone();
    assert!(row.is_done(), "{row:?}");
    assert_eq!(row.line(), "2 done");
    assert_eq!(row.fraction, Some(1.0));
    assert!(
        s.state().jobs_seen.contains(&id),
        "the page read its list again"
    );
    // Details opens the per-target sheet; Done closes it; the row stays until it is dismissed.
    s.send(A::DetailsTapped(id), |_| {});
    let p = s.state().progress.as_ref().unwrap().clone();
    assert!(p.finished && !p.cancelled);
    assert_eq!(p.summary(), "2 done");
    assert_eq!(p.rows.len(), 2);
    s.send(A::progress(ProgressAction::DoneTapped), |_| {});
    assert!(!s.state().progress.is_presented());
    assert_eq!(s.state().job_rows().len(), 1);
    s.send(A::DismissTapped(id), |_| {});
    assert!(s.state().job_rows().is_empty());
    s.skip_in_flight();
}

#[test]
fn connections_s36_one_failure_is_named_in_the_row_and_retry_runs_only_that_one() {
    let (mut s, exec) = store_with_jobs(world());
    s.send(A::OnAppear, |_| {});
    // prod-1 is tagged prod: the run asks a second time first (connections-S38 has the words).
    open_sheet(&mut s, &["prod-1", "build-box", "staging-2"]);
    s.send(A::choose(ChooseAction::RunTapped), |_| {});
    assert!(s.state().confirm.is_presented());
    assert!(
        s.state().job_rows().is_empty(),
        "nothing runs before the answer"
    );
    s.send(A::confirm_run(), |_| {});
    assert!(!s.state().confirm.is_presented());
    assert_eq!(s.state().job_rows().len(), 1, "the answer starts the run");
    settle(&mut s, &exec, |st| {
        st.job_rows().iter().all(|j| !j.is_running())
    });
    let row = s.state().job_rows()[0].clone();
    assert!(row.is_failed(), "{row:?}");
    assert_eq!(
        row.line(),
        "2 done, 1 failed: staging-2: Connection timed out after 10 s"
    );
    // Details: one row per target, the prod one marked.
    s.send(A::DetailsTapped(row.id), |_| {});
    let p = s.state().progress.as_ref().unwrap().clone();
    assert_eq!(p.failed(), 1);
    assert!(p.rows[0].prod, "the prod row is marked");
    s.send(A::progress(ProgressAction::DoneTapped), |_| {});
    // Retry runs the target that failed again, and only it.
    s.send(A::RetryTapped(row.id), |_| {});
    let again = s.state().job_rows()[0].clone();
    assert!(again.is_running());
    assert_eq!(again.title(), "Prune images on staging-2");
    assert_eq!(again.line(), "0 of 1 done");
    settle(&mut s, &exec, |st| {
        st.job_rows().iter().all(|j| !j.is_running())
    });
    let row = s.state().job_rows()[0].clone();
    assert!(row.is_failed());
    assert_eq!(
        row.line(),
        "1 failed: staging-2: Connection timed out after 10 s"
    );
    s.send(A::DismissTapped(row.id), |_| {});
    assert!(s.state().job_rows().is_empty());
    s.skip_in_flight();
}

#[test]
fn connections_s38_prod_asks_a_second_time() {
    let (mut s, _) = store();
    open_sheet(&mut s, &["prod-1", "gke-prod"]);
    s.exhaustivity(Exhaustivity::Off);
    s.send(A::choose(ChooseAction::RunTapped), |_| {});
    // Nothing runs until the person answers.
    let alert = s.state().confirm.as_ref().unwrap().clone();
    assert_eq!(alert.title, "Prune images on prod-1 and gke-prod?");
    assert_eq!(
        alert.message.as_deref(),
        Some("prod-1 and gke-prod are tagged prod.")
    );
    assert!(s.state().job_rows().is_empty());
    s.send(A::Confirm(PresentationAction::Dismiss), |st| {
        st.pending = None;
        st.confirm = Presents::none();
    });
    assert!(s.state().job_rows().is_empty());
    // Checking changes nothing: no question.
    open_sheet_again(&mut s);
    s.send(
        A::choose(ChooseAction::Binding(binding!(
            ChooseSheet,
            kind,
            OpKind::CheckConnections
        ))),
        |st| st.choose.as_mut().unwrap().kind = OpKind::CheckConnections,
    );
    s.send(A::choose(ChooseAction::RunTapped), |_| {});
    assert!(!s.state().confirm.is_presented());
    assert_eq!(s.state().job_rows().len(), 1);
    s.skip_received();
    s.skip_in_flight();
}

fn open_sheet_again(s: &mut Store) {
    let t = s.state().selected_targets();
    s.send(A::RunOnPressed, move |st| {
        st.choose.present(ChooseSheet::new(t))
    });
}

/// A client whose prune never ends, so a run can be stopped in the middle.
struct Hang(Arc<dyn Images>);

#[async_trait]
impl Images for Hang {
    async fn list(&self, t: &TargetId) -> DeskResult<Vec<ContainerImage>> {
        self.0.list(t).await
    }
    async fn pull(&self, t: &TargetId, r: &str) -> DeskResult<EventStream<PullProgress>> {
        self.0.pull(t, r).await
    }
    async fn remove(&self, t: &TargetId, id: &str, force: bool) -> DeskResult<()> {
        self.0.remove(t, id, force).await
    }
    async fn prune(&self, _t: &TargetId, _all: bool) -> DeskResult<PruneResult> {
        std::future::pending().await
    }
    async fn search(&self, term: &str, limit: usize) -> DeskResult<Vec<HubImage>> {
        self.0.search(term, limit).await
    }
    async fn tags(&self, repository: &str) -> DeskResult<Vec<HubTag>> {
        self.0.tags(repository).await
    }
    async fn load(&self, t: &TargetId, file: &Path) -> DeskResult<EventStream<UploadProgress>> {
        self.0.load(t, file).await
    }
    async fn start_scratch(&self, t: &TargetId, r: &str) -> DeskResult<String> {
        self.0.start_scratch(t, r).await
    }
    async fn create_scratch(&self, t: &TargetId, r: &str) -> DeskResult<String> {
        self.0.create_scratch(t, r).await
    }
    async fn remove_scratch(&self, t: &TargetId, id: &str) {
        self.0.remove_scratch(t, id).await
    }
}

#[test]
fn connections_s37_cancel_stops_what_runs_and_what_waits() {
    let mut clients = world();
    clients.images = Arc::new(Hang(clients.images.clone()));
    let (mut s, exec) = store_with_jobs(clients);
    s.send(A::OnAppear, |_| {});
    open_sheet(&mut s, &["build-box", "lab-tls", "staging-2"]);
    s.send(
        A::choose(ChooseAction::Binding(binding!(ChooseSheet, limit, 1usize))),
        |_| {},
    );
    s.send(A::choose(ChooseAction::RunTapped), |_| {});
    // One at a time: only the first starts, and it never ends.
    exec.run_until_stalled();
    s.skip_received();
    let row = s.state().job_rows()[0].clone();
    assert!(row.is_running() && row.can_cancel());
    assert_eq!(row.line(), "0 of 3 done");
    s.send(A::CancelTapped(row.id), |_| {});
    exec.run_until_stalled();
    s.skip_received();
    // The row tells what happened and keeps its Details.
    let row = s.state().job_rows()[0].clone();
    assert!(row.is_done(), "{row:?}");
    assert_eq!(row.line(), "3 cancelled");
    s.send(A::DetailsTapped(row.id), |_| {});
    let p = s.state().progress.as_ref().unwrap();
    assert_eq!(p.summary(), "3 cancelled");
    assert!(p.cancelled);
    s.skip_in_flight();
}

/// The run belongs to the app, not to the page: it goes on when the page goes, and the page built again shows its row.
#[test]
fn connections_s37_leaving_the_page_does_not_stop_the_run() {
    let mut clients = world();
    clients.images = Arc::new(Hang(clients.images.clone()));
    let (mut s, exec) = store_with_jobs(clients);
    s.send(A::OnAppear, |_| {});
    open_sheet(&mut s, &["build-box"]);
    s.send(A::choose(ChooseAction::RunTapped), |_| {});
    exec.run_until_stalled();
    s.send(A::OnDisappear, |_| {});
    s.skip_in_flight();
    let jobs = s.state().jobs.clone();
    // A page built again over the same jobs.
    let back = FleetState::default().with_jobs(jobs);
    let rows = back.job_rows();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].is_running());
    assert_eq!(rows[0].title(), "Prune images on build-box");
}

/// A Connections client that reports the named hosts as down, over the fake world's answers.
struct Scripted {
    inner: Arc<dyn Connections>,
    down: Mutex<Vec<String>>,
}

impl Scripted {
    fn set_down(&self, names: &[&str]) {
        *self.down.lock().unwrap() = names.iter().map(|n| n.to_string()).collect();
    }
}

#[async_trait]
impl Connections for Scripted {
    async fn list(&self) -> DeskResult<Vec<ConnectionStatus>> {
        let down = self.down.lock().unwrap().clone();
        let mut rows = self.inner.list().await?;
        for r in &mut rows {
            if down.contains(&r.connection.name) {
                r.reachability = Reachability::Unreachable {
                    error: DeskError::new(ErrorCode::Timeout, "Connection timed out after 10 s")
                        .with_recovery("Check that the host is on and reachable, then press Test"),
                    since: Timestamp::UNIX_EPOCH,
                };
            }
        }
        Ok(rows)
    }
    async fn add(&self, c: Connection) -> DeskResult<TargetId> {
        self.inner.add(c).await
    }
    async fn update(&self, c: Connection) -> DeskResult<()> {
        self.inner.update(c).await
    }
    async fn test(&self, c: &Connection) -> DeskResult<TestReport> {
        self.inner.test(c).await
    }
    async fn remove(&self, t: &TargetId) -> DeskResult<()> {
        self.inner.remove(t).await
    }
    async fn ssh_hosts(&self) -> DeskResult<Vec<SshHostEntry>> {
        self.inner.ssh_hosts().await
    }
    async fn kubeconfig(&self, p: Option<&str>) -> DeskResult<Kubeconfig> {
        self.inner.kubeconfig(p).await
    }
    async fn importable_docker_contexts(&self) -> DeskResult<Vec<DeskContext>> {
        self.inner.importable_docker_contexts().await
    }
    async fn activity(&self, limit: usize) -> DeskResult<Vec<ActivityEntry>> {
        self.inner.activity(limit).await
    }
}

fn watching() -> (Store, RecordingNotifier, Arc<Scripted>) {
    let mut clients = world();
    let script = Arc::new(Scripted {
        inner: clients.connections.clone(),
        down: Mutex::new(vec![]),
    });
    clients.connections = script.clone();
    let (s, n) = store_with(clients);
    (s, n, script)
}

/// Moves the clock by one poll and takes the poll it makes; the state it leaves is not asserted (the notices are).
fn tick(s: &mut Store) {
    s.advance(WATCH_INTERVAL);
    s.skip_received();
}

#[test]
fn connections_s40_a_favourite_down_for_a_minute_is_announced_once() {
    let (mut s, notifier, script) = watching();
    s.exhaustivity(Exhaustivity::Off);
    s.send(A::OnAppear, |_| {});
    s.skip_received();
    assert!(notifier.sent().is_empty());
    // prod-1 is the favourite. It goes quiet.
    script.set_down(&["prod-1", "staging-2"]);
    for _ in 0..4 {
        tick(&mut s);
        assert!(
            notifier.sent().is_empty(),
            "not yet: a minute has not passed"
        );
        assert!(s.state().banners.is_empty());
    }
    tick(&mut s);
    assert_eq!(
        notifier.sent(),
        vec![Notice::new(
            "prod-1 is unreachable",
            "Connection timed out after 10 s. Check that the host is on and reachable, then press Test"
        )]
    );
    assert_eq!(s.state().banners.len(), 1);
    assert_eq!(
        s.state().banners[0].text(),
        "prod-1 is unreachable. Connection timed out after 10 s. Check that the host is on and reachable, then press Test"
    );
    // Still down: no second notice (staging-2 is not a favourite: none either).
    for _ in 0..4 {
        tick(&mut s);
    }
    assert_eq!(notifier.sent().len(), 1);
    // Dismissing the banner does not bring the notice back.
    let banner = s.state().banners[0].id.clone();
    s.send(A::BannerDismissed(banner), |_| {});
    tick(&mut s);
    assert!(s.state().banners.is_empty());
    assert_eq!(notifier.sent().len(), 1);
    s.skip_in_flight();
}

#[test]
fn connections_s40_a_blip_inside_the_minute_says_nothing() {
    let (mut s, notifier, script) = watching();
    s.exhaustivity(Exhaustivity::Off);
    s.send(A::OnAppear, |_| {});
    s.skip_received();
    script.set_down(&["prod-1"]);
    tick(&mut s);
    tick(&mut s);
    script.set_down(&[]);
    for _ in 0..8 {
        tick(&mut s);
    }
    assert!(notifier.sent().is_empty());
    assert!(s.state().banners.is_empty());
    assert!(s.state().watch.is_empty());
    s.skip_in_flight();
}

#[test]
fn connections_s41_back_is_announced_once() {
    let (mut s, notifier, script) = watching();
    s.exhaustivity(Exhaustivity::Off);
    s.send(A::OnAppear, |_| {});
    s.skip_received();
    script.set_down(&["prod-1"]);
    for _ in 0..6 {
        tick(&mut s);
    }
    assert_eq!(notifier.sent().len(), 1);
    script.set_down(&[]);
    tick(&mut s);
    assert_eq!(
        notifier.sent().last().unwrap(),
        &Notice::new("prod-1 is back", "It answers again.")
    );
    assert_eq!(notifier.sent().len(), 2);
    assert_eq!(s.state().banners.len(), 1);
    assert_eq!(s.state().banners[0].text(), "prod-1 is back");
    for _ in 0..4 {
        tick(&mut s);
    }
    assert_eq!(notifier.sent().len(), 2, "said once");
    // Going down again later is a new story: a minute, then one notice.
    script.set_down(&["prod-1"]);
    for _ in 0..6 {
        tick(&mut s);
    }
    assert_eq!(notifier.sent().len(), 3);
    s.skip_in_flight();
}

#[test]
fn connections_s40_leaving_the_page_stops_the_watch() {
    let (mut s, _, _) = watching();
    s.send(A::OnAppear, |_| {});
    s.receive_where(
        |a| matches!(a, A::Polled(Ok(_), _)),
        |st| {
            st.rows = rows_of(&world());
        },
    );
    s.send(A::OnDisappear, |_| {});
    s.finish();
}
