//! What a fake cluster has besides its pods and services (R07): the workloads that own the pods, the nodes they run on, events, config
//! maps, secrets, ingresses and the whole of a pod. All of it is made from the world's pods and services, the same way in the in-process
//! fake (`World`) and in `fake-kubectl`, so the two agree. The kubectl JSON of each kind is here too (`json`): `fake-kubectl` prints it
//! and the adapter's parser is tested on it.
//!
//! A big world (`k8s-big`) names how many pods it has instead of listing them ([`generate_pods`]): 1550 pods in 53 namespaces, like the
//! owner's cluster, for the scroll and speed tests.

use chrono::Duration;
use desk_model::*;
use std::collections::BTreeMap;

/// Everything the cluster has besides pods and services.
#[derive(Debug, Clone, Default)]
pub struct Synth {
    pub workloads: Vec<Workload>,
    pub nodes: Vec<KubeNode>,
    pub events: Vec<KubeEvent>,
    pub config_maps: Vec<KubeConfigMap>,
    pub secrets: Vec<KubeSecret>,
    pub ingresses: Vec<KubeIngress>,
}

/// The owner a pod's name gives: `web-7d4b9c8f6d-2xkqj` is the Deployment `web`, `redis-0` the StatefulSet `redis`, a finished pod a
/// Job, `svclb-*` and `*-exporter-*` a DaemonSet.
pub fn owner_of(pod: &Pod) -> (WorkloadKind, String) {
    let parts: Vec<&str> = pod.name.split('-').collect();
    let last = parts.last().copied().unwrap_or("");
    let stem = |n: usize| parts[..parts.len().saturating_sub(n)].join("-");
    if pod.phase == "Succeeded" || pod.phase == "Completed" {
        return (WorkloadKind::Job, stem(1));
    }
    if pod.name.starts_with("svclb-")
        || pod.name.contains("-exporter-")
        || pod.name.starts_with("kube-proxy-")
        || pod.name.starts_with("fluent-bit-")
    {
        return (WorkloadKind::DaemonSet, stem(1));
    }
    if !last.is_empty() && last.chars().all(|c| c.is_ascii_digit()) && parts.len() >= 2 {
        return (WorkloadKind::StatefulSet, stem(1));
    }
    if parts.len() >= 3 {
        return (WorkloadKind::Deployment, stem(2));
    }
    if parts.len() == 2 {
        return (WorkloadKind::Deployment, stem(1));
    }
    (WorkloadKind::Deployment, pod.name.clone())
}

/// The image of an app the worlds know; others get `<app>:latest`.
pub fn image_of(app: &str) -> (String, Vec<u16>) {
    let (image, ports): (&str, &[u16]) = match app {
        "coredns" => ("rancher/mirrored-coredns-coredns:1.12.3", &[53]),
        "local-path-provisioner" => ("rancher/local-path-provisioner:v0.0.31", &[]),
        "metrics-server" => ("rancher/mirrored-metrics-server:v0.8.0", &[10250]),
        "traefik" => ("rancher/mirrored-library-traefik:3.3.6", &[80, 443]),
        "web" | "hello" | "frontend" => ("nginx:1.27", &[8080]),
        "api" | "gateway" => ("node:22-alpine", &[3000]),
        "redis" | "cache" => ("redis:7", &[6379]),
        "postgres" | "db" => ("postgres:16", &[5432]),
        "worker" | "consumer" => ("python:3.12-slim", &[]),
        _ => ("", &[]),
    };
    if image.is_empty() {
        (format!("registry.example.test/{app}:1.4.2"), vec![8080])
    } else {
        (image.to_string(), ports.to_vec())
    }
}

fn app_of(pod: &Pod) -> String {
    pod.labels
        .get("app")
        .cloned()
        .unwrap_or_else(|| owner_of(pod).1)
}

fn not_running(pod: &Pod) -> bool {
    !matches!(pod.phase.as_str(), "Running" | "Succeeded" | "Completed")
}

