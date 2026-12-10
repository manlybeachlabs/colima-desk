//! The Colima adapter of `desk_core` as a [`MachineControl`]: its `*_with_progress` calls print Colima's lines as they come.

use super::MachineControl;
use async_channel::Sender;
use async_trait::async_trait;
use desk_core::colima::ColimaMachines;
use desk_model::*;

#[async_trait]
impl MachineControl for ColimaMachines {
    async fn start(&self, target: &TargetId, progress: &Sender<String>) -> DeskResult<()> {
        // `activate: false`: a start over the agent never switches the host's Docker context
        self.start_with_progress(target, false, Some(progress))
            .await
    }

    async fn stop(
        &self,
        target: &TargetId,
        force: bool,
        progress: &Sender<String>,
    ) -> DeskResult<()> {
        self.stop_with_progress(target, force, Some(progress)).await
    }

    async fn restart(&self, target: &TargetId, progress: &Sender<String>) -> DeskResult<()> {
        self.restart_with_progress(target, false, Some(progress))
            .await
    }

    async fn delete(
        &self,
        target: &TargetId,
        with_data: bool,
        progress: &Sender<String>,
    ) -> DeskResult<()> {
        self.delete_with_progress(target, with_data, Some(progress))
            .await
    }

    async fn create(
        &self,
        config: &MachineConfig,
        progress: &Sender<String>,
    ) -> DeskResult<TargetId> {
        self.create_with_progress(config.clone(), Some(progress))
            .await
    }

    async fn edit(&self, config: &MachineConfig, progress: &Sender<String>) -> DeskResult<()> {
        self.edit_with_progress(config.clone(), Some(progress))
            .await
    }
}
