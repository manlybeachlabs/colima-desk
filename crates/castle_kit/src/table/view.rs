// Colima Desk's own: written for castle_kit (MIT).
//! The table you draw: a header with sort markers and resize handles, virtualised rows (only the rows in view are built, so 10,000 rows
//! cost what 30 do), group headers that fold, selection by pointer and keys, hover actions, a context menu, a status cell and an empty
//! state. The page keeps a [`TableState`] entity and the rows; this draws them.
//!
//! Test ids, for a table whose id is `containers`: `containers-header`, `containers-col-<column>`, `containers-col-<column>-resize`,
//! `containers-row-<key>`, `containers-row-<key>-<action>`, `containers-group-<group>`, `containers-group-<group>-toggle`,
//! `containers-empty`, `containers-menu`.

use super::model::{
    clamp_width, display_rows, Align, ClickMods, Column, DisplayRow, Nav, SortDir, TableRow,
};
use super::state::{TableEvent, TableState};
use crate::{
    choice_menu_with, icon, icon_button, status_view, test_id::TestIdExt as _, text_style,
    EmptyState, MenuEvent, MenuRow, MenuSpec, MenuView, StatusShape, StatusSize, Theme,
    ThemeExt as _,
};
use castle_tokens::{color, size, TextStyle};
use gpui::{
    anchored, deferred, div, prelude::*, px, uniform_list, Anchor, AnyElement, App, ElementId,
    Entity, IntoElement, MouseButton, Render, ScrollStrategy, SharedString, Window,
};
use std::rc::Rc;

/// A data row's height (`size::ROW_MIN`, the list pages' row).
pub const ROW_HEIGHT: f32 = size::ROW_MIN;
/// The column header's height.
pub const HEADER_HEIGHT: f32 = 30.0;
/// The room a row keeps at its sides before its selected fill, and the fill's own inset to its words.
pub const ROW_INSET: f32 = 8.0;
pub const CELL_INSET: f32 = 10.0;
/// The grip of a column's right edge.
pub const RESIZE_GRIP: f32 = 8.0;

/// A rich group header, as the Containers page draws a Compose project: an icon, the name, a quiet count ("3/4") and buttons that are
/// always shown at the trailing end. A press sends [`TableEvent::GroupAction`].
pub struct GroupHead {
    pub leading: Option<AnyElement>,
    pub title: SharedString,
    pub trailing: Option<SharedString>,
    pub actions: Vec<RowAction>,
}

impl GroupHead {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            leading: None,
            title: title.into(),
            trailing: None,
            actions: Vec::new(),
        }
    }
    pub fn leading(mut self, el: impl IntoElement) -> Self {
        self.leading = Some(el.into_any_element());
        self
    }
    pub fn trailing(mut self, text: impl Into<SharedString>) -> Self {
        self.trailing = Some(text.into());
        self
    }
    pub fn action(mut self, action: RowAction) -> Self {
        self.actions.push(action);
        self
    }
}

/// A button that shows on a row under the pointer or when it is selected.
#[derive(Clone, Debug)]
pub struct RowAction {
    pub id: SharedString,
    pub icon: &'static str,
    /// The words of the button: its tooltip and what a screen reader says.
    pub label: SharedString,
    /// The shortcut, shown after the words in the tooltip.
    pub chord: Option<SharedString>,
    /// A greyed button: drawn, not pressable (the ids table says `enabled: false`).
    pub enabled: bool,
}

impl RowAction {
    pub fn new(
        id: impl Into<SharedString>,
        icon: &'static str,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            chord: None,
            enabled: true,
        }
    }
    /// The shortcut of the action ("Ctrl+Backspace"), shown in the tooltip after the words.
    pub fn chord(mut self, chord: impl Into<SharedString>) -> Self {
        self.chord = Some(chord.into());
        self
    }
    /// Greys the button while nothing can be done with it (an image in use cannot be deleted).
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
}

type CellFn = Rc<dyn Fn(&str, &str, &mut Window, &mut App) -> AnyElement>;
type ActionsFn = Rc<dyn Fn(&str, &mut App) -> Vec<RowAction>>;
type MenuFn = Rc<dyn Fn(&[SharedString], &mut App) -> Vec<MenuRow>>;
type GroupFn = Rc<dyn Fn(&str, usize) -> SharedString>;
type CellRef<'a> = Option<&'a dyn Fn(&str, &str, &mut Window, &mut App) -> AnyElement>;
type ActionsRef<'a> = Option<&'a dyn Fn(&str, &mut App) -> Vec<RowAction>>;
type GroupHeadFn = Rc<dyn Fn(&str, usize, &mut Window, &mut App) -> GroupHead>;
type GroupRef<'a> = Option<&'a dyn Fn(&str, usize) -> SharedString>;

