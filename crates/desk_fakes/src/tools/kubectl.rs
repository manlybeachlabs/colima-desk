// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `fake-kubectl`: a `kubectl` over a fake world, for the live backend where no real cluster exists. The Rust port of the Swift
//! `Sources/FakeKubectlMain`: the same command lines, outputs, exit codes and error words.
//!
//! Commands: `get pods|services|namespaces` (`-o json|name`, `--no-headers`, `-A`, `-n`), `logs` (`-f`, `--tail`, `--timestamps`, `-c`,
//! `-p`), `delete pod|service`, `port-forward`, `top pod`, `exec`, `config current-context|get-contexts`, `version`.
//!
//! Environment: `KUBECONFIG` (or `--kubeconfig`; the fake refuses to run without one, and never reads the real `~/.kube`),
//! `FAKE_KUBE_SCENARIO` (a world name, default `empty`; the pods and services are those of the world's Kubernetes machine, or, when the
//! context names one of its Kubernetes connections, that connection's), `FAKE_KUBECTL_METRICS=1` (`top` answers),
//! `FAKE_KUBECTL_FORWARD_DELAY_MS` (default 300). What was deleted is kept in `fake-kube-state.json` next to the kubeconfig.
//! `FAKE_KUBECTL_SIGNIN=<context>`: that context's sign-in expired: every command on it answers "You must be logged in to the server
//! (Unauthorized)" until a `version` (the exec plugin's sign-in) runs; that takes `FAKE_KUBECTL_SIGNIN_MS` (default 1000) and leaves
//! `fake-kube-signed-in-<context>` next to the kubeconfig, after which the context answers as usual (that context needs no line in the
//! kubeconfig).

use crate::kube_synth::{self, json as kj};
use crate::{World, WorldFile};
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use desk_model::{KubeService, Pod, TargetKind, WorkloadKind};
use serde_json::{json, Map, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

fn kout(text: &str) {
    let mut out = std::io::stdout().lock();
    if out
        .write_all(text.as_bytes())
        .and_then(|_| out.flush())
        .is_err()
    {
        // The reader went away (a followed log or a forward that was stopped).
        std::process::exit(0);
    }
}

fn kerr(text: &str) {
    let _ = std::io::stderr().write_all(format!("{text}\n").as_bytes());
}

fn kfail(text: &str) -> ! {
    kerr(text);
    std::process::exit(1)
}

#[derive(Default)]
struct Opts {
    namespace: Option<String>,
    all: bool,
    output: String,
    context: Option<String>,
    container: Option<String>,
    tail: Option<i64>,
    follow: bool,
    timestamps: bool,
    kubeconfig: Option<String>,
    no_headers: bool,
    previous: bool,
    address: String,
    positional: Vec<String>,
    /// The words after `--` (the command of `exec`).
    command: Vec<String>,
    /// `-it`: a terminal (the fake's echo shell); without it `exec` runs the command and prints its output.
    tty: bool,
    field_selector: Option<String>,
    replicas: Option<u32>,
}

fn parse(args: &[String]) -> Opts {
    let mut o = Opts {
        address: "127.0.0.1".into(),
        ..Opts::default()
    };
    let mut i = 0;
    // The value of a flag: after `=` for a long flag, else the next word.
    fn value(args: &[String], i: &mut usize, name: &str) -> String {
        let a = &args[*i];
        if a.starts_with("--") {
            if let Some((_, v)) = a.split_once('=') {
                return v.to_string();
            }
        }
        *i += 1;
        match args.get(*i) {
            Some(v) => v.clone(),
            None => kfail(&format!("error: flag needs an argument: {name}")),
        }
    }
    while i < args.len() {
        let a = args[i].clone();
        if a == "-A" || a == "--all-namespaces" {
            o.all = true;
        } else if a == "-n" || a == "--namespace" || a.starts_with("--namespace=") {
            o.namespace = Some(value(args, &mut i, "namespace"));
        } else if a == "-o" || a == "--output" || a.starts_with("--output=") {
            o.output = value(args, &mut i, "output");
        } else if a.starts_with("-o") && a.len() > 2 && !a.starts_with("--") {
            o.output = a[2..].to_string();
        } else if a == "--context" || a.starts_with("--context=") {
            o.context = Some(value(args, &mut i, "context"));
        } else if a == "-c" || a == "--container" || a.starts_with("--container=") {
            o.container = Some(value(args, &mut i, "container"));
        } else if a == "--tail" || a.starts_with("--tail=") {
            o.tail = value(args, &mut i, "tail").parse().ok();
        } else if a == "-f" || a == "--follow" {
            o.follow = true;
        } else if a == "--timestamps" {
            o.timestamps = true;
        } else if a == "--kubeconfig" || a.starts_with("--kubeconfig=") {
            o.kubeconfig = Some(value(args, &mut i, "kubeconfig"));
        } else if a == "--no-headers" {
            o.no_headers = true;
        } else if a == "-p" || a == "--previous" {
            o.previous = true;
        } else if a.starts_with("--request-timeout=") || a.starts_with("--chunk-size=") {
            // accepted, no effect
        } else if a == "--field-selector" || a.starts_with("--field-selector=") {
            o.field_selector = Some(value(args, &mut i, "field-selector"));
        } else if a == "--replicas" || a.starts_with("--replicas=") {
            o.replicas = value(args, &mut i, "replicas").parse().ok();
        } else if a == "--address" || a.starts_with("--address=") {
            o.address = value(args, &mut i, "address");
        } else if a == "--" {
            o.command = args[i + 1..].to_vec();
            return o;
        } else if matches!(
            a.as_str(),
            "-i" | "--stdin" | "-t" | "--tty" | "-it" | "-ti"
        ) {
            o.tty = true;
        } else if a.starts_with('-') && a.len() > 1 {
            kfail(&format!("error: unknown flag: {a}"));
        } else {
            o.positional.push(a);
        }
        i += 1;
    }
    o
}

// ---- kubeconfig -------------------------------------------------------------------------------------------------------------------

struct Kubeconfig {
    current: Option<String>,
    contexts: Vec<String>,
}

fn kubeconfig_path(o: &Opts) -> Option<String> {
    o.kubeconfig.clone().or_else(|| {
        std::env::var("KUBECONFIG")
            .ok()
            .and_then(|v| v.split(':').next().map(str::to_string))
            .filter(|p| !p.is_empty())
    })
}

/// Refuses a kubeconfig in a person's real `~/.kube` (this home's, and the usual home folders of Linux and macOS).
fn require_private(path: &str) {
    let canonical = std::fs::canonicalize(path)
        .or_else(|_| {
            // A file that does not exist yet: its folder, resolved
            let p = Path::new(path);
            let parent = p.parent().unwrap_or(Path::new("."));
            std::fs::canonicalize(parent).map(|d| d.join(p.file_name().unwrap_or_default()))
        })
        .unwrap_or_else(|_| PathBuf::from(path));
    let text = canonical.to_string_lossy().to_string();
    let mut real: Vec<String> = Vec::new();
    if let Some(home) = std::env::home_dir() {
        real.push(format!("{}/.kube", home.to_string_lossy()));
    }
    let components: Vec<&str> = text.split('/').collect();
    let under_home_kube = matches!(
        components.as_slice(),
        ["", "Users" | "home", _, ".kube", ..] | ["", "root", ".kube", ..]
    );
    // The private folders of the tests live under the temp folder, even when HOME points there: only the exact home path counts.
    if under_home_kube
        || real
            .iter()
            .any(|r| text == *r || text.starts_with(&format!("{r}/")))
    {
        kfail("fake-kubectl refuses to use the real ~/.kube");
    }
}

fn read_kubeconfig(o: &Opts) -> Option<Kubeconfig> {
    let path = kubeconfig_path(o)?;
    require_private(&path);
    let text = std::fs::read_to_string(&path).ok()?;
    let mut current = None;
    let mut contexts: Vec<String> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("current-context:") {
            current = Some(rest.trim().to_string());
        }
        if let Some(rest) = line.strip_prefix("  name: ") {
            let name = rest.trim().to_string();
            if !contexts.contains(&name) {
                contexts.push(name);
            }
        }
    }
    contexts.sort();
    Some(Kubeconfig { current, contexts })
}

