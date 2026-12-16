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

/// The version the app is: what `Scripts/package-linux.sh --version` built it as (`COLIMA_DESK_VERSION`, for example `0.3.0-beta.3`), else
/// the package's own (`CARGO_PKG_VERSION`). The About page, Settings and the updater read it here, so they never disagree (the explore
/// test of beta.3 found "Colima Desk 0.3.0 (1)" in a 0.3.0-beta.3 package: E6).
pub fn app_version() -> &'static str {
    match option_env!("COLIMA_DESK_VERSION") {
        Some(v) if !v.trim().is_empty() => v,
        _ => env!("CARGO_PKG_VERSION"),
    }
}

/// The build the app was made from: what the packaging scripts set (`COLIMA_DESK_BUILD`, the commit's short id), `None` for a build
/// on a developer's machine. The About page shows it after the version (old-3: "Version 0.3.0 (build 94e1a32)").
pub fn app_build() -> Option<&'static str> {
    option_env!("COLIMA_DESK_BUILD").filter(|b| !b.trim().is_empty())
}

pub const DRIVER_IDS: &[&str] = &["page.about"];

pub const STATES: &[&str] = view::STATES;
