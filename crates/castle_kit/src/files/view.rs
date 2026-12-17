// Colima Desk's own: written for castle_kit (MIT); the measures are those of `Sources/DeskFiles/FilesView.swift`.
//! The Files tab you draw. [`FilesView`] is a function of [`FilesData`] (what the page's state says) and reports the person's moves as
//! [`FilesEvent`]s through one callback; [`FilesViewState`] keeps only what the screen itself remembers (scroll, hover, the open menu).

use super::model::*;
use crate::TipExt as _;
use crate::{
    choice_menu_with, icon, test_id::TestIdExt as _, text_style, with_focus_ring, MenuEvent,
    MenuRow, MenuSpec, MenuView, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use gpui::{
    anchored, deferred, div, prelude::*, px, uniform_list, Anchor, AnyElement, App, Context,
    ElementId, Entity, FocusHandle, MouseButton, Pixels, Point, ScrollStrategy, SharedString,
    UniformListScrollHandle, Window,
};
use std::rc::Rc;

pub const HEADER_HEIGHT: f32 = 28.0;
pub const ROW_HEIGHT: f32 = 20.0;
pub const INDENT: f32 = 16.0;
pub const DATE_WIDTH: f32 = 178.0;
pub const SIZE_WIDTH: f32 = 86.0;
pub const KIND_WIDTH: f32 = 85.0;
pub const PREVIEW_HEIGHT: f32 = 180.0;
/// The room the table keeps at its sides (`FilesTable.inset`).
const INSET: f32 = 10.0;
const FIRST_ROW_GAP: f32 = 5.0;
const NAME_START: f32 = 36.0;
const PATH_LINE: f32 = 26.0;

/// What the person did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilesEvent {
    /// One click on a row.
    Select(String),
    /// A double click, or Enter: a folder opens in place, a link is followed, a file is selected.
    Open(String),
    /// The disclosure triangle of a folder.
    Toggle(String),
    Sort(SortColumn),
    /// The path line's Up button.
    Up,
    /// A part of the path line.
    Navigate(String),
    /// The error screen's button.
    Retry,
    /// A command of a row's context menu.
    Menu(String, FilesMenuCommand),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilesMenuCommand {
    CopyPath,
    Download,
    OpenInTerminal,
}

/// What the page's state says the tab shows.
#[derive(Clone)]
pub struct FilesData {
    /// The folder the table lists, and the root it may not go above ("/" or a volume's "/volume").
    pub path: String,
    pub root: String,
    pub listing: Listing,
    /// The listing stopped early: the list may miss entries.
    pub truncated: bool,
    pub rows: Rc<[FileRow]>,
    pub selection: Option<String>,
    pub sort: SortColumn,
    pub ascending: bool,
    pub preview: Preview,
    /// The page has a Terminal tab to open a folder in (adds "Open in Terminal" to the menu).
    pub terminal: bool,
}

impl FilesData {
    pub fn new(path: impl Into<String>) -> Self {
        let path = path.into();
        Self {
            root: "/".into(),
            path,
            listing: Listing::Loaded,
            truncated: false,
            rows: Rc::from(Vec::new()),
            selection: None,
            sort: SortColumn::Name,
            ascending: true,
            preview: Preview::None,
            terminal: true,
        }
    }
    pub fn selected(&self) -> Option<&FileRow> {
        let s = self.selection.as_deref()?;
        self.rows.iter().find(|r| r.node.path == s)
    }
}

struct OpenMenu {
    path: String,
    at: Point<Pixels>,
    view: MenuView,
}

/// What the screen remembers between frames.
pub struct FilesViewState {
    scroll: UniformListScrollHandle,
    hovered: Option<String>,
    menu: Option<OpenMenu>,
    focus: FocusHandle,
}

impl FilesViewState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            scroll: UniformListScrollHandle::new(),
            hovered: None,
            menu: None,
            focus: cx.focus_handle(),
        }
    }
    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }
    /// Holds a row as the hovered one (a picture of the hover state).
    pub fn set_hovered(&mut self, path: Option<String>, cx: &mut Context<Self>) {
        self.hovered = path;
        cx.notify();
    }
    /// Opens the context menu of a row at a point (a picture of the menu).
    pub fn open_menu(&mut self, path: &str, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.menu = Some(OpenMenu {
            path: path.into(),
            at,
            view: MenuView::default(),
        });
        cx.notify();
    }
    pub fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }
}