// ---- the cluster, from the world --------------------------------------------------------------------------------------------------

/// Pods and services of the cluster a context names.
struct Cluster {
    pods: Vec<Pod>,
    services: Vec<KubeService>,
    namespaces: Vec<String>,
    /// The fake clock of the world: ages are relative to it.
    world_now: DateTime<Utc>,
}

fn cluster_of(file: &WorldFile, scenario: &str, context: Option<&str>) -> Cluster {
    let empty = ["empty", "no-colima", "all-stopped", "error"].contains(&scenario);
    let mut pods = Vec::new();
    let mut services = Vec::new();
    let mut namespaces: Vec<String> = Vec::new();
    if !empty {
        let remote = file.remote.iter().find(|r| {
            matches!(&r.connection.kind, TargetKind::Kube { context: c, .. } if Some(c.as_str()) == context)
                && !r.content.pods.is_empty()
        });
        if let Some(r) = remote {
            pods = r.content.pods.clone();
            services = r.content.services.clone();
            namespaces = r.namespaces.clone();
        } else if let Some(m) = file.machines.iter().find(|m| !m.content.pods.is_empty()) {
            pods = m.content.pods.clone();
            services = m.content.services.clone();
        }
        if namespaces.is_empty() && !pods.is_empty() {
            namespaces = ["default", "kube-system"].map(String::from).to_vec();
            for ns in pods
                .iter()
                .map(|p| &p.namespace)
                .chain(services.iter().map(|s| &s.namespace))
            {
                if !namespaces.contains(ns) {
                    namespaces.push(ns.clone());
                }
            }
            namespaces.sort();
        }
    }
    Cluster {
        pods,
        services,
        namespaces,
        world_now: file.now,
    }
}

// ---- the state of what was deleted ------------------------------------------------------------------------------------------------

struct State {
    path: Option<PathBuf>,
    map: Map<String, Value>,
}

impl State {
    fn load(o: &Opts) -> Self {
        let path = kubeconfig_path(o).map(|k| {
            Path::new(&k)
                .parent()
                .unwrap_or(Path::new("."))
                .join("fake-kube-state.json")
        });
        let map = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<Map<String, Value>>(&t).ok())
            .unwrap_or_default();
        State { path, map }
    }

    fn get(&self, key: &str) -> Option<i64> {
        self.map.get(key).and_then(Value::as_i64)
    }

    fn set(&mut self, key: String, value: i64) {
        self.map.insert(key, json!(value));
    }

    fn save(&self) {
        if let Some(p) = &self.path {
            let _ = std::fs::write(p, Value::Object(self.map.clone()).to_string());
        }
    }
}

/// A stable pseudo-random name part (the same FNV walk the Swift fake uses).
fn hex(seed: &str, n: usize) -> String {
    let alphabet: Vec<char> = "bcdfghjklmnpqrstvwxz2456789".chars().collect();
    let mut h: u64 = 1469598103934665603;
    for b in seed.bytes() {
        h = (h ^ b as u64).wrapping_mul(1099511628211);
    }
    let mut out = String::new();
    let mut x = h;
    for _ in 0..n {
        out.push(alphabet[(x % alphabet.len() as u64) as usize]);
        x = (x / 7).wrapping_add(h.wrapping_mul(31));
    }
    out
}

// ---- pods as the cluster shows them ------------------------------------------------------------------------------------------------

/// A pod of the world with what the cluster adds: its generation (how often it was deleted and replaced) and its kind.
struct PodView<'a> {
    pod: &'a Pod,
    name: String,
    key: String,
    generation: i64,
    /// `ReplicaSet` (a replaced pod gets a new name), `StatefulSet` (keeps its name) or `Job` (finished).
    owner: &'static str,
    owner_name: String,
    index: usize,
}

impl PodView<'_> {
    fn app(&self) -> String {
        self.pod
            .labels
            .get("app")
            .cloned()
            .or_else(|| self.pod.containers.first().cloned())
            .unwrap_or_else(|| self.pod.name.clone())
    }
    fn completed(&self) -> bool {
        self.pod.phase == "Succeeded"
    }
    /// A container waits with a reason: the phase says it (`CrashLoopBackOff`).
    fn waiting_reason(&self) -> Option<&str> {
        let phase = self.pod.phase.as_str();
        (!matches!(
            phase,
            "Running" | "Succeeded" | "Pending" | "Failed" | "Unknown"
        ))
        .then_some(phase)
    }
    fn ready(&self) -> bool {
        self.pod.ready >= self.pod.total.max(1)
            && !self.completed()
            && self.waiting_reason().is_none()
    }
    fn status_word(&self) -> String {
        match self.pod.phase.as_str() {
            "Succeeded" => "Completed".into(),
            other => other.into(),
        }
    }
}

fn owner_of(name: &str, phase: &str) -> (&'static str, String) {
    let parts: Vec<&str> = name.split('-').collect();
    let last = parts.last().copied().unwrap_or("");
    if phase == "Succeeded" {
        return ("Job", parts[..parts.len().saturating_sub(1)].join("-"));
    }
    if !last.is_empty() && last.chars().all(|c| c.is_ascii_digit()) {
        return ("StatefulSet", parts[..parts.len() - 1].join("-"));
    }
    if parts.len() >= 2 {
        return ("ReplicaSet", parts[..parts.len() - 1].join("-"));
    }
    ("ReplicaSet", name.to_string())
}

