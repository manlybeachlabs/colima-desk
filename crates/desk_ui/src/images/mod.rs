// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The images page: list, detail (Info, Terminal, Files), Pull and Import sheets, delete and prune dialogs. State and reducer live
//! in `desk_state::images`; this folder draws them.

pub(crate) mod shared;
mod view;
pub(crate) use view::files_tab;
pub(crate) use view::ImagesView;

use crate::PageEnv;
use gpui::{AnyView, App, AppContext as _, Window};

/// The page's view. Draws the sheet or menu named by `env.state` open (one of [`STATES`]).
pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| view::ImagesView::new(env, window, cx)).into()
}

/// Every test id the page always puts on screen (the registry test checks each one is drawn).
pub const DRIVER_IDS: &[&str] = &[
    "page.images",
    "images-refresh",
    "images-prune",
    "images-import",
    "images-pull",
];

/// The names `castle_render --state <name>` accepts for this page.
pub const STATES: &[&str] = view::STATES;
