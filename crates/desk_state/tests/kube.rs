// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Kubernetes pages' reducer (`desk_state::kube`), tested as the Swift `KubernetesFeature` is (`Tests/FeatureKubernetesTests`):
//! `TcaStore`, the fake worlds, a test clock. The case ids are in `docs/test-cases-kubernetes.md`.

use desk_model::*;
use desk_state::kube::*;
use desk_state::{
    AlertState, ButtonRole, Deps, Exhaustivity, Page, PresentationAction, Presents, RecordingHost,
    Shared, TcaStore,
};
use std::collections::BTreeMap;
use std::time::Duration;

type Store = TcaStore<KubeState, KubeAction>;

fn world(name: &str) -> DeskClients {
    desk_fakes::World::load(name)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients()
}

/// The date of the fake world: 2026-12-01 09:00 UTC.
fn date() -> std::sync::Arc<dyn desk_state::DateClient> {
    std::sync::Arc::new(desk_state::ConstantDate(
        std::time::UNIX_EPOCH + Duration::from_secs(1_796_115_600),
    ))
}

fn colima() -> TargetId {
    TargetId::colima("default")
}

fn context(name: &str) -> TargetId {
    TargetId::kube(DEFAULT_KUBECONFIG, name)
}

/// A store of the page on `world` and `target`, exhaustive as the Swift tests are: every change of state is stated, every action an effect
/// sends is received, nothing is left at the end. Only the long preamble of the error and remote worlds turns it off (see `appear`).
fn store(world_name: &str, target: TargetId, section: Section) -> Store {
    store_dated(world_name, target, section, date())
}

/// The date the page reads, set by the test (a clock that moves on).
struct SettableDate(std::sync::Mutex<std::time::SystemTime>);

impl desk_state::DateClient for SettableDate {
    fn now(&self) -> std::time::SystemTime {
        *self.0.lock().unwrap()
    }
}

fn store_dated(
    world_name: &str,
    target: TargetId,
    section: Section,
    date: std::sync::Arc<dyn desk_state::DateClient>,
) -> Store {
    let mut state = KubeState::new(Shared::new(Some(target)), section);
    // Each test has a memory of its own: the namespaces are kept per cluster for the run of the app.
    state.namespace_memory = Shared::new(BTreeMap::new());
    let recorder = RecordingHost::new();
    HOST.with(|h| *h.borrow_mut() = recorder.clone());
    let deps = Deps::test()
        .with_clients(world(world_name))
        .with_test_clock()
        .with_date(date)
        .with_host(std::sync::Arc::new(recorder))
        .with_navigator(Default::default());
    TcaStore::with_reducer(state, reducer(), deps)
}

thread_local! {
    /// The host of this test's store: the links it opened are read from here (a test runs on one thread).
    static HOST: std::cell::RefCell<RecordingHost> = std::cell::RefCell::new(RecordingHost::new());
}

fn host() -> RecordingHost {
    HOST.with(|h| h.borrow().clone())
}

/// The cluster of a Colima machine called `default`.
fn colima_cluster() -> Cluster {
    Cluster {
        target: context("colima"),
        name: "default".into(),
        machine: Some(colima()),
    }
}

/// What one load brings back, read from the same fake world the page reads (the oracle of a `Loaded`).
fn read_cluster(store: &Store, cluster: &TargetId) -> Result<Snapshot, DeskError> {
    let deps = store.deps();
    let k = &deps.clients.kube;
    futures_lite::future::block_on(async {
        Ok(Snapshot {
            namespaces: k.namespaces(cluster).await?,
            pods: k.pods(cluster, None).await?,
            services: k.services(cluster, None).await?,
            forwards: k
                .port_forwards()
                .await?
                .into_iter()
                .filter(|f| &f.target == cluster)
                .collect(),
            now: Timestamp::from(deps.date.now()),
        })
    })
}

/// What `Loaded(Ok(snapshot))` does to the state of a page that was loading (no namespace kept, nothing selected).
fn took(st: &mut KubeState, snapshot: &Snapshot) {
    st.load = Load::Loaded;
    st.now = snapshot.now;
    st.namespaces = snapshot.namespaces.clone();
    st.pods = snapshot.pods.clone();
    st.services = snapshot.services.clone();
    st.forwards = snapshot.forwards.clone();
}

fn appear_exact(store: &mut Store, cluster: Cluster) {
    appear_exact_in(store, cluster, None)
}

/// The same, for a page that remembers a namespace for the cluster: the load restores it (S50).
fn appear_exact_in(store: &mut Store, cluster: Cluster, namespace: Option<&str>) {
    let target = store.state().target.get();
    store.send(KubeAction::OnAppear, |_| {});
    let resolved = cluster.clone();
    store.receive(
        KubeAction::Resolved {
            target,
            result: Ok(Resolution::Cluster(cluster.clone())),
        },
        move |st| {
            st.cluster = ClusterState::Ready(resolved);
            st.load = Load::Loading;
        },
    );
    let result = read_cluster(store, &cluster.target);
    let machine_stopped = matches!(&result, Err(e) if e.code == ErrorCode::MachineNotRunning);
    let namespace = namespace.map(str::to_string);
    store.receive(
        KubeAction::Loaded {
            cluster: cluster.target.clone(),
            result: result.clone(),
        },
        move |st| {
            after_load(st, &result);
            if result.is_ok() {
                st.namespace = namespace;
            }
        },
    );
    // A stopped machine: the page asks the machine's status (it may still be stopping).
    if machine_stopped {
        let status = futures_lite::future::block_on(
            store
                .deps()
                .clients
                .machines
                .details(cluster.machine.as_ref().expect("a machine of its own")),
        )
        .ok()
        .map(|m| m.status);
        store.receive(KubeAction::MachineStatusChecked(status), |_| {});
    }
}

/// What `Loaded(result)` does to a page that was loading.
fn after_load(st: &mut KubeState, result: &Result<Snapshot, DeskError>) {
    match result {
        Ok(snapshot) => took(st, snapshot),
        // Kubernetes is off, or the login expired: the lists are empty and the page says why.
        Err(e) if e.code == ErrorCode::KubernetesOff => st.load = Load::Off,
        Err(e) => st.load = Load::Failed(e.clone()),
    }
}

/// `OnAppear` on a Docker host: there is no cluster to read (S51).
fn appear_no_cluster(store: &mut Store, name: &str) {
    let target = store.state().target.get();
    store.send(KubeAction::OnAppear, |_| {});
    let target_name = name.to_string();
    store.receive(
        KubeAction::Resolved {
            target,
            result: Ok(Resolution::NoCluster {
                target_name: target_name.clone(),
            }),
        },
        move |st| st.cluster = ClusterState::NoCluster { target_name },
    );
}

/// `OnDisappear`: the detail's tabs, the toast and a load in progress are dropped; every running effect is cancelled.
fn leave(store: &mut Store) {
    let loading = store.state().load == Load::Loading;
    store.send(KubeAction::OnDisappear, move |st| {
        st.logs = None;
        st.pod_tab = PodTab::Info;
        st.terminal = None;
        st.pod_stats = None;
        st.toast = None;
        if loading {
            st.load = Load::Idle;
        }
    });
}

fn on() -> Store {
    let mut s = store("k8s-on", colima(), Section::Pods);
    appear_exact(&mut s, colima_cluster());
    s
}

/// `SetNamespace(Some(ns))` on the Colima cluster: the filter, and the choice kept for the cluster (S50).
fn chose(st: &mut KubeState, ns: &str) {
    st.namespace = Some(ns.into());
    st.namespace_memory = Shared::new(BTreeMap::from([(
        "kube/colima".to_string(),
        ns.to_string(),
    )]));
}

/// `SetNamespace(None)`: All namespaces, and the kept choice forgotten.
fn chose_all(st: &mut KubeState) {
    st.namespace = None;
    st.namespace_memory = Shared::new(BTreeMap::new());
}

/// `SelectPod(Some(id))` on a page that had nothing selected.
fn selected(st: &mut KubeState, id: &str) {
    st.selected_pod = Some(id.to_string());
}

/// The Logs tab just opened on a pod: empty, waiting for the stream.
fn logs_opened(st: &mut KubeState, id: &str) {
    st.pod_tab = PodTab::Logs;
    st.logs = Some(desk_state::kube::Logs {
        pod_id: id.to_string(),
        lines: vec![],
        error: None,
        ended: false,
    });
}

/// What the pod's log stream will say: the same fake stream, read to its end (the oracle of the `LogLine`s).
fn logs_of(store: &Store, pod_name: &str) -> Vec<LogLine> {
    let pod = store
        .state()
        .pods
        .iter()
        .find(|p| p.name == pod_name)
        .expect("the pod")
        .clone();
    let cluster = store.state().cluster().expect("a cluster").target.clone();
    let deps = store.deps();
    futures_lite::future::block_on(async {
        let rx = deps
            .clients
            .logs
            .pod(
                &cluster,
                &pod.namespace,
                &pod.name,
                None,
                Some(LOGS_TAIL),
                false,
            )
            .await
            .expect("the stream opens");
        let mut lines = vec![];
        while let Ok(Ok(line)) = rx.recv().await {
            lines.push(line);
        }
        lines
    })
}

/// Every line of the stream arrives as a `LogLine` (in order), then `LogsEnded`.
fn receive_logs(store: &mut Store, pod_id: &str, lines: Vec<LogLine>) {
    assert!(!lines.is_empty(), "the fake pod prints something");
    for line in lines {
        store.receive(KubeAction::LogLine(line.clone()), move |st| {
            st.logs.as_mut().unwrap().lines.push(line)
        });
    }
    store.receive(KubeAction::LogsEnded(pod_id.to_string()), |st| {
        st.logs.as_mut().unwrap().ended = true
    });
}

/// The question `DeleteTapped` asks (S08): it names the pod and the cluster.
fn delete_question(
    pod_name: &str,
    pod_id: &str,
    cluster: &str,
) -> Presents<AlertState<AlertAction>> {
    Presents::some(
        AlertState::new(format!("Delete pod {pod_name}?"))
            .message(format!(
                "The pod is removed from {cluster}. Its controller may start a new one."
            ))
            .button("Cancel", ButtonRole::Cancel, None)
            .button(
                "Delete",
                ButtonRole::Destructive,
                Some(AlertAction::ConfirmDelete(pod_id.to_string())),
            ),
    )
}

