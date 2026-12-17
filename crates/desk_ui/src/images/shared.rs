// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! What the Images, Volumes and Networks pages share: the row look, the detail cards, the engine-off and error screens, the toast
//! and note, the search-and-sort bar, the Files tab and the confirm dialog. (A small set of widgets only these three pages need, so
//! they live here, in the folder the three pages' job owns.)

use castle_kit::TipExt as _;
use castle_kit::{
    compact_menu, icon,
    pill::Tone,
    sheet::{Sheet, SheetButton, SheetWidth},
    symbols::Weight,
    test_id::TestIdExt as _,
    text_badge, text_style, toast, Button, ButtonRole, CompactItem, FieldEditor, Theme,
    ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{DeskError, ErrorCode, FileKind};
use desk_state::images::{fmt, FilesState};
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, Context, Entity, SharedString, Window,
};
use std::rc::Rc;

pub type PickFn = Rc<dyn Fn(usize, &mut Window, &mut App)>;
pub type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
/// A press with no event of its own (the sort button's, by pointer or by key).
pub type Press = Rc<dyn Fn(&mut Window, &mut App)>;

/// A click handler that sends `action` to the view `me`: `dispatch(view, action, cx)`.
pub fn send<V: 'static, A: Clone + 'static>(
    me: &Entity<V>,
    action: A,
    dispatch: fn(&mut V, A, &mut Context<V>),
) -> Click {
    let me = me.clone();
    Rc::new(move |_, _, app| {
        let a = action.clone();
        me.update(app, |v, cx| dispatch(v, a, cx));
    })
}

/// The 32 pt tile of a row: a quiet fill with the resource's glyph.
pub fn tile(glyph: &'static str, theme: &Theme) -> gpui::Div {
    div()
        .flex_none()
        .size(px(32.0))
        .rounded(px(8.0))
        .bg(theme.color(&color::FILL))
        .flex()
        .items_center()
        .justify_center()
        // Swift `ListRow`: `Image(systemName:).font(.system(size: callout))`.
        .child(
            icon(glyph, 16.0, theme.color(&color::TEXT2))
                .point(15.0)
                .weight(Weight::Regular),
        )
}

/// The name cell of a list row: tile, a name over a quiet second line.
pub fn name_cell(glyph: &'static str, title: &str, subtitle: &str, cx: &App) -> AnyElement {
    name_cell_with_badge(glyph, title, subtitle, None, cx)
}

/// The name cell with a small badge at its end (the architecture of an image that is not the engine's own). The badge lives in the cell, not
/// in a column of its own, so the rows without one keep the room for their words.
pub fn name_cell_with_badge(
    glyph: &'static str,
    title: &str,
    subtitle: &str,
    badge: Option<(&str, Tone)>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .child(tile(glyph, &theme))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    text_style(div(), TextStyle::BodyMedium)
                        .text_color(theme.color(&color::TEXT))
                        .truncate()
                        .child(title.to_string()),
                )
                .child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT2))
                        .truncate()
                        .child(subtitle.to_string()),
                ),
        )
        .children(badge.map(|(text, tone)| {
            div()
                .flex_none()
                .child(text_badge(text, tone, false, &theme))
                .test_id(format!("badge.{title}"))
                .text(text.to_string())
        }))
        .into_any_element()
}

/// The room a size keeps free at the right of its cell: the table's cell margin (8) and the delete button that always sits over the
/// row's end (48 wide, with its fill), or the last letter ("8.4 MB") is hidden under it.
pub const FIGURE_RIGHT_ROOM: f32 = 52.0;
/// The Size column: the widest figure ("888.8 MB") and that room.
pub const SIZE_COLUMN: f32 = 112.0;

/// A quiet right-aligned figure (a size).
pub fn figure_cell(text: &str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .w_full()
        .pr(px(FIGURE_RIGHT_ROOM - 8.0))
        .flex()
        .justify_end()
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .whitespace_nowrap()
                .child(text.to_string()),
        )
        .into_any_element()
}

