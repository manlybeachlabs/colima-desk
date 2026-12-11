//! Every install and connections world name loads. A connections world says nothing about its probe, so it has the default facts (a
//! healthy Ubuntu 24.04); an install world says what its host has (`no-colima-*`), and the fake installer answers the probe from it.

use desk_fakes::{World, CONNECTIONS_WORLD_NAMES, INSTALL_WORLD_NAMES};
use desk_model::{KvmFact, ProbeFacts, SudoFact, TargetId};

#[test]
fn every_install_and_connections_world_loads_with_its_probe() {
    for name in CONNECTIONS_WORLD_NAMES {
        let w = World::load(name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(w.name(), name);
        assert_eq!(w.probe_facts(), ProbeFacts::default(), "{name}");
    }
    for name in INSTALL_WORLD_NAMES {
        let w = World::load(name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(w.name(), name);
        // A host without Colima: the probe does not find it. Two worlds have Colima with something wrong (too old, no Lima).
        let there = name.contains("-old-") || name.contains("-no-lima-");
        assert_eq!(w.probe_facts().colima_version.is_some(), there, "{name}");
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
fn the_install_client_probes_from_the_world_file() {
    let w = World::load("no-colima-apt-linux").unwrap();
    let facts =
        futures_lite::future::block_on(w.clients().install.probe(None::<&TargetId>)).unwrap();
    assert_eq!(facts, w.probe_facts());
    assert_eq!(facts.package_managers, ["apt-get"]);
    assert!(!facts.qemu && !facts.lima);
}
