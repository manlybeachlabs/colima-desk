// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Mac's own services, through AppKit with `objc2`: the menu bar item ([`tray`]), the Dock presence ([`dock`]), start at login
//! ([`login`], `SMAppService`) and notifications ([`notify`], `UNUserNotificationCenter`). No Swift in the build. The Keychain is not
//! needed yet: no secret is stored anywhere the person can reach (the store only deletes a removed connection's keys).

pub mod dock;
pub mod glass;
pub mod login;
pub mod notify;
pub mod symbols;
pub mod tray;
pub mod version;

pub use version::macos_major;