/// "In Use" / "Unused" group title.
pub fn section_title(text: &str, theme: &Theme) -> gpui::Div {
    div().pl(px(4.0)).pb(px(6.0)).child(
        text_style(div(), TextStyle::CaptionSemibold)
            .text_color(theme.color(&color::TEXT2))
            .child(text.to_string()),
    )
}

/// What a detail row shows at its right.
pub enum Value {
    Text(String),
    Bold(String),
    Mono(String),
    Element(AnyElement),
}

pub struct Row {
    pub label: String,
    pub value: Value,
    pub id: Option<String>,
}

impl Row {
    pub fn text(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: Value::Text(value.into()),
            id: None,
        }
    }
    pub fn bold(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: Value::Bold(value.into()),
            id: None,
        }
    }
    pub fn mono(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: Value::Mono(value.into()),
            id: None,
        }
    }
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
}

fn value_el(v: Value, theme: &Theme) -> AnyElement {
    match v {
        Value::Text(t) => text_style(div(), TextStyle::Body)
            .text_color(theme.color(&color::TEXT2))
            .child(t)
            .into_any_element(),
        Value::Bold(t) => text_style(div(), TextStyle::BodySemibold)
            .text_color(theme.color(&color::TEXT))
            .child(t)
            .into_any_element(),
        Value::Mono(t) => text_style(div(), TextStyle::Mono)
            .text_color(theme.color(&color::TEXT2))
            .min_w_0()
            .truncate()
            .child(t)
            .into_any_element(),
        Value::Element(e) => e,
    }
}

/// The white card of a detail pane: a label at the left, the value at the right, a hairline between rows.
pub fn info_card(rows: Vec<Row>, cx: &App) -> gpui::Div {
    let theme = cx.theme();
    let count = rows.len();
    let mut card = div()
        .flex()
        .flex_col()
        .rounded(px(metrics::RADIUS_CARD))
        .bg(theme.color(&color::CARD))
        .border(px(0.5))
        .border_color(theme.color(&color::SEP))
        .px(px(14.0));
    for (i, row) in rows.into_iter().enumerate() {
        let mut el = div()
            .min_h(px(38.0))
            .py(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT))
                    .flex_none()
                    .child(row.label),
            )
            .child(value_el(row.value, &theme));
        if i + 1 < count {
            el = el.border_b(px(0.5)).border_color(theme.color(&color::SEP));
        }
        card = card.child(match row.id {
            Some(id) => el.test_id(id).into_any_element(),
            None => el.into_any_element(),
        });
    }
    card
}

/// The plain label/value grid of the Images Info tab (label grey at the left, value in ink).
pub fn kv_grid(rows: Vec<Row>, cx: &App) -> gpui::Div {
    let theme = cx.theme();
    let mut grid = div().flex().flex_col().gap(px(8.0));
    for row in rows {
        let value = match row.value {
            Value::Text(t) | Value::Bold(t) => text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT))
                .child(t)
                .into_any_element(),
            Value::Mono(t) => text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT))
                .child(t)
                .into_any_element(),
            other => value_el(other, &theme),
        };
        let line = div()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(16.0))
            .child(
                div().w(px(96.0)).flex_none().child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT2))
                        .child(row.label),
                ),
            )
            .child(div().min_w_0().child(value));
        grid = grid.child(match row.id {
            Some(id) => line.test_id(id).into_any_element(),
            None => line.into_any_element(),
        });
    }
    grid
}

/// A card section: a small title over a card.
pub fn section(title: &str, card: impl IntoElement, theme: &Theme) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .child(section_title(title, theme))
        .child(card)
}