/// Makes the rest of the cluster from its pods and services, at the world's `now`.
pub fn synth(pods: &[Pod], services: &[KubeService], now: Timestamp) -> Synth {
    let mut out = Synth::default();
    // ---- workloads: one per owner, in name order
    let mut groups: BTreeMap<(WorkloadKind, String, String), Vec<&Pod>> = BTreeMap::new();
    for p in pods {
        let (kind, name) = owner_of(p);
        groups
            .entry((kind, p.namespace.clone(), name))
            .or_default()
            .push(p);
    }
    let mut cron: BTreeMap<(String, String), (Timestamp, u32)> = BTreeMap::new();
    for ((kind, namespace, name), members) in &groups {
        let first = members[0];
        let ready = members
            .iter()
            .filter(|p| p.phase == "Running" && p.ready >= p.total)
            .count() as u32;
        let selector = if first.labels.is_empty() {
            BTreeMap::new()
        } else {
            first
                .labels
                .iter()
                .filter(|(k, _)| k.as_str() == "app")
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        };
        let created = members.iter().map(|p| p.created).min().unwrap_or(now);
        let (image, _) = image_of(&app_of(first));
        let mut w = Workload {
            kind: *kind,
            namespace: namespace.clone(),
            name: name.clone(),
            desired: members.len() as u32,
            ready,
            up_to_date: members.len() as u32,
            available: ready,
            created: created - Duration::minutes(2),
            selector,
            images: vec![image],
            schedule: None,
            suspended: false,
            last_schedule: None,
            active: 0,
            failed: 0,
            complete: false,
        };
        if *kind == WorkloadKind::Job {
            w.desired = 1;
            w.ready = members
                .iter()
                .filter(|p| p.phase == "Succeeded" || p.phase == "Completed")
                .count() as u32;
            w.complete = w.ready > 0;
            // A Job named `<cron>-<minutes>` was made by the CronJob `<cron>`.
            if let Some((stem, tail)) = name.rsplit_once('-') {
                if tail.len() >= 6 && tail.chars().all(|c| c.is_ascii_digit()) {
                    let e = cron
                        .entry((namespace.clone(), stem.to_string()))
                        .or_insert((created, 0));
                    e.0 = e.0.max(created);
                    e.1 += 1;
                }
            }
        }
        out.workloads.push(w);
    }
    for ((namespace, name), (last, _)) in cron {
        out.workloads.push(Workload {
            kind: WorkloadKind::CronJob,
            namespace,
            name: name.clone(),
            desired: 0,
            ready: 0,
            up_to_date: 0,
            available: 0,
            created: last - Duration::days(3),
            selector: BTreeMap::new(),
            images: vec![image_of(&name).0],
            schedule: Some("0 */6 * * *".into()),
            suspended: false,
            last_schedule: Some(last),
            active: 0,
            failed: 0,
            complete: false,
        });
    }

    // ---- nodes: every node a pod names; a node whose pods all fail is not ready
    let mut node_names: Vec<String> = pods.iter().filter_map(|p| p.node.clone()).collect();
    node_names.sort();
    node_names.dedup();
    for (i, name) in node_names.iter().enumerate() {
        let on: Vec<&Pod> = pods
            .iter()
            .filter(|p| p.node.as_deref() == Some(name))
            .collect();
        let ready =
            !name.contains("notready") && (on.is_empty() || on.iter().any(|p| !not_running(p)));
        let created = pods.iter().map(|p| p.created).min().unwrap_or(now) - Duration::days(1);
        out.nodes.push(KubeNode {
            name: name.clone(),
            ready,
            unschedulable: false,
            roles: if i == 0 {
                vec!["control-plane".into()]
            } else {
                vec![]
            },
            version: "v1.31.4".into(),
            internal_ip: Some(format!("10.0.1.{}", 10 + i)),
            os_image: "Ubuntu 24.04.1 LTS".into(),
            kernel: "6.8.0-48-generic".into(),
            runtime: "containerd://1.7.23".into(),
            arch: "amd64".into(),
            cpu_millicores: 8000,
            memory_bytes: 32 << 30,
            pods_capacity: 110,
            created,
            conditions: vec![
                KubeCondition {
                    kind: "Ready".into(),
                    status: if ready { "True" } else { "False" }.into(),
                    reason: Some(
                        if ready {
                            "KubeletReady"
                        } else {
                            "NodeStatusUnknown"
                        }
                        .into(),
                    ),
                    message: Some(
                        if ready {
                            "kubelet is posting ready status"
                        } else {
                            "Kubelet stopped posting node status."
                        }
                        .into(),
                    ),
                    last_transition: Some(created),
                },
                KubeCondition {
                    kind: "MemoryPressure".into(),
                    status: "False".into(),
                    reason: Some("KubeletHasSufficientMemory".into()),
                    message: None,
                    last_transition: Some(created),
                },
            ],
        });
    }

    // ---- events: a warning for each pod in trouble, a start for the newest pods
    for p in pods {
        let (reason, message) = match p.phase.as_str() {
            "CrashLoopBackOff" | "Error" => (
                "BackOff",
                format!(
                    "Back-off restarting failed container {} in pod {}",
                    p.containers.first().cloned().unwrap_or_else(|| app_of(p)),
                    p.name
                ),
            ),
            "ImagePullBackOff" | "ErrImagePull" => (
                "Failed",
                format!(
                    "Failed to pull image \"{}\": not found",
                    image_of(&app_of(p)).0
                ),
            ),
            "Pending" => (
                "FailedScheduling",
                "0/3 nodes are available: 3 Insufficient memory.".to_string(),
            ),
            _ => ("", String::new()),
        };
        if !reason.is_empty() {
            out.events.push(KubeEvent {
                namespace: p.namespace.clone(),
                level: "Warning".into(),
                reason: reason.into(),
                message,
                object_kind: "Pod".into(),
                object_name: p.name.clone(),
                count: p.restarts.max(1),
                last_seen: now - Duration::seconds(30 + (p.name.len() as i64 % 50)),
            });
        }
        if now - p.created < Duration::hours(2) || !reason.is_empty() {
            out.events.push(KubeEvent {
                namespace: p.namespace.clone(),
                level: "Normal".into(),
                reason: "Scheduled".into(),
                message: format!(
                    "Successfully assigned {}/{} to {}",
                    p.namespace,
                    p.name,
                    p.node.clone().unwrap_or_else(|| "node-1".into())
                ),
                object_kind: "Pod".into(),
                object_name: p.name.clone(),
                count: 1,
                last_seen: p.created,
            });
        }
    }
    out.events.sort_by_key(|e| std::cmp::Reverse(e.last_seen));

    // ---- config maps and secrets: the root CA of every namespace, a config and credentials per deployment
    let mut namespaces: Vec<String> = pods.iter().map(|p| p.namespace.clone()).collect();
    namespaces.sort();
    namespaces.dedup();
    let start = pods.iter().map(|p| p.created).min().unwrap_or(now);
    for ns in &namespaces {
        out.config_maps.push(KubeConfigMap {
            namespace: ns.clone(),
            name: "kube-root-ca.crt".into(),
            data: BTreeMap::from([(
                "ca.crt".into(),
                "-----BEGIN CERTIFICATE-----\nMIIBdzCCAR2gAwIBAgIBADAKBggqhkjOPQQDAjAjMSEwHwYDVQQDDBhrM3Mtc2Vy\n-----END CERTIFICATE-----\n".into(),
            )]),
            created: start - Duration::days(1),
        });
    }
    for w in out
        .workloads
        .iter()
        .filter(|w| w.kind == WorkloadKind::Deployment && w.namespace != "kube-system")
    {
        out.config_maps.push(KubeConfigMap {
            namespace: w.namespace.clone(),
            name: format!("{}-config", w.name),
            data: BTreeMap::from([
                ("LOG_LEVEL".into(), "info".into()),
                ("FEATURE_FLAGS".into(), "search,checkout".into()),
            ]),
            created: w.created,
        });
        out.secrets.push(KubeSecret {
            namespace: w.namespace.clone(),
            name: format!("{}-credentials", w.name),
            kind: "Opaque".into(),
            keys: vec!["password".into(), "username".into()],
            created: w.created,
        });
    }
    for ns in &namespaces {
        if ns != "kube-system" {
            out.secrets.push(KubeSecret {
                namespace: ns.clone(),
                name: format!("{ns}-tls"),
                kind: "kubernetes.io/tls".into(),
                keys: vec!["tls.crt".into(), "tls.key".into()],
                created: start,
            });
        }
    }
    out.config_maps
        .sort_by(|a, b| (&a.namespace, &a.name).cmp(&(&b.namespace, &b.name)));
    out.secrets
        .sort_by(|a, b| (&a.namespace, &a.name).cmp(&(&b.namespace, &b.name)));

    // ---- ingresses: one per web-like service outside kube-system
    for s in services.iter().filter(|s| {
        s.namespace != "kube-system"
            && !s.selector.is_empty()
            && s.ports
                .iter()
                .any(|p| matches!(p.port, 80 | 443 | 3000 | 8080))
    }) {
        let host = format!("{}.{}.example.test", s.name, s.namespace);
        let port = s
            .ports
            .first()
            .map(|p| p.port.to_string())
            .unwrap_or_default();
        out.ingresses.push(KubeIngress {
            namespace: s.namespace.clone(),
            name: s.name.clone(),
            class: Some("traefik".into()),
            rules: vec![IngressRule {
                host: Some(host.clone()),
                path: "/".into(),
                service: s.name.clone(),
                port,
            }],
            address: Some("192.168.5.15".into()),
            tls_hosts: if s.name == "web" { vec![host] } else { vec![] },
            created: s.created,
        });
    }
    out
}

