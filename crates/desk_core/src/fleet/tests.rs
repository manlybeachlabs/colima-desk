// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Fleet runs against the remote fake world (`connections-S33` and on, `docs/test-cases-connections-fleet.md`).

use super::*;
use async_trait::async_trait;
use desk_model::*;
use futures_lite::future::{block_on, yield_now};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn world() -> DeskClients {
    desk_fakes::World::load("remote")
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients()
}

fn target(name: &str) -> FleetTarget {
    // The ids come from the world itself, whatever kind of host the name is.
    let rows = block_on(world().connections.list()).unwrap();
    let row = rows.iter().find(|r| r.connection.name == name).unwrap();
    FleetTarget::of(&row.connection)
}

fn targets(names: &[&str]) -> Vec<FleetTarget> {
    names.iter().map(|n| target(n)).collect()
}

type Events = Arc<Mutex<Vec<FleetEvent>>>;

fn go(
    clients: &DeskClients,
    op: FleetOp,
    names: &[&str],
    limit: usize,
) -> (Vec<(TargetId, TargetState)>, Events) {
    let events: Events = Arc::default();
    let sink = events.clone();
    let request = FleetRequest::new(op, targets(names)).with_limit(limit);
    let results = block_on(run(clients, &request, &CancelToken::new(), &move |e| {
        sink.lock().unwrap().push(e)
    }));
    (results, events)
}

fn state_of<'a>(results: &'a [(TargetId, TargetState)], name: &str) -> &'a TargetState {
    let id = target(name).id;
    &results.iter().find(|(i, _)| *i == id).unwrap().1
}

fn line(results: &[(TargetId, TargetState)], names: &[&str]) -> String {
    let rows: Vec<(&str, &TargetState)> =
        names.iter().map(|n| (*n, state_of(results, n))).collect();
    summarize(rows)
}

#[test]
fn connections_s35_prune_runs_on_each_host_with_its_own_result() {
    let clients = world();
    let names = ["prod-1", "build-box", "lab-tls"];
    let (results, events) = go(&clients, FleetOp::PruneImages { all: false }, &names, 3);
    assert_eq!(results.len(), 3);
    for n in names {
        assert!(
            matches!(state_of(&results, n), TargetState::Done(_)),
            "{n}: {:?}",
            state_of(&results, n)
        );
    }
    // Each target went Waiting, Running, then its result.
    let events = events.lock().unwrap();
    for n in names {
        let id = target(n).id;
        let mine: Vec<&TargetState> = events
            .iter()
            .map(|FleetEvent::State(i, s)| (i, s))
            .filter(|(i, _)| **i == id)
            .map(|(_, s)| s)
            .collect();
        assert_eq!(mine[0], &TargetState::Waiting);
        assert_eq!(mine[1], &TargetState::Running(None));
        assert!(matches!(mine.last().unwrap(), TargetState::Done(_)));
    }
    assert_eq!(line(&results, &names), "3 done");
}

#[test]
fn connections_s36_one_failure_is_named_in_the_summary() {
    let clients = world();
    let names = ["prod-1", "build-box", "lab-tls", "staging-2"];
    let (results, _) = go(&clients, FleetOp::PruneImages { all: false }, &names, 3);
    assert!(matches!(
        state_of(&results, "staging-2"),
        TargetState::Failed(_)
    ));
    assert_eq!(
        line(&results, &names),
        "3 done, 1 failed: staging-2: Connection timed out after 10 s"
    );
}

#[test]
fn connections_s36_summary_words() {
    let failed = |m: &str| TargetState::Failed(DeskError::new(ErrorCode::Timeout, m));
    let rows = [
        ("a", TargetState::Done("x".into())),
        ("b", TargetState::Skipped("y".into())),
        ("c", TargetState::Cancelled),
        ("d", failed("no answer")),
        ("e", failed("refused")),
        ("f", failed("no docker")),
        ("g", failed("boom")),
    ];
    let text = summarize(rows.iter().map(|(n, s)| (*n, s)));
    assert_eq!(
        text,
        "1 done, 1 skipped, 1 cancelled, 4 failed: d: no answer; e: refused; f: no docker; and 1 more"
    );
    assert_eq!(summarize(std::iter::empty()), "Nothing to run");
    let open = [
        TargetState::Done("x".into()),
        TargetState::Running(None),
        TargetState::Waiting,
    ];
    assert_eq!(progress_line(open.iter()), "1 of 3 finished");
}

