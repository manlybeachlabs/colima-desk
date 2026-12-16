//! The other Kubernetes kinds a cluster is managed with day to day (R07): workloads, nodes, events, config maps, secrets (their keys
//! only), ingresses, and the whole of one pod (its containers, env, conditions). Spec: `docs/spec-kube-remote.md`.

use crate::{Pod, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The kinds of workload the Workloads page lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkloadKind {
    Deployment,
    StatefulSet,
    DaemonSet,
    Job,
    CronJob,
}

impl WorkloadKind {
    pub const ALL: [WorkloadKind; 5] = [
        WorkloadKind::Deployment,
        WorkloadKind::StatefulSet,
        WorkloadKind::DaemonSet,
        WorkloadKind::Job,
        WorkloadKind::CronJob,
    ];
    /// kubectl's resource word: `deployments`.
    pub fn resource(self) -> &'static str {
        match self {
            WorkloadKind::Deployment => "deployments",
            WorkloadKind::StatefulSet => "statefulsets",
            WorkloadKind::DaemonSet => "daemonsets",
            WorkloadKind::Job => "jobs",
            WorkloadKind::CronJob => "cronjobs",
        }
    }
    /// The Kubernetes kind: `Deployment`.
    pub fn kind(self) -> &'static str {
        match self {
            WorkloadKind::Deployment => "Deployment",
            WorkloadKind::StatefulSet => "StatefulSet",
            WorkloadKind::DaemonSet => "DaemonSet",
            WorkloadKind::Job => "Job",
            WorkloadKind::CronJob => "CronJob",
        }
    }
    /// The plural the page says: `Deployments`.
    pub fn plural(self) -> &'static str {
        match self {
            WorkloadKind::Deployment => "Deployments",
            WorkloadKind::StatefulSet => "StatefulSets",
            WorkloadKind::DaemonSet => "DaemonSets",
            WorkloadKind::Job => "Jobs",
            WorkloadKind::CronJob => "CronJobs",
        }
    }
    /// Scale applies to these (a DaemonSet runs one pod per node; a Job runs to its end).
    pub fn scales(self) -> bool {
        matches!(self, WorkloadKind::Deployment | WorkloadKind::StatefulSet)
    }
    /// `kubectl rollout restart` applies to these.
    pub fn restarts(self) -> bool {
        matches!(
            self,
            WorkloadKind::Deployment | WorkloadKind::StatefulSet | WorkloadKind::DaemonSet
        )
    }
    pub fn from_kind(kind: &str) -> Option<WorkloadKind> {
        WorkloadKind::ALL
            .into_iter()
            .find(|k| k.kind().eq_ignore_ascii_case(kind) || k.resource() == kind)
    }
}

/// A Deployment, StatefulSet, DaemonSet, Job or CronJob, in the numbers the list shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workload {
    pub kind: WorkloadKind,
    pub namespace: String,
    pub name: String,
    /// Pods wanted: replicas (Deployment, StatefulSet), scheduled nodes (DaemonSet), completions (Job); 0 for a CronJob.
    pub desired: u32,
    /// Pods ready (Job: succeeded).
    pub ready: u32,
    #[serde(default)]
    pub up_to_date: u32,
    #[serde(default)]
    pub available: u32,
    pub created: Timestamp,
    /// The labels its pods carry (`spec.selector.matchLabels`).
    #[serde(default)]
    pub selector: BTreeMap<String, String>,
    #[serde(default)]
    pub images: Vec<String>,
    /// CronJob: `*/5 * * * *`.
    #[serde(default)]
    pub schedule: Option<String>,
    #[serde(default)]
    pub suspended: bool,
    #[serde(default)]
    pub last_schedule: Option<Timestamp>,
    /// Job: pods running now; CronJob: jobs running now.
    #[serde(default)]
    pub active: u32,
    /// Job: pods that failed.
    #[serde(default)]
    pub failed: u32,
    /// Job: finished (Complete) or not.
    #[serde(default)]
    pub complete: bool,
}