/// The port-forwards the fake world has now (the oracle of `Forwarded`).
fn live_forwards(store: &Store) -> Vec<PortForward> {
    futures_lite::future::block_on(store.deps().clients.kube.port_forwards())
        .expect("the world answers")
}

/// The notice before Kubernetes turns on or off (S42).
fn turn_notice(machine: &str, turning_on: bool) -> Presents<AlertState<AlertAction>> {
    let (title, message, confirm) = words::notice(machine, turning_on);
    Presents::some(
        AlertState::new(title)
            .message(message)
            .button("Cancel", ButtonRole::Cancel, None)
            .button(confirm, ButtonRole::Default, Some(AlertAction::ConfirmTurn)),
    )
}

/// Open on `default/web`: the forward is made, the toast says so and the browser is asked for. Returns the forward.
fn open_web(store: &mut Store) -> PortForward {
    store.send(
        KubeAction::OpenService {
            id: "default/web".into(),
            port: None,
        },
        |st| st.opening = Some("default/web".into()),
    );
    let forward = live_forwards(store).pop().expect("the world forwarded");
    let shown = forward.clone();
    store.receive(KubeAction::Forwarded(Ok(forward.clone())), move |st| {
        st.toast = Some(format!(
            "Forwarding localhost:{} to {}:{}",
            shown.local_port, shown.service, shown.remote_port
        ));
        st.forwards.push(shown);
    });
    assert_eq!(
        host().opened().last(),
        Some(&format!("http://localhost:{}", forward.local_port))
    );
    forward
}

fn pod_id(store: &Store, name: &str) -> String {
    store
        .state()
        .pods
        .iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("no pod {name}"))
        .id()
}

/// The toast shows for `TOAST_FOR` (3 s) on the test clock. The page's clock ticks every 2 s meanwhile: the `Tick` comes first (the toast
/// was shown after the last tick), it reads the date and the forwards (nothing changed), then the toast is dismissed.
fn dismiss_toast(store: &mut Store) {
    store.advance(Duration::from_secs(3));
    tick(store, false);
    store.receive(KubeAction::DismissToast, |st| st.toast = None);
    tick_answers(store);
}

/// A `Tick` (on a loaded page it reads the date and the forwards; the `Now` and `ForwardsChecked` answers are `tick_answers`).
fn tick(store: &mut Store, answers: bool) {
    store.receive(KubeAction::Tick, |_| {});
    if answers {
        tick_answers(store);
    }
}

/// The answers of a `Tick` of a loaded page: the date, and the forwards that are still live (a list that did not change).
fn tick_answers(store: &mut Store) {
    if store.state().load != Load::Loaded {
        return;
    }
    let now = Timestamp::from(store.deps().date.now());
    store.receive(KubeAction::Now(now), move |st| st.now = now);
    let forwards = store.state().forwards.clone();
    store.receive(KubeAction::ForwardsChecked(forwards), |_| {});
}

