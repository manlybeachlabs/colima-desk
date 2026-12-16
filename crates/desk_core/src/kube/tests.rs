//! Tests of the kubectl adapter. Cases: `docs/test-cases-engine-kube.md` (area `ekube`).
//!
//! The sh fake is a small POSIX `kubectl` written to a temp folder; the Swift `fake-kubectl` is used when it is built.
//! No test reads `~/.kube`, `~/.colima` or `~/.ssh`: every one has a temp `HOME` and `KUBECONFIG`.

use super::proc;
use super::*;
use desk_model::clients::{Exec, Kube, Logs};
use desk_model::{ErrorCode, KubeObjectKind, PodMetrics, TargetId, TerminalSize};
use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant};

// ---- helpers -------------------------------------------------------------------------------------------------------------------

struct ThreadWaker(std::thread::Thread);
impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = Box::pin(future);
    let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
        std::thread::park_timeout(Duration::from_millis(50));
    }
}

fn temp_dir(name: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "desk-ekube-{}-{}-{name}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A kubeconfig the fakes read (`current-context:` and `  name:` lines).
fn write_kubeconfig(path: &Path, current: &str, contexts: &[&str]) {
    let mut text = format!("apiVersion: v1\nkind: Config\ncurrent-context: {current}\ncontexts:\n");
    for name in contexts {
        text.push_str(&format!(
            "- context:\n    cluster: c\n    user: u\n  name: {name}\n"
        ));
    }
    std::fs::write(path, text).unwrap();
}

const SH_FAKE: &str = r#"#!/bin/sh
# A tiny kubectl for tests: checks --kubeconfig/--context against the file, answers from $FAKE_GOLDEN, records calls in $FAKE_LOG.
echo "$*" >> "${FAKE_LOG:-/dev/null}"
# Every argument in brackets, so a test sees exactly how the words were split.
[ -n "${FAKE_ARGV:-}" ] && { for a in "$@"; do printf '[%s]' "$a"; done; echo; } >> "$FAKE_ARGV"
echo "PATH=$PATH" >> "${FAKE_LOG:-/dev/null}.env"
kc=""; ctx=""; ns="default"; follow=""; previous=""; tail=""
pos=""
while [ $# -gt 0 ]; do
  case "$1" in
    --kubeconfig) kc="$2"; shift 2;;
    --context) ctx="$2"; shift 2;;
    -n) ns="$2"; shift 2;;
    -o|-c) shift 2;;
    -f) follow=1; shift;;
    --previous) previous=1; shift;;
    --tail=*) tail="$1"; shift;;
    --) shift; break;;
    -*) shift;;
    *) pos="$pos $1"; shift;;
  esac
done
# `exec POD -- CMD...`: with FAKE_EXEC_RUN the command after `--` runs here, as it would in the container.
case "$pos" in " exec"*) [ -n "${FAKE_EXEC_RUN:-}" ] && { echo "Defaulted container \"app\" out of: app, sidecar" >&2; exec "$@"; };; esac
set -- $pos
verb="$1"
case "${FAKE_SCENARIO:-ok}" in
  unreachable) echo "Unable to connect to the server: dial tcp 127.0.0.1:6443: connect: connection refused" >&2; exit 1;;
  expired) echo "error: You must be logged in to the server (Unauthorized)" >&2; exit 1;;
  expired-plugin) echo "Unable to connect to the server: getting credentials: exec: executable aws failed with exit code 255" >&2; exit 1;;
  forbidden) echo 'Error from server (Forbidden): pods is forbidden: User "kim" cannot list resource "pods" in API group "" in the namespace "default"' >&2; exit 1;;
  plugin) echo "Unable to connect to the server: getting credentials: exec: executable gke-gcloud-auth-plugin not found" >&2; exit 1;;
  hang) sleep 30; exit 0;;
  signin-hang) [ "$verb" = version ] && { sh -c "sleep ${FAKE_BROWSER:-301} & exec sleep ${FAKE_SLEEP:-300}"; exit 0; };;
esac
file="${kc:-${KUBECONFIG%%:*}}"
[ -r "$file" ] || { echo "error: no configuration has been provided, try setting KUBERNETES_MASTER environment variable" >&2; exit 1; }
if [ -n "$ctx" ] && ! grep -q "^  name: $ctx\$" "$file"; then echo "error: context \"$ctx\" does not exist" >&2; exit 1; fi
if [ "${FAKE_NEEDS_PLUGIN:-}" ]; then command -v "$FAKE_NEEDS_PLUGIN" >/dev/null || { echo "Unable to connect to the server: getting credentials: exec: executable $FAKE_NEEDS_PLUGIN not found" >&2; exit 1; }; fi
case "$verb" in
  get)
    case "$2" in
      namespaces) printf '{"items":[{"metadata":{"name":"default"}},{"metadata":{"name":"ctx-%s"}},{"metadata":{"name":"file-%s"}}]}\n' "$ctx" "$(basename "$file")";;
      pods) cat "$FAKE_GOLDEN/pods.json";;
      services) cat "$FAKE_GOLDEN/services.json";;
    esac;;
  logs)
    echo "Defaulted container \"nginx\" out of: nginx, sidecar" >&2
    case "$pos" in *ghost*) echo 'Error from server (NotFound): pods "ghost" not found' >&2; exit 1;; esac
    cat "$FAKE_GOLDEN/logs.txt"
    [ -n "$follow" ] && [ -z "$FAKE_LOGS_END" ] && exec sleep "${FAKE_SLEEP:-300}"
    exit 0;;
  delete)
    case "$pos" in *ghost*) echo "Error from server (NotFound): $2 \"$3\" not found" >&2; exit 1;; esac
    echo "$2 \"$3\" deleted";;
  top)
    case "${FAKE_TOP:-figures}" in
      figures) echo "$3   3m   12Mi";;
      none) echo "error: Metrics API not available" >&2; exit 1;;
      notyet) echo "error: metrics not available yet" >&2; exit 1;;
    esac;;
  port-forward)
    spec=""; for a in $pos; do spec="$a"; done
    case "${FAKE_FORWARD:-ok}" in
      fail) echo "error: unable to listen on port ${spec%%:*}: bind: address already in use" >&2; exit 1;;
      die) echo "Forwarding from 127.0.0.1:${spec%%:*} -> ${spec##*:}"; sleep 0.4; echo "error: lost connection to pod" >&2; exit 1;;
      silent) exec sleep "${FAKE_SLEEP:-300}";;
    esac
    echo "Forwarding from 127.0.0.1:${spec%%:*} -> ${spec##*:}"
    exec sleep "${FAKE_SLEEP:-300}";;
  exec)
    printf '/ # '
    while read line; do [ "$line" = exit ] && exit 0; echo "$line"; printf '/ # '; done;;
  *) echo "error: unknown command" >&2; exit 1;;
esac
"#;

static TAGS: AtomicU64 = AtomicU64::new(0);

struct Lab {
    dir: PathBuf,
    kubectl: PathBuf,
    env: BTreeMap<String, String>,
    log: PathBuf,
    /// A sleep length no other test uses, so `pgrep` finds only this lab's kubectl processes.
    tag: String,
}

impl Lab {
    /// A temp home with the sh fake as `kubectl` and a default kubeconfig of three contexts.
    fn new(name: &str) -> Self {
        let dir = temp_dir(name);
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let kubectl = bin.join("kubectl");
        std::fs::write(&kubectl, SH_FAKE).unwrap();
        make_executable(&kubectl);
        std::fs::create_dir_all(dir.join(".kube")).unwrap();
        let default = dir.join(".kube/config");
        write_kubeconfig(&default, "colima", &["colima", "colima-work", "kind-dev"]);
        let log = dir.join("calls.log");
        let tag = format!(
            "{}{}",
            1000 + std::process::id() % 9000,
            TAGS.fetch_add(1, Ordering::SeqCst) + 10
        );
        let mut env = BTreeMap::new();
        env.insert("FAKE_SLEEP".into(), tag.clone());
        env.insert("HOME".into(), dir.display().to_string());
        env.insert("KUBECONFIG".into(), default.display().to_string());
        env.insert("PATH".into(), "/usr/bin:/bin".into());
        env.insert("FAKE_LOG".into(), log.display().to_string());
        env.insert(
            "FAKE_GOLDEN".into(),
            repo_root()
                .join("fixtures/golden/kube")
                .display()
                .to_string(),
        );
        Self {
            dir,
            kubectl,
            env,
            log,
            tag,
        }
    }

