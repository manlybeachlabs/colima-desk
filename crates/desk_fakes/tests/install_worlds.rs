//! Step 0 of the install and connections jobs: every new world name loads, and a world that says nothing about its probe has the
//! default facts (a healthy Ubuntu 24.04).

use desk_fakes::{World, CONNECTIONS_WORLD_NAMES, INSTALL_WORLD_NAMES};
use desk_model::{KvmFact, ProbeFacts, SudoFact, TargetId};

#[test]
fn every_install_and_connections_world_loads_with_the_default_probe() {
    for name in INSTALL_WORLD_NAMES
        .iter()
        .chain(CONNECTIONS_WORLD_NAMES.iter())
    {
        let w = World::load(name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(w.name(), *name);
        assert_eq!(w.probe_facts(), ProbeFacts::default(), "{name}");
    }
    assert_eq!(INSTALL_WORLD_NAMES.len(), 14);
}

#[test]
fn a_world_file_can_set_the_probe_facts() {
    let text = r#"{"name":"x","description":"","now":"2026-12-01T09:00:00Z","colima_installed":false,
        "kubeconfig":{"path":"~/.kube/config","contexts":[]},
        "host":{"cpu_count":1,"memory_bytes":1,"disk_free_bytes":1},
        "probe":{"os":"fedora-41","package_managers":["dnf"],"sudo":"asks-password","kvm":"not-in-group","online":false}}"#;
    let facts = World::from_json(text).unwrap().probe_facts();
    assert_eq!(facts.os, "fedora-41");
    assert_eq!(facts.package_managers, ["dnf"]);
    assert_eq!(
        (facts.sudo, facts.kvm),
        (SudoFact::AsksPassword, KvmFact::NotInGroup)
    );
    assert!(!facts.online && facts.qemu && facts.docker_cli);
}

#[test]
fn the_install_client_says_not_built_yet() {
    let w = World::load("no-colima-apt-linux").unwrap();
    let err =
        futures_lite::future::block_on(w.clients().install.probe(&TargetId::colima("default")))
            .unwrap_err();
    assert_eq!(err.code, desk_model::ErrorCode::NotBuiltYet);
}
