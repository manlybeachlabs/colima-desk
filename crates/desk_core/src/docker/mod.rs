//! docker: the Docker Engine API over a byte stream.
//!
//! `transport` opens a connection, `http` speaks HTTP/1.1 over it, `containers` implements the `Containers`, `Logs` and `Exec` client
//! traits of `desk_model::clients` for a Docker target. The other areas (archive, images, networks, stats, volumes) are other jobs.

pub mod archive;
pub mod containers;
pub mod http;
pub mod images;
pub mod migration;
pub mod networks;
pub mod stats;
pub mod transport;
pub mod volumes;

/// The errors of the Docker transport and API, all as [`desk_model::DeskError`] (words from the Swift engine's `DockerErrors.swift`).
pub mod errors {
    use desk_model::{DeskError, ErrorCode};
    use std::time::Duration;

    pub fn socket_unavailable(path: &str, reason: &str) -> DeskError {
        DeskError::new(
            ErrorCode::DockerUnreachable,
            format!("Cannot reach Docker at {path}: {reason}"),
        )
        .with_recovery(desk_model::engine_names::unreachable_recovery(path))
    }

    /// The socket exists but this user may not open it (not in the `docker` group).
    pub fn socket_permission_denied(path: &str) -> DeskError {
        DeskError::new(
            ErrorCode::PermissionDenied,
            format!("You are not allowed to use the Docker socket at {path}"),
        )
        .with_recovery("Add your user to the docker group, then sign in again")
    }

    pub fn connection_closed() -> DeskError {
        DeskError::new(
            ErrorCode::DockerUnreachable,
            "The Docker connection closed unexpectedly",
        )
        .with_recovery("Try again")
    }

    pub fn invalid_response(detail: &str) -> DeskError {
        DeskError::new(
            ErrorCode::CommandFailed,
            format!("Docker sent an answer Colima Desk does not understand: {detail}"),
        )
    }

    pub fn unsupported_engine(detail: &str) -> DeskError {
        DeskError::new(
            ErrorCode::CommandFailed,
            format!("This Docker engine is not supported: {detail}"),
        )
        .with_recovery("Update Colima and Docker")
    }

    /// The engine took longer than the limit to answer.
    pub fn engine_timeout(limit: Duration) -> DeskError {
        DeskError::new(
            ErrorCode::Timeout,
            format!("Docker did not answer within {} seconds", limit.as_secs()),
        )
        .with_recovery("Docker may be stuck: restart the machine, then try again")
    }

    pub fn io_reason(error: &std::io::Error) -> String {
        match error.kind() {
            std::io::ErrorKind::ConnectionRefused => "connection refused".into(),
            std::io::ErrorKind::NotFound => "no such file".into(),
            _ => error.to_string(),
        }
    }

    /// An error answer of the Engine API, mapped to the closest code.
    pub fn docker_api(status: u16, message: &str) -> DeskError {
        let text = if message.is_empty() {
            format!("Docker answered {status}")
        } else {
            message.to_string()
        };
        let code = match status {
            404 => not_found_code(message),
            409 => ErrorCode::InUse,
            400 => ErrorCode::InvalidInput,
            403 => ErrorCode::PermissionDenied,
            _ => ErrorCode::CommandFailed,
        };
        DeskError::new(code, text)
    }

    /// The code of a 404 from the engine's own wording (its message starts with the kind of thing it missed). The name inside the
    /// message never decides: a container called `volume-backup` is a container.
    pub fn not_found_code(message: &str) -> ErrorCode {
        let lower = message.to_lowercase();
        if lower.starts_with("no such container") {
            ErrorCode::ContainerNotFound
        } else if lower.starts_with("no such image") {
            ErrorCode::ImageNotFound
        } else if (lower.starts_with("network ") && lower.ends_with(" not found"))
            || lower.starts_with("no such network")
        {
            ErrorCode::NetworkNotFound
        } else if lower.ends_with(": no such volume") || lower.starts_with("no such volume") {
            ErrorCode::VolumeNotFound
        } else {
            ErrorCode::ContainerNotFound
        }
    }

    /// Docker's `{"message": "..."}` error body, or the text itself.
    pub fn message_from_body(bytes: &[u8]) -> String {
        #[derive(serde::Deserialize)]
        struct Body {
            message: String,
        }
        match serde_json::from_slice::<Body>(bytes) {
            Ok(body) => body.message,
            Err(_) => String::from_utf8_lossy(bytes).trim().to_string(),
        }
    }
}