    fn adapter(&self) -> KubeAdapter {
        KubeAdapter::new(KubeConfig::pinned(self.kubectl.clone(), self.env.clone()))
    }

    fn adapter_with(&self, tweak: impl FnOnce(&mut KubeConfig)) -> KubeAdapter {
        let mut config = KubeConfig::pinned(self.kubectl.clone(), self.env.clone());
        tweak(&mut config);
        KubeAdapter::new(config)
    }

    fn scenario(mut self, key: &str, value: &str) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }
}

fn make_executable(path: &Path) {
    let mut done = false;
    // `chmod` keeps this file free of Unix-only std APIs.
    if let Ok(status) = std::process::Command::new("chmod")
        .arg("755")
        .arg(path)
        .status()
    {
        done = status.success();
    }
    assert!(done, "chmod {}", path.display());
}

fn default_target(context: &str) -> TargetId {
    TargetId::new(format!("kube/{context}"))
}

fn wait_for(what: &str, mut check: impl FnMut() -> bool) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if check() {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("timed out waiting for {what}");
}

fn first_error<T>(result: Result<T, desk_model::DeskError>) -> desk_model::DeskError {
    match result {
        Ok(_) => panic!("expected an error"),
        Err(error) => error,
    }
}

/// A process with this id still runs (via `kill -0`); on Linux a zombie (state `Z` in `/proc/<pid>/stat`) counts as ended.
fn process_alive(pid: u32) -> bool {
    if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        let state = stat
            .rsplit(')')
            .next()
            .and_then(|r| r.split_whitespace().next());
        if state == Some("Z") {
            return false;
        }
    }
    std::process::Command::new("kill")
        .arg("-0")
        .arg(pid.to_string())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn sleepers(tag: &str) -> Vec<u32> {
    // The fake's forwards and followed logs end in `sleep <tag>`; the tag is unique to a lab.
    let out = std::process::Command::new("pgrep")
        .args(["-f", &format!("sleep {tag}$")])
        .output();
    out.map(|o| {
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter_map(|l| l.trim().parse().ok())
            .collect()
    })
    .unwrap_or_default()
}

// ---- the Swift fake ------------------------------------------------------------------------------------------------------------

