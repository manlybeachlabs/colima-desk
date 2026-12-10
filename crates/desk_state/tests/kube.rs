// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Kubernetes pages' reducer (`desk_state::kube`), tested as the Swift `KubernetesFeature` is (`Tests/FeatureKubernetesTests`):
//! `TcaStore`, the fake worlds, a test clock. The case ids are in `docs/test-cases-kubernetes.md`.

use desk_model::*;
use desk_state::kube::*;
use desk_state::{Deps, Exhaustivity, PresentationAction, Shared, TcaStore};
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

/// A store of the page on `world` and `target`, not exhaustive (as the Swift list-page tests turn it off); the exhaustive tests turn it on.
fn store(world_name: &str, target: TargetId, section: Section) -> Store {
    let mut state = KubeState::new(Shared::new(Some(target)), section);
    // Each test has a memory of its own: the namespaces are kept per cluster for the run of the app.
    state.namespace_memory = Shared::new(BTreeMap::new());
    let deps = Deps::test()
        .with_clients(world(world_name))
        .with_test_clock()
        .with_date(date())
        .with_navigator(Default::default());
    let mut store = TcaStore::with_reducer(state, reducer(), deps);
    store.exhaustivity(Exhaustivity::Off);
    store
}

/// Swift `load(store)`: onAppear, resolve, loaded.
fn appear(store: &mut Store) {
    store.send(KubeAction::OnAppear, |_| {});
    store.receive_where(|a| matches!(a, KubeAction::Resolved { .. }), |_| {});
    if store.state().cluster().is_some() {
        store.receive_where(|a| matches!(a, KubeAction::Loaded { .. }), |_| {});
    }
}

fn leave(store: &mut Store) {
    store.send(KubeAction::OnDisappear, |_| {});
}

fn on() -> Store {
    let mut s = store("k8s-on", colima(), Section::Pods);
    appear(&mut s);
    s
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

fn receive_toast(store: &mut Store) {
    store.receive_where(|a| matches!(a, KubeAction::DismissToast), |_| {});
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
    s.send(KubeAction::SetNamespace(Some("kube-system".into())), |_| {});
    assert_eq!(s.state().subtitle(), "Pods · 6 in kube-system");
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s03_the_namespace_filter_narrows_pods_and_services() {
    let mut s = on();
    s.send(KubeAction::SetNamespace(Some("default".into())), |_| {});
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
    s.send(KubeAction::SetNamespace(Some("default".into())), |_| {});
    s.send(KubeAction::SetNamespace(None), |_| {});
    assert_eq!(s.state().visible_pods().len(), 10);
    assert_eq!(s.state().namespace, None);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s05_selecting_a_pod_shows_details_and_again_clears() {
    let mut s = on();
    let id = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(id.clone())), |_| {});
    assert_eq!(s.state().pod_detail().unwrap().name, "redis-0");
    s.send(KubeAction::SelectPod(Some(id)), |_| {});
    assert!(s.state().pod_detail().is_none());
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s06_logs_stream_into_the_logs_tab() {
    let mut s = on();
    let id = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(id.clone())), |_| {});
    s.send(KubeAction::SetPodTab(PodTab::Logs), |_| {});
    s.receive_where(|a| matches!(a, KubeAction::LogLine(_)), |_| {});
    assert!(!s.state().logs.as_ref().unwrap().lines.is_empty());
    assert_eq!(s.state().pod_tab, PodTab::Logs);
    leave(&mut s);
    s.skip_received();
    s.finish();
}

