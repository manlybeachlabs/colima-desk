// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The About page (D-041): Colima Desk first (icon, version, what it is, links), Made by Manly Beach Labs, then Colima in plain words
//! with what is installed. Twin of `Sources/FeatureAbout`. Platform notes (Linux): "desktop app" for "Mac app", QEMU named beside the
//! Mac engines, the system line of the copied version info is the Linux release.

mod view;

use crate::PageEnv;
use gpui::{AnyView, App, AppContext as _, Window};

pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| view::AboutView::new(env, window, cx)).into()
}

pub const DRIVER_IDS: &[&str] = &["page.about"];

pub const STATES: &[&str] = view::STATES;
