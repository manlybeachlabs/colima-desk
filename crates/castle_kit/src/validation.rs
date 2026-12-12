// Colima Desk's own: written for castle_kit (MIT).
//! The line under a field: a one-sentence problem (orange, with a warning triangle) or a hint (grey). Swift twin: `ValidationMessage`
//! (`Forms/FormRows.swift:33-47`): caption, `orangeInk` for a problem and `text2` for a hint, 4 pt from the field's edge.

use crate::{icon, text_style, Theme};
use castle_tokens::{color, icon as icon_size, metrics::S4, TextStyle};
use gpui::{div, prelude::*, px, Div, SharedString};

/// A problem with the field (orange, with a triangle in front).
pub fn problem(text: impl Into<SharedString>, theme: &Theme) -> Div {
    let ink = theme.color(&color::ORANGE_INK);
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(S4))
        .px(px(S4))
        .child(
            div()
                .h(px(14.0))
                .flex_none()
                .flex()
                .items_center()
                .child(icon("triangle-alert-fill", icon_size::SMALL, ink).point(11.0)),
        )
        .child(
            text_style(div(), TextStyle::Caption)
                .text_color(ink)
                .child(text.into()),
        )
}

/// A hint (grey, no triangle).
pub fn hint(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div().px(px(S4)).child(
        text_style(div(), TextStyle::Caption)
            .text_color(theme.color(&color::TEXT2))
            .child(text.into()),
    )
}

/// The label above a field: caption semibold in `text2`, 4 pt in (`LabelledField`, `Forms/FormRows.swift:63`).
pub fn field_label(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div().pl(px(S4)).child(
        text_style(div(), TextStyle::CaptionSemibold)
            .text_color(theme.color(&color::TEXT2))
            .child(text.into()),
    )
}