/// The table. Build it each frame from the page's state: `Table::new("containers", &state).columns(..).rows(..).cell(..)`.
#[derive(IntoElement)]
pub struct Table {
    id: SharedString,
    state: Entity<TableState>,
    columns: Vec<Column>,
    rows: Rc<[TableRow]>,
    cell: Option<CellFn>,
    actions: Option<ActionsFn>,
    menu: Option<MenuFn>,
    group_label: Option<GroupFn>,
    group_head: Option<GroupHeadFn>,
    row_height: f32,
    header: bool,
    always_actions: bool,
    empty: Option<EmptyState>,
    flush: bool,
    backdrop: color::ColorToken,
}

impl Table {
    pub fn new(id: impl Into<SharedString>, state: &Entity<TableState>) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            columns: Vec::new(),
            rows: Rc::from(Vec::new()),
            cell: None,
            actions: None,
            menu: None,
            group_label: None,
            group_head: None,
            row_height: ROW_HEIGHT,
            header: true,
            always_actions: false,
            empty: None,
            flush: false,
            backdrop: color::CARD,
        }
    }
    pub fn columns(mut self, columns: impl IntoIterator<Item = Column>) -> Self {
        self.columns = columns.into_iter().collect();
        self
    }
    /// The rows in the order to show them (the page sorts) with a group on each that belongs to one. Pass an `Rc` the page keeps while
    /// its data does not change; building it again each frame costs a pass over the rows.
    pub fn rows(mut self, rows: impl Into<Rc<[TableRow]>>) -> Self {
        self.rows = rows.into();
        self
    }
    /// Draws one cell from the row's key and the column's id. Use [`text_cell`], [`secondary_cell`], [`mono_cell`] and [`status_cell`]
    /// for the common ones.
    pub fn cell(
        mut self,
        f: impl Fn(&str, &str, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.cell = Some(Rc::new(f));
        self
    }
    /// The buttons a row shows under the pointer or while it is selected. A press sends [`TableEvent::RowAction`].
    pub fn row_actions(mut self, f: impl Fn(&str, &mut App) -> Vec<RowAction> + 'static) -> Self {
        self.actions = Some(Rc::new(f));
        self
    }
    /// The context menu of a right click; it gets the rows it is for. A pick sends [`TableEvent::MenuPick`] with the row's index.
    pub fn context_menu(
        mut self,
        f: impl Fn(&[SharedString], &mut App) -> Vec<MenuRow> + 'static,
    ) -> Self {
        self.menu = Some(Rc::new(f));
        self
    }
    /// The words of a group header from the group and the number of rows in it; the default is the group and the number.
    pub fn group_label(mut self, f: impl Fn(&str, usize) -> SharedString + 'static) -> Self {
        self.group_label = Some(Rc::new(f));
        self
    }
    /// A rich header for each group (replaces the plain one of `group_label`).
    pub fn group_head(
        mut self,
        f: impl Fn(&str, usize, &mut Window, &mut App) -> GroupHead + 'static,
    ) -> Self {
        self.group_head = Some(Rc::new(f));
        self
    }
    /// The height of every row and group header (default 40; the resource lists with two lines use 48). Fixed: the rows are virtualised.
    pub fn row_height(mut self, points: f32) -> Self {
        self.row_height = points;
        self
    }
    /// Draws the column titles (default). A list page that sorts from its toolbar turns them off.
    pub fn header(mut self, on: bool) -> Self {
        self.header = on;
        self
    }
    /// Shows the row buttons on every row, not only the hovered and selected ones (the resource lists of the Swift app).
    pub fn actions_always(mut self, on: bool) -> Self {
        self.always_actions = on;
        self
    }
    /// What shows when there are no rows.
    pub fn empty_state(mut self, empty: EmptyState) -> Self {
        self.empty = Some(empty);
        self
    }
    /// The colour behind the table (default a card's), which the hover buttons of a row sit on.
    pub fn backdrop(mut self, token: color::ColorToken) -> Self {
        self.backdrop = token;
        self
    }
    /// No inset at the sides (a table inside a card).
    pub fn flush(mut self, flush: bool) -> Self {
        self.flush = flush;
        self
    }
}