fn views<'a>(cluster: &'a Cluster, state: &State) -> Vec<PodView<'a>> {
    cluster
        .pods
        .iter()
        .enumerate()
        .map(|(index, pod)| {
            let key = format!("{}/{}", pod.namespace, pod.name);
            let generation = state.get(&key).unwrap_or(0);
            let (owner, owner_name) = owner_of(&pod.name, &pod.phase);
            let name = if generation == 0 || owner != "ReplicaSet" {
                pod.name.clone()
            } else {
                format!("{owner_name}-{}", hex(&format!("{key}-{generation}"), 5))
            };
            PodView {
                pod,
                name,
                key,
                generation,
                owner,
                owner_name,
                index,
            }
        })
        .collect()
}

/// The image and ports of the apps the worlds know; others get `<app>:latest` and no port.
fn image_and_ports(app: &str) -> (String, Vec<u16>) {
    let (image, ports): (&str, &[u16]) = match app {
        "coredns" => ("rancher/mirrored-coredns-coredns:1.12.3", &[53]),
        "local-path-provisioner" => ("rancher/local-path-provisioner:v0.0.31", &[]),
        "metrics-server" => ("rancher/mirrored-metrics-server:v0.8.0", &[10250]),
        "traefik" => ("rancher/mirrored-library-traefik:3.3.6", &[80, 443]),
        "helm-install-traefik-crd" | "helm-install-traefik" => ("rancher/klipper-helm:v0.9.3", &[]),
        "web" => ("nginx:1.27", &[8080]),
        "api" => ("node:22-alpine", &[3000]),
        "redis" => ("redis:7", &[6379]),
        "worker" => ("python:3.12-slim", &[]),
        "hello" => ("nginx:1.27", &[80]),
        _ => ("", &[]),
    };
    if image.is_empty() {
        (format!("{app}:latest"), vec![])
    } else {
        (image.to_string(), ports.to_vec())
    }
}

fn iso(d: DateTime<Utc>) -> String {
    d.to_rfc3339_opts(SecondsFormat::Secs, true)
}

struct Ctx {
    now: DateTime<Utc>,
    cluster: Cluster,
    state: State,
}

impl Ctx {
    /// When the pod was created on the real clock: its age in the world, or the moment it replaced a deleted one.
    fn created(&self, v: &PodView) -> DateTime<Utc> {
        if v.generation > 0 {
            if let Some(at) = self.state.get(&format!("created:{}", v.key)) {
                return DateTime::from_timestamp(at, 0).unwrap_or(self.now);
            }
            return self.now;
        }
        self.now - (self.cluster.world_now - v.pod.created).max(Duration::zero())
    }

    fn pod_json(&self, v: &PodView) -> Value {
        let created = self.created(v);
        let app = v.app();
        let (image, ports) = image_and_ports(&app);
        let ip = v
            .pod
            .ip
            .clone()
            .unwrap_or_else(|| format!("10.42.0.{}", 10 + v.index as i64 + v.generation));
        let ready = v.ready();
        let names: Vec<String> = if v.pod.containers.is_empty() {
            vec![app.clone()]
        } else {
            v.pod.containers.clone()
        };
        let mut labels = Map::new();
        for (k, val) in &v.pod.labels {
            labels.insert(k.clone(), json!(val));
        }
        if v.owner == "ReplicaSet" {
            if let Some(hash) = v.owner_name.rsplit('-').next() {
                if hash.len() >= 8 {
                    labels.insert("pod-template-hash".into(), json!(hash));
                }
            }
        }
        let statuses: Vec<Value> = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let this_ready = if v.completed() || v.waiting_reason().is_some() { false } else { (i as u32) < v.pod.ready };
                let state = if v.completed() {
                    json!({"terminated": {"exitCode": 0, "reason": "Completed", "finishedAt": iso(created + Duration::seconds(40))}})
                } else if let Some(reason) = v.waiting_reason() {
                    json!({"waiting": {"reason": reason, "message": "back-off 5m0s restarting failed container"}})
                } else {
                    json!({"running": {"startedAt": iso(created + Duration::seconds(5))}})
                };
                json!({
                    "name": name, "ready": this_ready,
                    "restartCount": if i == 0 { v.pod.restarts } else { 0 },
                    "image": image, "started": this_ready, "state": state,
                })
            })
            .collect();
        let containers: Vec<Value> = names
            .iter()
            .map(|name| {
                json!({
                    "name": name, "image": image, "imagePullPolicy": "IfNotPresent",
                    "ports": ports.iter().map(|p| json!({"containerPort": p, "protocol": "TCP"})).collect::<Vec<_>>(),
                })
            })
            .collect();
        let cond = |ok: bool| if ok { "True" } else { "False" };
        let mut metadata = json!({
            "name": v.name, "namespace": v.pod.namespace,
            "uid": format!("{}-0000-4000-8000-000000000001", hex(&format!("{}uid", v.name), 8)),
            "creationTimestamp": iso(created),
            "resourceVersion": (1000 + v.generation).to_string(),
            "labels": labels,
            "ownerReferences": [{
                "apiVersion": if v.owner == "Job" { "batch/v1" } else { "apps/v1" },
                "kind": v.owner, "name": v.owner_name, "controller": true,
            }],
        });
        if v.pod.phase == "Terminating" {
            metadata["deletionTimestamp"] = json!(iso(self.now));
        }
        let mut shown = v.pod.clone();
        shown.name = v.name.clone();
        let detail = kube_synth::pod_detail(&shown);
        let containers: Vec<Value> = if v.pod.containers.is_empty() {
            containers
        } else {
            kj::containers(&detail)
        };
        json!({
            "apiVersion": "v1", "kind": "Pod", "metadata": metadata,
            "spec": {
                "containers": containers,
                "nodeName": v.pod.node.clone().unwrap_or_else(|| "colima".into()),
                "restartPolicy": "Always", "serviceAccountName": "default",
            },
            "status": {
                "phase": if v.completed() { "Succeeded" } else { "Running" },
                "podIP": ip, "hostIP": "192.168.5.2", "startTime": iso(created),
                "podIPs": [{"ip": ip}],
                "conditions": [
                    {"type": "Ready", "status": cond(ready)},
                    {"type": "ContainersReady", "status": cond(ready)},
                    {"type": "PodScheduled", "status": "True"},
                ],
                "containerStatuses": statuses,
            },
        })
    }

    fn service_json(&self, s: &KubeService) -> Value {
        let ip = s.cluster_ip.clone().unwrap_or_else(|| "None".into());
        let status = match &s.external_ip {
            Some(ip) => json!({"loadBalancer": {"ingress": [{"ip": ip}]}}),
            None => json!({"loadBalancer": {}}),
        };
        let ports: Vec<Value> = s
            .ports
            .iter()
            .map(|p| {
                let mut d = Map::new();
                d.insert("port".into(), json!(p.port));
                d.insert("protocol".into(), json!(p.proto));
                d.insert(
                    "targetPort".into(),
                    p.target_port
                        .parse::<u64>()
                        .map(|n| json!(n))
                        .unwrap_or_else(|_| json!(p.target_port)),
                );
                if let Some(name) = p.name.as_ref().filter(|n| !n.is_empty()) {
                    d.insert("name".into(), json!(name));
                }
                if let Some(node) = p.node_port {
                    d.insert("nodePort".into(), json!(node));
                }
                Value::Object(d)
            })
            .collect();
        let mut spec = json!({
            "type": s.kind, "clusterIP": ip, "clusterIPs": [ip], "sessionAffinity": "None", "ports": ports,
        });
        if !s.selector.is_empty() {
            spec["selector"] = json!(s.selector);
        }
        json!({
            "apiVersion": "v1", "kind": "Service",
            "metadata": {
                "name": s.name, "namespace": s.namespace,
                "uid": format!("{}-0000-4000-8000-000000000002", hex(&format!("{}svc", s.name), 8)),
                "creationTimestamp": iso(self.now - (self.cluster.world_now - s.created).max(Duration::zero())),
                "resourceVersion": "200",
            },
            "spec": spec, "status": status,
        })
    }

    fn namespace_json(&self, n: &str) -> Value {
        json!({
            "apiVersion": "v1", "kind": "Namespace",
            "metadata": {
                "name": n, "uid": format!("{}-0000-4000-8000-000000000003", hex(&format!("{n}ns"), 8)),
                "creationTimestamp": iso(self.now - Duration::hours(96)),
                "labels": {"kubernetes.io/metadata.name": n}, "resourceVersion": "10",
            },
            "spec": {"finalizers": ["kubernetes"]}, "status": {"phase": "Active"},
        })
    }

    /// The pods as the cluster shows them now (a replaced pod under its new name).
    fn pods(&self) -> Vec<Pod> {
        views(&self.cluster, &self.state)
            .into_iter()
            .map(|v| {
                let mut p = v.pod.clone();
                p.name = v.name.clone();
                p
            })
            .collect()
    }

    fn synth(&self) -> kube_synth::Synth {
        let services: Vec<KubeService> = self.services().into_iter().cloned().collect();
        kube_synth::synth(&self.pods(), &services, self.cluster.world_now)
    }

    /// Services not deleted (a deleted one is kept in the state file as `svc:<ns>/<name>`).
    fn services(&self) -> Vec<&KubeService> {
        self.cluster
            .services
            .iter()
            .filter(|s| {
                self.state
                    .get(&format!("svc:{}/{}", s.namespace, s.name))
                    .is_none()
            })
            .collect()
    }
}

