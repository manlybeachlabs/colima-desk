// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Connections page and the Add connection sheet (`docs/spec-connections.md`, CON-T1).
//!
//! * `view.rs` is the page: the list in sections, the filter, the detail pane and the Remove and Edit sheets.
//! * `sheet.rs` is the Add connection sheet with its three tabs.
//! * `seed.rs` builds the named states (`--state`) by running real actions on the fake world.

mod fleet;
mod menus;
mod seed;
mod sheet;
mod view;

pub use fleet::set_notifier;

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
pub const STATES: &[&str] = &[
    "loading",
    "empty",
    "error",
    "unreachable",
    "token-expired",
    "no-match",
    "sort-status",
    "sort-used",
    "group-kind",
    "group-none",
    "chip-unreachable",
    "chip-ci",
    "search",
    "select-nas",
    "select-prod-db",
    "menu-more",
    "menu-group",
    "menu-sort",
    "copied",
    "terminal",
    "edit-hand",
    "edit-config",
    "edit-tls",
    "duplicate",
    "duplicate-same",
    "remove-many",
    "remove-many-prod",
    "select-several",
    "add-ssh-ticked",
    "add-ssh-ticked-tested",
    "add-ssh-filter",
    "tag-prod",
    "banner",
    "remove-confirm",
    "edit",
    "add-ssh",
    "add-ssh-picked",
    "add-ssh-typed",
    "add-ssh-bad-address",
    "add-ssh-tested",
    "add-ssh-host-key",
    "add-ssh-terminal",
    "add-ssh-auth",
    "add-ssh-no-docker",
    "add-ssh-timeout",
    "add-ssh-added",
    "add-kube",
    "add-kube-tested",
    "add-kube-expired",
    "add-kube-bad-file",
    "add-import",
    "add-import-none",
    // The fleet states (`fleet/seed.rs`).
    "fleet-select",
    "fleet-run-prune",
    "fleet-run-pull",
    "fleet-run-restart",
    "fleet-prod-ask",
    "fleet-progress",
    "fleet-failed",
    "fleet-done",
    "fleet-cancelled",
    "fleet-details",
    "fleet-banner-down",
    "fleet-banner-back",
];
