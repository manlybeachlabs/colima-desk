// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The settings page: the Settings window's content (a pane sidebar, the pane's name over the pane). Twin of `Sources/FeatureSettings`.
//! The panes are General (startup, quitting, look, updates), Colima (the program, the machine shown, refresh) and Docker (where docker
//! commands go). Every change applies at once and is saved through the `Settings` client.
//!
//! Platform notes (Linux): launch at login writes an autostart entry; the menu bar icon is the tray icon; the Colima install hint stays
//! Homebrew's (it works on Linux too). Settings draws in the main window's content, as the shell has one window; its own OS window is
//! the shell's to open (see the report).

pub mod ui;
mod view;

use crate::PageEnv;
use gpui::{AnyView, App, AppContext as _, Window};

/// The page's view. Draws the sheet or menu named by `env.state` open (one of [`STATES`]).
pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| view::SettingsView::new(env, window, cx)).into()
}

/// Every test id the page puts on screen (the registry test checks each one is drawn).
pub const DRIVER_IDS: &[&str] = &["page.settings"];

/// The names `castle_render --state <name>` accepts for this page.
pub const STATES: &[&str] = view::STATES;
