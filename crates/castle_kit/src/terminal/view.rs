// Colima Desk's own: written for castle_kit (MIT); the painter follows Blitz's `blitz_term::panel` and the look follows
// `Sources/DeskTerminal/TerminalPaneView.swift`.
//! The terminal you draw: a small toolbar (title, text size, copy, paste, clear), the screen of `alacritty_terminal` cells and a status
//! line that shows only when the shell ended or could not open.

use super::grid::{ColorSpec, CursorKind, Screen};
use super::keys::{Key, Mods};
use super::selection::SelectionKind;
use super::state::{TermStatus, TerminalState};
use crate::{
    icon, test_id::TestIdExt as _, text_style, with_focus_ring, Button, ButtonRole, ButtonSize,
    Theme, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use gpui::{
    canvas, div, font, prelude::*, px, AnyElement, App, Entity, FontWeight, Hsla, IntoElement,
    MouseButton, ScrollDelta, SharedString, Window,
};

/// The room the screen keeps at its edges.
const PAD: f32 = 12.0;
/// A row's height as a multiple of the text size.
const LINE_FACTOR: f32 = 1.25;

/// The 16 ANSI colours of the theme (`TerminalTheme.swift`): the palette's inks, so the terminal follows light and dark.
fn palette16(theme: &Theme) -> [Hsla; 16] {
    let c = |t: &castle_tokens::ColorToken| theme.color(t);
    [
        c(&color::TEXT3),
        c(&color::RED_INK),
        c(&color::GREEN_INK),
        c(&color::ORANGE_INK),
        c(&color::LINK),
        c(&color::ACCENT),
        c(&color::ACCENT),
        c(&color::TEXT2),
        c(&color::TEXT2),
        c(&color::RED),
        c(&color::GREEN),
        c(&color::ORANGE),
        c(&color::LINK),
        c(&color::ACCENT),
        c(&color::ACCENT),
        c(&color::TEXT),
    ]
}

/// A colour a program asked for, in the theme (`None`: the default ground or ink).
pub fn ansi_colour(spec: ColorSpec, theme: &Theme) -> Option<Hsla> {
    match spec {
        ColorSpec::Default => None,
        ColorSpec::Indexed(i) if i < 16 => Some(palette16(theme)[i as usize]),
        ColorSpec::Indexed(i) if i >= 232 => {
            let v = 8 + (i - 232) as u32 * 10;
            Some(rgb(v as u8, v as u8, v as u8))
        }
        ColorSpec::Indexed(i) => {
            let n = (i - 16) as u32;
            let level = |x: u32| if x == 0 { 0 } else { (55 + x * 40) as u8 };
            Some(rgb(level(n / 36), level((n / 6) % 6), level(n % 6)))
        }
        ColorSpec::Rgb(r, g, b) => Some(rgb(r, g, b)),
    }
}

fn rgb(r: u8, g: u8, b: u8) -> Hsla {
    gpui::Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
    .into()
}

/// The whole pane. `TerminalView::new("terminal", &state)`.
#[derive(IntoElement)]
pub struct TerminalView {
    id: SharedString,
    state: Entity<TerminalState>,
    toolbar: bool,
}

impl TerminalView {
    pub fn new(id: impl Into<SharedString>, state: &Entity<TerminalState>) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            toolbar: true,
        }
    }
    /// Without the toolbar (the page draws its own).
    pub fn toolbar(mut self, on: bool) -> Self {
        self.toolbar = on;
        self
    }
}

fn mono_font() -> gpui::Font {
    font("JetBrains Mono")
}

fn key_of(name: &str) -> Option<Key> {
    Some(match name {
        "enter" => Key::Enter,
        "tab" => Key::Tab,
        "backspace" => Key::Backspace,
        "escape" => Key::Escape,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "insert" => Key::Insert,
        "delete" => Key::Delete,
        "space" => Key::Char(' '),
        f if f.starts_with('f') && f.len() <= 3 => Key::F(f[1..].parse().ok()?),
        _ => return None,
    })
}

