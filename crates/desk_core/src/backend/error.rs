//! The one error model on the backend side (`Sources/DeskBackend/Core/Errors.swift`): whatever an adapter fails with comes out as a
//! [`DeskError`] with a plain sentence and no trailing period, and a cancellation reads "Cancelled".

use desk_model::{DeskError, ErrorCode};
use std::fmt::Display;

/// Any foreign error as a [`DeskError`] (`CommandFailed` unless the text says it was cancelled).
pub fn wrap<E: Display>(error: E) -> DeskError {
    let text = error.to_string();
    let text = plain(&text);
    if text.eq_ignore_ascii_case("cancelled") || text.eq_ignore_ascii_case("canceled") {
        return cancelled();
    }
    if text.is_empty() {
        return DeskError::new(ErrorCode::Unknown, "Something went wrong");
    }
    DeskError::new(ErrorCode::CommandFailed, text)
}

/// "Cancelled": what a caller hears when its operation was cancelled.
pub fn cancelled() -> DeskError {
    DeskError::cancelled("Cancelled")
}

/// One plain sentence: trimmed, no trailing period.
pub fn plain(text: &str) -> String {
    text.trim().trim_end_matches('.').trim().to_string()
}

/// The codes that mean "the target does not answer" (as opposed to "the machine is stopped" or "no such container"): they make a
/// target unreachable and start the back-off.
pub fn is_connectivity(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::HostUnreachable
            | ErrorCode::HostKeyUnknown
            | ErrorCode::AuthFailed
            | ErrorCode::KubeAuthExpired
            | ErrorCode::DockerMissing
            | ErrorCode::DockerUnreachable
            | ErrorCode::Timeout
    )
}

/// The codes that mean the target is fine but has nothing to show now (a stopped or missing machine).
pub fn is_stopped(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::MachineNotRunning | ErrorCode::MachineNotFound | ErrorCode::KubernetesOff
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_bkd_42_errors_read_plainly() {
        let e = wrap("disk is full. ");
        assert_eq!(e.message, "disk is full");
        assert_eq!(e.code, ErrorCode::CommandFailed);
        assert_eq!(wrap("Cancelled").code, ErrorCode::Cancelled);
        assert_eq!(cancelled().plain_text(), "Cancelled");
        assert_eq!(wrap("").code, ErrorCode::Unknown);
        let ghost = DeskError::machine_not_found("ghost");
        assert_eq!(ghost.message, "No machine named ghost");
        assert_eq!(
            ghost.recovery.as_deref(),
            Some("Choose another machine or create one")
        );
        assert!(is_connectivity(ErrorCode::HostUnreachable));
        assert!(!is_connectivity(ErrorCode::MachineNotRunning));
        assert!(is_stopped(ErrorCode::MachineNotRunning));
    }
}