#[test]
fn kubernetes_s01_pods_list_shows_status_restarts_and_age() {
    let mut s = on();
    assert_eq!(s.state().load, Load::Loaded);
    assert_eq!(s.state().pods.len(), 10);
    let crash = s
        .state()
        .pods
        .iter()
        .find(|p| p.name.starts_with("api-"))
        .unwrap()
        .clone();
    let status = status_of(&crash);
    assert_eq!(
        (status.shape, status.word.as_str()),
        (PodShape::Triangle, "CrashLoopBackOff")
    );
    assert_eq!(crash.restarts, 4);
    let web = s
        .state()
        .pods
        .iter()
        .find(|p| p.name.starts_with("web-"))
        .unwrap()
        .clone();
    assert_eq!(status_of(&web).word, "Running");
    let later =
        Timestamp::from(std::time::SystemTime::from(web.created) + Duration::from_secs(86_400));
    assert_eq!(age(web.created, later), "1d");
    assert_eq!(age(web.created, web.created), "0s");
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s02_the_title_row_counts_what_is_shown() {
    let mut s = on();
    assert_eq!(s.state().subtitle(), "Pods · 10 in all namespaces");
    s.send(KubeAction::SetNamespace(Some("kube-system".into())), |st| {
        chose(st, "kube-system")
    });
    assert_eq!(s.state().subtitle(), "Pods · 6 in kube-system");
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s03_the_namespace_filter_narrows_pods_and_services() {
    let mut s = on();
    s.send(KubeAction::SetNamespace(Some("default".into())), |st| {
        chose(st, "default")
    });
    assert_eq!(s.state().visible_pods().len(), 4);
    assert!(s
        .state()
        .visible_pods()
        .iter()
        .all(|p| p.namespace == "default"));
    assert_eq!(s.state().visible_services().len(), 4);
    assert!(s
        .state()
        .visible_services()
        .iter()
        .all(|v| v.namespace == "default"));
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s04_all_namespaces_shows_everything_again() {
    let mut s = on();
    s.send(KubeAction::SetNamespace(Some("default".into())), |st| {
        chose(st, "default")
    });
    s.send(KubeAction::SetNamespace(None), chose_all);
    assert_eq!(s.state().visible_pods().len(), 10);
    assert_eq!(s.state().namespace, None);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s05_selecting_a_pod_shows_details_and_again_clears() {
    let mut s = on();
    let id = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        st.selected_pod = Some(id.clone())
    });
    assert_eq!(s.state().pod_detail().unwrap().name, "redis-0");
    s.send(KubeAction::SelectPod(Some(id)), |st| st.selected_pod = None);
    assert!(s.state().pod_detail().is_none());
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s06_logs_stream_into_the_logs_tab() {
    let mut s = on();
    let id = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    let lines = logs_of(&s, "redis-0");
    s.send(KubeAction::SetPodTab(PodTab::Logs), |st| {
        logs_opened(st, &id)
    });
    receive_logs(&mut s, &id, lines);
    assert!(!s.state().logs.as_ref().unwrap().lines.is_empty());
    assert_eq!(s.state().pod_tab, PodTab::Logs);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s07_leaving_the_logs_stops_the_stream_and_clears_the_lines() {
    let mut s = on();
    let id = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    let lines = logs_of(&s, "redis-0");
    s.send(KubeAction::SetPodTab(PodTab::Logs), |st| {
        logs_opened(st, &id)
    });
    receive_logs(&mut s, &id, lines.clone());
    s.send(KubeAction::SetPodTab(PodTab::Info), |st| {
        st.logs = None;
        st.pod_tab = PodTab::Info;
    });
    assert!(s.state().logs.is_none());
    // Another pod clears it too.
    s.send(KubeAction::SetPodTab(PodTab::Logs), |st| {
        logs_opened(st, &id)
    });
    receive_logs(&mut s, &id, lines);
    let web = pod_id(&s, "web-7d4b9c8f6d-2xkqj");
    s.send(KubeAction::SelectPod(Some(web.clone())), |st| {
        selected(st, &web);
        st.logs = None;
        st.pod_tab = PodTab::Info;
    });
    assert!(s.state().logs.is_none());
    assert_eq!(s.state().pod_tab, PodTab::Info);
    leave(&mut s);
    s.finish();
}

fn delete_store() -> (Store, String) {
    let mut s = on();
    let id = pod_id(&s, "web-7d4b9c8f6d-2xkqj");
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    (s, id)
}

#[test]
fn kubernetes_s08_delete_asks_first_naming_the_pod_and_the_cluster() {
    let (mut s, id) = delete_store();
    s.send(KubeAction::DeleteTapped, |st| {
        st.alert = delete_question("web-7d4b9c8f6d-2xkqj", &id, "default")
    });
    let alert = s.state().alert.as_ref().expect("the question").clone();
    assert_eq!(alert.title, "Delete pod web-7d4b9c8f6d-2xkqj?");
    assert!(
        alert.message.as_deref().unwrap().contains("default"),
        "names the cluster"
    );
    assert_eq!(s.state().pods.len(), 10, "nothing is deleted yet");
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s09_confirming_deletes_the_pod_and_reads_the_cluster_again() {
    let (mut s, id) = delete_store();
    s.send(KubeAction::DeleteTapped, |st| {
        st.alert = delete_question("web-7d4b9c8f6d-2xkqj", &id, "default")
    });
    s.send(
        KubeAction::Alert(PresentationAction::Presented(AlertAction::ConfirmDelete(
            id.clone(),
        ))),
        |st| st.alert = Presents::none(),
    );
    s.receive(
        KubeAction::Deleted(id.clone(), Ok("web-7d4b9c8f6d-2xkqj".into())),
        |st| {
            st.pods.retain(|p| p.id() != id);
            st.selected_pod = None;
            st.toast = Some("Deleted pod web-7d4b9c8f6d-2xkqj".into());
        },
    );
    assert!(!s.state().alert.is_presented());
    assert_eq!(
        s.state().toast.as_deref(),
        Some("Deleted pod web-7d4b9c8f6d-2xkqj")
    );
    assert!(s.state().selected_pod.is_none());
    s.receive(KubeAction::ReloadQuietly, |_| {});
    let snapshot = read_cluster(&s, &colima_cluster().target).expect("the world answers");
    s.receive(
        KubeAction::Loaded {
            cluster: colima_cluster().target,
            result: Ok(snapshot.clone()),
        },
        move |st| took(st, &snapshot),
    );
    // The replacement its controller made shows (a new suffix for a ReplicaSet's pod).
    assert!(s
        .state()
        .pods
        .iter()
        .any(|p| p.name.starts_with("web-7d4b9c8f6d-") && p.name != "web-7d4b9c8f6d-2xkqj"));
    dismiss_toast(&mut s);
    assert_eq!(s.state().toast, None);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s10_cancel_keeps_the_pod() {
    let (mut s, id) = delete_store();
    s.send(KubeAction::DeleteTapped, |st| {
        st.alert = delete_question("web-7d4b9c8f6d-2xkqj", &id, "default")
    });
    s.send(KubeAction::Alert(PresentationAction::Dismiss), |st| {
        st.alert = Presents::none()
    });
    assert!(!s.state().alert.is_presented());
    assert!(s.state().pods.iter().any(|p| p.id() == id));
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s11_a_failed_delete_says_why_in_a_toast() {
    let mut s = on();
    s.send(
        KubeAction::Deleted(
            "default/web".into(),
            Err(DeskError::new(
                ErrorCode::CommandFailed,
                "pods \"web\" not found",
            )),
        ),
        |st| st.toast = Some("Couldn't delete the pod: it is already gone. Press Refresh.".into()),
    );
    assert!(s.state().toast.as_deref().unwrap().contains("already gone"));
    dismiss_toast(&mut s);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s12_services_show_type_cluster_ip_and_ports() {
    let mut s = on();
    let web = s
        .state()
        .services
        .iter()
        .find(|v| v.name == "web")
        .unwrap()
        .clone();
    assert_eq!(ports_of(&web), "80:30080/TCP");
    assert_eq!(web.kind, "NodePort");
    assert_eq!(
        cluster_ip_of(&web),
        web.cluster_ip.clone().unwrap_or_else(|| "None".into())
    );
    let dns = s
        .state()
        .services
        .iter()
        .find(|v| v.name == "kube-dns")
        .unwrap()
        .clone();
    assert_eq!(ports_of(&dns), "53/UDP, 53/TCP");
    leave(&mut s);
    s.finish();
}

fn services_store() -> Store {
    let mut s = store("k8s-on", colima(), Section::Services);
    appear_exact(&mut s, colima_cluster());
    s
}

#[test]
fn kubernetes_s13_open_forwards_a_port_and_opens_the_browser() {
    let mut s = services_store();
    s.send(
        KubeAction::OpenService {
            id: "default/web".into(),
            port: None,
        },
        |st| st.opening = Some("default/web".into()),
    );
    let forward = live_forwards(&s).pop().expect("the world forwarded");
    let shown = forward.clone();
    s.receive(KubeAction::Forwarded(Ok(forward.clone())), move |st| {
        st.toast = Some(format!(
            "Forwarding localhost:{} to {}:{}",
            shown.local_port, shown.service, shown.remote_port
        ));
        st.forwards.push(shown);
    });
    let forward = s.state().forwards[0].clone();
    assert_eq!((forward.service.as_str(), forward.remote_port), ("web", 80));
    assert_eq!(
        s.state().toast,
        Some(format!(
            "Forwarding localhost:{} to web:80",
            forward.local_port
        ))
    );
    assert_eq!(
        host().opened().last(),
        Some(&format!("http://localhost:{}", forward.local_port))
    );
    dismiss_toast(&mut s);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s14_open_again_reuses_the_forward() {
    let mut s = services_store();
    let forward = open_web(&mut s);
    s.send(
        KubeAction::OpenService {
            id: "default/web".into(),
            port: None,
        },
        |_| {},
    );
    assert_eq!(
        host().opened().last(),
        Some(&format!("http://localhost:{}", forward.local_port))
    );
    assert_eq!(s.state().forwards.len(), 1, "no second forward");
    dismiss_toast(&mut s);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s15_a_service_without_a_selector_or_a_tcp_port_cannot_open() {
    let mut s = services_store();
    let kubernetes = s
        .state()
        .services
        .iter()
        .find(|v| v.name == "kubernetes")
        .unwrap()
        .clone();
    assert!(cannot_open(&kubernetes).unwrap().contains("no selector"));
    assert_eq!(open_port_of(&kubernetes), None);
    s.send(
        KubeAction::OpenService {
            id: "default/kubernetes".into(),
            port: None,
        },
        |st| st.toast = cannot_open(&kubernetes),
    );
    assert!(s.state().forwards.is_empty());
    assert!(s.state().toast.as_deref().unwrap().contains("no selector"));
    dismiss_toast(&mut s);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s16_kubernetes_off_names_the_machine_and_offers_turn_on() {
    let mut s = store("busy-20", colima(), Section::Pods);
    appear_exact(&mut s, colima_cluster());
    assert_eq!(s.state().load, Load::Off);
    assert_eq!(s.state().problem(), Some(Problem::Off));
    assert_eq!(words::off_title("default"), "Kubernetes is off for default");
    assert!(words::off_line("default").starts_with("Kubernetes runs inside a Colima machine"));
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s17_machine_settings_opens_the_edit_sheet_with_kubernetes_on() {
    let mut s = store("busy-20", colima(), Section::Pods);
    appear_exact(&mut s, colima_cluster());
    s.send(KubeAction::EnableTapped, |_| {});
    s.advance(Duration::from_millis(1));
    let opened = s.deps().navigator.opened();
    assert_eq!(opened.len(), 1);
    assert_eq!(
        opened[0].selection.as_deref(),
        Some("edit/default?kubernetes=on")
    );
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s18_an_error_shows_and_try_again_reads_again() {
    let mut s = store("error", colima(), Section::Pods);
    // The world fails every call (the connections too): the page has an error, never a blank.
    let error = futures_lite::future::block_on(s.deps().clients.connections.list())
        .expect_err("the error world fails");
    s.send(KubeAction::OnAppear, |_| {});
    let failed = error.clone();
    s.receive(
        KubeAction::Resolved {
            target: Some(colima()),
            result: Err(error.clone()),
        },
        move |st| st.load = Load::Failed(failed),
    );
    let failed = matches!(s.state().load, Load::Failed(_));
    assert!(failed, "{:?}", s.state().load);
    // Try Again resolves again (the loading screen shows while it asks), and the world still fails.
    s.send(KubeAction::Reload, |st| st.load = Load::Idle);
    let failed = error.clone();
    s.receive(
        KubeAction::Resolved {
            target: Some(colima()),
            result: Err(error),
        },
        move |st| st.load = Load::Failed(failed),
    );
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s19_a_changed_target_resets_filter_and_selection() {
    let mut s = on();
    s.send(KubeAction::SetNamespace(Some("default".into())), |st| {
        chose(st, "default")
    });
    let redis = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(redis.clone())), |st| {
        selected(st, &redis)
    });
    s.send(KubeAction::TargetChanged(Some(colima())), |st| {
        st.namespace = None;
        st.selected_pod = None;
        st.pods.clear();
        st.services.clear();
        st.namespaces.clear();
        st.cluster = ClusterState::Unknown;
        st.load = Load::Idle;
    });
    assert_eq!(s.state().namespace, None);
    assert!(s.state().selected_pod.is_none());
    assert!(s.state().pods.is_empty());
    s.receive(
        KubeAction::Resolved {
            target: Some(colima()),
            result: Ok(Resolution::Cluster(colima_cluster())),
        },
        |st| {
            st.cluster = ClusterState::Ready(colima_cluster());
            st.load = Load::Loading;
        },
    );
    let snapshot = read_cluster(&s, &colima_cluster().target).expect("the world answers");
    // The same cluster again: the namespace kept for it (S50) comes back with the lists.
    s.receive(
        KubeAction::Loaded {
            cluster: colima_cluster().target,
            result: Ok(snapshot.clone()),
        },
        move |st| {
            took(st, &snapshot);
            st.namespace = Some("default".into());
        },
    );
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s21_an_answer_for_a_cluster_that_was_left_never_shows() {
    let mut s = on();
    let before = s.state().pods.clone();
    s.send(
        KubeAction::Loaded {
            cluster: context("somewhere-else"),
            result: Ok(Snapshot {
                namespaces: vec![],
                pods: vec![],
                services: vec![],
                forwards: vec![],
                now: s.state().now,
            }),
        },
        |_| {},
    );
    assert_eq!(s.state().pods, before);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s26_a_namespace_change_clears_every_hidden_selection() {
    let mut s = on();
    let coredns = pod_id(&s, "coredns-ccb96694c-7xk2p");
    s.send(KubeAction::SelectPod(Some(coredns.clone())), |st| {
        selected(st, &coredns)
    });
    s.send(
        KubeAction::SelectService(Some("kube-system/traefik".into())),
        |st| st.selected_service = Some("kube-system/traefik".into()),
    );
    s.send(KubeAction::SetNamespace(Some("default".into())), |st| {
        chose(st, "default");
        st.selected_pod = None;
        st.selected_service = None;
    });
    assert!(s.state().selected_pod.is_none() && s.state().selected_service.is_none());
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s31_a_restarted_pod_has_previous_logs() {
    let mut s = on();
    let crash = s
        .state()
        .pods
        .iter()
        .find(|p| p.restarts > 0)
        .unwrap()
        .clone();
    let id = crash.id();
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    let lines = logs_of(&s, &crash.name);
    s.send(KubeAction::SetPodTab(PodTab::Logs), |st| {
        logs_opened(st, &id)
    });
    receive_logs(&mut s, &id, lines.clone());
    // The Previous container toggle asks the stream again.
    s.send(KubeAction::SetPreviousLogs(true), |st| {
        st.previous_logs = true;
        logs_opened(st, &id);
    });
    assert!(s.state().previous_logs);
    receive_logs(&mut s, &id, lines);
    // Another pod unticks it.
    let redis = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(redis.clone())), |st| {
        selected(st, &redis);
        st.previous_logs = false;
        st.logs = None;
        st.pod_tab = PodTab::Info;
    });
    assert!(!s.state().previous_logs);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s32_open_on_a_tls_port_uses_https() {
    assert_eq!(url_of(5000, 443), "https://localhost:5000");
    assert_eq!(url_of(5000, 8443), "https://localhost:5000");
    assert_eq!(url_of(5000, 80), "http://localhost:5000");
}

#[test]
fn kubernetes_s33_a_forward_can_be_stopped() {
    let mut s = services_store();
    let forward = open_web(&mut s);
    let id = forward.id.clone();
    s.send(KubeAction::StopForward(id.clone()), |_| {});
    s.receive(KubeAction::ForwardStopped(id.clone(), Ok(())), |st| {
        st.forwards.retain(|f| f.id != id);
        st.toast = Some("Stopped forwarding".into());
    });
    assert!(s.state().forwards.is_empty());
    assert_eq!(s.state().toast.as_deref(), Some("Stopped forwarding"));
    dismiss_toast(&mut s);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s38_turn_on_asks_then_edits_the_machine_and_reads_the_cluster() {
    let mut s = store("busy-20", colima(), Section::Pods);
    appear_exact(&mut s, colima_cluster());
    assert_eq!(s.state().load, Load::Off);
    s.send(KubeAction::TurnOnTapped, |st| {
        st.alert = turn_notice("default", true)
    });
    let alert = s.state().alert.as_ref().unwrap().clone();
    assert_eq!(alert.title, "Turn on Kubernetes for default?");
    // Cancel changes nothing.
    s.send(KubeAction::Alert(PresentationAction::Dismiss), |st| {
        st.alert = Presents::none()
    });
    assert_eq!(s.state().turn_on, None);
    s.send(KubeAction::TurnOnTapped, |st| {
        st.alert = turn_notice("default", true)
    });
    s.send(
        KubeAction::Alert(PresentationAction::Presented(AlertAction::ConfirmTurn)),
        |st| {
            st.alert = Presents::none();
            st.turn_on = Some(TurnOn::Running);
        },
    );
    assert_eq!(s.state().turn_on, Some(TurnOn::Running));
    s.receive(KubeAction::TurnFinished(None), |st| {
        st.turn_on = Some(TurnOn::Reading)
    });
    assert_eq!(s.state().turn_on, Some(TurnOn::Reading));
    let snapshot = read_cluster(&s, &colima_cluster().target).expect("the cluster answers now");
    s.receive(
        KubeAction::Loaded {
            cluster: colima_cluster().target,
            result: Ok(snapshot.clone()),
        },
        move |st| {
            took(st, &snapshot);
            st.turn_on = None;
            st.toast = Some("Kubernetes is on for default".into());
        },
    );
    assert_eq!(s.state().turn_on, None);
    assert_eq!(s.state().load, Load::Loaded);
    assert_eq!(
        s.state().toast.as_deref(),
        Some("Kubernetes is on for default")
    );
    dismiss_toast(&mut s);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s39_sort_and_filter_the_pods() {
    let mut s = on();
    s.send(KubeAction::SetPodSort(PodSort::Status), |st| {
        st.pod_sort = PodSort::Status
    });
    let first = &s.state().visible_pods()[0];
    assert_eq!(status_of(first).shape, PodShape::Triangle, "problems first");
    s.send(KubeAction::SetPodSort(PodSort::Name), |st| {
        st.pod_sort = PodSort::Name
    });
    assert_eq!(s.state().visible_pods()[0].name, "api-5f6c7b8d9-lm3np");
    let api = pod_id(&s, "api-5f6c7b8d9-lm3np");
    s.send(KubeAction::SelectPod(Some(api.clone())), |st| {
        selected(st, &api)
    });
    s.send(KubeAction::SetPodFilter(PodFilter::Running), |st| {
        st.pod_filter = PodFilter::Running;
        st.selected_pod = None;
    });
    assert!(s
        .state()
        .visible_pods()
        .iter()
        .all(|p| p.phase == "Running"));
    assert!(
        s.state().selected_pod.is_none(),
        "a hidden selected pod is unselected"
    );
    s.send(KubeAction::SetPodFilter(PodFilter::All), |st| {
        st.pod_filter = PodFilter::All
    });
    assert_eq!(s.state().visible_pods().len(), 10);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s41_the_stats_tab_shows_cpu_and_memory() {
    let mut s = on();
    let redis = s
        .state()
        .pods
        .iter()
        .find(|p| p.name == "redis-0")
        .unwrap()
        .clone();
    let id = redis.id();
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    s.send(KubeAction::SetPodTab(PodTab::Stats), |st| {
        st.pod_tab = PodTab::Stats;
        st.pod_stats = Some(PodStats::Loading);
    });
    assert_eq!(s.state().pod_stats, Some(PodStats::Loading));
    let metrics = futures_lite::future::block_on(s.deps().clients.kube.top(
        &colima_cluster().target,
        &redis.namespace,
        &redis.name,
    ));
    let Ok(PodMetrics::Usage {
        cpu_millicores,
        memory_bytes,
    }) = metrics.clone()
    else {
        panic!("the fake world has metrics: {metrics:?}")
    };
    s.receive(
        KubeAction::StatsLoaded {
            pod_id: id,
            result: metrics,
        },
        move |st| {
            st.pod_stats = Some(PodStats::Usage {
                cpu_millicores,
                memory_bytes,
            })
        },
    );
    assert!(matches!(s.state().pod_stats, Some(PodStats::Usage { .. })));
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s42_one_notice_before_kubernetes_turns_on_or_off() {
    let (title, message, confirm) = words::notice("default", false);
    assert_eq!(title, "Turn off Kubernetes for default?");
    assert!(message.contains("its containers stop for about a minute and come back"));
    assert_eq!(confirm, "Turn Off");
    let (_, on_message, on_confirm) = words::notice("default", true);
    assert!(on_message.contains("k3s, about 240 MB"));
    assert_eq!(on_confirm, "Turn On");
    let mut s = on();
    s.send(KubeAction::TurnOffTapped, |st| {
        st.turning_off = true;
        st.alert = turn_notice("default", false);
    });
    assert_eq!(s.state().alert.as_ref().unwrap().title, title);
    s.send(
        KubeAction::Alert(PresentationAction::Presented(AlertAction::ConfirmTurn)),
        |st| {
            st.alert = Presents::none();
            st.turn_on = Some(TurnOn::Running);
        },
    );
    s.receive(KubeAction::TurnFinished(None), |st| {
        st.turn_on = None;
        st.turning_off = false;
        st.pods.clear();
        st.services.clear();
        st.selected_pod = None;
        st.selected_service = None;
        st.load = Load::Off;
        st.toast = Some("Kubernetes is off for default".into());
    });
    assert_eq!(s.state().load, Load::Off);
    assert_eq!(
        s.state().toast.as_deref(),
        Some("Kubernetes is off for default")
    );
    dismiss_toast(&mut s);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s44_a_failed_forward_reads_in_plain_words() {
    let error = DeskError::new(
        ErrorCode::CommandFailed,
        "cannot attach: Service is defined without a selector",
    );
    assert_eq!(
        forward_failure("web", &error),
        "Couldn't open web: it has no pods behind it."
    );
    let mut s = services_store();
    s.send(
        KubeAction::SelectService(Some("default/web".into())),
        |st| st.selected_service = Some("default/web".into()),
    );
    open_web(&mut s);
    s.send(KubeAction::Forwarded(Err(error.clone())), |st| {
        st.open_failure = Some(OpenFailure {
            service_id: "default/web".into(),
            words: "Couldn't open web: it has no pods behind it.".into(),
            details: error.message.clone(),
        });
        st.toast = Some("Couldn't open web: it has no pods behind it.".into());
    });
    let failure = s.state().open_failure.clone().unwrap();
    assert_eq!(
        failure.words,
        "Couldn't open web: it has no pods behind it."
    );
    assert!(
        failure.details.contains("without a selector"),
        "kubectl's words are under Details"
    );
    dismiss_toast(&mut s);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s45_finished_pods_fold_at_the_end_and_the_choice_is_kept() {
    let mut s = on();
    assert_eq!(s.state().finished_pods().len(), 2);
    assert_eq!(s.state().active_pods().len(), 8);
    assert!(!s.state().inactive_shown());
    s.send(KubeAction::InactiveFoldToggled, |st| {
        st.inactive_open = true
    });
    assert!(s.state().inactive_shown());
    let done = s.state().finished_pods()[0].id();
    s.send(KubeAction::SelectPod(Some(done.clone())), |st| {
        selected(st, &done)
    });
    // Folding closes the detail of a finished pod.
    s.send(KubeAction::InactiveFoldToggled, |st| {
        st.inactive_open = false
    });
    s.receive(KubeAction::SelectPod(None), |st| st.selected_pod = None);
    assert!(s.state().selected_pod.is_none());
    assert!(!s.state().inactive_open);
    leave(&mut s);
    s.finish();
}

fn remote(name: &str) -> Store {
    let mut s = store("remote", context(name), Section::Pods);
    appear_exact(&mut s, remote_cluster(name));
    s
}

/// A kubeconfig context's cluster: no machine of its own.
fn remote_cluster(name: &str) -> Cluster {
    Cluster {
        target: context(name),
        name: name.into(),
        machine: None,
    }
}

#[test]
fn case_k8s_52_a_kubeconfig_cluster_lists_and_names_the_cluster() {
    let mut s = remote("eks-staging");
    let cluster = s.state().cluster().unwrap().clone();
    assert_eq!(cluster.name, "eks-staging");
    assert!(!cluster.is_colima());
    assert_eq!(s.state().pods.len(), 6);
    assert_eq!(
        s.state().namespaces,
        vec!["default", "kube-system", "staging"]
    );
    // No Turn Off: the app does not own that cluster.
    s.send(KubeAction::TurnOffTapped, |_| {});
    assert!(!s.state().alert.is_presented());
    // A delete names the cluster.
    let worker = pod_id(&s, "worker-5b7c8d9f6-k2m4n");
    s.send(KubeAction::SelectPod(Some(worker.clone())), |st| {
        selected(st, &worker)
    });
    s.send(KubeAction::DeleteTapped, |st| {
        st.alert = delete_question("worker-5b7c8d9f6-k2m4n", &worker, "eks-staging")
    });
    assert!(s
        .state()
        .alert
        .as_ref()
        .unwrap()
        .message
        .as_deref()
        .unwrap()
        .contains("eks-staging"));
    leave(&mut s);
    s.finish();
}

#[test]
fn case_k8s_53_an_expired_token_says_how_to_sign_in_again() {
    let mut s = remote("gke-prod");
    let Load::Failed(error) = s.state().load.clone() else {
        panic!("expected an error, got {:?}", s.state().load)
    };
    assert_eq!(error.code, ErrorCode::KubeAuthExpired);
    assert_eq!(s.state().problem(), Some(Problem::ExpiredToken));
    assert_eq!(
        words::expired_title("gke-prod"),
        "The login for gke-prod has expired"
    );
    assert!(words::expired_line("gke-prod").contains("aws sso login or gcloud auth login"));
    // Try Again asks again (and the world still says expired).
    s.send(KubeAction::Reload, |st| st.load = Load::Loading);
    s.receive(
        KubeAction::Loaded {
            cluster: context("gke-prod"),
            result: Err(error.clone()),
        },
        move |st| st.load = Load::Failed(error),
    );
    assert_eq!(s.state().problem(), Some(Problem::ExpiredToken));
    leave(&mut s);
    s.finish();
}

#[test]
fn case_k8s_54_no_kubectl_says_what_to_install() {
    let error = DeskError::new(ErrorCode::KubectlMissing, "kubectl was not found");
    assert_eq!(problem_of(&error, false), Problem::NoKubectl);
    assert_eq!(words::NO_KUBECTL_TITLE, "kubectl is not installed");
    assert!(words::NO_KUBECTL_LINE.contains("Install kubectl"));
}

#[test]
fn case_k8s_55_an_unreachable_cluster_names_the_cluster() {
    for code in [ErrorCode::HostUnreachable, ErrorCode::Timeout] {
        let error = DeskError::new(code, "Connection timed out after 10 s");
        assert_eq!(problem_of(&error, false), Problem::Unreachable);
    }
    assert_eq!(
        words::unreachable_title("eks-staging"),
        "eks-staging did not answer"
    );
    assert!(words::UNREACHABLE_LINE.contains("Try Again"));
}

#[test]
fn case_k8s_56_the_namespace_is_kept_per_cluster() {
    let memory = Shared::new(BTreeMap::new());
    // `namespace` is what the load restores for the cluster.
    let run = |name: &str, memory: &Shared<BTreeMap<String, String>>, namespace: Option<&str>| {
        let mut s = store("remote", context(name), Section::Pods);
        let mut state = s.state().clone();
        state.namespace_memory = memory.clone();
        let deps = Deps::test()
            .with_clients(world("remote"))
            .with_test_clock()
            .with_date(date())
            .with_navigator(Default::default());
        s = TcaStore::with_reducer(state, reducer(), deps);
        appear_exact_in(&mut s, remote_cluster(name), namespace);
        s
    };
    let mut first = run("eks-staging", &memory, None);
    first.send(KubeAction::SetNamespace(Some("staging".into())), |st| {
        st.namespace = Some("staging".into());
        st.namespace_memory = Shared::new(BTreeMap::from([(
            context("eks-staging").to_string(),
            "staging".to_string(),
        )]));
    });
    leave(&mut first);
    first.finish();
    let mut again = run("eks-staging", &memory, Some("staging"));
    assert_eq!(again.state().namespace.as_deref(), Some("staging"));
    leave(&mut again);
    again.finish();
    let mut other = run("kind-dev", &memory, None);
    assert_eq!(
        other.state().namespace,
        None,
        "another cluster has its own choice"
    );
    leave(&mut other);
    other.finish();
}

#[test]
fn case_k8s_57_a_docker_host_has_no_cluster() {
    let host = TargetId::new("docker/ssh://prod-1");
    let mut s = store("remote", host, Section::Pods);
    appear_no_cluster(&mut s, &TargetId::new("docker/ssh://prod-1").to_string());
    assert!(
        matches!(s.state().cluster, ClusterState::NoCluster { .. }),
        "{:?}",
        s.state().cluster
    );
    assert_eq!(
        words::no_cluster_title("prod-1"),
        "prod-1 has no Kubernetes cluster"
    );
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s30_ages_count_to_the_date_read() {
    let mut s = on();
    let web = s
        .state()
        .pods
        .iter()
        .find(|p| p.name.starts_with("web-"))
        .unwrap()
        .clone();
    let shown = age(web.created, s.state().now);
    assert!(shown.ends_with('d'), "{shown}");
    leave(&mut s);
    s.finish();
}

// ---- exhaustive: every change of state is spelled out (TCA `store.exhaustivity = .on`) ----

#[test]
fn kubernetes_s08_cancel_closes_the_question_and_changes_nothing_exhaustive() {
    let (mut s, id) = delete_store();
    s.send(KubeAction::DeleteTapped, |st| {
        st.alert = delete_question("web-7d4b9c8f6d-2xkqj", &id, "default")
    });
    s.send(KubeAction::Alert(PresentationAction::Dismiss), |st| {
        st.alert = Default::default();
    });
    assert_eq!(s.state().selected_pod.as_deref(), Some(id.as_str()));
    assert_eq!(s.state().pods.len(), 10);
    leave(&mut s);
    s.finish();
}

/// The sort and the filter are plain state changes with no effect: each send names exactly what moved.
#[test]
fn kubernetes_s44_sort_and_filter_change_only_their_own_field_exhaustive() {
    use desk_state::kube::{PodFilter, PodSort};
    let mut s = on();
    s.send(KubeAction::SetPodSort(PodSort::Age), |st| {
        st.pod_sort = PodSort::Age
    });
    s.send(KubeAction::SetPodFilter(PodFilter::Running), |st| {
        st.pod_filter = PodFilter::Running
    });
    s.send(KubeAction::SetPodSort(PodSort::Name), |st| {
        st.pod_sort = PodSort::Name
    });
    leave(&mut s);
    s.finish();
}

// ---- every action of the page is sent or received by a test below (exhaustive: each change of state is stated) ----

/// The page's clock: a `Tick` every `TICK`, which on a loaded page reads the date and the forwards; it stops when the page goes.
#[test]
fn kubernetes_s90_the_page_clock_ticks_until_the_page_goes() {
    let date = std::sync::Arc::new(SettableDate(std::sync::Mutex::new(
        std::time::UNIX_EPOCH + Duration::from_secs(1_796_115_600),
    )));
    let mut s = store_dated("k8s-on", colima(), Section::Pods, date.clone());
    appear_exact(&mut s, colima_cluster());
    // Nothing happens before the first TICK.
    s.advance(TICK - Duration::from_millis(1));
    s.advance(Duration::from_millis(1));
    s.receive(KubeAction::Tick, |_| {});
    // The tick reads the date (still the same) and the forwards (none).
    tick_answers(&mut s);
    // The date moves on: the next tick brings it into the state, and the ages count to it.
    let later = std::time::UNIX_EPOCH + Duration::from_secs(1_796_115_600 + 3_600);
    *date.0.lock().unwrap() = later;
    s.advance(TICK);
    s.receive(KubeAction::Tick, |_| {});
    s.receive(KubeAction::Now(Timestamp::from(later)), |st| {
        st.now = Timestamp::from(later)
    });
    s.receive(KubeAction::ForwardsChecked(vec![]), |_| {});
    assert_eq!(s.state().now, Timestamp::from(later));
    // Three ticks that were not received in time all come, one by one.
    s.advance(TICK * 3);
    for _ in 0..3 {
        s.receive(KubeAction::Tick, |_| {});
    }
    for _ in 0..3 {
        s.receive(KubeAction::Now(Timestamp::from(later)), |_| {});
        s.receive(KubeAction::ForwardsChecked(vec![]), |_| {});
    }
    // The page goes: the clock stops (nothing more arrives, nothing is left running).
    leave(&mut s);
    s.advance(TICK * 5);
    s.finish();
}

/// A tick of a page that is not loaded (here: Kubernetes is off) reads nothing.
#[test]
fn kubernetes_s123_a_tick_of_a_page_that_is_not_loaded_reads_nothing() {
    let mut s = store("busy-20", colima(), Section::Pods);
    appear_exact(&mut s, colima_cluster());
    assert_eq!(s.state().load, Load::Off);
    s.advance(TICK);
    s.receive(KubeAction::Tick, |_| {});
    leave(&mut s);
    s.finish();
}

/// The page goes: the detail's tabs, the toast and a load in progress are dropped; coming back on a loaded page reads again without
/// the loading screen (S27).
#[test]
fn kubernetes_s124_leaving_drops_the_detail_and_coming_back_reads_again_quietly() {
    let mut s = on();
    let id = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    let lines = logs_of(&s, "redis-0");
    s.send(KubeAction::SetPodTab(PodTab::Logs), |st| {
        logs_opened(st, &id)
    });
    receive_logs(&mut s, &id, lines);
    s.send(
        KubeAction::Deleted(
            "default/gone".into(),
            Err(DeskError::new(ErrorCode::CommandFailed, "not found")),
        ),
        |st| st.toast = Some("Couldn't delete the pod: it is already gone. Press Refresh.".into()),
    );
    s.send(KubeAction::OnDisappear, |st| {
        st.logs = None;
        st.pod_tab = PodTab::Info;
        st.toast = None;
    });
    assert!(s.state().logs.is_none() && s.state().toast.is_none());
    // Back: the lists stay, the load reads again without the loading screen.
    s.send(KubeAction::OnAppear, |_| {});
    assert_eq!(s.state().load, Load::Loaded);
    let snapshot = read_cluster(&s, &colima_cluster().target).expect("the world answers");
    s.receive(
        KubeAction::Loaded {
            cluster: colima_cluster().target,
            result: Ok(snapshot.clone()),
        },
        move |st| took(st, &snapshot),
    );
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s125_leaving_during_a_load_sets_it_back_to_idle() {
    let mut s = store("k8s-on", colima(), Section::Pods);
    s.send(
        KubeAction::Stage(Stage::Cluster(ClusterState::Ready(colima_cluster()))),
        |st| st.cluster = ClusterState::Ready(colima_cluster()),
    );
    s.send(KubeAction::Stage(Stage::Load(Load::Loading)), |st| {
        st.load = Load::Loading
    });
    // `leave` states the change: Loading becomes Idle (an answer that comes later has no page to fill).
    leave(&mut s);
    assert_eq!(s.state().load, Load::Idle);
    s.finish();
}

#[test]
fn kubernetes_s126_the_shell_picking_another_target_is_observed_and_the_old_answer_is_dropped() {
    let mut s = on();
    let kube_colima = context("colima");
    s.state().target.set(Some(kube_colima.clone()));
    // An answer for the target that was left (it was asked before the pick) never shows.
    s.send(
        KubeAction::Resolved {
            target: Some(colima()),
            result: Ok(Resolution::Cluster(colima_cluster())),
        },
        |_| {},
    );
    s.receive(KubeAction::TargetChanged(Some(kube_colima.clone())), |st| {
        st.pods.clear();
        st.services.clear();
        st.namespaces.clear();
        st.cluster = ClusterState::Unknown;
        st.load = Load::Idle;
    });
    let cluster = Cluster {
        target: kube_colima.clone(),
        name: "colima (Kubernetes)".into(),
        machine: None,
    };
    let ready = cluster.clone();
    s.receive(
        KubeAction::Resolved {
            target: Some(kube_colima.clone()),
            result: Ok(Resolution::Cluster(cluster.clone())),
        },
        move |st| {
            st.cluster = ClusterState::Ready(ready);
            st.load = Load::Loading;
        },
    );
    let snapshot = read_cluster(&s, &kube_colima).expect("the world answers");
    s.receive(
        KubeAction::Loaded {
            cluster: kube_colima,
            result: Ok(snapshot.clone()),
        },
        move |st| took(st, &snapshot),
    );
    leave(&mut s);
    s.finish();
}

/// The sidebar switches between Pods and Services; leaving the Pods detail closes its Logs.
#[test]
fn kubernetes_s100_selecting_a_section_switches_the_page_and_closes_the_pod_tabs() {
    let mut s = on();
    let id = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    let lines = logs_of(&s, "redis-0");
    s.send(KubeAction::SetPodTab(PodTab::Logs), |st| {
        logs_opened(st, &id)
    });
    receive_logs(&mut s, &id, lines);
    s.send(KubeAction::SelectSection(Section::Services), |st| {
        st.section = Section::Services;
        st.logs = None;
        st.pod_tab = PodTab::Info;
    });
    assert_eq!(s.state().subtitle(), "Services · 6 in all namespaces");
    s.send(KubeAction::SelectSection(Section::Pods), |st| {
        st.section = Section::Pods
    });
    leave(&mut s);
    s.finish();
}

/// The menu commands that need no selection: Refresh reads again with the loading screen; Pods and Services switch the section.
#[test]
fn kubernetes_s101_the_menu_refreshes_and_switches_the_section() {
    let mut s = on();
    s.send(KubeAction::MenuCommand("kubernetes-refresh".into()), |st| {
        st.load = Load::Loading
    });
    let snapshot = read_cluster(&s, &colima_cluster().target).expect("the world answers");
    s.receive(
        KubeAction::Loaded {
            cluster: colima_cluster().target,
            result: Ok(snapshot.clone()),
        },
        move |st| took(st, &snapshot),
    );
    s.send(
        KubeAction::MenuCommand("kubernetes-services".into()),
        |_| {},
    );
    s.receive(KubeAction::SelectSection(Section::Services), |st| {
        st.section = Section::Services
    });
    s.send(KubeAction::MenuCommand("kubernetes-pods".into()), |_| {});
    s.receive(KubeAction::SelectSection(Section::Pods), |st| {
        st.section = Section::Pods
    });
    leave(&mut s);
    s.finish();
}

/// The menu commands of the selected pod: Logs and Terminal open their tabs, Delete asks the question.
#[test]
fn kubernetes_s102_the_menu_opens_the_logs_and_the_terminal_and_asks_to_delete() {
    let mut s = on();
    let api = s
        .state()
        .pods
        .iter()
        .find(|p| p.name.starts_with("api-"))
        .unwrap()
        .clone();
    let id = api.id();
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    let lines = logs_of(&s, &api.name);
    s.send(KubeAction::MenuCommand("kubernetes-logs".into()), |_| {});
    s.receive(KubeAction::SetPodTab(PodTab::Logs), |st| {
        logs_opened(st, &id)
    });
    receive_logs(&mut s, &id, lines);
    // The pod does not run (CrashLoopBackOff): the Terminal tab opens empty, with no shell.
    s.send(
        KubeAction::MenuCommand("kubernetes-terminal".into()),
        |_| {},
    );
    s.receive(KubeAction::SetPodTab(PodTab::Terminal), |st| {
        st.logs = None;
        st.pod_tab = PodTab::Terminal;
        st.terminal = Some(desk_state::kube::Terminal {
            pod_id: id.clone(),
            lines: vec![],
            error: None,
        });
    });
    s.send(KubeAction::MenuCommand("kubernetes-delete".into()), |_| {});
    s.receive(KubeAction::DeleteTapped, |st| {
        st.alert = delete_question(&api.name, &id, "default")
    });
    s.send(KubeAction::Alert(PresentationAction::Dismiss), |st| {
        st.alert = Presents::none()
    });
    leave(&mut s);
    s.finish();
}

/// A menu command that does not apply (no pod selected, the Services section, an id the page does not know) does nothing.
#[test]
fn kubernetes_s103_a_menu_command_that_does_not_apply_does_nothing() {
    let mut s = on();
    for command in [
        "kubernetes-logs",
        "kubernetes-terminal",
        "kubernetes-delete",
        "kubernetes-unknown",
    ] {
        s.send(KubeAction::MenuCommand(command.into()), |_| {});
    }
    // On Services a selected pod does not make the pod commands apply.
    let id = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    s.send(KubeAction::SelectSection(Section::Services), |st| {
        st.section = Section::Services
    });
    s.send(KubeAction::MenuCommand("kubernetes-delete".into()), |_| {});
    s.send(KubeAction::MenuCommand("kubernetes-logs".into()), |_| {});
    leave(&mut s);
    s.finish();
}

/// The Terminal tab of a pod that does not run is empty; the lines the shell prints replace a prompt still being typed; a failure
/// shows under it.
#[test]
fn kubernetes_s104_the_terminal_tab_collects_lines_and_failures() {
    let mut s = on();
    let api = s
        .state()
        .pods
        .iter()
        .find(|p| p.name.starts_with("api-"))
        .unwrap()
        .clone();
    let id = api.id();
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    s.send(KubeAction::SetPodTab(PodTab::Terminal), |st| {
        st.pod_tab = PodTab::Terminal;
        st.terminal = Some(desk_state::kube::Terminal {
            pod_id: id.clone(),
            lines: vec![],
            error: None,
        });
    });
    let line = |text: &str| KubeAction::TerminalLine {
        pod_id: id.clone(),
        text: text.into(),
    };
    s.send(line("hello"), |st| {
        st.terminal.as_mut().unwrap().lines.push("hello".into())
    });
    // A line that starts with NUL is the prompt still being typed: it is added, then replaced.
    s.send(line("\u{0}/ # "), |st| {
        st.terminal.as_mut().unwrap().lines.push("\u{0}/ # ".into())
    });
    s.send(line("\u{0}/ # ls"), |st| {
        *st.terminal.as_mut().unwrap().lines.last_mut().unwrap() = "\u{0}/ # ls".into()
    });
    // The finished line takes the place of the partial one.
    s.send(line("/ # ls"), |st| {
        let lines = &mut st.terminal.as_mut().unwrap().lines;
        lines.pop();
        lines.push("/ # ls".into());
    });
    // A line for another pod is not ours.
    s.send(
        KubeAction::TerminalLine {
            pod_id: "default/other".into(),
            text: "x".into(),
        },
        |_| {},
    );
    // What the person types goes to the shell the view holds, not through the page.
    s.send(KubeAction::TerminalInput("ls\n".into()), |_| {});
    s.send(
        KubeAction::TerminalFailed {
            pod_id: id.clone(),
            error: DeskError::new(ErrorCode::CommandFailed, "pod is not running"),
        },
        |st| st.terminal.as_mut().unwrap().error = Some("pod is not running".into()),
    );
    leave(&mut s);
    s.finish();
}

/// The Terminal tab of a running pod opens a shell in it; its output comes line by line, the prompt as a partial line.
#[test]
fn kubernetes_s105_the_terminal_of_a_running_pod_prints_the_shell() {
    let mut s = on();
    let id = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    s.send(KubeAction::SetPodTab(PodTab::Terminal), |st| {
        st.pod_tab = PodTab::Terminal;
        st.terminal = Some(desk_state::kube::Terminal {
            pod_id: id.clone(),
            lines: vec![],
            error: None,
        });
    });
    s.receive(
        KubeAction::TerminalLine {
            pod_id: id.clone(),
            text: "sh in redis-0".into(),
        },
        |st| {
            st.terminal
                .as_mut()
                .unwrap()
                .lines
                .push("sh in redis-0".into())
        },
    );
    s.receive(
        KubeAction::TerminalLine {
            pod_id: id.clone(),
            text: "\u{0}/ # ".into(),
        },
        |st| st.terminal.as_mut().unwrap().lines.push("\u{0}/ # ".into()),
    );
    assert_eq!(
        s.state().terminal.as_ref().unwrap().lines,
        vec!["sh in redis-0".to_string(), "\u{0}/ # ".to_string()]
    );
    leave(&mut s);
    s.finish();
}

/// Logs that fail show the reason under the lines, and Try Again opens the stream again; a failure for another pod is not ours.
#[test]
fn kubernetes_s106_failed_logs_say_so_and_try_again_streams_again() {
    let mut s = on();
    let id = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    // Try Again on the Info tab has no stream to restart.
    s.send(KubeAction::RetryLogs, |_| {});
    let lines = logs_of(&s, "redis-0");
    s.send(KubeAction::SetPodTab(PodTab::Logs), |st| {
        logs_opened(st, &id)
    });
    receive_logs(&mut s, &id, lines.clone());
    let error = DeskError::new(ErrorCode::CommandFailed, "container is not available");
    s.send(
        KubeAction::LogsFailed("default/other".into(), error.clone()),
        |_| {},
    );
    s.send(KubeAction::LogsFailed(id.clone(), error.clone()), |st| {
        let logs = st.logs.as_mut().unwrap();
        logs.error = Some("container is not available".into());
        logs.ended = true;
    });
    assert_eq!(
        s.state().logs.as_ref().unwrap().error.as_deref(),
        Some("container is not available")
    );
    // The stream that ended for another pod does not end this one.
    s.send(KubeAction::LogsEnded("default/other".into()), |_| {});
    s.send(KubeAction::RetryLogs, |st| logs_opened(st, &id));
    assert!(s.state().logs.as_ref().unwrap().error.is_none());
    receive_logs(&mut s, &id, lines);
    leave(&mut s);
    s.finish();
}

/// A machine that is stopped: the page says so, Start starts it in place and reads the cluster; the status the page asks decides
/// whether the machine is still stopping; a start that fails keeps the stopped page and says why.
#[test]
fn kubernetes_s107_a_stopped_machine_starts_in_place() {
    let mut s = store("all-stopped", colima(), Section::Pods);
    appear_exact(&mut s, colima_cluster());
    let Load::Failed(error) = s.state().load.clone() else {
        panic!("expected the stopped machine, got {:?}", s.state().load)
    };
    assert_eq!(error.code, ErrorCode::MachineNotRunning);
    assert_eq!(
        s.state().problem(),
        Some(Problem::MachineStopped { stopping: false })
    );
    // The machine says it is stopping: the page says so too.
    s.send(
        KubeAction::MachineStatusChecked(Some(MachineStatus::Stopping)),
        |st| st.machine_stopping = true,
    );
    assert_eq!(
        s.state().problem(),
        Some(Problem::MachineStopped { stopping: true })
    );
    s.send(KubeAction::MachineStatusChecked(None), |st| {
        st.machine_stopping = false
    });
    // The start fails: the page stays on "stopped", the toast says why.
    let refused = DeskError::new(ErrorCode::CommandFailed, "colima start failed");
    s.send(KubeAction::MachineStarted(Err(refused.clone())), |st| {
        st.load = Load::Failed(DeskError::new(
            ErrorCode::MachineNotRunning,
            "colima start failed",
        ));
        st.toast = Some("Couldn't start the machine. Try again in a moment.".into());
    });
    dismiss_toast(&mut s);
    // Start: the loading screen shows, the machine starts, the cluster is read.
    s.send(KubeAction::StartMachineTapped, |st| st.load = Load::Loading);
    s.receive(KubeAction::MachineStarted(Ok(())), |_| {});
    let result = read_cluster(&s, &colima_cluster().target);
    s.receive(
        KubeAction::Loaded {
            cluster: colima_cluster().target,
            result: result.clone(),
        },
        move |st| after_load(st, &result),
    );
    assert_ne!(
        s.state().problem(),
        Some(Problem::MachineStopped { stopping: false })
    );
    leave(&mut s);
    s.finish();
}

/// A kubeconfig cluster has no machine: Start, Machine Settings and Turn On do nothing; Open Machines still opens the Machines page.
#[test]
fn kubernetes_s108_a_cluster_without_a_machine_has_no_machine_actions() {
    let mut s = remote("eks-staging");
    s.send(KubeAction::StartMachineTapped, |_| {});
    s.send(KubeAction::EnableTapped, |_| {});
    s.send(KubeAction::TurnOnTapped, |_| {});
    s.advance(Duration::from_millis(1));
    assert!(s.deps().navigator.opened().is_empty());
    leave(&mut s);
    s.finish();
}

/// "Open Machines" of the engine-off state jumps to the Machines page with the cluster's machine picked.
#[test]
fn kubernetes_s109_open_machines_goes_to_the_machine_of_the_cluster() {
    let mut s = store("busy-20", colima(), Section::Pods);
    appear_exact(&mut s, colima_cluster());
    s.send(KubeAction::OpenMachinesTapped, |_| {});
    s.advance(Duration::from_millis(1));
    let opened = s.deps().navigator.opened();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].page, Page::Machines);
    assert_eq!(opened[0].target, Some(colima()));
    assert_eq!(opened[0].selection, None);
    leave(&mut s);
    s.finish();
}

fn forward_toast(forward: &PortForward) -> String {
    format!(
        "Forwarding localhost:{} to {}:{}",
        forward.local_port, forward.service, forward.remote_port
    )
}

/// A forward whose kubectl died leaves the list at the next check, and the toast says it ended (S28).
#[test]
fn kubernetes_s110_a_forward_that_ends_by_itself_says_so() {
    let mut s = services_store();
    let forward = open_web(&mut s);
    // kubectl dies: the world no longer lists the forward.
    futures_lite::future::block_on(s.deps().clients.kube.stop_port_forward(&forward.id)).unwrap();
    s.advance(TICK);
    s.receive(KubeAction::Tick, |_| {});
    let now = Timestamp::from(s.deps().date.now());
    s.receive(KubeAction::Now(now), |_| {});
    s.receive(KubeAction::ForwardsChecked(vec![]), |st| {
        st.forwards.clear()
    });
    let ended = forward.clone();
    s.receive(
        KubeAction::ForwardEnded(forward.clone(), "kubectl stopped forwarding".into()),
        move |st| {
            st.toast = Some(format!(
                "Forwarding localhost:{} to web:80 ended: kubectl stopped forwarding",
                ended.local_port
            ))
        },
    );
    assert!(s.state().forwards.is_empty());
    dismiss_toast(&mut s);
    leave(&mut s);
    s.finish();
}

/// Open on a service whose forward died starts a new forward instead of opening the dead port (S28).
#[test]
fn kubernetes_s111_open_does_not_reuse_a_dead_forward() {
    let mut s = services_store();
    let old = open_web(&mut s);
    futures_lite::future::block_on(s.deps().clients.kube.stop_port_forward(&old.id)).unwrap();
    s.send(
        KubeAction::OpenService {
            id: "default/web".into(),
            port: None,
        },
        |_| {},
    );
    let new = live_forwards(&s).pop().expect("a new forward");
    assert_ne!(new.id, old.id);
    s.receive(KubeAction::ForwardsChecked(vec![]), |st| {
        st.forwards.clear()
    });
    let made = new.clone();
    s.receive(KubeAction::Forwarded(Ok(new.clone())), move |st| {
        st.toast = Some(forward_toast(&made));
        st.forwards.push(made);
    });
    assert_eq!(
        host().opened().last(),
        Some(&format!("http://localhost:{}", new.local_port))
    );
    let ended = old.clone();
    s.receive(
        KubeAction::ForwardEnded(old, "kubectl stopped forwarding".into()),
        move |st| {
            st.toast = Some(format!(
                "Forwarding localhost:{} to web:80 ended: kubectl stopped forwarding",
                ended.local_port
            ))
        },
    );
    assert_eq!(s.state().forwards, vec![new]);
    dismiss_toast(&mut s);
    leave(&mut s);
    s.finish();
}

/// Open that cannot start says why in a toast, never nothing (S35): no cluster, a service no longer listed.
#[test]
fn kubernetes_s112_open_that_cannot_start_says_why() {
    let mut s = store("k8s-on", colima(), Section::Services);
    s.send(
        KubeAction::OpenService {
            id: "default/web".into(),
            port: None,
        },
        |st| {
            st.toast = Some(
                "Could not open the service: no cluster is selected. Choose one in the target menu"
                    .into(),
            )
        },
    );
    s.advance(Duration::from_secs(3));
    s.receive(KubeAction::DismissToast, |st| st.toast = None);
    let mut s = services_store();
    s.send(
        KubeAction::OpenService {
            id: "default/nope".into(),
            port: None,
        },
        |st| {
            st.toast = Some(
                "Could not open the service: default/nope is no longer listed. Press Refresh and try again".into(),
            )
        },
    );
    dismiss_toast(&mut s);
    leave(&mut s);
    s.finish();
}

/// Open on a TLS port forwards to it and asks the browser for https (S32).
#[test]
fn kubernetes_s113_open_on_a_chosen_port_uses_that_port() {
    let mut s = services_store();
    s.send(
        KubeAction::OpenService {
            id: "default/web".into(),
            port: Some(443),
        },
        |st| st.opening = Some("default/web".into()),
    );
    let forward = live_forwards(&s).pop().expect("the world forwarded");
    assert_eq!(forward.remote_port, 443);
    let made = forward.clone();
    s.receive(KubeAction::Forwarded(Ok(forward.clone())), move |st| {
        st.toast = Some(forward_toast(&made));
        st.forwards.push(made);
    });
    assert_eq!(
        host().opened().last(),
        Some(&format!("https://localhost:{}", forward.local_port))
    );
    dismiss_toast(&mut s);
    leave(&mut s);
    s.finish();
}

/// Stopping a forward that is not listed does nothing; one the cluster refuses to stop says so in plain words.
#[test]
fn kubernetes_s114_stopping_a_forward_that_is_gone_or_refused_is_plain() {
    let mut s = services_store();
    s.send(KubeAction::StopForward("nope".into()), |_| {});
    s.send(
        KubeAction::ForwardStopped(
            "nope".into(),
            Err(DeskError::new(ErrorCode::PermissionDenied, "forbidden")),
        ),
        |st| st.toast = Some("Couldn't stop forwarding: Kubernetes refused it.".into()),
    );
    dismiss_toast(&mut s);
    leave(&mut s);
    s.finish();
}

/// Every `Stage` sets one thing of the state directly (the picture script's way to a state the world cannot make).
#[test]
fn kubernetes_s115_each_stage_sets_its_own_part_of_the_state() {
    let mut s = store("k8s-on", colima(), Section::Pods);
    let snapshot = read_cluster(&s, &colima_cluster().target).expect("the world answers");
    let pods = snapshot.pods.clone();
    s.send(KubeAction::Stage(Stage::Pods(pods.clone())), |st| {
        st.pods = pods
    });
    let services = snapshot.services.clone();
    s.send(KubeAction::Stage(Stage::Services(services.clone())), |st| {
        st.services = services
    });
    s.send(
        KubeAction::Stage(Stage::PodStats(PodStats::NoMetricsServer)),
        |st| st.pod_stats = Some(PodStats::NoMetricsServer),
    );
    s.send(
        KubeAction::Stage(Stage::Toast("Deleted pod web".into())),
        |st| st.toast = Some("Deleted pod web".into()),
    );
    s.send(
        KubeAction::Stage(Stage::TurnOn(TurnOn::Failed("did not answer".into()))),
        |st| st.turn_on = Some(TurnOn::Failed("did not answer".into())),
    );
    s.send(KubeAction::Stage(Stage::Load(Load::Loading)), |st| {
        st.load = Load::Loading
    });
    s.send(
        KubeAction::Stage(Stage::Cluster(ClusterState::Ready(colima_cluster()))),
        |st| st.cluster = ClusterState::Ready(colima_cluster()),
    );
    s.send(
        KubeAction::Stage(Stage::Cluster(ClusterState::NoCluster {
            target_name: "prod-1".into(),
        })),
        |st| {
            st.cluster = ClusterState::NoCluster {
                target_name: "prod-1".into(),
            }
        },
    );
    s.send(
        KubeAction::Stage(Stage::Opening("default/web".into())),
        |st| st.opening = Some("default/web".into()),
    );
    s.finish();
}

/// Turn On that fails says why with Try Again; the Turn Off that fails says so in a toast and the page stays as it was; a read that
/// still says off while the machine restarts keeps the progress, and one that says off after it came back fails the progress (S38).
#[test]
fn kubernetes_s116_turn_on_and_off_failures_say_why() {
    let mut s = store("busy-20", colima(), Section::Pods);
    appear_exact(&mut s, colima_cluster());
    let off = DeskError::new(ErrorCode::KubernetesOff, "Kubernetes is off on default");
    // The machine restarts: a read that says off is no answer yet.
    s.send(KubeAction::Stage(Stage::TurnOn(TurnOn::Running)), |st| {
        st.turn_on = Some(TurnOn::Running)
    });
    s.send(
        KubeAction::Loaded {
            cluster: colima_cluster().target,
            result: Err(off.clone()),
        },
        |_| {},
    );
    // The machine is back, the cluster still says off: the progress ends with the reason.
    s.send(KubeAction::Stage(Stage::TurnOn(TurnOn::Reading)), |st| {
        st.turn_on = Some(TurnOn::Reading)
    });
    s.send(
        KubeAction::Loaded {
            cluster: colima_cluster().target,
            result: Err(off),
        },
        |st| {
            st.turn_on = Some(TurnOn::Failed(
                "default restarted, but Kubernetes did not answer".into(),
            ))
        },
    );
    // The edit itself fails.
    s.send(
        KubeAction::TurnFinished(Some(DeskError::new(
            ErrorCode::CommandFailed,
            "colima edit failed",
        ))),
        |st| st.turn_on = Some(TurnOn::Failed("colima edit failed".into())),
    );
    leave(&mut s);
    s.finish();
    // Turn Off that fails: the toast says why, nothing else moves.
    let mut s = on();
    s.send(KubeAction::TurnOffTapped, |st| {
        st.turning_off = true;
        st.alert = turn_notice("default", false);
    });
    s.send(KubeAction::Alert(PresentationAction::Dismiss), |st| {
        st.turning_off = false;
        st.alert = Presents::none();
    });
    s.send(KubeAction::TurnOffTapped, |st| {
        st.turning_off = true;
        st.alert = turn_notice("default", false);
    });
    s.send(
        KubeAction::TurnFinished(Some(DeskError::new(ErrorCode::Timeout, "timed out"))),
        |st| {
            st.turning_off = false;
            st.toast = Some(
                "Couldn't turn off Kubernetes for default: Kubernetes did not answer. Check that the cluster is running, then try again.".into(),
            )
        },
    );
    dismiss_toast(&mut s);
    leave(&mut s);
    s.finish();
}

/// The Stats tab reads again every third tick (the page's own count of ticks is private to the reducer, so this one test cannot state it:
/// exhaustivity is off for the ticks and on again for `leave`).
#[test]
fn kubernetes_s117_the_stats_tab_reads_again_every_third_tick() {
    let mut s = on();
    let id = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    s.send(KubeAction::SetPodTab(PodTab::Stats), |st| {
        st.pod_tab = PodTab::Stats;
        st.pod_stats = Some(PodStats::Loading);
    });
    s.receive_where(
        |a| matches!(a, KubeAction::StatsLoaded { .. }),
        |st| {
            st.pod_stats = Some(PodStats::Usage {
                cpu_millicores: 9,
                memory_bytes: 15_728_640,
            })
        },
    );
    // Make the answer visible: whatever the world says first, show the pod's stats as loading until the third tick brings new ones.
    s.send(
        KubeAction::Stage(Stage::PodStats(PodStats::Loading)),
        |st| st.pod_stats = Some(PodStats::Loading),
    );
    s.exhaustivity(Exhaustivity::Off);
    for tick_number in 1..=3 {
        s.advance(TICK);
        s.receive(KubeAction::Tick, |_| {});
        let now = Timestamp::from(s.deps().date.now());
        s.receive(KubeAction::Now(now), |_| {});
        s.receive(KubeAction::ForwardsChecked(vec![]), |_| {});
        if tick_number < 3 {
            assert_eq!(
                s.state().pod_stats,
                Some(PodStats::Loading),
                "tick {tick_number}"
            );
        }
    }
    s.receive_where(|a| matches!(a, KubeAction::StatsLoaded { .. }), |_| {});
    assert!(
        matches!(s.state().pod_stats, Some(PodStats::Usage { .. })),
        "{:?}",
        s.state().pod_stats
    );
    s.exhaustivity(Exhaustivity::On);
    leave(&mut s);
    s.finish();
}

/// What the metrics say: figures, no metrics-server, not yet, a failure; an answer for a pod that is no longer selected is dropped.
#[test]
fn kubernetes_s118_every_answer_of_the_stats_tab_has_its_words() {
    let mut s = on();
    let id = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    s.send(KubeAction::SetPodTab(PodTab::Stats), |st| {
        st.pod_tab = PodTab::Stats;
        st.pod_stats = Some(PodStats::Loading);
    });
    s.receive_where(
        |a| matches!(a, KubeAction::StatsLoaded { .. }),
        |st| {
            st.pod_stats = Some(PodStats::Usage {
                cpu_millicores: 9,
                memory_bytes: 15_728_640,
            })
        },
    );
    let answer = |result| KubeAction::StatsLoaded {
        pod_id: id.clone(),
        result,
    };
    s.send(
        answer(Ok(PodMetrics::Usage {
            cpu_millicores: 12,
            memory_bytes: 42 * 1024 * 1024,
        })),
        |st| {
            st.pod_stats = Some(PodStats::Usage {
                cpu_millicores: 12,
                memory_bytes: 42 * 1024 * 1024,
            })
        },
    );
    s.send(answer(Ok(PodMetrics::NoMetricsServer)), |st| {
        st.pod_stats = Some(PodStats::NoMetricsServer)
    });
    s.send(answer(Ok(PodMetrics::NotYet)), |st| {
        st.pod_stats = Some(PodStats::NotYet)
    });
    s.send(
        answer(Err(DeskError::new(ErrorCode::CommandFailed, "top failed"))),
        |st| st.pod_stats = Some(PodStats::Failed("top failed".into())),
    );
    s.send(
        KubeAction::StatsLoaded {
            pod_id: "default/other".into(),
            result: Ok(PodMetrics::NoMetricsServer),
        },
        |_| {},
    );
    leave(&mut s);
    s.finish();
}

/// The tabs do nothing without a pod or on the tab that is open; leaving Stats for Terminal drops the stats.
#[test]
fn kubernetes_s119_tabs_without_a_pod_or_on_the_same_tab_do_nothing() {
    let mut s = on();
    s.send(KubeAction::SetPodTab(PodTab::Logs), |_| {});
    s.send(KubeAction::SetPreviousLogs(true), |_| {});
    let api = s
        .state()
        .pods
        .iter()
        .find(|p| p.name.starts_with("api-"))
        .unwrap()
        .clone();
    let id = api.id();
    s.send(KubeAction::SelectPod(Some(id.clone())), |st| {
        selected(st, &id)
    });
    s.send(KubeAction::SetPodTab(PodTab::Info), |_| {});
    s.send(KubeAction::SetPreviousLogs(false), |_| {});
    s.send(KubeAction::SetPodTab(PodTab::Stats), |st| {
        st.pod_tab = PodTab::Stats;
        st.pod_stats = Some(PodStats::Loading);
    });
    s.receive_where(
        |a| matches!(a, KubeAction::StatsLoaded { .. }),
        |st| st.pod_stats = Some(PodStats::NotYet),
    );
    s.send(KubeAction::SetPodTab(PodTab::Stats), |_| {});
    s.send(KubeAction::SetPodTab(PodTab::Terminal), |st| {
        st.pod_stats = None;
        st.pod_tab = PodTab::Terminal;
        st.terminal = Some(desk_state::kube::Terminal {
            pod_id: id.clone(),
            lines: vec![],
            error: None,
        });
    });
    s.send(KubeAction::SetPodTab(PodTab::Info), |st| {
        st.terminal = None;
        st.pod_tab = PodTab::Info;
    });
    leave(&mut s);
    s.finish();
}

/// Selecting a service shows its detail and again clears it.
#[test]
fn kubernetes_s120_selecting_a_service_shows_its_detail_and_again_clears() {
    let mut s = services_store();
    s.send(
        KubeAction::SelectService(Some("default/web".into())),
        |st| st.selected_service = Some("default/web".into()),
    );
    assert_eq!(s.state().service_detail().unwrap().name, "web");
    s.send(
        KubeAction::SelectService(Some("default/web".into())),
        |st| st.selected_service = None,
    );
    assert!(s.state().service_detail().is_none());
    leave(&mut s);
    s.finish();
}

/// Without a target, or before the cluster is known, the page asks nothing; a reload then resolves first; a Docker host has nothing to reload.
#[test]
fn kubernetes_s121_reload_resolves_first_and_quiet_reloads_wait_for_a_load() {
    let mut s = store("k8s-on", colima(), Section::Pods);
    s.send(KubeAction::ReloadQuietly, |_| {});
    s.send(KubeAction::Reload, |_| {});
    s.receive(
        KubeAction::Resolved {
            target: Some(colima()),
            result: Ok(Resolution::Cluster(colima_cluster())),
        },
        |st| {
            st.cluster = ClusterState::Ready(colima_cluster());
            st.load = Load::Loading;
        },
    );
    let snapshot = read_cluster(&s, &colima_cluster().target).expect("the world answers");
    s.receive(
        KubeAction::Loaded {
            cluster: colima_cluster().target,
            result: Ok(snapshot.clone()),
        },
        move |st| took(st, &snapshot),
    );
    s.finish();
    // No target picked: OnAppear asks nothing.
    let mut none = store("k8s-on", colima(), Section::Pods);
    none.state().target.set(None);
    none.send(KubeAction::OnAppear, |_| {});
    leave(&mut none);
    none.finish();
    // A Docker host: nothing to reload.
    let mut docker = store(
        "remote",
        TargetId::new("docker/ssh://prod-1"),
        Section::Pods,
    );
    appear_no_cluster(&mut docker, "docker/ssh://prod-1");
    docker.send(KubeAction::Reload, |_| {});
    leave(&mut docker);
    docker.finish();
}

/// A read that fails shows the problem and keeps no stale lists; one that no longer lists the selected pod or service drops the selection
/// and closes the pod's tabs; a delete question about a pod that is gone does nothing when confirmed.
#[test]
fn kubernetes_s122_a_new_read_drops_what_is_gone_or_failed() {
    let mut s = on();
    let redis = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(redis.clone())), |st| {
        selected(st, &redis)
    });
    s.send(
        KubeAction::SelectService(Some("default/web".into())),
        |st| st.selected_service = Some("default/web".into()),
    );
    s.send(KubeAction::DeleteTapped, |st| {
        st.alert = delete_question("redis-0", &redis, "default")
    });
    let mut snapshot = read_cluster(&s, &colima_cluster().target).expect("the world answers");
    snapshot.pods.retain(|p| p.id() != redis);
    snapshot.services.retain(|v| v.id() != "default/web");
    let gone = snapshot.clone();
    s.send(
        KubeAction::Loaded {
            cluster: colima_cluster().target,
            result: Ok(snapshot),
        },
        move |st| {
            took(st, &gone);
            st.selected_pod = None;
            st.selected_service = None;
        },
    );
    // The question is still open; confirming it for the pod that is gone deletes nothing.
    s.send(
        KubeAction::Alert(PresentationAction::Presented(AlertAction::ConfirmDelete(
            redis,
        ))),
        |st| st.alert = Presents::none(),
    );
    // A read that fails: the problem shows, the lists are emptied.
    let timeout = DeskError::new(ErrorCode::Timeout, "timed out");
    s.send(
        KubeAction::Loaded {
            cluster: colima_cluster().target,
            result: Err(timeout.clone()),
        },
        move |st| {
            st.load = Load::Failed(timeout);
            st.pods.clear();
            st.services.clear();
        },
    );
    assert_eq!(s.state().problem(), Some(Problem::Unreachable));
    leave(&mut s);
    s.finish();
}