/// Handles a key press on the terminal; returns whether it was taken.
pub fn handle_key(state: &Entity<TerminalState>, ev: &gpui::KeyDownEvent, cx: &mut App) -> bool {
    let k = &ev.keystroke;
    let m = k.modifiers;
    state.update(cx, |s, cx| {
        // The app's own shortcuts: Command on the Mac, Control+Shift elsewhere.
        // ⌘ is the platform key; elsewhere Ctrl+Shift, so Ctrl+C stays an interrupt.
        let mac = m.platform;
        let command = m.platform || (m.control && m.shift);
        if command {
            match k.key.as_str() {
                "c" => {
                    s.copy(cx);
                    return true;
                }
                "v" => {
                    s.paste_from_clipboard(cx);
                    return true;
                }
                "k" if mac => {
                    s.clear(cx);
                    return true;
                }
                "a" if mac => {
                    s.select_all(cx);
                    return true;
                }
                "=" | "+" => {
                    s.bigger(cx);
                    return true;
                }
                "-" => {
                    s.smaller(cx);
                    return true;
                }
                "0" => {
                    s.actual_size(cx);
                    return true;
                }
                _ => {}
            }
        }
        if m.platform {
            return false;
        }
        if m.shift && matches!(k.key.as_str(), "pageup" | "pagedown") {
            s.scroll_page(k.key == "pageup", cx);
            return true;
        }
        let mods = Mods {
            shift: m.shift,
            alt: m.alt,
            ctrl: m.control,
        };
        if let Some(named) = key_of(&k.key) {
            // A space with no modifier is typed text.
            if named == Key::Char(' ') && !m.control && !m.alt {
                s.type_text(" ", cx);
            } else {
                s.press(named, mods, cx);
            }
            return true;
        }
        let mut chars = k.key.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            if m.control || m.alt {
                s.press(Key::Char(c), mods, cx);
                return true;
            }
        }
        if let Some(text) = k.key_char.as_deref().filter(|t| !t.is_empty()) {
            s.clear_selection(cx);
            s.type_text(text, cx);
            return true;
        }
        false
    })
}