fn age(seconds: i64) -> String {
    let s = seconds.max(0);
    if s < 120 {
        format!("{s}s")
    } else if s < 7200 {
        format!("{}m", s / 60)
    } else if s < 172800 {
        format!("{}h", s / 3600)
    } else {
        format!("{}d", s / 86400)
    }
}

fn table(rows: &[Vec<String>]) {
    let columns = rows.first().map_or(0, Vec::len);
    let mut widths = vec![0usize; columns];
    for r in rows {
        for (i, c) in r.iter().enumerate() {
            widths[i] = widths[i].max(c.chars().count());
        }
    }
    for r in rows {
        let mut line = String::new();
        for (i, c) in r.iter().enumerate() {
            if i == r.len() - 1 {
                line.push_str(c);
            } else {
                line.push_str(c);
                line.push_str(&" ".repeat(widths[i] + 3 - c.chars().count()));
            }
        }
        kout(&format!("{line}\n"));
    }
}

fn resource_kind(s: &str) -> Option<&'static str> {
    match s {
        "pod" | "pods" | "po" => Some("pods"),
        "service" | "services" | "svc" => Some("services"),
        "namespace" | "namespaces" | "ns" => Some("namespaces"),
        "deployment" | "deployments" | "deploy" => Some("deployments"),
        "statefulset" | "statefulsets" | "sts" => Some("statefulsets"),
        "daemonset" | "daemonsets" | "ds" => Some("daemonsets"),
        "job" | "jobs" => Some("jobs"),
        "cronjob" | "cronjobs" | "cj" => Some("cronjobs"),
        "node" | "nodes" | "no" => Some("nodes"),
        "event" | "events" | "ev" => Some("events"),
        "configmap" | "configmaps" | "cm" => Some("configmaps"),
        "secret" | "secrets" => Some("secrets"),
        "ingress" | "ingresses" | "ing" => Some("ingresses"),
        _ => None,
    }
}

fn connect_or_fail(o: &Opts, ctx: &Ctx, scenario: &str) {
    if scenario == "error" {
        kfail(
            "Unable to connect to the server: dial tcp 127.0.0.1:6443: connect: connection refused",
        );
    }
    let Some(cfg) = read_kubeconfig(o) else {
        kfail("The connection to the server localhost:8080 was refused - did you specify the right host or port?");
    };
    if let Some(c) = &o.context {
        // The context of FAKE_KUBECTL_SIGNIN is a cluster signed into elsewhere: it exists without a line in the fake kubeconfig.
        let signin = std::env::var("FAKE_KUBECTL_SIGNIN").ok();
        if !cfg.contexts.contains(c) && signin.as_deref() != Some(c.as_str()) {
            kfail(&format!("error: context \"{c}\" does not exist"));
        }
    }
    if o.context.is_none() && cfg.current.is_none() {
        kfail("error: current-context is not set");
    }
    if ctx.cluster.pods.is_empty() {
        kfail("The connection to the server 127.0.0.1:6443 was refused - did you specify the right host or port?");
    }
}

/// The context the command runs on: `--context`, else the kubeconfig's current one.
/// `FAKE_KUBECTL_SIGNIN=<context>`: an expired sign-in on that context, which `version` renews (see the module's words).
fn signed_out_until_version(o: &Opts, context: Option<&str>) {
    let Ok(expired) = std::env::var("FAKE_KUBECTL_SIGNIN") else {
        return;
    };
    if expired.is_empty() || context != Some(expired.as_str()) {
        return;
    }
    let Some(flag) = kubeconfig_path(o).map(|k| {
        Path::new(&k)
            .parent()
            .unwrap_or(Path::new("."))
            .join(format!("fake-kube-signed-in-{expired}"))
    }) else {
        return;
    };
    if flag.exists() {
        return;
    }
    if o.positional.first().map(String::as_str) == Some("version") {
        let ms = std::env::var("FAKE_KUBECTL_SIGNIN_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1000);
        std::thread::sleep(std::time::Duration::from_millis(ms));
        let _ = std::fs::write(&flag, "");
        return;
    }
    kfail("error: You must be logged in to the server (Unauthorized)");
}

fn context_of(o: &Opts) -> Option<String> {
    o.context
        .clone()
        .or_else(|| read_kubeconfig(o).and_then(|c| c.current))
}

pub fn main() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let o = parse(&args);
    let scenario = std::env::var("FAKE_KUBE_SCENARIO")
        .or_else(|_| std::env::var("FAKE_DOCKER_SCENARIO"))
        .unwrap_or_else(|_| "empty".into());
    let file = match World::file(&scenario) {
        Ok(f) => f,
        Err(e) => kfail(&format!("fake-kubectl: {e}")),
    };
    let context = context_of(&o);
    signed_out_until_version(&o, context.as_deref());
    let ctx = Ctx {
        now: Utc::now(),
        cluster: cluster_of(&file, &scenario, context.as_deref()),
        state: State::load(&o),
    };
    run(&o, ctx, &scenario)
}

