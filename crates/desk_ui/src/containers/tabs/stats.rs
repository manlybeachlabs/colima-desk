// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Stats tab. A placeholder: job u7-containers-tabs replaces the body of `view` and keeps its signature.

use super::TabContext;
use gpui::{AnyView, App, Window};

pub fn view(ctx: TabContext, _window: &mut Window, cx: &mut App) -> AnyView {
    super::placeholder("Stats", "containers.stats.placeholder", &ctx, cx)
}
