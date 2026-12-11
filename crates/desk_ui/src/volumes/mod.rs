// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The volumes page: list, detail (Info, Files), the New Volume sheet (create or import a .tar), delete and prune dialogs. State and
//! reducer live in `desk_state::volumes`; this folder draws them.

mod view;
pub(crate) use view::VolumesView;

use crate::PageEnv;
use gpui::{AnyView, App, AppContext as _, Window};

/// The page's view. Draws the sheet or menu named by `env.state` open (one of [`STATES`]).
pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| view::VolumesView::new(env, window, cx)).into()
}

/// Every test id the page always puts on screen (the registry test checks each one is drawn).
pub const DRIVER_IDS: &[&str] = &[
    "page.volumes",
    "volumes-refresh",
    "volumes-prune",
    "volumes-new",
];

/// The names `castle_render --state <name>` accepts for this page.
pub const STATES: &[&str] = view::STATES;
