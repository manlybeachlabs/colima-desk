// Colima Desk's own: written for castle_kit (MIT).
//! The log view you draw: the virtualised lines (GPUI's `list`, which measures only the rows near the screen, so wrap works with
//! 100,000 lines), the empty and error states, the footer notes, and the toolbar of the Logs tab.

use super::model::*;
use super::state::{LogViewState, StreamState};
use crate::text_fit::text_width;
use crate::toolbar::{overflow_more, OverflowLook, OverflowRow};
use crate::{
    icon, test_id::TestIdExt as _, text_field, text_style, Button, ButtonRole, ButtonSize,
    ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};

type ToolbarAct = Box<dyn Fn(&mut LogViewState, &mut gpui::Context<LogViewState>)>;
use gpui::{
    combine_highlights, div, list, prelude::*, px, AnyElement, App, ElementId, Entity, FontWeight,
    HighlightStyle, IntoElement, MouseButton, SharedString, StyledText, Window,
};
use std::ops::Range;
use std::rc::Rc;

/// The room a row keeps at its sides (`CastleSpace.l`).
pub const ROW_PAD: f32 = 16.0;
/// A row's line height as a multiple of the text size (Swift: the font's own plus a 2 pt line spacing).
const LINE_FACTOR: f32 = 1.45;

/// The command key of the system: ⌘ on the Mac, Ctrl elsewhere.
fn secondary(m: &gpui::Modifiers) -> bool {
    m.platform || m.control
}

/// The lines, the empty state, the error screen and the footer notes of the Logs tab. `LogView::new("logs", &state)`.
#[derive(IntoElement)]
pub struct LogView {
    id: SharedString,
    state: Entity<LogViewState>,
}

impl LogView {
    pub fn new(id: impl Into<SharedString>, state: &Entity<LogViewState>) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
        }
    }
}

fn style_for(c: AnsiColour, theme: &crate::Theme) -> gpui::Hsla {
    theme.color(match c {
        AnsiColour::Red => &color::RED_INK,
        AnsiColour::Green => &color::GREEN_INK,
        AnsiColour::Yellow => &color::ORANGE_INK,
        AnsiColour::Blue | AnsiColour::Cyan => &color::LINK,
        AnsiColour::Magenta => &color::ACCENT,
        AnsiColour::Grey => &color::TEXT3,
    })
}

fn highlight(range: Range<usize>, style: HighlightStyle) -> (Range<usize>, HighlightStyle) {
    (range, style)
}

/// One row's text with its styled spans.
fn row_styled(
    row: &RowText,
    stderr: bool,
    source: Option<&str>,
    current_hit: Option<usize>,
    theme: &crate::Theme,
) -> StyledText {
    let mut base: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    if let Some(r) = &row.time {
        base.push(highlight(
            r.clone(),
            HighlightStyle {
                color: Some(theme.color(&color::TEXT3)),
                ..Default::default()
            },
        ));
    }
    if let (Some(r), Some(_)) = (&row.source, source) {
        base.push(highlight(
            r.clone(),
            HighlightStyle {
                color: Some(theme.color(&color::TEXT)),
                ..Default::default()
            },
        ));
    }
    if stderr {
        base.push(highlight(
            row.body.clone(),
            HighlightStyle {
                color: Some(theme.color(&color::RED_INK)),
                ..Default::default()
            },
        ));
    } else {
        for (r, c, bold) in &row.coloured {
            base.push(highlight(
                r.clone(),
                HighlightStyle {
                    color: c.map(|c| style_for(c, theme)),
                    font_weight: bold.then_some(FontWeight::BOLD),
                    ..Default::default()
                },
            ));
        }
    }
    let mut hit_spans = Vec::new();
    for (i, r) in row.hits.iter().enumerate() {
        let bg = if current_hit == Some(i) {
            let mut c = theme.color(&color::ORANGE);
            c.a = 0.55;
            c
        } else {
            theme.color(&color::ORANGE_BG)
        };
        hit_spans.push(highlight(
            r.clone(),
            HighlightStyle {
                background_color: Some(bg),
                ..Default::default()
            },
        ));
    }
    StyledText::new(SharedString::from(row.text.clone()))
        .with_highlights(combine_highlights(base, hit_spans))
}