type OnEvent = Rc<dyn Fn(FilesEvent, &mut Window, &mut App)>;

/// The Files tab. `FilesView::new("containers-files", &state, data, |event, window, cx| ..)`.
#[derive(IntoElement)]
pub struct FilesView {
    id: SharedString,
    state: Entity<FilesViewState>,
    data: FilesData,
    on_event: OnEvent,
}

impl FilesView {
    pub fn new(
        id: impl Into<SharedString>,
        state: &Entity<FilesViewState>,
        data: FilesData,
        on_event: impl Fn(FilesEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            data,
            on_event: Rc::new(on_event),
        }
    }
}

fn sub_id(id: &str, tail: &str) -> ElementId {
    ElementId::from(SharedString::from(format!("{id}-{tail}")))
}

fn menu_rows(data: &FilesData, path: &str) -> Vec<(MenuRow, FilesMenuCommand)> {
    let is_file = data
        .rows
        .iter()
        .find(|r| r.node.path == path)
        .is_some_and(|r| r.node.kind == NodeKind::File);
    let mut rows = vec![(MenuRow::new("Copy Path"), FilesMenuCommand::CopyPath)];
    if is_file {
        rows.push((MenuRow::new("Download"), FilesMenuCommand::Download));
    }
    if data.terminal {
        rows.push((
            MenuRow::new("Open in Terminal"),
            FilesMenuCommand::OpenInTerminal,
        ));
    }
    rows
}