fn run(o: &Opts, mut ctx: Ctx, scenario: &str) -> i32 {
    let words = &o.positional;
    let Some(verb) = words.first() else {
        kout("kubectl controls the Kubernetes cluster manager (fake).\n");
        return 0;
    };
    let list_ns: Option<String> = if o.all {
        None
    } else {
        Some(o.namespace.clone().unwrap_or_else(|| "default".into()))
    };
    match verb.as_str() {
        "version" if o.output == "json" => {
            connect_or_fail(o, &ctx, scenario);
            let file = World::file(scenario).ok();
            let version = file
                .and_then(|f| {
                    f.remote.into_iter().find_map(|r| match &r.connection.kind {
                        TargetKind::Kube { context, .. }
                            if Some(context.as_str()) == o.context.as_deref() =>
                        {
                            r.kube_version
                        }
                        _ => None,
                    })
                })
                .unwrap_or_else(|| "v1.33.4+k3s1".into());
            kout(&format!(
                "{}\n",
                json!({"clientVersion": {"gitVersion": "v1.33.4"}, "serverVersion": {"gitVersion": version}})
            ));
        }
        "version" => kout("Client Version: v1.33.4\nKustomize Version: v5.6.0\n"),
        "scale" | "rollout" => return change(o, &ctx, scenario),
        "config" => {
            if words.len() < 2 {
                kfail("error: no subcommand");
            }
            match words[1].as_str() {
                "current-context" => {
                    let Some(cfg) = read_kubeconfig(o) else {
                        kfail("error: current-context is not set");
                    };
                    if let Some(c) = &o.context {
                        kout(&format!("{c}\n"));
                    } else if let Some(c) = cfg.current {
                        kout(&format!("{c}\n"));
                    } else {
                        kfail("error: current-context is not set");
                    }
                }
                "get-contexts" => {
                    let Some(cfg) = read_kubeconfig(o) else {
                        kfail("error: no kubeconfig");
                    };
                    let mut rows = vec![vec!["CURRENT".to_string(), "NAME".to_string()]];
                    for c in &cfg.contexts {
                        let mark = if Some(c) == cfg.current.as_ref() {
                            "*"
                        } else {
                            ""
                        };
                        rows.push(vec![mark.into(), c.clone()]);
                    }
                    table(&rows);
                }
                other => kfail(&format!("error: unknown config subcommand {other}")),
            }
        }
        "get" => return get(o, &ctx, scenario, list_ns),
        "logs" => return logs(o, &ctx, scenario),
        "delete" => return delete(o, &mut ctx, scenario),
        "port-forward" => return port_forward(o, &ctx, scenario),
        "top" => return top(o, &ctx, scenario),
        "exec" => return exec(o, &ctx, scenario),
        other => kfail(&format!(
            "error: unknown command \"{other}\" for \"kubectl\""
        )),
    }
    0
}