/// A cell of plain words in the primary ink, cut with an ellipsis.
pub fn text_cell(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    cell_text(text.into(), TextStyle::Body, color::TEXT, cx)
}
/// A cell of quiet words (sizes, ages).
pub fn secondary_cell(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    cell_text(text.into(), TextStyle::Body, color::TEXT2, cx)
}
/// A cell in the mono face (ids, ports, digests).
pub fn mono_cell(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    cell_text(text.into(), TextStyle::Mono, color::TEXT2, cx)
}
/// A cell with the status mark and its word (`Running`, `Stopped`).
pub fn status_cell(
    id: impl Into<ElementId>,
    shape: StatusShape,
    word: &str,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    status_view(shape, word, StatusSize::Row, true, true, 1.0, id, &theme)
        .overflow_hidden()
        .into_any_element()
}

fn cell_text(text: SharedString, style: TextStyle, ink: color::ColorToken, cx: &App) -> AnyElement {
    let theme = cx.theme();
    text_style(div(), style)
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_color(theme.color(&ink))
        .child(text)
        .into_any_element()
}

/// The width of a column slot.
fn slot(column: &Column, width: f32, el: gpui::Div) -> gpui::Div {
    if column.grow {
        el.flex_1().min_w(px(column.min_width)).overflow_hidden()
    } else {
        el.w(px(width)).flex_none().overflow_hidden()
    }
}

fn aligned(el: gpui::Div, align: Align) -> gpui::Div {
    let el = el.flex().items_center();
    match align {
        Align::Start => el.justify_start(),
        Align::Center => el.justify_center(),
        Align::End => el.justify_end(),
    }
}

/// The drag of a column's edge (an empty ghost: nothing is drawn under the pointer).
#[derive(Clone)]
struct ResizeDrag {
    column: SharedString,
    table: SharedString,
}
struct NoGhost;
impl Render for NoGhost {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
    }
}

impl RenderOnce for Table {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let Table {
            id,
            state,
            columns,
            rows,
            cell,
            actions,
            menu,
            group_label,
            group_head,
            row_height,
            header: show_header,
            always_actions,
            empty,
            flush,
            backdrop,
        } = self;
        let columns = Rc::new(columns);
        let st = state.read(cx);
        let widths: Rc<Vec<f32>> = Rc::new(
            columns
                .iter()
                .map(|c| clamp_width(c, st.dragged_width(&c.id)))
                .collect(),
        );
        let lines: Rc<Vec<DisplayRow>> = Rc::new(display_rows(&rows, &st.collapsed));
        let sort = st.sort.clone();
        let scroll = st.scroll.clone();
        let focus = st.focus.clone();
        let hovered = st.hovered.clone();
        let sep = theme.color(&color::SEP);
        let inset = if flush { 0.0 } else { ROW_INSET };

