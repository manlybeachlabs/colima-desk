// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Connections page and the Add connection sheet (`docs/spec-connections.md`, CON-T1).
//!
//! * `view.rs` is the page: the list in sections, the filter, the detail pane and the Remove and Edit sheets.
//! * `sheet.rs` is the Add connection sheet with its three tabs.
//! * `seed.rs` builds the named states (`--state`) by running real actions on the fake world.

mod seed;
mod sheet;
mod view;

use crate::PageEnv;
use gpui::{AnyView, App, Window};

/// The page's view. Draws the sheet or menu named by `env.state` open (one of [`STATES`]).
pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    view::build(env, window, cx)
}

/// Every test id the page puts on screen (the registry test checks each one is drawn).
pub const DRIVER_IDS: &[&str] = &[
    "page.connections",
    "connections.add",
    "connections.refresh",
    "connections.filter",
    "connections.tag.all",
    "connections.list",
    "connections.detail",
    "connections.detail.edit",
    "connections.detail.test",
    "connections.detail.remove",
    "connections.empty.add",
    "connections.retry",
    "connections.sheet.cancel",
    "connections.sheet.tab.ssh",
    "connections.sheet.tab.kubernetes",
    "connections.sheet.tab.import",
    "connections.sheet.add",
    "connections.sheet.test",
    "connections.sheet.terminal",
    "connections.sheet.typed",
    "connections.sheet.socket",
    "connections.alert.remove",
    "connections.alert.cancel",
    "connections.edit.name",
    "connections.edit.tags",
    "connections.edit.save",
    "connections.edit.cancel",
];

/// The names `castle_render --state <name>` accepts for this page.
pub const STATES: &[&str] = seed::STATES;
