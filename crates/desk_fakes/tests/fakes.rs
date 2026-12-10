//! Tests of the fake worlds. Case ids are in `docs/test-cases-fakes.md`.

use desk_fakes::{default_world_name, world_for_host, World, LINUX_WORLD_NAMES, WORLD_NAMES};
use desk_model::*;
use futures_lite::future::block_on;
use std::time::Duration;

fn world(name: &str) -> (World, DeskClients) {
    let w = World::load(name).unwrap_or_else(|e| panic!("{e}"));
    let c = w.clients();
    (w, c)
}

fn colima(name: &str) -> TargetId {
    TargetId::colima(name)
}

fn drain<T: Send + 'static>(rx: EventStream<T>) -> Vec<DeskResult<T>> {
    let mut out = vec![];
    while let Ok(item) = block_on(rx.recv()) {
        out.push(item);
    }
    out
}

fn ssh(alias: &str) -> TargetId {
    // prod-1 is stored as deploy@prod-1; the other hosts are plain aliases.
    let user = (alias == "prod-1").then(|| "deploy".to_string());
    TargetId::docker(&DockerEndpoint::Ssh {
        destination: SshDestination {
            user,
            host: alias.into(),
            port: None,
        },
        socket: None,
    })
}

#[test]
fn every_world_loads_and_prints_a_summary() {
    for name in WORLD_NAMES {
        let w = World::load(name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(w.name(), name);
        println!("{}", w.summary());
    }
    assert!(World::load("nope").unwrap_err().contains("busy-20"));
}

#[test]
fn a_world_loads_by_path() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/worlds/empty.json"
    );
    let w = World::load(path).unwrap();
    assert_eq!(w.name(), "empty");
}

#[test]
fn case_fakes_01_busy_20_has_the_swift_content() {
    let (_, c) = world("busy-20");
    let id = colima("default");
    let containers = block_on(c.containers.list(&id)).unwrap();
    assert_eq!(containers.len(), 20);
    let web = containers.iter().find(|x| x.name == "shop-web-1").unwrap();
    assert_eq!(
        (web.state, web.image.as_str(), web.ports[0].host_port),
        (ContainerState::Running, "nginx:1.27", Some(8080))
    );
    let (projects, loose) = ComposeProject::group(&containers);
    assert_eq!(
        projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["blog", "metrics", "shop"]
    );
    assert_eq!(loose.len(), 6);
    assert_eq!(block_on(c.images.list(&id)).unwrap().len(), 12);
    assert_eq!(block_on(c.volumes.list(&id)).unwrap().len(), 6);
    assert_eq!(block_on(c.networks.list(&id)).unwrap().len(), 4);
    let machines = block_on(c.machines.list()).unwrap();
    assert_eq!(
        machines
            .iter()
            .map(|m| (m.name.as_str(), m.status))
            .collect::<Vec<_>>(),
        [
            ("default", MachineStatus::Running),
            ("work", MachineStatus::Stopped)
        ]
    );
}

#[test]
fn case_fakes_02_stopping_a_container_shows_it_stopped() {
    let (_, c) = world("busy-20");
    let id = colima("default");
    block_on(c.containers.act(&id, "shop-web-1", ContainerAction::Stop)).unwrap();
    let web = block_on(c.containers.list(&id))
        .unwrap()
        .into_iter()
        .find(|x| x.name == "shop-web-1")
        .unwrap();
    assert_eq!(web.state, ContainerState::Exited);
    block_on(c.containers.act(&id, "shop-web-1", ContainerAction::Start)).unwrap();
    let d = block_on(c.containers.inspect(&id, "shop-web-1")).unwrap();
    assert!(d.container.state.is_running() && d.ip_address.is_some());
}

#[test]
fn case_fakes_03_remove_needs_force_for_a_running_container() {
    let (_, c) = world("busy-20");
    let id = colima("default");
    let err = block_on(c.containers.remove(&id, "shop-web-1", false)).unwrap_err();
    assert_eq!(err.code, ErrorCode::InUse);
    block_on(c.containers.remove(&id, "hello-alpine", false)).unwrap();
    block_on(c.containers.remove(&id, "shop-web-1", true)).unwrap();
    let names: Vec<String> = block_on(c.containers.list(&id))
        .unwrap()
        .into_iter()
        .map(|x| x.name)
        .collect();
    assert_eq!(names.len(), 18);
    assert!(!names.contains(&"hello-alpine".to_string()));
    assert_eq!(
        block_on(c.containers.inspect(&id, "hello-alpine"))
            .unwrap_err()
            .code,
        ErrorCode::ContainerNotFound
    );
}

