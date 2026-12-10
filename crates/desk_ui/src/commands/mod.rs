// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Commands page: copyable terminal commands for the selected target, in groups Docker, Colima and Kubernetes, with where docker
//! commands go now ("Get started"). Twin of `Sources/FeatureCommands`. Platform note (Linux): when Colima is not installed the page says
//! so and offers Check Again; it never installs anything.

mod view;

use crate::PageEnv;
use gpui::{AnyView, App, AppContext as _, Window};

pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| view::CommandsView::new(env, window, cx)).into()
}

pub const DRIVER_IDS: &[&str] = &["page.commands"];

pub const STATES: &[&str] = view::STATES;