fn swift_fake() -> Option<PathBuf> {
    let dir = std::env::var("FAKE_BIN_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| repo_root().join(".build/debug"));
    let path = dir.join("fake-kubectl");
    if path.is_file() {
        return Some(path);
    }
    if std::env::var("DESK_REQUIRE_FAKES").is_ok_and(|v| v == "1") {
        panic!(
            "fake-kubectl is not built ({}): swift build --product fake-kubectl",
            path.display()
        );
    }
    eprintln!(
        "SKIPPED: fake-kubectl is not built ({}); swift build --product fake-kubectl",
        path.display()
    );
    None
}

// ---- cases ---------------------------------------------------------------------------------------------------------------------

#[test]
fn case_ekube_01_target_ids() {
    let t = KubeTarget::from_id(&TargetId::new("kube/gke-prod")).unwrap();
    assert_eq!(
        (t.kubeconfig.as_deref(), t.context.as_str()),
        (None, "gke-prod")
    );
    let t = KubeTarget::from_id(&TargetId::new("kube/~/.kube/config#gke-prod")).unwrap();
    assert_eq!(t.kubeconfig, None, "the default file adds no flag");
    let t = KubeTarget::from_id(&TargetId::new("kube//tmp/team.yaml#eks-1")).unwrap();
    assert_eq!(
        (t.kubeconfig.as_deref(), t.context.as_str()),
        (Some("/tmp/team.yaml"), "eks-1")
    );
    assert_eq!(
        t.base_args(None),
        ["--kubeconfig", "/tmp/team.yaml", "--context", "eks-1"]
    );
    let t = KubeTarget::from_id(&TargetId::new("kube/~/w/team.yaml#a")).unwrap();
    assert_eq!(
        t.base_args(Some("/home/kim/")),
        ["--kubeconfig", "/home/kim/w/team.yaml", "--context", "a"]
    );
    let t = KubeTarget::from_id(&TargetId::colima("default")).unwrap();
    assert_eq!(t.context, "colima");
    let t = KubeTarget::from_id(&TargetId::colima("work")).unwrap();
    assert_eq!(
        (t.context.as_str(), t.colima_profile.as_deref()),
        ("colima-work", Some("work"))
    );
    let e = first_error(KubeTarget::from_id(&TargetId::new(
        "docker/unix:///var/run/docker.sock",
    )));
    assert_eq!(e.code, ErrorCode::Unsupported);
    assert!(KubeTarget::from_id(&TargetId::new("kube/")).is_err());
}

#[test]
fn case_ekube_02_pods_all_namespaces() {
    let lab = Lab::new("pods-all");
    let pods = block_on(lab.adapter().pods(&default_target("colima"), None)).unwrap();
    assert_eq!(
        lab.calls()[0],
        "--context colima get pods --all-namespaces -o json --request-timeout=20s"
    );
    assert_eq!(pods.len(), 4);
    let web = pods.iter().find(|p| p.name == "web-1").unwrap();
    assert_eq!(
        (web.namespace.as_str(), web.phase.as_str()),
        ("default", "Running")
    );
    assert_eq!((web.ready, web.total, web.restarts), (1, 2, 3));
    assert_eq!(web.node.as_deref(), Some("colima"));
    assert_eq!(web.ip.as_deref(), Some("10.42.0.9"));
    assert_eq!(web.containers, ["nginx", "sidecar"]);
    assert_eq!(web.labels.get("app").map(String::as_str), Some("web"));
    assert_eq!(web.created.timestamp(), 1_796_457_600);
}

#[test]
fn case_ekube_03_pods_one_namespace() {
    let lab = Lab::new("pods-ns");
    block_on(
        lab.adapter()
            .pods(&default_target("colima"), Some("default")),
    )
    .unwrap();
    assert_eq!(
        lab.calls()[0],
        "--context colima get pods -n default -o json --request-timeout=20s"
    );
}

#[test]
fn case_ekube_04_pod_states() {
    let lab = Lab::new("pod-states");
    let pods = block_on(lab.adapter().pods(&default_target("colima"), None)).unwrap();
    let by = |n: &str| pods.iter().find(|p| p.name == n).unwrap();
    assert_eq!(by("crash-1").phase, "CrashLoopBackOff");
    assert_eq!(by("crash-1").restarts, 7);
    assert_eq!(by("old-1").phase, "Terminating");
    assert_eq!(by("pending-1").phase, "Pending");
    assert_eq!(by("pending-1").node, None);
}

#[test]
fn case_ekube_05_services() {
    let lab = Lab::new("services");
    let services = block_on(lab.adapter().services(&default_target("colima"), None)).unwrap();
    assert!(lab.calls()[0].starts_with("--context colima get services --all-namespaces"));
    let by = |n: &str| services.iter().find(|s| s.name == n).unwrap();
    let web = by("web");
    assert_eq!(
        (web.kind.as_str(), web.cluster_ip.as_deref()),
        ("NodePort", Some("10.43.12.7"))
    );
    assert_eq!(web.selector.get("app").map(String::as_str), Some("web"));
    assert_eq!(
        (
            web.ports[0].port,
            web.ports[0].target_port.as_str(),
            web.ports[0].node_port
        ),
        (80, "8080", Some(30080))
    );
    let traefik = by("traefik");
    assert_eq!(traefik.external_ip.as_deref(), Some("192.168.5.15"));
    assert_eq!(traefik.ports[0].target_port, "web");
    assert_eq!(by("kube-dns").ports[0].proto, "UDP");
}

#[test]
fn case_ekube_06_namespaces() {
    let lab = Lab::new("namespaces");
    let names = block_on(lab.adapter().namespaces(&default_target("colima"))).unwrap();
    assert_eq!(names, ["default", "ctx-colima", "file-config"]);
}

#[test]
fn case_ekube_07_flags_on_every_call() {
    let lab = Lab::new("flags");
    let other = lab.dir.join("team.yaml");
    write_kubeconfig(&other, "gke-prod", &["gke-prod"]);
    let target = TargetId::new(format!("kube/{}#gke-prod", other.display()));
    let adapter = lab.adapter();
    block_on(async {
        adapter.namespaces(&target).await.unwrap();
        adapter.pods(&target, Some("shop")).await.unwrap();
        adapter.services(&target, None).await.unwrap();
        adapter
            .delete(&target, KubeObjectKind::Pod, "shop", "web-1")
            .await
            .unwrap();
        adapter.top(&target, "shop", "web-1").await.unwrap();
    });
    let file = other.display().to_string();
    for call in lab.calls() {
        assert!(
            call.starts_with(&format!("--kubeconfig {file} --context gke-prod ")),
            "{call}"
        );
    }
    assert_eq!(lab.calls().len(), 5);
    // the default kubeconfig: no --kubeconfig, kubectl reads KUBECONFIG
    let lab = Lab::new("flags-default");
    block_on(lab.adapter().namespaces(&default_target("kind-dev"))).unwrap();
    assert!(lab.calls()[0].starts_with("--context kind-dev get namespaces"));
    // a `~/` file expands with the HOME of the environment
    let home_file = lab.dir.join("w.yaml");
    write_kubeconfig(&home_file, "a", &["a"]);
    block_on(lab.adapter().namespaces(&TargetId::new("kube/~/w.yaml#a"))).unwrap();
    assert!(
        lab.calls()[1].starts_with(&format!("--kubeconfig {} --context a", home_file.display()))
    );
}

#[test]
fn case_ekube_08_two_files_three_contexts() {
    let lab = Lab::new("two-files");
    let a = lab.dir.join("a.yaml");
    let b = lab.dir.join("b.yaml");
    write_kubeconfig(&a, "gke-prod", &["gke-prod", "gke-stage"]);
    write_kubeconfig(&b, "eks-1", &["eks-1"]);
    let adapter = lab.adapter();
    let ask = |file: &Path, ctx: &str| {
        block_on(adapter.namespaces(&TargetId::new(format!("kube/{}#{ctx}", file.display()))))
            .unwrap()
    };
    assert_eq!(
        ask(&a, "gke-prod"),
        ["default", "ctx-gke-prod", "file-a.yaml"]
    );
    assert_eq!(
        ask(&a, "gke-stage"),
        ["default", "ctx-gke-stage", "file-a.yaml"]
    );
    assert_eq!(ask(&b, "eks-1"), ["default", "ctx-eks-1", "file-b.yaml"]);
    // a context of the other file does not exist in this one
    let e = first_error(block_on(
        adapter.namespaces(&TargetId::new(format!("kube/{}#eks-1", a.display()))),
    ));
    assert_eq!(e.code, ErrorCode::TargetNotFound);
    assert_eq!(e.message, "The kubeconfig has no context named eks-1");
}

#[test]
fn case_ekube_09_swift_two_files_three_contexts() {
    let Some(fake) = swift_fake() else { return };
    let dir = temp_dir("swift-two-files");
    let a = dir.join("a.yaml");
    let b = dir.join("b.yaml");
    write_kubeconfig(&a, "gke-prod", &["gke-prod", "gke-stage"]);
    write_kubeconfig(&b, "eks-1", &["eks-1"]);
    let mut env = BTreeMap::new();
    env.insert("HOME".into(), dir.display().to_string());
    env.insert("PATH".into(), "/usr/bin:/bin".into());
    env.insert("FAKE_KUBE_SCENARIO".into(), "k8s-on".into());
    env.insert("FAKE_KUBECTL_METRICS".into(), "1".into());
    env.insert("FAKE_KUBECTL_FORWARD_DELAY_MS".into(), "50".into());
    let mut config = KubeConfig::pinned(fake, env);
    config.ready_timeout = Duration::from_secs(10);
    let kube = KubeAdapter::new(config);
    let targets = [(&a, "gke-prod"), (&a, "gke-stage"), (&b, "eks-1")];
    block_on(async {
        for (file, ctx) in targets {
            let id = TargetId::new(format!("kube/{}#{ctx}", file.display()));
            let namespaces = kube.namespaces(&id).await.unwrap();
            assert!(
                namespaces.contains(&"default".to_string()),
                "{ctx}: {namespaces:?}"
            );
            let pods = kube.pods(&id, None).await.unwrap();
            assert!(!pods.is_empty(), "{ctx}");
            let services = kube.services(&id, Some("default")).await.unwrap();
            assert!(!services.is_empty(), "{ctx}");
            // logs follow and are cancelled by dropping the stream
            let pod = pods
                .iter()
                .find(|p| p.phase == "Running" && p.namespace == "default")
                .unwrap();
            let logs = kube
                .logs()
                .pod(&id, &pod.namespace, &pod.name, None, Some(5), false)
                .await
                .unwrap();
            let first = logs.recv().await.unwrap().unwrap();
            assert!(!first.text.is_empty(), "{ctx}");
            drop(logs);
            // top answers (metrics on)
            let metrics = kube.top(&id, &pod.namespace, &pod.name).await.unwrap();
            assert!(
                matches!(metrics, PodMetrics::Usage { .. } | PodMetrics::NotYet),
                "{ctx}: {metrics:?}"
            );
            // port forward, list, stop
            let service = services
                .iter()
                .find(|s| !s.selector.is_empty())
                .expect("a service with a selector");
            let port = service.ports.first().map(|p| p.port).unwrap_or(80);
            let forward = kube
                .port_forward(&id, &service.namespace, &service.name, port, None)
                .await
                .unwrap();
            assert_eq!(kube.port_forwards().await.unwrap().len(), 1);
            assert!(forward.local_port > 0);
            kube.stop_port_forward(&forward.id).await.unwrap();
            assert!(kube.port_forwards().await.unwrap().is_empty());
            // delete a pod, the cluster says so
            kube.delete(&id, KubeObjectKind::Pod, &pod.namespace, &pod.name)
                .await
                .unwrap();
            let e = kube
                .delete(&id, KubeObjectKind::Pod, "default", "no-such-pod")
                .await
                .unwrap_err();
            assert_eq!(e.message, "No pod no-such-pod in default", "{ctx}");
        }
        // a context that is not in the file
        let missing = TargetId::new(format!("kube/{}#eks-1", a.display()));
        assert_eq!(
            kube.namespaces(&missing).await.unwrap_err().code,
            ErrorCode::TargetNotFound
        );
        let down = KubeAdapter::new({
            let mut env = BTreeMap::new();
            env.insert("HOME".into(), dir.display().to_string());
            env.insert("PATH".into(), "/usr/bin:/bin".into());
            env.insert("FAKE_KUBE_SCENARIO".into(), "error".into());
            KubeConfig::pinned(swift_fake().unwrap(), env)
        });
        let id = TargetId::new(format!("kube/{}#gke-prod", a.display()));
        assert_eq!(
            down.pods(&id, None).await.unwrap_err().code,
            ErrorCode::HostUnreachable
        );
    });
}

#[test]
fn case_ekube_10_unknown_context() {
    let lab = Lab::new("unknown-ctx");
    let e = first_error(block_on(lab.adapter().pods(&default_target("nope"), None)));
    assert_eq!(e.code, ErrorCode::TargetNotFound);
    let e = first_error(block_on(
        lab.adapter().pods(&TargetId::colima("gone"), None),
    ));
    assert_eq!(e.code, ErrorCode::KubernetesOff);
    assert_eq!(e.message, "Kubernetes is off on gone");
}

#[test]
fn case_ekube_11_delete() {
    let lab = Lab::new("delete");
    let kube = lab.adapter();
    let t = default_target("colima");
    block_on(kube.delete(&t, KubeObjectKind::Pod, "default", "web-1")).unwrap();
    block_on(kube.delete(&t, KubeObjectKind::Service, "default", "web")).unwrap();
    assert_eq!(
        lab.calls(),
        [
            "--context colima delete pod web-1 -n default --request-timeout=20s",
            "--context colima delete service web -n default --request-timeout=20s"
        ]
    );
    let e = first_error(block_on(kube.delete(
        &t,
        KubeObjectKind::Pod,
        "default",
        "ghost",
    )));
    assert_eq!(e.message, "No pod ghost in default");
}

#[test]
fn case_ekube_12_logs_follow() {
    let lab = Lab::new("logs");
    let stream = block_on(lab.adapter().logs().pod(
        &default_target("colima"),
        "default",
        "web-1",
        Some("nginx"),
        Some(200),
        false,
    ))
    .unwrap();
    let mut lines = Vec::new();
    for _ in 0..3 {
        lines.push(block_on(stream.recv()).unwrap().unwrap());
    }
    assert_eq!(
        lab.calls()[0],
        "--context colima logs -f --timestamps -n default --tail=200 web-1 -c nginx"
    );
    let texts: Vec<_> = lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(
        texts,
        ["listening on :80", "GET / 200", "no timestamp line"]
    );
    assert_eq!(lines[1].time.unwrap().timestamp(), 1_796_457_602);
    assert!(lines[0].time.is_some() && lines[2].time.is_none());
    // "Defaulted container ..." came on stderr and is not a line
    assert!(!texts.iter().any(|t| t.contains("Defaulted")));
}

#[test]
fn case_ekube_13_logs_previous_and_missing() {
    let lab = Lab::new("logs-prev");
    let t = default_target("colima");
    let stream = block_on(
        lab.adapter()
            .logs()
            .pod(&t, "default", "web-1", None, None, true),
    )
    .unwrap();
    let mut n = 0;
    while block_on(stream.recv()).is_ok() {
        n += 1;
    }
    assert_eq!(n, 3, "the stream ends by itself");
    assert_eq!(
        lab.calls()[0],
        "--context colima logs --previous --timestamps -n default web-1"
    );
    let stream = block_on(
        lab.adapter()
            .logs()
            .pod(&t, "default", "ghost", None, Some(10), true),
    )
    .unwrap();
    let last = block_on(stream.recv()).unwrap();
    assert_eq!(last.unwrap_err().message, "No pod ghost in default");
    assert!(
        block_on(stream.recv()).is_err(),
        "the error is the last item"
    );
}

#[test]
fn case_ekube_14_logs_cancel_kills_kubectl() {
    let lab = Lab::new("logs-cancel");
    let stream = block_on(lab.adapter().logs().pod(
        &default_target("colima"),
        "default",
        "web-1",
        None,
        None,
        false,
    ))
    .unwrap();
    block_on(stream.recv()).unwrap().unwrap();
    wait_for("the following kubectl", || !sleepers(&lab.tag).is_empty());
    let ours = sleepers(&lab.tag);
    drop(stream);
    wait_for("kubectl to end after the stream was dropped", || {
        ours.iter().all(|pid| !process_alive(*pid))
    });
}

#[test]
fn case_ekube_15_port_forward_start_list_stop() {
    let lab = Lab::new("forward");
    let kube = lab.adapter();
    let t = default_target("colima");
    let forward = block_on(kube.port_forward(&t, "default", "web", 80, None)).unwrap();
    assert!(forward.local_port > 0);
    assert_eq!((forward.remote_port, forward.service.as_str()), (80, "web"));
    assert_eq!(
        forward.url(),
        format!("http://localhost:{}", forward.local_port)
    );
    assert_eq!(
        lab.calls()[0],
        format!(
            "--context colima port-forward -n default service/web {}:80",
            forward.local_port
        )
    );
    assert_eq!(
        block_on(kube.port_forwards()).unwrap(),
        std::slice::from_ref(&forward)
    );
    // a given local port is used; a pod is forwarded as pod/NAME
    let second =
        block_on(kube.port_forward(&t, "default", "pod/web-1", 8080, Some(18081))).unwrap();
    assert_eq!(second.local_port, 18081);
    assert!(lab.calls()[1].ends_with("port-forward -n default pod/web-1 18081:8080"));
    assert_eq!(block_on(kube.port_forwards()).unwrap().len(), 2);
    let ours = sleepers(&lab.tag);
    block_on(kube.stop_port_forward(&forward.id)).unwrap();
    block_on(kube.stop_port_forward(&second.id)).unwrap();
    assert!(block_on(kube.port_forwards()).unwrap().is_empty());
    wait_for("both kubectl to end", || {
        ours.iter().all(|p| !process_alive(*p))
    });
    let e = first_error(block_on(kube.stop_port_forward("fwd-999")));
    assert_eq!(e.code, ErrorCode::InvalidInput);
}

#[test]
fn case_ekube_16_port_forward_failure_and_death() {
    let t = default_target("colima");
    let lab = Lab::new("forward-fail").scenario("FAKE_FORWARD", "fail");
    let kube = lab.adapter();
    let e = first_error(block_on(kube.port_forward(
        &t,
        "default",
        "web",
        80,
        Some(18082),
    )));
    assert_eq!(e.code, ErrorCode::CommandFailed);
    assert!(
        e.message.contains("unable to listen on port 18082"),
        "{}",
        e.message
    );
    assert!(block_on(kube.port_forwards()).unwrap().is_empty());

    // kubectl says nothing in time
    let lab = Lab::new("forward-silent").scenario("FAKE_FORWARD", "silent");
    let kube = lab.adapter_with(|c| c.ready_timeout = Duration::from_millis(300));
    let e = first_error(block_on(kube.port_forward(&t, "default", "web", 80, None)));
    assert_eq!(e.code, ErrorCode::Timeout);

    // a forward that dies leaves the list and keeps the reason until stopped
    let lab = Lab::new("forward-die").scenario("FAKE_FORWARD", "die");
    let kube = lab.adapter();
    let forward = block_on(kube.port_forward(&t, "default", "web", 80, None)).unwrap();
    wait_for("the forward to leave the list", || {
        block_on(kube.port_forwards()).unwrap().is_empty()
    });
    let said = block_on(kube.port_forward_failure(&forward.id)).unwrap();
    assert!(said.contains("lost connection to pod"), "{said}");
    block_on(kube.stop_port_forward(&forward.id)).unwrap();
    assert!(block_on(kube.port_forward_failure(&forward.id)).is_none());
}

#[test]
fn case_ekube_17_drop_stops_forwards() {
    let lab = Lab::new("drop");
    let kube = lab.adapter();
    let logs = kube.logs();
    let t = default_target("colima");
    block_on(kube.port_forward(&t, "default", "web", 80, None)).unwrap();
    let ours = sleepers(&lab.tag);
    assert_eq!(ours.len(), 1);
    drop(kube);
    assert!(
        ours.iter().all(|p| process_alive(*p)),
        "the logs half still shares the forwards"
    );
    drop(logs);
    wait_for("the forward's kubectl to end", || {
        ours.iter().all(|p| !process_alive(*p))
    });
}

#[test]
fn case_ekube_18_top() {
    let t = default_target("colima");
    let lab = Lab::new("top");
    assert_eq!(
        block_on(lab.adapter().top(&t, "default", "web-1")).unwrap(),
        PodMetrics::Usage {
            cpu_millicores: 3,
            memory_bytes: 12 * 1024 * 1024
        }
    );
    assert_eq!(
        lab.calls()[0],
        "--context colima top pod web-1 -n default --no-headers --request-timeout=20s"
    );
    let lab = Lab::new("top-none").scenario("FAKE_TOP", "none");
    assert_eq!(
        block_on(lab.adapter().top(&t, "default", "web-1")).unwrap(),
        PodMetrics::NoMetricsServer
    );
    let lab = Lab::new("top-notyet").scenario("FAKE_TOP", "notyet");
    assert_eq!(
        block_on(lab.adapter().top(&t, "default", "web-1")).unwrap(),
        PodMetrics::NotYet
    );
}

#[test]
fn case_ekube_19_exec_pod_terminal() {
    let lab = Lab::new("exec");
    let session = block_on(lab.adapter().exec().pod(
        &default_target("colima"),
        "default",
        "web-1",
        Some("nginx"),
        TerminalSize::default(),
    ))
    .unwrap();
    let output = session.output();
    let mut seen = Vec::new();
    let read_until = |needle: &str, seen: &mut Vec<u8>| {
        let start = Instant::now();
        while !String::from_utf8_lossy(seen).contains(needle) {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "no {needle:?} in {:?}",
                String::from_utf8_lossy(seen)
            );
            if let Ok(chunk) = output.try_recv() {
                seen.extend(chunk);
            } else {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    };
    read_until("/ # ", &mut seen);
    block_on(session.write(b"echo hi-from-pod\n")).unwrap();
    read_until("hi-from-pod\r\n/ # ", &mut seen);
    block_on(session.resize(TerminalSize {
        columns: 100,
        rows: 30,
    }))
    .unwrap();
    block_on(session.write(b"exit\n")).unwrap();
    wait_for("the exit code", || block_on(session.exit_code()) == Some(0));
    let line = lab.calls().remove(0);
    assert!(
        line.starts_with(
            "--context colima exec -it web-1 -n default -c nginx -- sh -c command -v bash"
        ),
        "{line}"
    );
}

#[test]
fn case_ekube_20_no_kubectl() {
    let dir = temp_dir("no-kubectl");
    let mut env = BTreeMap::new();
    env.insert("HOME".into(), dir.display().to_string());
    env.insert("PATH".into(), dir.join("empty").display().to_string());
    let mut config = KubeConfig::from_process();
    config.env = env;
    config.login_shell_path = false;
    let e = first_error(block_on(
        KubeAdapter::new(config).pods(&default_target("colima"), None),
    ));
    assert_eq!(e.code, ErrorCode::KubectlMissing);
    assert_eq!(e.message, "kubectl is not installed");
    assert!(e.recovery.unwrap().contains("brew install kubectl"));
    // a pinned kubectl that does not exist is the same plain error
    let missing = KubeAdapter::new(KubeConfig::pinned(dir.join("nope"), BTreeMap::new()));
    assert_eq!(
        first_error(block_on(missing.namespaces(&default_target("a")))).code,
        ErrorCode::KubectlMissing
    );
}

#[test]
fn case_ekube_21_unreachable() {
    let lab = Lab::new("unreachable").scenario("FAKE_SCENARIO", "unreachable");
    let e = first_error(block_on(
        lab.adapter().pods(&default_target("gke-prod"), None),
    ));
    assert_eq!(e.code, ErrorCode::HostUnreachable);
    assert_eq!(e.message, "The cluster gke-prod does not answer");
    assert!(e.recovery.unwrap().contains("VPN"));
    let e = first_error(block_on(
        lab.adapter().pods(&TargetId::colima("work"), None),
    ));
    assert!(e.recovery.unwrap().contains("machine is running"));
}

#[test]
fn case_ekube_22_expired_token() {
    for scenario in ["expired", "expired-plugin"] {
        let lab = Lab::new("expired").scenario("FAKE_SCENARIO", scenario);
        let e = first_error(block_on(
            lab.adapter().namespaces(&default_target("gke-prod")),
        ));
        assert_eq!(e.code, ErrorCode::KubeAuthExpired, "{scenario}");
        assert_eq!(e.message, "The credentials for gke-prod have expired");
    }
    // the same on a stream
    let lab = Lab::new("expired-logs").scenario("FAKE_SCENARIO", "expired");
    let stream = block_on(lab.adapter().logs().pod(
        &default_target("gke-prod"),
        "default",
        "web",
        None,
        None,
        false,
    ))
    .unwrap();
    assert_eq!(
        block_on(stream.recv()).unwrap().unwrap_err().code,
        ErrorCode::KubeAuthExpired
    );
    for text in [
        "error: You must be logged in to the server (Unauthorized)",
        "Unable to connect to the server: Token has expired and refresh failed",
        "error: getting credentials: exec: executable kubelogin failed with exit code 1",
        "Unable to connect to the server: AADSTS700082: The refresh token has expired. Run az login",
        "Your SSO session has expired. Run aws sso login",
    ] {
        let target = KubeTarget::from_id(&default_target("x")).unwrap();
        assert_eq!(classify_kubectl_error(text, &target).code, ErrorCode::KubeAuthExpired, "{text}");
    }
}

#[test]
fn case_ekube_23_forbidden() {
    let lab = Lab::new("forbidden").scenario("FAKE_SCENARIO", "forbidden");
    let e = first_error(block_on(
        lab.adapter().pods(&default_target("gke-prod"), None),
    ));
    assert_eq!(e.code, ErrorCode::PermissionDenied);
    assert!(e.message.starts_with("The cluster gke-prod refused this: pods is forbidden: User \"kim\" cannot list resource"), "{}", e.message);
    assert!(e.recovery.unwrap().contains("access"));
}

#[test]
fn case_ekube_24_auth_plugin_missing() {
    let lab = Lab::new("plugin-missing").scenario("FAKE_SCENARIO", "plugin");
    let e = first_error(block_on(
        lab.adapter().pods(&default_target("gke-prod"), None),
    ));
    assert_eq!(e.code, ErrorCode::CommandFailed);
    assert_eq!(
        e.message,
        "The sign-in tool gke-gcloud-auth-plugin for gke-prod is not installed"
    );
    assert!(e.recovery.unwrap().contains("gke-gcloud-auth-plugin"));
}

#[test]
fn case_ekube_25_plugin_on_login_path() {
    // The app's PATH is short; the plugin sits in a folder only the login shell (or the usual folders) names.
    let lab = Lab::new("login-path").scenario("FAKE_NEEDS_PLUGIN", "gke-gcloud-auth-plugin");
    let tools = lab.dir.join("cloud/bin");
    std::fs::create_dir_all(&tools).unwrap();
    let plugin = tools.join("gke-gcloud-auth-plugin");
    std::fs::write(&plugin, "#!/bin/sh\nexit 0\n").unwrap();
    make_executable(&plugin);
    let t = default_target("kind-dev");
    // without the folder: named as missing
    let e = first_error(block_on(lab.adapter().namespaces(&t)));
    assert_eq!(
        e.message,
        "The sign-in tool gke-gcloud-auth-plugin for kind-dev is not installed"
    );
    // the merge puts the process PATH first, then the login shell's, then the existing usual folders, with no repeats
    let login = vec![tools.display().to_string(), "/usr/bin".to_string()];
    let merged = proc::merge_path(
        "/usr/bin:/bin",
        &login,
        Some(&lab.dir.display().to_string()),
    );
    let folders: Vec<&str> = merged.split(':').collect();
    assert_eq!(&folders[..3], ["/usr/bin", "/bin", tools.to_str().unwrap()]);
    assert_eq!(folders.iter().filter(|f| **f == "/usr/bin").count(), 1);
    assert_eq!(
        proc::find_in_path("gke-gcloud-auth-plugin", &merged),
        Some(plugin.clone())
    );
    assert_eq!(
        proc::find_in_path("gke-gcloud-auth-plugin", "/usr/bin:/bin"),
        None
    );
    // a login shell that prints its PATH: the probe reads it between markers and ignores noise
    let shell = lab.dir.join("fake-shell");
    std::fs::write(
        &shell,
        format!(
            "#!/bin/sh\necho 'noise on stdout'\necho 'no job control' >&2\nprintf '__DESK_PATH__%s__DESK_PATH__' '{}:/usr/bin'\n",
            tools.display()
        ),
    )
    .unwrap();
    make_executable(&shell);
    assert_eq!(
        probe_for_test(shell.to_str().unwrap()),
        vec![tools.display().to_string(), "/usr/bin".to_string()]
    );
    // and kubectl really gets that PATH: with the folder in the PATH the call succeeds
    let mut env = lab.env.clone();
    env.insert("PATH".into(), format!("/usr/bin:/bin:{}", tools.display()));
    let ok = KubeAdapter::new(KubeConfig::pinned(lab.kubectl.clone(), env));
    assert!(block_on(ok.namespaces(&t)).is_ok());
    assert!(
        std::fs::read_to_string(format!("{}.env", lab.log.display()))
            .unwrap()
            .contains(&tools.display().to_string())
    );
}

fn probe_for_test(shell: &str) -> Vec<String> {
    proc::probe_login_shell_for_tests(shell)
}

#[test]
fn case_ekube_26_call_timeout() {
    let lab = Lab::new("timeout").scenario("FAKE_SCENARIO", "hang");
    let kube = lab.adapter_with(|c| c.call_timeout = Duration::from_millis(400));
    let start = Instant::now();
    let e = first_error(block_on(kube.pods(&default_target("colima"), None)));
    assert_eq!(e.code, ErrorCode::Timeout);
    assert_eq!(e.message, "kubectl did not answer in time");
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn case_ekube_27_pinned_run_ignores_real_path() {
    let lab = Lab::new("pinned");
    let kube = lab.adapter();
    let (program, args) =
        block_on(kube.command_line(&default_target("colima"), &["get", "pods"])).unwrap();
    assert_eq!(program, lab.kubectl);
    assert_eq!(args, ["--context", "colima", "get", "pods"]);
    // the PATH kubectl would get is exactly the one given
    let calls_path = {
        block_on(kube.namespaces(&default_target("colima"))).unwrap();
        std::fs::read_to_string(format!("{}.env", lab.log.display())).unwrap()
    };
    assert_eq!(calls_path.trim(), "PATH=/usr/bin:/bin");
}

#[test]
fn case_ekube_28_docker_side_unsupported() {
    let lab = Lab::new("docker-side");
    let kube = lab.adapter();
    let t = default_target("colima");
    let e = first_error(block_on(kube.logs().container(
        &t,
        "abc",
        Default::default(),
    )));
    assert_eq!(e.code, ErrorCode::Unsupported);
    let e = first_error(block_on(kube.exec().container(
        &t,
        "abc",
        &[],
        TerminalSize::default(),
    )));
    assert_eq!(e.code, ErrorCode::Unsupported);
    let e = first_error(block_on(kube.exec().machine(&t, TerminalSize::default())));
    assert_eq!(e.code, ErrorCode::Unsupported);
    // a Docker target is not a Kubernetes target
    let docker = TargetId::new("docker/unix:///var/run/docker.sock");
    assert_eq!(
        first_error(block_on(kube.pods(&docker, None))).code,
        ErrorCode::Unsupported
    );
}

#[test]
fn case_ekube_29_quantities() {
    assert_eq!(
        parse::top("web-1   250000000n   1Gi\n"),
        Some(PodMetrics::Usage {
            cpu_millicores: 250,
            memory_bytes: 1 << 30
        })
    );
    assert_eq!(
        parse::top("web-1   1   512Ki"),
        Some(PodMetrics::Usage {
            cpu_millicores: 1000,
            memory_bytes: 512 * 1024
        })
    );
    assert_eq!(
        parse::top("web-1   1500u   2M"),
        Some(PodMetrics::Usage {
            cpu_millicores: 1,
            memory_bytes: 2_000_000
        })
    );
    assert_eq!(parse::top(""), None);
    assert_eq!(parse::top("web-1 3m"), None);
    assert_eq!(
        parse::top_failure(
            "Error from server (NotFound): podmetrics.metrics.k8s.io \"x\" not found"
        ),
        Some(PodMetrics::NotYet)
    );
    assert_eq!(parse::top_failure("error: connection reset"), None);
    let line = parse::log_line(
        "2026-12-05T08:00:01.123456789Z listening on :80",
        desk_model::LogStream::Stdout,
    );
    assert_eq!(line.text, "listening on :80");
    assert_eq!(line.time.unwrap().timestamp_subsec_millis(), 123);
}

// ---- the fallback through `colima ssh` (kube-engine S14, S15) -------------------------------------------------------------------

/// A `colima` that logs its arguments and answers like the k3s kubectl inside the machine.
const SH_COLIMA: &str = r#"#!/bin/sh
echo "$*" >> "$FAKE_LOG"
case "$*" in
  *"get pods"*) /bin/cat "$FAKE_GOLDEN/pods.json";;
  *"get namespaces"*) echo '{"items":[{"metadata":{"name":"default"}}]}';;
  *"get services"*) /bin/cat "$FAKE_GOLDEN/services.json";;
  *delete*) echo 'pod "web-1" deleted';;
