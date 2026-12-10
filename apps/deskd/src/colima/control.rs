//! [`MachineControl`]: what runs a machine action and prints progress lines. The real one is the Colima adapter of `desk_core` (its
//! `*_with_progress` calls); [`TraitControl`] runs the plain `Machines` calls (the fake world, or an adapter without progress lines).

use async_channel::Sender;
use async_trait::async_trait;
use desk_model::*;
use std::sync::Arc;

/// Every call sends Colima's lines, as printed, to `progress` while it runs, and returns when the command ends.
#[async_trait]
pub trait MachineControl: Send + Sync {
    async fn start(&self, target: &TargetId, progress: &Sender<String>) -> DeskResult<()>;
    async fn stop(
        &self,
        target: &TargetId,
        force: bool,
        progress: &Sender<String>,
    ) -> DeskResult<()>;
    async fn restart(&self, target: &TargetId, progress: &Sender<String>) -> DeskResult<()>;
    async fn delete(
        &self,
        target: &TargetId,
        with_data: bool,
        progress: &Sender<String>,
    ) -> DeskResult<()>;
    /// Creates and starts; returns the machine's target.
    async fn create(
        &self,
        config: &MachineConfig,
        progress: &Sender<String>,
    ) -> DeskResult<TargetId>;
    async fn edit(&self, config: &MachineConfig, progress: &Sender<String>) -> DeskResult<()>;
}

/// The plain [`Machines`] calls, with no progress lines.
pub struct TraitControl(pub Arc<dyn Machines>);

#[async_trait]
impl MachineControl for TraitControl {
    async fn start(&self, target: &TargetId, _: &Sender<String>) -> DeskResult<()> {
        self.0.start(target).await
    }

    async fn stop(&self, target: &TargetId, force: bool, _: &Sender<String>) -> DeskResult<()> {
        if force {
            self.0.force_stop(target).await
        } else {
            self.0.stop(target).await
        }
    }

    async fn restart(&self, target: &TargetId, _: &Sender<String>) -> DeskResult<()> {
        self.0.restart(target).await
    }

    async fn delete(
        &self,
        target: &TargetId,
        with_data: bool,
        _: &Sender<String>,
    ) -> DeskResult<()> {
        self.0.delete(target, with_data).await
    }

    async fn create(&self, config: &MachineConfig, _: &Sender<String>) -> DeskResult<TargetId> {
        self.0.create(config.clone()).await
    }

    async fn edit(&self, config: &MachineConfig, _: &Sender<String>) -> DeskResult<()> {
        self.0.edit(config.clone()).await
    }
}
