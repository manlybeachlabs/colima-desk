//! Cases of `docs/test-cases-connections-store.md` (CASE-CONS-01..24). Every test runs on a temporary home.

use super::docker_contexts::{docker_config_dir, read_docker_contexts};
use super::kubeconfig::{connection_for_context, read_kubeconfig};
use super::ssh_config::read_ssh_hosts;
use super::*;
use desk_model::{
    ActivityEntry, ActivityResult, Connection, Connections, DeskError, DockerEndpoint, ErrorCode,
    Reachability, SshDestination, TargetId, TargetKind, TestReport, TlsConfig, DEFAULT_KUBECONFIG,
};
use futures_lite::future::block_on;
use std::path::Path;
use std::sync::Arc;

fn fixtures() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/connections/fixtures")
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let dest = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

/// A temporary home with the fixtures in place: `.ssh`, `.docker`, `.kube/config`.
fn home() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    copy_dir(&fixtures().join("ssh"), &t.path().join(".ssh"));
    copy_dir(&fixtures().join("docker"), &t.path().join(".docker"));
    std::fs::create_dir_all(t.path().join(".kube")).unwrap();
    std::fs::copy(
        fixtures().join("kubeconfig-a.yaml"),
        t.path().join(".kube/config"),
    )
    .unwrap();
    t
}

fn env(home: &Path) -> Environment {
    Environment {
        config_dir: home.join("config"),
        home: home.to_path_buf(),
        kubeconfig_env: None,
        docker_config_env: None,
    }
}

fn all_kinds() -> Vec<Connection> {
    let mut a = Connection::new(
        "local",
        TargetKind::Docker {
            endpoint: DockerEndpoint::Unix {
                path: "/var/run/docker.sock".into(),
            },
        },
    );
    a.favourite = true;
    let mut b = Connection::new(
        "prod-1",
        TargetKind::Docker {
            endpoint: DockerEndpoint::Ssh {
                destination: SshDestination {
                    user: Some("deploy".into()),
                    host: "prod-1".into(),
                    port: Some(2222),
                },
                socket: Some("/run/user/1000/docker.sock".into()),
            },
        },
    );
    b.group = Some("Production".into());
    b.tags = vec!["prod".into(), "eu".into()];
    let c = Connection::new(
        "build-1",
        TargetKind::Docker {
            endpoint: DockerEndpoint::Tcp {
                url: "tcp://build-1:2376".into(),
                tls: Some(TlsConfig {
                    ca: Some("/c/ca.pem".into()),
                    cert: Some("/c/cert.pem".into()),
                    key: Some("/c/key.pem".into()),
                    verify: false,
                }),
            },
        },
    );
    let d = Connection::new(
        "eks-staging",
        TargetKind::Kube {
            kubeconfig: "/work/kube-b.yaml".into(),
            context: "eks-staging".into(),
            namespace: Some("shop".into()),
        },
    );
    let e = Connection::new(
        "kind-dev",
        TargetKind::Kube {
            kubeconfig: DEFAULT_KUBECONFIG.into(),
            context: "kind-dev".into(),
            namespace: None,
        },
    );
    vec![a, b, c, d, e]
}

// ---- the store ----

#[test]
fn case_cons_01_every_kind_round_trips() {
    let t = tempfile::tempdir().unwrap();
    let store = ConnectionStore::new(t.path());
    let all = all_kinds();
    for c in &all {
        store.add(c.clone()).unwrap();
    }
    // A fresh store (another process) reads the same list, in order.
    assert_eq!(ConnectionStore::new(t.path()).list().unwrap(), all);
    for c in &all {
        assert_eq!(store.get(&c.id()).unwrap().as_ref(), Some(c));
    }
}

#[test]
fn case_cons_02_file_has_version_and_no_secret() {
    let t = tempfile::tempdir().unwrap();
    let store = ConnectionStore::new(t.path());
    for c in all_kinds() {
        store.add(c).unwrap();
    }
    let text = std::fs::read_to_string(store.path()).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["version"], 1);
    assert_eq!(v["connections"].as_array().unwrap().len(), 5);
    // Only file paths are stored for TLS; no field can carry a passphrase or a token.
    for word in ["passphrase", "password", "token", "secret"] {
        assert!(!text.to_lowercase().contains(word), "{word} in file");
    }
}