/// A card row with the name at the left and a button or chevron at the right.
pub fn link_card(rows: Vec<(String, Option<String>, Click, String)>, cx: &App) -> gpui::Div {
    let theme = cx.theme();
    let count = rows.len();
    let mut card = div()
        .flex()
        .flex_col()
        .rounded(px(metrics::RADIUS_CARD))
        .bg(theme.color(&color::CARD))
        .border(px(0.5))
        .border_color(theme.color(&color::SEP))
        .px(px(14.0));
    for (i, (title, button, click, id)) in rows.into_iter().enumerate() {
        let button_less = button.is_none();
        let row_click = Some(click.clone());
        let trailing: AnyElement = match button {
            Some(label) => Button::new(SharedString::from(id.clone()), ButtonRole::Secondary)
                .label(label)
                .on_click(move |e, w, c| click(e, w, c))
                .test_id(id.clone())
                .into_any_element(),
            // Swift `NetworkDetailView`: `chevron.right` at `.castle(.caption)` (11).
            None => icon("chevron-right", 12.0, theme.color(&color::TEXT3))
                .point(11.0)
                .weight(Weight::Regular)
                .into_any_element(),
        };
        let whole_row = button_less;
        let mut row = div()
            .id(SharedString::from(format!("{id}-row")))
            .min_h(px(38.0))
            .py(px(6.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT))
                    .child(title),
            )
            .child(trailing);
        if let Some(c) = row_click.filter(|_| whole_row) {
            row = row.cursor_pointer().on_click(move |e, w, a| c(e, w, a));
        }
        if i + 1 < count {
            row = row.border_b(px(0.5)).border_color(theme.color(&color::SEP));
        }
        card = card.child(if button_less {
            row.test_id(id.clone()).into_any_element()
        } else {
            row.into_any_element()
        });
    }
    card
}

/// The centred screen of an error, an engine-off state or a wait: a glyph tile, a title, one sentence, buttons.
pub struct StatusScreen {
    pub id: String,
    pub glyph: &'static str,
    pub warn: bool,
    pub title: String,
    pub message: String,
    pub buttons: Vec<AnyElement>,
    pub detail: Option<String>,
}

impl StatusScreen {
    pub fn build(self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let (tile_bg, ink) = if self.warn {
            (
                theme.color(&color::ORANGE_BG),
                theme.color(&color::ORANGE_INK),
            )
        } else {
            (theme.color(&color::FILL), theme.color(&color::TEXT2))
        };
        let mut column = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .size(px(56.0))
                    .rounded(px(14.0))
                    .bg(tile_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    // Swift `EmptyListView`: 20 medium; `ErrorScreen`: 28 regular.
                    .child(if self.warn {
                        icon(self.glyph, 26.0, ink)
                            .point(28.0)
                            .weight(Weight::Regular)
                    } else {
                        icon(self.glyph, 26.0, ink)
                            .point(20.0)
                            .weight(Weight::Medium)
                    }),
            )
            .child(
                text_style(
                    div(),
                    if self.warn {
                        TextStyle::Title
                    } else {
                        TextStyle::CalloutSemibold
                    },
                )
                .text_color(theme.color(&color::TEXT))
                .mt(px(6.0))
                .child(self.title),
            )
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT2))
                    .max_w(px(420.0))
                    .text_center()
                    .child(self.message.clone()),
            );
        if let Some(d) = self.detail.filter(|d| *d != self.message) {
            column = column.child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::TEXT3))
                    .max_w(px(520.0))
                    .text_center()
                    .child(d),
            );
        }
        if !self.buttons.is_empty() {
            column = column.child(
                div()
                    .mt(px(10.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .children(self.buttons),
            );
        }
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(column)
            .test_id(self.id)
            .into_any_element()
    }
}

/// What kind of engine-off screen an error is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineKind {
    Stopped,
    NoMachine,
    NoColima,
}

pub fn engine_kind(error: &DeskError) -> Option<EngineKind> {
    match error.code {
        ErrorCode::MachineNotRunning | ErrorCode::DockerUnreachable => Some(EngineKind::Stopped),
        ErrorCode::MachineNotFound | ErrorCode::TargetNotFound => Some(EngineKind::NoMachine),
        ErrorCode::ColimaNotInstalled => Some(EngineKind::NoColima),
        _ => None,
    }
}

