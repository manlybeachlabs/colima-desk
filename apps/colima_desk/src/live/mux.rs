// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Pieces that route one trait to the right engine: container terminals and logs go to Docker, pods go to kubectl; the operations
//! of the engine clients are replaced by the backend's own queue, so the placeholder here never answers.

use async_channel::Receiver;
use async_trait::async_trait;
use desk_core::docker::containers::DockerContainers;
use desk_model::clients::{EventStream, Exec, Logs, TerminalSession};
use desk_model::*;
use std::sync::Arc;

pub struct NoOperations;

#[async_trait]
impl Operations for NoOperations {
    async fn current(&self) -> Vec<DeskOperation> {
        vec![]
    }
    fn updates(&self) -> Receiver<Vec<DeskOperation>> {
        async_channel::bounded(1).1
    }
    async fn cancel(&self, _id: &str) -> DeskResult<()> {
        Err(DeskError::not_built_yet())
    }
}

pub struct ExecMux {
    pub docker: Arc<DockerContainers>,
    pub kube: Arc<dyn Exec>,
}

#[async_trait]
impl Exec for ExecMux {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
        command: &[String],
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        Exec::container(&*self.docker, target, id, command, size).await
    }
    async fn machine(
        &self,
        target: &TargetId,
        _size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        Err(DeskError::not_built_yet().with_recovery(format!(
            "Use colima ssh -p {} in a terminal for now",
            target.as_str().trim_start_matches("colima/")
        )))
    }
    async fn pod(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        self.kube.pod(target, namespace, pod, container, size).await
    }
}

pub struct LogsMux {
    pub docker: Arc<DockerContainers>,
    pub kube: Arc<dyn Logs>,
}

#[async_trait]
impl Logs for LogsMux {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
        options: LogOptions,
    ) -> DeskResult<EventStream<LogLine>> {
        Logs::container(&*self.docker, target, id, options).await
    }
    async fn pod(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
        tail: Option<u32>,
        previous: bool,
    ) -> DeskResult<EventStream<LogLine>> {
        self.kube
            .pod(target, namespace, pod, container, tail, previous)
            .await
    }
}