/// A client that counts how many prunes run together and keeps each one open for a few polls.
struct Counting {
    inner: Arc<dyn Images>,
    now: AtomicUsize,
    max: AtomicUsize,
}

#[async_trait]
impl Images for Counting {
    async fn list(&self, t: &TargetId) -> DeskResult<Vec<ContainerImage>> {
        self.inner.list(t).await
    }
    async fn pull(&self, t: &TargetId, r: &str) -> DeskResult<EventStream<PullProgress>> {
        self.inner.pull(t, r).await
    }
    async fn remove(&self, t: &TargetId, id: &str, force: bool) -> DeskResult<()> {
        self.inner.remove(t, id, force).await
    }
    async fn prune(&self, t: &TargetId, all: bool) -> DeskResult<PruneResult> {
        let now = self.now.fetch_add(1, Ordering::SeqCst) + 1;
        self.max.fetch_max(now, Ordering::SeqCst);
        for _ in 0..4 {
            yield_now().await;
        }
        let r = self.inner.prune(t, all).await;
        self.now.fetch_sub(1, Ordering::SeqCst);
        r
    }
    async fn search(&self, term: &str, limit: usize) -> DeskResult<Vec<HubImage>> {
        self.inner.search(term, limit).await
    }
    async fn tags(&self, repository: &str) -> DeskResult<Vec<HubTag>> {
        self.inner.tags(repository).await
    }
    async fn load(&self, t: &TargetId, file: &Path) -> DeskResult<EventStream<UploadProgress>> {
        self.inner.load(t, file).await
    }
    async fn start_scratch(&self, t: &TargetId, r: &str) -> DeskResult<String> {
        self.inner.start_scratch(t, r).await
    }
    async fn create_scratch(&self, t: &TargetId, r: &str) -> DeskResult<String> {
        self.inner.create_scratch(t, r).await
    }
    async fn remove_scratch(&self, t: &TargetId, id: &str) {
        self.inner.remove_scratch(t, id).await
    }
}

fn counting(clients: &DeskClients) -> (DeskClients, Arc<Counting>) {
    let c = Arc::new(Counting {
        inner: clients.images.clone(),
        now: AtomicUsize::new(0),
        max: AtomicUsize::new(0),
    });
    let mut out = clients.clone();
    out.images = c.clone();
    (out, c)
}

#[test]
fn connections_s35_no_more_than_the_limit_run_together() {
    let names = ["prod-1", "build-box", "lab-tls", "staging-2"];
    for (limit, expect) in [(1, 1), (2, 2), (3, 3), (10, 4)] {
        let (clients, counter) = counting(&world());
        let (results, _) = go(&clients, FleetOp::PruneImages { all: false }, &names, limit);
        assert_eq!(results.len(), 4);
        assert_eq!(
            counter.max.load(Ordering::SeqCst),
            // staging-2 fails before it reaches the counted call? it does not: the call is counted first.
            expect,
            "limit {limit}"
        );
    }
}

#[test]
fn connections_s37_cancel_stops_what_runs_and_what_waits() {
    let (clients, _) = counting(&world());
    let names = ["prod-1", "build-box", "lab-tls"];
    let cancel = CancelToken::new();
    let seen = cancel.clone();
    let request =
        FleetRequest::new(FleetOp::PruneImages { all: false }, targets(&names)).with_limit(1);
    let first = target("prod-1").id;
    let results = block_on(run(&clients, &request, &cancel, &move |e| {
        // The first target starts: press Cancel.
        if matches!(&e, FleetEvent::State(i, TargetState::Running(None)) if *i == first) {
            seen.cancel();
        }
    }));
    assert!(cancel.is_cancelled());
    for n in names {
        assert_eq!(state_of(&results, n), &TargetState::Cancelled, "{n}");
    }
    assert_eq!(line(&results, &names), "3 cancelled");
}