#[test]
fn case_fakes_04_a_compose_project_action_gives_a_result_per_member() {
    let (_, c) = world("busy-20");
    let id = colima("default");
    let results = block_on(
        c.containers
            .project_action(&id, "shop", ContainerAction::Stop),
    )
    .unwrap();
    assert_eq!(results.len(), 6);
    let migrate = results.iter().find(|r| r.name == "shop-migrate-1").unwrap();
    assert_eq!(migrate.outcome, MemberOutcome::Skipped, "already exited");
    assert_eq!(
        results
            .iter()
            .filter(|r| r.outcome == MemberOutcome::Done)
            .count(),
        5
    );
    let shop_running = block_on(c.containers.list(&id))
        .unwrap()
        .iter()
        .filter(|x| x.compose_project.as_deref() == Some("shop") && x.state.is_running())
        .count();
    assert_eq!(shop_running, 0);
    let started = block_on(
        c.containers
            .project_action(&id, "metrics", ContainerAction::Start),
    )
    .unwrap();
    let proxy = started
        .iter()
        .find(|r| r.name == "metrics-proxy-1")
        .unwrap();
    assert_eq!(
        (proxy.outcome, proxy.performed.as_deref()),
        (MemberOutcome::Done, Some("unpause")),
        "a paused member is unpaused"
    );
}

#[test]
fn case_fakes_05_a_pull_shows_progress_then_the_image_appears() {
    let (_, c) = world("busy-20");
    let id = colima("default");
    assert!(!block_on(c.images.list(&id))
        .unwrap()
        .iter()
        .any(|i| i.tags.contains(&"busybox:1.37".to_string())));
    let rx = block_on(c.images.pull(&id, "busybox:1.37")).unwrap();
    let ops = block_on(c.operations.current());
    assert_eq!(
        (ops[0].kind, ops[0].subject.as_deref()),
        (OperationKind::Pull, Some("busybox:1.37"))
    );
    let items: Vec<PullProgress> = drain(rx).into_iter().map(|r| r.unwrap()).collect();
    assert!(items
        .iter()
        .any(|p| p.status == "Downloading" && p.total_bytes.is_some()));
    assert_eq!(
        items.last().unwrap().status,
        "Status: Downloaded newer image for busybox:1.37"
    );
    assert!(block_on(c.images.list(&id))
        .unwrap()
        .iter()
        .any(|i| i.tags.contains(&"busybox:1.37".to_string())));
    assert_eq!(
        block_on(c.operations.current())[0].state,
        OperationState::Succeeded
    );
}

#[test]
fn case_fakes_06_a_pull_of_an_unknown_image_fails_and_adds_nothing() {
    let (_, c) = world("busy-20");
    let id = colima("default");
    let before = block_on(c.images.list(&id)).unwrap().len();
    let items = drain(block_on(c.images.pull(&id, "does-not-exist/x")).unwrap());
    assert_eq!(
        items.last().unwrap().as_ref().unwrap_err().code,
        ErrorCode::ImageNotFound
    );
    assert_eq!(block_on(c.images.list(&id)).unwrap().len(), before);
    assert_eq!(
        block_on(c.operations.current())[0].state,
        OperationState::Failed
    );
}

#[test]
fn case_fakes_07_images_in_use_stay_and_prune_takes_the_dangling_one() {
    let (_, c) = world("busy-20");
    let id = colima("default");
    assert_eq!(
        block_on(c.images.remove(&id, "nginx:1.27", false))
            .unwrap_err()
            .code,
        ErrorCode::InUse
    );
    let pruned = block_on(c.images.prune(&id, false)).unwrap();
    assert_eq!(
        (pruned.deleted.len(), pruned.reclaimed_bytes),
        (1, 88 << 20)
    );
    block_on(c.images.remove(&id, "ubuntu:24.04", false)).unwrap_err();
    assert_eq!(block_on(c.images.list(&id)).unwrap().len(), 11);
}