esac
"#;

fn no_kubectl_lab(name: &str) -> (Lab, PathBuf) {
    let mut lab = Lab::new(name);
    lab.env
        .insert("PATH".into(), lab.dir.join("empty").display().to_string());
    let colima = lab.dir.join("colima");
    std::fs::write(&colima, SH_COLIMA).unwrap();
    make_executable(&colima);
    (lab, colima)
}

fn fallback_adapter(lab: &Lab, colima: &Path) -> KubeAdapter {
    let mut config = KubeConfig::from_process();
    config.env = lab.env.clone();
    config.login_shell_path = false;
    config.colima = Some(colima.to_path_buf());

    KubeAdapter::new(config)
}

#[test]
fn case_ekube_30_colima_ssh_fallback() {
    let (lab, colima) = no_kubectl_lab("fallback");
    let adapter = fallback_adapter(&lab, &colima);
    // The default machine and a named one: lists, namespaces and delete run through `colima ssh` on the machine's profile, with no
    // --context or --kubeconfig (the machine's own kubectl reads its own file).
    let pods = block_on(adapter.pods(&TargetId::new("colima/default"), None)).unwrap();
    assert!(!pods.is_empty());
    let target = TargetId::new("colima/work");
    assert_eq!(block_on(adapter.namespaces(&target)).unwrap(), ["default"]);
    block_on(adapter.services(&target, Some("default"))).unwrap();
    block_on(adapter.delete(&target, KubeObjectKind::Pod, "default", "web-1")).unwrap();
    let calls = lab.calls();
    assert_eq!(calls.len(), 4, "{calls:?}");
    assert!(
        calls[0].starts_with(
            "ssh --profile default -- sudo k3s kubectl get pods --all-namespaces -o json"
        ),
        "{}",
        calls[0]
    );
    assert!(
        calls[1].starts_with("ssh --profile work -- sudo k3s kubectl get namespaces"),
        "{}",
        calls[1]
    );
    assert!(
        calls[3].starts_with("ssh --profile work -- sudo k3s kubectl delete pod web-1 -n default"),
        "{}",
        calls[3]
    );
    assert!(
        calls
            .iter()
            .all(|c| !c.contains("--context") && !c.contains("--kubeconfig")),
        "{calls:?}"
    );
}