#[test]
fn case_cons_03_duplicate_and_empty_name_refused() {
    let t = tempfile::tempdir().unwrap();
    let store = ConnectionStore::new(t.path());
    let c = all_kinds().remove(1);
    store.add(c.clone()).unwrap();
    let e = store.add(c).unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidInput);
    assert!(e.message.contains("prod-1") && e.recovery.is_some());
    let e = store
        .add(Connection::new(
            "  ",
            TargetKind::Docker {
                endpoint: DockerEndpoint::Unix { path: "/x".into() },
            },
        ))
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidInput);
    assert_eq!(store.list().unwrap().len(), 1);
}

#[test]
fn case_cons_04_update_remove_and_unknown() {
    let t = tempfile::tempdir().unwrap();
    let store = ConnectionStore::new(t.path());
    let mut c = all_kinds().remove(1);
    let id = store.add(c.clone()).unwrap();
    c.favourite = true;
    c.tags.push("eu-west".into());
    c.group = None;
    store.update(c.clone()).unwrap();
    assert_eq!(store.get(&id).unwrap(), Some(c.clone()));
    // Unknown ids.
    let other = TargetId::new("kube/nowhere");
    assert_eq!(
        store.remove(&other).unwrap_err().code,
        ErrorCode::TargetNotFound
    );
    let mut ghost = all_kinds().remove(0);
    ghost.name = "ghost".into();
    assert_eq!(
        store.update(ghost).unwrap_err().code,
        ErrorCode::TargetNotFound
    );
    store.remove(&id).unwrap();
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn case_cons_05_atomic_write() {
    let t = tempfile::tempdir().unwrap();
    let store = Arc::new(ConnectionStore::new(t.path()));
    let reader = {
        let path = store.path().to_path_buf();
        std::thread::spawn(move || {
            // Reads the file directly (no lock), as another process would: it is always whole JSON or not there yet.
            for _ in 0..400 {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    serde_json::from_str::<serde_json::Value>(&text).expect("whole file");
                }
            }
        })
    };
    for i in 0..60 {
        let mut c = all_kinds().remove(1);
        c.name = format!("host-{i}");
        c.kind = TargetKind::Docker {
            endpoint: DockerEndpoint::Ssh {
                destination: SshDestination::alias(format!("host-{i}")),
                socket: None,
            },
        };
        store.add(c).unwrap();
    }
    reader.join().unwrap();
    assert_eq!(store.list().unwrap().len(), 60);
    let names: Vec<String> = std::fs::read_dir(t.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        vec!["connections.json".to_string()],
        "no temp file left"
    );
}

#[test]
fn case_cons_06_migrates_version_zero() {
    let t = tempfile::tempdir().unwrap();
    let all = all_kinds();
    // Version 0 as a bare list.
    let path = t.path().join("connections.json");
    std::fs::write(&path, serde_json::to_string(&all[..2]).unwrap()).unwrap();
    let store = ConnectionStore::new(t.path());
    assert_eq!(store.list().unwrap(), all[..2].to_vec());
    store.add(all[2].clone()).unwrap();
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(v["version"], 1);
    assert_eq!(store.list().unwrap(), all[..3].to_vec());
    // Version 0 as an object without a version.
    std::fs::write(
        &path,
        serde_json::json!({ "connections": &all[..1] }).to_string(),
    )
    .unwrap();
    assert_eq!(store.list().unwrap(), all[..1].to_vec());
}

