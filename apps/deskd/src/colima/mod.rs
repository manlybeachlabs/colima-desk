//! Colima on a remote host through `deskd` (AGT-007). [`RemoteMachines`] is the `Machines` client of the host: reads go to the host's
//! Colima adapter; a start, stop, restart, create, edit or delete becomes a durable operation (see [`crate::ops`]) with Colima's progress
//! lines and steps, so the app shows them as for a local machine and finds them again after the link drops. Cases: `CASE-COLIMA-*`.

mod adapter;
mod control;
pub mod steps;

pub use control::{MachineControl, TraitControl};

use crate::ops::{OpHandle, OpManager, OpSpec};
use async_channel::Receiver;
use async_trait::async_trait;
use desk_model::*;
use futures_lite::future::zip;
use std::sync::Arc;

pub use desk_proto::MachineAction;

pub struct RemoteMachines {
    reads: Arc<dyn Machines>,
    control: Arc<dyn MachineControl>,
    manager: Arc<OpManager>,
}

impl RemoteMachines {
    /// `reads`: the host's Colima adapter (also what runs the actions unless [`with_control`](Self::with_control) says otherwise).
    pub fn new(reads: Arc<dyn Machines>, manager: Arc<OpManager>) -> Self {
        Self {
            control: Arc::new(TraitControl(reads.clone())),
            reads,
            manager,
        }
    }

    pub fn with_control(mut self, control: Arc<dyn MachineControl>) -> Self {
        self.control = control;
        self
    }

    /// Starts the action as an operation; returns its id and a receiver of its result (a caller that is gone just drops the receiver: the
    /// operation goes on and ends in the queue).
    pub async fn begin(
        &self,
        action: MachineAction,
    ) -> DeskResult<(String, Receiver<DeskResult<()>>)> {
        let (kind, target, steps, purpose) = self.plan(&action).await?;
        let mut spec = OpSpec::new(kind, target);
        spec.steps = steps;
        spec.purpose = purpose;
        let control = self.control.clone();
        let (result_tx, result_rx) = async_channel::bounded(1);
        let id = self
            .manager
            .start(spec, move |handle: OpHandle| async move {
                let result = run(&*control, &handle, action).await;
                let _ = result_tx.try_send(result.clone());
                result
            })?;
        Ok((id, result_rx))
    }

    async fn wait(&self, action: MachineAction) -> DeskResult<()> {
        let (id, result) = self.begin(action).await?;
        let result = result.recv().await.unwrap_or_else(|_| {
            Err(DeskError::new(
                ErrorCode::Cancelled,
                "The operation was cancelled",
            ))
        });
        // The body hands its result over just before the queue records the end on its worker thread. A caller that returns here reads
        // the queue next, so wait (briefly) until the end is recorded: a finished start never reads as Running.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < until
            && self
                .manager
                .get(&id)
                .is_some_and(|op| !op.state.is_finished())
        {
            async_io::Timer::after(std::time::Duration::from_millis(2)).await;
        }
        result
    }

    #[allow(clippy::type_complexity)]
    async fn plan(
        &self,
        action: &MachineAction,
    ) -> DeskResult<(
        OperationKind,
        TargetId,
        Vec<OperationStep>,
        Option<OperationPurpose>,
    )> {
        Ok(match action {
            MachineAction::Start { target } | MachineAction::Restart { target } => {
                let kind = if matches!(action, MachineAction::Start { .. }) {
                    OperationKind::Start
                } else {
                    OperationKind::Restart
                };
                let machine = self.reads.details(target).await?;
                (
                    kind,
                    target.clone(),
                    plan_steps(kind, machine.kubernetes, false, false),
                    None,
                )
            }
            MachineAction::Stop { target, .. } => {
                self.reads.details(target).await?;
                (OperationKind::Stop, target.clone(), vec![], None)
            }
            MachineAction::Delete { target, .. } => {
                self.reads.details(target).await?;
                (OperationKind::Delete, target.clone(), vec![], None)
            }
            MachineAction::Create { config } => (
                OperationKind::Create,
                TargetId::colima(&config.name),
                plan_steps(
                    OperationKind::Create,
                    config.kubernetes,
                    config.activate,
                    false,
                ),
                None,
            ),
            MachineAction::Edit { config } => {
                let target = TargetId::colima(&config.name);
                let present = self.reads.config(&target).await?;
                let turning_on = config.kubernetes && !present.kubernetes;
                let purpose = match (present.kubernetes, config.kubernetes) {
                    (false, true) => Some(OperationPurpose::KubernetesOn),
                    (true, false) => Some(OperationPurpose::KubernetesOff),
                    _ => None,
                };
                (
                    OperationKind::Edit,
                    target,
                    plan_steps(OperationKind::Edit, config.kubernetes, false, turning_on),
                    purpose,
                )
            }
        })
    }
}

