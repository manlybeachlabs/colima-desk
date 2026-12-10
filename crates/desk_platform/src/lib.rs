//! `desk_platform`: The operating system: tray, start at login, notifications, opening links, secrets. The only crate with cfg(target_os).
//!
//! Each module is owned by one v0.3 job (see `docs/backlog/v0.3/plan.md` in the ops repo); add code only in your own module.

#[cfg(target_os = "linux")]
pub mod linux;
pub mod secrets;
