// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Kubernetes pages of a remote cluster (R07, `desk_state::kube_more`) on the big fake world `k8s-big` (1550 pods in 53 namespaces).
//! Cases: `docs/test-cases-kube-remote.md` (`CASE-KRM-*`). The stores are not exhaustive: each test states what it is about.

use desk_model::*;
use desk_state::kube::*;
use desk_state::kube_more::*;
use desk_state::{Deps, Exhaustivity, PresentationAction, RecordingHost, Shared, TcaStore};
use std::collections::BTreeMap;
use std::time::Duration;

type Store = TcaStore<KubeState, KubeAction>;

fn big() -> TargetId {
    TargetId::kube(DEFAULT_KUBECONFIG, "sbase-dev")
}

/// The date of the fake world: 2026-12-01 09:00 UTC.
fn date() -> std::sync::Arc<dyn desk_state::DateClient> {
    std::sync::Arc::new(desk_state::ConstantDate(
        std::time::UNIX_EPOCH + Duration::from_secs(1_796_115_600),
    ))
}

fn store_on(
    world: &str,
    target: TargetId,
    section: Section,
) -> (Store, RecordingHost, desk_fakes::World) {
    let w = desk_fakes::World::load(world)
        .unwrap()
        .with_delay(Duration::ZERO);
    let mut state = KubeState::new(Shared::new(Some(target)), section);
    state.namespace_memory = Shared::new(BTreeMap::new());
    let host = RecordingHost::new();
    let deps = Deps::test()
        .with_clients(w.clients())
        .with_test_clock()
        .with_date(date())
        .with_host(std::sync::Arc::new(host.clone()))
        .with_navigator(Default::default());
    let mut s = TcaStore::with_reducer(state, reducer(), deps);
    s.exhaustivity(Exhaustivity::Off);
    s.send(KubeAction::OnAppear, |_| {});
    s.skip_received();
    (s, host, w)
}

fn page(section: Section) -> Store {
    store_on("k8s-big", big(), section).0
}

fn send(s: &mut Store, a: KubeAction) {
    s.send(a, |_| {});
    s.skip_received();
}

fn more(s: &mut Store, a: MoreAction) {
    send(s, KubeAction::More(a));
}

fn done(mut s: Store) {
    s.send(KubeAction::OnDisappear, |_| {});
    s.skip_in_flight();
}

#[test]
fn case_krm_01_the_big_list_is_read_once_and_listed_whole() {
    let s = page(Section::Pods);
    assert_eq!(s.state().load, Load::Loaded);
    assert_eq!(s.state().pods.len(), 1550);
    assert_eq!(
        s.state().namespaces.len(),
        54,
        "53 namespaces of pods and kube-system"
    );
    let listed = s.state().listed_pods();
    assert_eq!(listed.len(), 1550);
    let active: Vec<_> = listed.iter().filter(|p| !is_finished(p)).collect();
    println!(
        "first {} last {}",
        active[0].id(),
        active[active.len() - 1].id()
    );
    done(s);
}

#[test]
fn case_krm_03_search_narrows_by_name_namespace_node_or_status() {
    let mut s = page(Section::Pods);
    more(&mut s, MoreAction::SetSearch("CHECKOUT team-07".into()));
    let listed = s.state().listed_pods();
    assert!(!listed.is_empty());
    assert!(listed
        .iter()
        .all(|p| p.name.contains("checkout") && p.namespace == "team-07"));
    more(&mut s, MoreAction::SetSearch("crashloop".into()));
    assert!(s
        .state()
        .listed_pods()
        .iter()
        .all(|p| p.phase == "CrashLoopBackOff"));
    more(&mut s, MoreAction::SetSearch("node-3".into()));
    assert!(s
        .state()
        .listed_pods()
        .iter()
        .all(|p| p.node.as_deref() == Some("node-3")));
    more(&mut s, MoreAction::SetSearch("zzz-nothing".into()));
    assert!(s.state().listed_pods().is_empty());
    done(s);
}