impl RenderOnce for FilesView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let FilesView {
            id,
            state,
            data,
            on_event,
        } = self;
        let id: String = id.to_string();
        let st = state.read(cx);
        let focus = st.focus.clone();
        let scroll = st.scroll.clone();
        let open_menu = st.menu.as_ref().map(|m| (m.path.clone(), m.at, m.view));
        let mut root = div()
            .id(sub_id(&id, "view"))
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.color(&color::PAGE))
            .track_focus(&focus)
            .relative();

        // ---- path line (only away from the top)
        if data.path != data.root {
            let up_ok = data.path != data.root;
            let ev = on_event.clone();
            let mut line = div()
                .flex_none()
                .h(px(PATH_LINE))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(metrics::S8))
                .px(px(INSET + metrics::S4));
            let up = div()
                .id(sub_id(&id, "up"))
                .size(px(20.0))
                .rounded(px(5.0))
                .flex()
                .items_center()
                .justify_center()
                .when(up_ok, |d| {
                    d.cursor_pointer()
                        .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
                        .on_click(move |_, window, cx| (ev)(FilesEvent::Up, window, cx))
                })
                .tip("Enclosing folder")
                .child(
                    icon("chevron-up", 12.0, theme.color(&color::TEXT2))
                        .point(13.0)
                        .weight(crate::symbols::Weight::Semibold),
                );
            let up = if up_ok {
                with_focus_ring(up, sub_id(&id, "up"), 5.0, false, false, &theme, window, cx)
            } else {
                up
            };
            line = line.child(up.test_id(format!("{id}-up")));
            let parts = crumbs_in(&data.path, &data.root);
            let n = parts.len();
            let mut trail = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .min_w_0()
                .overflow_hidden();
            for (i, c) in parts.into_iter().enumerate() {
                if i > 1 {
                    // `FilesView.swift:52`: caption (11 pt) regular.
                    trail = trail
                        .child(icon("chevron-right", 9.0, theme.color(&color::TEXT3)).point(11.0));
                }
                let last = i == n - 1;
                let ev = on_event.clone();
                let path = c.path.clone();
                let crumb = text_style(
                    div().id(sub_id(&id, &format!("crumb-{i}"))),
                    if last {
                        TextStyle::CaptionSemibold
                    } else {
                        TextStyle::Caption
                    },
                )
                .text_color(theme.color(if last { &color::TEXT } else { &color::LINK }))
                .whitespace_nowrap()
                .cursor_pointer()
                .on_click(move |_, window, cx| (ev)(FilesEvent::Navigate(path.clone()), window, cx))
                .child(SharedString::from(c.name));
                let crumb = with_focus_ring(
                    crumb,
                    sub_id(&id, &format!("crumb-{i}")),
                    4.0,
                    false,
                    false,
                    &theme,
                    window,
                    cx,
                );
                trail = trail.child(crumb.test_id(format!("{id}-crumb-{i}")));
            }
            root = root.child(line.child(trail.test_id(format!("{id}-path"))));
        }

        // ---- the listing
        let listing: AnyElement = match &data.listing {
            Listing::Idle | Listing::Loading => div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(metrics::S12))
                .child(
                    div()
                        .w(px(160.0))
                        .h(px(4.0))
                        .rounded_full()
                        .bg(theme.color(&color::FILL2))
                        .child(
                            div()
                                .w(px(54.0))
                                .h_full()
                                .rounded_full()
                                .bg(theme.color(&color::ACCENT)),
                        ),
                )
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT2))
                        .child("Reading the folder"),
                )
                .test_id(format!("{id}-loading"))
                .into_any_element(),
            Listing::Failed(sentence) => {
                let ev = on_event.clone();
                crate::log_view::error_screen(
                    format!("{id}-error"),
                    "Could not open this folder",
                    sentence.clone(),
                    None,
                    move |window, cx| (ev)(FilesEvent::Retry, window, cx),
                    window,
                    cx,
                )
                .into_any_element()
            }
            Listing::Loaded => {
                let mut col = div().flex_1().min_h_0().flex().flex_col();
                col = col.child(header(&id, &data, &on_event, &theme, window, cx));
                if data.truncated {
                    col = col.child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT2))
                            .px(px(INSET))
                            .py(px(metrics::S4))
                            .child(
                                "This folder holds too much to list in full: some entries are not shown.",
                            )
                            .test_id(format!("{id}-truncated")),
                    );
                }
                if data.rows.is_empty() {
                    col.child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(metrics::S4))
                            .child(
                                text_style(div(), TextStyle::BodyMedium)
                                    .text_size(px(15.0))
                                    .text_color(theme.color(&color::TEXT))
                                    .child("This folder is empty"),
                            )
                            .child(
                                text_style(div(), TextStyle::Body)
                                    .text_color(theme.color(&color::TEXT2))
                                    .child(SharedString::from(format!(
                                        "Nothing is stored directly in {}.",
                                        data.path
                                    ))),
                            )
                            .test_id(format!("{id}-empty")),
                    )
                    .into_any_element()
                } else {
                    let rows = data.rows.clone();
                    let selection = data.selection.clone();
                    let ev = on_event.clone();
                    let menu_state = state.clone();
                    let list_state = state.clone();
                    let list_id = id.clone();
                    let theme_row = theme;
                    let count = rows.len();
                    let list = uniform_list(sub_id(&id, "rows"), count, move |range, _, cx| {
                        let hov = list_state.read(cx).hovered.clone();
                        range
                            .map(|ix| {
                                file_row(
                                    &list_id,
                                    &rows[ix],
                                    ix,
                                    selection.as_deref() == Some(rows[ix].node.path.as_str()),
                                    hov.as_deref() == Some(rows[ix].node.path.as_str()),
                                    &ev,
                                    &menu_state,
                                    &list_state,
                                    &theme_row,
                                )
                            })
                            .collect()
                    })
                    .track_scroll(&scroll)
                    .size_full();
                    col.child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .pt(px(FIRST_ROW_GAP))
                            .pb(px(metrics::S12))
                            .child(list)
                            .test_id(format!("{id}-list")),
                    )
                    .into_any_element()
                }
            }
        };
        root = root.child(listing);

        // ---- the preview of a selected file
        if let Some(row) = data.selected().filter(|r| r.node.kind == NodeKind::File) {
            root = root.child(preview_pane(&id, row, &data.preview, &theme));
        }

        // ---- keys: arrows move the selection, Right and Left open and close a folder, Enter opens
        let key_rows = data.rows.clone();
        let key_sel = data.selection.clone();
        let key_ev = on_event.clone();
        let key_scroll = scroll.clone();
        root = root.on_key_down(move |ev, window, cx| {
            let key = ev.keystroke.key.as_str();
            let at = key_sel
                .as_deref()
                .and_then(|s| key_rows.iter().position(|r| r.node.path == s));
            let send = |e: FilesEvent, window: &mut Window, cx: &mut App| (key_ev)(e, window, cx);
            match key {
                "down" | "up" if !key_rows.is_empty() => {
                    let to = match (key, at) {
                        ("down", None) => 0,
                        ("up", None) => key_rows.len() - 1,
                        ("down", Some(i)) => (i + 1).min(key_rows.len() - 1),
                        (_, Some(i)) => i.saturating_sub(1),
                        _ => 0,
                    };
                    key_scroll.scroll_to_item(to, ScrollStrategy::Nearest);
                    send(
                        FilesEvent::Select(key_rows[to].node.path.clone()),
                        window,
                        cx,
                    );
                    cx.stop_propagation();
                }
                "right" | "left" => {
                    if let Some(i) = at {
                        let r = &key_rows[i];
                        let open = r.folder.as_ref().is_some_and(|f| f.is_open());
                        if r.folder.is_some() && (key == "right") != open {
                            send(FilesEvent::Toggle(r.node.path.clone()), window, cx);
                            cx.stop_propagation();
                        }
                    }
                }
                "enter" => {
                    if let Some(i) = at {
                        send(FilesEvent::Open(key_rows[i].node.path.clone()), window, cx);
                        cx.stop_propagation();
                    }
                }
                _ => {}
            }
        });

        // ---- context menu
        if let Some((path, at, view)) = open_menu {
            let items = menu_rows(&data, &path);
            let spec = MenuSpec {
                rows: items.iter().map(|(r, _)| r.clone()).collect(),
                ..Default::default()
            };
            let commands: Vec<FilesMenuCommand> = items.iter().map(|(_, c)| *c).collect();
            let menu_state = state.clone();
            let ev = on_event.clone();
            let pick_path = path.clone();
            let handler: crate::MenuHandler = Rc::new(move |e, window, cx| match e {
                MenuEvent::Pick(index) => {
                    menu_state.update(cx, |s, cx| s.close_menu(cx));
                    if let Some(c) = commands.get(index) {
                        (ev)(FilesEvent::Menu(pick_path.clone(), *c), window, cx);
                    }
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
            let mut v = view;
            v.glass_by_caller = false;
            let panel = choice_menu_with(format!("{id}-menu"), &spec, &v, &theme, handler, None);
            let close = state.clone();
            let close_r = state.clone();
            root = root.child(
                deferred(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            close.update(cx, |s, cx| s.close_menu(cx));
                            window.refresh();
                        })
                        .on_mouse_down(MouseButton::Right, move |_, window, cx| {
                            close_r.update(cx, |s, cx| s.close_menu(cx));
                            window.refresh();
                        })
                        .child(
                            anchored()
                                .position(at)
                                .anchor(Anchor::TopLeft)
                                .snap_to_window_with_margin(px(8.0))
                                .child(panel.test_id(format!("{id}-menu"))),
                        ),
                )
                .with_priority(2),
            );
        }
        root.test_id(id)
    }
}

