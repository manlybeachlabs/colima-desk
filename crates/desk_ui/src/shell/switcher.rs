// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The connection switcher (shell-S75 to S82): the button at the top of the sidebar (a compact one in the toolbar while the sidebar is
//! folded) and its popover. State, rows, filter and keys are `desk_state::shell` (`ShellState::switcher_list`); this file only draws
//! them and sends actions.
//!
//! Ids: `shell.switcher` (the button; its text is "<name> · <second line>"; `shell.switcher-name` and `shell.switcher-line` are the two lines), `shell.switcher-menu` (the popover),
//! `shell.switcher-filter` (the field), `shell.switcher.<slug of the name>` (a row; `shell.switcher.computer` for This computer; it is
//! `focused` while it is the highlighted row, so `expectFocused` reads the highlight), `shell.switcher.add` (the "Add <address> as an
//! SSH host…" row), `shell.switcher.show-all`, `shell.switcher.add-host`, `shell.switcher.manage`, `shell.switcher.retry`.

use super::{act_on_enter, keys, sidebar, slug, Shell};
use castle_kit::symbols::Weight;
use castle_kit::{
    icon, status_dot, test_id::TestIdExt as _, text_field::text_field, text_style, with_focus_ring,
    Button, ButtonRole, ButtonSize, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::shell::{
    ConnId, ConnKind, DotTone, ShellAction, ShellPage, SwitcherAction, SwitcherKey, SwitcherLine,
    SwitcherRow, TargetsLoad,
};
use desk_state::PresentationAction;
use gpui::{
    div, prelude::*, px, AnyElement, Context, ElementId, FontWeight, KeyDownEvent, MouseButton,
    Window,
};

/// The popover's width (the design's 330).
pub const POPOVER_WIDTH: f32 = 330.0;
/// The button's height in the sidebar.
pub const BUTTON_HEIGHT: f32 = 44.0;
/// The compact button's width while the sidebar is folded (the icon, the name and a chevron).
pub const COMPACT_WIDTH: f32 = 176.0;
/// On the Mac the folded toolbar also holds the traffic lights (the toggle starts at 97), so the button is only the icon with its dot and
/// the chevron there; the name is in the subtitle line under the title and the switcher opens with it or with its key.
pub const COMPACT_WIDTH_MAC: f32 = 66.0;

/// The compact button's width on this system.
pub fn compact_width() -> f32 {
    if castle_kit::key_chord::Platform::current().is_mac() {
        COMPACT_WIDTH_MAC
    } else {
        COMPACT_WIDTH
    }
}
const ROW_HEIGHT: f32 = 34.0;
const PANEL_RADIUS: f32 = 18.0;

pub(crate) fn tone(d: DotTone) -> Tone {
    match d {
        DotTone::Green => Tone::Green,
        DotTone::Accent => Tone::Accent,
        DotTone::Gray => Tone::Gray,
        DotTone::Orange => Tone::Orange,
        DotTone::Red => Tone::Red,
    }
}

/// The kind icon in a soft tile with the status dot on its corner.
fn kind_tile(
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

fn words_color(theme: &castle_kit::Theme, warn: bool) -> gpui::Hsla {
    if warn {
        theme.color(&color::ORANGE_INK)
    } else {
        theme.color(&color::TEXT3)
    }
}

/// The switcher button. `compact` is the toolbar's, while the sidebar is folded: the icon with its dot, the name and a chevron.
pub fn button(
    shell: &Shell,
    compact: bool,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = cx.theme();
    let row = shell.root.shell.current_row();
    let open = shell.root.shell.switcher.is_presented();
    let id = "shell-switcher";
    let side = if compact { 24.0 } else { 26.0 };
    let icon_only = compact && compact_width() < COMPACT_WIDTH;
    let el = div()
        .id(ElementId::from(id))
        .relative()
        .h(px(if compact { 32.0 } else { BUTTON_HEIGHT }))
        .when(!compact, |d| d.w_full())
        .when(compact, |d| d.w(px(compact_width())).flex_none())
        .min_w_0()
        .px(px(8.0))
        .flex()
        .items_center()
        .gap(px(6.0))
        .rounded(px(10.0))
        .cursor_pointer()
        .bg(theme.color(&color::CARD))
        .border(px(metrics::size::HAIRLINE))
        .border_color(theme.color(&color::SEP))
        .when(open, |d| d.border_color(theme.color(&color::ACCENT)))
        .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
        .child(kind_tile(
            row.kind,
            row.dot,
            side,
            theme.color(&color::ACCENT),
            theme.color(&color::CARD),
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
                        .test_id("shell.switcher-name")
                        .text(row.name.clone()),
                )
                .when(!compact, |d| {
                    d.child(
                        text_style(div(), TextStyle::Caption)
                            .truncate()
                            .text_color(words_color(&theme, row.warn))
                            .child(row.line.clone())
                            .test_id("shell.switcher-line")
                            .text(row.line.clone()),
                    )
                }),
        )
        .child(
            // Swift's picker label ends in `chevron.down`: caption semibold; the compact label's is 8 bold in text3.
            icon(
                "chevrons-up-down:chevron.down",
                12.0,
                theme.color(&color::TEXT3),
            )
            .point(if compact { 8.0 } else { 11.0 })
            .weight(if compact {
                Weight::Bold
            } else {
                Weight::Semibold
            }),
        )
        .on_click(cx.listener(|s, _, _, cx| s.act(ShellAction::SwitcherTapped, cx)));
    let el = with_focus_ring(el, id, 10.0, false, false, &theme, window, cx);
    let el = act_on_enter(
        el,
        cx.listener(|s, _, _, cx| s.act(ShellAction::SwitcherTapped, cx)),
    );
    let text = format!("{} · {}", row.name, row.line);
    el.test_id("shell.switcher")
        .focus_of(id)
        .text(text)
        .into_any_element()
}

/// One row of the popover.
fn row_view(
    shell: &Shell,
    row: &SwitcherRow,
    pick: usize,
    highlighted: bool,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = cx.theme();
    let platform = castle_kit::key_chord::Platform::current();
    let (ink, soft, faint, ring) = if highlighted {
        let ink = theme.color(&color::ACCENT_INK);
        (ink, ink, ink, theme.color(&color::ACCENT_FILL))
    } else {
        (
            theme.color(&color::TEXT),
            theme.color(&color::ACCENT),
            words_color(&theme, row.warn),
            theme.color(&color::POPOVER),
        )
    };
    let id = match row.id {
        ConnId::Computer => "shell.switcher.computer".to_string(),
        ConnId::Target(_) => format!("shell.switcher.{}", slug(&row.name)),
    };
    let target = row.id.clone();
    let chord = row
        .chord
        .map(|n| keys::host_chord(n, platform).display(platform));
    let words = if row.words.is_empty() {
        None
    } else {
        Some(row.words.clone())
    };
    let el = div()
        .id(ElementId::from(id.clone()))
        .h(px(ROW_HEIGHT))
        .px(px(8.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .rounded(px(metrics::RADIUS_CONTROL))
        .cursor_pointer()
        .when(highlighted, |d| d.bg(theme.color(&color::ACCENT_FILL)))
        .when(!highlighted, |d| {
            d.hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
        })
        .child(div().w(px(14.0)).flex_none().when(row.checked, |d| {
            // MachineRow's `checkmark`: caption semibold.
            d.child(
                icon("check", 14.0, ink)
                    .point(11.0)
                    .weight(Weight::Semibold),
            )
        }))
        .child(
            div()
                .relative()
                .size(px(20.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(icon(row.kind.glyph(), 16.0, soft))
                .child(
                    div()
                        .absolute()
                        .right(px(-3.0))
                        .bottom(px(-3.0))
                        .rounded_full()
                        .p(px(1.5))
                        .bg(ring)
                        .child(status_dot(tone(row.dot), 6.0, &theme)),
                ),
        )
        .child(
            text_style(div(), TextStyle::Body)
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(if row.checked {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(ink)
                .child(row.name.clone()),
        )
        .when_some(words.clone(), |d, w| {
            d.child(
                text_style(div(), TextStyle::Caption)
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(faint)
                    .child(w),
            )
        })
        .child(
            text_style(div(), TextStyle::Caption)
                .flex_none()
                .w(px(74.0))
                .flex()
                .justify_end()
                .whitespace_nowrap()
                .text_color(if highlighted {
                    ink
                } else {
                    theme.color(&color::TEXT3)
                })
                .children(chord.clone()),
        )
        .on_click(cx.listener(move |s, _, _, cx| s.act(ShellAction::Choose(target.clone()), cx)))
        .on_mouse_move(cx.listener(move |s, _, _, cx| s.highlight(pick, cx)));
    let text = match &words {
        Some(w) => format!("{} · {w}", row.name),
        None => row.name.clone(),
    };
    let _ = (shell, window);
    el.test_id(id).text(text).into_any_element()
}

/// A plain line of the foot: an icon, a label and a chord.
#[allow(clippy::too_many_arguments)] // what a foot line is made of: its id, icon, words, chord, highlight, place and press
fn foot_row(
    id: &str,
    glyph: &'static str,
    label: &str,
    chord: Option<String>,
    highlighted: bool,
    pick: usize,
    on_press: impl Fn(&mut Shell, &mut Context<Shell>) + 'static,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = cx.theme();
    let (ink, faint) = if highlighted {
        let ink = theme.color(&color::ACCENT_INK);
        (ink, ink)
    } else {
        (theme.color(&color::TEXT), theme.color(&color::TEXT3))
    };
    let el = div()
        .id(ElementId::from(id.to_string()))
        .h(px(ROW_HEIGHT))
        .px(px(8.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .rounded(px(metrics::RADIUS_CONTROL))
        .cursor_pointer()
        .when(highlighted, |d| d.bg(theme.color(&color::ACCENT_FILL)))
        .when(!highlighted, |d| {
            d.hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
        })
        .child(div().w(px(14.0)).flex_none())
        .child(
            div()
                .w(px(20.0))
                .flex_none()
                .flex()
                .justify_center()
                .child(icon(
                    glyph,
                    16.0,
                    if highlighted {
                        ink
                    } else {
                        theme.color(&color::TEXT2)
                    },
                )),
        )
        .child(
            text_style(div(), TextStyle::Body)
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(ink)
                .child(label.to_string()),
        )
        .children(chord.map(|c| {
            text_style(div(), TextStyle::Caption)
                .flex_none()
                .text_color(faint)
                .child(c)
        }))
        .on_click(cx.listener(move |s, _, _, cx| on_press(s, cx)))
        .on_mouse_move(cx.listener(move |s, _, _, cx| s.highlight(pick, cx)));
    el.test_id(id.to_string())
        .text(label.to_string())
        .into_any_element()
}

/// The popover with its scrim, or `None` while it is shut.
pub fn popover(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) -> Option<AnyElement> {
    let state = &shell.root.shell;
    let open = state.switcher.as_ref()?;
    let theme = cx.theme();
    let list = state.switcher_list(&open.filter, open.show_all);
    let at = state.switcher_highlight(&list);
    let platform = castle_kit::key_chord::Platform::current();
    let mut body = div()
        .w(px(POPOVER_WIDTH))
        .p(px(8.0))
        .flex()
        .flex_col()
        .gap(px(1.0));
    if let TargetsLoad::Failed(e) = &state.load {
        // The list cannot be read: the plain cause and Try Again, above This computer (shell-S64).
        body = body.child(
            div()
                .mb(px(6.0))
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .rounded(px(12.0))
                .bg(theme.color(&color::RED_BG))
                .child(
                    text_style(div(), TextStyle::BodyMedium)
                        .text_color(theme.color(&color::TEXT))
                        .child(e.message.clone())
                        .test_id("shell.switcher.error")
                        .text(e.message.clone()),
                )
                .when_some(e.recovery.clone(), |d, r| {
                    d.child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT3))
                            .child(r),
                    )
                })
                .child(
                    div().flex().pt(px(6.0)).child(
                        Button::new("shell-switcher-retry", ButtonRole::Secondary)
                            .size(ButtonSize::Small)
                            .label("Try Again")
                            .on_click(cx.listener(|s, _, _, cx| s.act(ShellAction::Load, cx)))
                            .build(window, cx)
                            .test_id("shell.switcher.retry")
                            .text("Try Again"),
                    ),
                ),
        );
    }
    body = body.child(
        div().pb(px(6.0)).child(
            text_field(&shell.switcher_field)
                .icon("search")
                .test_id("shell.switcher-filter")
                .build(window, cx),
        ),
    );
    let highlighted_name = list
        .lines
        .iter()
        .find_map(|l| match l {
            SwitcherLine::Row { row, pick } if *pick == at => Some(row.name.clone()),
            _ => None,
        })
        .unwrap_or_default();
    // Not drawn: says which row the arrows are on (`expectText` reads it; the rows' own fill is the picture of it).
    body = body.child(
        div()
            .size(px(0.0))
            .test_id("shell.switcher-highlight")
            .text(highlighted_name),
    );
    let mut hairline_done = false;
    for line in list.lines.iter() {
        match line {
            SwitcherLine::Title(t) => {
                body = body.child(
                    text_style(div(), TextStyle::CaptionSemibold)
                        .px(px(8.0))
                        .pt(px(8.0))
                        .pb(px(2.0))
                        .text_color(theme.color(&color::TEXT3))
                        .child(t.clone()),
                );
            }
            SwitcherLine::Row { row, pick } => {
                body = body.child(row_view(shell, row, *pick, *pick == at, window, cx));
            }
            SwitcherLine::ShowAll { total, pick } => {
                let highlighted = *pick == at;
                body = body.child(
                    div()
                        .id("shell-switcher-show-all")
                        .h(px(ROW_HEIGHT))
                        .px(px(8.0))
                        .pl(px(50.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .rounded(px(metrics::RADIUS_CONTROL))
                        .cursor_pointer()
                        .when(highlighted, |d| d.bg(theme.color(&color::ACCENT_FILL)))
                        .child(
                            text_style(div(), TextStyle::Body)
                                .flex_1()
                                .text_color(if highlighted {
                                    theme.color(&color::ACCENT_INK)
                                } else {
                                    theme.color(&color::TEXT2)
                                })
                                .child(format!("Show all {total} connections…")),
                        )
                        .child(
                            text_style(div(), TextStyle::Caption)
                                .text_color(if highlighted {
                                    theme.color(&color::ACCENT_INK)
                                } else {
                                    theme.color(&color::TEXT3)
                                })
                                .child("type to filter"),
                        )
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.act(
                                ShellAction::Switcher(PresentationAction::Presented(
                                    SwitcherAction::ShowAllTapped,
                                )),
                                cx,
                            )
                        }))
                        .test_id("shell.switcher.show-all")
                        .text(format!("Show all {total} connections…")),
                );
            }
            SwitcherLine::Add { address, pick } => {
                let highlighted = *pick == at;
                let typed = address.clone();
                let ink = if highlighted {
                    theme.color(&color::ACCENT_INK)
                } else {
                    theme.color(&color::TEXT)
                };
                body = body.child(
                    div()
                        .id("shell-switcher-add")
                        .h(px(ROW_HEIGHT))
                        .px(px(8.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .rounded(px(metrics::RADIUS_CONTROL))
                        .cursor_pointer()
                        .when(highlighted, |d| d.bg(theme.color(&color::ACCENT_FILL)))
                        .child(div().w(px(14.0)).flex_none())
                        .child(icon("globe", 16.0, ink))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .flex()
                                .child(
                                    text_style(div(), TextStyle::Body)
                                        .text_color(ink)
                                        .child("Add "),
                                )
                                .child(
                                    text_style(div(), TextStyle::BodyMedium)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(ink)
                                        .truncate()
                                        .child(address.clone()),
                                )
                                .child(
                                    text_style(div(), TextStyle::Body)
                                        .flex_none()
                                        .whitespace_nowrap()
                                        .text_color(ink)
                                        .child(" as an SSH host…"),
                                ),
                        )
                        .child(icon("arrow-right", 14.0, ink))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.act(ShellAction::AddRemoteHost(Some(typed.clone())), cx)
                        }))
                        .test_id("shell.switcher.add")
                        .text(format!("Add {address} as an SSH host…")),
                );
            }
            SwitcherLine::Note(text) => {
                body = body.child(
                    text_style(div(), TextStyle::Caption)
                        .px(px(8.0))
                        .py(px(8.0))
                        .text_color(theme.color(&color::TEXT3))
                        .child(text.clone())
                        .test_id("shell.switcher.note")
                        .text(text.clone()),
                );
            }
            SwitcherLine::AddHost { pick } => {
                if !hairline_done {
                    hairline_done = true;
                    body = body.child(
                        div()
                            .h(px(1.0))
                            .mx(px(4.0))
                            .my(px(6.0))
                            .bg(theme.color(&color::SEP)),
                    );
                }
                body = body.child(foot_row(
                    "shell.switcher.add-host",
                    "globe",
                    "Add Remote Host…",
                    None,
                    *pick == at,
                    *pick,
                    |s, cx| s.act(ShellAction::AddRemoteHost(None), cx),
                    cx,
                ));
            }
            SwitcherLine::Manage { pick } => {
                let chord = keys::page_chord(ShellPage::Connections).map(|c| c.display(platform));
                body = body.child(foot_row(
                    "shell.switcher.manage",
                    "sliders-horizontal",
                    "Manage Connections…",
                    chord,
                    *pick == at,
                    *pick,
                    |s, cx| s.act(ShellAction::ManageConnections, cx),
                    cx,
                ));
            }
        }
    }

    use castle_kit::floating::FloatingSurfaceExt as _;
    let panel = body
        .floating_surface(&theme, PANEL_RADIUS)
        .occlude()
        .id("shell-switcher-panel")
        // The keyboard stays in the filter; the arrows, Return and Escape are the popover's (shell-S78), and Tab walks the rows too.
        .capture_key_down(
            cx.listener(|s, e: &KeyDownEvent, window, cx| s.switcher_key(e, window, cx)),
        )
        .test_id("shell.switcher-menu");

    let (left, top) = if state.sidebar_open {
        if platform.is_mac() {
            (12.0, sidebar::BAND + 8.0 + BUTTON_HEIGHT + 4.0)
        } else {
            (12.0, 4.0 + BUTTON_HEIGHT + 4.0)
        }
    } else {
        (
            sidebar::toggle_left() + metrics::size::TOOLBAR_ROUND + 8.0,
            44.0,
        )
    };
    let scrim = div()
        .id("shell-switcher-scrim")
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|s, _, _, cx| {
                s.act(ShellAction::Switcher(PresentationAction::Dismiss), cx)
            }),
        )
        .child(div().absolute().left(px(left)).top(px(top)).child(panel));
    Some(scrim.into_any_element())
}

/// What a key does in the popover; `None` leaves it to the field (typing) or the window (chords).
pub fn key_of(e: &KeyDownEvent) -> Option<PopoverKey> {
    let m = &e.keystroke.modifiers;
    if m.control || m.alt || m.platform {
        return None;
    }
    Some(match e.keystroke.key.as_str() {
        "down" => PopoverKey::Move(SwitcherKey::Down),
        "up" => PopoverKey::Move(SwitcherKey::Up),
        "home" => PopoverKey::Move(SwitcherKey::Home),
        "end" => PopoverKey::Move(SwitcherKey::End),
        "enter" => PopoverKey::Move(SwitcherKey::Return),
        "tab" if e.keystroke.modifiers.shift => PopoverKey::Move(SwitcherKey::Up),
        "tab" => PopoverKey::Move(SwitcherKey::Down),
        "escape" => PopoverKey::Close,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopoverKey {
    Move(SwitcherKey),
    Close,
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
