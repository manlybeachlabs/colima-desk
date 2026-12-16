//! `desk_platform`: The operating system: tray, start at login, notifications, opening links, secrets. The only crate with cfg(target_os).
//!
//! Each module is owned by one v0.3 job (see `docs/backlog/v0.3/plan.md` in the ops repo); add code only in your own module.
//! [`host`] is the one neutral door the app uses (it picks the system's services); [`tray`] holds the tray's data, the same everywhere.

pub mod apple;
pub mod font;
pub mod glass;
pub mod host;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod mac;
pub mod secrets;
pub mod symbols;
pub mod tray;