#[test]
fn case_krm_04_a_column_title_sorts_and_a_second_press_turns_it_round() {
    let mut s = page(Section::Pods);
    more(&mut s, MoreAction::SortColumn(PodColumn::Restarts));
    let first = s.state().listed_pods();
    assert!(
        first.windows(2).all(|w| w[0].restarts >= w[1].restarts),
        "most restarts first"
    );
    more(&mut s, MoreAction::SortColumn(PodColumn::Restarts));
    let second = s.state().listed_pods();
    assert!(second.windows(2).all(|w| w[0].restarts <= w[1].restarts));
    more(&mut s, MoreAction::SortColumn(PodColumn::Namespace));
    assert!(s
        .state()
        .listed_pods()
        .windows(2)
        .all(|w| w[0].namespace <= w[1].namespace));
    done(s);
}

#[test]
fn case_krm_05_failing_pods_are_counted_and_filtered() {
    let mut s = page(Section::Pods);
    let failing = s.state().failing_count();
    assert!(failing > 20, "the big world has failing pods: {failing}");
    more(&mut s, MoreAction::SetFailingOnly(true));
    let listed = s.state().listed_pods();
    assert_eq!(listed.len(), failing);
    assert!(listed
        .iter()
        .all(|p| p.phase != "Running" && p.phase != "Succeeded"));
    let now = s.state().now;
    let young = Pod {
        phase: "Pending".into(),
        created: now - std::time::Duration::from_secs(30),
        ..listed[0].clone()
    };
    assert!(
        !is_failing(&young, now),
        "a pod pending for 30 s is not failing yet"
    );
    done(s);
}

#[test]
fn case_krm_07_selecting_a_pod_reads_its_whole_and_its_events() {
    let mut s = page(Section::Pods);
    let pod = s
        .state()
        .pods
        .iter()
        .find(|p| p.phase == "CrashLoopBackOff")
        .unwrap()
        .clone();
    send(&mut s, KubeAction::SelectPod(Some(pod.id())));
    more(&mut s, MoreAction::LoadPodInfo);
    let info = s.state().more.info.clone().unwrap();
    assert_eq!(info.pod_id, pod.id());
    let detail = info.detail.unwrap().unwrap();
    assert_eq!(detail.pod.name, pod.name);
    assert_eq!(detail.owner.as_ref().unwrap().0, "ReplicaSet");
    assert!(detail.containers[0].state.contains("CrashLoopBackOff"));
    let events = info.events.unwrap().unwrap();
    assert!(events
        .iter()
        .any(|e| e.is_warning() && e.reason == "BackOff"));
    // Another pod clears it; the view asks again.
    send(&mut s, KubeAction::SelectPod(None));
    assert_eq!(s.state().more.info, None);
    done(s);
}

#[test]
fn case_krm_08_env_from_secrets_shows_by_reference_only() {
    let mut s = page(Section::Pods);
    let pod = s
        .state()
        .pods
        .iter()
        .find(|p| p.phase == "Running" && p.namespace == "team-03")
        .unwrap()
        .clone();
    send(&mut s, KubeAction::SelectPod(Some(pod.id())));
    more(&mut s, MoreAction::LoadPodInfo);
    let detail = s
        .state()
        .more
        .info
        .clone()
        .unwrap()
        .detail
        .unwrap()
        .unwrap();
    let env = &detail.containers[0].env;
    let secret = env.iter().find(|e| e.name == "DB_PASSWORD").unwrap();
    assert!(matches!(secret.value, EnvValue::Secret { .. }));
    assert!(secret.value.words().starts_with("from Secret "));
    assert!(
        !format!("{detail:?}").contains("fake-"),
        "no secret value in the pod's detail"
    );
    done(s);
}

#[test]
fn case_krm_11_the_yaml_tab_reads_the_pod_once() {
    let mut s = page(Section::Pods);
    let pod = s.state().pods[0].clone();
    send(&mut s, KubeAction::SelectPod(Some(pod.id())));
    send(&mut s, KubeAction::SetPodTab(PodTab::Yaml));
    let (id, yaml) = s.state().more.yaml.clone().unwrap();
    assert_eq!(id, pod.id());
    let yaml = yaml.unwrap().unwrap();
    assert!(yaml.contains("kind: Pod"));
    assert!(yaml.contains(&format!("name: {}", pod.name)));
    done(s);
}

