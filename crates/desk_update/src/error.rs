//! The one error of the updater: a code, one plain sentence without a trailing period, and a hint.
//!
//! The same three parts as `desk_model::DeskError` (the layering check lets `desk_update` depend on no crate of ours, so it cannot use that
//! type): the app converts with `DeskError::new(code, message).with_recovery(hint)`; `UpdateErrorCode::as_str` gives the kebab-case word
//! of the matching `desk_model::ErrorCode`.

use serde::{Deserialize, Serialize};

/// What went wrong, as one of the words of `desk_model::ErrorCode` (the subset the updater uses).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateErrorCode {
    /// This copy does not update itself (not installed through Velopack, no key, a test copy on the public feed).
    Unsupported,
    /// The feed address is not acceptable.
    InvalidInput,
    /// The update server does not answer.
    HostUnreachable,
    /// A step of the update failed (a damaged package, a bad signature, a failed apply).
    CommandFailed,
    /// Nothing is ready to install.
    NotBuiltYet,
    Unknown,
}

impl UpdateErrorCode {
    /// The kebab-case word of the matching `desk_model::ErrorCode`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::InvalidInput => "invalid-input",
            Self::HostUnreachable => "host-unreachable",
            Self::CommandFailed => "command-failed",
            Self::NotBuiltYet => "not-built-yet",
            Self::Unknown => "unknown",
        }
    }
}

/// The error of every `Updates` call.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct UpdateError {
    pub code: UpdateErrorCode,
    /// One sentence for the person, without a trailing period.
    pub message: String,
    /// What to do about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<String>,
}

pub type UpdateResult<T> = Result<T, UpdateError>;

impl UpdateError {
    pub fn new(code: UpdateErrorCode, message: impl Into<String>) -> Self {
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

    /// "Updates are off": the copy cannot update; `reason` is the sentence of `UpdateStatus::reason`.
    pub fn updates_off(reason: &str) -> Self {
        Self::new(UpdateErrorCode::Unsupported, reason.trim_end_matches('.'))
            .with_recovery("Download the latest Colima Desk from its website")
    }

    pub fn not_ready() -> Self {
        Self::new(
            UpdateErrorCode::NotBuiltYet,
            "No update is ready to install",
        )
        .with_recovery("Check for updates first")
    }

    pub fn bad_feed_address(why: &str) -> Self {
        Self::new(UpdateErrorCode::InvalidInput, why)
            .with_recovery("Use an https address, or leave the field empty for the default")
    }

    pub fn unreachable() -> Self {
        Self::new(
            UpdateErrorCode::HostUnreachable,
            "Could not reach the update server",
        )
        .with_recovery("Check your connection and try again")
    }

    pub fn feed_missing() -> Self {
        Self::new(
            UpdateErrorCode::HostUnreachable,
            "The update server has no update list for this channel",
        )
        .with_recovery("Try again later, or choose another update channel")
    }

    pub fn unverified() -> Self {
        Self::new(
            UpdateErrorCode::CommandFailed,
            "The update could not be verified",
        )
        .with_recovery("It was not installed. Try again later or download Colima Desk again")
    }

    pub fn damaged() -> Self {
        Self::new(
            UpdateErrorCode::CommandFailed,
            "The downloaded update is damaged",
        )
        .with_recovery("It was deleted and not installed. Check for updates to download it again")
    }

    pub fn disk_full() -> Self {
        Self::new(
            UpdateErrorCode::CommandFailed,
            "There is not enough free space to download the update",
        )
        .with_recovery("Free some space and try again")
    }

    pub fn apply_failed() -> Self {
        Self::new(UpdateErrorCode::CommandFailed, "The update could not be installed")
            .with_recovery("Colima Desk keeps running as it was. Try again, or download the new version from the website")
    }

    pub fn other(detail: &str) -> Self {
        Self::new(
            UpdateErrorCode::Unknown,
            format!("The update failed: {}", detail.trim().trim_end_matches('.')),
        )
        .with_recovery("Try again later")
    }
}