/// A short toast at the foot of the page.
pub fn toast_layer(text: &str, theme: &Theme) -> AnyElement {
    div()
        .absolute()
        .bottom(px(24.0))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            toast(text.to_string(), theme)
                .test_id("toast")
                .text(text.to_string()),
        )
        .into_any_element()
}

/// The sentence box under the toolbar ("Freed 88 MB · 1 image removed") with its dismiss.
pub fn note_line(text: &str, id: &str, dismiss: Click, theme: &Theme) -> AnyElement {
    div()
        .mx(px(16.0))
        .my(px(8.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(10.0))
        .bg(theme.color(&color::GREEN_BG))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::GREEN_INK))
                .child(text.to_string()),
        )
        .child(
            div()
                .id(SharedString::from(id.to_string()))
                .cursor_pointer()
                .on_click(move |e, w, c| dismiss(e, w, c))
                // Swift draws a "Dismiss" text button here; the symbol says so in its tooltip.
                .tip("Dismiss")
                .child(icon("x", 12.0, theme.color(&color::GREEN_INK)).lucide())
                .test_id(id.to_string()),
        )
        .into_any_element()
}

/// An error banner (a failed delete or prune that is not a toast).
pub fn error_note(error: &DeskError, id: &str, dismiss: Click, theme: &Theme) -> AnyElement {
    div()
        .mx(px(16.0))
        .my(px(8.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(10.0))
        .bg(theme.color(&color::RED_BG))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::RED_INK))
                .child(error.message.clone()),
        )
        .child(
            div()
                .id(SharedString::from(id.to_string()))
                .cursor_pointer()
                .on_click(move |e, w, c| dismiss(e, w, c))
                // Swift draws a text button here; the symbol says so in its tooltip.
                .tip("Dismiss")
                .child(icon("x", 12.0, theme.color(&color::RED_INK)).lucide())
                .test_id(id.to_string()),
        )
        .into_any_element()
}

/// The search field and the sort control (`sort_control`) over the list.
pub fn search_bar(id: &str, search: AnyElement, sort: AnyElement) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .pt(px(10.0))
        .pb(px(6.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(search)
                .test_id(format!("{id}.search")),
        )
        .child(sort)
        .into_any_element()
}

/// What the sort control of a list shows and does.
pub struct SortSpec<'a> {
    /// `(id, title)` of each field.
    pub fields: &'a [(&'static str, &'static str)],
    /// The title of the field the list is sorted by.
    pub chosen: &'a str,
    pub ascending: bool,
    pub open: bool,
    /// The button was pressed (by the pointer, or Return or Space on it).
    pub on_toggle: Press,
    /// A row of the menu was chosen (its place in `fields`).
    pub on_pick: PickFn,
    /// The menu asked to close (Escape, or a press outside it).
    pub on_close: Press,
}