#[test]
fn case_fakes_08_volumes_create_remove_and_prune() {
    let (_, c) = world("busy-20");
    let id = colima("default");
    let v = block_on(c.volumes.create(&id, "cache-data")).unwrap();
    assert_eq!(v.mountpoint, "/var/lib/docker/volumes/cache-data/_data");
    assert_eq!(
        block_on(c.volumes.remove(&id, "shop_db-data", false))
            .unwrap_err()
            .code,
        ErrorCode::InUse
    );
    block_on(c.volumes.remove(&id, "cache-data", false)).unwrap();
    let pruned = block_on(c.volumes.prune(&id)).unwrap();
    assert_eq!(pruned.deleted, ["scratch"]);
    assert_eq!(block_on(c.volumes.list(&id)).unwrap().len(), 5);
}

#[test]
fn case_fakes_09_networks_built_in_cannot_go() {
    let (_, c) = world("busy-20");
    let id = colima("default");
    assert_eq!(
        block_on(c.networks.remove(&id, "bridge")).unwrap_err().code,
        ErrorCode::InvalidInput
    );
    let mut spec = NetworkCreateSpec::new("lab");
    spec.subnet = Some("172.40.0.0/16".into());
    let n = block_on(c.networks.create(&id, spec)).unwrap();
    assert_eq!(n.subnet.as_deref(), Some("172.40.0.0/16"));
    block_on(c.networks.remove(&id, "lab")).unwrap();
    assert_eq!(block_on(c.networks.list(&id)).unwrap().len(), 4);
}

#[test]
fn case_fakes_10_starting_a_machine_runs_steps_and_a_stop_stops_its_containers() {
    let (_, c) = world("busy-20");
    let work = colima("work");
    block_on(c.machines.start(&work)).unwrap();
    let m = block_on(c.machines.details(&work)).unwrap();
    assert_eq!(m.status, MachineStatus::Running);
    assert_eq!(
        m.docker_socket.as_deref(),
        Some("/tmp/colima-desk-fake/work/docker.sock")
    );
    let ops = block_on(c.operations.current());
    assert_eq!(
        (ops[0].kind, ops[0].state),
        (OperationKind::Start, OperationState::Succeeded)
    );
    assert!(ops[0].steps_done() && ops[0].progress.iter().any(|l| l == "Starting the machine…"));
    block_on(c.machines.stop(&colima("default"))).unwrap();
    let all_stopped = block_on(c.containers.list(&colima("default"))).unwrap_err();
    assert_eq!(all_stopped.code, ErrorCode::MachineNotRunning);
    let ctxs = block_on(c.system.docker_contexts()).unwrap();
    assert!(
        !ctxs.iter().any(|x| x.name == "colima") && ctxs.iter().any(|x| x.name == "colima-work")
    );
}

