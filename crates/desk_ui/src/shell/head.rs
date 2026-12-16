// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The head of the window (ia-S09): the connection the window is locked to, at the top of the sidebar (a smaller one after the round
//! toggle while the sidebar is folded). Its kind icon with the state dot, the name and the state in words. It is not a button and opens
//! no list: other connections are the Connection Manager's (`desk_ui::manager`). It replaced the connection switcher of shell-S75.
//!
//! In Colima's window the head's second line is the machine picker (ia-S41): "Colima on this computer" over "› default ⌄", so the
//! connection and the machine read as one path; folded, the compact head reads "Colima on this computer › default ⌄" in one line.
//!
//! Ids: `shell.connection` (its text is "<name> · <second line>"), `shell.connection-name` and `shell.connection-line` (the two lines),
//! `toolbar.engine` (the picker: its text is the machine's name, and its state in words when it does not run).

use super::{act_on_enter, Shell};
use castle_kit::symbols::Weight;
use castle_kit::text_fit::text_width;
use castle_kit::{
    icon, status_dot, test_id::TestIdExt as _, text_style, with_focus_ring, Button, ButtonRole,
    ButtonSize, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::shell::{ConnKind, DotTone, ShellAction};
use gpui::{div, prelude::*, px, AnyElement, Context, ElementId, FontWeight, Window};

/// The head's height in the sidebar.
pub const BUTTON_HEIGHT: f32 = 44.0;
/// The compact head's width while the sidebar is folded (the icon, the name).
pub const COMPACT_WIDTH: f32 = 176.0;
/// On the Mac the folded toolbar also holds the traffic lights (the toggle starts at 97), so the head is only the icon with its dot
/// there; the name is in the subtitle line under the title.
pub const COMPACT_WIDTH_MAC: f32 = 40.0;

/// The compact head's width on this system, without the picker.
pub fn compact_width() -> f32 {
    if castle_kit::key_chord::Platform::current().is_mac() {
        COMPACT_WIDTH_MAC
    } else {
        COMPACT_WIDTH
    }
}

/// The most the picker's label takes in the head (its name is cut with an ellipsis after that).
pub const PICKER_MAX: f32 = 132.0;

/// The width of the picker's label: "› default ⌄" (with the state dot when the machine does not run), at most [`PICKER_MAX`]. The
/// state's words are never in the label (a narrow head cut them, "default · Docker…"): the open head puts them on their own line
/// under it, the folded head in the picker's tooltip (shell-S85).
pub fn picker_width(shell: &Shell, window: &mut Window) -> Option<f32> {
    let (name, _, note) = super::toolbar::engine_words(shell)?;
    let dot = if note.is_some() { 9.0 } else { 0.0 };
    Some((text_width(window, &name, TextStyle::Caption) + 38.0 + dot).min(PICKER_MAX))
}

/// The compact head's width in this window: the head, then the picker when Colima's window has one (ia-S41).
/// It never reaches past the room the toolbar leaves before the page's buttons and the title's least room: the name is cut first.
pub fn compact_width_of(shell: &Shell, window: &mut Window) -> f32 {
    let want = compact_width() + picker_width(shell, window).map_or(0.0, |w| w + 4.0);
    let room = super::toolbar::actions_left()
        - 12.0
        - super::toolbar::TITLE_MIN
        - (super::sidebar::toggle_left() + metrics::size::TOOLBAR_ROUND + 8.0 + 15.0);
    want.min(room.max(compact_width()))
}

/// The machine picker: "› default ⌄" (ia-S41). A press opens the list of the machines (ia-S42).
pub fn picker(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> Option<AnyElement> {
    let theme = cx.theme();
    let (name, tone, note) = super::toolbar::engine_words(shell)?;
    let id = "toolbar-engine";
    let open = shell.root.shell.chip_open();
    // The test text keeps the state's words; the label shows the name only (the state is on its own line, or in the tooltip).
    let shown = match &note {
        Some(n) => format!("{name} · {n}"),
        None => name.clone(),
    };
    let tip = note.clone();
    let el = div()
        .id(ElementId::from(id))
        .relative()
        .flex_shrink(1.0)
        .max_w(px(PICKER_MAX))
        .min_w_0()
        .h(px(18.0))
        .px(px(3.0))
        .flex()
        .items_center()
        .gap(px(3.0))
        .rounded(px(4.0))
        .cursor_pointer()
        .when(open, |d| d.bg(theme.color(&color::FILL)))
        .hover(|d| d.bg(theme.color(&color::FILL)))
        .child(
            text_style(div(), TextStyle::Caption)
                .flex_none()
                .text_color(theme.color(&color::TEXT3))
                .child("›"),
        )
        .when(note.is_some() && tone != Tone::Gray, |d| {
            d.child(status_dot(tone, 6.0, &theme))
        })
        .child(
            text_style(div(), TextStyle::Caption)
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .min_w_0()
                .truncate()
                .text_color(theme.color(&color::TEXT2))
                .child(name.clone()),
        )
        .child(
            icon(
                "chevron-down",
                metrics::icon::CHEVRON,
                theme.color(&color::TEXT3),
            )
            .point(8.0)
            .weight(Weight::Bold),
        )
        .when_some(tip, |d, t| {
            d.tooltip(castle_kit::tooltip::Tooltip::text(format!("{name} · {t}")))
        })
        .on_click(cx.listener(|s, _, _, cx| s.act(ShellAction::PickerTapped, cx)));
    let el = with_focus_ring(el, id, 4.0, false, false, &theme, window, cx);
    let el = act_on_enter(
        el,
        cx.listener(|s, _, _, cx| s.act(ShellAction::PickerTapped, cx)),
    );
    Some(el.test_id("toolbar.engine").text(shown).into_any_element())
}

/// The name's line in the head: the body line with a little more room, so a system font whose capitals reach above the line box (SF
/// Pro on the Mac, a larger text size) is never clipped at the top by the line's own ellipsis box.
pub fn name_line_height() -> f32 {
    (TextStyle::BodyMedium.size() * 1.4).ceil()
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
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = cx.theme();
    let row = shell.root.shell.current_row();
    let side = if compact { 24.0 } else { 26.0 };
    let icon_only = compact && compact_width() < COMPACT_WIDTH;
    let picker = picker(shell, window, cx);
    let has_picker = picker.is_some();
    let words = super::toolbar::engine_words(shell);
    let line_text = match &words {
        Some((name, _, _)) => format!("› {name}"),
        None => row.line.clone(),
    };
    // The machine's state when it does not run ("Docker not answering", "stopped"): its own line under the picker in the open head,
    // whole at the sidebar's width (shell-S85).
    let state_line = words
        .as_ref()
        .and_then(|(_, tone, note)| {
            note.clone()
                .map(|n| (n, matches!(tone, Tone::Orange | Tone::Red)))
        })
        .filter(|_| !compact);
    let text = format!("{} · {}", row.name, line_text);
    let width = if compact {
        compact_width_of(shell, window)
    } else {
        0.0
    };
    let mut compact_picker = None;
    let mut line_picker = None;
    if compact {
        compact_picker = picker;
    } else {
        line_picker = picker;
    }
    div()
        .id("shell-connection")
        .relative()
        // The open head grows with its text, never cuts it (R07-4: "Colima on this Mac" was cut at its top on a Mac with larger text).
        .when(compact, |d| d.h(px(32.0)))
        .when(!compact, |d| d.min_h(px(BUTTON_HEIGHT)).py(px(2.0)))
        .when(!compact, |d| d.w_full())
        .when(compact, |d| d.w(px(width)).flex_none())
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
                        // Its own height always (a cut line clips its glyphs), with room for the system font's tall capitals.
                        .flex_none()
                        .line_height(px(name_line_height()))
                        .truncate()
                        .text_color(theme.color(&color::TEXT))
                        .child(row.name.clone())
                        .test_id("shell.connection-name")
                        .text(row.name.clone()),
                )
                .when(!compact && !has_picker, |d| {
                    d.child(
                        text_style(div(), TextStyle::Caption)
                            .flex_none()
                            .truncate()
                            .text_color(words_color(&theme, row.warn))
                            .child(row.line.clone())
                            .test_id("shell.connection-line")
                            .text(row.line.clone()),
                    )
                })
                .when_some(line_picker, |d, p| {
                    // The picker sits where the state line was, a hair to the left so its "›" lines up under the name.
                    d.child(
                        div()
                            .ml(px(-3.0))
                            .flex_none()
                            .flex()
                            .min_w_0()
                            .child(p)
                            .test_id("shell.connection-line")
                            .text(line_text.clone()),
                    )
                })
                .when_some(state_line, |d, (words, warn)| {
                    d.child(
                        text_style(div(), TextStyle::Caption)
                            .flex_none()
                            .whitespace_nowrap()
                            .text_color(words_color(&theme, warn))
                            .child(words.clone())
                            .test_id("shell.connection-state")
                            .text(words),
                    )
                }),
        )
        .when_some(compact_picker, |d, p| d.child(div().flex_none().child(p)))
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
