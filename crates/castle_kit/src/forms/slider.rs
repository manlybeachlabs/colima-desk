// Colima Desk's own: written for castle_kit (MIT).
//! A slider with its value in words at the right: "Memory   ———o——— 4 GB" (`SliderRow`, `design-forms-S04`). A 6 pt track in `fill2`, the
//! accent up to the knob, a 20 pt knob in `segmentChosen` with a strong hairline; 180 pt wide in a 26 pt box. The value moves in whole
//! steps and never leaves the range, by drag, a press on the track, or the arrow keys, Home and End. Ids: `<id>-slider`, `<id>-value`.

use super::{math, row::FormRow, OnChange};
use crate::{test_id::TestIdExt as _, text_style, with_focus_ring, ThemeExt as _};
use castle_tokens::{color, TextStyle};
use gpui::{
    canvas, div, prelude::*, px, AnyElement, App, Bounds, Entity, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, SharedString, Window,
};
use std::{ops::RangeInclusive, rc::Rc, sync::Arc};

pub const TRACK_WIDTH: f32 = 180.0;
pub const BOX_HEIGHT: f32 = 26.0;
pub const KNOB: f32 = 20.0;
const TRACK: f32 = 6.0;

/// The drag state a slider keeps for itself.
#[derive(Default)]
struct Drag {
    bounds: Bounds<Pixels>,
    dragging: bool,
}

pub type Format = Rc<dyn Fn(f64) -> String>;

pub struct SliderRow {
    id: SharedString,
    term: SharedString,
    help: Option<SharedString>,
    value: f64,
    range: RangeInclusive<f64>,
    step: f64,
    format: Format,
    divider: bool,
    disabled: bool,
    forced_focus: bool,
    on_change: Option<OnChange<f64>>,
}

/// The value under a pointer at `x` over a track at `left` of `width` points (the knob's centre follows the pointer).
pub fn value_at(x: f32, left: f32, width: f32, range: &RangeInclusive<f64>, step: f64) -> f64 {
    let travel = (width - KNOB).max(1.0);
    let f = (((x - left) - KNOB / 2.0) / travel).clamp(0.0, 1.0) as f64;
    math::snapped(
        range.start() + f * (range.end() - range.start()),
        step,
        range,
    )
}

/// The value after an arrow key (`None`: the key is not the slider's).
pub fn key_value(key: &str, value: f64, range: &RangeInclusive<f64>, step: f64) -> Option<f64> {
    let big = step * 4.0;
    Some(match key {
        "right" | "up" => math::snapped(value + step, step, range),
        "left" | "down" => math::snapped(value - step, step, range),
        "pageup" => math::snapped(value + big, step, range),
        "pagedown" => math::snapped(value - big, step, range),
        "home" => *range.start(),
        "end" => *range.end(),
        _ => return None,
    })
}

