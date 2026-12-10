//! The one error model: every client call fails with a [`DeskError`].
//!
//! Counterpart of `Sources/DeskKit/Domain/DeskError.swift`: a code, one plain sentence without a trailing period, and a hint for what to do.

use serde::{Deserialize, Serialize};

/// What went wrong, in a form a page can branch on. The serialized form is the kebab-case word of the Swift enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    NotBuiltYet,
    ColimaNotInstalled,
    MachineNotFound,
    MachineNotRunning,
    MachineExists,
    ContainerNotFound,
    ImageNotFound,
    VolumeNotFound,
    NetworkNotFound,
    InUse,
    DockerUnreachable,
    KubernetesOff,
    KubectlMissing,
    CommandFailed,
    InvalidInput,
    Cancelled,
    Timeout,
    PermissionDenied,
    Unknown,
    // New in v0.3 (targets above machines):
    /// The target id is not in the connection list.
    TargetNotFound,
    /// The host does not answer (ssh timed out, connection refused).
    HostUnreachable,
    /// `ssh` does not know the host key yet: the person accepts it in a terminal themselves.
    HostKeyUnknown,
    /// The host refused the credentials (no key, wrong user).
    AuthFailed,
    /// The Kubernetes credentials (token, cloud login) expired or were refused.
    KubeAuthExpired,
    /// The host answers but has no Docker (no `docker` command, no socket).
    DockerMissing,
    /// The target's kind cannot do this (a remote host has no machine life cycle).
    Unsupported,
}

/// The error of every client call.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct DeskError {
    pub code: ErrorCode,
    /// One sentence for the person, without a trailing period.
    pub message: String,
    /// What to do about it, if anything helps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<String>,
}

/// The one sentence that says how to install Colima. On a Mac it names Homebrew (the Swift app's words); everywhere else it is the
/// Linux sentence, which never names Homebrew. Every page that tells the person to install Colima uses this.
pub fn install_colima_words() -> &'static str {
    if std::env::consts::OS == "macos" {
        INSTALL_COLIMA_MAC
    } else {
        INSTALL_COLIMA_LINUX
    }
}

/// The Mac words: Homebrew.
pub const INSTALL_COLIMA_MAC: &str = "Install it with Homebrew: brew install colima";
/// The Linux words: the distribution's package manager or the project's releases; Colima Desk never installs it.
pub const INSTALL_COLIMA_LINUX: &str =
    "Install Colima with your package manager or from github.com/abiosoft/colima/releases, then check again";

/// The result of every client call.
pub type DeskResult<T> = Result<T, DeskError>;

impl DeskError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            recovery: None,
        }
    }

    pub fn with_recovery(mut self, recovery: impl Into<String>) -> Self {
        self.recovery = Some(recovery.into());
        self
    }

    /// A live client whose adapter has not landed yet.
    pub fn not_built_yet() -> Self {
        Self::new(ErrorCode::NotBuiltYet, "Not built yet")
    }

    pub fn machine_not_found(name: &str) -> Self {
        Self::new(
            ErrorCode::MachineNotFound,
            format!("No machine named {name}"),
        )
        .with_recovery("Choose another machine or create one")
    }

    pub fn machine_not_running(name: &str) -> Self {
        Self::new(
            ErrorCode::MachineNotRunning,
            format!("Machine {name} is not running"),
        )
        .with_recovery("Start the machine first")
    }

    pub fn colima_not_installed() -> Self {
        Self::new(ErrorCode::ColimaNotInstalled, "Colima is not installed")
            .with_recovery(install_colima_words())
    }

    pub fn target_not_found(id: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::TargetNotFound, format!("No connection {id}"))
            .with_recovery("Choose another connection or add one")
    }

    /// "The credentials for gke-prod have expired".
    pub fn kube_auth_expired(context: &str) -> Self {
        Self::new(
            ErrorCode::KubeAuthExpired,
            format!("The credentials for {context} have expired"),
        )
        .with_recovery("Sign in again with your cloud's command, then press Test")
    }

    pub fn unsupported(what: &str, target_name: &str) -> Self {
        Self::new(
            ErrorCode::Unsupported,
            format!("{what} is not available on {target_name}"),
        )
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidInput, message)
    }

    pub fn cancelled(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Cancelled, message)
    }

    /// The text a page shows: the message, then the hint on a second line when there is one.
    pub fn plain_text(&self) -> String {
        match &self.recovery {
            Some(hint) => format!("{}. {hint}", self.message),
            None => self.message.clone(),
        }
    }
}