/// The sort button, a keyboard stop with the kit's focus ring (`<id>.sort`; Return or Space opens the menu), and its menu in the kit's
/// popover (`<id>.sort-menu`): the keyboard goes into the menu when it opens, Down and Up move, Return picks, Escape closes and gives
/// the keyboard back to the button.
pub fn sort_control(
    id: &str,
    spec: SortSpec,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let button_id = format!("{id}.sort");
    let toggle = spec.on_toggle.clone();
    let press = spec.on_toggle.clone();
    let pop_id = format!("{id}.sort-pop");
    let button = div()
        .id(SharedString::from(button_id.clone()))
        .relative()
        .flex_none()
        .h(px(28.0))
        .px(px(10.0))
        .rounded_full()
        .bg(theme.color(&color::FILL))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .on_click(move |_, w, c| {
            if !castle_kit::popover::closed_by_press_just_now(&pop_id) {
                toggle(w, c)
            }
        })
        // Swift `sortMenu`: `IconLabel(_, symbol: "arrow.up.arrow.down")`, 13 medium.
        .child(
            icon(
                "chevrons-up-down:arrow.up.arrow.down",
                13.0,
                theme.color(&color::TEXT),
            )
            .point(13.0)
            .weight(Weight::Medium),
        )
        .child(
            text_style(div(), TextStyle::BodyMedium)
                .text_color(theme.color(&color::TEXT))
                .child(spec.chosen.to_string()),
        );
    let button = castle_kit::with_focus_ring(
        button,
        SharedString::from(button_id.clone()),
        14.0,
        false,
        false,
        theme,
        window,
        cx,
    )
    // Return or Space presses it once, on the key press and before GPUI's own click.
    .capture_key_down(move |e, window, cx| {
        if matches!(e.keystroke.key.as_str(), "enter" | "space")
            && !e.keystroke.modifiers.modified()
        {
            press(window, cx);
            window.prevent_default();
            cx.stop_propagation();
        }
    })
    .test_id(button_id)
    .text(spec.chosen.to_string());

    let items: Vec<CompactItem> = spec
        .fields
        .iter()
        .map(|(_, title)| {
            let mut item = CompactItem::new(*title);
            item.checked = *title == spec.chosen;
            if item.checked {
                item.detail = Some(if spec.ascending {
                    "A to Z".into()
                } else {
                    "Z to A".into()
                });
            }
            item
        })
        .collect();
    let menu_id = format!("{id}.sort-menu");
    let menu = compact_menu(
        SharedString::from(menu_id.clone()),
        &items,
        None,
        theme,
        spec.on_pick,
        Rc::new(|_, _, _| {}),
        window,
        cx,
    )
    .w(px(210.0))
    .test_id(menu_id);
    let close = spec.on_close;
    let popover =
        castle_kit::popover::Popover::new(SharedString::from(format!("{id}.sort-pop")), spec.open)
            .align(castle_kit::popover::Align::End)
            .padding(0.0)
            .on_close(move |_, w, c| close(w, c))
            .content(menu)
            .build(theme, window, cx);
    div()
        .relative()
        .flex_none()
        .child(button)
        .children(popover)
        .into_any_element()
}

/// A confirm dialog in the kit's alert frame; the buttons say what they do.
pub fn confirm(
    id: &str,
    title: &str,
    message: &str,
    buttons: Vec<SheetButton>,
    extra: Option<AnyElement>,
) -> AnyElement {
    let mut sheet = Sheet::new(
        SharedString::from(id.to_string()),
        title.to_string(),
        SheetWidth::Form,
    )
    .message(message.to_string())
    .layout(castle_kit::sheet::SheetButtonLayout::Row)
    .buttons(buttons);
    if let Some(extra) = extra {
        sheet = sheet.child(extra);
    }
    div()
        .child(sheet)
        .test_id(id.to_string())
        .into_any_element()
}

