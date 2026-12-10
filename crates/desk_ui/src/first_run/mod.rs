// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The first run on Linux: finds the engines this computer already has (Docker, rootless Docker, Podman, Colima), lists each with its
//! state, and asks which to use, or to add a remote host. It never installs anything and never starts an engine.
//! Platform note: the Swift first run (Mac) installs Colima, a machine and the Docker context in steps; this page replaces those steps.

mod view;

use crate::PageEnv;
use gpui::{AnyView, App, AppContext as _, Window};

pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| view::FirstRunView::new(env, window, cx)).into()
}

pub const DRIVER_IDS: &[&str] = &["page.first_run"];

pub const STATES: &[&str] = view::STATES;