#[test]
fn case_krm_12_exec_runs_one_command_and_keeps_its_output() {
    let mut s = page(Section::Pods);
    let pod = s
        .state()
        .pods
        .iter()
        .find(|p| p.phase == "Running")
        .unwrap()
        .clone();
    send(&mut s, KubeAction::SelectPod(Some(pod.id())));
    send(&mut s, KubeAction::SetPodTab(PodTab::Terminal));
    more(&mut s, MoreAction::SetExecCommand("hostname".into()));
    more(&mut s, MoreAction::RunExec);
    let pane = s.state().more.exec.clone().unwrap();
    assert!(!pane.running);
    assert_eq!(
        pane.command, "",
        "the field is cleared for the next command"
    );
    let run = &pane.runs[0];
    assert_eq!(run.command, "hostname");
    let out = run.output.clone().unwrap();
    assert_eq!(out.stdout.trim(), pod.name);
    assert_eq!(out.code, 0);
    more(&mut s, MoreAction::SetExecCommand("nosuch".into()));
    more(&mut s, MoreAction::RunExec);
    let out = s.state().more.exec.clone().unwrap().runs[1]
        .output
        .clone()
        .unwrap();
    assert_eq!(out.code, 127);
    assert!(out.stderr.contains("not found"));
    // A shell in the system terminal: the fake world opens nothing and says what it would run.
    more(&mut s, MoreAction::OpenShellTapped);
    assert_eq!(s.state().toast.as_deref(), Some(SHELL_OPENED));
    done(s);
}

#[test]
fn case_krm_13_a_pod_port_is_forwarded_and_opened() {
    let (mut s, host, _w) = store_on("k8s-big", big(), Section::Pods);
    let pod = s
        .state()
        .pods
        .iter()
        .find(|p| p.phase == "Running")
        .unwrap()
        .clone();
    send(&mut s, KubeAction::SelectPod(Some(pod.id())));
    more(&mut s, MoreAction::ForwardPodPort(8080));
    let f = s.state().forwards.last().unwrap().clone();
    assert_eq!(f.service, format!("pod/{}", pod.name));
    assert_eq!(
        host.opened(),
        vec![format!("http://localhost:{}", f.local_port)]
    );
    assert!(s
        .state()
        .toast
        .as_deref()
        .unwrap()
        .starts_with("Forwarding localhost:"));
    done(s);
}

#[test]
fn case_krm_14_restart_asks_then_deletes_the_pod() {
    let mut s = page(Section::Pods);
    let pod = s
        .state()
        .pods
        .iter()
        .find(|p| p.phase == "Running")
        .unwrap()
        .clone();
    send(&mut s, KubeAction::SelectPod(Some(pod.id())));
    more(&mut s, MoreAction::LoadPodInfo);
    more(&mut s, MoreAction::RestartPodTapped);
    let alert = s.state().alert.as_ref().unwrap().clone();
    assert_eq!(alert.title, format!("Restart pod {}?", pod.name));
    assert!(alert
        .message
        .unwrap()
        .contains("its controller starts a new one"));
    send(
        &mut s,
        KubeAction::Alert(PresentationAction::Presented(AlertAction::ConfirmRestart(
            pod.id(),
        ))),
    );
    assert_eq!(s.state().selected_pod, None);
    assert!(
        s.state().pods.iter().all(|p| p.id() != pod.id()),
        "the old pod went; its controller made a new one"
    );
    assert_eq!(s.state().pods.len(), 1550);
    done(s);
}