fn header(
    id: &str,
    data: &FilesData,
    on_event: &OnEvent,
    theme: &crate::Theme,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let sep = theme.color(&color::SEP);
    let button = |column: SortColumn, title: &'static str, window: &mut Window, cx: &mut App| {
        let active = data.sort == column;
        let ev = on_event.clone();
        let mut b = text_style(
            div().id(sub_id(id, &format!("sort-{}", column.id()))),
            TextStyle::Body,
        )
        .flex()
        .flex_row()
        .items_center()
        .gap(px(3.0))
        .text_color(theme.color(&color::TEXT))
        .cursor_pointer()
        .on_click(move |_, window, cx| (ev)(FilesEvent::Sort(column), window, cx))
        .child(title);
        if active {
            b = b.child(
                icon(
                    if data.ascending {
                        "chevron-up"
                    } else {
                        "chevron-down"
                    },
                    10.0,
                    theme.color(&color::TEXT2),
                )
                .point(11.0),
            );
        }
        with_focus_ring(
            b,
            sub_id(id, &format!("sort-{}", column.id())),
            4.0,
            false,
            false,
            theme,
            window,
            cx,
        )
        .test_id(format!("{id}-sort-{}", column.id()))
    };
    let cell = |w: f32, content: AnyElement| {
        div()
            .w(px(w))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(metrics::S8))
            .child(div().w(px(1.0)).h(px(14.0)).bg(sep))
            .child(content)
    };
    div()
        .id(sub_id(id, "header"))
        .flex_none()
        .h(px(HEADER_HEIGHT))
        .flex()
        .flex_row()
        .items_center()
        .px(px(INSET))
        .border_b(px(0.5))
        .border_color(sep)
        .child(div().flex_1().pl(px(NAME_START)).child(button(
            SortColumn::Name,
            "Name",
            window,
            cx,
        )))
        .child(cell(
            DATE_WIDTH,
            button(SortColumn::Modified, "Date Modified", window, cx).into_any_element(),
        ))
        .child(cell(
            SIZE_WIDTH,
            button(SortColumn::Size, "Size", window, cx).into_any_element(),
        ))
        .child(cell(
            KIND_WIDTH,
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT))
                .child("Kind")
                .into_any_element(),
        ))
        .test_id(format!("{id}-header"))
}