/// A secret's value as the fake cluster has it.
pub fn secret_value(namespace: &str, name: &str, key: &str) -> String {
    match key {
        "username" => "app".into(),
        "password" => format!(
            "fake-{}-{}",
            name.len() * 7 + namespace.len(),
            &crate::fake_id(name)[..6]
        ),
        "tls.crt" => "-----BEGIN CERTIFICATE-----\nMIIB(fake)\n-----END CERTIFICATE-----".into(),
        "tls.key" => "-----BEGIN PRIVATE KEY-----\n(fake)\n-----END PRIVATE KEY-----".into(),
        other => format!("value of {other}"),
    }
}

/// The whole of a pod: its containers with image, state, ports and env (Secrets and ConfigMaps by reference).
pub fn pod_detail(pod: &Pod) -> PodDetail {
    let (kind, owner) = owner_of(pod);
    let app = app_of(pod);
    let (image, ports) = image_of(&app);
    let names = if pod.containers.is_empty() {
        vec![app.clone()]
    } else {
        pod.containers.clone()
    };
    let state = match pod.phase.as_str() {
        "Running" => "Running".to_string(),
        "Succeeded" | "Completed" => "Terminated: Completed".into(),
        "Pending" => "Waiting: ContainerCreating".into(),
        "Terminating" => "Running".into(),
        other => format!("Waiting: {other}"),
    };
    let owner_kind = match kind {
        WorkloadKind::Deployment => "ReplicaSet",
        other => other.kind(),
    };
    let owner_name = if kind == WorkloadKind::Deployment {
        pod.name
            .rsplit_once('-')
            .map(|(s, _)| s.to_string())
            .unwrap_or(owner)
    } else {
        owner
    };
    let ready = pod.phase == "Running" && pod.ready >= pod.total;
    let containers = names
        .iter()
        .enumerate()
        .map(|(i, name)| ContainerDetail {
            name: name.clone(),
            image: if i == 0 {
                image.clone()
            } else {
                format!("{name}:latest")
            },
            state: state.clone(),
            ready: ready || (pod.phase == "Running" && (i as u32) < pod.ready),
            restarts: if i == 0 { pod.restarts } else { 0 },
            started_at: (pod.phase == "Running").then_some(pod.created + Duration::seconds(5)),
            last_terminated: (i == 0 && pod.restarts > 0).then(|| "Error, exit 1".into()),
            ports: if i == 0 {
                ports
                    .iter()
                    .map(|p| ContainerPort {
                        name: (*p == 8080 || *p == 80).then(|| "http".into()),
                        port: *p,
                        proto: "TCP".into(),
                    })
                    .collect()
            } else {
                vec![]
            },
            env: if i == 0 && pod.namespace != "kube-system" {
                vec![
                    EnvVar {
                        name: "PORT".into(),
                        value: EnvValue::Plain {
                            value: ports
                                .first()
                                .map(|p| p.to_string())
                                .unwrap_or("8080".into()),
                        },
                    },
                    EnvVar {
                        name: "LOG_LEVEL".into(),
                        value: EnvValue::ConfigMap {
                            name: format!("{app}-config"),
                            key: "LOG_LEVEL".into(),
                        },
                    },
                    EnvVar {
                        name: "DB_PASSWORD".into(),
                        value: EnvValue::Secret {
                            name: format!("{app}-credentials"),
                            key: "password".into(),
                        },
                    },
                    EnvVar {
                        name: "POD_IP".into(),
                        value: EnvValue::Field {
                            path: "status.podIP".into(),
                        },
                    },
                ]
            } else {
                vec![]
            },
            env_from: if i == 0 && pod.namespace != "kube-system" {
                vec![format!("ConfigMap {app}-config")]
            } else {
                vec![]
            },
            requests: BTreeMap::from([
                ("cpu".into(), "100m".into()),
                ("memory".into(), "128Mi".into()),
            ]),
            limits: BTreeMap::from([("memory".into(), "512Mi".into())]),
            init: false,
        })
        .collect();
    let cond = |kind: &str, ok: bool| KubeCondition {
        kind: kind.into(),
        status: if ok { "True" } else { "False" }.into(),
        reason: (!ok).then(|| "ContainersNotReady".into()),
        message: None,
        last_transition: Some(pod.created + Duration::seconds(6)),
    };
    PodDetail {
        pod: pod.clone(),
        owner: Some((owner_kind.to_string(), owner_name)),
        service_account: Some("default".into()),
        qos: Some("Burstable".into()),
        started: Some(pod.created),
        host_ip: Some("10.0.1.10".into()),
        conditions: vec![
            cond("PodScheduled", true),
            cond("Initialized", true),
            cond("ContainersReady", ready),
            cond("Ready", ready),
        ],
        containers,
        annotations: BTreeMap::new(),
    }
}

