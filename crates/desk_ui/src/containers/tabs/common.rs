// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Small pieces the four tabs share: the toast, the clock time of a log line, a picture's fixed clock.

use castle_kit::{test_id::TestIdExt as _, toast, ThemeExt as _};
use castle_tokens::metrics;
use desk_model::Timestamp;
use gpui::{div, prelude::*, px, AnyElement, App, FocusHandle, SharedString, Window};

/// A toast at the foot of the tab.
pub fn toast_overlay(text: &str, id: &'static str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let text: SharedString = text.to_string().into();
    div()
        .absolute()
        .bottom(px(metrics::S24))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(toast(text.clone(), &theme).test_id(id).text(text))
        .into_any_element()
}

/// "12:04:31.250": the time of a line on the person's clock (a picture uses UTC, so it is the same on every machine).
pub fn clock_time(t: Timestamp, utc: bool) -> String {
    if utc {
        t.format("%H:%M:%S%.3f").to_string()
    } else {
        t.with_timezone(&chrono::Local)
            .format("%H:%M:%S%.3f")
            .to_string()
    }
}

/// A date as the Files tab writes it, always absolute ("Nov 16, 2026 at 12:22 AM"); never "in 0 sec.".
pub fn absolute_date(t: Option<Timestamp>, utc: bool) -> String {
    let Some(t) = t else { return "–".into() };
    let text = if utc {
        t.format("%b %-d, %Y at %-I:%M %p").to_string()
    } else {
        t.with_timezone(&chrono::Local)
            .format("%b %-d, %Y at %-I:%M %p")
            .to_string()
    };
    text
}

/// Where the keyboard goes when a tab's content first draws: onto the content (`handle`), so typing and the keys of a log or a
/// terminal work at once, except when a person is arrowing along the tab bar with the keyboard. Then it stays on the bar, so the next
/// Right still reaches the next tab (q2 N5); Tab walks into the content from there. Call it from the view's first `render` (the page
/// cannot be read while it draws, so not from `new`).
pub(super) fn take_keyboard(
    link: &super::Link,
    handle: &FocusHandle,
    window: &mut Window,
    cx: &mut App,
) {
    let bar_has_it = castle_kit::keyboard_navigation::is_navigating(cx)
        && link.page().is_some_and(|p| {
            p.read(cx)
                .ld
                .read(cx)
                .tabs_focus_handle()
                .contains_focused(window, cx)
        });
    if !bar_has_it {
        window.focus(handle, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s62_dates_are_absolute_and_unknown_is_a_dash() {
        let t = Timestamp::from_timestamp(1_700_000_000, 0);
        assert_eq!(absolute_date(t, true), "Nov 14, 2023 at 10:13 PM");
        assert_eq!(absolute_date(None, true), "–");
        // A clock ahead of the Mac reads the same way: a date, never "in …".
        let future = Timestamp::from_timestamp(4_000_000_000, 0);
        assert!(!absolute_date(future, true).contains("in "));
    }

    #[test]
    fn s26_log_times_have_milliseconds() {
        let t = Timestamp::from_timestamp_millis(1_700_000_000_250).unwrap();
        assert_eq!(clock_time(t, true), "22:13:20.250");
    }
}