#[test]
fn case_cons_07_newer_version_refused() {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("connections.json");
    let text = r#"{"version": 9, "connections": [], "future": true}"#;
    std::fs::write(&path, text).unwrap();
    let store = ConnectionStore::new(t.path());
    let e = store.list().unwrap_err();
    assert!(e.message.contains("newer") && e.recovery.is_some());
    assert!(store.add(all_kinds().remove(0)).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn case_cons_08_broken_file_refused() {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("connections.json");
    std::fs::write(&path, "{ not json").unwrap();
    let store = ConnectionStore::new(t.path());
    let e = store.list().unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidInput);
    assert!(e.recovery.unwrap().contains("left as it is"));
    assert!(store.add(all_kinds().remove(0)).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
    // An empty or missing file is an empty list.
    std::fs::write(&path, "").unwrap();
    assert!(store.list().unwrap().is_empty());
    std::fs::remove_file(&path).unwrap();
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn case_cons_09_two_stores_share_the_file() {
    let t = tempfile::tempdir().unwrap();
    let app = ConnectionStore::new(t.path());
    let cdesk = ConnectionStore::new(t.path());
    let c = all_kinds().remove(1);
    app.add(c.clone()).unwrap();
    assert_eq!(
        cdesk
            .get(&TargetId::new("docker/ssh://deploy@prod-1:2222"))
            .unwrap(),
        Some(c)
    );
    cdesk
        .remove(&TargetId::new("docker/ssh://deploy@prod-1:2222"))
        .unwrap();
    assert!(app.list().unwrap().is_empty());
}

// ---- ssh_config ----

#[test]
fn case_cons_10_ssh_hosts_of_the_fixture() {
    let t = home();
    let hosts = read_ssh_hosts(t.path());
    let by = |a: &str| {
        hosts
            .iter()
            .find(|h| h.alias == a)
            .unwrap_or_else(|| panic!("no {a}"))
            .clone()
    };
    let p = by("prod-1");
    assert_eq!(p.hostname.as_deref(), Some("10.0.0.11"));
    assert_eq!(p.user.as_deref(), Some("deploy"));
    assert_eq!(p.port, Some(2222));
    // A second name on the same Host line is its own entry with the same options.
    assert_eq!(by("prod-1.example.com").port, Some(2222));
    let b = by("build-box");
    assert_eq!(b.hostname.as_deref(), Some("build.internal")); // `key=value`
    assert_eq!(b.user.as_deref(), Some("ci")); // `key = value`
    assert_eq!(b.proxy_jump.as_deref(), Some("bastion"));
    let j = by("bastion");
    assert_eq!(j.hostname.as_deref(), Some("bastion.example.com")); // quotes
    assert_eq!(j.user.as_deref(), Some("jump")); // trailing comment
    assert_eq!(by("edge").hostname.as_deref(), Some("edge.edge.net")); // %h
}

#[test]
fn case_cons_11_include_is_followed() {
    let t = home();
    let aliases: Vec<String> = read_ssh_hosts(t.path())
        .into_iter()
        .map(|h| h.alias)
        .collect();
    // Includes are read where they stand: config.d/*.conf (and its nested include) first, then `extra`, then the file's own hosts.
    assert_eq!(
        aliases,
        [
            "staging",
            "nested-1",
            "extra-1",
            "prod-1",
            "prod-1.example.com",
            "build-box",
            "bastion",
            "app.example.com",
            "secret.example.com",
            "edge"
        ]
    );
}

#[test]
fn case_cons_12_patterns_give_defaults_not_rows() {
    let t = home();
    let hosts = read_ssh_hosts(t.path());
    assert!(
        hosts.iter().all(|h| !h.alias.contains(['*', '?', '!'])),
        "no pattern row"
    );
    assert!(!hosts.iter().any(|h| h.alias == "gh-*"));
    let user = |a: &str| hosts.iter().find(|h| h.alias == a).unwrap().user.clone();
    assert_eq!(user("app.example.com").as_deref(), Some("corp")); // `Host *.example.com`
    assert_eq!(user("secret.example.com").as_deref(), Some("fallback")); // negated, falls to `Host *`
    assert_eq!(user("staging").as_deref(), Some("fallback"));
    assert_eq!(user("prod-1").as_deref(), Some("deploy")); // its own value wins
    assert_eq!(
        hosts.iter().find(|h| h.alias == "edge").unwrap().port,
        Some(22)
    );
    // The Match block's `User matcher` is nobody's.
    assert!(hosts.iter().all(|h| h.user.as_deref() != Some("matcher")));
}

#[test]
fn case_cons_13_missing_file_and_include_loop() {
    let t = tempfile::tempdir().unwrap();
    assert!(read_ssh_hosts(t.path()).is_empty());
    let ssh = t.path().join(".ssh");
    std::fs::create_dir_all(&ssh).unwrap();
    std::fs::write(
        ssh.join("config"),
        "Include loop\nHost a\n  HostName a.test\n",
    )
    .unwrap();
    std::fs::write(
        ssh.join("loop"),
        "Include config\nHost b\n  HostName b.test\n",
    )
    .unwrap();
    let hosts = read_ssh_hosts(t.path());
    assert!(hosts.iter().any(|h| h.alias == "a") && hosts.iter().any(|h| h.alias == "b"));
}

// ---- kubeconfig ----

#[test]
fn case_cons_14_contexts_of_one_file() {
    let t = home();
    let a = fixtures().join("kubeconfig-a.yaml");
    let k = read_kubeconfig(Some(a.to_str().unwrap()), None, t.path()).unwrap();
    assert_eq!(k.contexts.len(), 2);
    let eks = &k.contexts[0];
    assert_eq!(eks.name, "eks-staging");
    assert_eq!(eks.cluster, "eks-staging-cluster");
    assert_eq!(eks.server, "https://staging.eks.example.com");
    assert_eq!(eks.namespace.as_deref(), Some("shop"));
    assert!(eks.is_current);
    let kind = &k.contexts[1];
    assert_eq!(kind.server, "https://127.0.0.1:6443");
    assert_eq!(kind.namespace, None);
    assert!(!kind.is_current);
    // The default file (~/.kube/config of the temporary home) reads the same.
    assert_eq!(
        read_kubeconfig(None, None, t.path()).unwrap().contexts,
        k.contexts
    );
}

#[test]
fn case_cons_15_several_files_merge() {
    let t = home();
    let (a, b) = (
        fixtures().join("kubeconfig-a.yaml"),
        fixtures().join("kubeconfig-b.yaml"),
    );
    let list = format!("{}:{}", a.display(), b.display());
    let k = read_kubeconfig(None, Some(&list), t.path()).unwrap();
    let names: Vec<&str> = k.contexts.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["eks-staging", "kind-dev", "gke-prod"]);
    // The first file wins: kind-dev keeps its first server, the current context is the first file's.
    assert_eq!(k.contexts[1].server, "https://127.0.0.1:6443");
    assert_eq!(k.contexts.iter().filter(|c| c.is_current).count(), 1);
    assert!(k.contexts[0].is_current);
    assert_eq!(k.contexts[2].server, "https://203.0.113.9");
    assert!(k.path.contains(':'));
}

#[test]
fn case_cons_16_errors_and_default() {
    let t = tempfile::tempdir().unwrap();
    // The default file does not exist: no contexts, no error.
    assert!(read_kubeconfig(None, None, t.path())
        .unwrap()
        .contexts
        .is_empty());
    // A named file that is missing is a plain error.
    let e = read_kubeconfig(Some("/nowhere/kube.yaml"), None, t.path()).unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidInput);
    assert!(e.message.starts_with("Cannot read the kubeconfig") && e.recovery.is_some());
    // A file that is not YAML of a kubeconfig.
    let bad = t.path().join("bad.yaml");
    std::fs::write(&bad, "contexts: [unclosed").unwrap();
    let e = read_kubeconfig(Some(bad.to_str().unwrap()), None, t.path()).unwrap_err();
    assert!(e.message.contains("is not a kubeconfig"));
}

#[test]
fn case_cons_17_context_becomes_connection() {
    let t = home();
    let a = fixtures().join("kubeconfig-a.yaml");
    let k = read_kubeconfig(Some(a.to_str().unwrap()), None, t.path()).unwrap();
    let c = connection_for_context(Some(a.to_str().unwrap()), &k.contexts[0]);
    assert_eq!(
        c.id(),
        TargetId::new(format!("kube/{}#eks-staging", a.display()))
    );
    assert!(matches!(&c.kind, TargetKind::Kube { namespace: Some(n), .. } if n == "shop"));
    let d = connection_for_context(None, &k.contexts[1]);
    assert_eq!(d.id(), TargetId::new("kube/kind-dev"));
}

// ---- docker contexts ----

#[test]
fn case_cons_18_docker_contexts_for_import() {
    let t = home();
    let dir = docker_config_dir(None, t.path());
    let found = read_docker_contexts(&dir);
    let names: Vec<&str> = found.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        ["build-1", "prod-ssh"],
        "the unix context is not remote"
    );
    let build = &found[0];
    assert!(build.is_current && !found[1].is_current);
    assert_eq!(
        build.to_context().endpoint,
        "tcp://build-1.example.com:2376"
    );
    match &build.to_connection().kind {
        TargetKind::Docker {
            endpoint: DockerEndpoint::Tcp { tls: Some(tls), .. },
        } => {
            assert!(
                tls.ca.as_deref().unwrap().ends_with("ca.pem") && tls.key.is_some() && tls.verify
            );
        }
        other => panic!("{other:?}"),
    }
    match &found[1].to_connection().kind {
        TargetKind::Docker {
            endpoint: DockerEndpoint::Ssh { destination, .. },
        } => {
            assert_eq!(destination.to_string(), "deploy@prod-1.example.com:2222");
        }
        other => panic!("{other:?}"),
    }
    // DOCKER_CONFIG wins over the home; no folder is no contexts.
    let other = tempfile::tempdir().unwrap();
    assert!(read_docker_contexts(&docker_config_dir(other.path().to_str(), t.path())).is_empty());
}