/// The pods of a big world: `count` pods in `namespaces` namespaces (`team-01`...), mostly running, with some crashing, pending and
/// finished, on eight nodes. Deterministic.
pub fn generate_pods(count: usize, namespaces: usize, now: Timestamp) -> Vec<Pod> {
    const APPS: [&str; 12] = [
        "web",
        "api",
        "worker",
        "activity-feed",
        "adc-controller",
        "affiliate-sync",
        "airflow-scheduler",
        "billing",
        "checkout",
        "search-indexer",
        "notification-dispatcher",
        "redis",
    ];
    let mut out = Vec::with_capacity(count);
    let namespaces = namespaces.max(1);
    let mut ordinals: BTreeMap<String, u32> = BTreeMap::new();
    for i in 0..count {
        let ns = if i % namespaces == 0 {
            "default".to_string()
        } else {
            format!("team-{:02}", i % namespaces)
        };
        let app = APPS[(i / namespaces) % APPS.len()];
        let id = crate::fake_id(&format!("big-{i}"));
        let (name, phase, restarts) = match i % 97 {
            3 => (
                format!("{app}-7d4b9c8f6d-{}", &id[..5]),
                "CrashLoopBackOff",
                14 + (i % 30) as u32,
            ),
            11 => (format!("{app}-5f6c7b8d9e-{}", &id[..5]), "Pending", 0),
            19 => (
                format!("{app}-6c5d4e3f2a-{}", &id[..5]),
                "ImagePullBackOff",
                0,
            ),
            29 => (
                format!("{app}-migrate-{}-{}", 29_000_000 + i, &id[..5]),
                "Succeeded",
                0,
            ),
            41 => (format!("node-exporter-{}", &id[..5]), "Running", 0),
            _ if app == "redis" => {
                let k = ordinals.entry(ns.clone()).or_insert(0);
                *k += 1;
                (format!("redis-{}", *k - 1), "Running", 0)
            }
            _ => (
                format!("{app}-{}-{}", &id[5..15], &id[15..20]),
                "Running",
                (i % 41 == 0) as u32,
            ),
        };
        let ready = u32::from(phase == "Running");
        out.push(Pod {
            namespace: ns,
            name,
            phase: phase.into(),
            ready,
            total: 1,
            restarts,
            created: now - Duration::minutes(30 + (i as i64 * 37) % (60 * 24 * 40)),
            node: Some(format!("node-{}", 1 + i % 8)),
            ip: Some(format!("10.42.{}.{}", i / 250, i % 250)),
            containers: vec![app.to_string()],
            labels: BTreeMap::from([("app".to_string(), app.to_string())]),
        });
    }
    out
}

