// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The networks page: list, detail (Details, Containers), the New Network sheet, delete and prune dialogs. State and reducer live in
//! `desk_state::networks`; this folder draws them.

mod view;
pub(crate) use view::NetworksView;

use crate::PageEnv;
use gpui::{AnyView, App, AppContext as _, Window};

/// The page's view. Draws the sheet or menu named by `env.state` open (one of [`STATES`]).
pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| view::NetworksView::new(env, window, cx)).into()
}

/// Every test id the page always puts on screen (the registry test checks each one is drawn).
pub const DRIVER_IDS: &[&str] = &[
    "page.networks",
    "networks-refresh",
    "networks-prune",
    "networks-new",
];

/// The names `castle_render --state <name>` accepts for this page.
pub const STATES: &[&str] = view::STATES;