fn get(o: &Opts, ctx: &Ctx, scenario: &str, ns: Option<String>) -> i32 {
    connect_or_fail(o, ctx, scenario);
    let words = &o.positional;
    let kind = match words.get(1).and_then(|w| resource_kind(w)) {
        Some(k) => k,
        None => kfail(&format!(
            "error: the server doesn't have a resource type \"{}\"",
            words.get(1).map_or("", String::as_str)
        )),
    };
    let name = words.get(2).cloned();
    if !matches!(kind, "pods" | "services" | "namespaces") {
        return get_more(o, ctx, kind, ns, name);
    }
    if kind == "pods" && o.output == "yaml" {
        let target = name.clone().unwrap_or_default();
        let n = ns.clone().unwrap_or_else(|| "default".into());
        let Some(pod) = ctx
            .pods()
            .into_iter()
            .find(|p| p.name == target && p.namespace == n)
        else {
            kfail(&format!(
                "Error from server (NotFound): pods \"{target}\" not found"
            ));
        };
        kout(&kube_synth::pod_yaml(&kube_synth::pod_detail(&pod)));
        return 0;
    }
    let mut items: Vec<Value> = Vec::new();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let with_ns = ns.is_none();
    let header = |cols: &[&str]| -> Vec<String> {
        let mut h = Vec::new();
        if with_ns {
            h.push("NAMESPACE".to_string());
        }
        h.extend(cols.iter().map(|c| c.to_string()));
        h
    };
    match kind {
        "pods" => {
            for v in views(&ctx.cluster, &ctx.state) {
                if ns.as_ref().is_some_and(|n| *n != v.pod.namespace)
                    || name.as_ref().is_some_and(|n| *n != v.name)
                {
                    continue;
                }
                items.push(ctx.pod_json(&v));
                let waiting = v.waiting_reason().is_some();
                let total = v.pod.total.max(1);
                let ready = if v.completed() || waiting {
                    0
                } else {
                    v.pod.ready
                };
                let mut row = if with_ns {
                    vec![v.pod.namespace.clone()]
                } else {
                    vec![]
                };
                row.extend([
                    v.name.clone(),
                    format!("{ready}/{total}"),
                    v.status_word(),
                    v.pod.restarts.to_string(),
                    age((ctx.now - ctx.created(&v)).num_seconds()),
                ]);
                rows.push(row);
            }
            if !o.no_headers && o.output.is_empty() {
                rows.insert(0, header(&["NAME", "READY", "STATUS", "RESTARTS", "AGE"]));
            }
        }
        "services" => {
            for s in ctx.services() {
                if ns.as_ref().is_some_and(|n| *n != s.namespace)
                    || name.as_ref().is_some_and(|n| *n != s.name)
                {
                    continue;
                }
                items.push(ctx.service_json(s));
                let ports = s
                    .ports
                    .iter()
                    .map(|p| {
                        format!(
                            "{}{}/{}",
                            p.port,
                            p.node_port.map(|n| format!(":{n}")).unwrap_or_default(),
                            p.proto
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                let mut row = if with_ns {
                    vec![s.namespace.clone()]
                } else {
                    vec![]
                };
                row.extend([
                    s.name.clone(),
                    s.kind.clone(),
                    s.cluster_ip.clone().unwrap_or_else(|| "None".into()),
                    s.external_ip.clone().unwrap_or_else(|| "<none>".into()),
                    ports,
                    age((ctx.now
                        - (ctx.now - (ctx.cluster.world_now - s.created).max(Duration::zero())))
                    .num_seconds()),
                ]);
                rows.push(row);
            }
            if !o.no_headers && o.output.is_empty() {
                rows.insert(
                    0,
                    header(&[
                        "NAME",
                        "TYPE",
                        "CLUSTER-IP",
                        "EXTERNAL-IP",
                        "PORT(S)",
                        "AGE",
                    ]),
                );
            }
        }
        _ => {
            for n in &ctx.cluster.namespaces {
                if name.as_ref().is_some_and(|x| x != n) {
                    continue;
                }
                items.push(ctx.namespace_json(n));
                rows.push(vec![n.clone(), "Active".into(), "4d".into()]);
            }
            if !o.no_headers && o.output.is_empty() {
                rows.insert(0, vec!["NAME".into(), "STATUS".into(), "AGE".into()]);
            }
        }
    }
    if let Some(name) = &name {
        if items.is_empty() {
            kfail(&format!(
                "Error from server (NotFound): {kind} \"{name}\" not found"
            ));
        }
    }
    match o.output.as_str() {
        "json" => {
            let obj = if name.is_some() {
                items[0].clone()
            } else {
                json!({"apiVersion": "v1", "kind": "List", "items": items, "metadata": {"resourceVersion": ""}})
            };
            kout(&format!(
                "{}\n",
                serde_json::to_string_pretty(&obj).unwrap_or_default()
            ));
        }
        "name" => {
            let prefix = match kind {
                "pods" => "pod",
                "services" => "service",
                _ => "namespace",
            };
            for i in &items {
                kout(&format!(
                    "{prefix}/{}\n",
                    i["metadata"]["name"].as_str().unwrap_or("")
                ));
            }
        }
        "" => {
            if items.is_empty() {
                kerr(&format!(
                    "No resources found{}",
                    ns.map(|n| format!(" in {n} namespace."))
                        .unwrap_or_else(|| ".".into())
                ));
            } else {
                table(&rows);
            }
        }
        other => kfail(&format!(
            "error: unable to match a printer suitable for the output format \"{other}\""
        )),
    }
    0
}

fn pod_target(o: &Opts) -> (String, String) {
    let ns = o.namespace.clone().unwrap_or_else(|| "default".into());
    let mut target = o.positional.get(1).cloned().unwrap_or_default();
    if let Some(rest) = target.strip_prefix("pod/") {
        target = rest.to_string();
    }
    (ns, target)
}

fn logs(o: &Opts, ctx: &Ctx, scenario: &str) -> i32 {
    connect_or_fail(o, ctx, scenario);
    if o.positional.len() < 2 {
        kfail("error: expected 'logs [-f] [-p] (POD | TYPE/NAME) [-c CONTAINER]'");
    }
    let (ns, target) = pod_target(o);
    let all = views(&ctx.cluster, &ctx.state);
    let Some(pod) = all
        .iter()
        .find(|v| v.name == target && v.pod.namespace == ns)
    else {
        kfail(&format!(
            "Error from server (NotFound): pods \"{target}\" not found"
        ));
    };
    let app = pod.app();
    if let Some(c) = &o.container {
        if !pod.pod.containers.contains(c) && *c != app {
            kfail(&format!(
                "Error from server (BadRequest): container {c} is not valid for pod {}",
                pod.name
            ));
        }
    }
    if o.follow && o.previous {
        kfail("error: only one of follow (-f) or previous (-p) is allowed");
    }
    if o.previous && pod.pod.phase != "CrashLoopBackOff" {
        kfail(&format!(
            "Error from server (BadRequest): previous terminated container \"{app}\" in pod \"{}\" not found",
            pod.name
        ));
    }
    let mut lines: Vec<String> = (0..20i64)
        .map(|i| {
            let t = iso(ctx.now + Duration::seconds((i - 20) * 30));
            let text = if app == "web" {
                format!("10.42.0.1 - - [05/Dec/2026:10:00:{i:02} +0000] \"GET / HTTP/1.1\" 200 615")
            } else {
                format!("level=info msg=\"handled request\" id={i} pod={}", pod.name)
            };
            if o.timestamps {
                format!("{t} {text}")
            } else {
                text
            }
        })
        .collect();
    if let Some(t) = o.tail {
        let keep = t.max(0) as usize;
        let skip = lines.len().saturating_sub(keep);
        lines = lines.split_off(skip);
    }
    for l in &lines {
        kout(&format!("{l}\n"));
    }
    if o.follow {
        let mut n = 20;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let stamp = if o.timestamps {
                format!("{} ", iso(Utc::now()))
            } else {
                String::new()
            };
            kout(&format!(
                "{stamp}level=info msg=\"handled request\" id={n} pod={}\n",
                pod.name
            ));
            n += 1;
        }
    }
    0
}

fn delete(o: &Opts, ctx: &mut Ctx, scenario: &str) -> i32 {
    connect_or_fail(o, ctx, scenario);
    let words = &o.positional;
    let kind = words.get(1).and_then(|w| resource_kind(w));
    let kind = match kind {
        Some(k) if words.len() >= 3 && k != "namespaces" => k,
        _ => kfail("error: only `delete pod|service NAME...` is supported by the fake"),
    };
    let ns = o.namespace.clone().unwrap_or_else(|| "default".into());
    let mut failed = false;
    for name in &words[2..] {
        if kind == "services" {
            if ctx
                .services()
                .iter()
                .any(|s| s.name == *name && s.namespace == ns)
            {
                ctx.state.set(format!("svc:{ns}/{name}"), 1);
                ctx.state.save();
                kout(&format!("service \"{name}\" deleted\n"));
            } else {
                kerr(&format!(
                    "Error from server (NotFound): services \"{name}\" not found"
                ));
                failed = true;
            }
            continue;
        }
        let found = views(&ctx.cluster, &ctx.state)
            .into_iter()
            .find(|v| v.name == *name && v.pod.namespace == ns)
            .map(|v| (v.key.clone(), v.generation));
        if let Some((key, generation)) = found {
            ctx.state.set(key.clone(), generation + 1);
            ctx.state
                .set(format!("created:{key}"), Utc::now().timestamp());
            ctx.state.save();
            kout(&format!("pod \"{name}\" deleted\n"));
        } else {
            kerr(&format!(
                "Error from server (NotFound): pods \"{name}\" not found"
            ));
            failed = true;
        }
    }
    i32::from(failed)
}

fn port_forward(o: &Opts, ctx: &Ctx, scenario: &str) -> i32 {
    connect_or_fail(o, ctx, scenario);
    let words = &o.positional;
    if words.len() < 3 {
        kfail("error: TYPE/NAME and list of ports are required for port-forward");
    }
    let ns = o.namespace.clone().unwrap_or_else(|| "default".into());
    let (kind_word, target) = match words[1].split_once('/') {
        Some((k, t)) => (k.to_string(), t.to_string()),
        None => ("pod".to_string(), words[1].clone()),
    };
    match kind_word.as_str() {
        "svc" | "service" => {
            let services = ctx.services();
            let Some(service) = services
                .iter()
                .find(|s| s.name == target && s.namespace == ns)
            else {
                kfail(&format!(
                    "Error from server (NotFound): services \"{target}\" not found"
                ));
            };
            // The real kubectl on a service without a selector (like `kubernetes`).
            if service.selector.is_empty() {
                kfail(&format!(
                    "error: cannot attach to *v1.Service: invalid service '{target}': Service is defined without a selector"
                ));
            }
            for spec in &words[2..] {
                let remote = spec.rsplit(':').next().unwrap_or(spec);
                if let Ok(port) = remote.parse::<u16>() {
                    if !service.ports.iter().any(|p| p.port == port) {
                        kfail(&format!(
                            "error: Service {target} does not have a service port {port}"
                        ));
                    }
                }
            }
        }
        "pod" | "po" | "pods" => {
            if !views(&ctx.cluster, &ctx.state)
                .iter()
                .any(|v| v.name == target && v.pod.namespace == ns)
            {
                kfail(&format!(
                    "Error from server (NotFound): pods \"{target}\" not found"
                ));
            }
        }
        other => kfail(&format!("error: unsupported resource {other}")),
    }
    let delay: u64 = std::env::var("FAKE_KUBECTL_FORWARD_DELAY_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    let mut listeners = Vec::new();
    for spec in &words[2..] {
        let parts: Vec<&str> = spec.split(':').collect();
        let remote = parts.last().and_then(|p| p.parse::<u16>().ok());
        let local = parts.first().and_then(|p| p.parse::<u16>().ok());
        let (Some(remote), Some(local)) = (remote, local) else {
            kfail(&format!("error: invalid port {spec}"));
        };
        let host = if o.address == "localhost" {
            "127.0.0.1"
        } else {
            o.address.as_str()
        };
        let listener = match std::net::TcpListener::bind((host, local)) {
            Ok(l) => l,
            Err(_) => kfail(&format!(
                "error: unable to listen on port {local}: Listeners failed to create with the following errors: [unable to create listener: Error listen tcp4 {}:{local}: bind: address already in use]",
                o.address
            )),
        };
        // The real kubectl takes 0.1 to 0.5 s to reach the pod before it says "Forwarding from".
        if delay > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay));
        }
        kout(&format!(
            "Forwarding from {}:{local} -> {remote}\n",
            o.address
        ));
        if o.address == "127.0.0.1" {
            kout(&format!("Forwarding from [::1]:{local} -> {remote}\n"));
        }
        listeners.push((listener, local));
    }
    for (listener, local) in listeners {
        let target = target.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                kout(&format!("Handling connection for {local}\n"));
                let mut buf = [0u8; 4096];
                let _ = std::io::Read::read(&mut stream, &mut buf);
                let body = format!("fake-kubectl port-forward to {target}\n");
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            }
        });
    }
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}