impl Workload {
    /// `deployment/default/web`.
    pub fn id(&self) -> String {
        format!(
            "{}/{}/{}",
            self.kind.kind().to_lowercase(),
            self.namespace,
            self.name
        )
    }
    /// Every wanted pod is ready (a Job: finished, or still running without a failure; a CronJob: always).
    pub fn healthy(&self) -> bool {
        match self.kind {
            WorkloadKind::CronJob => true,
            WorkloadKind::Job => self.complete || self.failed == 0,
            _ => self.ready >= self.desired,
        }
    }
    /// Whether a pod belongs to it: same namespace and every selector label.
    pub fn owns(&self, pod: &Pod) -> bool {
        pod.namespace == self.namespace
            && !self.selector.is_empty()
            && self
                .selector
                .iter()
                .all(|(k, v)| pod.labels.get(k) == Some(v))
    }
}

/// A condition of a node or a pod (`Ready True`, `MemoryPressure False`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KubeCondition {
    #[serde(rename = "type")]
    pub kind: String,
    pub status: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub last_transition: Option<Timestamp>,
}

/// A node of the cluster.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KubeNode {
    pub name: String,
    pub ready: bool,
    /// Cordoned: no new pod is scheduled on it.
    #[serde(default)]
    pub unschedulable: bool,
    #[serde(default)]
    pub roles: Vec<String>,
    /// The kubelet's version: `v1.31.2`.
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub internal_ip: Option<String>,
    #[serde(default)]
    pub os_image: String,
    #[serde(default)]
    pub kernel: String,
    #[serde(default)]
    pub runtime: String,
    #[serde(default)]
    pub arch: String,
    /// CPU it can run, in millicores (allocatable).
    #[serde(default)]
    pub cpu_millicores: u64,
    /// Memory it can run, in bytes (allocatable).
    #[serde(default)]
    pub memory_bytes: i64,
    #[serde(default)]
    pub pods_capacity: u32,
    pub created: Timestamp,
    #[serde(default)]
    pub conditions: Vec<KubeCondition>,
}

/// What `kubectl top nodes` says of one node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeMetrics {
    pub name: String,
    pub cpu_millicores: u64,
    pub memory_bytes: i64,
}

/// An event of the cluster (`Warning BackOff pod/web-1: Back-off restarting failed container`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KubeEvent {
    pub namespace: String,
    /// `Normal` or `Warning`.
    #[serde(rename = "type")]
    pub level: String,
    pub reason: String,
    pub message: String,
    /// The object it is about: `Pod`, `web-7d4b9c8f6d-2xkqj`.
    pub object_kind: String,
    pub object_name: String,
    #[serde(default)]
    pub count: u32,
    pub last_seen: Timestamp,
}

impl KubeEvent {
    pub fn is_warning(&self) -> bool {
        self.level == "Warning"
    }
}

/// A ConfigMap: its keys and values (a ConfigMap holds no secret).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KubeConfigMap {
    pub namespace: String,
    pub name: String,
    #[serde(default)]
    pub data: BTreeMap<String, String>,
    pub created: Timestamp,
}

/// A Secret: its type and keys. The values are never read with the list; one is read when the person asks for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KubeSecret {
    pub namespace: String,
    pub name: String,
    /// `Opaque`, `kubernetes.io/tls`, `kubernetes.io/dockerconfigjson`.
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub keys: Vec<String>,
    pub created: Timestamp,
}

/// One rule of an ingress: a host and path to a service port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngressRule {
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub path: String,
    pub service: String,
    #[serde(default)]
    pub port: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KubeIngress {
    pub namespace: String,
    pub name: String,
    #[serde(default)]
    pub class: Option<String>,
    #[serde(default)]
    pub rules: Vec<IngressRule>,
    /// The load balancer's address, once it has one.
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default)]
    pub tls_hosts: Vec<String>,
    pub created: Timestamp,
}

