// Colima Desk's own: written for castle_kit (MIT).
//! A pop-up picker: the chosen words and a pair of chevrons in a 28 pt control; a press opens the list under it, the arrow keys, Return
//! and Esc work, and the chosen row has a check. Ids: `<id>` for the control, `<id>-menu` for the list, `<id>-option-<n>` for a row.

use super::{row::FormRow, OnChange};
use crate::{
    compact_menu::{compact_menu, step_cursor, CompactItem},
    icon,
    popover::{Align, Popover},
    test_id::TestIdExt as _,
    text_style, with_focus_ring, PreviewState, ThemeExt as _,
};
use castle_tokens::{color, TextStyle};
use gpui::{div, prelude::*, px, AnyElement, App, ElementId, KeyDownEvent, SharedString, Window};
use std::rc::Rc;

pub const HEIGHT: f32 = 28.0;
pub const MIN_WIDTH: f32 = 120.0;

#[derive(Clone, Debug)]
pub struct PickerOption {
    pub label: SharedString,
    pub detail: Option<SharedString>,
}

impl PickerOption {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            detail: None,
        }
    }
    /// A quiet word at the right of the row ("recommended").
    pub fn detail(mut self, d: impl Into<SharedString>) -> Self {
        self.detail = Some(d.into());
        self
    }
}

impl<T: Into<SharedString>> From<T> for PickerOption {
    fn from(t: T) -> Self {
        PickerOption::new(t)
    }
}

pub struct Picker {
    id: SharedString,
    term: SharedString,
    help: Option<SharedString>,
    options: Vec<PickerOption>,
    selected: usize,
    divider: bool,
    disabled: bool,
    /// Pictures: draw the list open.
    forced_open: bool,
    forced: PreviewState,
    on_change: Option<OnChange<usize>>,
}

#[derive(Default)]
struct Open {
    open: bool,
    cursor: Option<usize>,
}

impl Picker {
    pub fn new(
        id: impl Into<SharedString>,
        term: impl Into<SharedString>,
        options: impl IntoIterator<Item = impl Into<PickerOption>>,
        selected: usize,
    ) -> Self {
        Self {
            id: id.into(),
            term: term.into(),
            help: None,
            options: options.into_iter().map(Into::into).collect(),
            selected,
            divider: true,
            disabled: false,
            forced_open: false,
            forced: PreviewState::NONE,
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
    /// Pictures: holds hover or the focus ring.
    pub fn forced(mut self, forced: PreviewState) -> Self {
        self.forced = forced;
        self
    }
    pub fn forced_open(mut self, on: bool) -> Self {
        self.forced_open = on;
        self
    }
    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// The bare control.
    pub fn control(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme();
        let id = self.id.clone();
        let state =
            window.use_keyed_state(super::sub(&id.clone(), "open"), cx, |_, _| Open::default());
        let open = (state.read(cx).open || self.forced_open) && !self.disabled;
        let cursor = state.read(cx).cursor.or(Some(self.selected));
        let current = self
            .options
            .get(self.selected)
            .map(|o| o.label.clone())
            .unwrap_or_default();
        let count = self.options.len();

        let st = state.clone();
        let mut button = div()
            .id(ElementId::from(id.clone()))
            .debug_selector({
                let id = id.to_string();
                move || id
            })
            .relative()
            .h(px(HEIGHT))
            .min_w(px(MIN_WIDTH))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .pl(px(12.0))
            .pr(px(8.0))
            .rounded(px(castle_tokens::metrics::RADIUS_CONTROL))
            .bg(theme.color(if self.forced.hovered {
                &color::FILL2
            } else {
                &color::FILL
            }))
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT))
                    .whitespace_nowrap()
                    .child(current.clone()),
            )
            .child(icon("chevrons-up-down", 12.0, theme.color(&color::TEXT2)).point(11.0)); // caption regular, as the sheets' pickers
        if self.disabled {
            button = button.opacity(castle_tokens::DISABLED_OPACITY);
        } else {
            button = button
                .cursor_pointer()
                .hover(|s| s.bg(theme.color(&color::FILL2)))
                .on_click(move |_, _, cx| {
                    st.update(cx, |s, cx| {
                        s.open = !s.open;
                        s.cursor = None;
                        cx.notify();
                    })
                });
        }
        let button = with_focus_ring(
            button,
            super::sub(&id.clone(), "ring"),
            castle_tokens::metrics::RADIUS_CONTROL,
            self.disabled,
            self.forced.focused,
            &theme,
            window,
            cx,
        );

        let items: Vec<CompactItem> = self
            .options
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let mut it = CompactItem::new(o.label.clone()).checked(i == self.selected);
                if let Some(d) = &o.detail {
                    it = it.detail(d.clone());
                }
                it
            })
            .collect();
        let (st_pick, cb_pick) = (state.clone(), self.on_change.clone());
        let st_hover = state.clone();
        let menu = compact_menu(
            super::sub(&id.clone(), "menu"),
            &items,
            cursor,
            &theme,
            Rc::new(move |i, w, cx| {
                st_pick.update(cx, |s, cx| {
                    s.open = false;
                    cx.notify();
                });
                if let Some(f) = &cb_pick {
                    f(i, w, cx)
                }
            }),
            Rc::new(move |i, _, cx| {
                st_hover.update(cx, |s, cx| {
                    if s.cursor != Some(i) {
                        s.cursor = Some(i);
                        cx.notify();
                    }
                })
            }),
            window,
            cx,
        )
        .test_id(format!("{id}-menu"));
        let st_close = state.clone();
        let popover = Popover::new(super::sub(&id.clone(), "popover"), open)
            .align(Align::End)
            .padding(0.0)
            .on_close(move |_, _, cx| {
                st_close.update(cx, |s, cx| {
                    s.open = false;
                    cx.notify();
                })
            })
            .content(menu)
            .build(&theme, window, cx);

        // The keys reach the anchor from the focused list.
        let (st_key, cb_key, selected) = (state.clone(), self.on_change.clone(), self.selected);
        div()
            .relative()
            .flex_none()
            .on_key_down(move |e: &KeyDownEvent, w, cx| {
                let key = e.keystroke.key.as_str();
                let now = st_key.read(cx).clone_view();
                if !now.0 && !matches!(key, "down" | "up") {
                    return;
                }
                match key {
                    "down" | "up" => {
                        cx.stop_propagation();
                        let step = if key == "down" { 1 } else { -1 };
                        st_key.update(cx, |s, cx| {
                            if !s.open {
                                s.open = true;
                                s.cursor = Some(selected);
                            } else {
                                s.cursor = step_cursor(s.cursor.or(Some(selected)), step, count);
                            }
                            cx.notify();
                        });
                    }
                    "enter" => {
                        cx.stop_propagation();
                        let pick = now.1.unwrap_or(selected);
                        st_key.update(cx, |s, cx| {
                            s.open = false;
                            cx.notify();
                        });
                        if let Some(f) = &cb_key {
                            f(pick, w, cx)
                        }
                    }
                    _ => {}
                }
            })
            .child(button.test_id(id.to_string()))
            .children(popover)
            .into_any_element()
    }

    pub fn build(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let control = self.control(window, cx);
        let mut row = FormRow::new(format!("{}-row", self.id), self.term.clone())
            .divider(self.divider)
            .control(control);
        if let Some(h) = &self.help {
            row = row.help(h.clone());
        }
        row.build(cx)
    }
}

impl Open {
    fn clone_view(&self) -> (bool, Option<usize>) {
        (self.open, self.cursor)
    }
}
