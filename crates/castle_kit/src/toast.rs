// Colima Desk's own: written for castle_kit (MIT).
//! The toast at the foot of the page: a capsule with one line (`ToastOverlay`, `Page.swift:70-83`): body text, 16 pt at the sides,
//! 8 above and below, the card fill with a hairline ring. It fades in on `easeOut(0.15)`.

use crate::{text_style, Theme};
use castle_tokens::{
    color,
    metrics::{S16, S8},
    TextStyle,
};
use gpui::{div, prelude::*, px, Div, SharedString};

pub fn toast(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .px(px(S16))
        .py(px(S8))
        .flex_none()
        .rounded_full()
        .bg(theme.color(&color::CARD))
        .border(px(castle_tokens::size::HAIRLINE.max(1.0)))
        .border_color(theme.color(&color::SEP))
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT))
                .whitespace_nowrap()
                .child(text.into()),
        )
}