impl KubeIngress {
    /// `https://shop.example.com/` for the first rule with a host, http unless TLS covers it.
    pub fn url(&self) -> Option<String> {
        let rule = self.rules.iter().find(|r| r.host.is_some())?;
        let host = rule.host.as_ref()?;
        let scheme = if self.tls_hosts.iter().any(|h| h == host) {
            "https"
        } else {
            "http"
        };
        Some(format!("{scheme}://{host}{}", rule.path))
    }
}

/// Where the value of an env var comes from. Values of Secrets and ConfigMaps are shown by reference, never read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum EnvValue {
    Plain {
        value: String,
    },
    Secret {
        name: String,
        key: String,
    },
    ConfigMap {
        name: String,
        key: String,
    },
    /// `metadata.name`, `status.podIP`.
    Field {
        path: String,
    },
    /// `limits.memory`.
    Resource {
        resource: String,
    },
}

impl EnvValue {
    /// What the detail shows: the value, or where it comes from.
    pub fn words(&self) -> String {
        match self {
            EnvValue::Plain { value } => value.clone(),
            EnvValue::Secret { name, key } => format!("from Secret {name} · {key}"),
            EnvValue::ConfigMap { name, key } => format!("from ConfigMap {name} · {key}"),
            EnvValue::Field { path } => format!("from field {path}"),
            EnvValue::Resource { resource } => format!("from resource {resource}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvVar {
    pub name: String,
    pub value: EnvValue,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerPort {
    #[serde(default)]
    pub name: Option<String>,
    pub port: u16,
    #[serde(default)]
    pub proto: String,
}

/// One container of a pod, from its spec and its status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerDetail {
    pub name: String,
    pub image: String,
    /// `Running`, `Waiting: CrashLoopBackOff`, `Terminated: Completed`.
    pub state: String,
    #[serde(default)]
    pub ready: bool,
    #[serde(default)]
    pub restarts: u32,
    #[serde(default)]
    pub started_at: Option<Timestamp>,
    /// Why the container before this one ended (`Error, exit 1`).
    #[serde(default)]
    pub last_terminated: Option<String>,
    #[serde(default)]
    pub ports: Vec<ContainerPort>,
    #[serde(default)]
    pub env: Vec<EnvVar>,
    /// `envFrom`: `Secret db-creds`, `ConfigMap web-config`.
    #[serde(default)]
    pub env_from: Vec<String>,
    #[serde(default)]
    pub requests: BTreeMap<String, String>,
    #[serde(default)]
    pub limits: BTreeMap<String, String>,
    #[serde(default)]
    pub init: bool,
}

/// The whole of one pod (`kubectl get pod NAME -o json`): what the list has and more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodDetail {
    pub pod: Pod,
    /// `ReplicaSet web-7d4b9c8f6d`.
    #[serde(default)]
    pub owner: Option<(String, String)>,
    #[serde(default)]
    pub service_account: Option<String>,
    #[serde(default)]
    pub qos: Option<String>,
    #[serde(default)]
    pub started: Option<Timestamp>,
    #[serde(default)]
    pub host_ip: Option<String>,
    #[serde(default)]
    pub conditions: Vec<KubeCondition>,
    #[serde(default)]
    pub containers: Vec<ContainerDetail>,
    #[serde(default)]
    pub annotations: BTreeMap<String, String>,
}

/// What a command run in a container printed, and how it ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecOutput {
    pub stdout: String,
    pub stderr: String,
    pub code: i32,
}

/// The kinds the YAML view reads.
pub fn yaml_resource(kind: &str) -> &str {
    match kind {
        "Pod" | "pod" => "pod",
        "Service" | "service" => "service",
        "Ingress" | "ingress" => "ingress",
        "ConfigMap" | "configmap" => "configmap",
        "Node" | "node" => "node",
        other => WorkloadKind::from_kind(other)
            .map(|k| k.resource())
            .unwrap_or(other),
    }
}