impl RenderOnce for LogView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let id = self.id.clone();
        let st = self.state.read(cx);
        let focus = st.focus.clone();
        let empty = st.shown_count() == 0;
        let stream = st.stream.clone();
        let combined = st.is_combined();
        let buf_empty = st.buffer.is_empty();
        let list_state = st.list.clone();
        let notes = footer_notes(st, &id, combined);

        let body: AnyElement = if let (StreamState::Failed(message), true) = (&stream, buf_empty) {
            let state = self.state.clone();
            error_screen(
                format!("{id}-error"),
                "Can't read the logs",
                message.clone(),
                None,
                move |_, cx| state.update(cx, |s, cx| s.request_reconnect(cx)),
                window,
                cx,
            )
            .into_any_element()
        } else if empty {
            let (title, sentence) = match (&stream, buf_empty, combined) {
                (StreamState::Ended, true, true) => {
                    ("No log output", "The project's containers wrote nothing.")
                }
                (StreamState::Ended, true, false) => {
                    ("No log output", "The container wrote nothing.")
                }
                (_, true, true) => (
                    "No log output yet",
                    "Lines show here as the project's containers write them.",
                ),
                (_, true, false) => (
                    "No log output yet",
                    "Lines show here as the container writes them.",
                ),
                _ => ("No lines from this service", "Pick another service."),
            };
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(metrics::S8))
                .child(
                    text_style(div(), TextStyle::BodyMedium)
                        .text_size(px(15.0))
                        .text_color(theme.color(&color::TEXT))
                        .child(title),
                )
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT2))
                        .child(sentence),
                )
                .test_id(format!("{id}-empty"))
                .into_any_element()
        } else {
            let state = self.state.clone();
            let row_id = id.clone();
            let rows = list(list_state.clone(), move |ix, _window, cx| {
                row(&state, &row_id, ix, cx)
            })
            .size_full();
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .py(px(metrics::S4))
                .overflow_hidden()
                .relative()
                .child(rows)
                .child(crate::scroll_indicator::scroll_indicator(
                    SharedString::from(format!("{id}-scroll-indicator")),
                    list_state.clone(),
                    theme.color(&color::TEXT),
                    window,
                    cx,
                ))
                .test_id(format!("{id}-list"))
                .into_any_element()
        };

        let footer = if notes.is_empty() {
            None
        } else {
            let state = self.state.clone();
            let can_reconnect = matches!(stream, StreamState::Ended | StreamState::Failed(_));
            let mut f = div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(metrics::S12))
                .px(px(ROW_PAD))
                .py(px(metrics::S8))
                .bg(theme.color(&color::CARD));
            for (nid, text) in notes {
                f = f.child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT2))
                        .child(SharedString::from(text))
                        .test_id(nid),
                );
            }
            f = f.child(div().flex_1());
            if can_reconnect {
                f = f.child(
                    Button::new(format!("{id}-reconnect"), ButtonRole::Primary)
                        .size(ButtonSize::Small)
                        .label("Reconnect")
                        .on_click(move |_, _, cx| state.update(cx, |s, cx| s.request_reconnect(cx)))
                        .build(window, cx)
                        .test_id(format!("{id}-reconnect")),
                );
            }
            Some(f)
        };

        let key_state = self.state.clone();
        div()
            .id(ElementId::from(SharedString::from(format!("{id}-view"))))
            .track_focus(&focus)
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.color(&color::PAGE))
            .on_key_down(move |ev, window, cx| {
                let m = ev.keystroke.modifiers;
                if !secondary(&m) && ev.keystroke.key != "escape" {
                    return;
                }
                let key = ev.keystroke.key.as_str();
                let handled = key_state.update(cx, |s, cx| match (key, m.shift) {
                    ("f", false) => {
                        s.focus_search(window, cx);
                        true
                    }
                    ("g", false) => {
                        s.next_match(cx);
                        true
                    }
                    ("g", true) => {
                        s.previous_match(cx);
                        true
                    }
                    ("c", true) => {
                        let sel = std::mem::take(&mut s.selection);
                        s.copy(cx);
                        s.selection = sel;
                        true
                    }
                    ("c", false) if !s.selection.is_empty() => {
                        s.copy(cx);
                        true
                    }
                    ("a", false) => {
                        s.select_all(cx);
                        true
                    }
                    ("s", false) => {
                        s.request_save(cx);
                        true
                    }
                    ("k", false) => {
                        s.request_clear(cx);
                        true
                    }
                    ("=" | "+", _) => {
                        s.bigger(cx);
                        true
                    }
                    ("-", _) => {
                        s.smaller(cx);
                        true
                    }
                    ("0", _) => {
                        s.actual_size(cx);
                        true
                    }
                    ("escape", _) => {
                        s.clear_selection(cx);
                        true
                    }
                    _ => false,
                });
                if handled {
                    cx.stop_propagation();
                }
            })
            .child(body)
            .children(footer)
            .test_id(id.to_string())
    }
}