impl RenderOnce for TerminalView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let id = self.id.to_string();
        let st = self.state.read(cx);
        let status = st.status.clone();
        let title = st.title.clone();
        let font_size = st.font_size as f32;
        let can_grow = st.can_grow();
        let can_shrink = st.can_shrink();
        let copied = st.copied;
        let focus = st.focus.clone();
        let focused = focus.is_focused(window);
        let mut screen = st.grid.screen();
        if matches!(
            status,
            TermStatus::Connecting | TermStatus::Failed(_) | TermStatus::Exited(_)
        ) {
            screen.cursor = None;
        }

        // The size of one cell, from the font.
        let ts = window.text_system().clone();
        let fid = ts.resolve_font(&mono_font());
        let cw = ts
            .advance(fid, px(font_size), 'm')
            .map(|a| f32::from(a.width))
            .unwrap_or(font_size * 0.6);
        let ch = (font_size * LINE_FACTOR).round();

        let sep = theme.color(&color::SEP);
        let mut pane = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.color(&color::CARD));

        if self.toolbar {
            let s = self.state.clone();
            let ink = theme.color(&color::LINK);
            let dim = theme.color(&color::TEXT3);
            let btn = |name: &str,
                       content: AnyElement,
                       disabled: bool,
                       f: fn(&mut TerminalState, &mut gpui::Context<TerminalState>),
                       window: &mut Window,
                       cx: &mut App| {
                let s = s.clone();
                let mut b = div()
                    .id(SharedString::from(format!("{id}-{name}")))
                    .size(px(26.0))
                    .rounded(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(content);
                if !disabled {
                    b = b
                        .cursor_pointer()
                        .hover(|d| d.bg(theme.color(&color::HOVER)))
                        .on_click(move |_, _, cx| s.update(cx, f));
                }
                // A button is a Tab stop (a disabled one is not), and the ids table says when it has the keyboard.
                with_focus_ring(
                    b,
                    SharedString::from(format!("{id}-{name}")),
                    8.0,
                    disabled,
                    false,
                    &theme,
                    window,
                    cx,
                )
                .test_id(format!("terminal-{name}"))
            };
            let letter = |size: f32, off: bool| {
                text_style(div(), TextStyle::BodySemibold)
                    .text_size(px(size))
                    .text_color(if off { dim } else { ink })
                    .child("A")
                    .into_any_element()
            };
            // The toolbar's buttons are `.castle(.plain, size: .small)`: body (13 pt) medium (`TerminalPaneView.swift:63`).
            let glyph = |name: &'static str| {
                icon(name, 15.0, ink)
                    .point(13.0)
                    .weight(crate::symbols::Weight::Medium)
                    .into_any_element()
            };
            let size_button = {
                let s = self.state.clone();
                let root = div()
                    .id(SharedString::from(format!("{id}-font-reset")))
                    .px(px(metrics::S8))
                    .h(px(24.0))
                    .flex()
                    .items_center()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.color(&color::HOVER)))
                    .on_click(move |_, _, cx| s.update(cx, |st, cx| st.actual_size(cx)))
                    .child(
                        text_style(div(), TextStyle::BodySemibold)
                            .text_color(ink)
                            .child(SharedString::from(format!("{}", font_size as u16))),
                    );
                with_focus_ring(
                    root,
                    SharedString::from(format!("{id}-font-reset")),
                    8.0,
                    false,
                    false,
                    &theme,
                    window,
                    cx,
                )
                .test_id("terminal-font-reset")
            };
            let bar = div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(metrics::S4))
                .px(px(metrics::S12))
                .py(px(metrics::S8))
                .child(
                    text_style(div(), TextStyle::BodyMedium)
                        .text_size(px(11.0))
                        .text_color(theme.color(&color::TEXT2))
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(SharedString::from(title)),
                )
                .child(div().flex_1())
                .child(btn(
                    "font-smaller",
                    letter(10.0, !can_shrink),
                    !can_shrink,
                    |s, cx| s.smaller(cx),
                    window,
                    cx,
                ))
                .child(size_button)
                .child(btn(
                    "font-bigger",
                    letter(14.0, !can_grow),
                    !can_grow,
                    |s, cx| s.bigger(cx),
                    window,
                    cx,
                ))
                .child(btn(
                    "copy",
                    glyph(if copied { "check" } else { "copy" }),
                    false,
                    |s, cx| s.copy(cx),
                    window,
                    cx,
                ))
                .child(btn(
                    "paste",
                    glyph("clipboard"),
                    false,
                    |s, cx| s.paste_from_clipboard(cx),
                    window,
                    cx,
                ))
                .child(btn(
                    "clear",
                    glyph("eraser"),
                    false,
                    |s, cx| s.clear(cx),
                    window,
                    cx,
                ));
            pane = pane.child(bar).child(div().flex_none().h(px(1.0)).bg(sep));
        }

        // ---- the screen
        let measure = self.state.clone();
        let m = (cw, ch);
        let measuring = canvas(
            move |bounds, _, cx| {
                measure.update(cx, |s, cx| {
                    s.origin = bounds.origin;
                    s.viewport = bounds.size;
                    s.cell = m;
                    let cols = ((f32::from(bounds.size.width) - 2.0 * PAD) / m.0).floor();
                    let rows = ((f32::from(bounds.size.height) - 2.0 * PAD) / m.1).floor();
                    if cols >= 1.0 && rows >= 1.0 {
                        s.fit(cols as u16, rows as u16, cx);
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        let down = self.state.clone();
        let drag = self.state.clone();
        let wheel = self.state.clone();
        let key = self.state.clone();
        let focus_down = focus.clone();
        let mut view = div()
            .id(SharedString::from(format!("{id}-view")))
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            // Tab reaches the terminal (and leaves it: the app's Tab binding runs before the terminal sees the key).
            .track_focus(&focus.clone().tab_stop(true))
            .child(measuring)
            .on_key_down(move |ev, _, cx| {
                if handle_key(&key, ev, cx) {
                    cx.stop_propagation();
                }
            })
            .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
                window.focus(&focus_down, cx);
                down.update(cx, |s, cx| {
                    let (row, col, right) = cell_at(s, ev.position);
                    let kind = match ev.click_count {
                        0 | 1 => SelectionKind::Simple,
                        2 => SelectionKind::Word,
                        _ => SelectionKind::Line,
                    };
                    if ev.click_count <= 1 {
                        s.clear_selection(cx);
                        s.begin_selection(kind, row, col, right, cx);
                    } else {
                        s.begin_selection(kind, row, col, right, cx);
                    }
                });
            })
            .on_mouse_move(move |ev, _, cx| {
                if ev.dragging() {
                    drag.update(cx, |s, cx| {
                        let (row, col, right) = cell_at(s, ev.position);
                        s.extend_selection(row, col, right, cx);
                    });
                }
            })
            .on_scroll(move |ev, _, cx| {
                wheel.update(cx, |s, cx| {
                    let lines = match ev.delta {
                        ScrollDelta::Lines(l) => l.y,
                        ScrollDelta::Pixels(p) => f32::from(p.y) / s.cell.1.max(1.0),
                    };
                    s.scroll_remainder += lines;
                    let whole = s.scroll_remainder.trunc();
                    if whole != 0.0 {
                        s.scroll_remainder -= whole;
                        s.scroll_lines(whole as i32, cx);
                    }
                });
            });
        view = view.children(paint_screen(&screen, &theme, cw, ch, font_size, focused));
        pane = pane.child(view.test_id("terminal-view"));

        // ---- the status line
        if let Some(text) = status.text() {
            let failed = matches!(status, TermStatus::Failed(_));
            let can_reconnect = status.can_reconnect();
            let s = self.state.clone();
            let mut line = div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(metrics::S8))
                .px(px(metrics::S12))
                .py(px(metrics::S8))
                .border_t(px(1.0))
                .border_color(sep)
                .child(
                    icon(
                        if failed {
                            "triangle-alert-fill"
                        } else {
                            "info"
                        },
                        13.0,
                        theme.color(if failed {
                            &color::ORANGE
                        } else {
                            &color::TEXT2
                        }),
                    )
                    .point(13.0),
                )
                .child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(if failed {
                            &color::ORANGE_INK
                        } else {
                            &color::TEXT2
                        }))
                        .child(SharedString::from(text)),
                )
                .child(div().flex_1());
            if can_reconnect {
                line = line.child(
                    Button::new(format!("{id}-reconnect"), ButtonRole::Secondary)
                        .size(ButtonSize::Small)
                        .label("Reconnect")
                        .on_click(move |_, _, cx| s.update(cx, |st, cx| st.request_reconnect(cx)))
                        .build(window, cx)
                        .test_id("terminal-reconnect"),
                );
            }
            pane = pane.child(line.test_id("terminal-status"));
        }
        pane.test_id("terminal-pane")
    }
}