#[allow(clippy::too_many_arguments)]
fn file_row(
    id: &str,
    row: &FileRow,
    index: usize,
    selected: bool,
    hover: bool,
    on_event: &OnEvent,
    menu_state: &Entity<FilesViewState>,
    hover_state: &Entity<FilesViewState>,
    theme: &crate::Theme,
) -> AnyElement {
    let node = &row.node;
    let path = node.path.clone();
    let fill = if selected {
        Some(theme.color(&color::ROW_SELECTED))
    } else if hover {
        Some(theme.color(&color::ROW_HOVER))
    } else if index % 2 == 1 {
        let mut f = theme.color(&color::FILL);
        f.a *= 0.55;
        Some(f)
    } else {
        None
    };
    let glyph = match node.kind {
        NodeKind::Folder => "folder-fill",
        NodeKind::Link => "link",
        NodeKind::File => "doc",
        NodeKind::Other => "folder-question",
    };
    let glyph_ink = if node.kind == NodeKind::Folder {
        color::LINK
    } else {
        color::TEXT2
    };
    // The disclosure triangle (folders only).
    let disclosure: AnyElement = if let Some(state) = &row.folder {
        let ev = on_event.clone();
        let p = path.clone();
        div()
            .id(sub_id(id, &format!("toggle-{}", node.name)))
            .w(px(16.0))
            .h(px(ROW_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                (ev)(FilesEvent::Toggle(p.clone()), window, cx)
            })
            .child(
                icon(
                    if state.is_open() || *state == FolderState::Loading {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    10.0,
                    theme.color(&color::TEXT2),
                )
                .point(10.0)
                .weight(crate::symbols::Weight::Semibold),
            )
            .test_id(format!("{id}-toggle-{}", node.name))
            .into_any_element()
    } else {
        div().w(px(16.0)).flex_none().into_any_element()
    };
    let mut name = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .overflow_hidden()
        .child(div().w(px(row.depth as f32 * INDENT)).flex_none())
        .child(disclosure)
        .child(
            div()
                .w(px(20.0))
                .flex_none()
                .flex()
                .justify_center()
                .child(icon(glyph, 13.0, theme.color(&glyph_ink)).point(13.0)),
        )
        .child(
            text_style(div(), TextStyle::Body)
                .pl(px(metrics::S4))
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(theme.color(&color::TEXT))
                .child(SharedString::from(node.name.clone())),
        );
    match &row.folder {
        Some(FolderState::Failed(message)) => {
            name = name.child(
                text_style(div(), TextStyle::Caption)
                    .pl(px(metrics::S8))
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .overflow_hidden()
                    .text_color(theme.color(&color::RED_INK))
                    .child(SharedString::from(message.clone())),
            );
        }
        Some(FolderState::Loading) => {
            name = name.child(
                text_style(div(), TextStyle::Caption)
                    .pl(px(metrics::S8))
                    .whitespace_nowrap()
                    .text_color(theme.color(&color::TEXT3))
                    .child("Reading…"),
            );
        }
        _ => {}
    }
    let cell = |w: f32, text: String, mono: bool| {
        let _ = mono;
        text_style(div(), TextStyle::Body)
            .w(px(w))
            .flex_none()
            .pl(px(metrics::S8 + 0.5))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_color(theme.color(&color::TEXT2))
            .child(SharedString::from(text))
    };
    let click_ev = on_event.clone();
    let click_path = path.clone();
    let menu = menu_state.clone();
    let menu_path = path.clone();
    let hover_s = hover_state.clone();
    let hover_p = path.clone();
    let mut inner = div()
        .id(sub_id(id, &format!("row-{}", node.name)))
        .h(px(ROW_HEIGHT))
        .w_full()
        .px(px(metrics::S4))
        .rounded(px(5.0))
        .flex()
        .flex_row()
        .items_center()
        .child(name)
        .child(cell(DATE_WIDTH, node.modified_text.clone(), false))
        .child(cell(SIZE_WIDTH, node.size_text(), true))
        .child(cell(KIND_WIDTH, kind_word(node.kind).to_string(), false))
        .on_hover(move |over, _, cx| {
            hover_s.update(cx, |s, cx| {
                if *over {
                    s.hovered = Some(hover_p.clone());
                    cx.notify();
                } else if s.hovered.as_deref() == Some(hover_p.as_str()) {
                    s.hovered = None;
                    cx.notify();
                }
            });
        })
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            let e = if ev.click_count >= 2 {
                FilesEvent::Open(click_path.clone())
            } else {
                FilesEvent::Select(click_path.clone())
            };
            (click_ev)(e, window, cx);
        })
        .on_mouse_down(MouseButton::Right, move |ev, window, cx| {
            let at = ev.position;
            menu.update(cx, |s, cx| s.open_menu(&menu_path, at, cx));
            window.refresh();
        });
    if let Some(fill) = fill {
        inner = inner.bg(fill);
    }
    inner
        .test_id(format!("{id}-row-{}", node.name))
        .into_any_element()
}

