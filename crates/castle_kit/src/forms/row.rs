// Colima Desk's own: written for castle_kit (MIT).
//! The frame every form row shares (`FormControlRow`), the toggle row and the choice row.
//! A term at the left (Body) with an optional help line under it (Caption, `text2`), the control at the right; 16 pt in from the edges,
//! at least 40 pt high, a hairline above it unless `divider(false)`.

use super::OnChange;
use crate::{
    kit_switch, test_id::TestIdExt as _, text_segmented_choice, text_style, SwitchState,
    TextSegment, ThemeExt as _,
};
use castle_tokens::{color, metrics::size, TextStyle, DISABLED_OPACITY};
use gpui::{div, prelude::*, px, AnyElement, App, ElementId, SharedString, Window};

/// One row: `FormRow::new("memory", "Memory").help("…").divider(false).control(el).build(cx)`.
pub struct FormRow {
    id: SharedString,
    term: SharedString,
    help: Option<SharedString>,
    divider: bool,
    disabled: bool,
    control: Option<AnyElement>,
}

impl FormRow {
    pub fn new(id: impl Into<SharedString>, term: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            term: term.into(),
            help: None,
            divider: true,
            disabled: false,
            control: None,
        }
    }
    pub fn help(mut self, help: impl Into<SharedString>) -> Self {
        self.help = Some(help.into());
        self
    }
    /// The hairline above the row (the first row of a card has none).
    pub fn divider(mut self, on: bool) -> Self {
        self.divider = on;
        self
    }
    /// The row is dimmed and ignores presses (`design-forms-S08`).
    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }
    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }
    pub fn build(self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let mut left = div().flex().flex_col().gap(px(1.0)).min_w_0().child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT))
                .child(self.term),
        );
        if let Some(help) = self.help {
            left = left.child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::TEXT2))
                    .child(help),
            );
        }
        let mut row = div()
            .id(ElementId::from(self.id.clone()))
            .relative()
            .flex()
            .flex_col()
            .w_full();
        if self.divider {
            row = row.child(
                div()
                    .h(px(crate::pixel::current_hairline()))
                    .ml(px(size::GROUP_PADDING))
                    .bg(theme.color(&color::SEP)),
            );
        }
        let body = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .px(px(size::GROUP_PADDING))
            .py(px(8.0))
            .min_h(px(size::ROW_MIN))
            .child(left)
            .child(div().flex_1().min_w(px(8.0)))
            .children(self.control.map(|c| div().flex_none().child(c)));
        row = row.child(body);
        if self.disabled {
            // Dimmed, and a transparent sheet over it takes the presses.
            row = row.opacity(DISABLED_OPACITY).child(
                div()
                    .id(super::sub(&self.id, "locked"))
                    .absolute()
                    .inset_0()
                    .occlude(),
            );
        }
        row.into_any_element()
    }
}

/// A term and a switch, with a help line (`ToggleRow`, `design-forms-S05`). Ids: `<id>` for the switch.
pub struct ToggleRow {
    id: SharedString,
    term: SharedString,
    help: Option<SharedString>,
    on: bool,
    divider: bool,
    disabled: bool,
    on_change: Option<OnChange<bool>>,
}

impl ToggleRow {
    pub fn new(id: impl Into<SharedString>, term: impl Into<SharedString>, on: bool) -> Self {
        Self {
            id: id.into(),
            term: term.into(),
            help: None,
            on,
            divider: true,
            disabled: false,
            on_change: None,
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
    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }
    pub fn on_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(std::rc::Rc::new(f));
        self
    }
    pub fn control(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme();
        let cb = self.on_change.clone();
        let id = self.id.to_string();
        let sw = kit_switch(
            ElementId::from(self.id.clone()),
            self.on,
            SwitchState {
                disabled: self.disabled,
                ..Default::default()
            },
            &theme,
            window,
            cx,
            std::rc::Rc::new(move |v, w, cx| {
                if let Some(f) = &cb {
                    f(v, w, cx)
                }
            }),
        );
        // The switch's own id is its test id too, so the test driver can press it in any build (a release build has no debug
        // selectors).
        div()
            .debug_selector(move || id)
            .child(sw)
            .test_id(self.id.clone())
            .into_any_element()
    }
    pub fn build(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let control = self.control(window, cx);
        let mut row = FormRow::new(format!("{}-row", self.id), self.term)
            .divider(self.divider)
            .disabled(false)
            .control(control);
        if let Some(h) = self.help {
            row = row.help(h);
        }
        row.build(cx)
    }
}

/// A term and a two or three way choice (`ChoiceRow`, `design-forms-S06`, `S20`). `segment_ids` names each side for a scenario.
pub struct ChoiceRow {
    id: SharedString,
    term: SharedString,
    help: Option<SharedString>,
    options: Vec<SharedString>,
    segment_ids: Vec<SharedString>,
    selected: usize,
    divider: bool,
    disabled: bool,
    on_change: Option<OnChange<usize>>,
}

impl ChoiceRow {
    pub fn new(
        id: impl Into<SharedString>,
        term: impl Into<SharedString>,
        options: impl IntoIterator<Item = impl Into<SharedString>>,
        selected: usize,
    ) -> Self {
        Self {
            id: id.into(),
            term: term.into(),
            help: None,
            options: options.into_iter().map(Into::into).collect(),
            segment_ids: Vec::new(),
            selected,
            divider: true,
            disabled: false,
            on_change: None,
        }
    }
    pub fn help(mut self, help: impl Into<SharedString>) -> Self {
        self.help = Some(help.into());
        self
    }
    pub fn segment_ids(mut self, ids: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.segment_ids = ids.into_iter().map(Into::into).collect();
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
    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(std::rc::Rc::new(f));
        self
    }
    pub fn control(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme();
        let items: Vec<TextSegment> = self
            .options
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let s = TextSegment::new(o.to_string());
                match self.segment_ids.get(i) {
                    Some(id) => s.test_id(id.clone()),
                    None => s,
                }
            })
            .collect();
        let cb = self.on_change.clone();
        text_segmented_choice(
            ElementId::from(self.id.clone()),
            &items,
            self.selected,
            self.disabled,
            &theme,
            window,
            cx,
            std::rc::Rc::new(move |i, w, cx| {
                if let Some(f) = &cb {
                    f(i, w, cx)
                }
            }),
        )
        .into_any_element()
    }
    pub fn build(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let control = self.control(window, cx);
        let mut row = FormRow::new(format!("{}-row", self.id), self.term)
            .divider(self.divider)
            .control(control);
        if let Some(h) = self.help {
            row = row.help(h);
        }
        row.build(cx)
    }
}