#[test]
fn case_krm_15_workloads_list_each_kind_with_ready_of_desired() {
    let mut s = page(Section::Workloads);
    assert_eq!(s.state().load, Load::Loaded);
    let deployments = s.state().visible_workloads();
    assert!(!deployments.is_empty());
    assert!(deployments
        .iter()
        .all(|w| w.kind == WorkloadKind::Deployment));
    assert!(
        deployments.iter().any(|w| !w.healthy()),
        "some are not fully ready"
    );
    for kind in WorkloadKind::ALL {
        more(&mut s, MoreAction::SetWorkloadKind(kind));
        assert!(!s.state().visible_workloads().is_empty(), "{kind:?}");
    }
    more(&mut s, MoreAction::SetWorkloadKind(WorkloadKind::CronJob));
    assert!(s.state().visible_workloads()[0].schedule.is_some());
    assert!(s.state().subtitle().starts_with("Workloads · "));
    done(s);
}

#[test]
fn case_krm_16_scale_a_deployment() {
    let mut s = page(Section::Workloads);
    let w = s
        .state()
        .visible_workloads()
        .into_iter()
        .find(|w| w.namespace == "default" && w.desired >= 1)
        .unwrap();
    more(&mut s, MoreAction::Select(Some(w.id())));
    more(&mut s, MoreAction::ScaleTapped);
    assert_eq!(s.state().more.scale.as_ref().unwrap().replicas, w.desired);
    more(&mut s, MoreAction::SetScale(w.desired + 2));
    more(&mut s, MoreAction::ScaleConfirmed);
    assert_eq!(s.state().more.scale, None);
    assert_eq!(
        s.state().toast,
        Some(format!("Scaled {} to {}", w.name, w.desired + 2))
    );
    let after = s.state().workload_detail().unwrap();
    assert_eq!(after.desired, w.desired + 2, "read again after the scale");
    done(s);
}

#[test]
fn case_krm_17_rollout_restart_asks_first() {
    let mut s = page(Section::Workloads);
    let w = s.state().visible_workloads()[0].clone();
    more(&mut s, MoreAction::Select(Some(w.id())));
    more(&mut s, MoreAction::RolloutTapped);
    assert_eq!(
        s.state().alert.as_ref().unwrap().title,
        format!("Restart {}?", w.name)
    );
    send(
        &mut s,
        KubeAction::Alert(PresentationAction::Presented(AlertAction::ConfirmRollout(
            w.id(),
        ))),
    );
    assert_eq!(s.state().toast, Some(format!("Restarting {}", w.name)));
    done(s);
}

#[test]
fn case_krm_18_a_workload_lists_its_pods() {
    let mut s = page(Section::Workloads);
    let w = s
        .state()
        .visible_workloads()
        .into_iter()
        .find(|w| w.desired > 1)
        .unwrap();
    more(&mut s, MoreAction::Select(Some(w.id())));
    let pods = s.state().more.workload_pods.clone().unwrap().unwrap();
    assert_eq!(pods.len() as u32, w.desired);
    assert!(pods.iter().all(|p| p.namespace == w.namespace));
    done(s);
}

#[test]
fn case_krm_20_ingresses_open_their_host() {
    let (mut s, host, _w) = store_on("k8s-big", big(), Section::Ingresses);
    let list = s.state().visible_ingresses();
    let web = list.iter().find(|i| i.name == "web").unwrap();
    assert_eq!(
        web.url().as_deref(),
        Some("https://web.default.example.test/")
    );
    more(&mut s, MoreAction::OpenIngress("default/web".into()));
    assert_eq!(
        host.opened(),
        vec!["https://web.default.example.test/".to_string()]
    );
    done(s);
}

#[test]
fn case_krm_21_config_maps_list_keys_and_values() {
    let s = page(Section::ConfigMaps);
    let list = s.state().visible_config_maps();
    assert!(list.iter().any(|c| c.name == "kube-root-ca.crt"));
    assert!(list
        .iter()
        .any(|c| c.data.get("LOG_LEVEL").map(String::as_str) == Some("info")));
    done(s);
}