/// Runs the action while Colima's lines become the operation's lines and steps.
async fn run(
    control: &dyn MachineControl,
    handle: &OpHandle,
    action: MachineAction,
) -> DeskResult<()> {
    let (tx, rx) = async_channel::unbounded::<String>();
    let work = async {
        let result = match &action {
            MachineAction::Start { target } => control.start(target, &tx).await,
            MachineAction::Stop { target, force } => control.stop(target, *force, &tx).await,
            MachineAction::Restart { target } => control.restart(target, &tx).await,
            MachineAction::Delete { target, with_data } => {
                control.delete(target, *with_data, &tx).await
            }
            MachineAction::Create { config } => control.create(config, &tx).await.map(|_| ()),
            MachineAction::Edit { config } => control.edit(config, &tx).await,
        };
        tx.close();
        result
    };
    let pump = async {
        while let Ok(line) = rx.recv().await {
            let Some(read) = steps::read(&line) else {
                continue;
            };
            handle.line(read.text);
            if let Some(step) = read.step {
                handle.begin_step(step);
            }
            if let Some(fraction) = read.fraction {
                handle.fraction(fraction);
            }
        }
    };
    zip(work, pump).await.0
}

#[async_trait]
impl Machines for RemoteMachines {
    async fn list(&self) -> DeskResult<Vec<Machine>> {
        self.reads.list().await
    }
    async fn details(&self, target: &TargetId) -> DeskResult<Machine> {
        self.reads.details(target).await
    }
    async fn config(&self, target: &TargetId) -> DeskResult<MachineConfig> {
        self.reads.config(target).await
    }
    async fn start(&self, target: &TargetId) -> DeskResult<()> {
        self.wait(MachineAction::Start {
            target: target.clone(),
        })
        .await
    }
    async fn stop(&self, target: &TargetId) -> DeskResult<()> {
        self.wait(MachineAction::Stop {
            target: target.clone(),
            force: false,
        })
        .await
    }
    async fn force_stop(&self, target: &TargetId) -> DeskResult<()> {
        self.wait(MachineAction::Stop {
            target: target.clone(),
            force: true,
        })
        .await
    }
    async fn restart(&self, target: &TargetId) -> DeskResult<()> {
        self.wait(MachineAction::Restart {
            target: target.clone(),
        })
        .await
    }
    async fn create(&self, config: MachineConfig) -> DeskResult<TargetId> {
        let target = TargetId::colima(&config.name);
        self.wait(MachineAction::Create { config }).await?;
        Ok(target)
    }
    async fn edit(&self, config: MachineConfig) -> DeskResult<()> {
        self.wait(MachineAction::Edit { config }).await
    }
    async fn delete(&self, target: &TargetId, with_data: bool) -> DeskResult<()> {
        self.wait(MachineAction::Delete {
            target: target.clone(),
            with_data,
        })
        .await
    }
    async fn usage(&self, target: &TargetId) -> DeskResult<VmUsage> {
        self.reads.usage(target).await
    }
    async fn version(&self) -> DeskResult<String> {
        self.reads.version().await
    }
    async fn logs(&self, target: &TargetId) -> DeskResult<Vec<MachineLog>> {
        self.reads.logs(target).await
    }
    async fn process(&self, target: &TargetId) -> DeskResult<MachineProcessSample> {
        self.reads.process(target).await
    }
}