        // ---- header
        let mut header = div()
            .id(ElementId::from(SharedString::from(format!("{id}-header"))))
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .px(px(inset + CELL_INSET))
            .flex()
            .flex_row()
            .items_center()
            .border_b(px(size::HAIRLINE))
            .border_color(sep);
        for (ci, column) in columns.iter().enumerate() {
            let col_id = column.id.clone();
            let sorted = sort.as_ref().filter(|s| s.column == col_id).map(|s| s.dir);
            let ink = if sorted.is_some() {
                color::TEXT
            } else {
                color::TEXT2
            };
            let mut label = aligned(div(), column.align).gap(px(4.0)).child(
                text_style(div(), TextStyle::CaptionSemibold)
                    .text_color(theme.color(&ink))
                    .whitespace_nowrap()
                    .truncate()
                    .child(column.title.clone()),
            );
            if let Some(dir) = sorted {
                label = label.child(
                    icon(
                        match dir {
                            SortDir::Ascending => "chevron-up",
                            SortDir::Descending => "chevron-down",
                        },
                        castle_tokens::icon::CHEVRON,
                        theme.color(&color::TEXT2),
                    )
                    .point(9.0)
                    .weight(crate::symbols::Weight::Bold),
                );
            }
            let cell_id = format!("{id}-col-{col_id}");
            let mut head = slot(column, widths[ci], div()).relative().h_full().child(
                label
                    .id(ElementId::from(SharedString::from(cell_id.clone())))
                    .size_full()
                    .when(column.sortable, |d| {
                        let state = state.clone();
                        let col_id = col_id.clone();
                        d.cursor_pointer().on_click(move |_, _, cx| {
                            state.update(cx, |s, cx| s.press_header(&col_id, cx));
                        })
                    }),
            );
            if column.resizable {
                let grip_id = format!("{id}-col-{col_id}-resize");
                let drag = ResizeDrag {
                    column: col_id.clone(),
                    table: id.clone(),
                };
                let state_down = state.clone();
                let started = col_id.clone();
                let start_w = widths[ci];
                head = head.child(
                    div()
                        .id(ElementId::from(SharedString::from(grip_id.clone())))
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right_0()
                        .w(px(RESIZE_GRIP))
                        .cursor_col_resize()
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            state_down.update(cx, |s, _| {
                                s.resizing = Some((started.clone(), start_w));
                            });
                        })
                        .on_drag(drag, |_, _, _, cx| cx.new(|_| NoGhost))
                        .child(
                            div()
                                .absolute()
                                .top(px(7.0))
                                .bottom(px(7.0))
                                .right(px(0.0))
                                .w(px(0.5))
                                .bg(sep),
                        )
                        .test_id(grip_id)
                        .into_any_element(),
                );
            }
            header = header.child(head.test_id(cell_id));
        }

        // ---- body
        let body: AnyElement = if rows.is_empty() {
            let mut holder = div()
                .id(ElementId::from(SharedString::from(format!("{id}-empty"))))
                .flex_1()
                .flex()
                .items_center()
                .justify_center();
            if let Some(e) = empty {
                holder = holder.child(e);
            }
            holder.test_id(format!("{id}-empty")).into_any_element()
        } else {
            let list_state = state.clone();
            let list_rows = rows.clone();
            let list_lines = lines.clone();
            let list_columns = columns.clone();
            let list_widths = widths.clone();
            let table_id = id.clone();
            let theme_row = theme;
            let backdrop = theme.color(&backdrop);
            let has_menu = menu.is_some();

            let list = uniform_list(
                ElementId::from(SharedString::from(format!("{id}-list"))),
                lines.len(),
                move |range, window, cx| {
                    let flags: Vec<bool> = {
                        let sel = &list_state.read(cx).selection;
                        range
                            .clone()
                            .map(|ix| match &list_lines[ix] {
                                DisplayRow::Item(i) => sel.contains(&list_rows[*i].key),
                                _ => false,
                            })
                            .collect()
                    };
                    let first = range.start;
                    range
                        .map(|ix| match &list_lines[ix] {
                            DisplayRow::Group {
                                group,
                                count,
                                collapsed,
                            } => {
                                let head =
                                    group_head.as_ref().map(|f| f(group, *count, window, cx));
                                group_row(
                                    &table_id,
                                    group,
                                    *count,
                                    *collapsed,
                                    group_label.as_deref(),
                                    head,
                                    row_height,
                                    inset,
                                    &list_state,
                                    &theme_row,
                                    window,
                                    cx,
                                )
                            }
                            DisplayRow::Item(i) => {
                                let key = list_rows[*i].key.clone();
                                item_row(
                                    &table_id,
                                    &key,
                                    flags[ix - first],
                                    hovered.as_ref() == Some(&key),
                                    inset,
                                    row_height,
                                    always_actions,
                                    &list_columns,
                                    &list_widths,
                                    backdrop,
                                    cell.as_deref(),
                                    actions.as_deref(),
                                    has_menu,
                                    &list_rows,
                                    &list_state,
                                    &theme_row,
                                    window,
                                    cx,
                                )
                            }
                        })
                        .collect()
                },
            )
            .track_scroll(&scroll)
            .size_full();
            // A click on the space under the rows clears the selection (the rows take their own clicks: they occlude this layer).
            let clear_state = state.clone();
            div()
                .relative()
                .flex_1()
                .w_full()
                .min_h_0()
                .child(div().absolute().inset_0().on_mouse_down(
                    MouseButton::Left,
                    move |_, window, cx| {
                        clear_state.update(cx, |s, cx| {
                            window.focus(&s.focus, cx);
                            s.clear_selection(cx);
                        });
                        window.refresh();
                    },
                ))
                .child(list)
                .child(crate::scroll_indicator::scroll_indicator(
                    SharedString::from(format!("{id}-scroll-indicator")),
                    scroll.0.borrow().base_handle.clone(),
                    theme.color(&color::TEXT),
                    window,
                    cx,
                ))
                .test_id(format!("{id}-rows"))
                .into_any_element()
        };

        // ---- keys
        let key_state = state.clone();
        let key_rows = rows.clone();
        let key_scroll = scroll.clone();
        let key_menu = menu.clone();
        // With the keyboard in the list and no row chosen yet, the whole list wears the edge (a chosen row wears it instead).
        let list_edge = {
            let s = state.read(cx);
            let on = focus.is_focused(window)
                && crate::keyboard_navigation::is_navigating(cx)
                && s.selection.cursor().is_none();
            crate::focus_ring::focus_edge(
                ElementId::from(SharedString::from(format!("{id}-table-edge"))),
                on,
                castle_tokens::metrics::RADIUS_CONTROL,
                &theme,
                window,
                cx,
            )
        };
        let mut root = div()
            .id(ElementId::from(SharedString::from(format!("{id}-table"))))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            // One Tab stop for the whole list; Up and Down move inside it.
            .track_focus(&focus.clone().tab_stop(true))
            .on_key_down(move |ev, window, cx| {
                let m = ev.keystroke.modifiers;
                // An open context menu answers the keys first: arrows move, a digit or Enter picks, Esc closes.
                let open = key_state.read(cx).menu.clone();
                if let (Some(open), Some(menu_fn)) = (open, key_menu.as_ref()) {
                    let items = menu_fn(&open.keys, cx);
                    let cursor = match open.view.cursor {
                        Some(crate::MenuCursor::Row(i)) => Some(i),
                        _ => None,
                    };
                    let command_like = m.control || m.platform || m.alt;
                    match crate::choice_menu::menu_key_rows(
                        &ev.keystroke.key,
                        command_like,
                        &items,
                        cursor,
                        false,
                        false,
                    ) {
                        crate::choice_menu::MenuKey::Move(at) => {
                            key_state.update(cx, |s, cx| {
                                if let Some(menu) = s.menu.as_mut() {
                                    menu.view.cursor = at.map(crate::MenuCursor::Row);
                                }
                                cx.notify();
                            });
                        }
                        crate::choice_menu::MenuKey::Pick(index) => {
                            let keys = open.keys.clone();
                            key_state.update(cx, |s, cx| {
                                s.close_menu(cx);
                                cx.emit(TableEvent::MenuPick { keys, index });
                            });
                        }
                        crate::choice_menu::MenuKey::Close => {
                            key_state.update(cx, |s, cx| s.close_menu(cx));
                        }
                        _ => {}
                    }
                    window.refresh();
                    cx.stop_propagation();
                    return;
                }
                let extend = m.shift;
                let nav = match ev.keystroke.key.as_str() {
                    "up" => Some(Nav::Up),
                    "down" => Some(Nav::Down),
                    "home" => Some(Nav::Home),
                    "end" => Some(Nav::End),
                    "pageup" => Some(Nav::PageUp),
                    "pagedown" => Some(Nav::PageDown),
                    _ => None,
                };
                if let Some(nav) = nav {
                    // The page size follows the viewport.
                    let rows_in_view = {
                        let h = key_scroll.0.borrow().base_handle.bounds().size.height;
                        ((f32::from(h) / row_height) as usize)
                            .saturating_sub(1)
                            .max(1)
                    };
                    let line = key_state.update(cx, |s, cx| {
                        s.page_rows = rows_in_view;
                        s.navigate(nav, extend, &key_rows, cx)
                    });
                    if let Some(line) = line {
                        key_scroll.scroll_to_item(line, ScrollStrategy::Nearest);
                    }
                    window.refresh();
                    cx.stop_propagation();
                    return;
                }
                match ev.keystroke.key.as_str() {
                    "a" if m.control || m.platform => {
                        key_state.update(cx, |s, cx| s.select_all(&key_rows, cx));
                        cx.stop_propagation();
                    }
                    "escape" => {
                        key_state.update(cx, |s, cx| {
                            if s.menu.is_some() {
                                s.close_menu(cx);
                            } else {
                                s.clear_selection(cx);
                            }
                        });
                    }
                    // Return or Space on the cursor row opens it (as a press does).
                    "enter" | "space" if !m.modified() => {
                        let key = key_state.read(cx).selection.cursor().cloned();
                        if let Some(key) = key {
                            key_state.update(cx, |_, cx| cx.emit(TableEvent::Activate(key)));
                        }
                    }
                    "left" | "right" => {
                        // On a row of a group, Left folds the group and Right opens it.
                        let key = key_state.read(cx).selection.cursor().cloned();
                        let group = key.and_then(|k| {
                            key_rows
                                .iter()
                                .find(|r| r.key == k)
                                .and_then(|r| r.group.clone())
                        });
                        if let Some(g) = group {
                            let fold = ev.keystroke.key == "left";
                            let now = key_state.read(cx).is_collapsed(&g);
                            if fold != now {
                                key_state.update(cx, |s, cx| s.toggle_group(&g, cx));
                            }
                        }
                    }
                    _ => {}
                }
            })
            .when(show_header, |d| d.child(header))
            .child(body)
            .child(list_edge);

        // The drag of a column's edge: the width follows the pointer, from where the column starts.
        {
            let drag_state = state.clone();
            let drag_columns = columns.clone();
            let table = id.clone();
            let flush_inset = inset + CELL_INSET;
            root = root.on_drag_move::<ResizeDrag>(move |ev, _, cx| {
                let drag = ev.drag(cx).clone();
                if drag.table != table {
                    return;
                }
                let Some(column) = drag_columns.iter().find(|c| c.id == drag.column) else {
                    return;
                };
                // Where the column starts: the table's left, the row's inset, and the columns before it.
                let mut start = f32::from(ev.bounds.origin.x) + flush_inset;
                for c in drag_columns.iter() {
                    if c.id == column.id {
                        break;
                    }
                    start += clamp_width(c, drag_state.read(cx).dragged_width(&c.id));
                }
                let width = (f32::from(ev.event.position.x) - start).max(column.min_width);
                drag_state.update(cx, |s, cx| s.set_width(&column.id, width, cx));
            });
        }

        // ---- context menu
        let open = state.read(cx).menu.clone();
        if let (Some(open), Some(menu_fn)) = (open, menu.clone()) {
            let rows_for = open.keys.clone();
            let items = menu_fn(&rows_for, cx);
            let spec = MenuSpec {
                rows: items,
                ..Default::default()
            };
            let menu_state = state.clone();
            let keys = open.keys.clone();
            let handler: crate::MenuHandler = Rc::new(move |ev, window, cx| match ev {
                MenuEvent::Pick(index) => {
                    let keys = keys.clone();
                    menu_state.update(cx, |s, cx| {
                        s.close_menu(cx);
                        cx.emit(TableEvent::MenuPick { keys, index });
                    });
                    window.refresh();
                }
                MenuEvent::HoverRow(i) => {
                    menu_state.update(cx, |s, cx| {
                        if let Some(m) = s.menu.as_mut() {
                            m.view = MenuView {
                                cursor: Some(crate::MenuCursor::Row(i)),
                                ..MenuView::default()
                            };
                        }
                        cx.notify();
                    });
                }
                _ => {}
            });
            let close_state = state.clone();
            let mut view = open.view;
            view.glass_by_caller = false;
            let panel = choice_menu_with(format!("{id}-menu"), &spec, &view, &theme, handler, None);
            root = root.child(
                deferred(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, {
                            let s = close_state.clone();
                            move |_, window, cx| {
                                s.update(cx, |s, cx| s.close_menu(cx));
                                window.refresh();
                            }
                        })
                        .on_mouse_down(MouseButton::Right, {
                            let s = close_state.clone();
                            move |_, window, cx| {
                                s.update(cx, |s, cx| s.close_menu(cx));
                                window.refresh();
                            }
                        })
                        .child(
                            anchored()
                                .position(open.at)
                                .anchor(Anchor::TopLeft)
                                .snap_to_window_with_margin(px(8.0))
                                .child(panel.test_id(format!("{id}-menu"))),
                        ),
                )
                .with_priority(2),
            );
        }
        // The ids table says `focused` while the list has the keyboard.
        crate::test_id::register_focus(
            &ElementId::from(SharedString::from(format!("{id}-table-focus"))),
            &focus,
        );
        root.test_id(format!("{id}-table"))
    }
}