#[test]
fn case_ekube_31_fallback_needs_a_colima_cluster_and_no_port_forward() {
    let (lab, colima) = no_kubectl_lab("fallback-limits");
    let adapter = fallback_adapter(&lab, &colima);
    // S15: a port forward needs the Mac's own kubectl, even when the machine could answer reads.
    let e = first_error(block_on(adapter.port_forward(
        &TargetId::new("colima/default"),
        "default",
        "web",
        80,
        None,
    )));
    assert_eq!(e.code, ErrorCode::KubectlMissing);
    // A cluster that is not a Colima machine's has no machine to ask.
    let e = first_error(block_on(adapter.pods(&default_target("kind-dev"), None)));
    assert_eq!(e.code, ErrorCode::KubectlMissing);
    // Without a colima there is no fallback either (S16).
    let mut config = KubeConfig::from_process();
    config.env = lab.env.clone();
    config.login_shell_path = false;
    let e = first_error(block_on(
        KubeAdapter::new(config).pods(&TargetId::new("colima/default"), None),
    ));
    assert_eq!(e.code, ErrorCode::KubectlMissing);
    assert!(lab.calls().is_empty(), "{:?}", lab.calls());
}

/// CASE-EKUBE-32 (ia-S63): a sign-in that waits (the fake's `version` starts a plugin that waits, and the plugin starts a "browser" in
/// the background) is cancelled by dropping its future: kubectl and the plugin end at once, not at the three-minute deadline; the
/// browser is not killed.
#[test]
fn case_ekube_32_cancelled_sign_in_kills_kubectl_and_its_plugin_not_the_browser() {
    let lab = Lab::new("sign-in-cancel").scenario("FAKE_SCENARIO", "signin-hang");
    let browser_tag = format!("{}1", lab.tag);
    let lab = lab.scenario("FAKE_BROWSER", &browser_tag);
    let kube = lab.adapter();
    let target = default_target("colima");
    let mut future = Box::pin(kube.sign_in(&target));
    let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let start = Instant::now();
    loop {
        assert!(
            future.as_mut().poll(&mut cx).is_pending(),
            "the sign-in waits"
        );
        if !sleepers(&lab.tag).is_empty() && !sleepers(&browser_tag).is_empty() {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "the plugin and the browser started"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
    let plugin = sleepers(&lab.tag);
    let browser = sleepers(&browser_tag);
    drop(future);
    wait_for("kubectl's plugin to end after the cancel", || {
        plugin.iter().all(|pid| !process_alive(*pid))
    });
    assert!(start.elapsed() < Duration::from_secs(15));
    // The browser stays open.
    std::thread::sleep(Duration::from_millis(300));
    let alive = browser.iter().all(|pid| process_alive(*pid));
    for pid in &browser {
        let _ = std::process::Command::new("kill")
            .arg(pid.to_string())
            .status();
    }
    assert!(alive, "the browser was killed");
}

// ---- R07: the kinds of a remote cluster (docs/spec-kube-remote.md, cases CASE-KRM-*) ------------------------------------------------

fn big_synth() -> (desk_fakes::kube_synth::Synth, Vec<desk_model::Pod>) {
    let file = desk_fakes::World::file("k8s-big").unwrap();
    let remote = file
        .remote
        .iter()
        .find(|r| r.connection.name == "sbase-dev")
        .unwrap();
    let pods = remote.content.pods.clone();
    (
        desk_fakes::kube_synth::synth(&pods, &remote.content.services, file.now),
        pods,
    )
}

#[test]
fn case_krm_29_every_kind_reads_back_from_kubectl_json() {
    use desk_fakes::kube_synth::json as kj;
    let (synth, pods) = big_synth();
    assert_eq!(pods.len(), 1550, "the big world has the owner's 1550 pods");
    let namespaces: std::collections::BTreeSet<_> = pods.iter().map(|p| &p.namespace).collect();
    assert_eq!(namespaces.len(), 53);
    for kind in desk_model::WorkloadKind::ALL {
        let mine: Vec<_> = synth
            .workloads
            .iter()
            .filter(|w| w.kind == kind)
            .cloned()
            .collect();
        assert!(!mine.is_empty(), "the big world has {kind:?}s");
        let text = kj::list(mine.iter().map(kj::workload).collect()).to_string();
        let back = parse_more::workloads(&text, kind).unwrap();
        for (a, b) in back.iter().zip(&mine) {
            assert_eq!(
                (&a.namespace, &a.name, a.desired, a.ready),
                (&b.namespace, &b.name, b.desired, b.ready)
            );
            assert_eq!(a.schedule, b.schedule);
            assert_eq!(a.images, b.images);
        }
        assert_eq!(back.len(), mine.len());
    }
    let nodes =
        parse_more::nodes(&kj::list(synth.nodes.iter().map(kj::node).collect()).to_string())
            .unwrap();
    assert_eq!(nodes, synth.nodes);
    let events =
        parse_more::events(&kj::list(synth.events.iter().map(kj::event).collect()).to_string())
            .unwrap();
    assert_eq!(events.len(), synth.events.len());
    assert!(
        events.windows(2).all(|w| w[0].last_seen >= w[1].last_seen),
        "newest first"
    );
    let cms = parse_more::config_maps(
        &kj::list(synth.config_maps.iter().map(kj::config_map).collect()).to_string(),
    )
    .unwrap();
    assert_eq!(cms, synth.config_maps);
    let ings = parse_more::ingresses(
        &kj::list(synth.ingresses.iter().map(kj::ingress).collect()).to_string(),
    )
    .unwrap();
    assert_eq!(ings, synth.ingresses);
}

#[test]
fn case_krm_22_a_secret_list_keeps_keys_never_values() {
    use desk_fakes::kube_synth::json as kj;
    let (synth, _) = big_synth();
    let text = kj::list(synth.secrets.iter().map(kj::secret).collect()).to_string();
    assert!(
        text.contains("\"data\""),
        "kubectl's JSON carries the values"
    );
    let back = parse_more::secrets(&text).unwrap();
    assert_eq!(back, synth.secrets);
    let shown = format!("{back:?}");
    let value =
        desk_fakes::kube_synth::secret_value(&back[0].namespace, &back[0].name, &back[0].keys[0]);
    assert!(!shown.contains(&value), "no value is kept");
    assert_eq!(
        parse_more::base64_text(&kj::base64(&value)).as_deref(),
        Some(value.as_str())
    );
    assert_eq!(
        parse_more::base64_text("aGVsbG8=").as_deref(),
        Some("hello")
    );
    assert_eq!(parse_more::base64_text("not base64!"), None);
}

#[test]
fn case_krm_08_a_pod_whole_with_env_by_reference() {
    let (_, pods) = big_synth();
    let pod = pods
        .iter()
        .find(|p| p.phase == "Running" && p.namespace != "kube-system")
        .unwrap();
    let detail = desk_fakes::kube_synth::pod_detail(pod);
    let mut item = serde_json::json!({
        "apiVersion": "v1", "kind": "Pod",
        "metadata": {"name": pod.name, "namespace": pod.namespace, "creationTimestamp": "2026-11-30T09:00:00Z", "labels": pod.labels,
                     "ownerReferences": [{"kind": "ReplicaSet", "name": "web-7d4b9c8f6d"}]},
        "spec": {"containers": desk_fakes::kube_synth::json::containers(&detail), "nodeName": "node-1", "serviceAccountName": "default"},
        "status": {"phase": "Running", "podIP": "10.42.0.9", "qosClass": "Burstable", "startTime": "2026-11-30T09:00:00Z",
                   "conditions": [{"type": "Ready", "status": "True"}],
                   "containerStatuses": [{"name": pod.containers[0], "ready": true, "restartCount": 2,
                                          "state": {"running": {"startedAt": "2026-11-30T09:00:05Z"}},
                                          "lastState": {"terminated": {"reason": "OOMKilled", "exitCode": 137}}}]},
    });
    item["spec"]["containers"][0]["env"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"name": "API_KEY", "valueFrom": {"secretKeyRef": {"name": "api", "key": "key"}}}));
    let d = parse_more::pod_detail(&item.to_string()).unwrap();
    assert_eq!(
        d.owner,
        Some(("ReplicaSet".into(), "web-7d4b9c8f6d".into()))
    );
    assert_eq!(d.qos.as_deref(), Some("Burstable"));
    let c = &d.containers[0];
    assert_eq!(c.state, "Running");
    assert_eq!(c.restarts, 2);
    assert_eq!(c.last_terminated.as_deref(), Some("OOMKilled, exit 137"));
    let words: Vec<String> = c
        .env
        .iter()
        .map(|e| format!("{}={}", e.name, e.value.words()))
        .collect();
    assert!(
        words.contains(&"API_KEY=from Secret api · key".to_string()),
        "{words:?}"
    );
    assert!(
        words
            .iter()
            .any(|w| w.starts_with("LOG_LEVEL=from ConfigMap")),
        "{words:?}"
    );
    assert!(words.contains(&"POD_IP=from field status.podIP".to_string()));
    assert_eq!(c.env_from.len(), 1);
    assert_eq!(c.requests.get("cpu").map(String::as_str), Some("100m"));
}

