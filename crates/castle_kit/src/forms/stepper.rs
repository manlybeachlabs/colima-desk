// Colima Desk's own: written for castle_kit (MIT).
//! A number with minus and plus: "CPUs   [–] 2 [+]" (`StepperRow`, `design-forms-S03`). Dimmed at either limit. Ids: `<id>-minus`,
//! `<id>-plus`, `<id>-value`.

use super::{math, row::FormRow, OnChange};
use crate::{
    icon, test_id::TestIdExt as _, text_style, with_focus_ring, PreviewState, ThemeExt as _,
};
use castle_tokens::{color, TextStyle};
use gpui::{div, prelude::*, px, AnyElement, App, ElementId, SharedString, Window};
use std::{ops::RangeInclusive, rc::Rc};

const BUTTON: f32 = 26.0;

pub struct StepperRow {
    id: SharedString,
    term: SharedString,
    help: Option<SharedString>,
    value: i64,
    range: RangeInclusive<i64>,
    step: i64,
    unit: Option<SharedString>,
    divider: bool,
    disabled: bool,
    forced: PreviewState,
    on_change: Option<OnChange<i64>>,
}

impl StepperRow {
    pub fn new(
        id: impl Into<SharedString>,
        term: impl Into<SharedString>,
        value: i64,
        range: RangeInclusive<i64>,
    ) -> Self {
        Self {
            id: id.into(),
            term: term.into(),
            help: None,
            value,
            range,
            step: 1,
            unit: None,
            divider: true,
            disabled: false,
            forced: PreviewState::NONE,
            on_change: None,
        }
    }
    pub fn step(mut self, step: i64) -> Self {
        self.step = step.max(1);
        self
    }
    /// "2 GB": a word after the number.
    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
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
    /// Pictures: holds hover, press or the focus ring on the plus button.
    pub fn forced(mut self, forced: PreviewState) -> Self {
        self.forced = forced;
        self
    }
    pub fn on_change(mut self, f: impl Fn(i64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// The words of the value: "2" or "2 GB".
    pub fn value_text(&self) -> String {
        match &self.unit {
            Some(u) => format!("{} {u}", self.value),
            None => self.value.to_string(),
        }
    }

    fn button(
        &self,
        suffix: &'static str,
        glyph: &'static str,
        delta: i64,
        enabled: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let theme = cx.theme();
        let id = format!("{}-{suffix}", self.id);
        let ink = if enabled {
            theme.color(&color::TEXT)
        } else {
            theme.color(&color::TEXT3)
        };
        let (value, step, range) = (self.value, self.step, self.range.clone());
        let cb = self.on_change.clone();
        let forced = if suffix == "plus" {
            self.forced
        } else {
            PreviewState::NONE
        };
        let mut el = div()
            .id(ElementId::from(SharedString::from(id.clone())))
            .debug_selector({
                let id = id.clone();
                move || id
            })
            .relative()
            .size(px(BUTTON))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(
                theme.color(if enabled && (forced.hovered || forced.pressed) {
                    &color::FILL2
                } else {
                    &color::FILL
                }),
            )
            .child(
                icon(glyph, 13.0, ink)
                    .point(13.0)
                    .weight(crate::symbols::Weight::Semibold),
            ); // `StepButton`: body semibold
        if enabled {
            el = el
                .cursor_pointer()
                .hover(|s| s.bg(theme.color(&color::FILL2)));
            el = el.on_click(move |_, w, cx| {
                if let Some(f) = &cb {
                    f(math::stepped(value, delta, step, &range), w, cx)
                }
            });
        }
        with_focus_ring(
            el,
            SharedString::from(id.clone()),
            BUTTON / 2.0,
            !enabled,
            forced.focused,
            &theme,
            window,
            cx,
        )
        .test_id(id)
        .into_any_element()
    }

    /// The bare control: minus, the value, plus.
    pub fn control(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme();
        let lock = self.disabled;
        let can_down = !lock && self.value > *self.range.start();
        let can_up = !lock && self.value < *self.range.end();
        let minus = self.button("minus", "minus", -1, can_down, window, cx);
        let plus = self.button("plus", "plus", 1, can_up, window, cx);
        let value = text_style(div(), TextStyle::BodyMedium)
            .min_w(px(44.0))
            .flex()
            .justify_center()
            .text_color(theme.color(&color::TEXT))
            .font_features(gpui::FontFeatures(Arc::new(vec![("tnum".to_string(), 1)])))
            .child(self.value_text())
            .debug_selector({
                let id = format!("{}-value", self.id);
                move || id
            })
            .test_id(format!("{}-value", self.id));
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(minus)
            .child(value)
            .child(plus)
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

use std::sync::Arc;