/// The kubectl JSON of each kind, as `kubectl get <kind> -o json` prints it (the fields the app reads, and a few more).
pub mod json {
    use desk_model::*;
    use serde_json::{json, Map, Value};

    fn iso(t: &Timestamp) -> String {
        t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    }

    pub fn list(items: Vec<Value>) -> Value {
        json!({"apiVersion": "v1", "kind": "List", "items": items, "metadata": {"resourceVersion": ""}})
    }

    fn meta(ns: Option<&str>, name: &str, created: &Timestamp) -> Value {
        let mut m = json!({"name": name, "creationTimestamp": iso(created), "uid": format!("{}-uid", &crate::fake_id(name)[..8])});
        if let Some(ns) = ns {
            m["namespace"] = json!(ns);
        }
        m
    }

    pub fn workload(w: &Workload) -> Value {
        let template = json!({
            "metadata": {"labels": w.selector},
            "spec": {"containers": w.images.iter().enumerate().map(|(i, im)| json!({"name": format!("c{i}"), "image": im})).collect::<Vec<_>>()},
        });
        let (spec, status) = match w.kind {
            WorkloadKind::Deployment | WorkloadKind::StatefulSet => (
                json!({"replicas": w.desired, "selector": {"matchLabels": w.selector}, "template": template}),
                json!({"readyReplicas": w.ready, "updatedReplicas": w.up_to_date, "availableReplicas": w.available, "replicas": w.desired}),
            ),
            WorkloadKind::DaemonSet => (
                json!({"selector": {"matchLabels": w.selector}, "template": template}),
                json!({"desiredNumberScheduled": w.desired, "numberReady": w.ready, "updatedNumberScheduled": w.up_to_date, "numberAvailable": w.available}),
            ),
            WorkloadKind::Job => {
                let mut status =
                    json!({"succeeded": w.ready, "active": w.active, "failed": w.failed});
                if w.complete {
                    status["conditions"] = json!([{"type": "Complete", "status": "True"}]);
                }
                (
                    json!({"completions": w.desired, "selector": {"matchLabels": {"batch.kubernetes.io/controller-uid": "x"}}, "template": {"metadata": {"labels": {"job-name": w.name}}, "spec": template["spec"]}}),
                    status,
                )
            }
            WorkloadKind::CronJob => {
                let mut status = json!({"active": (0..w.active).map(|_| json!({"kind": "Job"})).collect::<Vec<_>>()});
                if let Some(t) = &w.last_schedule {
                    status["lastScheduleTime"] = json!(iso(t));
                }
                (
                    json!({"schedule": w.schedule, "suspend": w.suspended, "jobTemplate": {"spec": {"template": template}}}),
                    status,
                )
            }
        };
        json!({
            "apiVersion": if matches!(w.kind, WorkloadKind::Job | WorkloadKind::CronJob) { "batch/v1" } else { "apps/v1" },
            "kind": w.kind.kind(), "metadata": meta(Some(&w.namespace), &w.name, &w.created), "spec": spec, "status": status,
        })
    }

