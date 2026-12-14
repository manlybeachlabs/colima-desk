// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The head of the window (ia-S09): the connection the window is locked to, at the top of the sidebar (a smaller one after the round
//! toggle while the sidebar is folded). Its kind icon with the state dot, the name and the state in words. It is not a button and opens
//! no list: other connections are the Connection Manager's (`desk_ui::manager`). It replaced the connection switcher of shell-S75.
//!
//! Ids: `shell.connection` (its text is "<name> · <second line>"), `shell.connection-name` and `shell.connection-line` (the two lines).

use super::Shell;
use castle_kit::{
    icon, status_dot, test_id::TestIdExt as _, text_style, Button, ButtonRole, ButtonSize,
    ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::shell::{ConnKind, DotTone, ShellAction};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Window};

/// The head's height in the sidebar.
pub const BUTTON_HEIGHT: f32 = 44.0;
/// The compact head's width while the sidebar is folded (the icon, the name).
pub const COMPACT_WIDTH: f32 = 176.0;
/// On the Mac the folded toolbar also holds the traffic lights (the toggle starts at 97), so the head is only the icon with its dot
/// there; the name is in the subtitle line under the title.
pub const COMPACT_WIDTH_MAC: f32 = 40.0;

/// The compact head's width on this system.
pub fn compact_width() -> f32 {
    if castle_kit::key_chord::Platform::current().is_mac() {
        COMPACT_WIDTH_MAC
    } else {
        COMPACT_WIDTH
    }
}

pub(crate) fn tone(d: DotTone) -> Tone {
    match d {
        DotTone::Green => Tone::Green,
        DotTone::Accent => Tone::Accent,
        DotTone::Gray => Tone::Gray,
        DotTone::Orange => Tone::Orange,
        DotTone::Red => Tone::Red,
    }
}

/// The kind icon in a soft tile with the status dot on its corner (the manager's rows draw the same).
pub fn kind_tile(
    kind: ConnKind,
    dot: DotTone,
    side: f32,
    ink: gpui::Hsla,
    ring: gpui::Hsla,
    theme: &castle_kit::Theme,
) -> AnyElement {
    div()
        .relative()
        .size(px(side))
        .flex_none()
        .rounded(px(8.0))
        .bg(theme.color(&color::ACCENT_SOFT))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(kind.glyph(), side * 0.55, ink))
        .child(
            div()
                .absolute()
                .right(px(-3.0))
                .bottom(px(-3.0))
                .rounded_full()
                .p(px(1.5))
                .bg(ring)
                .child(status_dot(tone(dot), 7.0, theme)),
        )
        .into_any_element()
}

pub(crate) fn words_color(theme: &castle_kit::Theme, warn: bool) -> gpui::Hsla {
    if warn {
        theme.color(&color::ORANGE_INK)
    } else {
        theme.color(&color::TEXT3)
    }
}

/// The head. `compact` is the toolbar's, while the sidebar is folded: the icon with its dot and the name.
pub fn head(
    shell: &Shell,
    compact: bool,
    _window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = cx.theme();
    let row = shell.root.shell.current_row();
    let side = if compact { 24.0 } else { 26.0 };
    let icon_only = compact && compact_width() < COMPACT_WIDTH;
    let text = format!("{} · {}", row.name, row.line);
    div()
        .id("shell-connection")
        .relative()
        .h(px(if compact { 32.0 } else { BUTTON_HEIGHT }))
        .when(!compact, |d| d.w_full())
        .when(compact, |d| d.w(px(compact_width())).flex_none())
        .min_w_0()
        // Tight sides: on Linux the head shares the band with the round toggle, and "Colima on this computer" reads whole there.
        .px(px(4.0))
        .flex()
        .items_center()
        .gap(px(if compact { 8.0 } else { 6.0 }))
        .child(kind_tile(
            row.kind,
            row.dot,
            side,
            theme.color(&color::ACCENT),
            theme.color(&color::SIDEBAR),
            &theme,
        ))
        .child(
            div()
                .when(icon_only, |d| d.w_0().overflow_hidden())
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    text_style(div(), TextStyle::BodyMedium)
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .text_color(theme.color(&color::TEXT))
                        .child(row.name.clone())
                        .test_id("shell.connection-name")
                        .text(row.name.clone()),
                )
                .when(!compact, |d| {
                    d.child(
                        text_style(div(), TextStyle::Caption)
                            .truncate()
                            .text_color(words_color(&theme, row.warn))
                            .child(row.line.clone())
                            .test_id("shell.connection-line")
                            .text(row.line.clone()),
                    )
                }),
        )
        .test_id("shell.connection")
        .text(text)
        .into_any_element()
}

/// The notice of a host or cluster that does not answer (shell-S71): `staging-2 is unreachable`, the cause, the foot, and the buttons
/// Test Again (the default), Switch Host… and Edit Connection….
pub fn unreachable_view(
    n: &desk_state::shell::UnreachableNotice,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = cx.theme();
    let prefix = n.id();
    let button = |id: &str,
                  role: ButtonRole,
                  label: &str,
                  action: ShellAction,
                  window: &mut Window,
                  cx: &mut Context<Shell>| {
        Button::new(format!("{prefix}.{id}"), role)
            .size(ButtonSize::Large)
            .label(label.to_string())
            .on_click(cx.listener(move |s, _, _, cx| s.act(action.clone(), cx)))
            .build(window, cx)
            .test_id(format!("{prefix}.{id}"))
            .text(label.to_string())
    };
    let buttons = div()
        .flex()
        .items_center()
        .gap(px(metrics::S12))
        .child(button(
            "test-again",
            ButtonRole::Primary,
            "Test Again",
            ShellAction::TestAgain,
            window,
            cx,
        ))
        .child(button(
            "switch",
            ButtonRole::Secondary,
            "Switch Host…",
            ShellAction::OpenSwitcher,
            window,
            cx,
        ))
        .child(button(
            "edit",
            ButtonRole::Secondary,
            "Edit Connection…",
            ShellAction::EditConnection,
            window,
            cx,
        ));
    let col = div()
        .max_w(px(560.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(metrics::S12))
        .child(
            div()
                .size(px(36.0))
                .rounded(px(10.0))
                .bg(theme.color(&color::ORANGE_BG))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(
                    "triangle-alert",
                    18.0,
                    theme.color(&color::ORANGE_INK),
                )),
        )
        .child(
            text_style(div(), TextStyle::Title)
                .text_color(theme.color(&color::TEXT))
                .text_center()
                .child(n.title()),
        )
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .text_center()
                .child(n.cause.clone()),
        )
        .child(buttons)
        .child(
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(&color::TEXT3))
                .text_center()
                .child(n.foot.clone()),
        );
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(col)
        .test_id(prefix)
        .text(n.title())
        .into_any_element()
}
