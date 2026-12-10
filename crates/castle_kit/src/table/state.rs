// Colima Desk's own: written for castle_kit (MIT).
//! What a table remembers between frames: the widths the person dragged, the sort, the selection, the folded groups, the hovered row,
//! the open context menu and the scroll position. The page makes one with `cx.new(TableState::new)`, keeps the entity, and listens to
//! its [`TableEvent`]s (`cx.subscribe`) to sort its data, open the detail and act on a menu pick.

use super::model::{display_rows, visible_keys, ClickMods, Nav, Selection, Sort, TableRow};
use crate::MenuView;
use gpui::{
    Context, EventEmitter, FocusHandle, Pixels, Point, SharedString, UniformListScrollHandle,
};
use std::collections::{HashMap, HashSet};

/// What the table tells its page.
#[derive(Clone, Debug, PartialEq)]
pub enum TableEvent {
    /// A sortable header was pressed; the page sorts its rows by the new order and hands them back.
    SortChanged(Sort),
    /// The selection changed (a click, a key, Esc, the rows going away). Read it with [`TableState::selection`].
    SelectionChanged,
    /// A row was opened: double click, or Enter on the cursor row.
    Activate(SharedString),
    /// A group header was folded or opened.
    GroupToggled {
        group: SharedString,
        collapsed: bool,
    },
    /// A button of a rich group header was pressed: the group and the action's id.
    GroupAction {
        group: SharedString,
        action: SharedString,
    },
    /// A hover action of a row was pressed: the row and the action's id.
    RowAction {
        key: SharedString,
        action: SharedString,
    },
    /// A row of the context menu was picked: the rows it was for (the selection, or the row alone) and the menu row's index.
    MenuPick {
        keys: Vec<SharedString>,
        index: usize,
    },
}

/// A context menu that is open: where, for which rows, and its cursor.
#[derive(Clone, Debug)]
pub struct OpenMenu {
    pub keys: Vec<SharedString>,
    pub at: Point<Pixels>,
    pub view: MenuView,
}

pub struct TableState {
    pub(crate) widths: HashMap<SharedString, f32>,
    pub(crate) sort: Option<Sort>,
    pub(crate) selection: Selection,
    pub(crate) collapsed: HashSet<SharedString>,
    pub(crate) hovered: Option<SharedString>,
    pub(crate) menu: Option<OpenMenu>,
    pub(crate) scroll: UniformListScrollHandle,
    pub(crate) focus: FocusHandle,
    /// The column being resized: its id and its width when the drag began.
    pub(crate) resizing: Option<(SharedString, f32)>,
    pub(crate) page_rows: usize,
}

impl EventEmitter<TableEvent> for TableState {}