/// `kubectl top pod NAME -n NS`: k3s ships metrics-server, but the fake answers like a cluster without it unless `FAKE_KUBECTL_METRICS=1`
/// (the calm "Stats need metrics-server" line is the state a person meets first on a new cluster).
fn top(o: &Opts, ctx: &Ctx, scenario: &str) -> i32 {
    connect_or_fail(o, ctx, scenario);
    let words = &o.positional;
    if words.len() >= 2 && resource_kind(&words[1]) == Some("nodes") {
        if std::env::var("FAKE_KUBECTL_METRICS").as_deref() != Ok("1") {
            kfail("error: Metrics API not available");
        }
        let mut rows = vec![];
        for n in ctx.synth().nodes.iter().filter(|n| n.ready) {
            rows.push(vec![
                n.name.clone(),
                "640m".into(),
                "8%".into(),
                "5120Mi".into(),
                "16%".into(),
            ]);
        }
        table(&rows);
        return 0;
    }
    if words.len() < 2 || resource_kind(&words[1]) != Some("pods") {
        kfail("error: only `top pod` and `top nodes` are supported by the fake");
    }
    if std::env::var("FAKE_KUBECTL_METRICS").as_deref() != Ok("1") {
        kfail("error: Metrics API not available");
    }
    let ns = o.namespace.clone().unwrap_or_else(|| "default".into());
    let all = views(&ctx.cluster, &ctx.state);
    let chosen: Vec<&PodView> = all
        .iter()
        .filter(|v| v.pod.namespace == ns && (words.len() < 3 || v.name == words[2]))
        .collect();
    if words.len() >= 3 && chosen.is_empty() {
        kfail(&format!(
            "Error from server (NotFound): pods \"{}\" not found",
            words[2]
        ));
    }
    let mut rows: Vec<Vec<String>> = if o.no_headers {
        vec![]
    } else {
        vec![vec![
            "NAME".into(),
            "CPU(cores)".into(),
            "MEMORY(bytes)".into(),
        ]]
    };
    for p in chosen {
        if p.pod.phase == "CrashLoopBackOff" {
            kfail("error: metrics not available yet");
        }
        let len = p.name.len();
        rows.push(vec![
            p.name.clone(),
            format!("{}m", 2 + len % 9),
            format!("{}Mi", 8 + len % 40),
        ]);
    }
    table(&rows);
    0
}

