// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! An empty (not loading) state: an illustration slot, a title, a line and at most one action. Mac twin: `EmptyState` in
//! `Components/Notice.swift`: 12 between the parts, 4 between title and line, at most 320 wide, 32 padding all round.

use crate::{icon, text_style, Button, ButtonRole, ButtonSize, ThemeExt as _};
use castle_tokens::{color, TextStyle};
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, ElementId, IntoElement, SharedString, Window,
};
use std::rc::Rc;

pub const MAX_WIDTH: f32 = 320.0;
pub const PADDING: f32 = 32.0;
/// The size of the default illustration glyph.
pub const ILLUSTRATION: f32 = 36.0;

#[derive(IntoElement)]
pub struct EmptyState {
    id: ElementId,
    title: SharedString,
    message: Option<SharedString>,
    glyph: &'static str,
    illustration: Option<AnyElement>,
    action: Option<(SharedString, crate::notice::ClickFn)>,
}

impl EmptyState {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            message: None,
            glyph: "sparkles",
            illustration: None,
            action: None,
        }
    }
    pub fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = Some(message.into());
        self
    }
    pub fn glyph(mut self, glyph: &'static str) -> Self {
        self.glyph = glyph;
        self
    }
    pub fn illustration(mut self, el: impl IntoElement) -> Self {
        self.illustration = Some(el.into_any_element());
        self
    }
    pub fn action(
        mut self,
        title: impl Into<SharedString>,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((title.into(), Rc::new(f)));
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let art = self.illustration.unwrap_or_else(|| {
            // `Page.swift:130`: 20 pt medium.
            icon(self.glyph, ILLUSTRATION, theme.color(&color::TEXT3))
                .point(20.0)
                .weight(crate::symbols::Weight::Medium)
                .into_any_element()
        });
        let mut words = div().flex().flex_col().items_center().gap(px(4.0)).child(
            text_style(div(), TextStyle::CalloutSemibold)
                .text_color(theme.color(&color::TEXT))
                .text_center()
                .child(self.title),
        );
        if let Some(m) = self.message {
            words = words.child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT2))
                    .text_center()
                    .child(m),
            );
        }
        let mut col = div()
            .id(self.id.clone())
            .max_w(px(MAX_WIDTH))
            .p(px(PADDING))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.0))
            .child(art)
            .child(words);
        if let Some((title, f)) = self.action {
            col = col.child(
                div().pt(px(4.0)).child(
                    Button::new(
                        ElementId::NamedInteger(format!("{}-action", self.id).into(), 0),
                        ButtonRole::Secondary,
                    )
                    .size(ButtonSize::Regular)
                    .label(title)
                    .on_click(move |e, w, c| f(e, w, c)),
                ),
            );
        }
        col
    }
}