#[test]
fn case_krm_22_a_secret_value_shows_only_when_asked_and_goes_on_hide() {
    let mut s = page(Section::Secrets);
    let secret = s
        .state()
        .visible_secrets()
        .into_iter()
        .find(|x| x.kind == "Opaque")
        .unwrap();
    assert!(
        format!("{:?}", s.state().more.resources)
            .find("fake-")
            .is_none(),
        "the list holds no value"
    );
    let id = format!("{}/{}", secret.namespace, secret.name);
    more(&mut s, MoreAction::Select(Some(id.clone())));
    more(
        &mut s,
        MoreAction::Reveal {
            secret_id: id.clone(),
            key: "password".into(),
        },
    );
    let r = s.state().more.revealed.clone().unwrap();
    assert_eq!(r.key, "password");
    assert!(r.value.unwrap().unwrap().starts_with("fake-"));
    more(&mut s, MoreAction::CopyValue);
    assert_eq!(s.state().toast.as_deref(), Some("Copied the value"));
    more(&mut s, MoreAction::Hide);
    assert_eq!(s.state().more.revealed, None);
    more(
        &mut s,
        MoreAction::Reveal {
            secret_id: id,
            key: "username".into(),
        },
    );
    send(&mut s, KubeAction::OnDisappear);
    assert_eq!(s.state().more.revealed, None, "leaving the page hides it");
    s.skip_in_flight();
}

#[test]
fn case_krm_23_nodes_with_their_use() {
    let s = page(Section::Nodes);
    let nodes = s.state().visible_nodes();
    assert_eq!(nodes.len(), 8);
    let metrics = s
        .state()
        .more
        .resources
        .as_ref()
        .unwrap()
        .node_metrics
        .clone()
        .unwrap();
    assert!(!metrics.is_empty());
    assert_eq!(s.state().subtitle(), "Nodes · 8 in the cluster");
    done(s);
}

#[test]
fn case_krm_24_events_warnings_first_and_all_on_request() {
    let mut s = page(Section::Events);
    let warnings = s.state().visible_events();
    assert!(!warnings.is_empty());
    assert!(
        warnings.iter().all(|e| e.is_warning()),
        "Warnings Only by default"
    );
    more(&mut s, MoreAction::SetWarningsOnly(false));
    let all = s.state().visible_events();
    assert!(all.len() > warnings.len());
    assert!(
        all.windows(2).all(|w| w[0].last_seen >= w[1].last_seen),
        "newest first"
    );
    done(s);
}

#[test]
fn case_krm_27_cluster_health_from_one_list_per_kind() {
    let w = desk_fakes::World::load("k8s-big").unwrap();
    let clients = w.clients();
    let now = Timestamp::from(date().now());
    let h =
        futures_lite::future::block_on(read_health(clients.kube.as_ref(), &big(), now)).unwrap();
    assert_eq!((h.nodes, h.pods), (8, 1550));
    assert!(h.nodes_ready <= h.nodes);
    assert!(h.usage.is_some(), "the fake has metrics");
    assert!(h.failing_count > 20 && h.failing_pods.len() == HEALTH_LIST);
    assert!(!h.workloads_not_ready.is_empty());
    assert!(!h.warnings.is_empty() && h.warnings.len() <= HEALTH_LIST);
    assert_eq!(h.namespaces, 54);
    assert_eq!(h.version.as_deref(), Some("v1.31.4"));
}

#[test]
fn case_krm_28_failures_read_plainly() {
    let mut s = page(Section::Workloads);
    let w = s.state().visible_workloads()[0].clone();
    more(&mut s, MoreAction::Select(Some(w.id())));
    send(
        &mut s,
        KubeAction::More(MoreAction::Scaled {
            name: w.name.clone(),
            replicas: 3,
            result: Err(DeskError::new(
                ErrorCode::CommandFailed,
                "Error from server (Forbidden): deployments.apps is forbidden",
            )),
        }),
    );
    assert_eq!(
        s.state().toast,
        Some(format!("Couldn't scale {}: Kubernetes refused it.", w.name))
    );
    done(s);
}