fn preview_pane(id: &str, row: &FileRow, preview: &Preview, theme: &crate::Theme) -> AnyElement {
    let node = &row.node;
    let mut facts = vec![node.path.clone(), format_size(node.size)];
    if !node.mode.is_empty() {
        facts.push(node.mode.clone());
    }
    let mut pane = div()
        .id(sub_id(id, "preview"))
        .flex_none()
        .h(px(PREVIEW_HEIGHT))
        .w_full()
        .p(px(metrics::S12))
        .flex()
        .flex_col()
        .gap(px(metrics::S8))
        .bg(theme.color(&color::CARD))
        .rounded_t(px(12.0))
        .child(
            text_style(div(), TextStyle::BodySemibold)
                .text_color(theme.color(&color::TEXT))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(SharedString::from(node.name.clone())),
        )
        .child(
            text_style(div(), TextStyle::Caption)
                .text_color(theme.color(&color::TEXT2))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(SharedString::from(facts.join(". "))),
        )
        .child(div().h(px(1.0)).w_full().bg(theme.color(&color::SEP)));
    pane = match preview {
        Preview::None => pane,
        Preview::Loading => pane.child(
            div()
                .w(px(120.0))
                .h(px(4.0))
                .rounded_full()
                .bg(theme.color(&color::FILL2)),
        ),
        Preview::Text { text, truncated } => {
            let body = div()
                .id(sub_id(id, "preview-text"))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(
                    text_style(div(), TextStyle::Mono)
                        .text_size(px(11.0))
                        .text_color(theme.color(&color::TEXT))
                        .child(SharedString::from(text.clone())),
                );
            let p = pane.child(body);
            if *truncated {
                p.child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT2))
                        .child("Only the start of the file is shown."),
                )
            } else {
                p
            }
        }
        Preview::Unavailable(why) => pane.child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .child(SharedString::from(why.clone()))
                .test_id(format!("{id}-no-preview")),
        ),
    };
    pane.test_id(format!("{id}-preview")).into_any_element()
}