// ---- the activity log ----

fn entry(n: usize, ok: bool) -> ActivityEntry {
    ActivityEntry {
        time: chrono::DateTime::from_timestamp(1_700_000_000 + n as i64, 0).unwrap(),
        target: TargetId::new("docker/ssh://prod-1"),
        target_name: "prod-1".into(),
        action: format!("Stopped container shop-web-{n}"),
        result: if ok {
            ActivityResult::Ok
        } else {
            ActivityResult::Failed {
                message: "No such container".into(),
            }
        },
    }
}

#[test]
fn case_cons_19_newest_first() {
    let t = tempfile::tempdir().unwrap();
    let log = ActivityLog::new(t.path());
    assert!(log.read(10).is_empty());
    for n in 0..5 {
        log.record(&entry(n, n != 3)).unwrap();
    }
    let got = log.read(3);
    assert_eq!(got.len(), 3);
    assert_eq!(got[0], entry(4, true));
    assert_eq!(got[1], entry(3, false));
    assert_eq!(got[2], entry(2, true));
    assert_eq!(log.read(100).len(), 5);
}

#[test]
fn case_cons_20_capped() {
    let t = tempfile::tempdir().unwrap();
    let log = ActivityLog::with_cap(t.path().join("activity.jsonl"), 20);
    for n in 0..100 {
        log.record(&entry(n, true)).unwrap();
    }
    let lines = std::fs::read_to_string(log.path()).unwrap().lines().count();
    assert!(lines <= 25, "file holds {lines} lines");
    let got = log.read(1000);
    assert!(got.len() >= 20 && got.len() <= 25);
    assert_eq!(got[0], entry(99, true), "the newest is kept");
    // The cap never drops the newest 20, and the oldest ones are gone.
    assert!(!got.iter().any(|e| *e == entry(0, true)));
}

