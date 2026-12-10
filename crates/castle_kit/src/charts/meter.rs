// Colima Desk's own: written for castle_kit (MIT).
//! The progress bar (`Meter`, `Components.swift:39`): a `fill` capsule with the accent filling from the left, at least as wide as it is high.
//! The indeterminate one is a short fill that slides along the track.

use crate::Theme;
use castle_tokens::color;
use gpui::{div, prelude::*, px, relative, Animation, AnimationExt as _, Div, Hsla, IntoElement};
use std::time::Duration;

/// A bar of `height` points showing `fraction` (0 to 1) in the accent.
pub fn meter(fraction: f32, height: f32, theme: &Theme) -> Div {
    meter_in(fraction, height, theme.color(&color::ACCENT), theme)
}

/// The same bar in another colour (a disk that is nearly full turns orange).
pub fn meter_in(fraction: f32, height: f32, fill: Hsla, theme: &Theme) -> Div {
    let f = fraction.clamp(0.0, 1.0);
    div()
        .relative()
        .w_full()
        .h(px(height))
        .rounded_full()
        .bg(theme.color(&color::FILL))
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .h_full()
                .min_w(px(height))
                .w(relative(f))
                .rounded_full()
                .bg(fill),
        )
}

/// A bar with no known amount: a fill of a third of the track that slides along it (still when motion is reduced).
pub fn indeterminate_meter(
    id: impl Into<gpui::ElementId>,
    height: f32,
    theme: &Theme,
) -> impl IntoElement {
    let fill = theme.color(&color::ACCENT);
    let track = div()
        .relative()
        .w_full()
        .h(px(height))
        .rounded_full()
        .bg(theme.color(&color::FILL))
        .overflow_hidden();
    if !crate::reduce_motion::continuous_motion_allowed() {
        return track
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(relative(0.33))
                    .h_full()
                    .w(relative(0.34))
                    .rounded_full()
                    .bg(fill),
            )
            .into_any_element();
    }
    track
        .child(
            div()
                .absolute()
                .top_0()
                .h_full()
                .w(relative(0.34))
                .rounded_full()
                .bg(fill)
                .with_animation(
                    id.into(),
                    Animation::new(Duration::from_millis(1400)).repeat(),
                    move |d, t| d.left(relative(-0.34 + 1.34 * t)),
                ),
        )
        .into_any_element()
}