    fn condition(c: &KubeCondition) -> Value {
        let mut v = json!({"type": c.kind, "status": c.status});
        if let Some(r) = &c.reason {
            v["reason"] = json!(r);
        }
        if let Some(m) = &c.message {
            v["message"] = json!(m);
        }
        if let Some(t) = &c.last_transition {
            v["lastTransitionTime"] = json!(iso(t));
        }
        v
    }

    pub fn node(n: &KubeNode) -> Value {
        let mut labels = Map::new();
        for r in &n.roles {
            labels.insert(format!("node-role.kubernetes.io/{r}"), json!(""));
        }
        labels.insert("kubernetes.io/hostname".into(), json!(n.name));
        let mut m = meta(None, &n.name, &n.created);
        m["labels"] = Value::Object(labels);
        json!({
            "apiVersion": "v1", "kind": "Node", "metadata": m,
            "spec": {"unschedulable": n.unschedulable},
            "status": {
                "addresses": n.internal_ip.iter().map(|ip| json!({"type": "InternalIP", "address": ip})).collect::<Vec<_>>(),
                "allocatable": {"cpu": format!("{}m", n.cpu_millicores), "memory": format!("{}Ki", n.memory_bytes / 1024), "pods": n.pods_capacity.to_string()},
                "conditions": n.conditions.iter().map(condition).collect::<Vec<_>>(),
                "nodeInfo": {"kubeletVersion": n.version, "osImage": n.os_image, "kernelVersion": n.kernel, "containerRuntimeVersion": n.runtime, "architecture": n.arch},
            },
        })
    }

    pub fn event(e: &KubeEvent) -> Value {
        json!({
            "apiVersion": "v1", "kind": "Event",
            "metadata": meta(Some(&e.namespace), &format!("{}.{}", e.object_name, &crate::fake_id(&e.message)[..12]), &e.last_seen),
            "type": e.level, "reason": e.reason, "message": e.message, "count": e.count,
            "involvedObject": {"kind": e.object_kind, "name": e.object_name, "namespace": e.namespace},
            "firstTimestamp": iso(&e.last_seen), "lastTimestamp": iso(&e.last_seen),
        })
    }

