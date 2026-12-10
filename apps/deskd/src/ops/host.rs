//! [`OpsHost`]: what the app can start on this host, as durable operations. [`OpRequest`] is the wire form (the parameters of the
//! protocol's "start an operation" call).

use super::manager::{OpHandle, OpManager, OpSpec};
use crate::colima::{MachineAction, RemoteMachines};
use desk_model::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// An operation the app asks the host to run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OpRequest {
    /// Pull an image into the host's Docker.
    Pull { reference: String },
    /// Remove unused images (`all`: not only the dangling ones).
    PruneImages {
        #[serde(default)]
        all: bool,
    },
    /// A Colima machine action.
    Machine { action: MachineAction },
}

pub struct OpsHost {
    manager: Arc<OpManager>,
    images: Option<Arc<dyn Images>>,
    docker_target: Option<TargetId>,
    machines: Option<Arc<RemoteMachines>>,
}

fn no_images() -> DeskError {
    DeskError::new(
        ErrorCode::Unsupported,
        "This host has no Docker engine the agent can use for images",
    )
    .with_recovery("Start Docker or Colima on the host, then try again")
}

impl OpsHost {
    pub fn new(manager: Arc<OpManager>) -> Self {
        Self {
            manager,
            images: None,
            docker_target: None,
            machines: None,
        }
    }

    pub fn with_images(mut self, images: Arc<dyn Images>, docker_target: TargetId) -> Self {
        self.images = Some(images);
        self.docker_target = Some(docker_target);
        self
    }

    pub fn with_machines(mut self, machines: Arc<RemoteMachines>) -> Self {
        self.machines = Some(machines);
        self
    }

    pub fn manager(&self) -> &Arc<OpManager> {
        &self.manager
    }

    /// Starts the operation and returns its id at once; it goes on whatever happens to the session.
    pub async fn start(&self, request: OpRequest) -> DeskResult<String> {
        match request {
            OpRequest::Pull { reference } => self.pull(reference),
            OpRequest::PruneImages { all } => self.prune(all),
            OpRequest::Machine { action } => {
                let machines = self.machines.as_ref().ok_or_else(|| {
                    DeskError::new(ErrorCode::ColimaNotInstalled, "This host has no Colima")
                        .with_recovery("Install Colima on the host, then try again")
                })?;
                machines.begin(action).await.map(|(id, _)| id)
            }
        }
    }

    fn images(&self) -> DeskResult<(Arc<dyn Images>, TargetId)> {
        match (&self.images, &self.docker_target) {
            (Some(images), Some(target)) => Ok((images.clone(), target.clone())),
            _ => Err(no_images()),
        }
    }

    fn pull(&self, reference: String) -> DeskResult<String> {
        let (images, target) = self.images()?;
        if reference.trim().is_empty() {
            return Err(DeskError::invalid_input("Say which image to pull")
                .with_recovery("Type an image name such as nginx:latest"));
        }
        let mut spec = OpSpec::new(OperationKind::Pull, target.clone());
        spec.subject = Some(reference.clone());
        self.manager
            .start(spec, move |handle: OpHandle| async move {
                let stream = images.pull(&target, &reference).await?;
                let mut tally = PullTally::default();
                while let Ok(item) = stream.recv().await {
                    tally.feed(&handle, item?);
                }
                handle.line(format!("Pulled {reference}"));
                handle.fraction(1.0);
                Ok(())
            })
    }

    fn prune(&self, all: bool) -> DeskResult<String> {
        let (images, target) = self.images()?;
        let spec = OpSpec::new(OperationKind::Prune, target.clone());
        self.manager
            .start(spec, move |handle: OpHandle| async move {
                handle.line(if all {
                    "Removing unused images…"
                } else {
                    "Removing dangling images…"
                });
                let result = images.prune(&target, all).await?;
                handle.line(format!(
                    "Removed {}, freed {}",
                    count(result.deleted.len(), "image"),
                    human_bytes(result.reclaimed_bytes)
                ));
                Ok(())
            })
    }
}

fn count(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// `1.5 MB`, in the units the Swift app shows (powers of 1000).
pub fn human_bytes(bytes: i64) -> String {
    let b = bytes.max(0) as f64;
    for (unit, size) in [("GB", 1e9), ("MB", 1e6), ("kB", 1e3)] {
        if b >= size {
            return format!("{:.1} {unit}", b / size);
        }
    }
    format!("{bytes} B")
}

/// Keeps the pull's lines few (one per layer and status, not one per byte count) and its overall fraction.
#[derive(Default)]
struct PullTally {
    last_status: HashMap<String, String>,
    layers: HashMap<String, (i64, i64)>,
}

impl PullTally {
    fn feed(&mut self, handle: &OpHandle, item: PullProgress) {
        let layer = item.layer.clone().unwrap_or_default();
        if let (Some(current), Some(total)) = (item.current_bytes, item.total_bytes) {
            if total > 0 {
                self.layers
                    .insert(layer.clone(), (current.min(total), total));
                let (done, all) = self
                    .layers
                    .values()
                    .fold((0i64, 0i64), |(d, a), (c, t)| (d + c, a + t));
                handle.fraction(done as f64 / all as f64 * 0.99);
                handle.downloaded_bytes(done);
            }
        }
        if item.status.is_empty()
            || self.last_status.get(&layer).map(String::as_str) == Some(item.status.as_str())
        {
            return;
        }
        let line = if layer.is_empty() {
            item.status.clone()
        } else {
            format!("{layer}: {}", item.status)
        };
        self.last_status.insert(layer, item.status);
        handle.line(line);
    }
}