/// One row of the list.
fn row(state: &Entity<LogViewState>, id: &str, ix: usize, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let st = state.read(cx);
    let Some(line) = st.shown_line(ix) else {
        return div().into_any_element();
    };
    let line_id = line.id;
    let hits = st.buffer.matches_in(line_id);
    let current = st.buffer.current_match();
    let current_hit = current.and_then(|c| hits.iter().position(|h| *h == c));
    let rt = row_text(&line.entry, &line.plain, st.timestamps, st.colours, hits);
    let styled = row_styled(
        &rt,
        line.entry.stderr,
        line.entry.source.as_deref(),
        current_hit,
        &theme,
    );
    let selected = st.selection.contains(&line_id);
    let marked = current.is_some_and(|c| c.id == line_id);
    let size = st.text_size;
    let wrap = st.wrap;
    let focus = st.focus.clone();
    let fill = if selected {
        Some(theme.color(&color::ROW_SELECTED))
    } else if marked {
        Some(theme.color(&color::ACCENT_SOFT))
    } else {
        None
    };
    let state = state.clone();
    let mut text = text_style(div(), TextStyle::Mono)
        .text_size(px(size))
        .line_height(px((size * LINE_FACTOR).round()))
        .text_color(theme.color(&color::TEXT))
        .child(styled);
    if wrap {
        text = text.w_full();
    } else {
        text = text.whitespace_nowrap();
    }
    let mut el = div()
        .id(ElementId::from(SharedString::from(format!(
            "{id}-row-{line_id}"
        ))))
        .w_full()
        .px(px(ROW_PAD))
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            window.focus(&focus, cx);
            let m = ev.modifiers;
            state.update(cx, |s, cx| {
                s.click_line(line_id, secondary(&m), m.shift, cx)
            });
        })
        .child(text);
    if let Some(fill) = fill {
        el = el.bg(fill);
    }
    el.test_id(format!("{id}-row-{line_id}")).into_any_element()
}

fn footer_notes(st: &LogViewState, id: &str, combined: bool) -> Vec<(String, String)> {
    let mut notes = Vec::new();
    if *st.stream() == StreamState::Ended {
        notes.push((
            format!("{id}-ended-note"),
            if combined {
                "Every container of the project stopped".to_string()
            } else {
                "The container stopped".to_string()
            },
        ));
    }
    if let StreamState::Failed(m) = st.stream() {
        if !st.buffer.is_empty() {
            notes.push((format!("{id}-failed-note"), m.clone()));
        }
    }
    if !st.following && st.new_while_paused > 0 {
        let n = st.new_while_paused;
        notes.push((
            format!("{id}-new-lines"),
            format!("{n} new line{}", if n == 1 { "" } else { "s" }),
        ));
    }
    if st.dropped_lines() > 0 {
        notes.push((
            format!("{id}-dropped-note"),
            format!(
                "Older lines were left out (showing the newest {})",
                group_digits(st.buffer.capacity())
            ),
        ));
    }
    notes
}

/// 10000 -> "10,000".
pub fn group_digits(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

// ---- toolbar

/// The Logs tab's bar: search with the match count and next and previous, the Time, Colours and Wrap switches, Follow or Pause, Copy,
/// Save and Clear. With `compact` the buttons are icons only (the full bar when it fits, else the same buttons as icons: the page
/// measures and chooses).
#[derive(IntoElement)]
pub struct LogToolbar {
    id: SharedString,
    state: Entity<LogViewState>,
    compact: Option<bool>,
}

/// How the Logs tab's bar is drawn in the room it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarLevel {
    /// Buttons with their words.
    Labels,
    /// The same buttons as round icons.
    Icons,
    /// Follow and Copy as icons; Time, Colours, Wrap, Save and Clear in a "…" menu.
    Overflow,
}

/// A tip with the platform's shortcut for ⌘`key` (or ⇧⌘`key`): "Next match  Ctrl+G".
fn chorded(words: &str, key: &str, shift: bool) -> crate::Tip {
    let mut chord = crate::key_chord::KeyChord::cmd(key);
    if shift {
        chord = chord.shift();
    }
    crate::Tip::new(words.to_string()).chord(chord.display(crate::key_chord::Platform::current()))
}