#[test]
fn kubernetes_s07_leaving_the_logs_stops_the_stream_and_clears_the_lines() {
    let mut s = on();
    let id = pod_id(&s, "redis-0");
    s.send(KubeAction::SelectPod(Some(id)), |_| {});
    s.send(KubeAction::SetPodTab(PodTab::Logs), |_| {});
    s.receive_where(|a| matches!(a, KubeAction::LogLine(_)), |_| {});
    s.send(KubeAction::SetPodTab(PodTab::Info), |_| {});
    assert!(s.state().logs.is_none());
    // Another pod clears it too.
    s.send(KubeAction::SetPodTab(PodTab::Logs), |_| {});
    s.send(
        KubeAction::SelectPod(Some(pod_id(&s, "web-7d4b9c8f6d-2xkqj"))),
        |_| {},
    );
    assert!(s.state().logs.is_none());
    assert_eq!(s.state().pod_tab, PodTab::Info);
    leave(&mut s);
    s.skip_received();
    s.finish();
}

fn delete_store() -> (Store, String) {
    let mut s = on();
    let id = pod_id(&s, "web-7d4b9c8f6d-2xkqj");
    s.send(KubeAction::SelectPod(Some(id.clone())), |_| {});
    (s, id)
}

#[test]
fn kubernetes_s08_delete_asks_first_naming_the_pod_and_the_cluster() {
    let (mut s, _) = delete_store();
    s.send(KubeAction::DeleteTapped, |_| {});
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
    s.send(KubeAction::DeleteTapped, |_| {});
    s.send(
        KubeAction::Alert(PresentationAction::Presented(AlertAction::ConfirmDelete(
            id.clone(),
        ))),
        |_| {},
    );
    s.receive_where(|a| matches!(a, KubeAction::Deleted(_, Ok(_))), |_| {});
    assert!(!s.state().alert.is_presented());
    assert_eq!(
        s.state().toast.as_deref(),
        Some("Deleted pod web-7d4b9c8f6d-2xkqj")
    );
    assert!(s.state().selected_pod.is_none());
    s.receive_where(|a| matches!(a, KubeAction::ReloadQuietly), |_| {});
    s.receive_where(|a| matches!(a, KubeAction::Loaded { .. }), |_| {});
    // The replacement its controller made shows (a new suffix for a ReplicaSet's pod).
    assert!(s
        .state()
        .pods
        .iter()
        .any(|p| p.name.starts_with("web-7d4b9c8f6d-") && p.name != "web-7d4b9c8f6d-2xkqj"));
    s.advance(Duration::from_secs(3));
    receive_toast(&mut s);
    assert_eq!(s.state().toast, None);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s10_cancel_keeps_the_pod() {
    let (mut s, id) = delete_store();
    s.send(KubeAction::DeleteTapped, |_| {});
    s.send(KubeAction::Alert(PresentationAction::Dismiss), |_| {});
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
        |_| {},
    );
    assert!(s.state().toast.as_deref().unwrap().contains("already gone"));
    s.advance(Duration::from_secs(3));
    receive_toast(&mut s);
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
    appear(&mut s);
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
        |_| {},
    );
    s.receive_where(|a| matches!(a, KubeAction::Forwarded(Ok(_))), |_| {});
    let forward = s.state().forwards[0].clone();
    assert_eq!((forward.service.as_str(), forward.remote_port), ("web", 80));
    assert_eq!(
        s.state().toast,
        Some(format!(
            "Forwarding localhost:{} to web:80",
            forward.local_port
        ))
    );
    s.receive_where(
        |a| matches!(a, KubeAction::Delegate(Delegate::OpenUrl(u)) if u.starts_with("http://localhost:")),
        |_| {},
    );
    s.advance(Duration::from_secs(3));
    receive_toast(&mut s);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s14_open_again_reuses_the_forward() {
    let mut s = services_store();
    s.send(
        KubeAction::OpenService {
            id: "default/web".into(),
            port: None,
        },
        |_| {},
    );
    s.receive_where(|a| matches!(a, KubeAction::Forwarded(Ok(_))), |_| {});
    s.receive_where(|a| matches!(a, KubeAction::Delegate(_)), |_| {});
    s.send(
        KubeAction::OpenService {
            id: "default/web".into(),
            port: None,
        },
        |_| {},
    );
    s.receive_where(
        |a| matches!(a, KubeAction::Delegate(Delegate::OpenUrl(_))),
        |_| {},
    );
    assert_eq!(s.state().forwards.len(), 1, "no second forward");
    s.advance(Duration::from_secs(3));
    receive_toast(&mut s);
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
        |_| {},
    );
    assert!(s.state().forwards.is_empty());
    assert!(s.state().toast.as_deref().unwrap().contains("no selector"));
    s.advance(Duration::from_secs(3));
    receive_toast(&mut s);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s16_kubernetes_off_names_the_machine_and_offers_turn_on() {
    let mut s = store("busy-20", colima(), Section::Pods);
    appear(&mut s);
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
    appear(&mut s);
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
    s.send(KubeAction::OnAppear, |_| {});
    s.receive_where(|a| matches!(a, KubeAction::Resolved { .. }), |_| {});
    // The world fails every call: the page has an error, never a blank.
    let failed = matches!(s.state().load, Load::Failed(_));
    assert!(failed, "{:?}", s.state().load);
    s.send(KubeAction::Reload, |_| {});
    leave(&mut s);
    s.skip_received();
    s.finish();
}

