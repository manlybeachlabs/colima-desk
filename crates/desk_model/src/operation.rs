//! Long-running operations with progress and steps. Counterpart of `Domain/Operation.swift`, `OperationSteps.swift` and
//! `OperationProgress.swift`. Named `DeskOperation` as in Swift.

use crate::{DeskError, TargetId, Timestamp};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    Start,
    Stop,
    Restart,
    Create,
    Edit,
    Delete,
    Pull,
    Prune,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OperationState {
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl OperationState {
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}

/// Why an edit restarts the machine, when it turns Kubernetes on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationPurpose {
    KubernetesOn,
    KubernetesOff,
}

/// One step of creating or starting a Colima machine, in the order `colima start` prints them (`OperationSteps.swift`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MachineStep {
    Download,
    Vm,
    Docker,
    KubernetesDownload,
    Kubernetes,
    DockerCommands,
}

impl MachineStep {
    pub const ALL: [MachineStep; 6] = [
        Self::Download,
        Self::Vm,
        Self::Docker,
        Self::KubernetesDownload,
        Self::Kubernetes,
        Self::DockerCommands,
    ];

    /// The step's label in a list of steps.
    pub fn title(self) -> &'static str {
        match self {
            Self::Download => "Download Linux image",
            Self::KubernetesDownload => "Download Kubernetes",
            Self::Vm => "Start the machine",
            Self::Docker => "Start Docker",
            Self::Kubernetes => "Start Kubernetes",
            Self::DockerCommands => "Set up docker commands",
        }
    }

    /// The step while it runs.
    pub fn running_title(self) -> &'static str {
        match self {
            Self::Download => "Downloading the Linux image (about 300 MB)…",
            Self::KubernetesDownload => "Downloading Kubernetes (about 70 MB)…",
            Self::Vm => "Starting the machine…",
            Self::Docker => "Starting Docker…",
            Self::Kubernetes => "Starting Kubernetes…",
            Self::DockerCommands => "Setting up docker commands…",
        }
    }

    /// The step once done; the docker commands step names the machine they now use.
    pub fn done_title(self, machine: &str) -> String {
        match self {
            Self::Download => "Linux image ready".into(),
            Self::KubernetesDownload => "Kubernetes installed".into(),
            Self::Vm => "Machine started".into(),
            Self::Docker => "Docker running".into(),
            Self::Kubernetes => "Kubernetes running".into(),
            Self::DockerCommands => format!("docker commands use {machine}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepStatus {
    Waiting,
    Running,
    Done,
    Failed,
}

/// One step of an operation with its status and times.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationStep {
    pub step: MachineStep,
    pub status: StepStatus,
    #[serde(default)]
    pub started: Option<Timestamp>,
    #[serde(default)]
    pub finished: Option<Timestamp>,
}

impl OperationStep {
    pub fn waiting(step: MachineStep) -> Self {
        Self {
            step,
            status: StepStatus::Waiting,
            started: None,
            finished: None,
        }
    }
}

/// The steps an operation is expected to go through (`Array<OperationStep>.plan` in Swift).
pub fn plan_steps(
    kind: OperationKind,
    kubernetes: bool,
    activate: bool,
    turning_kubernetes_on: bool,
) -> Vec<OperationStep> {
    let mut steps = match kind {
        OperationKind::Create => vec![MachineStep::Download, MachineStep::Vm, MachineStep::Docker],
        OperationKind::Start | OperationKind::Restart | OperationKind::Edit => {
            vec![MachineStep::Vm, MachineStep::Docker]
        }
        _ => return vec![],
    };
    if kubernetes && (turning_kubernetes_on || kind == OperationKind::Create) {
        steps.push(MachineStep::KubernetesDownload);
    }
    if kubernetes {
        steps.push(MachineStep::Kubernetes);
    }
    if activate && kind == OperationKind::Create {
        steps.push(MachineStep::DockerCommands);
    }
    steps.into_iter().map(OperationStep::waiting).collect()
}

/// A long-running backend operation (start, stop, create, delete, pull) with progress.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeskOperation {
    /// A unique id (a UUID text; the fakes number them `op-1`, `op-2`, …).
    pub id: String,
    pub kind: OperationKind,
    /// The target the operation runs on.
    pub target: TargetId,
    /// What it works on besides the target, e.g. the image reference of a pull.
    #[serde(default)]
    pub subject: Option<String>,
    /// Progress lines as the command prints them.
    #[serde(default)]
    pub progress: Vec<String>,
    /// 0..1 when known.
    #[serde(default)]
    pub fraction: Option<f64>,
    pub state: OperationState,
    #[serde(default)]
    pub error: Option<DeskError>,
    pub started: Timestamp,
    #[serde(default)]
    pub steps: Vec<OperationStep>,
    #[serde(default)]
    pub downloaded_bytes: Option<i64>,
    #[serde(default)]
    pub purpose: Option<OperationPurpose>,
}

impl DeskOperation {
    /// Every planned step is done, though the command may still be closing.
    pub fn steps_done(&self) -> bool {
        !self.steps.is_empty() && self.steps.iter().all(|s| s.status == StepStatus::Done)
    }
}

/// How the steps of a machine operation move (`Array<OperationStep>.begin`, `.finishAll`, `.fail` in Swift): each Colima step line
/// starts its step (the ones before it are done), success finishes all, a failure fails the running one.
pub fn begin_step(steps: &mut Vec<OperationStep>, step: MachineStep, at: Timestamp) {
    if step == MachineStep::DockerCommands {
        // Colima makes the Docker context while Docker still provisions: the step keeps its place and waits for the final `done`.
        if let Some(s) = steps
            .iter_mut()
            .find(|s| s.step == MachineStep::DockerCommands && s.status == StepStatus::Waiting)
        {
            s.started.get_or_insert(at);
        }
        return;
    }
    if !steps.iter().any(|s| s.step == step) {
        let index = steps
            .iter()
            .position(|s| s.step > step)
            .unwrap_or(steps.len());
        steps.insert(index, OperationStep::waiting(step));
    }
    let Some(target) = steps.iter().position(|s| s.step == step) else {
        return;
    };
    if steps[target].status == StepStatus::Running {
        return;
    }
    for (i, s) in steps.iter_mut().enumerate() {
        if i < target && s.status != StepStatus::Done {
            s.status = StepStatus::Done;
            s.started.get_or_insert(at);
            s.finished = Some(at);
        } else if i > target
            && s.status == StepStatus::Running
            && s.step != MachineStep::DockerCommands
        {
            s.status = StepStatus::Waiting;
        }
    }
    steps[target].status = StepStatus::Running;
    steps[target].started.get_or_insert(at);
    steps[target].finished = None;
}

/// The operation succeeded: every step is done.
pub fn finish_all_steps(steps: &mut [OperationStep], at: Timestamp) {
    for s in steps.iter_mut().filter(|s| s.status != StepStatus::Done) {
        s.status = StepStatus::Done;
        s.started.get_or_insert(at);
        s.finished = Some(at);
    }
}

/// The operation failed: the running step failed (or the first one not done when none runs yet).
pub fn fail_step(steps: &mut [OperationStep], at: Timestamp) {
    let i = steps
        .iter()
        .position(|s| s.status == StepStatus::Running)
        .or_else(|| steps.iter().position(|s| s.status != StepStatus::Done));
    if let Some(i) = i {
        steps[i].status = StepStatus::Failed;
        steps[i].started.get_or_insert(at);
        steps[i].finished = Some(at);
    }
}
