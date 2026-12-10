//! Cases CASE-AGENT-14, 15 and 18 of `docs/test-cases-agent.md`: deskd's `HostAgent` over a pipe, on the fake world of `desk_fakes`
//! (no process, no engine), and the host-number parsers.

use desk_fakes::World;
use desk_model::*;
use desk_proto::pipe::pipe;
use desk_proto::*;
use deskd::agent::HostAgent;
use deskd::metrics::*;
use deskd::services::Services;
use futures_lite::future::block_on;
use std::sync::Arc;

fn peer() -> PeerInfo {
    PeerInfo {
        name: "test".into(),
        version: "0".into(),
    }
}

fn session(services: Services) -> Client {
    let (server_in, app_out) = pipe();
    let (app_in, server_out) = pipe();
    let agent = Arc::new(HostAgent::new(services));
    std::thread::spawn(move || {
        serve(
            agent,
            ServerInfo {
                name: "deskd".into(),
                version: deskd::VERSION.into(),
            },
            server_in,
            server_out,
        )
    });
    let client = Client::start(app_in, app_out);
    block_on(client.hello(peer())).expect("hello");
    client
}

fn world_services(world: &str, docker: TargetId) -> Services {
    Services::from_clients(&World::load(world).unwrap().clients(), docker)
}

#[test]
fn case_agent_14_deskd_snapshot_fake_world() {
    let colima = TargetId::colima("default");
    let kube = TargetId::kube(DEFAULT_KUBECONFIG, "colima");
    let client = session(world_services("k8s-on", colima.clone()));
    let snapshot = block_on(client.snapshot(SnapshotParams {
        kube: Some(kube.clone()),
    }))
    .unwrap();
    assert!(snapshot.errors.is_empty(), "{:?}", snapshot.errors);
    let docker = snapshot.docker.expect("docker");
    assert_eq!(docker.target, colima);
    for (name, count) in [
        ("containers", docker.containers.as_ref().map(Vec::len)),
        ("images", docker.images.as_ref().map(Vec::len)),
        ("networks", docker.networks.as_ref().map(Vec::len)),
    ] {
        assert!(count.unwrap_or(0) > 0, "no {name}: {count:?}");
    }
    assert!(docker.volumes.is_some());
    let kube = snapshot.kube.expect("kube");
    assert!(!kube.namespaces.is_empty() && !kube.pods.is_empty() && !kube.services.is_empty());
    assert!(!snapshot.machines.expect("machines").is_empty());
    // the host numbers come from this computer: a name, an OS, CPUs and a disk at least (memory and CPU use come from /proc on Linux)
    let host = snapshot.host;
    assert!(!host.name.is_empty() && !host.os.is_empty() && !host.arch.is_empty());
    assert!(host.cpu_count.unwrap_or(0) >= 1);
    assert!(host.disk_total_bytes.unwrap_or(0) > 0 && host.disk_free_bytes.unwrap_or(-1) >= 0);
    // without a kube target in the request there is no kube section
    let plain = block_on(client.snapshot(SnapshotParams::default())).unwrap();
    assert!(plain.kube.is_none() && plain.errors.is_empty());
}

#[test]
fn case_agent_15_partial_snapshot() {
    // a host with Docker for containers only (the other adapters are not wired), and a kube target the host cannot reach
    let mut services = world_services("k8s-on", TargetId::colima("default"));
    services.images = None;
    services.volumes = None;
    let client = session(services);
    let snapshot = block_on(client.snapshot(SnapshotParams {
        kube: Some(TargetId::kube(DEFAULT_KUBECONFIG, "nowhere")),
    }))
    .unwrap();
    let docker = snapshot.docker.expect("docker is there, in parts");
    assert!(docker.containers.is_some() && docker.networks.is_some());
    assert!(docker.images.is_none() && docker.volumes.is_none());
    assert_eq!(
        snapshot.errors["docker.images"].code,
        ErrorCode::NotBuiltYet
    );
    assert_eq!(
        snapshot.errors["docker.volumes"].code,
        ErrorCode::NotBuiltYet
    );
    assert!(snapshot.errors.contains_key("kube") && snapshot.kube.is_none());
    // a host with no Docker at all
    let client = session(Services::default());
    let snapshot = block_on(client.snapshot(SnapshotParams::default())).unwrap();
    assert!(snapshot.docker.is_none());
    assert_eq!(snapshot.errors["docker"].code, ErrorCode::DockerMissing);
    let hello = block_on(client.hello(peer())).unwrap();
    assert_eq!(hello.capabilities, ["snapshot"]);
    assert_eq!(
        block_on(client.events()).err().unwrap().code,
        ErrorCode::Unsupported
    );
    assert_eq!(
        block_on(client.read_file("web", "/x", 1)).unwrap_err().code,
        ErrorCode::NotBuiltYet
    );
}