/// The Files tab: the path, the way up and the entries of one folder.
pub fn files_pane(
    id: &str,
    files: &FilesState,
    open_folder: &dyn Fn(String) -> Click,
    up: Click,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let at_root = files.path == "/" || files.path.is_empty();
    let mut column = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(16.0))
        .children((!at_root).then(|| {
            div()
                .id(SharedString::from(format!("{id}.files-up")))
                .cursor_pointer()
                .on_click(move |ev, w, a| up(ev, w, a))
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::LINK))
                        .child("‹ Up"),
                )
                .test_id(format!("{id}.files-up"))
        }))
        .child(
            text_style(div(), TextStyle::Mono)
                .text_color(theme.color(&color::TEXT2))
                .child(files.path.clone())
                .test_id(format!("{id}.files-path"))
                .text(files.path.clone()),
        );
    if files.loading {
        column = column.child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT3))
                .child("Loading files…")
                .test_id(format!("{id}.files-loading")),
        );
    } else if let Some(error) = &files.error {
        column = column.child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::RED_INK))
                .child(error.clone())
                .test_id(format!("{id}.files-error")),
        );
    } else if files.entries.is_empty() {
        column = column.child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT3))
                .child("This folder is empty")
                .test_id(format!("{id}.files-empty")),
        );
    } else {
        let mut list = div()
            .flex()
            .flex_col()
            .rounded(px(metrics::RADIUS_CARD))
            .bg(theme.color(&color::CARD))
            .border(px(0.5))
            .border_color(theme.color(&color::SEP));
        for e in files.sorted() {
            let is_dir = e.kind == FileKind::Directory;
            let open = open_folder(e.path.clone());
            list = list.child(
                div()
                    .id(SharedString::from(format!("{id}.file.{}", e.name)))
                    .when(is_dir, |d| {
                        d.cursor_pointer().on_click(move |ev, w, a| open(ev, w, a))
                    })
                    .h(px(34.0))
                    .px(px(12.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    // Swift `DeskFiles.FilesView`: folder.fill / doc at body 13 regular.
                    .child(
                        icon(
                            if is_dir {
                                "folder:folder.fill"
                            } else {
                                "file:doc"
                            },
                            15.0,
                            theme.color(&color::TEXT2),
                        )
                        .point(13.0)
                        .weight(Weight::Regular),
                    )
                    .child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT))
                            .flex_1()
                            .truncate()
                            .child(e.name.clone()),
                    )
                    .child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT3))
                            .child(if is_dir {
                                String::new()
                            } else {
                                fmt::size_text(e.size)
                            }),
                    )
                    .test_id(format!("{id}.file.{}", e.name)),
            );
        }
        column = column.child(list);
    }
    div()
        .id(SharedString::from(format!("{id}.files")))
        .size_full()
        .overflow_y_scroll()
        .child(column)
        .test_id(format!("{id}.files"))
        .into_any_element()
}

/// Binds a text editor to a value of the state: sets the editor when the state changed from outside (a picked result, a cleared search).
pub fn sync_field(editor: &FieldEditor, value: &str, window: &mut Window, cx: &mut App) {
    if editor.value(cx) != value {
        editor.set_value(value, window, cx);
    }
}

/// The screen a page shows when its list could not be read: engine stopped, no machine, no Colima, or a plain error. It is the app's one
/// full-page screen (`crate::screens`), the same on Containers and Monitor (finding N12). `prefix` is the page's test-id stem
/// (`volumes`), `noun` what the list holds (`volumes`).
#[allow(clippy::too_many_arguments)]
pub fn engine_screen(
    prefix: &str,
    noun: &str,
    error: &DeskError,
    machine: &str,
    target: Option<desk_model::TargetId>,
    starting: bool,
    tap: &dyn Fn(desk_state::images::EngineOffTap) -> Click,
    retry: Click,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    use crate::screens::{self, Go};
    use desk_state::images::EngineOffTap as T;
    let off = format!("{prefix}-engine-off");
    let sc = if starting {
        screens::starting(format!("{prefix}-engine-starting"), machine)
    } else {
        match engine_kind(error) {
            // A running machine whose Docker refuses: not answering, with Restart (containers-list-S64).
            Some(EngineKind::Stopped) if desk_model::engine_names::docker_not_answering(error) => {
                screens::not_answering(off, machine, &error.message)
            }
            // A Docker engine that is not a Colima machine: named, with what to do; it has no Start of ours.
            Some(EngineKind::Stopped)
                if target
                    .as_ref()
                    .is_some_and(|t| !screens::is_colima_machine(t.as_str())) =>
            {
                screens::not_running(off, target.as_ref().map(|t| t.as_str()).unwrap_or_default())
            }
            Some(EngineKind::Stopped) => screens::stopped(
                off,
                machine,
                &format!("Docker runs inside this machine. Start it to see your {noun}."),
            ),
            Some(EngineKind::NoMachine) => screens::no_machine(off),
            Some(EngineKind::NoColima) => screens::no_colima(off),
            None => {
                let mut cap = noun.to_string();
                if let Some(c) = cap.get_mut(0..1) {
                    c.make_ascii_uppercase();
                }
                let line = match &error.recovery {
                    Some(r) => format!("{}. {r}", error.message),
                    None => error.message.clone(),
                };
                screens::list_error(
                    format!("{prefix}-error"),
                    &format!("{cap} are not available"),
                    &line,
                    None,
                )
            }
        }
    };
    screens::draw(sc, &format!("{prefix}-engine"), window, cx, &|g| match g {
        Go::Start => tap(T::Start),
        Go::Restart => tap(T::Restart),
        Go::Machines => tap(T::OpenMachines),
        Go::CheckAgain => tap(T::CheckAgain),
        Go::Reload => retry.clone(),
        // Install Colima is carried out by `screens::draw`; Switch host is only on the shell's notices.
        Go::New
        | Go::Copy(_)
        | Go::Nothing
        | Go::InstallColima
        | Go::SwitchHost
        | Go::EnableKubernetes
        | Go::ShowPods
        | Go::AddCluster => Rc::new(|_, _, _| {}),
    })
}