#[test]
fn case_krm_11_yaml_without_managed_fields() {
    let yaml = "apiVersion: v1\nkind: Pod\nmetadata:\n  managedFields:\n  - apiVersion: v1\n    fieldsType: FieldsV1\n    fieldsV1:\n      f:metadata: {}\n  name: web-1\n  namespace: default\nspec:\n  containers:\n  - name: web\n";
    let out = adapter::strip_managed_fields(yaml);
    assert!(!out.contains("managedFields"));
    assert!(!out.contains("fieldsType"));
    assert!(out.contains("  name: web-1\n"));
    assert!(out.contains("  - name: web\n"));
}

#[test]
fn case_krm_23_node_metrics_read() {
    let rows = "node-1   640m   8%   5120Mi   16%\nnode-2   1   12%   2Gi   6%\n";
    let m = parse_more::top_nodes(rows);
    assert_eq!(m.len(), 2);
    assert_eq!((m[0].cpu_millicores, m[0].memory_bytes), (640, 5120 << 20));
    assert_eq!((m[1].cpu_millicores, m[1].memory_bytes), (1000, 2 << 30));
}

#[test]
fn case_krm_27_one_list_per_kind_in_chunks() {
    let lab = Lab::new("kinds");
    let kube = lab.adapter();
    let t = default_target("colima");
    for kind in desk_model::WorkloadKind::ALL {
        let _ = block_on(kube.workloads(&t, kind, None));
    }
    let _ = block_on(kube.config_maps(&t, Some("default")));
    let _ = block_on(kube.secrets(&t, None));
    let _ = block_on(kube.events(&t, Some("default"), Some(("Pod", "web-1"))));
    let _ = block_on(kube.scale(
        &t,
        desk_model::WorkloadKind::Deployment,
        "default",
        "web",
        3,
    ));
    let _ =
        block_on(kube.rollout_restart(&t, desk_model::WorkloadKind::Deployment, "default", "web"));
    let calls = lab.calls();
    assert_eq!(
        &calls[..5],
        [
            "--context colima get deployments --all-namespaces --chunk-size=500 -o json --request-timeout=20s",
            "--context colima get statefulsets --all-namespaces --chunk-size=500 -o json --request-timeout=20s",
            "--context colima get daemonsets --all-namespaces --chunk-size=500 -o json --request-timeout=20s",
            "--context colima get jobs --all-namespaces --chunk-size=500 -o json --request-timeout=20s",
            "--context colima get cronjobs --all-namespaces --chunk-size=500 -o json --request-timeout=20s",
        ]
    );
    assert_eq!(
        calls[5],
        "--context colima get configmaps -n default --chunk-size=500 -o json --request-timeout=20s"
    );
    assert_eq!(calls[6], "--context colima get secrets --all-namespaces --chunk-size=500 -o json --request-timeout=20s");
    assert_eq!(
        calls[7],
        "--context colima get events -n default --field-selector=involvedObject.kind=Pod,involvedObject.name=web-1 --chunk-size=500 -o json --request-timeout=20s"
    );
    assert_eq!(
        calls[8],
        "--context colima scale deployments/web -n default --replicas=3 --request-timeout=20s"
    );
    assert_eq!(
        calls[9],
        "--context colima rollout restart deployments/web -n default --request-timeout=20s"
    );
    assert_eq!(calls.len(), 10, "one call per list, none per row");
}