#[test]
fn case_agent_18_host_metrics_parsers() {
    let meminfo = "MemTotal:       16318148 kB\nMemFree:          812044 kB\nMemAvailable:    9120448 kB\nBuffers: 1 kB\n";
    assert_eq!(
        parse_meminfo(meminfo),
        Some((16318148 * 1024, 9120448 * 1024))
    );
    assert_eq!(
        parse_meminfo("MemTotal: 100 kB\nMemFree: 40 kB\n"),
        Some((100 * 1024, 40 * 1024))
    );
    assert_eq!(parse_meminfo("nothing"), None);
    let stat = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 1 1 1 1 1 1 1 1 1 1\n";
    assert_eq!(parse_cpu_total(stat), Some((150, 1000)));
    assert_eq!(cpu_percent((150, 1000), (250, 1200)), Some(50.0));
    assert_eq!(cpu_percent((150, 1000), (150, 1000)), None);
    assert_eq!(parse_loadavg("0.42 0.30 0.25 1/300 12345\n"), Some(0.42));
    let df = "Filesystem     1024-blocks      Used Available Capacity Mounted on\n/dev/sda1        102400000  40000000  62400000      40% /\n";
    assert_eq!(parse_df(df), Some((102400000 * 1024, 62400000 * 1024)));
    assert_eq!(parse_df("garbage"), None);
    // two readings of this host give a share between 0 and 100 on a host with /proc, and none elsewhere
    let reader = HostReader::new();
    assert!(
        reader.read().cpu_percent.is_none(),
        "the first reading has no share"
    );
    if let Some(percent) = reader.read().cpu_percent {
        assert!((0.0..=100.0).contains(&percent));
    }
}

#[test]
fn case_agent_20_deskd_starts_operations_and_reads_machines() {
    use deskd::colima::{MachineAction, RemoteMachines};
    use deskd::ops::{DurableOperations, OpManager, OpRequest, OpStore, OpsConfig, OpsHost};
    let dir = tempfile::tempdir().unwrap();
    let manager = OpManager::new(OpStore::new(dir.path()), OpsConfig::default());
    let clients = World::load("all-stopped").unwrap().clients();
    let machines = Arc::new(RemoteMachines::new(
        clients.machines.clone(),
        manager.clone(),
    ));
    let mut services = world_services("all-stopped", TargetId::colima("default"));
    services.machines = Some(machines.clone());
    services.operations = Some(Arc::new(DurableOperations::new(manager.clone())));
    services.ops = Some(Arc::new(
        OpsHost::new(manager.clone()).with_machines(machines),
    ));
    let client = session(services);
    // The app starts a machine on the host through the protocol and finds it in the queue.
    let id = block_on(client.start_operation(OpRequest::Machine {
        action: MachineAction::Start {
            target: TargetId::colima("default"),
        },
    }))
    .unwrap();
    let op = loop {
        let op = block_on(client.operations())
            .unwrap()
            .into_iter()
            .find(|o| o.id == id)
            .expect("the operation is in the host's queue");
        if op.state.is_finished() {
            break op;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert_eq!(op.kind, OperationKind::Start);
    assert_eq!(op.state, OperationState::Succeeded, "{:?}", op.error);
    // A machine that is not there fails at once; an agent with no operation host says so in words.
    let e = block_on(client.start_operation(OpRequest::Machine {
        action: MachineAction::Start {
            target: TargetId::colima("ghost"),
        },
    }))
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::TargetNotFound);
    // The machine reads go to the host's Colima.
    let config = block_on(client.machine_config(&TargetId::colima("default"))).unwrap();
    assert_eq!(config.name, "default");
    let machine = block_on(client.machine_details(&TargetId::colima("default"))).unwrap();
    assert_eq!(machine.name, "default");
    assert!(block_on(client.machine_version()).is_ok());
    let bare = session(world_services("all-stopped", TargetId::colima("default")));
    let e = block_on(bare.start_operation(OpRequest::PruneImages { all: false })).unwrap_err();
    assert_eq!(e.code, ErrorCode::Unsupported);
}
