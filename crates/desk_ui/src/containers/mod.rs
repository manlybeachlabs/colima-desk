// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The containers page: the grouped list, the actions, the detail pane with its tab bar and the Info tab, and the New Container sheet
//! (spec `docs/spec-containers-list.md`, `docs/spec-containers-new.md`). State and reducer: `desk_state::containers`.

mod detail;
mod list;
mod page;
mod sheets;
pub mod tabs;
mod tile;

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
    "new-pulling",
    "new-name-taken",
    "new-failed",
    "new-start-failed",
];