#[test]
fn case_fakes_11_a_machine_is_created_started_and_a_duplicate_refused() {
    let (_, c) = world("empty");
    assert!(block_on(c.machines.list()).unwrap().is_empty());
    let mut cfg = MachineConfig::new("dev");
    cfg.kubernetes = true;
    cfg.activate = true;
    let id = block_on(c.machines.create(cfg.clone())).unwrap();
    assert_eq!(id, colima("dev"));
    assert_eq!(
        block_on(c.machines.details(&id)).unwrap().status,
        MachineStatus::Running
    );
    let op = &block_on(c.operations.current())[0];
    assert!(op.steps.iter().any(|s| s.step == MachineStep::Download) && op.steps_done());
    assert_eq!(
        block_on(c.machines.create(cfg)).unwrap_err().code,
        ErrorCode::MachineExists
    );
    assert_eq!(
        block_on(c.machines.create(MachineConfig::new("bad name")))
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
    block_on(c.machines.delete(&id, true)).unwrap();
    assert!(block_on(c.machines.list()).unwrap().is_empty());
}

#[test]
fn case_fakes_12_logs_stream_scripted_lines_and_follow_until_dropped() {
    let w = World::load("busy-20")
        .unwrap()
        .with_tick(Duration::from_millis(1));
    let c = w.clients();
    let id = colima("default");
    let opts = LogOptions {
        tail: Some(5),
        follow: false,
        since: None,
        timestamps: true,
    };
    let lines = drain(block_on(c.logs.container(&id, "shop-web-1", opts)).unwrap());
    assert_eq!(lines.len(), 5);
    assert!(lines[0].as_ref().unwrap().text.starts_with("shop-web-1 | "));
    let rx = block_on(c.logs.container(
        &id,
        "shop-web-1",
        LogOptions {
            tail: Some(1),
            ..Default::default()
        },
    ))
    .unwrap();
    for _ in 0..4 {
        block_on(rx.recv()).unwrap().unwrap();
    }
    drop(rx);
    assert_eq!(
        block_on(c.logs.container(&id, "nope", LogOptions::default()))
            .err()
            .unwrap()
            .code,
        ErrorCode::ContainerNotFound
    );
}

#[test]
fn case_fakes_13_stats_stream_for_a_running_container_and_none_for_a_stopped_one() {
    let w = World::load("busy-20")
        .unwrap()
        .with_tick(Duration::from_millis(1));
    let c = w.clients();
    let id = colima("default");
    let rx = block_on(c.stats.container(&id, "shop-db-1")).unwrap();
    let a = block_on(rx.recv()).unwrap().unwrap();
    let b = block_on(rx.recv()).unwrap().unwrap();
    assert!(
        b.time > a.time
            && b.network_rx_bytes > a.network_rx_bytes
            && a.memory_limit_bytes == 8 << 30
    );
    drop(rx);
    assert!(drain(block_on(c.stats.container(&id, "hello-alpine")).unwrap()).is_empty());
    let all = block_on(block_on(c.stats.all(&id)).unwrap().recv())
        .unwrap()
        .unwrap();
    assert_eq!(all.len(), 14, "one sample per running container");
    let vm = block_on(block_on(c.stats.machine(&id)).unwrap().recv())
        .unwrap()
        .unwrap();
    assert!(vm.memory_used_bytes > 0 && vm.memory_used_bytes <= vm.memory_total_bytes);
}

#[test]
fn case_fakes_14_the_terminal_echoes_and_answers_like_a_small_shell() {
    let (_, c) = world("busy-20");
    let id = colima("default");
    let t = block_on(
        c.exec
            .container(&id, "shop-web-1", &["sh".into()], TerminalSize::default()),
    )
    .unwrap();
    let out = t.output();
    let read = |until: &str| {
        let mut text = String::new();
        while !text.contains(until) {
            text.push_str(&String::from_utf8_lossy(&block_on(out.recv()).unwrap()));
        }
        text
    };
    assert!(read("/ # ").contains("sh in shop-web-1"));
    block_on(t.write(b"ls\r")).unwrap();
    let ls = read("/ # ");
    assert!(
        ls.starts_with("ls\r\n") && ls.contains("app/") && ls.contains("etc/"),
        "{ls:?}"
    );
    block_on(t.write(b"ps\r")).unwrap();
    assert!(read("/ # ").contains("COMMAND"));
    block_on(t.write(b"env\r")).unwrap();
    assert!(read("/ # ").contains("PATH=/usr/local/sbin"));
    block_on(t.write(b"cat /etc/hostname\r")).unwrap();
    assert!(read("/ # ").contains("fake-container"));
    block_on(t.write(b"nonsense\r")).unwrap();
    assert!(read("/ # ").contains("nonsense: not found"));
    assert_eq!(block_on(t.exit_code()), None);
    block_on(t.write(b"exit\r")).unwrap();
    assert_eq!(block_on(t.exit_code()), Some(0));
    assert!(block_on(t.write(b"ls\r")).is_err());
    let stopped =
        block_on(
            c.exec
                .container(&id, "hello-alpine", &["sh".into()], TerminalSize::default()),
        );
    assert_eq!(stopped.err().unwrap().code, ErrorCode::InvalidInput);
}

#[test]
fn case_fakes_15_files_of_a_container_list_and_read() {
    let (_, c) = world("busy-20");
    let id = colima("default");
    let root = block_on(c.archive.listing(&id, "docs", "/")).unwrap();
    assert_eq!(
        root.entries
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["app", "bin", "etc", "var"]
    );
    assert_eq!(root.entries[1].link_target.as_deref(), Some("usr/bin"));
    let text = block_on(c.archive.read(&id, "docs", "/etc/hostname", 1024)).unwrap();
    assert_eq!(text, b"fake-container\n");
    assert_eq!(
        block_on(c.archive.read(&id, "docs", "/etc/hostname", 4)).unwrap(),
        b"fake"
    );
    assert!(block_on(c.archive.list(&id, "docs", "/nowhere")).is_err());
    let helper = block_on(c.volumes.open_helper(&id, "scratch")).unwrap();
    assert_eq!(
        block_on(c.archive.list(&id, &helper, "/volume"))
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn case_fakes_16_kubernetes_pods_delete_and_forward() {
    let (_, c) = world("k8s-on");
    let kube = TargetId::kube(DEFAULT_KUBECONFIG, "colima");
    assert_eq!(block_on(c.kube.pods(&kube, None)).unwrap().len(), 10);
    assert_eq!(
        block_on(c.kube.namespaces(&kube)).unwrap(),
        ["default", "kube-system"]
    );
    block_on(c.kube.delete(
        &kube,
        KubeObjectKind::Pod,
        "default",
        "web-7d4b9c8f6d-2xkqj",
    ))
    .unwrap();
    let pods = block_on(c.kube.pods(&kube, Some("default"))).unwrap();
    assert!(
        !pods.iter().any(|p| p.name == "web-7d4b9c8f6d-2xkqj") && pods.len() == 4,
        "a controller replaces the pod"
    );
    block_on(
        c.kube
            .delete(&kube, KubeObjectKind::Pod, "default", "redis-0"),
    )
    .unwrap();
    assert!(
        block_on(c.kube.pods(&kube, Some("default")))
            .unwrap()
            .iter()
            .any(|p| p.name == "redis-0"),
        "a stateful pod keeps its name"
    );
    let f = block_on(c.kube.port_forward(&kube, "default", "web", 80, None)).unwrap();
    assert_eq!(f.url(), "http://localhost:18081");
    assert!(block_on(
        c.kube
            .port_forward(&kube, "default", "kubernetes", 443, None)
    )
    .unwrap_err()
    .message
    .contains("without a selector"));
    block_on(c.kube.stop_port_forward(&f.id)).unwrap();
    let (_, busy) = world("busy-20");
    assert_eq!(
        block_on(busy.kube.pods(&kube, None)).unwrap_err().code,
        ErrorCode::KubernetesOff
    );
}

#[test]
fn case_fakes_17_the_remote_world_lists_every_target() {
    let (_, c) = world("remote");
    let list = block_on(c.connections.list()).unwrap();
    let by = |name: &str| {
        list.iter()
            .find(|s| s.connection.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    for name in [
        "default",
        "work",
        "prod-1",
        "build-box",
        "staging-2",
        "lab-tls",
        "eks-staging",
        "kind-dev",
        "gke-prod",
    ] {
        by(name);
    }
    let prod = by("prod-1");
    assert_eq!(
        (
            &prod.reachability,
            prod.engine_version.as_deref(),
            prod.containers
        ),
        (
            &Reachability::Reachable { latency_ms: 38 },
            Some("29.1.0"),
            Some(14)
        )
    );
    assert_eq!(prod.connection.tags, ["prod"]);
    assert_eq!(by("build-box").containers, Some(6));
    assert_eq!(by("build-box").connection.tags, ["ci"]);
    match &by("staging-2").reachability {
        Reachability::Unreachable { error, since } => {
            assert_eq!(
                (error.code, error.message.as_str()),
                (ErrorCode::Timeout, "Connection timed out after 10 s")
            );
            assert_eq!(
                *since,
                "2026-12-01T07:00:00Z".parse::<Timestamp>().unwrap(),
                "two hours before now"
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        &by("lab-tls").connection.kind,
        TargetKind::Docker {
            endpoint: DockerEndpoint::Tcp { tls: Some(_), .. }
        }
    ));
    match &by("gke-prod").reachability {
        Reachability::Unreachable { error, .. } => {
            assert_eq!(error.code, ErrorCode::KubeAuthExpired)
        }
        other => panic!("{other:?}"),
    }
    let hosts = block_on(c.connections.ssh_hosts()).unwrap();
    assert!(hosts
        .iter()
        .any(|h| h.alias == "build-box" && h.proxy_jump.as_deref() == Some("prod-1")));
    let kc = block_on(c.connections.kubeconfig(None)).unwrap();
    assert_eq!(kc.contexts.len(), 3);
    assert!(kc.contexts.iter().any(|x| x.auth_expired));
    let ctx = block_on(c.connections.importable_docker_contexts()).unwrap();
    assert_eq!(
        ctx.iter().map(|x| x.endpoint.as_str()).collect::<Vec<_>>(),
        ["ssh://ci@ci-runner-1", "tcp://10.0.5.20:2376"]
    );
}

#[test]
fn case_fakes_18_connections_test_add_and_remove() {
    let (_, c) = world("remote");
    let staging = Connection::new(
        "staging-2",
        TargetKind::Docker {
            endpoint: DockerEndpoint::Ssh {
                destination: SshDestination::alias("staging-2"),
                socket: None,
            },
        },
    );
    let r = block_on(c.connections.test(&staging)).unwrap();
    assert!(
        matches!(r.reachability, Reachability::Unreachable { ref error, .. } if error.code == ErrorCode::Timeout)
    );
    let gke = Connection::new(
        "x",
        TargetKind::Kube {
            kubeconfig: DEFAULT_KUBECONFIG.into(),
            context: "gke-prod".into(),
            namespace: None,
        },
    );
    let r = block_on(c.connections.test(&gke)).unwrap();
    assert!(
        matches!(r.reachability, Reachability::Unreachable { ref error, .. } if error.message == "The credentials for gke-prod have expired")
    );
    let eks = Connection::new(
        "x",
        TargetKind::Kube {
            kubeconfig: DEFAULT_KUBECONFIG.into(),
            context: "eks-staging".into(),
            namespace: None,
        },
    );
    let r = block_on(c.connections.test(&eks)).unwrap();
    assert_eq!(r.namespaces, ["default", "kube-system", "staging"]);
    let new = Connection::new(
        "ci-runner-1",
        TargetKind::Docker {
            endpoint: DockerEndpoint::parse("ssh://ci@ci-runner-1").unwrap(),
        },
    );
    let t = block_on(c.connections.test(&new)).unwrap();
    assert!(t.reachability.is_reachable() && t.engine.is_some());
    let id = block_on(c.connections.add(new.clone())).unwrap();
    assert_eq!(id.as_str(), "docker/ssh://ci@ci-runner-1");
    assert_eq!(
        block_on(c.connections.add(new.clone())).unwrap_err().code,
        ErrorCode::InvalidInput,
        "already there"
    );
    assert_eq!(
        block_on(c.connections.importable_docker_contexts())
            .unwrap()
            .len(),
        1,
        "the added one is no longer offered"
    );
    let mut edited = new;
    edited.favourite = true;
    edited.tags = vec!["ci".into()];
    block_on(c.connections.update(edited)).unwrap();
    block_on(c.connections.remove(&id)).unwrap();
    assert_eq!(
        block_on(c.connections.remove(&id)).unwrap_err().code,
        ErrorCode::TargetNotFound
    );
    assert_eq!(
        block_on(c.connections.remove(&colima("default")))
            .unwrap_err()
            .code,
        ErrorCode::Unsupported
    );
}

#[test]
fn case_fakes_19_remote_targets_use_the_same_clients_and_log_activity() {
    let (_, c) = world("remote");
    let prod = ssh("prod-1");
    assert_eq!(block_on(c.containers.list(&prod)).unwrap().len(), 14);
    assert_eq!(
        block_on(c.system.engine_info(&prod)).unwrap().version,
        "29.1.0"
    );
    block_on(c.containers.act(&prod, "api-web-1", ContainerAction::Stop)).unwrap();
    block_on(
        c.containers
            .act(&colima("default"), "shop-web-1", ContainerAction::Stop),
    )
    .unwrap();
    let log = block_on(c.connections.activity(10)).unwrap();
    assert_eq!(log.len(), 1, "only remote actions are logged");
    assert_eq!(
        (
            log[0].target_name.as_str(),
            log[0].action.as_str(),
            &log[0].result
        ),
        ("prod-1", "Stopped container api-web-1", &ActivityResult::Ok)
    );
    let down = block_on(c.containers.list(&ssh("staging-2"))).unwrap_err();
    assert_eq!(
        (down.code, down.message.as_str()),
        (ErrorCode::Timeout, "Connection timed out after 10 s")
    );
    let kube = TargetId::kube(DEFAULT_KUBECONFIG, "gke-prod");
    assert_eq!(
        block_on(c.kube.pods(&kube, None)).unwrap_err().code,
        ErrorCode::KubeAuthExpired
    );
    let eks = TargetId::kube(DEFAULT_KUBECONFIG, "eks-staging");
    assert_eq!(
        block_on(c.kube.pods(&eks, Some("staging"))).unwrap().len(),
        1
    );
    assert_eq!(
        block_on(c.containers.list(&eks)).unwrap_err().code,
        ErrorCode::Unsupported
    );
    assert_eq!(
        block_on(c.machines.stop(&prod)).unwrap_err().code,
        ErrorCode::Unsupported
    );
}

#[test]
fn case_fakes_20_error_empty_and_no_colima_worlds_answer_as_the_swift_ones() {
    let (_, c) = world("error");
    let id = colima("default");
    assert_eq!(
        block_on(c.machines.list()).unwrap_err().code,
        ErrorCode::CommandFailed
    );
    assert!(
        block_on(c.containers.list(&id)).is_err()
            && block_on(c.images.list(&id)).is_err()
            && block_on(c.settings.load()).is_err()
    );
    assert!(
        block_on(c.connections.list()).is_err() && block_on(c.system.host_resources()).is_err()
    );
    let (_, none) = world("no-colima");
    assert_eq!(
        block_on(none.machines.list()).unwrap_err().code,
        ErrorCode::ColimaNotInstalled
    );
    assert_eq!(block_on(none.system.colima_path()).unwrap(), None);
    let (_, empty) = world("empty");
    assert!(block_on(empty.machines.list()).unwrap().is_empty());
    assert_eq!(
        block_on(empty.containers.list(&id)).unwrap_err().code,
        ErrorCode::TargetNotFound
    );
    let (_, stopped) = world("all-stopped");
    assert_eq!(
        block_on(stopped.containers.list(&id)).unwrap_err().code,
        ErrorCode::MachineNotRunning
    );
}

#[test]
fn case_fakes_21_settings_and_system_round_trip() {
    let (_, c) = world("busy-20");
    let mut s = block_on(c.settings.load()).unwrap();
    assert_eq!(s, DeskSettings::default());
    s.appearance = Appearance::Dark;
    block_on(c.settings.save(s.clone())).unwrap();
    assert_eq!(
        block_on(c.settings.load()).unwrap().appearance,
        Appearance::Dark
    );
    assert!(!block_on(c.settings.launch_at_login()).unwrap());
    block_on(c.settings.set_launch_at_login(true)).unwrap();
    assert!(block_on(c.settings.launch_at_login()).unwrap());
    assert_eq!(
        block_on(c.system.colima_path()).unwrap().as_deref(),
        Some("/opt/homebrew/bin/colima")
    );
    assert_eq!(block_on(c.system.host_resources()).unwrap().cpu_count, 10);
    let disk = block_on(c.system.disk_usage(&colima("default"))).unwrap();
    assert!(disk.images_bytes > 0 && disk.reclaimable_bytes >= 88 << 20);
    block_on(c.system.use_docker_context("default")).unwrap();
    assert_eq!(
        block_on(c.system.docker_contexts())
            .unwrap()
            .iter()
            .filter(|x| x.is_current)
            .map(|x| x.name.as_str())
            .collect::<Vec<_>>(),
        ["default"]
    );
}

#[test]
fn case_fakes_22_new_container_pulls_then_creates() {
    let (_, c) = world("busy-20");
    let id = colima("default");
    let mut spec = ContainerCreateSpec::new("busybox");
    spec.name = Some("tmp-box".into());
    let steps: Vec<ContainerCreateStep> =
        drain(block_on(c.containers.create(&id, spec.clone())).unwrap())
            .into_iter()
            .map(|r| r.unwrap())
            .collect();
    assert!(
        matches!(steps.first(), Some(ContainerCreateStep::Pulling(_)))
            && matches!(steps.last(), Some(ContainerCreateStep::Created { .. }))
    );
    let made = block_on(c.containers.list(&id))
        .unwrap()
        .into_iter()
        .find(|x| x.name == "tmp-box")
        .unwrap();
    assert_eq!(
        (made.state, made.image.as_str()),
        (ContainerState::Created, "busybox:latest")
    );
    let again = drain(block_on(c.containers.create(&id, spec)).unwrap());
    assert_eq!(
        again.last().unwrap().as_ref().unwrap_err().code,
        ErrorCode::InUse
    );
    assert_eq!(
        block_on(c.containers.exposed_ports(&id, "postgres:16")).unwrap()[0].container_port,
        5432
    );
}

#[test]
fn case_fakes_23_busy_200_and_two_running_and_compose_3_content() {
    let (_, c) = world("busy-200");
    let id = colima("default");
    let all = block_on(c.containers.list(&id)).unwrap();
    assert_eq!(all.len(), 200);
    assert_eq!(ComposeProject::group(&all).0.len(), 12);
    let (_, two) = world("two-running");
    assert_eq!(
        block_on(two.containers.list(&colima("work")))
            .unwrap()
            .len(),
        5
    );
    let (_, c3) = world("compose-3");
    let cs = block_on(c3.containers.list(&id)).unwrap();
    assert_eq!((cs.len(), ComposeProject::group(&cs).1.len()), (14, 0));
    assert_eq!(block_on(c3.networks.list(&id)).unwrap().len(), 6);
}

#[test]
fn case_fakes_24_linux_worlds_describe_a_linux_host() {
    for name in LINUX_WORLD_NAMES {
        let w = World::load(name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(w.name(), name);
        assert!(w.description().contains("Linux"), "{name}");
        // Nothing of a Mac is left in the file.
        let text = std::fs::read_to_string(format!(
            "{}/../../fixtures/worlds/{name}.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        for mac in [
            "aarch64",
            "arm64",
            "\"vz\"",
            "virtiofs",
            "/Users/",
            "rosetta\": true",
        ] {
            assert!(!text.contains(mac), "{name} still has {mac}");
        }
    }
    // The same content as the Mac world, on QEMU and x86_64.
    let (_, mac) = world("busy-20");
    let (_, linux) = world("busy-20-linux");
    let (mac_machines, machines) = (
        block_on(mac.machines.list()).unwrap(),
        block_on(linux.machines.list()).unwrap(),
    );
    assert_eq!(mac_machines.len(), machines.len());
    assert_eq!(mac_machines[0].vm_type, VmType::Vz);
    assert_eq!(mac_machines[0].arch, "aarch64");
    for m in &machines {
        assert_eq!(
            (m.vm_type, m.arch.as_str()),
            (VmType::Qemu, "x86_64"),
            "{}",
            m.name
        );
        assert_eq!(m.mount_type, MountType::Sshfs, "{}", m.name);
        let config = block_on(linux.machines.config(&colima(&m.name))).unwrap();
        assert_eq!((config.vm_type, config.vz_rosetta), (VmType::Qemu, false));
        assert_eq!(config.mount_type, MountType::Sshfs);
    }
    let on_mac = block_on(mac.containers.list(&colima("default"))).unwrap();
    let on_linux = block_on(linux.containers.list(&colima("default"))).unwrap();
    assert_eq!(on_mac.len(), on_linux.len());
    let images = block_on(linux.images.list(&colima("default"))).unwrap();
    assert!(images.iter().any(|i| i.architecture == "amd64"));
    assert!(images
        .iter()
        .all(|i| i.architecture.is_empty() || i.architecture == "amd64"));
    assert!(on_linux
        .iter()
        .all(|c| c.labels.values().all(|v| !v.contains("/Users/"))));
    // What the fake makes follows the host: a Linux pull gives amd64, a Mac pull arm64; a new machine's arch likewise.
    for (name, arch, machine_arch) in [
        ("busy-20-linux", "amd64", "x86_64"),
        ("busy-20", "arm64", "aarch64"),
    ] {
        let (_, c) = world(name);
        let stream = block_on(c.images.pull(&colima("default"), "alpine:3.19")).unwrap();
        drain(stream);
        let pulled = block_on(c.images.list(&colima("default"))).unwrap();
        let image = pulled
            .iter()
            .find(|i| i.tags.iter().any(|t| t == "alpine:3.19"))
            .expect("pulled");
        assert_eq!(image.architecture, arch, "{name}");
        let id = block_on(c.machines.create(MachineConfig::new("fresh"))).unwrap();
        assert_eq!(
            block_on(c.machines.details(&id)).unwrap().arch,
            machine_arch,
            "{name}"
        );
        let logs = block_on(c.machines.logs(&colima("default"))).unwrap();
        let lima = logs[1].lines.join("\n");
        assert_eq!(lima.contains("[VZ]"), name == "busy-20", "{name}: {lima}");
    }
}

#[test]
fn case_fakes_25_the_default_world_follows_the_host() {
    let linux = std::env::consts::OS == "linux";
    assert_eq!(
        default_world_name(),
        if linux { "busy-20-linux" } else { "busy-20" }
    );
    assert_eq!(
        World::load(default_world_name()).unwrap().name(),
        default_world_name()
    );
    // A Mac world name asks for the host's variant; a Linux world, a path and every name on a Mac stay as they are.
    assert_eq!(
        world_for_host("busy-20"),
        if linux { "busy-20-linux" } else { "busy-20" }
    );
    assert_eq!(
        world_for_host("remote"),
        if linux { "remote-linux" } else { "remote" }
    );
    assert_eq!(world_for_host("busy-20-linux"), "busy-20-linux");
    assert_eq!(world_for_host("/tmp/mine.json"), "/tmp/mine.json");
    // The Mac worlds are still there for the Mac pictures.
    assert_eq!(World::load("busy-20").unwrap().name(), "busy-20");
}