#[test]
fn kubernetes_s19_a_changed_target_resets_filter_and_selection() {
    let mut s = on();
    s.send(KubeAction::SetNamespace(Some("default".into())), |_| {});
    s.send(KubeAction::SelectPod(Some(pod_id(&s, "redis-0"))), |_| {});
    s.send(KubeAction::TargetChanged(Some(colima())), |_| {});
    assert_eq!(s.state().namespace, None);
    assert!(s.state().selected_pod.is_none());
    assert!(s.state().pods.is_empty());
    s.receive_where(|a| matches!(a, KubeAction::Resolved { .. }), |_| {});
    s.receive_where(|a| matches!(a, KubeAction::Loaded { .. }), |_| {});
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
    s.send(
        KubeAction::SelectPod(Some(pod_id(&s, "coredns-ccb96694c-7xk2p"))),
        |_| {},
    );
    s.send(
        KubeAction::SelectService(Some("kube-system/traefik".into())),
        |_| {},
    );
    s.send(KubeAction::SetNamespace(Some("default".into())), |_| {});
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
    s.send(KubeAction::SelectPod(Some(crash.id())), |_| {});
    s.send(KubeAction::SetPodTab(PodTab::Logs), |_| {});
    s.send(KubeAction::SetPreviousLogs(true), |_| {});
    assert!(s.state().previous_logs);
    // Another pod unticks it.
    s.send(KubeAction::SelectPod(Some(pod_id(&s, "redis-0"))), |_| {});
    assert!(!s.state().previous_logs);
    leave(&mut s);
    s.skip_received();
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
    s.send(
        KubeAction::OpenService {
            id: "default/web".into(),
            port: None,
        },
        |_| {},
    );
    s.receive_where(|a| matches!(a, KubeAction::Forwarded(Ok(_))), |_| {});
    s.receive_where(|a| matches!(a, KubeAction::Delegate(_)), |_| {});
    let id = s.state().forwards[0].id.clone();
    s.send(KubeAction::StopForward(id), |_| {});
    s.receive_where(
        |a| matches!(a, KubeAction::ForwardStopped(_, Ok(()))),
        |_| {},
    );
    assert!(s.state().forwards.is_empty());
    assert_eq!(s.state().toast.as_deref(), Some("Stopped forwarding"));
    s.advance(Duration::from_secs(3));
    receive_toast(&mut s);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s38_turn_on_asks_then_edits_the_machine_and_reads_the_cluster() {
    let mut s = store("busy-20", colima(), Section::Pods);
    appear(&mut s);
    assert_eq!(s.state().load, Load::Off);
    s.send(KubeAction::TurnOnTapped, |_| {});
    let alert = s.state().alert.as_ref().unwrap().clone();
    assert_eq!(alert.title, "Turn on Kubernetes for default?");
    // Cancel changes nothing.
    s.send(KubeAction::Alert(PresentationAction::Dismiss), |_| {});
    assert_eq!(s.state().turn_on, None);
    s.send(KubeAction::TurnOnTapped, |_| {});
    s.send(
        KubeAction::Alert(PresentationAction::Presented(AlertAction::ConfirmTurn)),
        |_| {},
    );
    assert_eq!(s.state().turn_on, Some(TurnOn::Running));
    s.receive_where(|a| matches!(a, KubeAction::TurnFinished(None)), |_| {});
    assert_eq!(s.state().turn_on, Some(TurnOn::Reading));
    s.receive_where(|a| matches!(a, KubeAction::Loaded { .. }), |_| {});
    assert_eq!(s.state().turn_on, None);
    assert_eq!(s.state().load, Load::Loaded);
    assert_eq!(
        s.state().toast.as_deref(),
        Some("Kubernetes is on for default")
    );
    s.advance(Duration::from_secs(3));
    receive_toast(&mut s);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s39_sort_and_filter_the_pods() {
    let mut s = on();
    s.send(KubeAction::SetPodSort(PodSort::Status), |_| {});
    let first = &s.state().visible_pods()[0];
    assert_eq!(status_of(first).shape, PodShape::Triangle, "problems first");
    s.send(KubeAction::SetPodSort(PodSort::Name), |_| {});
    assert_eq!(s.state().visible_pods()[0].name, "api-5f6c7b8d9-lm3np");
    s.send(
        KubeAction::SelectPod(Some(pod_id(&s, "api-5f6c7b8d9-lm3np"))),
        |_| {},
    );
    s.send(KubeAction::SetPodFilter(PodFilter::Running), |_| {});
    assert!(s
        .state()
        .visible_pods()
        .iter()
        .all(|p| p.phase == "Running"));
    assert!(
        s.state().selected_pod.is_none(),
        "a hidden selected pod is unselected"
    );
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s41_the_stats_tab_shows_cpu_and_memory() {
    let mut s = on();
    s.send(KubeAction::SelectPod(Some(pod_id(&s, "redis-0"))), |_| {});
    s.send(KubeAction::SetPodTab(PodTab::Stats), |_| {});
    assert_eq!(s.state().pod_stats, Some(PodStats::Loading));
    s.receive_where(|a| matches!(a, KubeAction::StatsLoaded { .. }), |_| {});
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
    s.send(KubeAction::TurnOffTapped, |_| {});
    assert_eq!(s.state().alert.as_ref().unwrap().title, title);
    s.send(
        KubeAction::Alert(PresentationAction::Presented(AlertAction::ConfirmTurn)),
        |_| {},
    );
    s.receive_where(|a| matches!(a, KubeAction::TurnFinished(None)), |_| {});
    assert_eq!(s.state().load, Load::Off);
    assert_eq!(
        s.state().toast.as_deref(),
        Some("Kubernetes is off for default")
    );
    s.advance(Duration::from_secs(3));
    receive_toast(&mut s);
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
        |_| {},
    );
    s.send(
        KubeAction::OpenService {
            id: "default/web".into(),
            port: None,
        },
        |_| {},
    );
    s.receive_where(|a| matches!(a, KubeAction::Forwarded(Ok(_))), |_| {});
    s.receive_where(|a| matches!(a, KubeAction::Delegate(_)), |_| {});
    s.send(KubeAction::Forwarded(Err(error)), |_| {});
    let failure = s.state().open_failure.clone().unwrap();
    assert_eq!(
        failure.words,
        "Couldn't open web: it has no pods behind it."
    );
    assert!(
        failure.details.contains("without a selector"),
        "kubectl's words are under Details"
    );
    s.advance(Duration::from_secs(3));
    receive_toast(&mut s);
    leave(&mut s);
    s.finish();
}

#[test]
fn kubernetes_s45_finished_pods_fold_at_the_end_and_the_choice_is_kept() {
    let mut s = on();
    assert_eq!(s.state().finished_pods().len(), 2);
    assert_eq!(s.state().active_pods().len(), 8);
    assert!(!s.state().inactive_shown());
    s.send(KubeAction::InactiveFoldToggled, |_| {});
    assert!(s.state().inactive_shown());
    let done = s.state().finished_pods()[0].id();
    s.send(KubeAction::SelectPod(Some(done)), |_| {});
    // Folding closes the detail of a finished pod.
    s.send(KubeAction::InactiveFoldToggled, |_| {});
    s.receive_where(|a| matches!(a, KubeAction::SelectPod(None)), |_| {});
    assert!(s.state().selected_pod.is_none());
    assert!(!s.state().inactive_open);
    leave(&mut s);
    s.finish();
}

fn remote(name: &str) -> Store {
    let mut s = store("remote", context(name), Section::Pods);
    appear(&mut s);
    s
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
    s.send(
        KubeAction::SelectPod(Some(pod_id(&s, "worker-5b7c8d9f6-k2m4n"))),
        |_| {},
    );
    s.send(KubeAction::DeleteTapped, |_| {});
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
    s.send(KubeAction::Reload, |_| {});
    s.receive_where(|a| matches!(a, KubeAction::Loaded { .. }), |_| {});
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
    let run = |name: &str, memory: &Shared<BTreeMap<String, String>>| {
        let mut s = store("remote", context(name), Section::Pods);
        let mut state = s.state().clone();
        state.namespace_memory = memory.clone();
        let deps = Deps::test()
            .with_clients(world("remote"))
            .with_test_clock()
            .with_date(date())
            .with_navigator(Default::default());
        s = TcaStore::with_reducer(state, reducer(), deps);
        s.exhaustivity(Exhaustivity::Off);
        appear(&mut s);
        s
    };
    let mut first = run("eks-staging", &memory);
    first.send(KubeAction::SetNamespace(Some("staging".into())), |_| {});
    leave(&mut first);
    first.skip_received();
    first.finish();
    let mut again = run("eks-staging", &memory);
    assert_eq!(again.state().namespace.as_deref(), Some("staging"));
    leave(&mut again);
    again.finish();
    let mut other = run("kind-dev", &memory);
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
    appear(&mut s);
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

/// Cancel on the delete question closes it and changes nothing else; the pod stays selected and listed.
#[test]
fn kubernetes_s08_cancel_closes_the_question_and_changes_nothing_exhaustive() {
    let (mut s, id) = delete_store();
    s.send(KubeAction::DeleteTapped, |_| {});
    s.exhaustivity(Exhaustivity::On);
    s.send(KubeAction::Alert(PresentationAction::Dismiss), |st| {
        st.alert = Default::default();
    });
    assert_eq!(s.state().selected_pod.as_deref(), Some(id.as_str()));
    assert_eq!(s.state().pods.len(), 10);
    s.exhaustivity(Exhaustivity::Off);
    leave(&mut s);
    s.finish();
}

/// The sort and the filter are plain state changes with no effect: each send names exactly what moved.
#[test]
fn kubernetes_s44_sort_and_filter_change_only_their_own_field_exhaustive() {
    use desk_state::kube::{PodFilter, PodSort};
    let mut s = on();
    s.exhaustivity(Exhaustivity::On);
    s.send(KubeAction::SetPodSort(PodSort::Age), |st| {
        st.pod_sort = PodSort::Age
    });
    s.send(KubeAction::SetPodFilter(PodFilter::Running), |st| {
        st.pod_filter = PodFilter::Running
    });
    s.send(KubeAction::SetPodSort(PodSort::Name), |st| {
        st.pod_sort = PodSort::Name
    });
    s.exhaustivity(Exhaustivity::Off);
    leave(&mut s);
    s.finish();
}