/// A text-only centred line (loading).
pub fn centre_text(text: &str, id: &str, theme: &Theme) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT3))
                .child(text.to_string()),
        )
        .test_id(id.to_string())
        .into_any_element()
}

/// The name of the machine in a target ("colima/default" gives "default").
pub fn machine_name(target: Option<desk_model::TargetId>) -> String {
    target
        .map(|t| {
            t.as_str()
                .rsplit('/')
                .next()
                .unwrap_or("default")
                .to_string()
        })
        .unwrap_or_else(|| "default".into())
}

/// A card of stacked pairs: the key in ink, its value under it in a quieter line (labels).
pub fn stack_card(items: Vec<(String, String)>, cx: &App) -> gpui::Div {
    let theme = cx.theme();
    let count = items.len();
    let mut card = div()
        .flex()
        .flex_col()
        .rounded(px(metrics::RADIUS_CARD))
        .bg(theme.color(&color::CARD))
        .border(px(0.5))
        .border_color(theme.color(&color::SEP))
        .px(px(14.0));
    for (i, (k, v)) in items.into_iter().enumerate() {
        let mut row = div()
            .py(px(7.0))
            .flex()
            .flex_col()
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT))
                    .child(k),
            )
            .child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::TEXT2))
                    .child(v),
            );
        if i + 1 < count {
            row = row.border_b(px(0.5)).border_color(theme.color(&color::SEP));
        }
        card = card.child(row);
    }
    card
}

/// The screen of a list with nothing in it: a glyph tile, a title, a sentence and the one action that fills it.
#[allow(clippy::too_many_arguments)]
pub fn empty_screen(
    id: &str,
    glyph: &'static str,
    title: &str,
    message: &str,
    action: &str,
    action_id: &str,
    click: Click,
    cx: &App,
) -> AnyElement {
    let button = Button::new(
        SharedString::from(action_id.to_string()),
        ButtonRole::Primary,
    )
    .label(action.to_string())
    .on_click(move |e, w, a| click(e, w, a))
    .test_id(action_id.to_string())
    .into_any_element();
    StatusScreen {
        id: id.into(),
        glyph,
        warn: false,
        title: title.into(),
        message: message.into(),
        buttons: vec![button],
        detail: None,
    }
    .build(cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "8.4 MB" lost its last letter under the delete button: the room kept at the right clears the button (6 + 8 + 28 + 4 + 2 wide in
    /// the table) and the column still holds the widest figure ("888.8 MB" is about 60 points in the body face).
    #[test]
    fn images_s91_a_size_figure_clears_the_delete_button() {
        // The figures are measured from the constants themselves (read at run time so the test names its numbers).
        let (room, column) = std::hint::black_box((FIGURE_RIGHT_ROOM, SIZE_COLUMN));
        assert!(room >= 48.0 + 4.0, "the button would hide the figure");
        assert!(column - room >= 60.0, "the figure would be cut");
    }
}
