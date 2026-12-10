// Colima Desk's own: written for castle_kit (MIT).
//! A folder shown with its middle cut, and Choose… that asks the app for a folder (`PathPickerRow`, `design-forms-S07`). An empty path shows the
//! placeholder in `text3`. The app opens the platform's folder dialog in `on_choose` (the kit asks, the page answers with `path`). Ids: `<id>-path`,
//! `<id>-choose`.

use super::{math, row::FormRow, OnPress};
use crate::{test_id::TestIdExt as _, text_style, Button, ButtonRole, ButtonSize, ThemeExt as _};
use castle_tokens::{color, TextStyle};
use gpui::{div, prelude::*, px, AnyElement, App, ElementId, SharedString, Window};
use std::rc::Rc;

pub struct PathRow {
    id: SharedString,
    term: SharedString,
    help: Option<SharedString>,
    path: SharedString,
    placeholder: SharedString,
    limit: usize,
    divider: bool,
    disabled: bool,
    on_choose: Option<OnPress>,
}

impl PathRow {
    pub fn new(
        id: impl Into<SharedString>,
        term: impl Into<SharedString>,
        path: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            term: term.into(),
            help: None,
            path: path.into(),
            placeholder: "Not chosen".into(),
            limit: math::PATH_LIMIT,
            divider: true,
            disabled: false,
            on_choose: None,
        }
    }
    pub fn placeholder(mut self, p: impl Into<SharedString>) -> Self {
        self.placeholder = p.into();
        self
    }
    /// How many characters of the path show before its middle is cut.
    pub fn limit(mut self, chars: usize) -> Self {
        self.limit = chars;
        self
    }
    pub fn help(mut self, help: impl Into<SharedString>) -> Self {
        self.help = Some(help.into());
        self
    }
    pub fn divider(mut self, on: bool) -> Self {
        self.divider = on;
        self
    }
    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }
    pub fn on_choose(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_choose = Some(Rc::new(f));
        self
    }

    /// What the row shows for the path: the placeholder, the path, or the path with its middle cut.
    pub fn shown(&self) -> String {
        if self.path.is_empty() {
            self.placeholder.to_string()
        } else {
            math::shortened(&self.path, self.limit)
        }
    }

    /// The bare control: the path and Choose….
    pub fn control(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme();
        let empty = self.path.is_empty();
        let cb = self.on_choose.clone();
        let choose = Button::new(
            ElementId::from(SharedString::from(format!("{}-choose", self.id))),
            ButtonRole::Secondary,
        )
        .size(ButtonSize::Small)
        .label("Choose…")
        .disabled(self.disabled)
        .on_click(move |_, w, cx| {
            if let Some(f) = &cb {
                f(w, cx)
            }
        })
        .build(window, cx);
        let choose = div()
            .debug_selector({
                let id = format!("{}-choose", self.id);
                move || id
            })
            .child(choose)
            .test_id(format!("{}-choose", self.id));
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(
                text_style(div(), TextStyle::Body)
                    .max_w(px(260.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_right()
                    .text_color(theme.color(if empty { &color::TEXT3 } else { &color::TEXT2 }))
                    .child(self.shown())
                    .debug_selector({
                        let id = format!("{}-path", self.id);
                        move || id
                    })
                    .test_id(format!("{}-path", self.id)),
            )
            .child(choose)
            .into_any_element()
    }

    pub fn build(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let control = self.control(window, cx);
        let mut row = FormRow::new(self.id.clone(), self.term.clone())
            .divider(self.divider)
            .disabled(self.disabled)
            .control(control);
        if let Some(h) = &self.help {
            row = row.help(h.clone());
        }
        row.build(cx)
    }
}
