// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! A count beside a heading ("Needs you 8"): plain secondary ink, tabular figures, the size of the label it follows, no chip and
//! no brackets; a change of the number rolls its digits (the kit's count transition). Mac twin: `Components/Marks.swift` `KitCount`
//! and `Motion/CountTransition`. [`rolling_number`] is the same roll for any number (the badge uses it).

use crate::{motion, text_style, transition, Theme};
use castle_tokens::{color, MotionLevel, Spring, TextStyle};
use gpui::{div, prelude::*, px, App, Div, ElementId, FontFeatures, FontWeight, Hsla, Window};
use std::time::Instant;

/// What one rolling number remembers: the value shown, the one it came from and when the change began.
struct Roll {
    value: u64,
    from: u64,
    since: Option<Instant>,
}

fn tabular() -> FontFeatures {
    FontFeatures(std::sync::Arc::new(vec![("tnum".to_string(), 1)]))
}

/// The line height of a style, for the box a digit rolls inside.
fn line_of(style: TextStyle) -> f32 {
    crate::text::line_px((style.size() * 1.25).round())
}

/// A number whose digits roll when it changes. `key` must be unique on screen.
pub fn rolling_number(
    key: impl Into<ElementId>,
    value: u64,
    style: TextStyle,
    ink: Hsla,
    weight: Option<FontWeight>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let level = motion(cx).effective();
    let speed = motion(cx).speed.max(0.01);
    let state = window.use_keyed_state(key, cx, |_, _| Roll {
        value,
        from: value,
        since: None,
    });
    let (from, to, progress) = state.update(cx, |r, _| {
        if r.value != value {
            r.from = r.value;
            r.value = value;
            r.since = Some(Instant::now());
        }
        let duration = match level {
            MotionLevel::Normal => Spring::Snappy.duration(),
            MotionLevel::Reduced => castle_tokens::Timing::REDUCED_CROSSFADE,
            MotionLevel::None => 0.0,
        };
        let progress = match r.since {
            Some(t) if duration > 0.0 => {
                let p = t.elapsed().as_secs_f32() * speed / duration;
                if p >= 1.0 {
                    r.since = None;
                    1.0
                } else {
                    p
                }
            }
            _ => {
                r.since = None;
                1.0
            }
        };
        (r.from, r.value, progress)
    });
    if progress < 1.0 {
        window.request_animation_frame();
    }
    let lh = line_of(style);
    let digit_w = style.size() * 0.62;
    let mut row = text_style(div(), style)
        .flex()
        .flex_row()
        .items_center()
        .h(px(lh))
        .line_height(px(lh))
        .text_color(ink)
        .font_features(tabular());
    if let Some(w) = weight {
        row = row.font_weight(w);
    }
    for d in transition::digit_rolls(from, to) {
        let cell = div()
            .relative()
            .w(px(digit_w))
            .h(px(lh))
            .flex_none()
            .overflow_hidden();
        let cell = if d.rolls && progress < 1.0 {
            let (old_o, old_y, new_o, new_y) = transition::digit_frame(progress, to >= from, level);
            let old = d.old.map(|c| {
                div()
                    .absolute()
                    .top(px(old_y * lh))
                    .left_0()
                    .w_full()
                    .flex()
                    .justify_center()
                    .opacity(old_o)
                    .child(c.to_string())
            });
            let new = div()
                .absolute()
                .top(px(new_y * lh))
                .left_0()
                .w_full()
                .flex()
                .justify_center()
                .opacity(new_o)
                .child(d.new.to_string());
            cell.children(old).child(new)
        } else {
            cell.flex().justify_center().child(d.new.to_string())
        };
        row = row.child(cell);
    }
    row
}

/// The count: secondary ink, tabular, the roll on change. `style` is the style of the label it follows (`Secondary` by default).
pub fn count(
    key: impl Into<ElementId>,
    value: u64,
    style: TextStyle,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    rolling_number(
        key,
        value,
        style,
        theme.color(&color::TEXT2),
        None,
        window,
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_digit_box_is_a_line_tall() {
        assert_eq!(line_of(TextStyle::Caption), 14.0);
    }
}