impl TableState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            widths: HashMap::new(),
            sort: None,
            selection: Selection::default(),
            collapsed: HashSet::new(),
            hovered: None,
            menu: None,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            resizing: None,
            page_rows: 10,
        }
    }

    pub fn selection(&self) -> &Selection {
        &self.selection
    }
    pub fn sort(&self) -> Option<&Sort> {
        self.sort.as_ref()
    }
    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }
    pub fn is_collapsed(&self, group: &str) -> bool {
        self.collapsed.contains(group)
    }
    pub fn scroll_handle(&self) -> &UniformListScrollHandle {
        &self.scroll
    }
    /// The width a column was dragged to, if it was.
    pub fn dragged_width(&self, column: &str) -> Option<f32> {
        self.widths.get(column).copied()
    }

    /// Sets the sort without telling the page (a page starts sorted by name, say).
    pub fn set_sort(&mut self, sort: Option<Sort>, cx: &mut Context<Self>) {
        self.sort = sort;
        cx.notify();
    }
    /// Folds or opens a group by the page's own choice (the Swift Containers page folds its inactive rows).
    pub fn set_collapsed(
        &mut self,
        group: impl Into<SharedString>,
        collapsed: bool,
        cx: &mut Context<Self>,
    ) {
        let group = group.into();
        if collapsed {
            self.collapsed.insert(group);
        } else {
            self.collapsed.remove(&group);
        }
        cx.notify();
    }
    pub fn toggle_group(&mut self, group: &SharedString, cx: &mut Context<Self>) {
        let collapsed = !self.collapsed.contains(group);
        self.set_collapsed(group.clone(), collapsed, cx);
        cx.emit(TableEvent::GroupToggled {
            group: group.clone(),
            collapsed,
        });
    }
    pub fn set_width(&mut self, column: &SharedString, width: f32, cx: &mut Context<Self>) {
        self.widths.insert(column.clone(), width);
        cx.notify();
    }
    /// Selects one row (a page opens the detail of the first container this way), and tells the page.
    pub fn select(&mut self, key: &SharedString, cx: &mut Context<Self>) {
        self.selection.select_only(key);
        cx.emit(TableEvent::SelectionChanged);
        cx.notify();
    }
    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            self.selection.clear();
            cx.emit(TableEvent::SelectionChanged);
        }
        cx.notify();
    }
    /// The page's data changed: rows that went away leave the selection. Call it where the page replaces its rows; it tells the page only
    /// when the selection really changed.
    pub fn rows_changed(&mut self, rows: &[TableRow], cx: &mut Context<Self>) {
        let before = self.selection.len();
        self.selection.retain_in(rows);
        if self.selection.len() != before {
            cx.emit(TableEvent::SelectionChanged);
            cx.notify();
        }
    }

    pub(crate) fn press_header(&mut self, column: &SharedString, cx: &mut Context<Self>) {
        let sort = Sort::after_press(self.sort.as_ref(), column);
        self.sort = Some(sort.clone());
        cx.emit(TableEvent::SortChanged(sort));
        cx.notify();
    }

    /// A click on a row with the pointer's modifiers (the table calls this; a test or a picture may too).
    pub fn click_row(
        &mut self,
        key: &SharedString,
        mods: ClickMods,
        rows: &[TableRow],
        cx: &mut Context<Self>,
    ) {
        let lines = display_rows(rows, &self.collapsed);
        let visible = visible_keys(rows, &lines);
        self.selection.click(key, mods, &visible);
        cx.emit(TableEvent::SelectionChanged);
        cx.notify();
    }

    /// A movement key. Returns the display line the cursor reached, for scrolling.
    pub(crate) fn navigate(
        &mut self,
        nav: Nav,
        extend: bool,
        rows: &[TableRow],
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        let lines = display_rows(rows, &self.collapsed);
        let visible = visible_keys(rows, &lines);
        let key = self
            .selection
            .navigate(nav, extend, &visible, self.page_rows)?;
        cx.emit(TableEvent::SelectionChanged);
        cx.notify();
        lines
            .iter()
            .position(|l| matches!(l, super::model::DisplayRow::Item(i) if rows[*i].key == key))
    }

    pub(crate) fn select_all(&mut self, rows: &[TableRow], cx: &mut Context<Self>) {
        let lines = display_rows(rows, &self.collapsed);
        let visible = visible_keys(rows, &lines);
        self.selection.select_all(&visible);
        cx.emit(TableEvent::SelectionChanged);
        cx.notify();
    }

    /// A right click on a row: the menu is for the whole selection when the row is in it, otherwise the row alone is selected first.
    pub fn open_menu(
        &mut self,
        key: &SharedString,
        rows: &[TableRow],
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let keys = if self.selection.contains(key) {
            self.selection.keys_in(rows)
        } else {
            self.selection.select_only(key);
            cx.emit(TableEvent::SelectionChanged);
            vec![key.clone()]
        };
        self.menu = Some(OpenMenu {
            keys,
            at,
            view: MenuView::default(),
        });
        cx.notify();
    }

    /// Holds a row as the hovered one (a picture of the hover state).
    pub fn set_hovered(&mut self, key: Option<SharedString>, cx: &mut Context<Self>) {
        self.hovered = key;
        cx.notify();
    }

    pub fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }
    pub fn menu_is_open(&self) -> bool {
        self.menu.is_some()
    }
}
