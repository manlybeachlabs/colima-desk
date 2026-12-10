//! The engines of one host, as the client traits of `desk_model`. Each is optional: the agent serves what the host has and says so in hello.

use crate::ops::OpsHost;
use desk_model::*;
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct Services {
    /// The target the Docker clients answer to (`docker/local`).
    pub docker_target: Option<TargetId>,
    pub containers: Option<Arc<dyn Containers>>,
    /// Container logs.
    pub logs: Option<Arc<dyn Logs>>,
    /// Container and machine terminals.
    pub exec: Option<Arc<dyn Exec>>,
    pub archive: Option<Arc<dyn Archive>>,
    pub images: Option<Arc<dyn Images>>,
    pub volumes: Option<Arc<dyn Volumes>>,
    pub networks: Option<Arc<dyn Networks>>,
    pub kube: Option<Arc<dyn Kube>>,
    /// Pod logs.
    pub pod_logs: Option<Arc<dyn Logs>>,
    /// Pod terminals.
    pub pod_exec: Option<Arc<dyn Exec>>,
    /// Colima machines.
    pub machines: Option<Arc<dyn Machines>>,
    pub operations: Option<Arc<dyn Operations>>,
    /// What the app may start on this host (`operations.start`).
    pub ops: Option<Arc<OpsHost>>,
}

impl Services {
    /// Every client of one `DeskClients` (the fake world in tests): its Docker side answers for `docker_target`, and its Kubernetes
    /// side for any target.
    pub fn from_clients(clients: &DeskClients, docker_target: TargetId) -> Self {
        Self {
            docker_target: Some(docker_target),
            containers: Some(clients.containers.clone()),
            logs: Some(clients.logs.clone()),
            exec: Some(clients.exec.clone()),
            archive: Some(clients.archive.clone()),
            images: Some(clients.images.clone()),
            volumes: Some(clients.volumes.clone()),
            networks: Some(clients.networks.clone()),
            kube: Some(clients.kube.clone()),
            pod_logs: Some(clients.logs.clone()),
            pod_exec: Some(clients.exec.clone()),
            machines: Some(clients.machines.clone()),
            operations: Some(clients.operations.clone()),
            ops: None,
        }
    }
}
