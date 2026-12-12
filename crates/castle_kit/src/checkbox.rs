// Colima Desk's own: written for castle_kit (MIT).
//! The checkbox of a confirm dialog (`ConfirmCheckbox`, `Feedback/ConfirmDialog.swift:69-77`): a 15 pt box with its words beside it.
//! Off is the `square` symbol in `text2`; on is `checkmark.square.fill` in the accent. The whole row is the control. The label is
//! drawn here (body, `text`), eight points from the box.

use crate::{
    focus_ring::with_focus_ring, hover_fade::hover_fade, interaction::Toggle, motion, text_style,
    Theme,
};
use castle_tokens::{
    color, icon as icon_size,
    metrics::{RADIUS_CONTROL, S8},
    size, TextStyle, DISABLED_OPACITY,
};
use gpui::{div, prelude::*, px, App, ElementId, SharedString, Stateful, Window};

/// The side of the box: the `callout` size of the symbol.
pub const BOX: f32 = 16.0;

/// What a checkbox is told to show besides its value.
#[derive(Clone, Copy, Default)]
pub struct CheckState {
    pub disabled: bool,
    pub forced_hover: bool,
    pub forced_focus: bool,
}

/// A checkbox with its label. `on_toggle` gets the value it wants to change to. `id` must be unique on screen.
#[allow(clippy::too_many_arguments)]
pub fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    state: CheckState,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    on_toggle: Toggle,
) -> Stateful<gpui::Div> {
    let id: ElementId = id.into();
    let speed = motion(cx).speed;
    let hover_el = div()
        .id(ElementId::from((id.clone(), "hover")))
        .absolute()
        .inset_0()
        .rounded(px(RADIUS_CONTROL));
    let (hover_el, _) = hover_fade(
        hover_el,
        ElementId::from((id.clone(), "fade")),
        theme.color(&color::HOVER),
        speed,
        state.forced_hover,
        window,
        cx,
    );
    let hover_el = hover_el.opacity(if state.disabled { 0.0 } else { 0.6 });
    let mark = if on {
        div()
            .size(px(BOX))
            .flex_none()
            .rounded(px(4.0))
            .bg(theme.color(&color::ACCENT))
            .flex()
            .items_center()
            .justify_center()
            .child(crate::icon("check-bold", icon_size::SMALL, gpui::white()).point(9.0))
    } else {
        div()
            .size(px(BOX))
            .flex_none()
            .rounded(px(4.0))
            .border(px(1.5))
            .border_color(theme.color(&color::TEXT2))
    };
    let root = div()
        .id(id.clone())
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(S8))
        .px(px(4.0))
        .h(px(size::CONTROL_SMALL + 2.0))
        .flex_none()
        .opacity(if state.disabled {
            DISABLED_OPACITY
        } else {
            1.0
        })
        .child(hover_el)
        .child(mark)
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT))
                .whitespace_nowrap()
                .child(label.into()),
        );
    let root = if state.disabled {
        root
    } else {
        root.cursor_pointer()
            .on_click(move |_, w, cx| on_toggle(!on, w, cx))
    };
    with_focus_ring(
        root,
        id,
        RADIUS_CONTROL,
        state.disabled,
        state.forced_focus,
        theme,
        window,
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_is_the_callout_symbol() {
        assert_eq!(BOX, 16.0);
    }
}
