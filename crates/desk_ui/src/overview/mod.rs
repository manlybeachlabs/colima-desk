// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Overview page (docs/spec-connections-ia.md ia-S45 to S61): the first page of every connection window. State and reducer in
//! `desk_state::overview`; the sign-in card's in `desk_state::sign_in`.
//!
//! Ids: `page.overview`, `overview.headline`, `overview.facts`, `overview.machine`, `overview.start`, `overview.stop`,
//! `overview.refresh`, `overview.docker`, `overview.use-docker`, `overview.counts`, `overview.count.<kind>`, `overview.running`,
//! `overview.running.<slug of the name>`, `overview.migrate`, `overview.migrate.open`, `overview.migrate.dismiss`, `overview.sign-in`,
//! `overview.sign-in.start`, `overview.sign-in.cancel`, `overview.empty`, `overview.new-machine`.

mod health;
mod view;

use crate::PageEnv;
use gpui::{AnyView, App, AppContext as _, Window};

pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| view::OverviewView::new(env, window, cx)).into()
}

pub const DRIVER_IDS: &[&str] = &["page.overview", "overview.headline", "overview.counts"];

pub const STATES: &[&str] = &[];
