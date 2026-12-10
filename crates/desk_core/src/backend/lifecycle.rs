//! Which machine operations make sense in which status, and the words of the refusal (`Sources/DeskBackend/Core/MachineLifecycle.swift`).
//! Pure. The live machines client asks it when an operation's turn comes, so the app and `cdesk` refuse in the same words.

use desk_model::{DeskError, ErrorCode, MachineStatus, OperationKind};

/// Whether `kind` may run on a machine in `status` (`None`: the machine does not exist).
pub fn is_allowed(kind: OperationKind, status: Option<MachineStatus>) -> bool {
    let Some(status) = status else {
        return kind == OperationKind::Create;
    };
    match kind {
        OperationKind::Create => false,
        OperationKind::Start => matches!(status, MachineStatus::Stopped | MachineStatus::Error),
        OperationKind::Stop => {
            matches!(status, MachineStatus::Running | MachineStatus::Error) || status.is_busy()
        }
        OperationKind::Restart => status == MachineStatus::Running,
        OperationKind::Edit | OperationKind::Delete => true,
        OperationKind::Pull | OperationKind::Prune => status == MachineStatus::Running,
    }
}

/// The word of a status as the person reads it (`running`, `stopped`, ...).
pub fn status_word(status: MachineStatus) -> String {
    format!("{status:?}").to_lowercase()
}

/// The error for an operation that is not allowed, in plain words; `None` when it is allowed.
pub fn refusal(
    kind: OperationKind,
    machine: &str,
    status: Option<MachineStatus>,
) -> Option<DeskError> {
    if is_allowed(kind, status) {
        return None;
    }
    let Some(status) = status else {
        return Some(DeskError::machine_not_found(machine));
    };
    Some(match kind {
        OperationKind::Create => DeskError::new(
            ErrorCode::MachineExists,
            format!("A machine named {machine} already exists"),
        )
        .with_recovery("Choose another name"),
        OperationKind::Start => DeskError::invalid_input(format!(
            "Machine {machine} is already {}",
            status_word(status)
        )),
        OperationKind::Stop => {
            DeskError::invalid_input(format!("Machine {machine} is already stopped"))
        }
        _ => DeskError::machine_not_running(machine),
    })
}

/// The rule for the name of a new machine (the sheet's): lower case letters, digits and dashes, not starting with a dash. `None` when the
/// name is fine. (A machine that exists keeps whatever name it has.)
pub fn new_name_problem(name: &str) -> Option<DeskError> {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if name.is_empty() || !name.chars().all(allowed) || name.starts_with('-') {
        return Some(
            DeskError::invalid_input("A machine name has lower case letters, digits and dashes")
                .with_recovery("Choose another name"),
        );
    }
    None
}
