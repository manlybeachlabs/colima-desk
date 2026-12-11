// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The containers page: the grouped list, the actions, the detail pane with its tab bar and the Info tab, and the New Container sheet
//! (spec `docs/spec-containers-list.md`, `docs/spec-containers-new.md`). State and reducer: `desk_state::containers`.

mod detail;
mod list;
mod menu;
mod page;
mod screens;
mod sheets;
pub mod tabs;
mod tile;

pub(crate) use page::ContainersView;

use crate::PageEnv;
use gpui::{AnyView, App, AppContext as _, Window};

/// The page's view. Draws the sheet or menu named by `env.state` open (one of [`STATES`]).
pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    let env = env.clone();
    cx.new(|cx| page::ContainersView::new(env, window, cx))
        .into()
}

/// Every test id the page puts on screen (the registry test checks each one is drawn).
pub const DRIVER_IDS: &[&str] = &["page.containers"];

/// The names `castle_render --state <name>` accepts for this page.
pub const STATES: &[&str] = &[
    // The Swift surfaces of `refs/swift-0.2.3/index.json` (`containers.<name>`), by the same names.
    "list",
    "running",
    "busy-row",
    "collapsed",
    "many",
    "hover",
    "group-hover",
    "long-names",
    "sorted-created",
    "stopped-by-status",
    "inactive-none-active",
    "inactive-project",
    "delete-confirm",
    "multi-delete-confirm",
    "empty-migrate",
    "empty-not-target",
    "engine-off.none",
    "engine-off.stopped",
    "engine-off.starting",
    "engine-off.docker-starting",
    "engine-off.failed",
    "machine-stopped",
    "machine-stopping",
    "machines-error",
    "no-colima",
    "no-machine",
    "error",
    // The page's own.
    "loading",
    "no-target",
    "empty",
    "unreachable",
    "selected",
    "project-selected",
    "multi",
    "search",
    "search-none",
    "inactive-open",
    "removed",
    "toast",
    "menu-row",
    "menu-project",
    "menu-filter",
    "confirm-remove",
    "confirm-remove-many",
    "new-sheet",
    "new-filled",
    "new-name-taken",
    // The sheet closed, its work a row above the list: running (pulling, then starting), failed, created but not started, done.
    "new-job-pulling",
    "new-job-creating",
    "new-job-failed",
    "new-job-start-failed",
    "new-job-done",
    // The tabs' own (`tabs::STATES`; a test keeps the two lists equal).
    "tab-logs",
    "logs-following",
    "logs-paused",
    "logs-search",
    "logs-search-none",
    "logs-no-timestamps",
    "logs-no-wrap",
    "logs-text-bigger",
    "logs-colours",
    "logs-colours-stripped",
    "logs-empty",
    "logs-connecting",
    "logs-ended",
    "logs-error",
    "logs-long-lines",
    "logs-many-rows",
    "logs-selected",
    "logs-toast",
    "terminal-shell",
    "terminal-connecting",
    "terminal-exited",
    "terminal-failed",
    "terminal-not-running",
    "terminal-big-text",
    "terminal-long-line",
    "terminal-many-rows",
    "stats-live",
    "stats-loading",
    "stats-paused",
    "stats-not-running",
    "stats-error",
    "stats-long-name",
    "files-list",
    "files-folder",
    "files-deep-path",
    "files-empty",
    "files-error",
    "files-loading",
    "files-long-names",
    "files-many-rows",
    "files-preview-text",
    "files-preview-binary",
    "files-preview-link",
    "files-preview-truncated",
    "files-menu",
    "files-toast",
];

#[cfg(test)]
mod tab_states {
    #[test]
    fn s20_states_list_holds_every_tab_state() {
        for (n, _) in super::tabs::STATES {
            assert!(super::STATES.contains(n), "{n}");
        }
    }
}
