// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The words of the Machines page: what the Swift `MachineWords`, `EngineWords` and `MachineRowFacts` say.

use castle_kit::charts::format;
use castle_kit::StatusShape;
use desk_model::*;
use desk_state::machines::{MachinesState, GIB};

pub fn runtime(r: ContainerRuntime) -> &'static str {
    match r {
        ContainerRuntime::Docker => "Docker",
        ContainerRuntime::Containerd => "Containerd",
        ContainerRuntime::Incus => "Incus",
    }
}

/// The engine's name in the sheet and Info (`EngineWords.name`).
pub fn engine_name(v: VmType) -> &'static str {
    match v {
        VmType::Krunkit => "Lightweight (Krunkit)",
        VmType::Vz => "Compatibility (Apple Virtualization)",
        VmType::Qemu => "Advanced (QEMU)",
    }
}

/// The short badge of a row.
pub fn engine_badge(v: VmType) -> &'static str {
    match v {
        VmType::Krunkit => "Krunkit",
        VmType::Vz => "VZ",
        VmType::Qemu => "QEMU",
    }
}

pub fn mount_type(m: MountType) -> &'static str {
    match m {
        MountType::Virtiofs => "virtiofs",
        MountType::Sshfs => "sshfs",
        MountType::NineP => "9p",
    }
}

pub fn status_word(s: MachineStatus) -> &'static str {
    match s {
        MachineStatus::Running => "Running",
        MachineStatus::Stopped => "Stopped",
        MachineStatus::Starting => "Starting…",
        MachineStatus::Stopping => "Stopping…",
        MachineStatus::Error => "Error",
    }
}

pub fn status_shape(s: MachineStatus) -> StatusShape {
    match s {
        MachineStatus::Running => StatusShape::Dot,
        MachineStatus::Stopped => StatusShape::Ring,
        MachineStatus::Starting | MachineStatus::Stopping => StatusShape::Arc,
        MachineStatus::Error => StatusShape::Triangle,
    }
}

/// "Docker · aarch64 · 2 CPU · 4 GB" (`MachineRowFacts.facts`).
pub fn facts(m: &Machine) -> String {
    format!(
        "{} · {} · {} CPU · {}",
        runtime(m.runtime),
        m.arch,
        m.cpus,
        format::memory(m.memory_bytes)
    )
}

/// What a row shows while something moves: the status word and the line under the name.
pub struct Busy {
    pub word: String,
    pub line: String,
    /// 0..1 when known.
    pub fraction: Option<f32>,
}

fn clock(secs: u64) -> String {
    format::clock(secs)
}

/// The short step words of a row (S31): "Starting machine…", "Starting Docker…", "Setting up docker…".
fn short_step(step: MachineStep) -> &'static str {
    match step {
        MachineStep::Download => "Downloading image…",
        MachineStep::Vm => "Starting machine…",
        MachineStep::Docker => "Starting Docker…",
        MachineStep::KubernetesDownload => "Getting Kubernetes…",
        MachineStep::Kubernetes => "Starting Kubernetes…",
        MachineStep::DockerCommands => "Setting up docker…",
    }
}

/// The running step of an operation, if any.
pub fn running_step(op: &DeskOperation) -> Option<MachineStep> {
    op.steps
        .iter()
        .find(|s| s.status == StepStatus::Running)
        .map(|s| s.step)
}

pub fn busy(state: &MachinesState, m: &Machine) -> Option<Busy> {
    let op = state.op_of(&m.name);
    let elapsed = if state.creating.as_deref() == Some(m.name.as_str()) {
        Some(clock(state.create_elapsed))
    } else {
        None
    };
    let with_time = |s: String| match &elapsed {
        Some(t) => format!("{s} {t}"),
        None => s,
    };
    if let Some(op) = op {
        let creating = op.kind == OperationKind::Create;
        let word = match (op.kind, op.purpose) {
            (OperationKind::Create, _) => "Creating…",
            (OperationKind::Edit, _) => "Applying…",
            (OperationKind::Stop, _) => "Stopping…",
            (OperationKind::Delete, _) => "Deleting…",
            _ => "Starting…",
        };
        let line = if let (Some(bytes), Some(StepsRunning::Download)) =
            (op.downloaded_bytes, steps_running(op))
        {
            with_time(format!("Downloading {}", format::megabytes(bytes)))
        } else if let Some(step) = running_step(op) {
            with_time(short_step(step).to_string())
        } else if let Some(last) = op.progress.last() {
            let mut l = last
                .trim_end_matches('…')
                .trim_end_matches("...")
                .trim()
                .to_string();
            l.push('…');
            if creating {
                with_time(l)
            } else {
                l
            }
        } else {
            with_time(word.to_string())
        };
        return Some(Busy {
            word: word.into(),
            line,
            fraction: op.fraction.map(|f| f as f32).or_else(|| step_fraction(op)),
        });
    }
    if let Some(kind) = state.pending.get(&m.name) {
        let word = match kind {
            OperationKind::Stop => "Stopping…",
            OperationKind::Delete => "Deleting…",
            OperationKind::Restart => "Restarting…",
            _ => "Starting…",
        };
        return Some(Busy {
            word: word.into(),
            line: word.into(),
            fraction: None,
        });
    }
    if m.status.is_busy() {
        let word = status_word(m.status);
        return Some(Busy {
            word: word.into(),
            line: word.into(),
            fraction: None,
        });
    }
    None
}

enum StepsRunning {
    Download,
    Other,
}

fn steps_running(op: &DeskOperation) -> Option<StepsRunning> {
    running_step(op).map(|s| {
        if s == MachineStep::Download {
            StepsRunning::Download
        } else {
            StepsRunning::Other
        }
    })
}

/// A progress between the steps when Colima gave no number.
fn step_fraction(op: &DeskOperation) -> Option<f32> {
    if op.steps.is_empty() {
        return None;
    }
    let done = op
        .steps
        .iter()
        .filter(|s| s.status == StepStatus::Done)
        .count() as f32;
    Some((done + 0.4) / op.steps.len() as f32)
}

pub fn gib(bytes: i64) -> i64 {
    bytes / GIB
}