#[test]
fn case_krm_12_a_shell_line_is_quoted_for_sh() {
    assert_eq!(adapter::shell_quote("web-1"), "web-1");
    assert_eq!(adapter::shell_quote("a b"), "'a b'");
    assert_eq!(adapter::shell_quote("it's"), "'it'\\''s'");
}

impl Lab {
    /// Each call's arguments, one line per call, every argument in brackets.
    fn argv(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("argv.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn with_argv(self) -> Self {
        let log = self.dir.join("argv.log").display().to_string();
        self.scenario("FAKE_ARGV", &log)
    }
}

/// kube-remote-S10: Exec runs `kubectl exec POD -n NS [-c C] -- sh -c '<the line>'`: the line is one argument after the `--`, so spaces,
/// quotes, pipes and `$` reach the container's `sh` as typed; kubectl's "Defaulted container" note is not output.
#[test]
fn case_krm_10_exec_passes_the_command_as_one_word_after_the_separator() {
    let lab = Lab::new("exec-args")
        .with_argv()
        .scenario("FAKE_EXEC_RUN", "1");
    let kube = lab.adapter();
    let t = default_target("colima");
    let line = r#"echo "a  b" 'c d' | tr a-z A-Z; echo $((1+2))"#;
    let out = block_on(kube.exec_command(&t, "shop", "web-1", Some("nginx"), line)).unwrap();
    assert_eq!(out.code, 0);
    assert_eq!(
        out.stdout.trim_end(),
        "A  B C D\n3",
        "the container's sh read the line whole"
    );
    assert_eq!(out.stderr, "", "kubectl's note is not the command's");
    assert_eq!(
        lab.argv()[0],
        format!("[--context][colima][exec][web-1][-n][shop][-c][nginx][--][sh][-c][{line}]")
    );
    // No container picked: kubectl chooses (no -c).
    let out = block_on(kube.exec_command(&t, "shop", "web-1", None, "exit 3")).unwrap();
    assert_eq!(out.code, 3, "the command's own status");
    assert_eq!(
        lab.argv()[1],
        "[--context][colima][exec][web-1][-n][shop][--][sh][-c][exit 3]"
    );
}

/// kube-remote-S11: Open Shell in Terminal runs one line in `sh`: run here, the fake kubectl gets exactly the words of an interactive
/// exec (`-it`, the container, the `--`, bash or sh), a kubeconfig path with a space kept whole.
#[test]
fn case_krm_11_open_shell_line_splits_into_the_exact_kubectl_words() {
    let lab = Lab::new("shell-line").with_argv();
    let spaced = lab.dir.join("my configs");
    std::fs::create_dir_all(&spaced).unwrap();
    let config = spaced.join("team config.yaml");
    write_kubeconfig(&config, "dev", &["dev"]);
    let kube = lab.adapter();
    let file = config.display().to_string();
    let t = TargetId::kube(&file, "dev");
    let (line, env) = block_on(kube.shell_line(&t, "shop", "web-1", Some("side car"))).unwrap();
    assert!(line.contains(&adapter::shell_quote(&file)), "{line}");
    // The line, as Terminal's sh reads it.
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(&line)
        .env_clear()
        .envs(&env)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    let argv = lab.argv();
    assert_eq!(
        argv[0],
        format!(
            "[--kubeconfig][{file}][--context][dev][exec][-it][web-1][-n][shop][-c][side car][--][sh][-c][{}]",
            adapter::SHELL_COMMAND
        )
    );
}

/// kube-remote-S11: the terminal is opened the Mac way (Terminal through `open -a`, AppleScript should that fail) or the Linux way
/// ($TERMINAL, then x-terminal-emulator, GNOME Terminal, Konsole... that are installed), always on `sh <script>`.
#[test]
fn case_krm_11_terminal_launchers_per_system() {
    use crate::install::exec::terminal_launchers;
    let script = "/tmp/x y/shell.sh";
    let mac = terminal_launchers("macos", script, None, |_| true);
    assert_eq!(
        mac[0],
        (
            "open".to_string(),
            vec!["-a".to_string(), "Terminal".into(), script.into()]
        )
    );
    assert_eq!(mac[1].0, "osascript");
    assert_eq!(
        mac[1].1,
        [
            "-e",
            "tell application \"Terminal\"",
            "-e",
            "activate",
            "-e",
            "do script \"sh '/tmp/x y/shell.sh'\"",
            "-e",
            "end tell"
        ]
    );
    let only = |have: &'static [&'static str]| move |n: &str| have.contains(&n);
    let linux = terminal_launchers("linux", script, None, only(&["konsole", "gnome-terminal"]));
    assert_eq!(
        linux,
        vec![
            (
                "gnome-terminal".to_string(),
                vec!["--".to_string(), "sh".into(), script.into()]
            ),
            (
                "konsole".to_string(),
                vec!["-e".to_string(), "sh".into(), script.into()]
            ),
        ],
        "in the order of preference, only those installed"
    );
    let first = terminal_launchers(
        "linux",
        script,
        None,
        only(&["x-terminal-emulator", "xterm"]),
    );
    assert_eq!(first[0].0, "x-terminal-emulator");
    assert_eq!(first[0].1, ["-e", "sh", script]);
    let chosen = terminal_launchers(
        "linux",
        script,
        Some("wezterm"),
        only(&["wezterm", "xterm"]),
    );
    assert_eq!(
        chosen[0],
        (
            "wezterm".to_string(),
            vec!["-e".to_string(), "sh".into(), script.into()]
        )
    );
    assert!(terminal_launchers("linux", script, None, |_| false).is_empty());
}

