// Colima Desk's own: written for castle_kit (MIT).
//! A scrolling box with no scroll bar: `CastleScroll` hides the indicators (`Theme.swift:222-229`). The body scrolls with the wheel
//! and the trackpad; a `ScrollHandle` lets the owner move it. A soft fade at the bottom edge shows that there is more.

use crate::Theme;
use castle_tokens::{color, shadow::SurfaceLevel};
use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, AnyElement, ElementId, Hsla,
    ScrollHandle, Stateful,
};

/// How far the body fades at its bottom edge (`kitBottomEdgeFade`: 24 pt).
pub const EDGE_FADE: f32 = 24.0;

/// A box that scrolls its children vertically. Give it a height (or let its parent do). `fade_into` is the colour behind it, for the
/// bottom fade; `None` draws no fade.
pub fn scroll_area(
    id: impl Into<ElementId>,
    handle: &ScrollHandle,
    fade_into: Option<Hsla>,
    children: impl IntoIterator<Item = AnyElement>,
) -> gpui::Div {
    let body: Stateful<gpui::Div> = div()
        .id(id)
        .size_full()
        .overflow_y_scroll()
        .track_scroll(handle)
        .flex()
        .flex_col()
        .children(children);
    let mut root = div().relative().size_full().overflow_hidden().child(body);
    if let Some(bg) = fade_into {
        root = root.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(EDGE_FADE))
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(Hsla { a: 0.0, ..bg }, 0.0),
                    linear_color_stop(bg, 1.0),
                )),
        );
    }
    root
}

/// The colour of the page, for the fade of a scroll area that stands on it.
pub fn page_fill(theme: &Theme) -> Hsla {
    theme.color(SurfaceLevel::Page.fill())
}

/// The colour of a card, for the fade of a scroll area inside one.
pub fn card_fill(theme: &Theme) -> Hsla {
    theme.color(&color::CARD)
}
