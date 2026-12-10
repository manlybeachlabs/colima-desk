// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The connections page. A placeholder until its page job: replace `view` and fill `DRIVER_IDS` and `STATES`. Keep the three names, their
//! types and `mod.rs` as the entry point (see `crates/desk_ui/src/pages.rs`); add your own files in this folder.

use crate::{placeholder, PageEnv, PageId};
use gpui::{AnyView, App, Window};

/// The page's view. Draws the sheet or menu named by `env.state` open (one of [`STATES`]).
pub fn view(env: &PageEnv, _window: &mut Window, cx: &mut App) -> AnyView {
    placeholder::view(PageId::Connections, env, cx)
}

/// Every test id the page puts on screen (the registry test checks each one is drawn).
pub const DRIVER_IDS: &[&str] = &["page.connections"];

/// The names `castle_render --state <name>` accepts for this page.
pub const STATES: &[&str] = &[];