/// `kubectl exec -it POD -n NS [-c C] -- CMD`: a tiny shell that echoes what is typed (the tty echoes it) and ends on `exit`.
fn exec(o: &Opts, ctx: &Ctx, scenario: &str) -> i32 {
    connect_or_fail(o, ctx, scenario);
    if o.positional.len() < 2 {
        kfail(
            "error: expected 'exec (POD | TYPE/NAME) [-c CONTAINER] [flags] -- COMMAND [args...]'",
        );
    }
    let (ns, target) = pod_target(o);
    let all = views(&ctx.cluster, &ctx.state);
    let Some(pod) = all
        .iter()
        .find(|v| v.name == target && v.pod.namespace == ns)
    else {
        kfail(&format!(
            "Error from server (NotFound): pods \"{target}\" not found"
        ));
    };
    if pod.pod.phase == "CrashLoopBackOff" {
        kfail(&format!(
            "error: unable to upgrade connection: container not found (\"{}\")",
            pod.app()
        ));
    }
    if o.command.is_empty() {
        kfail("error: you must specify at least one command for the container");
    }
    if !o.tty {
        // `exec POD -- sh -c CMD`: the command's output, as the fake container answers it.
        let line = if o.command.len() >= 3 && o.command[0] == "sh" && o.command[1] == "-c" {
            o.command[2].clone()
        } else {
            o.command.join(" ")
        };
        let mut shown = pod.pod.clone();
        shown.name = pod.name.clone();
        let out = kube_synth::exec_output(&shown, &line);
        kout(&out.stdout);
        if !out.stderr.is_empty() {
            kerr(out.stderr.trim_end());
        }
        return out.code;
    }
    kout("/ # ");
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let text = line.trim();
        if text == "exit" {
            return 0;
        }
        if text == "hostname" {
            kout(&format!("{}\n", pod.name));
        } else if let Some(rest) = text.strip_prefix("echo ") {
            kout(&format!("{rest}\n"));
        } else if !text.is_empty() {
            kout(&format!(
                "sh: {}: not found\n",
                text.split(' ').next().unwrap_or("")
            ));
        }
        kout("/ # ");
    }
    0
}

/// `get` of the kinds of R07: deployments ... ingresses, from the pods (`kube_synth`), as JSON, a name list or a table.
fn get_more(o: &Opts, ctx: &Ctx, kind: &str, ns: Option<String>, name: Option<String>) -> i32 {
    let synth = ctx.synth();
    let in_ns = |n: &str| ns.as_deref().is_none_or(|w| w == n);
    let named = |n: &str| name.as_deref().is_none_or(|w| w == n);
    let field = o.field_selector.clone().unwrap_or_default();
    let mut items: Vec<Value> = vec![];
    let mut words: Vec<String> = vec![];
    match kind {
        "nodes" => {
            for n in synth.nodes.iter().filter(|n| named(&n.name)) {
                items.push(kj::node(n));
                words.push(n.name.clone());
            }
        }
        "events" => {
            for e in synth.events.iter().filter(|e| {
                in_ns(&e.namespace)
                    && (field.is_empty()
                        || (field.contains(&format!("involvedObject.name={}", e.object_name))
                            && field.contains(&format!("involvedObject.kind={}", e.object_kind))))
            }) {
                items.push(kj::event(e));
                words.push(format!("{} {} {}", e.level, e.reason, e.message));
            }
        }
        "configmaps" => {
            for c in synth
                .config_maps
                .iter()
                .filter(|c| in_ns(&c.namespace) && named(&c.name))
            {
                items.push(kj::config_map(c));
                words.push(c.name.clone());
            }
        }
        "secrets" => {
            for c in synth
                .secrets
                .iter()
                .filter(|c| in_ns(&c.namespace) && named(&c.name))
            {
                items.push(kj::secret(c));
                words.push(c.name.clone());
            }
        }
        "ingresses" => {
            for c in synth
                .ingresses
                .iter()
                .filter(|c| in_ns(&c.namespace) && named(&c.name))
            {
                items.push(kj::ingress(c));
                words.push(c.name.clone());
            }
        }
        workload => {
            let wk = WorkloadKind::from_kind(workload).unwrap_or(WorkloadKind::Deployment);
            for w in synth
                .workloads
                .iter()
                .filter(|w| w.kind == wk && in_ns(&w.namespace) && named(&w.name))
            {
                items.push(kj::workload(w));
                words.push(w.name.clone());
            }
        }
    }
    if let Some(n) = &name {
        if items.is_empty() {
            kfail(&format!(
                "Error from server (NotFound): {kind} \"{n}\" not found"
            ));
        }
    }
    let out = o.output.as_str();
    if let Some(path) = out.strip_prefix("jsonpath=") {
        // `{.data.KEY}` (a dot in the key escaped) of one object.
        let key = path
            .trim_start_matches("{.data.")
            .trim_end_matches('}')
            .replace("\\.", ".");
        let item = items.first().cloned().unwrap_or(Value::Null);
        kout(item["data"][key.as_str()].as_str().unwrap_or(""));
        return 0;
    }
    match out {
        "json" => {
            let obj = if name.is_some() {
                items[0].clone()
            } else {
                kj::list(items)
            };
            kout(&format!(
                "{}\n",
                serde_json::to_string_pretty(&obj).unwrap_or_default()
            ));
        }
        "yaml" => {
            let item = items.first().cloned().unwrap_or(Value::Null);
            kout(&format!(
                "apiVersion: {}\nkind: {}\nmetadata:\n  name: {}\n",
                item["apiVersion"].as_str().unwrap_or("v1"),
                item["kind"].as_str().unwrap_or(""),
                item["metadata"]["name"].as_str().unwrap_or("")
            ));
        }
        _ => {
            if words.is_empty() {
                kerr("No resources found.");
            }
            for w in words {
                kout(&format!("{w}\n"));
            }
        }
    }
    0
}

/// `scale <kind>/<name> --replicas=N` and `rollout restart <kind>/<name>`: answered as kubectl does (the fake keeps no change).
fn change(o: &Opts, ctx: &Ctx, scenario: &str) -> i32 {
    connect_or_fail(o, ctx, scenario);
    let words = &o.positional;
    let (verb, what) = match words.first().map(String::as_str) {
        Some("scale") => ("scaled", words.get(1)),
        _ if words.get(1).map(String::as_str) == Some("restart") => ("restarted", words.get(2)),
        _ => kfail("error: unknown rollout subcommand"),
    };
    let Some((resource, name)) = what.and_then(|w| w.split_once('/')) else {
        kfail("error: expected <kind>/<name>");
    };
    if verb == "scaled" && o.replicas.is_none() {
        kfail("error: --replicas=COUNT is required");
    }
    let Some(kind) = WorkloadKind::from_kind(resource) else {
        kfail(&format!(
            "error: the server doesn't have a resource type \"{resource}\""
        ));
    };
    let ns = o.namespace.clone().unwrap_or_else(|| "default".into());
    if !ctx
        .synth()
        .workloads
        .iter()
        .any(|w| w.kind == kind && w.namespace == ns && w.name == name)
    {
        kfail(&format!(
            "Error from server (NotFound): {resource}.apps \"{name}\" not found"
        ));
    }
    kout(&format!(
        "{}.apps/{name} {verb}\n",
        kind.kind().to_lowercase()
    ));
    0
}

/// Used by tests: the pods and services of a scenario as the fake lists them, with nothing deleted.
pub fn scenario_counts(scenario: &str, context: Option<&str>) -> Result<(usize, usize), String> {
    let file = World::file(scenario)?;
    let c = cluster_of(&file, scenario, context);
    Ok((c.pods.len(), c.services.len()))
}