/// kube-remote-S09: a follow is `kubectl logs -f` of the chosen container; dropping the stream stops it (no kubectl left), and a
/// container picked by its name is passed whole.
#[test]
fn case_krm_09_logs_follow_args_and_stop() {
    let lab = Lab::new("logs-args").with_argv();
    let stream = block_on(lab.adapter().logs().pod(
        &default_target("colima"),
        "shop",
        "web-1",
        Some("side car"),
        Some(500),
        false,
    ))
    .unwrap();
    block_on(stream.recv()).unwrap().unwrap();
    assert_eq!(
        lab.argv()[0],
        "[--context][colima][logs][-f][--timestamps][-n][shop][--tail=500][web-1][-c][side car]"
    );
    wait_for("the following kubectl", || !sleepers(&lab.tag).is_empty());
    let ours = sleepers(&lab.tag);
    drop(stream);
    wait_for("kubectl to end after the follow stopped", || {
        ours.iter().all(|pid| !process_alive(*pid))
    });
}

/// kube-remote-S13: a pod's port forward is `kubectl port-forward -n NS pod/NAME LOCAL:REMOTE` on this computer (never through
/// `colima ssh`), and Stop ends that kubectl.
#[test]
fn case_krm_13_pod_port_forward_args_and_stop() {
    let lab = Lab::new("forward-args").with_argv();
    let kube = lab.adapter();
    let t = default_target("colima");
    let f = block_on(kube.port_forward(&t, "shop", "pod/web-1", 8080, Some(18093))).unwrap();
    assert_eq!(
        lab.argv()[0],
        "[--context][colima][port-forward][-n][shop][pod/web-1][18093:8080]"
    );
    let ours = sleepers(&lab.tag);
    assert!(!ours.is_empty());
    block_on(kube.stop_port_forward(&f.id)).unwrap();
    wait_for("the forward's kubectl to end", || {
        ours.iter().all(|pid| !process_alive(*pid))
    });
}