#[test]
fn case_krm_06_a_quiet_reload_keeps_the_list_and_the_selection() {
    let mut s = page(Section::Pods);
    let pod = s.state().pods[10].clone();
    send(&mut s, KubeAction::SelectPod(Some(pod.id())));
    s.send(KubeAction::ReloadQuietly, |_| {});
    assert_eq!(s.state().load, Load::Loaded, "no loading screen");
    assert_eq!(s.state().pods.len(), 1550, "the list stays while it reads");
    s.skip_received();
    assert_eq!(s.state().selected_pod, Some(pod.id()));
    done(s);
}

fn overview_health(world: &str, target: TargetId) -> desk_state::overview::OverviewState {
    use desk_state::overview::{self, OverviewAction as O, OverviewState};
    let w = desk_fakes::World::load(world)
        .unwrap()
        .with_delay(Duration::ZERO);
    let deps = Deps::test()
        .with_clients(w.clients())
        .with_test_clock()
        .with_date(date())
        .with_navigator(Default::default());
    let mut s = TcaStore::with_reducer(
        OverviewState::new(Some(target), None),
        overview::reducer(),
        deps,
    );
    s.exhaustivity(Exhaustivity::Off);
    s.send(O::OnAppear, |_| {});
    for _ in 0..20 {
        s.skip_received();
        std::thread::sleep(Duration::from_millis(5));
    }
    s.send(O::HealthWanted, |_| {});
    for _ in 0..20 {
        s.skip_received();
        if s.state().health.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let state = s.state().clone();
    s.skip_in_flight();
    state
}

#[test]
fn case_krm_25_the_overview_of_a_cluster_has_its_health() {
    let st = overview_health("k8s-big", big());
    let h = st.health.unwrap().unwrap();
    assert_eq!(h.pods, 1550);
    assert!(h.failing_count > 0);
}

#[test]
fn case_krm_26_a_colima_machine_with_kubernetes_has_the_same_health() {
    let st = overview_health("k8s-on", TargetId::colima("default"));
    assert_eq!(
        st.health_target(),
        Some(TargetId::kube(DEFAULT_KUBECONFIG, "colima"))
    );
    let h = st.health.unwrap().unwrap();
    assert!(h.nodes >= 1 && h.pods > 0);
}

/// One meaning of failing (kube-remote-S05): the sidebar's Pods badge, the Pods page's Failing button with every namespace on show and
/// the Overview's health card count the same pods; picked namespace, the button counts that namespace's failing pods, which Failing
/// Only then lists. A running pod with a container not ready yet is not failing; CrashLoopBackOff, Error, ImagePullBackOff and a pod
/// pending for more than five minutes are.
#[test]
fn case_krm_05b_one_failing_count_for_badge_page_and_overview() {
    use desk_state::shell::{ShellAction, ShellPage, ShellState};
    let w = desk_fakes::World::load("k8s-big")
        .unwrap()
        .with_delay(Duration::ZERO);
    let clients = w.clients();
    let now = Timestamp::from(date().now());
    // The page.
    let mut s = page(Section::Pods);
    let on_page = s.state().failing_count();
    // The Overview.
    let h =
        futures_lite::future::block_on(read_health(clients.kube.as_ref(), &big(), now)).unwrap();
    assert_eq!(h.failing_count, on_page, "Overview and page");
    // The sidebar: the shell of the cluster's connection reads its badges.
    let deps = Deps::test()
        .with_clients(clients.clone())
        .with_test_clock()
        .with_date(date())
        .with_navigator(Default::default());
    let conn = desk_state::shell::ConnId::Target(big());
    let shell = ShellState::default().locked_to(conn);
    let mut sh = TcaStore::with_reducer(
        desk_state::app::RootState {
            shell,
            ..Default::default()
        },
        desk_state::app::root_reducer(),
        deps,
    );
    sh.exhaustivity(Exhaustivity::Off);
    sh.send(
        desk_state::app::RootAction::Shell(ShellAction::Load),
        |_| {},
    );
    sh.skip_received();
    assert_eq!(
        sh.state().shell.badge(ShellPage::Pods) as usize,
        on_page,
        "badge and page"
    );
    sh.skip_in_flight();
    // In one namespace the button counts that namespace, and Failing Only lists exactly those.
    let ns = s
        .state()
        .pods
        .iter()
        .find(|p| is_failing(p, now))
        .unwrap()
        .namespace
        .clone();
    send(&mut s, KubeAction::SetNamespace(Some(ns.clone())));
    let in_ns = s.state().failing_count();
    assert!(in_ns > 0 && in_ns < on_page);
    send(&mut s, KubeAction::SetPodFilter(PodFilter::Running));
    more(&mut s, MoreAction::SetFailingOnly(true));
    assert_eq!(
        s.state().pod_filter,
        PodFilter::All,
        "Failing Only shows every phase"
    );
    assert_eq!(s.state().listed_pods().len(), in_ns);
    // The words of the definition.
    let base = s.state().listed_pods()[0].clone();
    let with = |phase: &str, ready: u32, age: u64| Pod {
        phase: phase.into(),
        ready,
        total: 2,
        created: now - Duration::from_secs(age),
        ..base.clone()
    };
    assert!(
        !is_failing(&with("Running", 1, 3600), now),
        "running, not ready yet"
    );
    assert!(is_failing(&with("CrashLoopBackOff", 0, 60), now));
    assert!(is_failing(&with("Error", 0, 60), now));
    assert!(is_failing(&with("ImagePullBackOff", 0, 60), now));
    assert!(!is_failing(&with("Pending", 0, 299), now));
    assert!(is_failing(&with("Pending", 0, 301), now));
    assert!(!is_failing(&with("Succeeded", 0, 301), now));
    done(s);
}

/// kube-remote-S01, S06 on the other kinds: a quiet read that brings the same lists changes only the clock, so the page keeps its rows
/// (the revision stays); every kind page has a search, Services too.
#[test]
fn case_krm_06b_a_quiet_read_of_the_same_lists_keeps_the_rows_and_every_kind_searches() {
    for section in [
        Section::Workloads,
        Section::Ingresses,
        Section::ConfigMaps,
        Section::Secrets,
        Section::Nodes,
        Section::Events,
    ] {
        let mut s = page(section);
        let before = s.state().more.revision;
        assert!(before > 0, "{section:?} read");
        let ids = s.state().resource_ids();
        assert!(!ids.is_empty(), "{section:?} lists something");
        send(&mut s, KubeAction::ReloadQuietly);
        assert_eq!(
            s.state().more.revision,
            before,
            "{section:?}: the same lists"
        );
        assert_eq!(s.state().resource_ids(), ids);
        // The search narrows the list to rows that have the words.
        more(&mut s, MoreAction::SetFilter("zz-no-such-thing".into()));
        assert!(s.state().resource_ids().is_empty(), "{section:?} search");
        done(s);
    }
    let mut s = page(Section::Services);
    let all = s.state().visible_services().len();
    assert!(all > 1);
    let first = s.state().visible_services()[0].name.clone();
    more(&mut s, MoreAction::SetFilter(first.clone()));
    let found = s.state().visible_services();
    assert!(!found.is_empty() && found.len() < all);
    assert!(found
        .iter()
        .all(|v| v.name.contains(&first) || v.namespace.contains(&first)));
    done(s);
}

/// kube-remote-S26: the shell writing the same target again (it picks it once more as its lists come in) is no change: the pod picked
/// stays picked and the list does not go back to loading; another target still resets the page.
#[test]
fn case_krm_26b_the_same_target_written_again_keeps_the_selection() {
    let mut s = page(Section::Pods);
    let id = s.state().pods[0].id();
    send(&mut s, KubeAction::SelectPod(Some(id.clone())));
    s.state().target.set(Some(big()));
    s.skip_received();
    assert_eq!(s.state().selected_pod.as_deref(), Some(id.as_str()));
    assert_eq!(s.state().load, Load::Loaded);
    s.state()
        .target
        .set(Some(TargetId::kube(DEFAULT_KUBECONFIG, "other")));
    s.skip_received();
    assert_eq!(s.state().selected_pod, None, "another target resets");
    done(s);
}
