// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Kubernetes pods, services and port forwards. Counterpart of `Sources/DeskKit/Domain/Kube.swift`.

use crate::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A Kubernetes pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pod {
    pub namespace: String,
    pub name: String,
    /// `Running`, `Pending`, `Succeeded`, `Failed`, `Unknown` (and `CrashLoopBackOff` etc. from container states).
    pub phase: String,
    /// Ready containers.
    pub ready: u32,
    /// All containers.
    pub total: u32,
    #[serde(default)]
    pub restarts: u32,
    pub created: Timestamp,
    #[serde(default)]
    pub node: Option<String>,
    #[serde(default)]
    pub ip: Option<String>,
    #[serde(default)]
    pub containers: Vec<String>,
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
}

impl Pod {
    /// `namespace/name`.
    pub fn id(&self) -> String {
        format!("{}/{}", self.namespace, self.name)
    }
}

/// A port of a Kubernetes service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KubeServicePort {
    #[serde(default)]
    pub name: Option<String>,
    pub port: u16,
    pub target_port: String,
    #[serde(default)]
    pub node_port: Option<u16>,
    #[serde(default = "tcp_upper")]
    pub proto: String,
}

fn tcp_upper() -> String {
    "TCP".into()
}

/// A Kubernetes service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KubeService {
    pub namespace: String,
    pub name: String,
    /// `ClusterIP`, `NodePort`, `LoadBalancer`, `ExternalName`.
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub cluster_ip: Option<String>,
    #[serde(default)]
    pub external_ip: Option<String>,
    #[serde(default)]
    pub ports: Vec<KubeServicePort>,
    pub created: Timestamp,
    #[serde(default)]
    pub selector: BTreeMap<String, String>,
}

impl KubeService {
    /// `namespace/name`.
    pub fn id(&self) -> String {
        format!("{}/{}", self.namespace, self.name)
    }
}

/// The kinds of Kubernetes objects the app deletes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KubeObjectKind {
    Pod,
    Service,
}

/// A running `kubectl port-forward`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortForward {
    pub id: String,
    /// The kube target the forward runs on.
    pub target: crate::TargetId,
    pub namespace: String,
    pub service: String,
    pub local_port: u16,
    pub remote_port: u16,
}

impl PortForward {
    pub fn url(&self) -> String {
        format!("http://localhost:{}", self.local_port)
    }
}

/// What `kubectl top pod` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PodMetrics {
    Usage { cpu_millicores: u32, memory_bytes: i64 },
    NoMetricsServer,
    NotYet,
}