#[allow(clippy::too_many_arguments)]
fn group_row(
    table: &SharedString,
    group: &SharedString,
    count: usize,
    collapsed: bool,
    label: GroupRef,
    head: Option<GroupHead>,
    row_height: f32,
    inset: f32,
    state: &Entity<TableState>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let row_id = format!("{table}-group-{group}");
    let toggle_id = format!("{row_id}-toggle");
    let toggle_state = state.clone();
    let g = group.clone();
    let chevron = div()
        .id(ElementId::from(SharedString::from(toggle_id.clone())))
        .flex_none()
        .child(
            icon(
                if collapsed {
                    "chevron-right"
                } else {
                    "chevron-down"
                },
                castle_tokens::icon::CHEVRON,
                theme.color(&color::TEXT2),
            )
            .point(11.0)
            .weight(crate::symbols::Weight::Semibold),
        )
        .test_id(toggle_id);
    let row = div()
        .id(ElementId::from(SharedString::from(row_id.clone())))
        .h(px(row_height))
        .w_full()
        .px(px(inset))
        .cursor_pointer()
        .on_click(move |_, _, cx| {
            toggle_state.update(cx, |s, cx| s.toggle_group(&g, cx));
        });
    let row = match head {
        // The plain header: small quiet words low in the row.
        None => {
            let words = match label {
                Some(f) => f(group, count),
                None => SharedString::from(format!("{group}")),
            };
            row.flex().flex_row().items_end().pb(px(6.0)).child(
                div()
                    .px(px(CELL_INSET))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(chevron)
                    .child(
                        text_style(div(), TextStyle::CaptionSemibold)
                            .text_color(theme.color(&color::TEXT2))
                            .child(words),
                    )
                    .when(label.is_none(), |d| {
                        d.child(
                            text_style(div(), TextStyle::Caption)
                                .text_color(theme.color(&color::TEXT3))
                                .child(SharedString::from(count.to_string())),
                        )
                    }),
            )
        }
        // The rich header (a Compose project): chevron, icon, name, count, then the buttons.
        Some(head) => {
            let mut inner = div()
                .size_full()
                .px(px(CELL_INSET))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(chevron);
            if let Some(lead) = head.leading {
                inner = inner.child(lead);
            }
            inner = inner.child(
                text_style(div(), TextStyle::Body)
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(theme.color(&color::TEXT))
                    .child(head.title),
            );
            if let Some(t) = head.trailing {
                inner = inner.child(
                    text_style(div(), TextStyle::Body)
                        .flex_none()
                        .text_color(theme.color(&color::TEXT2))
                        .child(t),
                );
            }
            for a in head.actions {
                let button_id = format!("{row_id}-{}", a.id);
                let st = state.clone();
                let g = group.clone();
                let action = a.id.clone();
                inner = inner.child(
                    icon_button(
                        ElementId::from(SharedString::from(button_id.clone())),
                        a.icon,
                        a.label.clone(),
                        false,
                        false,
                        1.0,
                        theme,
                        window,
                        cx,
                    )
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        st.update(cx, |_, cx| {
                            cx.emit(TableEvent::GroupAction {
                                group: g.clone(),
                                action: action.clone(),
                            })
                        });
                        window.refresh();
                    })
                    .test_id(button_id)
                    .text(a.label.clone()),
                );
            }
            row.child(inner)
        }
    };
    row.test_id(row_id).into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn item_row(
    table: &SharedString,
    key: &SharedString,
    selected: bool,
    hovered: bool,
    inset: f32,
    row_height: f32,
    always_actions: bool,
    columns: &Rc<Vec<Column>>,
    widths: &Rc<Vec<f32>>,
    backdrop: gpui::Hsla,
    cell: CellRef,
    actions: ActionsRef,
    has_menu: bool,
    rows: &Rc<[TableRow]>,
    state: &Entity<TableState>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let row_id = format!("{table}-row-{key}");
    // The kit's hover rule: the fill comes in at once and fades out on `snappy`.
    let level = crate::lit_fade(
        ElementId::from(SharedString::from(format!("{row_id}-hover"))),
        hovered && !selected,
        1.0,
        window,
        cx,
    );
    let fill = if selected {
        Some(theme.color(&color::LIST_SELECTED))
    } else if level > 0.0 {
        let c = theme.color(&color::ROW_HOVER);
        Some(gpui::Hsla {
            a: c.a * level,
            ..c
        })
    } else {
        None
    };
    // The list has the keyboard (after Tab): its cursor row wears the kit's focus edge.
    let cursor_edge = {
        let s = state.read(cx);
        s.focus.is_focused(window)
            && crate::keyboard_navigation::is_navigating(cx)
            && s.selection.cursor() == Some(key)
    };
    let edge = crate::focus_ring::focus_edge(
        ElementId::from(SharedString::from(format!("{row_id}-edge"))),
        cursor_edge,
        castle_tokens::metrics::RADIUS_CONTROL,
        theme,
        window,
        cx,
    );
    let mut inner = div()
        .relative()
        .size_full()
        .px(px(CELL_INSET - size::SELECTED_OUTLINE))
        .rounded(px(castle_tokens::metrics::RADIUS_CONTROL))
        .border(px(size::SELECTED_OUTLINE))
        .border_color(gpui::transparent_black())
        .flex()
        .flex_row()
        .items_center();
    if let Some(fill) = fill {
        inner = inner.bg(fill);
    }
    if selected {
        inner = inner.border_color(theme.color(&color::ROW_SELECTED_OUTLINE));
    }
    inner = inner.child(edge);
    // Buttons that stay on the row (a star) sit over its last cell: the cell keeps clear of them, so its words end in an ellipsis before
    // them and are never cut under them.
    let list = match (hovered || selected || always_actions, actions) {
        (true, Some(actions)) => actions(key, cx),
        _ => Vec::new(),
    };
    let reserved = if always_actions && !list.is_empty() {
        6.0 + 8.0 + list.len() as f32 * 28.0 + 4.0 + 2.0
    } else {
        0.0
    };
    let last = columns.len().saturating_sub(1);
    // A narrow last column (a size figure) is laid out around the buttons already: it keeps its room.
    // A last column that takes the room left over (`grow`) always keeps clear of the buttons: its words end in an ellipsis before them.
    let last_grows = columns.get(last).is_some_and(|c| c.grow);
    let reserved = if last_grows || widths.get(last).copied().unwrap_or(0.0) > reserved + 100.0 {
        reserved
    } else {
        0.0
    };
    for (ci, column) in columns.iter().enumerate() {
        let content = match cell {
            Some(f) => f(key, &column.id, window, cx),
            None => div().into_any_element(),
        };
        let pad = if ci == last { 8.0 + reserved } else { 8.0 };
        inner = inner.child(
            slot(
                column,
                widths[ci],
                aligned(div(), column.align).h_full().pr(px(pad)),
            )
            .child(content),
        );
    }
    if !list.is_empty() {
        {
            let mut bar = div()
                .absolute()
                .right(px(6.0))
                .top_0()
                .bottom_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .pl(px(8.0))
                .pr(px(4.0))
                .rounded_r(px(castle_tokens::metrics::RADIUS_CONTROL))
                .bg(backdrop);
            if let Some(fill) = fill {
                bar = bar.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_r(px(castle_tokens::metrics::RADIUS_CONTROL))
                        .bg(fill),
                );
            }
            for a in list {
                let button_id = format!("{row_id}-{}", a.id);
                let state = state.clone();
                let key = key.clone();
                let action = a.id.clone();
                let enabled = a.enabled;
                let tip = match &a.chord {
                    Some(chord) => crate::Tip::new(a.label.clone()).chord(chord.clone()),
                    None => crate::Tip::new(a.label.clone()),
                };
                let b = icon_button(
                    ElementId::from(SharedString::from(button_id.clone())),
                    a.icon,
                    tip,
                    false,
                    false,
                    1.0,
                    theme,
                    window,
                    cx,
                )
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    if !enabled {
                        return;
                    }
                    state.update(cx, |_, cx| {
                        cx.emit(TableEvent::RowAction {
                            key: key.clone(),
                            action: action.clone(),
                        })
                    });
                    window.refresh();
                });
                let b = if enabled { b } else { b.opacity(0.35) };
                let b = b.test_id(button_id).enabled(enabled).text(a.label.clone());
                bar = bar.child(b);
            }
            inner = inner.child(bar);
        }
    }
    let click_state = state.clone();
    let click_rows = rows.clone();
    let click_key = key.clone();
    let hover_state = state.clone();
    let hover_key = key.clone();
    let menu_state = state.clone();
    let menu_rows = rows.clone();
    let menu_key = key.clone();
    let activate_state = state.clone();
    let activate_key = key.clone();
    let mut outer = div()
        .id(ElementId::from(SharedString::from(row_id.clone())))
        .h(px(row_height))
        .w_full()
        .px(px(inset))
        .py(px(2.0))
        // The row takes its own presses (so the layer under the rows, which clears the selection, does not), but never the wheel:
        // an occluding row kept the wheel from the list it is in, and a long list did not scroll (R08, pods beside a detail).
        .block_mouse_except_scroll()
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            let mods = ClickMods {
                range: ev.modifiers.shift,
                toggle: ev.modifiers.control || ev.modifiers.platform,
            };
            click_state.update(cx, |s, cx| {
                window.focus(&s.focus, cx);
                s.click_row(&click_key, mods, &click_rows, cx);
            });
            if ev.click_count == 2 {
                let k = activate_key.clone();
                activate_state.update(cx, |_, cx| cx.emit(TableEvent::Activate(k)));
            }
            window.refresh();
        })
        .on_hover(move |over, window, cx| {
            hover_state.update(cx, |s, cx| {
                if *over {
                    s.hovered = Some(hover_key.clone());
                    cx.notify();
                } else if s.hovered.as_ref() == Some(&hover_key) {
                    s.hovered = None;
                    cx.notify();
                }
            });
            window.refresh();
        });
    if has_menu {
        outer = outer.on_mouse_down(MouseButton::Right, move |ev, window, cx| {
            menu_state.update(cx, |s, cx| {
                window.focus(&s.focus, cx);
                s.open_menu(&menu_key, &menu_rows, ev.position, cx);
            });
            window.refresh();
        });
    }
    outer
        .child(inner)
        .test_id(row_id)
        .text(key.clone())
        .into_any_element()
}