impl SliderRow {
    pub fn new(
        id: impl Into<SharedString>,
        term: impl Into<SharedString>,
        value: f64,
        range: RangeInclusive<f64>,
    ) -> Self {
        Self {
            id: id.into(),
            term: term.into(),
            help: None,
            value,
            range,
            step: 1.0,
            format: Rc::new(|v| format!("{}", v.round() as i64)),
            divider: true,
            disabled: false,
            forced_focus: false,
            on_change: None,
        }
    }
    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }
    /// The words of the value ("4 GB").
    pub fn format(mut self, f: impl Fn(f64) -> String + 'static) -> Self {
        self.format = Rc::new(f);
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
    /// Pictures: draws the focus ring.
    pub fn forced_focus(mut self, on: bool) -> Self {
        self.forced_focus = on;
        self
    }
    pub fn on_change(mut self, f: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// The bare control: the slider and its value words.
    pub fn control(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme();
        let id = self.id.clone();
        let state: Entity<Drag> =
            window.use_keyed_state(super::sub(&id.clone(), "drag"), cx, |_, _| Drag::default());
        let disabled = self.disabled;
        let frac = math::fraction(self.value, &self.range) as f32;
        let x = frac * (TRACK_WIDTH - KNOB);
        let (range, step) = (self.range.clone(), self.step);

        let knob = div()
            .absolute()
            .top(px((BOX_HEIGHT - KNOB) / 2.0))
            .left(px(x))
            .size(px(KNOB))
            .rounded_full()
            .bg(theme.color(&color::SEGMENT_CHOSEN))
            .border(px(crate::pixel::current_hairline()))
            .border_color(theme.color(&color::SEP_STRONG));
        let track_y = (BOX_HEIGHT - TRACK) / 2.0;
        let rail = div()
            .absolute()
            .top(px(track_y))
            .left_0()
            .w_full()
            .h(px(TRACK))
            .rounded_full()
            .bg(theme.color(&color::FILL2));
        let filled = div()
            .absolute()
            .top(px(track_y))
            .left_0()
            .w(px(x + KNOB / 2.0))
            .h(px(TRACK))
            .rounded_full()
            .bg(theme.color(&color::ACCENT));

        // The canvas learns where the track is, and follows a drag that leaves it.
        let (st_paint, cb_paint, range_paint) =
            (state.clone(), self.on_change.clone(), range.clone());
        let probe = canvas(
            {
                let st = state.clone();
                move |bounds, _, cx| {
                    st.update(cx, |s, _| s.bounds = bounds);
                }
            },
            move |_, _, window, _| {
                let (st, cb, range) = (st_paint.clone(), cb_paint.clone(), range_paint.clone());
                window.on_mouse_event(move |e: &MouseMoveEvent, _, window, cx| {
                    let (dragging, b) = {
                        let s = st.read(cx);
                        (s.dragging, s.bounds)
                    };
                    if dragging && e.dragging() {
                        if let Some(f) = &cb {
                            let v = value_at(
                                f32::from(e.position.x),
                                f32::from(b.origin.x),
                                f32::from(b.size.width),
                                &range,
                                step,
                            );
                            f(v, window, cx);
                        }
                    }
                });
                let st = st_paint.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
                    st.update(cx, |s, _| s.dragging = false);
                });
            },
        )
        .absolute()
        .size_full();

        let (st_down, cb_down, range_down) = (state.clone(), self.on_change.clone(), range.clone());
        let mut root = div()
            .id(super::sub(&id.clone(), "slider"))
            .debug_selector({
                let id = format!("{id}-slider");
                move || id
            })
            .relative()
            .w(px(TRACK_WIDTH))
            .h(px(BOX_HEIGHT))
            .flex_none()
            .child(rail)
            .child(filled)
            .child(knob)
            .child(probe);
        if !disabled {
            root = root.cursor_pointer().on_mouse_down(
                MouseButton::Left,
                move |e: &MouseDownEvent, window, cx| {
                    let b = st_down.read(cx).bounds;
                    st_down.update(cx, |s, _| s.dragging = true);
                    if let Some(f) = &cb_down {
                        let v = value_at(
                            f32::from(e.position.x),
                            f32::from(b.origin.x),
                            f32::from(b.size.width),
                            &range_down,
                            step,
                        );
                        f(v, window, cx);
                    }
                },
            );
            let (cb_key, value, range_key) = (self.on_change.clone(), self.value, range.clone());
            root = root.on_key_down(move |e: &KeyDownEvent, window, cx| {
                if let Some(v) = key_value(&e.keystroke.key, value, &range_key, step) {
                    cx.stop_propagation();
                    if let Some(f) = &cb_key {
                        f(v, window, cx);
                    }
                }
            });
        }
        let ring_id = super::sub(&id.clone(), "slider-ring");
        let handle = (!disabled).then(|| {
            crate::focus_ring::keyed_focus_handle(
                gpui::ElementId::from((ring_id.clone(), "focus")),
                window,
                cx,
            )
        });
        let root = with_focus_ring(
            root,
            ring_id,
            BOX_HEIGHT / 2.0,
            disabled,
            self.forced_focus,
            &theme,
            window,
            cx,
        )
        .test_id(format!("{id}-slider"));
        let root = match &handle {
            Some(h) => root.focus(h),
            None => root,
        };

        let words = text_style(div(), TextStyle::BodyMedium)
            .min_w(px(60.0))
            .flex()
            .justify_end()
            .text_color(theme.color(&color::TEXT))
            .font_features(gpui::FontFeatures(Arc::new(vec![("tnum".to_string(), 1)])))
            .child((self.format)(self.value))
            .debug_selector({
                let id = format!("{id}-value");
                move || id
            })
            .test_id(format!("{id}-value"));
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .child(root)
            .child(words)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_maps_to_a_whole_step() {
        let r = 1.0..=16.0;
        // The knob's centre is at the press: at the far left it is the minimum, at the far right the maximum.
        assert_eq!(value_at(0.0, 0.0, 180.0, &r, 1.0), 1.0);
        assert_eq!(value_at(180.0, 0.0, 180.0, &r, 1.0), 16.0);
        assert_eq!(value_at(-50.0, 0.0, 180.0, &r, 1.0), 1.0);
        assert_eq!(value_at(900.0, 0.0, 180.0, &r, 1.0), 16.0);
        let mid = value_at(90.0, 0.0, 180.0, &r, 1.0);
        assert!((8.0..=9.0).contains(&mid));
        assert_eq!(mid.fract(), 0.0);
    }

    #[test]
    fn arrow_keys_move_one_step_and_stop_at_the_ends() {
        let r = 1.0..=16.0;
        assert_eq!(key_value("right", 4.0, &r, 1.0), Some(5.0));
        assert_eq!(key_value("left", 4.0, &r, 1.0), Some(3.0));
        assert_eq!(key_value("left", 1.0, &r, 1.0), Some(1.0));
        assert_eq!(key_value("right", 16.0, &r, 1.0), Some(16.0));
        assert_eq!(key_value("end", 4.0, &r, 1.0), Some(16.0));
        assert_eq!(key_value("a", 4.0, &r, 1.0), None);
    }
}
