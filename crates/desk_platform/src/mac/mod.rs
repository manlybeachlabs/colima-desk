// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Mac's own services, through AppKit with `objc2`: the menu bar item ([`tray`]) and the Dock presence ([`dock`]).
//! One small module and no Swift in the build: the bridge of D-050 stays for what only Swift's APIs give (Keychain, notifications).

pub mod dock;
pub mod glass;
pub mod symbols;
pub mod tray;