/// The least width the search field keeps.
const SEARCH_MIN: f32 = 120.0;
/// A round arrow button of the bar (`ButtonRole::RoundIcon`).
const ARROW_SIDE: f32 = 30.0;
/// A button of the bar with only its icon (a pill 46 points wide).
const ICON_SIDE: f32 = 46.0;

/// The width the full bar (labels on its buttons) needs; narrower than this it shows the same buttons as icons.
pub const FULL_BAR_WIDTH: f32 = 1040.0;

impl LogToolbar {
    pub fn new(id: impl Into<SharedString>, state: &Entity<LogViewState>) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            compact: None,
        }
    }
    /// Forces the icon-only bar (`true`) or the one with labels (`false`); by default the bar chooses by its own width.
    pub fn compact(mut self, on: bool) -> Self {
        self.compact = Some(on);
        self
    }
}

impl RenderOnce for LogToolbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let id = self.id.clone();
        let st = self.state.read(cx);
        let width = st.toolbar_width;
        let following = st.following;
        let (wrap, time, colours) = (st.wrap, st.timestamps, st.colours);
        let has_lines = !st.buffer.is_empty();
        let has_matches = st.match_count() > 0;
        let summary = st.search_summary();
        let level = match self.compact {
            Some(true) => BarLevel::Icons,
            Some(false) => BarLevel::Labels,
            None if width <= 0.0 || width >= FULL_BAR_WIDTH => BarLevel::Labels,
            None => {
                // The buttons as icons need: both paddings, the search at its least, the count of matches, the two arrows, the service
                // button when there is one, and the seven round buttons; when they do not fit the less used go behind a "…".
                let summary_w = summary
                    .as_ref()
                    .map(|t| text_width(window, t, TextStyle::Caption) + metrics::S8)
                    .unwrap_or(0.0);
                let service_w = if st.members.is_empty() { 0.0 } else { 140.0 };
                let need = 2.0 * ROW_PAD
                    + SEARCH_MIN
                    + summary_w
                    + 2.0 * (ARROW_SIDE + metrics::S8)
                    + service_w
                    + 7.0 * (ICON_SIDE + metrics::S8);
                if width >= need {
                    BarLevel::Icons
                } else {
                    BarLevel::Overflow
                }
            }
        };
        let compact = level != BarLevel::Labels;
        let overflow = level == BarLevel::Overflow;
        let copied = st.copied;
        let members = st.members.clone();
        let filter = st.filter.clone();
        let search = st.search.clone();
        let field = text_field(&search).icon("search").build(window, cx);

        let measure = self.state.clone();
        let measuring = gpui::canvas(
            move |bounds, _, cx| {
                let w = f32::from(bounds.size.width);
                measure.update(cx, |s, cx| {
                    if (s.toolbar_width - w).abs() > 0.5 {
                        s.toolbar_width = w;
                        cx.notify();
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let mut bar = div()
            .relative()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(metrics::S8))
            .px(px(ROW_PAD))
            .py(px(metrics::S8))
            .border_b(px(1.0))
            .border_color(theme.color(&color::SEP))
            .bg(theme.color(&color::PAGE))
            .child(measuring)
            .child(
                div()
                    .flex_1()
                    .min_w(px(SEARCH_MIN))
                    .max_w(px(240.0))
                    .child(field)
                    .test_id(format!("{id}-search")),
            );
        if let Some(text) = summary {
            let ink = if has_matches {
                color::TEXT2
            } else {
                color::ORANGE_INK
            };
            bar = bar.child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&ink))
                    .whitespace_nowrap()
                    .child(SharedString::from(text))
                    .test_id(format!("{id}-search-summary")),
            );
        }
        let s = self.state.clone();
        bar = bar.child(
            Button::new(format!("{id}-previous"), ButtonRole::RoundIcon)
                .glyph("chevron-up")
                .tip(chorded("Previous match", "g", true))
                .disabled(!has_matches)
                .on_click(move |_, _, cx| s.update(cx, |s, cx| s.previous_match(cx)))
                .build(window, cx)
                .test_id(format!("{id}-previous")),
        );
        let s = self.state.clone();
        bar = bar.child(
            Button::new(format!("{id}-next"), ButtonRole::RoundIcon)
                .glyph("chevron-down")
                .tip(chorded("Next match", "g", false))
                .disabled(!has_matches)
                .on_click(move |_, _, cx| s.update(cx, |s, cx| s.next_match(cx)))
                .build(window, cx)
                .test_id(format!("{id}-next")),
        );
        bar = bar.child(div().flex_1());

        if !members.is_empty() {
            let s = self.state.clone();
            let title = filter.clone().unwrap_or_else(|| "All Services".into());
            let all = members.clone();
            let current = filter.clone();
            bar = bar.child(
                Button::new(format!("{id}-service"), ButtonRole::Secondary)
                    .label(SharedString::from(title))
                    .trailing_glyph("chevrons-up-down")
                    .on_click(move |_, _, cx| {
                        // The next service in turn, then every service again.
                        let next = match &current {
                            None => all.first().cloned(),
                            Some(c) => {
                                let at = all.iter().position(|m| m == c).unwrap_or(0);
                                all.get(at + 1).cloned()
                            }
                        };
                        s.update(cx, |s, cx| s.set_service_filter(next, cx));
                    })
                    .build(window, cx)
                    .test_id(format!("{id}-service")),
            );
        }

        // The four switches draw an icon that says what they do, in the accent fill while on (docs/spec-design-forms.md,
        // "Icon-only controls"): Follow, Time, Colours and Wrap. Their tooltip and accessible label say the state ("Follow new lines: on").
        let switch = |bar: gpui::Div,
                      name: &str,
                      glyph: &'static str,
                      words: &str,
                      on: bool,
                      window: &mut Window,
                      cx: &mut App,
                      act: ToolbarAct|
         -> gpui::Div {
            let s = self.state.clone();
            let said = format!("{words}: {}", if on { "on" } else { "off" });
            let b = Button::new(
                format!("{id}-{}", name.to_lowercase()),
                if on {
                    ButtonRole::Primary
                } else {
                    ButtonRole::Secondary
                },
            )
            .glyph(glyph)
            .on(on)
            .tip(said.clone())
            .on_click(move |_, _, cx| s.update(cx, |s, cx| act(s, cx)));
            let b = if compact {
                b
            } else {
                b.label(name.to_string())
            };
            bar.child(
                b.build(window, cx)
                    .test_id(format!("{id}-{}", name.to_lowercase()))
                    .text(said),
            )
        };
        if !overflow {
            bar = switch(
                bar,
                "Time",
                "clock",
                "Timestamps",
                time,
                window,
                cx,
                Box::new(move |s, cx| s.set_timestamps(!time, cx)),
            );
            bar = switch(
                bar,
                "Colours",
                "paintbrush",
                "Colours",
                colours,
                window,
                cx,
                Box::new(move |s, cx| s.set_colours(!colours, cx)),
            );
            bar = switch(
                bar,
                "Wrap",
                "text-wrap",
                "Wrap long lines",
                wrap,
                window,
                cx,
                Box::new(move |s, cx| s.set_wrap(!wrap, cx)),
            );
        }

        bar = switch(
            bar,
            "Follow",
            "arrow-down-to-line",
            "Follow new lines",
            following,
            window,
            cx,
            Box::new(|s, cx| s.toggle_follow(cx)),
        );

        let action = |bar: gpui::Div,
                      name: &'static str,
                      glyph: &'static str,
                      tip: crate::Tip,
                      enabled: bool,
                      window: &mut Window,
                      cx: &mut App,
                      act: ToolbarAct|
         -> gpui::Div {
            let s = self.state.clone();
            let b = Button::new(
                format!("{id}-{}", name.to_lowercase()),
                ButtonRole::Secondary,
            )
            .glyph(glyph)
            .tip(tip)
            .disabled(!enabled)
            .on_click(move |_, _, cx| s.update(cx, |s, cx| act(s, cx)));
            let b = if compact { b } else { b.label(name) };
            bar.child(
                b.build(window, cx)
                    .test_id(format!("{id}-{}", name.to_lowercase())),
            )
        };
        let (label, glyph) = if copied {
            ("Copied", "check")
        } else {
            ("Copy", "copy")
        };
        let _ = label;
        bar = action(
            bar,
            "Copy",
            glyph,
            crate::Tip::new(if copied { "Copied" } else { "Copy log" }),
            has_lines,
            window,
            cx,
            Box::new(|s, cx| {
                let sel = std::mem::take(&mut s.selection);
                s.copy(cx);
                s.selection = sel;
            }),
        );
        if !overflow {
            bar = action(
                bar,
                "Save",
                "download",
                chorded("Save log…", "s", false),
                has_lines,
                window,
                cx,
                Box::new(|s, cx| s.request_save(cx)),
            );
            bar = action(
                bar,
                "Clear",
                "trash",
                chorded("Clear log…", "k", false),
                has_lines,
                window,
                cx,
                Box::new(|s, cx| s.request_clear(cx)),
            );
        } else {
            let (st1, st2, st3) = (self.state.clone(), self.state.clone(), self.state.clone());
            let st4 = self.state.clone();
            let st5 = self.state.clone();
            let rows = vec![
                OverflowRow {
                    label: "Time".into(),
                    icon: None,
                    checked: time,
                    enabled: true,
                    on_pick: Rc::new(move |_, cx| {
                        st1.update(cx, |s, cx| s.set_timestamps(!time, cx))
                    }),
                },
                OverflowRow {
                    label: "Colours".into(),
                    icon: None,
                    checked: colours,
                    enabled: true,
                    on_pick: Rc::new(move |_, cx| {
                        st2.update(cx, |s, cx| s.set_colours(!colours, cx))
                    }),
                },
                OverflowRow {
                    label: "Wrap".into(),
                    icon: None,
                    checked: wrap,
                    enabled: true,
                    on_pick: Rc::new(move |_, cx| st3.update(cx, |s, cx| s.set_wrap(!wrap, cx))),
                },
                OverflowRow {
                    label: "Save".into(),
                    icon: Some("download"),
                    checked: false,
                    enabled: has_lines,
                    on_pick: Rc::new(move |_, cx| st4.update(cx, |s, cx| s.request_save(cx))),
                },
                OverflowRow {
                    label: "Clear".into(),
                    icon: Some("trash"),
                    checked: false,
                    enabled: has_lines,
                    on_pick: Rc::new(move |_, cx| st5.update(cx, |s, cx| s.request_clear(cx))),
                },
            ];
            bar = bar.child(overflow_more(
                &format!("{id}-more"),
                &format!("{id}-more"),
                rows,
                OverflowLook::Round,
                window,
                cx,
            ));
        }
        let _ = icon;
        bar
    }
}

