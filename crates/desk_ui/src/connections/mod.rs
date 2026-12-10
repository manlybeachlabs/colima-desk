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

/// The ids the page draws in its first frame, before the list has come (the registry test draws each page once, without waiting). The
/// rest are checked by `tests/connections.rs` (`connections_s29_ids_are_drawn`, every state).
pub const DRIVER_IDS: &[&str] = &["page.connections", "connections.loading"];

/// The names `castle_render --state <name>` accepts for this page.
pub const STATES: &[&str] = seed::STATES;