    pub fn config_map(c: &KubeConfigMap) -> Value {
        json!({"apiVersion": "v1", "kind": "ConfigMap", "metadata": meta(Some(&c.namespace), &c.name, &c.created), "data": c.data})
    }

    /// A secret with its values (base64), as kubectl prints it: the app's parser must drop them.
    pub fn secret(s: &KubeSecret) -> Value {
        let data: Map<String, Value> = s
            .keys
            .iter()
            .map(|k| {
                (
                    k.clone(),
                    json!(base64(&super::secret_value(&s.namespace, &s.name, k))),
                )
            })
            .collect();
        json!({"apiVersion": "v1", "kind": "Secret", "type": s.kind, "metadata": meta(Some(&s.namespace), &s.name, &s.created), "data": data})
    }

    pub fn ingress(i: &KubeIngress) -> Value {
        let mut hosts: Vec<Option<String>> = i.rules.iter().map(|r| r.host.clone()).collect();
        hosts.dedup();
        let rules: Vec<Value> = hosts
            .iter()
            .map(|h| {
                let paths: Vec<Value> = i
                    .rules
                    .iter()
                    .filter(|r| &r.host == h)
                    .map(|r| {
                        let port = r
                            .port
                            .parse::<u64>()
                            .map(|n| json!({"number": n}))
                            .unwrap_or_else(|_| json!({"name": r.port}));
                        json!({"path": r.path, "pathType": "Prefix", "backend": {"service": {"name": r.service, "port": port}}})
                    })
                    .collect();
                let mut v = json!({"http": {"paths": paths}});
                if let Some(h) = h {
                    v["host"] = json!(h);
                }
                v
            })
            .collect();
        let mut spec = json!({"rules": rules});
        if let Some(c) = &i.class {
            spec["ingressClassName"] = json!(c);
        }
        if !i.tls_hosts.is_empty() {
            spec["tls"] =
                json!([{"hosts": i.tls_hosts, "secretName": format!("{}-tls", i.namespace)}]);
        }
        json!({
            "apiVersion": "networking.k8s.io/v1", "kind": "Ingress", "metadata": meta(Some(&i.namespace), &i.name, &i.created),
            "spec": spec,
            "status": {"loadBalancer": {"ingress": i.address.iter().map(|a| json!({"ip": a})).collect::<Vec<_>>()}},
        })
    }

    fn env(e: &EnvVar) -> Value {
        match &e.value {
            EnvValue::Plain { value } => json!({"name": e.name, "value": value}),
            EnvValue::Secret { name, key } => {
                json!({"name": e.name, "valueFrom": {"secretKeyRef": {"name": name, "key": key}}})
            }
            EnvValue::ConfigMap { name, key } => {
                json!({"name": e.name, "valueFrom": {"configMapKeyRef": {"name": name, "key": key}}})
            }
            EnvValue::Field { path } => {
                json!({"name": e.name, "valueFrom": {"fieldRef": {"fieldPath": path}}})
            }
            EnvValue::Resource { resource } => {
                json!({"name": e.name, "valueFrom": {"resourceFieldRef": {"resource": resource}}})
            }
        }
    }

    /// The containers of a pod's spec, with env, envFrom, ports and resources.
    pub fn containers(d: &PodDetail) -> Vec<Value> {
        d.containers
            .iter()
            .filter(|c| !c.init)
            .map(|c| {
                json!({
                    "name": c.name, "image": c.image,
                    "ports": c.ports.iter().map(|p| { let mut v = json!({"containerPort": p.port, "protocol": p.proto}); if let Some(n) = &p.name { v["name"] = json!(n); } v }).collect::<Vec<_>>(),
                    "env": c.env.iter().map(env).collect::<Vec<_>>(),
                    "envFrom": c.env_from.iter().map(|f| match f.split_once(' ') {
                        Some(("Secret", n)) => json!({"secretRef": {"name": n}}),
                        Some((_, n)) => json!({"configMapRef": {"name": n}}),
                        None => json!({}),
                    }).collect::<Vec<_>>(),
                    "resources": {"requests": c.requests, "limits": c.limits},
                })
            })
            .collect()
    }

