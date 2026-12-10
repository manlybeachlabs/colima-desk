// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The placeholder sidebar: the pages in their groups; each item has the id `sidebar.<page>`.

use super::Shell;
use crate::{Group, PageId};
use castle_kit::{icon, test_id::TestIdExt as _, text_style, ThemeExt as _};
use castle_tokens::{color, metrics, TextStyle};
use gpui::{div, prelude::*, px, AnyElement, Context, Window};

pub const WIDTH: f32 = 220.0;

pub fn render(current: PageId, _window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let theme = cx.theme();
    let mut column = div()
        .w(px(WIDTH))
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(metrics::S4))
        .p(px(metrics::S12))
        .bg(theme.color(&color::SIDEBAR))
        .border_r(px(metrics::size::HAIRLINE))
        .border_color(theme.color(&color::SEP));
    for group in Group::ALL {
        column = column.child(
            text_style(div(), TextStyle::CaptionSemibold)
                .px(px(metrics::S8))
                .pt(px(metrics::S12))
                .pb(px(metrics::S4))
                .text_color(theme.color(&color::TEXT3))
                .child(group.title()),
        );
        for page in PageId::in_group(group) {
            let selected = page == current;
            let id = format!("sidebar.{}", page.id());
            column = column.child(
                div()
                    .id(id.clone())
                    .h(px(metrics::size::SIDEBAR_ROW))
                    .px(px(metrics::S8))
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .rounded(px(metrics::RADIUS_CONTROL))
                    .when(selected, |d| d.bg(theme.color(&color::LIST_SELECTED)))
                    .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
                    .cursor_pointer()
                    .child(icon(page.icon(), 16.0, theme.color(&color::TEXT2)))
                    .child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT))
                            .child(page.title()),
                    )
                    .on_click(cx.listener(move |shell, _, window, cx| shell.show(page, window, cx)))
                    .test_id(id)
                    .text(page.title()),
            );
        }
    }
    column.into_any_element()
}