/// The error screen of a page (`ErrorScreen` in `Components/Notice.swift`): a warning tile, a title, one sentence, "Try Again" and, when
/// there is more to say, "Details" (which shows `details` under the buttons).
pub fn error_screen(
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    sentence: impl Into<SharedString>,
    details: Option<SharedString>,
    on_retry: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let theme = cx.theme();
    let id: SharedString = id.into();
    let open = window.use_keyed_state(
        ElementId::from(SharedString::from(format!("{id}-details-open"))),
        cx,
        |_, _| false,
    );
    let shown = *open.read(cx);
    let mut buttons = div().flex().flex_row().gap(px(metrics::S8)).child(
        Button::new(format!("{id}-retry"), ButtonRole::Primary)
            .label("Try Again")
            .on_click(move |_, window, cx| on_retry(window, cx))
            .build(window, cx),
    );
    if details.is_some() {
        buttons = buttons.child(
            Button::new(format!("{id}-details"), ButtonRole::Secondary)
                .label("Details")
                .on_click(move |_, window, cx| {
                    open.update(cx, |v, _| *v = !*v);
                    window.refresh();
                })
                .build(window, cx),
        );
    }
    let mut col = div()
        .id(ElementId::from(id.clone()))
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(metrics::S12))
        .child(
            div()
                .size(px(56.0))
                .rounded(px(14.0))
                .bg(theme.color(&color::ORANGE_BG))
                .flex()
                .items_center()
                .justify_center()
                .child(icon("triangle-alert", 28.0, theme.color(&color::ORANGE_INK)).point(28.0)),
        )
        .child(
            text_style(div(), TextStyle::Title)
                .text_size(px(17.0))
                .text_color(theme.color(&color::TEXT))
                .child(title.into()),
        )
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .max_w(px(360.0))
                .text_center()
                .child(sentence.into()),
        )
        .child(buttons);
    if let (true, Some(d)) = (shown, details) {
        col = col.child(
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(&color::TEXT2))
                .max_w(px(360.0))
                .text_center()
                .child(d),
        );
    }
    col.test_id(id.to_string())
}