    pub fn base64(text: &str) -> String {
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let b = text.as_bytes();
        let mut out = String::new();
        for chunk in b.chunks(3) {
            let n = (chunk[0] as u32) << 16
                | (*chunk.get(1).unwrap_or(&0) as u32) << 8
                | *chunk.get(2).unwrap_or(&0) as u32;
            out.push(T[(n >> 18) as usize & 63] as char);
            out.push(T[(n >> 12) as usize & 63] as char);
            out.push(if chunk.len() > 1 {
                T[(n >> 6) as usize & 63] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                T[n as usize & 63] as char
            } else {
                '='
            });
        }
        out
    }
}

/// A pod's YAML as the fake prints it (enough to read: kind, metadata, spec, status).
pub fn pod_yaml(d: &PodDetail) -> String {
    let p = &d.pod;
    let mut y = format!(
        "apiVersion: v1\nkind: Pod\nmetadata:\n  name: {}\n  namespace: {}\n  creationTimestamp: \"{}\"\n  labels:\n",
        p.name,
        p.namespace,
        p.created.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    );
    for (k, v) in &p.labels {
        y.push_str(&format!("    {k}: {v}\n"));
    }
    if let Some((k, n)) = &d.owner {
        y.push_str(&format!(
            "  ownerReferences:\n  - apiVersion: apps/v1\n    kind: {k}\n    name: {n}\n    controller: true\n"
        ));
    }
    y.push_str("spec:\n  containers:\n");
    for c in d.containers.iter().filter(|c| !c.init) {
        y.push_str(&format!("  - name: {}\n    image: {}\n", c.name, c.image));
        if !c.ports.is_empty() {
            y.push_str("    ports:\n");
            for port in &c.ports {
                y.push_str(&format!(
                    "    - containerPort: {}\n      protocol: {}\n",
                    port.port, port.proto
                ));
            }
        }
        if !c.env.is_empty() {
            y.push_str("    env:\n");
            for e in &c.env {
                match &e.value {
                    EnvValue::Plain { value } => y.push_str(&format!(
                        "    - name: {}\n      value: \"{value}\"\n",
                        e.name
                    )),
                    other => y.push_str(&format!(
                        "    - name: {}\n      # {}\n",
                        e.name,
                        other.words()
                    )),
                }
            }
        }
    }
    y.push_str(&format!(
        "  nodeName: {}\n  serviceAccountName: default\nstatus:\n  phase: {}\n  podIP: {}\n",
        p.node.clone().unwrap_or_default(),
        p.phase,
        p.ip.clone().unwrap_or_default()
    ));
    y
}

/// What a command prints in a fake container: a few known commands, else the words of a shell that has no such command.
pub fn exec_output(pod: &Pod, command: &str) -> ExecOutput {
    let cmd = command.trim();
    let ok = |s: String| ExecOutput {
        stdout: s,
        stderr: String::new(),
        code: 0,
    };
    if pod.phase != "Running" {
        return ExecOutput {
            stdout: String::new(),
            stderr: format!(
                "error: unable to upgrade connection: container not found (\"{}\")",
                pod.containers.first().cloned().unwrap_or_default()
            ),
            code: 1,
        };
    }
    match cmd.split_whitespace().next().unwrap_or("") {
        "env" | "printenv" => ok(format!(
            "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin\nHOSTNAME={}\nPORT=8080\nLOG_LEVEL=info\nKUBERNETES_SERVICE_HOST=10.43.0.1\n",
            pod.name
        )),
        "hostname" => ok(format!("{}\n", pod.name)),
        "ls" => ok("bin\ndev\netc\nhome\nproc\nroot\nsys\ntmp\nusr\nvar\n".into()),
        "whoami" => ok("root\n".into()),
        "uptime" => ok(" 09:00:01 up 3 days,  2:11,  0 users,  load average: 0.08, 0.03, 0.01\n".into()),
        "date" => ok("Tue Dec  1 09:00:00 UTC 2026\n".into()),
        "cat" if cmd.contains("/etc/os-release") => ok(
            "NAME=\"Alpine Linux\"\nID=alpine\nVERSION_ID=3.20.3\n".into(),
        ),
        "echo" => ok(format!("{}\n", cmd.strip_prefix("echo").unwrap_or("").trim())),
        "false" => ExecOutput {
            stdout: String::new(),
            stderr: String::new(),
            code: 1,
        },
        first => ExecOutput {
            stdout: String::new(),
            stderr: format!("sh: {first}: not found\n"),
            code: 127,
        },
    }
}