#[test]
fn case_cons_21_torn_line_and_two_writers() {
    let t = tempfile::tempdir().unwrap();
    let a = ActivityLog::new(t.path());
    let b = ActivityLog::new(t.path());
    a.record(&entry(1, true)).unwrap();
    // A crash left half a line.
    let mut text = std::fs::read_to_string(a.path()).unwrap();
    text.push_str("{\"time\":\"2023-11-14T22:1");
    text.push('\n');
    std::fs::write(a.path(), text).unwrap();
    b.record(&entry(2, true)).unwrap();
    a.record(&entry(3, true)).unwrap();
    let got = b.read(10);
    assert_eq!(got, vec![entry(3, true), entry(2, true), entry(1, true)]);
}

// ---- the client trait ----

struct FakeTester(bool);

#[async_trait::async_trait]
impl ConnectionTester for FakeTester {
    async fn test(&self, c: &Connection) -> Result<TestReport, DeskError> {
        let reachability = if self.0 {
            Reachability::Reachable { latency_ms: 12 }
        } else {
            Reachability::Unreachable {
                error: DeskError::new(ErrorCode::HostUnreachable, "Connection timed out")
                    .with_recovery("Check that the host is on"),
                since: chrono::Utc::now(),
            }
        };
        let _ = c;
        Ok(TestReport {
            reachability,
            engine: None,
            kube_version: Some("v1.31".into()),
            namespaces: vec!["default".into()],
        })
    }
}