#[test]
fn connections_s35_pull_reports_progress_lines_then_done() {
    let clients = world();
    let (results, events) = go(
        &clients,
        FleetOp::PullImage {
            reference: "nginx:1.27".into(),
        },
        &["prod-1", "build-box"],
        2,
    );
    for n in ["prod-1", "build-box"] {
        assert_eq!(
            state_of(&results, n),
            &TargetState::Done("Pulled nginx:1.27".into())
        );
    }
    let lines = events
        .lock()
        .unwrap()
        .iter()
        .filter(|FleetEvent::State(_, s)| matches!(s, TargetState::Running(Some(_))))
        .count();
    assert!(lines >= 2, "progress lines: {lines}");
}

#[test]
fn connections_s35_restart_by_label_and_by_name() {
    let clients = world();
    let (results, _) = go(
        &clients,
        FleetOp::RestartContainers {
            selector: ContainerSelector::parse_label("com.docker.compose.project=api"),
        },
        &["prod-1", "build-box"],
        2,
    );
    match state_of(&results, "prod-1") {
        TargetState::Done(text) => assert!(text.starts_with("Restarted "), "{text}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        state_of(&results, "build-box"),
        &TargetState::Done("No container matches".into())
    );
    let (results, _) = go(
        &clients,
        FleetOp::RestartContainers {
            selector: ContainerSelector::parse_names("runner-1, lab-db"),
        },
        &["build-box", "lab-tls"],
        2,
    );
    assert_eq!(
        state_of(&results, "build-box"),
        &TargetState::Done("Restarted 1 container".into())
    );
    assert_eq!(
        state_of(&results, "lab-tls"),
        &TargetState::Done("Restarted 1 container".into())
    );
}

#[test]
fn connections_s35_check_says_what_each_connection_answers() {
    let clients = world();
    let names = ["prod-1", "staging-2", "eks-staging"];
    let (results, _) = go(&clients, FleetOp::CheckConnections, &names, 3);
    match state_of(&results, "prod-1") {
        TargetState::Done(text) => assert!(text.starts_with("Reachable · "), "{text}"),
        other => panic!("{other:?}"),
    }
    assert!(
        matches!(state_of(&results, "eks-staging"), TargetState::Done(t) if t.contains("Kubernetes"))
    );
    assert!(matches!(
        state_of(&results, "staging-2"),
        TargetState::Failed(_)
    ));
}

#[test]
fn connections_s39_a_cluster_is_skipped_by_image_and_container_actions() {
    let clients = world();
    let names = ["prod-1", "eks-staging"];
    let (results, _) = go(&clients, FleetOp::PruneImages { all: true }, &names, 2);
    assert!(matches!(state_of(&results, "prod-1"), TargetState::Done(_)));
    assert!(matches!(
        state_of(&results, "eks-staging"),
        TargetState::Skipped(_)
    ));
    assert_eq!(line(&results, &names), "1 done, 1 skipped");
}

#[test]
fn connections_s35_selectors_read_what_a_person_types() {
    assert_eq!(
        ContainerSelector::parse_names(" web, db  cache "),
        ContainerSelector::Names(vec!["web".into(), "db".into(), "cache".into()])
    );
    assert_eq!(
        ContainerSelector::parse_label("tier = front"),
        ContainerSelector::Label {
            key: "tier".into(),
            value: Some("front".into())
        }
    );
    assert!(ContainerSelector::parse_names("  ").is_empty());
    assert!(ContainerSelector::parse_label("").is_empty());
    assert_eq!(
        FleetOp::PruneImages { all: false }.question("prod-1"),
        "Prune images on prod-1?"
    );
}
