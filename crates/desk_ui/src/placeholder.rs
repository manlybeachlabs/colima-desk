// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The placeholder every page starts with: its title, the summary of the world and "Coming in the demo", in Castle tokens.
//! A page job replaces its `view` and stops calling this.

use crate::{PageEnv, PageId};
use castle_kit::{test_id::TestIdExt as _, text_style, ThemeExt as _};
use castle_tokens::{color, metrics, TextStyle};
use gpui::{div, prelude::*, px, AnyView, App, Context, IntoElement, Render, Window};

pub struct Placeholder {
    page: PageId,
    env: PageEnv,
}

impl Placeholder {
    pub fn new(page: PageId, env: &PageEnv) -> Self {
        Self {
            page,
            env: env.clone(),
        }
    }
}

/// The whole of a placeholder page's `view`.
pub fn view(page: PageId, env: &PageEnv, cx: &mut App) -> AnyView {
    cx.new(|_| Placeholder::new(page, env)).into()
}

impl Render for Placeholder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let target = self
            .env
            .target
            .as_ref()
            .map(|t| t.as_str().to_string())
            .unwrap_or_else(|| "no target".to_string());
        div()
            .size_full()
            .bg(theme.color(&color::PAGE))
            .p(px(metrics::size::PAGE_MARGIN))
            .flex()
            .flex_col()
            .gap(px(metrics::S8))
            .child(
                text_style(div(), TextStyle::Title)
                    .text_color(theme.color(&color::TEXT))
                    .child(self.page.title()),
            )
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT2))
                    .child(self.env.world.summary.clone()),
            )
            .child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::TEXT3))
                    .child(format!("Showing {target}")),
            )
            .child(
                text_style(div(), TextStyle::Callout)
                    .text_color(theme.color(&color::TEXT3))
                    .mt(px(metrics::S16))
                    .child("Coming in the demo"),
            )
            .test_id(format!("page.{}", self.page.id()))
            .text(self.page.title())
    }
}