/// The cell under a point: row, column and whether the point is in the cell's right half.
fn cell_at(s: &TerminalState, p: gpui::Point<gpui::Pixels>) -> (u16, u16, bool) {
    let (cw, ch) = (s.cell.0.max(1.0), s.cell.1.max(1.0));
    let x = f32::from(p.x - s.origin.x) - PAD;
    let y = f32::from(p.y - s.origin.y) - PAD;
    let col = (x / cw).floor().max(0.0);
    let row = (y / ch).floor().max(0.0);
    let right = (x - col * cw) > cw / 2.0;
    (
        (row as u16).min(s.grid.rows().saturating_sub(1)),
        (col as u16).min(s.grid.columns().saturating_sub(1)),
        right,
    )
}

/// The cells of one screen as positioned boxes: backgrounds and the selection first, then the cursor, then the text.
fn paint_screen(
    screen: &Screen,
    theme: &Theme,
    cw: f32,
    ch: f32,
    font_size: f32,
    focused: bool,
) -> Vec<AnyElement> {
    let mut out: Vec<AnyElement> = Vec::new();
    let fg_default = theme.color(&color::TEXT);
    let bg_default = theme.color(&color::CARD);
    let at = |row: u16, col: u16, cells: u16| {
        div()
            .absolute()
            .left(px(PAD + col as f32 * cw))
            .top(px(PAD + row as f32 * ch))
            .w(px(cells as f32 * cw))
            .h(px(ch))
    };
    for (r, line) in screen.lines.iter().enumerate() {
        for run in &line.runs {
            let mut bg = ansi_colour(run.bg, theme);
            if run.flags.inverse {
                bg = Some(ansi_colour(run.fg, theme).unwrap_or(fg_default));
            }
            if let Some(bg) = bg {
                out.push(at(r as u16, run.col, run.cells).bg(bg).into_any_element());
            }
        }
    }
    for span in &screen.selection {
        let cells = span.col_end.saturating_sub(span.col_start) + 1;
        out.push(
            at(span.row, span.col_start, cells)
                .bg(theme.color(&color::TEXT_SELECTION))
                .into_any_element(),
        );
    }
    if let Some(cur) = screen.cursor {
        if cur.kind != CursorKind::Hidden {
            let accent = theme.color(&color::ACCENT);
            let mut c = at(cur.row, cur.col, 1);
            c = match (cur.kind, focused) {
                (CursorKind::Block, true) => {
                    let mut a = accent;
                    a.a = 0.55;
                    c.bg(a)
                }
                (CursorKind::Block, false) => c.border_1().border_color(accent),
                (CursorKind::Underline, _) => c.h(px(2.0)).mt(px(ch - 2.0)).bg(accent),
                (CursorKind::Beam, _) => c.w(px(2.0)).bg(accent),
                (CursorKind::Hidden, _) => c,
            };
            out.push(c.into_any_element());
        }
    }
    for (r, line) in screen.lines.iter().enumerate() {
        for run in &line.runs {
            if run.text.trim().is_empty() && !run.flags.underline && !run.flags.strikeout {
                continue;
            }
            if run.flags.hidden {
                continue;
            }
            let mut fg = ansi_colour(run.fg, theme);
            if run.flags.inverse {
                fg = Some(ansi_colour(run.bg, theme).unwrap_or(bg_default));
            }
            let mut ink = fg.unwrap_or(fg_default);
            if run.flags.dim {
                ink.a *= 0.6;
            }
            let mut el = at(r as u16, run.col, run.cells)
                .font_family("JetBrains Mono")
                .text_size(px(font_size))
                .line_height(px(ch))
                .whitespace_nowrap()
                .text_color(ink)
                .child(SharedString::from(run.text.clone()));
            if run.flags.bold {
                el = el.font_weight(FontWeight::BOLD);
            }
            if run.flags.italic {
                el = el.italic();
            }
            if run.flags.underline {
                el = el.underline();
            }
            if run.flags.strikeout {
                el = el.line_through();
            }
            out.push(el.into_any_element());
        }
    }
    out
}
