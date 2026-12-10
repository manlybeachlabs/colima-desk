// Colima Desk's own: written for castle_kit (MIT).
//! The grouped card of a sheet (`FormCard`, docs/contracts/sheets.md): radius 12, the sheet card fill, hairlines between rows, an optional
//! title above it; and the sheet's own row (`SheetFormRow`): label at the left, control at the right, 38 pt high (36 for a switch row), an
//! optional grey help line under it.

use crate::{text_style, ThemeExt as _};
use castle_tokens::{color, metrics::size, TextStyle};
use gpui::{
    div, prelude::*, px, AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString,
    Window,
};

/// The height of a field row and of a switch row in a sheet card.
pub const FIELD_HEIGHT: f32 = 38.0;
pub const SWITCH_HEIGHT: f32 = 36.0;
pub const CARD_RADIUS: f32 = 12.0;

/// A card of rows. `FormCard::new().title("Resources").child(row).child(row)`; rows draw their own hairline (`SheetRow::divider`).
#[derive(IntoElement)]
pub struct FormCard {
    title: Option<SharedString>,
    rows: Vec<AnyElement>,
}

impl FormCard {
    pub fn new() -> Self {
        Self {
            title: None,
            rows: Vec::new(),
        }
    }
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }
}

impl Default for FormCard {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for FormCard {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.rows.extend(elements);
    }
}

impl RenderOnce for FormCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let hair = crate::pixel::current_hairline();
        let mut col = div().flex().flex_col().gap(px(4.0)).w_full();
        if let Some(t) = self.title {
            col = col.child(
                text_style(div(), TextStyle::BodyMedium)
                    .pt(px(8.0))
                    .text_color(theme.color(&color::TEXT))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(t),
            );
        }
        col.child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .overflow_hidden()
                .rounded(px(CARD_RADIUS))
                .bg(theme.color(&color::SHEET_CARD))
                .border(px(hair))
                .border_color(theme.color(&color::SEP))
                .children(self.rows),
        )
    }
}

/// A row of a sheet card.
pub struct SheetRow {
    label: SharedString,
    help: Option<SharedString>,
    divider: bool,
    height: f32,
    control: Option<AnyElement>,
}

impl SheetRow {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            help: None,
            divider: true,
            height: FIELD_HEIGHT,
            control: None,
        }
    }
    pub fn help(mut self, help: impl Into<SharedString>) -> Self {
        self.help = Some(help.into());
        self
    }
    pub fn divider(mut self, on: bool) -> Self {
        self.divider = on;
        self
    }
    /// 36 pt instead of 38 for a row that holds a switch.
    pub fn switch_height(mut self) -> Self {
        self.height = SWITCH_HEIGHT;
        self
    }
    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }
    pub fn build(self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let mut col = div().flex().flex_col().w_full();
        if self.divider {
            col = col.child(
                div()
                    .h(px(crate::pixel::current_hairline()))
                    .ml(px(size::GROUP_PADDING))
                    .bg(theme.color(&color::SEP)),
            );
        }
        col = col.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .px(px(12.0))
                .min_h(px(self.height))
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT))
                        .whitespace_nowrap()
                        .child(self.label),
                )
                .child(div().flex_1().min_w(px(8.0)))
                .children(self.control.map(|c| div().flex_none().child(c))),
        );
        if let Some(h) = self.help {
            col = col.child(
                text_style(div(), TextStyle::Caption)
                    .px(px(12.0))
                    .pb(px(8.0))
                    .text_color(theme.color(&color::TEXT2))
                    .child(h),
            );
        }
        col.into_any_element()
    }
}