#[test]
fn case_cons_22_client_trait_round() {
    let t = tempfile::tempdir().unwrap();
    let live = LiveConnections::new(env(t.path()));
    let mut c = all_kinds().remove(1);
    let id = block_on(live.add(c.clone())).unwrap();
    assert!(block_on(live.add(c.clone())).is_err());
    // Not polled yet: connecting.
    let list = block_on(live.list()).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].reachability, Reachability::Connecting);
    live.record_status(
        id.clone(),
        Known {
            reachability: Reachability::Reachable { latency_ms: 30 },
            engine_version: Some("28.4.0".into()),
            kube_version: None,
            containers: Some(7),
            pods: None,
        },
    );
    let s = &block_on(live.list()).unwrap()[0];
    assert_eq!(s.engine_version.as_deref(), Some("28.4.0"));
    assert_eq!(s.containers, Some(7));
    assert!(s.last_seen.is_some());
    c.favourite = true;
    block_on(live.update(c)).unwrap();
    assert!(block_on(live.list()).unwrap()[0].connection.favourite);
    block_on(live.remove(&id)).unwrap();
    assert!(block_on(live.list()).unwrap().is_empty());
    let log = block_on(live.activity(10)).unwrap();
    let actions: Vec<&str> = log.iter().map(|e| e.action.as_str()).collect();
    assert_eq!(
        actions,
        ["Removed connection prod-1", "Added connection prod-1"]
    );
    assert!(log
        .iter()
        .all(|e| e.target == id && e.target_name == "prod-1"));
}

#[test]
fn case_cons_23_test_goes_through_the_tester() {
    let t = tempfile::tempdir().unwrap();
    let c = all_kinds().remove(1);
    // No tester yet.
    let none = LiveConnections::new(env(t.path()));
    assert_eq!(
        block_on(none.test(&c)).unwrap_err().code,
        ErrorCode::NotBuiltYet
    );
    let up = LiveConnections::new(env(t.path())).with_tester(Arc::new(FakeTester(true)));
    let r = block_on(up.test(&c)).unwrap();
    assert!(r.reachability.is_reachable() && r.namespaces == ["default"]);
    let down = LiveConnections::new(env(t.path())).with_tester(Arc::new(FakeTester(false)));
    assert!(!block_on(down.test(&c)).unwrap().reachability.is_reachable());
    // The test did not store anything, and each try is in the log with its result.
    assert!(block_on(down.list()).unwrap().is_empty());
    let log = block_on(down.activity(10)).unwrap();
    assert_eq!(log.len(), 3);
    assert!(
        matches!(&log[0].result, ActivityResult::Failed { message } if message.contains("Connection timed out. Check that the host is on"))
    );
    assert_eq!(log[1].result, ActivityResult::Ok);
    assert!(
        matches!(&log[2].result, ActivityResult::Failed { message } if message.contains("Not built yet"))
    );
}

#[test]
fn case_cons_24_pick_lists_from_given_home() {
    let t = home();
    let live = LiveConnections::new(env(t.path()));
    let hosts = block_on(live.ssh_hosts()).unwrap();
    assert!(hosts.iter().any(|h| h.alias == "prod-1"));
    let k = block_on(live.kubeconfig(None)).unwrap();
    assert_eq!(k.contexts.len(), 2);
    let docker = block_on(live.importable_docker_contexts()).unwrap();
    assert_eq!(docker.len(), 2);
    // An empty home gives empty lists, not errors.
    let empty = tempfile::tempdir().unwrap();
    let live = LiveConnections::new(env(empty.path()));
    assert!(block_on(live.ssh_hosts()).unwrap().is_empty());
    assert!(block_on(live.kubeconfig(None)).unwrap().contexts.is_empty());
    assert!(block_on(live.importable_docker_contexts())
        .unwrap()
        .is_empty());
}
