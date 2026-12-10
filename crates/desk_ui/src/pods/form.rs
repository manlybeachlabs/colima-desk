// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The small widgets only the Kubernetes pages need: a card of label and value rows, a quiet note and a centred state with an icon,
//! a title, a line and up to two buttons.
//!
//! KIT-SWAP: `info_group` and `info_row` are `FormGroup` / `FormRow` of the forms kit (job u5-kit-forms); the coordinator swaps them in.

use castle_kit::{
    icon, test_id::TestIdExt as _, text_style, Button, ButtonRole, ButtonSize, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, ElementId, IntoElement, SharedString, Window,
};
use std::rc::Rc;

/// A card of rows (`FormGroup`): radius 14, the card fill, a hairline.
pub fn info_group(title: Option<&str>, rows: Vec<AnyElement>, cx: &App) -> gpui::Div {
    let theme = cx.theme();
    let mut group = div().flex().flex_col().gap(px(metrics::S4));
    if let Some(title) = title {
        group = group.child(
            div().pl(px(metrics::S4)).child(
                text_style(div(), TextStyle::CaptionSemibold)
                    .text_color(theme.color(&color::TEXT2))
                    .child(title.to_string()),
            ),
        );
    }
    group.child(
        div()
            .w_full()
            .rounded(px(metrics::RADIUS_CARD))
            .bg(theme.color(&color::CARD))
            .border(px(0.5))
            .border_color(theme.color(&color::SEP))
            .flex()
            .flex_col()
            .children(rows),
    )
}

/// One row of a group: the label at the start, the value at the end; a hairline under it unless it is the last.
pub fn info_row(
    label: impl Into<SharedString>,
    detail: Option<SharedString>,
    value: impl IntoElement,
    divider: bool,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    div()
        .w_full()
        .px(px(14.0))
        .py(px(10.0))
        .min_h(px(40.0))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .when(divider, |d| {
            d.border_b(px(0.5)).border_color(theme.color(&color::SEP))
        })
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT))
                        .child(label.into()),
                )
                .children(detail.map(|d| {
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT2))
                        .child(d)
                })),
        )
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_row()
                .justify_end()
                .items_center()
                .gap(px(8.0))
                .text_color(theme.color(&color::TEXT2))
                .child(value),
        )
        .into_any_element()
}

/// A value in the quiet ink, cut with an ellipsis in the middle of a long word (names, nodes).
pub fn value_text(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    text_style(div(), TextStyle::Body)
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_color(theme.color(&color::TEXT2))
        .child(text.into())
        .into_any_element()
}

/// A calm line, centred in what is left (the Stats and Terminal notes).
pub fn quiet_note(text: impl Into<SharedString>, id: &'static str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(px(metrics::S24))
        .child(
            text_style(div(), TextStyle::Body)
                .max_w(px(420.0))
                .text_center()
                .text_color(theme.color(&color::TEXT2))
                .child(text.into()),
        )
        .test_id(id)
        .into_any_element()
}

type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// One button of a centred state.
pub struct StateButton {
    pub id: &'static str,
    pub label: SharedString,
    pub role: ButtonRole,
    pub size: ButtonSize,
    pub on_click: Click,
}

impl StateButton {
    pub fn new(
        id: &'static str,
        label: impl Into<SharedString>,
        role: ButtonRole,
        size: ButtonSize,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            role,
            size,
            on_click: Rc::new(f),
        }
    }
}

/// Everything a centred page state says: an icon, a title, a line, an optional second line (the words under Details) and buttons.
pub struct CentredState {
    pub id: &'static str,
    pub glyph: &'static str,
    pub title: SharedString,
    pub line: Option<SharedString>,
    pub caption: Option<SharedString>,
    pub error: Option<SharedString>,
    pub buttons: Vec<StateButton>,
}

impl CentredState {
    pub fn new(id: &'static str, glyph: &'static str, title: impl Into<SharedString>) -> Self {
        Self {
            id,
            glyph,
            title: title.into(),
            line: None,
            caption: None,
            error: None,
            buttons: vec![],
        }
    }
    pub fn line(mut self, line: impl Into<SharedString>) -> Self {
        self.line = Some(line.into());
        self
    }
    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
        self
    }
    pub fn error(mut self, error: impl Into<SharedString>) -> Self {
        self.error = Some(error.into());
        self
    }
    pub fn button(mut self, button: StateButton) -> Self {
        self.buttons.push(button);
        self
    }

    pub fn build(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme();
        let id = self.id;
        let mut col = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(metrics::S12))
            .p(px(metrics::size::PAGE_MARGIN))
            .child(icon(self.glyph, 40.0, theme.color(&color::TEXT3)))
            .child(
                text_style(div(), TextStyle::Title)
                    .text_color(theme.color(&color::TEXT))
                    .text_center()
                    .child(self.title.clone())
                    .test_id(format!("{id}.title"))
                    .text(self.title),
            );
        if let Some(line) = self.line {
            col = col.child(
                text_style(div(), TextStyle::Body)
                    .max_w(px(440.0))
                    .text_center()
                    .text_color(theme.color(&color::TEXT2))
                    .child(line.clone())
                    .test_id(format!("{id}.line"))
                    .text(line),
            );
        }
        if let Some(error) = self.error {
            col = col.child(
                text_style(div(), TextStyle::Body)
                    .max_w(px(440.0))
                    .text_center()
                    .text_color(theme.color(&color::RED_INK))
                    .child(error.clone())
                    .test_id(format!("{id}.error"))
                    .text(error),
            );
        }
        if let Some(caption) = self.caption {
            col = col.child(
                text_style(div(), TextStyle::Caption)
                    .max_w(px(440.0))
                    .text_center()
                    .text_color(theme.color(&color::TEXT3))
                    .child(caption),
            );
        }
        for (i, b) in self.buttons.into_iter().enumerate() {
            let click = b.on_click.clone();
            let button = Button::new(ElementId::from(b.id), b.role)
                .size(b.size)
                .label(b.label.clone())
                .on_click(move |e, w, c| click(e, w, c))
                .build(window, cx)
                .test_id(b.id)
                .text(b.label);
            col = col.child(div().when(i == 0, |d| d.mt(px(4.0))).child(button));
        }
        col.test_id(id).into_any_element()
    }
}
