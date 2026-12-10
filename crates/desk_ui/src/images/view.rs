// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Images page: toolbar, list with search and sort, detail with Info, Terminal and Files, the Pull and Import sheets, the
//! delete and prune dialogs, the engine-off and error screens. The Rust twin of `Sources/FeatureImages/ImagesView.swift`.

use super::shared::{self, send, Row, Value};
use crate::{runtime::EffectRunner, PageEnv};
use castle_kit::{
    checkbox,
    list_detail::{self, DetailTab as KitTab, ListDetail, ListDetailEvent, ListDetailState},
    new_single_line,
    pill::Tone,
    sheet::{Sheet, SheetButton, SheetRole, SheetWidth},
    sheet_host::sheet_host,
    table::{GroupHead, RowAction, Table, TableEvent, TableRow, TableState},
    test_id::TestIdExt as _,
    text_field, text_style,
    toolbar::{ToolbarItem, ToolbarSpec},
    Button, ButtonRole, CheckState, EmptyState, FieldEditor, MenuRow, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::TargetId;
use desk_state::images::{
    arch_badge, direction, fmt, is_engine_off, Action, DetailTab, Dialog, EngineOffTap,
    FilesAction, ImageRow, ImagesState, ImportAction, ImportPhase, Layer, Phase, PullAction,
    PullPhase, PullState, RefCheck, SortField,
};
use desk_state::{PresentationAction, Reducer};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Entity, FocusHandle, KeyDownEvent, Render,
    SharedString, Window,
};
use std::collections::HashMap;
use std::rc::Rc;

/// The sheets the page draws; the host keeps the last one while it leaves.
#[derive(Clone, PartialEq, Debug)]
enum SheetKind {
    Delete,
    Blocked,
    Prune,
    Pull,
    ImportPath,
    Importing,
}

type Step = fn(&mut ImagesState);

pub struct ImagesView {
    state: ImagesState,
    runner: EffectRunner<Action>,
    table: Entity<TableState>,
    ld: Entity<ListDetailState>,
    search: FieldEditor,
    pull_ref: FieldEditor,
    import_path: FieldEditor,
    sort_menu: bool,
    script: Vec<Step>,
    scripted: bool,
    focus: FocusHandle,
    toolbar: crate::shell::ToolbarSlots,
}

impl ImagesView {
    pub fn new(env: &PageEnv, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let table = cx.new(TableState::new);
        cx.observe(&table, |_, _, cx| cx.notify()).detach();
        let ld = cx.new(ListDetailState::new);
        cx.observe(&ld, |_, _, cx| cx.notify()).detach();
        let focus_table = table.read(cx).focus_handle().clone();
        ld.update(cx, |s, _| s.set_list_focus(focus_table));
        let search = new_single_line("Search", window, cx);
        let pull_ref = new_single_line("nginx or ghcr.io/acme/app:2.0", window, cx);
        let import_path = new_single_line("/path/to/image.tar", window, cx);
        for editor in [&search, &pull_ref, &import_path] {
            if let Some(input) = editor.single_state() {
                let is_search = editor.single_state() == search.single_state();
                cx.subscribe(
                    input,
                    move |this, _, event: &castle_kit::gpui_base::input::InputEvent, cx| {
                        use castle_kit::gpui_base::input::InputEvent;
                        // Focus is the person's, so it comes in as an action (`SetSearchFocused`), never written from render.
                        match event {
                            InputEvent::Focus if is_search => {
                                this.dispatch(Action::SetSearchFocused(true), cx)
                            }
                            InputEvent::Blur if is_search => {
                                this.dispatch(Action::SetSearchFocused(false), cx)
                            }
                            _ => this.fields_changed(cx),
                        }
                    },
                )
                .detach();
            }
        }
        cx.subscribe(&table, |this, table, ev: &TableEvent, cx| {
            this.table_event(table, ev, cx)
        })
        .detach();
        cx.subscribe(&ld, |this, _, ev: &ListDetailEvent, cx| {
            let ListDetailEvent::TabChanged(ix) = ev;
            let tab = [DetailTab::Info, DetailTab::Terminal, DetailTab::Files][(*ix).min(2)];
            this.dispatch(Action::DetailTabSelected(tab), cx);
        })
        .detach();
        let mut state = ImagesState::new(env.target_handle.clone());
        let script = env.state.as_deref().map(script_for).unwrap_or_default();
        let forced_loading = env.state.as_deref() == Some("loading");
        let focus = cx.focus_handle();
        let mut me = Self {
            state: {
                state.native_arch = "arm64".into();
                state
            },
            runner: EffectRunner::new(env.clients.clone()),
            toolbar: env.toolbar.clone(),
            table,
            ld,
            search,
            pull_ref,
            import_path,
            sort_menu: env.state.as_deref() == Some("sort-menu"),
            script,
            scripted: false,
            focus,
        };
        if forced_loading {
            me.state.phase = Phase::Loading;
            me.scripted = true;
        } else if env.state.as_deref() == Some("empty") {
            me.state.phase = Phase::Loaded;
            me.scripted = true;
            for step in std::mem::take(&mut me.script) {
                step(&mut me.state);
            }
        } else {
            me.dispatch(Action::OnAppear, cx);
            // No target because the machines failed, are absent or Colima is missing: the screen that says so.
            if let Some(e) = env.no_target.as_ref().and_then(|r| r.error()) {
                me.state.phase = Phase::Failed(e);
            }
        }
        me
    }

    fn dispatch(&mut self, action: Action, cx: &mut Context<Self>) {
        let effect = desk_state::images::reducer().reduce(&mut self.state, action);
        self.runner
            .run_effect(effect, cx, |this, a, cx| this.dispatch(a, cx));
        // A named state (`--state`) is set up once, when the first answer is in.
        if !self.scripted && matches!(self.state.phase, Phase::Loaded | Phase::Failed(_)) {
            self.scripted = true;
            for step in std::mem::take(&mut self.script) {
                step(&mut self.state);
            }
        }
        cx.notify();
    }

    fn fields_changed(&mut self, cx: &mut Context<Self>) {
        let search = self.search.value(cx);
        if search != self.state.search {
            self.dispatch(Action::SearchChanged(search), cx);
        }
        let reference = self.pull_ref.value(cx);
        if self
            .state
            .pull
            .as_ref()
            .is_some_and(|p| p.reference != reference)
        {
            self.dispatch(
                Action::Pull(PresentationAction::Presented(PullAction::ReferenceChanged(
                    reference,
                ))),
                cx,
            );
        }
        let path = self.import_path.value(cx);
        if self.state.import_path.as_ref().is_some_and(|p| *p != path) {
            self.dispatch(Action::ImportPathChanged(path), cx);
        }
    }

    fn table_event(&mut self, table: Entity<TableState>, ev: &TableEvent, cx: &mut Context<Self>) {
        match ev {
            TableEvent::SelectionChanged => {
                let now = table.read(cx).selection().single().map(|k| k.to_string());
                if now != self.state.selection {
                    let id = now.or_else(|| self.state.selection.clone());
                    if let Some(id) = id {
                        self.dispatch(Action::RowTapped(id), cx);
                    }
                }
            }
            TableEvent::RowAction { key, action } if action.as_ref() == "delete" => {
                self.dispatch(Action::DeleteTapped(key.to_string()), cx)
            }
            TableEvent::GroupToggled { group, .. } if group.as_ref() == "unused" => {
                self.dispatch(Action::InactiveFoldToggled, cx)
            }
            TableEvent::MenuPick { keys, index } => {
                let Some(key) = keys.first().map(|k| k.to_string()) else {
                    return;
                };
                let row = self.state.rows().into_iter().find(|r| r.id() == key);
                match (index, row) {
                    (0, Some(row)) => self.dispatch(Action::RunTapped(row.display_name()), cx),
                    (_, Some(_)) => self.dispatch(Action::DeleteTapped(key), cx),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn key_down(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let command = k.modifiers.platform || k.modifiers.control;
        match k.key.as_str() {
            "escape" => {
                self.sort_menu = false;
                self.dispatch(Action::EscapePressed, cx)
            }
            "delete" | "backspace" if command && !self.state.search_focused => {
                self.dispatch(Action::DeleteSelectedTapped, cx)
            }
            "n" if command => self.dispatch(Action::PullTapped, cx),
            "r" if command => self.dispatch(Action::RefreshTapped, cx),
            "k" if command && k.modifiers.shift => self.dispatch(Action::PruneTapped, cx),
            "i" if command && k.modifiers.shift => self.dispatch(Action::ImportTapped, cx),
            _ => {}
        }
    }

    fn sheet_kind(&self) -> Option<SheetKind> {
        match &self.state.dialog {
            Some(Dialog::Delete(_)) => return Some(SheetKind::Delete),
            Some(Dialog::Blocked(_)) => return Some(SheetKind::Blocked),
            Some(Dialog::Prune) => return Some(SheetKind::Prune),
            None => {}
        }
        if self.state.pull.is_presented() {
            Some(SheetKind::Pull)
        } else if self.state.import_path.is_some() {
            Some(SheetKind::ImportPath)
        } else if self.state.importing.is_presented() {
            Some(SheetKind::Importing)
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------------------------------------------------------------

impl Render for ImagesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let me = cx.entity();
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        // The editors follow the state (a picked search result, a cleared search).
        shared::sync_field(&self.search, &self.state.search, window, cx);
        if let Some(p) = self.state.pull.as_ref() {
            shared::sync_field(&self.pull_ref, &p.reference, window, cx);
        }
        if let Some(p) = &self.state.import_path {
            shared::sync_field(&self.import_path, p, window, cx);
        }

        let loaded = self.state.is_loaded();
        let has_selection = self.state.selected_row().is_some();
        let engine_off = matches!(&self.state.phase, Phase::Failed(e) if is_engine_off(e) || self.state.engine_starting);
        let mut bar = ToolbarSpec::new();
        let mut subtitle = None;
        if !engine_off {
            subtitle = Some(self.state.subtitle());
            bar = bar
                .list_item(
                    ToolbarItem::icon("refresh", "refresh-cw", "Refresh Images", {
                        let c = send(&me, Action::RefreshTapped, d);
                        move |e, w, a| c(e, w, a)
                    })
                    .enabled(loaded || matches!(self.state.phase, Phase::Failed(_))),
                )
                .list_item(
                    ToolbarItem::icon("prune", "trash", "Prune Unused Images", {
                        let c = send(&me, Action::PruneTapped, d);
                        move |e, w, a| c(e, w, a)
                    })
                    .enabled(self.state.can_prune()),
                )
                .list_item(
                    ToolbarItem::icon("import", "arrow-down", "Import Image…", {
                        let c = send(&me, Action::ImportTapped, d);
                        move |e, w, a| c(e, w, a)
                    })
                    .enabled(loaded),
                )
                .lead_item(
                    ToolbarItem::icon("pull", "plus", "Pull Image", {
                        let c = send(&me, Action::PullTapped, d);
                        move |e, w, a| c(e, w, a)
                    })
                    .enabled(loaded),
                );
        }
        let tabs = [
            KitTab::new("info", "Info"),
            KitTab::new("terminal", "Terminal"),
            KitTab::new("files", "Files"),
        ];
        // The tab bar follows the state.
        let want_tab = match self.state.detail_tab {
            DetailTab::Info => 0,
            DetailTab::Terminal => 1,
            DetailTab::Files => 2,
        };
        if self.ld.read(cx).tab() != want_tab {
            self.ld.update(cx, |s, cx| s.set_tab(want_tab, cx));
        }
        if has_selection && loaded {
            let (ld, tab_set) = (self.ld.clone(), tabs.clone());
            bar = bar
                .tabs(
                    "images-tabs",
                    castle_kit::list_detail::tab_bar_width(tabs.len()),
                    move |window, cx| list_detail::tab_bar("images", &ld, &tab_set, window, cx),
                )
                .tail_item(ToolbarItem::icon("run", "play", "Run…", {
                    let reference = self
                        .state
                        .selected_row()
                        .map(|r| r.display_name())
                        .unwrap_or_default();
                    let c = send(&me, Action::RunTapped(reference), d);
                    move |e, w, a| c(e, w, a)
                }));
        }

        self.toolbar.set_toolbar("images", bar, cx);
        self.toolbar.set_subtitle(subtitle, cx);

        let body: AnyElement = match self.state.phase.clone() {
            Phase::Idle => div().size_full().into_any_element(),
            Phase::Loading => centre_text("Loading images…", "images-loading", &theme),
            Phase::Failed(error) => self.failure_screen(error, &me, cx),
            Phase::Loaded if self.state.images.is_empty() => shared::empty_screen(
                "images-empty",
                "box",
                "No images",
                "Pull an image and it shows up here.",
                "Pull Image",
                "images-empty-pull",
                send(&me, Action::PullTapped, d),
                cx,
            ),
            Phase::Loaded => self.list_and_detail(&tabs, &me, window, cx),
        };

        let mut root = div()
            .id("images-page")
            .size_full()
            .relative()
            .bg(theme.color(&color::PAGE))
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| this.key_down(ev, cx)))
            .child(div().flex_1().min_h_0().relative().child(body));
        if let Some(text) = self.state.toast.clone() {
            root = root.child(shared::toast_layer(&text, &theme));
        }
        let current = self.sheet_kind();
        let this: &Self = self;
        if let Some(overlay) = sheet_host(
            "images-sheets",
            current,
            &theme,
            window,
            cx,
            |kind, window, cx| this.sheet(kind, &me, window, cx),
        ) {
            root = root.child(overlay);
        }
        root.test_id("page.images").text("Images")
    }
}

fn centre_text(text: &str, id: &str, theme: &castle_kit::Theme) -> AnyElement {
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

impl ImagesView {
    fn failure_screen(
        &self,
        error: desk_model::DeskError,
        me: &Entity<Self>,
        cx: &App,
    ) -> AnyElement {
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        let btn = |id: &str, role: ButtonRole, label: &str, a: Action| -> AnyElement {
            let c = send(me, a, d);
            Button::new(SharedString::from(id.to_string()), role)
                .label(label.to_string())
                .on_click(move |e, w, a| c(e, w, a))
                .test_id(id.to_string())
                .into_any_element()
        };
        let machine = self
            .state
            .target
            .get()
            .map(|t: TargetId| {
                t.as_str()
                    .rsplit('/')
                    .next()
                    .unwrap_or("default")
                    .to_string()
            })
            .unwrap_or_else(|| "default".into());
        if self.state.engine_starting {
            return shared::StatusScreen {
                id: "images-engine-starting".into(),
                glyph: "power",
                warn: false,
                title: format!("Starting {machine}…"),
                message: "Starting Docker…".into(),
                buttons: vec![],
                detail: None,
            }
            .build(cx);
        }
        match shared::engine_kind(&error) {
            Some(shared::EngineKind::Stopped) => shared::StatusScreen {
                id: "images-engine-off".into(),
                glyph: "power",
                warn: false,
                title: format!("{machine} is stopped"),
                message: "Docker runs inside this machine. Start it to see your images.".into(),
                buttons: vec![
                    btn(
                        "images-engine-start",
                        ButtonRole::Primary,
                        &format!("Start {machine}"),
                        Action::EngineOff(EngineOffTap::Start),
                    ),
                    btn(
                        "images-engine-machines",
                        ButtonRole::Plain,
                        "Machines…",
                        Action::EngineOff(EngineOffTap::OpenMachines),
                    ),
                ],
                detail: None,
            }
            .build(cx),
            Some(shared::EngineKind::NoMachine) => shared::StatusScreen {
                id: "images-engine-off".into(),
                glyph: "server",
                warn: false,
                title: "No Colima machine yet".into(),
                message: "Docker runs inside a Colima machine. Create one to see your images."
                    .into(),
                buttons: vec![
                    btn(
                        "images-engine-create",
                        ButtonRole::Primary,
                        "Create Default Machine",
                        Action::EngineOff(EngineOffTap::OpenMachines),
                    ),
                    btn(
                        "images-engine-machines",
                        ButtonRole::Plain,
                        "Customize…",
                        Action::EngineOff(EngineOffTap::OpenMachines),
                    ),
                ],
                detail: None,
            }
            .build(cx),
            Some(shared::EngineKind::NoColima) => shared::StatusScreen {
                id: "images-engine-off".into(),
                glyph: "terminal",
                warn: true,
                title: "Colima is not installed".into(),
                message: desk_model::install_colima_words().into(),
                buttons: vec![btn(
                    "images-engine-check",
                    ButtonRole::Primary,
                    "Check Again",
                    Action::EngineOff(EngineOffTap::CheckAgain),
                )],
                detail: None,
            }
            .build(cx),
            None => shared::StatusScreen {
                id: "images-error".into(),
                glyph: "triangle-alert",
                warn: true,
                title: "Images are not available".into(),
                message: "Docker refused the list of images".into(),
                buttons: vec![
                    btn(
                        "images-retry",
                        ButtonRole::Primary,
                        "Try Again",
                        Action::RefreshTapped,
                    ),
                    btn(
                        "images-details",
                        ButtonRole::Secondary,
                        "Details",
                        Action::DialogDismissed,
                    ),
                ],
                detail: Some(error.message.clone()),
            }
            .build(cx),
        }
    }

    fn list_and_detail(
        &mut self,
        tabs: &[KitTab],
        me: &Entity<Self>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        let rows = self.state.rows();
        let (used, unused): (Vec<&ImageRow>, Vec<&ImageRow>) =
            rows.iter().partition(|r| r.image.containers > 0);
        let grouped = !unused.is_empty() && !self.state.is_filtering()
            || (!unused.is_empty() && !used.is_empty());
        let mut ordered: Vec<ImageRow> = used.iter().map(|r| (*r).clone()).collect();
        ordered.extend(unused.iter().map(|r| (*r).clone()));
        let table_rows: Rc<[TableRow]> = ordered
            .iter()
            .map(|r| {
                let row = TableRow::new(r.id());
                if grouped {
                    row.group(if r.image.containers > 0 {
                        "inuse"
                    } else {
                        "unused"
                    })
                } else {
                    row
                }
            })
            .collect::<Vec<_>>()
            .into();
        let by_key: Rc<HashMap<String, ImageRow>> =
            Rc::new(ordered.iter().map(|r| (r.id(), r.clone())).collect());
        let counts = (used.len(), unused.len());
        let native = self.state.native_arch.clone();
        let now = self.state.now.timestamp();
        // The table follows the state: the fold and the selection.
        let shown = self.state.inactive_shown();
        let selection = self.state.selection.clone();
        self.table.update(cx, |t, cx| {
            t.rows_changed(&table_rows, cx);
            if grouped && t.is_collapsed("unused") == shown {
                t.set_collapsed("unused", !shown, cx);
            }
            let current = t.selection().single().map(|k| k.to_string());
            if current != selection {
                match &selection {
                    Some(id) => t.select(&SharedString::from(id.clone()), cx),
                    None => t.clear_selection(cx),
                }
            }
        });
        let cell_rows = by_key.clone();
        let action_rows = by_key.clone();
        let mut table = Table::new("images", &self.table)
            .columns([
                castle_kit::table::Column::new("name", "Name")
                    .grow()
                    .min_width(90.0)
                    .sortable(false),
                castle_kit::table::Column::new("size", "Size")
                    .width(shared::SIZE_COLUMN)
                    .sortable(false),
            ])
            .rows(table_rows)
            .header(false)
            .row_height(48.0)
            .actions_always(true)
            .backdrop(color::PAGE)
            .cell(move |key, column, _, cx| {
                let Some(row) = cell_rows.get(key) else {
                    return div().into_any_element();
                };
                match column {
                    "name" => {
                        let created = fmt::created(row.image.created, now);
                        let badge = arch_badge(&row.image.architecture, &native);
                        shared::name_cell_with_badge(
                            "box",
                            &row.repository(),
                            &format!("{} · {created}", row.tag()),
                            badge.as_deref().map(|b| (b, Tone::Orange)),
                            cx,
                        )
                    }
                    _ => shared::figure_cell(&fmt::disk(row.image.size_bytes), cx),
                }
            })
            .row_actions(move |key, _| {
                // An image a container uses cannot be deleted: the button is grey (Swift `images.list-selected`).
                let in_use = action_rows.get(key).is_some_and(|r| r.image.containers > 0);
                vec![RowAction::new("delete", "trash", "Delete").enabled(!in_use)]
            })
            .context_menu(|_, _| vec![MenuRow::new("Run…"), MenuRow::new("Delete").danger(true)])
            .group_head(move |g, _, _, _| {
                let (n, title) = if g == "unused" {
                    (counts.1, "Unused")
                } else {
                    (counts.0, "In Use")
                };
                GroupHead::new(title).trailing(n.to_string())
            })
            .empty_state(
                EmptyState::new("images-no-match", "No images match")
                    .glyph("search")
                    .message(format!(
                        "Nothing has “{}” in its name, tag or id.",
                        self.state.search.trim()
                    ))
                    .action("Clear Search", {
                        let c = send(me, Action::ClearSearchTapped, d);
                        move |e, w, a| c(e, w, a)
                    }),
            );
        let _ = &mut table;
        let search = text_field(&self.search).icon("search").build(window, cx);
        let sort_title = self.state.sort.title();
        let open_sort: shared::Click = {
            let me = me.clone();
            Rc::new(move |_, _, app| {
                me.update(app, |v, cx| {
                    v.sort_menu = !v.sort_menu;
                    cx.notify()
                })
            })
        };
        let mut left = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .child(shared::search_bar(
                "images", search, sort_title, open_sort, &theme,
            ));
        if let Some(note) = &self.state.prune_note {
            let text = format!(
                "Freed {} · {} removed",
                fmt::disk(note.reclaimed_bytes),
                fmt::count(note.removed, "image")
            );
            left = left.child(shared::note_line(
                &text,
                "images-prune-note-dismiss",
                send(me, Action::DismissPruneNote, d),
                &theme,
            ));
        }
        left = left.child(div().flex_1().min_h_0().child(table));
        if self.sort_menu {
            let me2 = me.clone();
            left = left.child(shared::sort_menu(
                "images",
                &SortField::ALL.map(|f| (f.id(), f.title())),
                self.state.sort.title(),
                self.state.ascending,
                Rc::new(move |ix, _, app| {
                    me2.update(app, |v, cx| {
                        v.sort_menu = false;
                        v.dispatch(Action::SortTapped(SortField::ALL[ix]), cx)
                    })
                }),
                &theme,
            ));
        }
        let _ = direction(&self.state);
        let detail = self
            .state
            .selected_row()
            .map(|row| self.detail_pane(&row, me, cx));
        ListDetail::new("images", &self.ld)
            .list(left)
            .detail(detail)
            .tabs(tabs.iter().cloned())
            .tabs_in_pane(false)
            .into_any_element()
    }

    fn detail_pane(&self, row: &ImageRow, me: &Entity<Self>, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        match self.state.detail_tab {
            DetailTab::Info => {
                let image = &row.image;
                let used_by: Value = if image.containers == 0 {
                    Value::Text("Unused".into())
                } else if self.state.users.is_empty() {
                    Value::Text(fmt::in_use(image.containers))
                } else {
                    Value::Element(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .children(self.state.users.iter().map(|u| {
                                let click = send(me, Action::ShowUserTapped(u.id.clone()), d);
                                div()
                                    .id(SharedString::from(format!("images-user-{}", u.name)))
                                    .cursor_pointer()
                                    .on_click(move |e, w, a| click(e, w, a))
                                    .child(
                                        text_style(div(), TextStyle::Body)
                                            .text_color(theme.color(&color::LINK))
                                            .child(u.name.clone()),
                                    )
                                    .test_id(format!("images-user-{}", u.name))
                            }))
                            .into_any_element(),
                    )
                };
                let mut rows = vec![
                    Row::bold("Name", row.display_name()).id("images-detail-name"),
                    Row::text("Image ID", middle(&image.id)),
                    Row::text(
                        "Tags",
                        if image.tags.is_empty() {
                            "<none>".to_string()
                        } else {
                            image.tags.join(", ")
                        },
                    ),
                ];
                if !image.architecture.is_empty() {
                    rows.push(Row::text("Architecture", image.architecture.clone()));
                }
                rows.push(Row::text("Size", fmt::disk(image.size_bytes)));
                rows.push(Row::text("Created", fmt::date(image.created)));
                rows.push(Row {
                    label: "Used by".into(),
                    value: used_by,
                    id: Some("images-used-by".into()),
                });
                div()
                    .id("images-detail")
                    .size_full()
                    .overflow_y_scroll()
                    .p(px(24.0))
                    .child(shared::kv_grid(rows, cx))
                    .test_id("images-details")
                    .into_any_element()
            }
            DetailTab::Terminal => div()
                .id("images-terminal")
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                // KIT-SWAP: the terminal view (job u6-kit-logs) goes here: a shell in a temporary container of the image.
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT3))
                        .child(
                            "The terminal opens a shell in a temporary container of this image.",
                        ),
                )
                .test_id("images-terminal")
                .into_any_element(),
            DetailTab::Files => {
                let files = self.state.files.clone().unwrap_or_default();
                files_tab("images", &files, me, Action::Files, d, cx)
            }
        }
    }

    // ---- sheets -------------------------------------------------------------------------------------------------------------

    fn sheet(
        &self,
        kind: &SheetKind,
        me: &Entity<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        let click = |a: Action| {
            let c = send(me, a, d);
            move |e: &gpui::ClickEvent, w: &mut Window, app: &mut App| c(e, w, app)
        };
        match kind {
            SheetKind::Delete => {
                let Some(Dialog::Delete(row)) = &self.state.dialog else {
                    return div().into_any_element();
                };
                shared::confirm(
                    "images-delete-confirm",
                    &format!("Delete {}?", row.display_name()),
                    &format!(
                        "This frees {}. You can pull it again later.",
                        fmt::disk(row.image.size_bytes)
                    ),
                    vec![
                        SheetButton::new(
                            "Cancel",
                            SheetRole::Cancel,
                            click(Action::DialogDismissed),
                        )
                        .test_id("images-delete-confirm-cancel"),
                        SheetButton::new(
                            "Delete",
                            SheetRole::Danger,
                            click(Action::DeleteConfirmed),
                        )
                        .test_id("images-delete-confirm-confirm"),
                    ],
                    None,
                )
            }
            SheetKind::Blocked => {
                let Some(Dialog::Blocked(row)) = &self.state.dialog else {
                    return div().into_any_element();
                };
                shared::confirm(
                    "images-blocked",
                    &format!("{} is in use", row.display_name()),
                    &format!(
                        "{} use it. Remove them first.",
                        fmt::in_use(row.image.containers)
                    ),
                    vec![
                        SheetButton::new("OK", SheetRole::Cancel, click(Action::DialogDismissed))
                            .test_id("images-blocked-ok"),
                        SheetButton::new(
                            "Show containers",
                            SheetRole::Action,
                            click(Action::BlockedShowContainersTapped),
                        )
                        .default_button(true)
                        .test_id("images-blocked-show"),
                    ],
                    None,
                )
            }
            SheetKind::Prune => {
                let all = self.state.prune_also_tagged;
                let list = self.state.prunable(all);
                let bytes: i64 = list.iter().map(|i| i.size_bytes).sum();
                let theme = cx.theme();
                let toggle = {
                    let me = me.clone();
                    Rc::new(move |on: bool, _: &mut Window, app: &mut App| {
                        me.update(app, |v, cx| {
                            v.dispatch(Action::PruneAlsoTaggedChanged(on), cx)
                        })
                    })
                };
                let check = checkbox(
                    "images-prune-also-tagged",
                    "Also remove unused images that have a tag",
                    all,
                    CheckState::default(),
                    &theme,
                    window,
                    cx,
                    toggle,
                );
                shared::confirm(
                    "images-prune-confirm",
                    "Prune unused images?",
                    &if list.is_empty() {
                        "There are no images to remove.".to_string()
                    } else {
                        format!(
                            "This removes {} and frees {}.",
                            fmt::count(list.len(), "image"),
                            fmt::disk(bytes)
                        )
                    },
                    vec![
                        SheetButton::new(
                            "Cancel",
                            SheetRole::Cancel,
                            click(Action::DialogDismissed),
                        )
                        .test_id("images-prune-confirm-cancel"),
                        SheetButton::new("Prune", SheetRole::Danger, click(Action::PruneConfirmed))
                            .enabled(!list.is_empty())
                            .test_id("images-prune-confirm-confirm"),
                    ],
                    Some(check.into_any_element()),
                )
            }
            SheetKind::Pull => {
                let Some(pull) = self.state.pull.as_ref() else {
                    return div().into_any_element();
                };
                self.pull_sheet(pull, me, window, cx)
            }
            SheetKind::ImportPath => {
                let path = self.state.import_path.clone().unwrap_or_default();

                let can = !path.trim().is_empty();
                let choose = {
                    let me = me.clone();
                    let path = path.clone();
                    move |_: &gpui::ClickEvent, _: &mut Window, app: &mut App| {
                        let p = path.trim().to_string();
                        me.update(app, |v, cx| {
                            v.dispatch(Action::ImportFileChosen(Some(p.into())), cx)
                        })
                    }
                };
                Sheet::new("images-import-sheet", "Import Image", SheetWidth::Form)
                    .message("Load a docker save archive (.tar) into this machine.")
                    .buttons(vec![
                        SheetButton::new(
                            "Cancel",
                            SheetRole::Cancel,
                            click(Action::ImportCancelled),
                        )
                        .test_id("images-import-cancel"),
                        SheetButton::new("Import", SheetRole::Action, choose)
                            .default_button(true)
                            .enabled(can)
                            .test_id("images-import-start"),
                    ])
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(metrics::S4))
                            .child(
                                castle_kit::forms::LabelledField::new(
                                    "images-import-file",
                                    "Archive file",
                                    &self.import_path,
                                )
                                .mono(true)
                                .build(window, cx),
                            )
                            .into_any_element(),
                    )
                    .into_any_element()
            }
            SheetKind::Importing => {
                let Some(imp) = self.state.importing.as_ref() else {
                    return div().into_any_element();
                };
                let theme = cx.theme();
                let name = imp
                    .file
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let close = click(Action::Importing(PresentationAction::Presented(
                    ImportAction::CloseTapped,
                )));
                let (message, buttons, bar): (String, Vec<SheetButton>, Option<f64>) =
                    match &imp.phase {
                        ImportPhase::Choosing => (format!("Importing {name}…"), vec![], None),
                        ImportPhase::Sending { sent, total } => (
                            if *total > 0 {
                                format!(
                                    "Importing {name}… {} of {}",
                                    fmt::disk(*sent),
                                    fmt::disk(*total)
                                )
                            } else {
                                format!("Importing {name}…")
                            },
                            vec![SheetButton::new("Cancel", SheetRole::Cancel, close)
                                .test_id("images-import-cancel")],
                            (*total > 0).then(|| *sent as f64 / *total as f64),
                        ),
                        ImportPhase::Done(made) => (
                            if made.is_empty() {
                                "The image is loaded.".to_string()
                            } else {
                                format!("Loaded {}", made.join(", "))
                            },
                            vec![SheetButton::new("Done", SheetRole::Action, close)
                                .default_button(true)
                                .answers_escape(true)
                                .test_id("images-import-done")],
                            Some(1.0),
                        ),
                        ImportPhase::Failed(why) => (
                            why.clone(),
                            vec![
                                SheetButton::new("Close", SheetRole::Cancel, close)
                                    .test_id("images-import-close"),
                                SheetButton::new(
                                    "Choose Another File…",
                                    SheetRole::Action,
                                    click(Action::Importing(PresentationAction::Presented(
                                        ImportAction::ChooseAnotherTapped,
                                    ))),
                                )
                                .default_button(true)
                                .test_id("images-import-another"),
                            ],
                            None,
                        ),
                    };
                let mut sheet = Sheet::new("images-import-sheet", "Import Image", SheetWidth::Form)
                    .message(message)
                    .buttons(buttons);
                if let Some(f) = bar {
                    sheet = sheet.child(shared::bar(f, &theme).into_any_element());
                }
                sheet.into_any_element()
            }
        }
    }

    fn pull_sheet(
        &self,
        pull: &PullState,
        me: &Entity<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let theme = cx.theme();
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        let sheet_action = |a: PullAction| Action::Pull(PresentationAction::Presented(a));
        let click = |a: Action| {
            let c = send(me, a, d);
            move |e: &gpui::ClickEvent, w: &mut Window, app: &mut App| c(e, w, app)
        };
        let mut sheet = Sheet::new("images-pull-sheet", "Pull Image", SheetWidth::Read);
        match &pull.phase {
            PullPhase::Form => {
                let mut body = div().flex().flex_col().gap(px(metrics::S8)).child(
                    castle_kit::forms::LabelledField::new(
                        "images-pull-reference",
                        "Image",
                        &self.pull_ref,
                    )
                    .problem(match pull.check() {
                        RefCheck::Problem(why) => Some(why),
                        _ => None,
                    })
                    .build(window, cx),
                );
                if let Some(notice) = &pull.hub_notice {
                    body = body.child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::ORANGE_INK))
                            .child(notice.clone())
                            .test_id("images-pull-offline"),
                    );
                }
                if !pull.results.is_empty() {
                    let mut list = div()
                        .flex()
                        .flex_col()
                        .rounded(px(metrics::RADIUS_CARD))
                        .bg(theme.color(&color::CARD))
                        .border(px(0.5))
                        .border_color(theme.color(&color::SEP));
                    for (n, result) in pull.results.iter().enumerate() {
                        let c = send(
                            me,
                            sheet_action(PullAction::ResultTapped(result.clone())),
                            d,
                        );
                        list = list.child(
                            div()
                                .id(SharedString::from(format!("images-pull-result-{n}")))
                                .px(px(12.0))
                                .py(px(7.0))
                                .cursor_pointer()
                                .on_click(move |e, w, a| c(e, w, a))
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .gap(px(8.0))
                                        .child(
                                            text_style(div(), TextStyle::BodyMedium)
                                                .text_color(theme.color(&color::TEXT))
                                                .child(result.name.clone()),
                                        )
                                        .children(result.official.then(|| {
                                            castle_kit::text_badge(
                                                "Official",
                                                Tone::Accent,
                                                false,
                                                &theme,
                                            )
                                        })),
                                )
                                .child(
                                    text_style(div(), TextStyle::Caption)
                                        .text_color(theme.color(&color::TEXT2))
                                        .truncate()
                                        .child(result.description.clone()),
                                )
                                .test_id(format!("images-pull-result-{n}")),
                        );
                    }
                    body = body.child(list);
                } else if pull.is_searching {
                    body = body.child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT3))
                            .child("Searching Docker Hub…"),
                    );
                }
                if !pull.tags.is_empty() {
                    let chosen = pull.selected_tag();
                    body = body
                        .child(castle_kit::validation::field_label("Tag", &theme))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(6.0))
                                .children(pull.tags.iter().take(14).map(|t| {
                                    let c =
                                        send(me, sheet_action(PullAction::TagPicked(t.clone())), d);
                                    let on = chosen.as_deref() == Some(t.as_str());
                                    div()
                                        .id(SharedString::from(format!("images-pull-tag-{t}")))
                                        .px(px(10.0))
                                        .h(px(24.0))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .bg(theme.color(if on {
                                            &color::ACCENT_SOFT
                                        } else {
                                            &color::FILL
                                        }))
                                        .on_click(move |e, w, a| c(e, w, a))
                                        .child(
                                            text_style(div(), TextStyle::Caption)
                                                .text_color(theme.color(if on {
                                                    &color::LINK
                                                } else {
                                                    &color::TEXT
                                                }))
                                                .child(t.clone()),
                                        )
                                }))
                                .test_id("images-pull-tags"),
                        );
                }
                sheet = sheet.child(body.into_any_element()).buttons(vec![
                    SheetButton::new("Cancel", SheetRole::Cancel, click(sheet_action_close()))
                        .test_id("images-pull-cancel"),
                    SheetButton::new(
                        "Pull",
                        SheetRole::Action,
                        click(sheet_action(PullAction::PullTapped)),
                    )
                    .default_button(true)
                    .enabled(pull.can_pull())
                    .test_id("images-pull-start"),
                ]);
            }
            PullPhase::Pulling => {
                let reference = pull.reference.trim().to_string();
                let mut body = div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::S8))
                    .child(
                        text_style(div(), TextStyle::CalloutSemibold)
                            .text_color(theme.color(&color::TEXT))
                            .child(format!("Pulling {reference}")),
                    )
                    .child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT2))
                            .child(pull.overall.clone())
                            .test_id("images-pull-overall"),
                    )
                    .child(shared::bar(pull.overall_fraction().unwrap_or(0.0), &theme));
                if !pull.layers.is_empty() {
                    body = body.child(layers_card(&pull.layers, &theme));
                }
                sheet = sheet
                    .child(body.into_any_element())
                    .buttons(vec![SheetButton::new(
                        "Cancel",
                        SheetRole::Cancel,
                        click(sheet_action(PullAction::CancelTapped)),
                    )
                    .test_id("images-pull-cancel")]);
            }
            PullPhase::Done(tagged) => {
                sheet = sheet
                    .message(format!("Pulled {tagged}"))
                    .buttons(vec![SheetButton::new(
                        "Done",
                        SheetRole::Action,
                        click(sheet_action(PullAction::CloseTapped)),
                    )
                    .default_button(true)
                    .answers_escape(true)
                    .test_id("images-pull-close")]);
            }
            PullPhase::Failed(f) => {
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::S8))
                    .child(
                        text_style(div(), TextStyle::CalloutSemibold)
                            .text_color(theme.color(&color::TEXT))
                            .child(f.title.clone()),
                    )
                    .child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT2))
                            .child(f.hint.clone()),
                    )
                    .child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT3))
                            .child(format!("Details: {}", f.details)),
                    )
                    .test_id("images-pull-failed");
                sheet = sheet.child(body.into_any_element()).buttons(vec![
                    SheetButton::new(
                        "Cancel",
                        SheetRole::Cancel,
                        click(sheet_action(PullAction::CloseTapped)),
                    )
                    .test_id("images-pull-cancel"),
                    SheetButton::new(
                        "Try Again",
                        SheetRole::Action,
                        click(sheet_action(PullAction::RetryTapped)),
                    )
                    .default_button(true)
                    .test_id("images-pull-retry"),
                ]);
            }
        }
        sheet.into_any_element()
    }
}

fn sheet_action_close() -> Action {
    Action::Pull(PresentationAction::Presented(PullAction::CloseTapped))
}

fn layers_card(layers: &[Layer], theme: &castle_kit::Theme) -> gpui::Div {
    let mut card = div()
        .flex()
        .flex_col()
        .rounded(px(metrics::RADIUS_CARD))
        .bg(theme.color(&color::CARD))
        .border(px(0.5))
        .border_color(theme.color(&color::SEP));
    for (i, l) in layers.iter().enumerate() {
        let mut row = div()
            .h(px(30.0))
            .px(px(12.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .child(
                text_style(div(), TextStyle::Mono)
                    .text_color(theme.color(&color::TEXT2))
                    .w(px(110.0))
                    .child(l.id.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .child(shared::bar(l.fraction().unwrap_or(0.0), theme)),
            )
            .child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(if l.is_done() {
                        &color::GREEN_INK
                    } else {
                        &color::TEXT2
                    }))
                    .w(px(110.0))
                    .text_right()
                    .child(l.words()),
            );
        if i + 1 < layers.len() {
            row = row.border_b(px(0.5)).border_color(theme.color(&color::SEP));
        }
        card = card.child(row.test_id(format!("images-pull-layer-{}", l.id)));
    }
    card
}

/// The Files tab with its folders pressable: shared with Volumes.
pub fn files_tab<V: 'static, A: Clone + 'static>(
    id: &str,
    files: &desk_state::images::FilesState,
    me: &Entity<V>,
    wrap: fn(FilesAction) -> A,
    dispatch: fn(&mut V, A, &mut Context<V>),
    cx: &App,
) -> AnyElement {
    let me2 = me.clone();
    shared::files_pane(
        id,
        files,
        &move |path| send(&me2, wrap(FilesAction::OpenFolder(path)), dispatch),
        send(me, wrap(FilesAction::Up), dispatch),
        cx,
    )
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Named states (`--state`)
// ---------------------------------------------------------------------------------------------------------------------------------

fn pick(state: &ImagesState, name: &str) -> Option<String> {
    state
        .rows()
        .into_iter()
        .find(|r| r.display_name() == name)
        .map(|r| r.id())
}

fn first_unused(state: &ImagesState) -> Option<String> {
    state
        .rows()
        .into_iter()
        .find(|r| r.image.containers == 0)
        .map(|r| r.id())
}

fn first_used(state: &ImagesState) -> Option<String> {
    state
        .rows()
        .into_iter()
        .find(|r| r.image.containers > 0)
        .map(|r| r.id())
}

pub fn script_for(name: &str) -> Vec<Step> {
    let steps: Vec<Step> = match name {
        "list-selected" => vec![|s| s.selection = pick(s, "mysql:8.4").or_else(|| first_used(s))],
        "info-used-by" => vec![|s| {
            s.selection = pick(s, "nginx:1.27").or_else(|| first_used(s));
            s.users = vec![
                desk_state::images::User {
                    id: "a".into(),
                    name: "shop-web-1".into(),
                },
                desk_state::images::User {
                    id: "b".into(),
                    name: "docs".into(),
                },
            ];
        }],
        "list-search" => vec![|s| s.search = "post".into()],
        "search-no-match" => vec![|s| s.search = "zzz".into()],
        "list-sorted-size" => vec![|s| {
            s.sort = SortField::Size;
            s.ascending = false;
        }],
        "unused-open" => vec![|s| s.inactive_open = true],
        "files-tab" => vec![|s| {
            s.selection = first_unused(s).or_else(|| first_used(s));
            s.detail_tab = DetailTab::Files;
            s.files = Some(sample_files());
        }],
        "terminal-tab" => vec![|s| {
            s.selection = first_used(s);
            s.detail_tab = DetailTab::Terminal;
        }],
        "empty" => vec![|s| s.images.clear()],
        "delete-confirm" => vec![|s| {
            if let Some(id) = first_unused(s) {
                if let Some(row) = s.rows().into_iter().find(|r| r.id() == id) {
                    s.dialog = Some(Dialog::Delete(row));
                }
            }
        }],
        "delete-blocked" => vec![|s| {
            if let Some(id) = pick(s, "nginx:1.27").or_else(|| first_used(s)) {
                if let Some(row) = s.rows().into_iter().find(|r| r.id() == id) {
                    s.dialog = Some(Dialog::Blocked(row));
                }
            }
        }],
        "prune-confirm" => vec![|s| s.dialog = Some(Dialog::Prune)],
        "prune-result" => vec![|s| {
            s.prune_note = Some(desk_state::images::PruneNote {
                reclaimed_bytes: 88_000_000,
                removed: 1,
            })
        }],
        "toast" => vec![|s| s.toast = Some("Deleted redis:7".into())],
        "pull-form" => vec![|s| s.pull.present(PullState::new(target_of(s), ""))],
        "pull-invalid" => vec![|s| s.pull.present(PullState::new(target_of(s), "Bad Name"))],
        "pull-results" => vec![|s| {
            let mut p = PullState::new(target_of(s), "post");
            p.results = vec![
                hub(
                    "postgres",
                    "The PostgreSQL object-relational database system",
                    true,
                ),
                hub("postgis/postgis", "PostGIS extension for PostgreSQL", false),
                hub(
                    "bitnami/postgresql",
                    "Bitnami PostgreSQL container image",
                    false,
                ),
            ];
            s.pull.present(p);
        }],
        "pull-tags" => vec![|s| {
            let mut p = PullState::new(target_of(s), "postgres:16");
            p.tags = ["latest", "17", "16", "16-alpine", "15", "14"]
                .map(String::from)
                .to_vec();
            s.pull.present(p);
        }],
        "pull-offline" => vec![|s| {
            let mut p = PullState::new(target_of(s), "post");
            p.hub_notice = Some(
                "Offline: Docker Hub cannot be reached. Type a full image name to pull.".into(),
            );
            s.pull.present(p);
        }],
        "pull-progress" => vec![|s| {
            let mut p = PullState::new(target_of(s), "postgres:16");
            p.phase = PullPhase::Pulling;
            p.overall = "Pulling from postgres".into();
            let layer = |id: &str, status: &str, c: Option<i64>, t: Option<i64>| Layer {
                id: id.into(),
                status: status.into(),
                current: c,
                total: t,
            };
            p.layers = vec![
                layer("a3b1c9d2e4f5", "Pull complete", None, None),
                layer(
                    "b7c2d8e1f3a4",
                    "Downloading",
                    Some(5_000_000),
                    Some(8_000_000),
                ),
                layer(
                    "c9d3e5f7a1b2",
                    "Downloading",
                    Some(1_000_000),
                    Some(8_000_000),
                ),
                layer("d1e4f6a8b3c5", "Pulling fs layer", None, None),
            ];
            s.pull.present(p);
        }],
        "pull-done" => vec![|s| {
            let mut p = PullState::new(target_of(s), "postgres:16");
            p.phase = PullPhase::Done("postgres:16".into());
            s.pull.present(p);
        }],
        "pull-failed" => vec![|s| {
            let mut p = PullState::new(target_of(s), "acme/does-not-exist");
            p.phase = PullPhase::Failed(desk_state::images::PullFailure {
                title: "Can't find acme/does-not-exist".into(),
                hint: "Check the name, or sign in with docker login for a private image.".into(),
                details: "pull access denied for acme/does-not-exist, repository does not exist"
                    .into(),
            });
            s.pull.present(p);
        }],
        "import-path" => vec![|s| s.import_path = Some(String::new())],
        "import-sending" => vec![|s| {
            s.importing.present(import_state(
                s,
                ImportPhase::Sending {
                    sent: 2_100_000,
                    total: 4_000_000,
                },
            ))
        }],
        "import-done" => vec![|s| {
            s.importing
                .present(import_state(s, ImportPhase::Done(vec!["redis:8".into()])))
        }],
        "import-failed" => vec![|s| {
            s.importing.present(import_state(
                s,
                ImportPhase::Failed(
                    "Docker could not unpack this file: unexpected EOF. Choose a .tar archive."
                        .into(),
                ),
            ))
        }],
        "engine-off.stopped" | "engine-off.stopped-other" => {
            vec![|s| s.phase = Phase::Failed(desk_model::DeskError::machine_not_running("default"))]
        }
        "engine-off.none" => {
            vec![|s| s.phase = Phase::Failed(desk_model::DeskError::machine_not_found("default"))]
        }
        "engine-off.no-colima" => {
            vec![|s| s.phase = Phase::Failed(desk_model::DeskError::colima_not_installed())]
        }
        "engine-off.starting" | "waiting-docker" => vec![|s| {
            s.phase = Phase::Failed(desk_model::DeskError::machine_not_running("default"));
            s.engine_starting = true;
        }],
        "engine-off.failed" => vec![|s| {
            s.phase = Phase::Failed(desk_model::DeskError::new(
                desk_model::ErrorCode::CommandFailed,
                "colima start failed: exit status 1",
            ))
        }],
        "error" => vec![|s| {
            s.phase = Phase::Failed(desk_model::DeskError::new(
                desk_model::ErrorCode::CommandFailed,
                "Docker refused the list of images",
            ))
        }],
        "list-busy" => vec![],
        "list-long-names" => vec![|s| {
            for (n, i) in s.images.iter_mut().enumerate() {
                if let Some(t) = i.tags.first_mut() {
                    *t = format!("registry.example.com/platform-team/internal-services/{}:2026.12.{n}-rc1-build-4471", t.split(':').next().unwrap_or("app").replace('/', "-"));
                }
            }
        }],
        "list-many" => vec![|s| {
            let base = s.images.clone();
            for k in 1..5 {
                for i in &base {
                    let mut c = i.clone();
                    c.id = format!("{}{k}", c.id);
                    c.tags = c.tags.iter().map(|t| format!("{t}-{k}")).collect();
                    s.images.push(c);
                }
            }
        }],
        _ => vec![],
    };
    steps
}

fn target_of(s: &ImagesState) -> TargetId {
    s.target
        .get()
        .unwrap_or_else(|| TargetId::colima("default"))
}

fn hub(name: &str, description: &str, official: bool) -> desk_model::HubImage {
    desk_model::HubImage {
        name: name.into(),
        description: description.into(),
        stars: 100,
        official,
    }
}

fn import_state(s: &ImagesState, phase: ImportPhase) -> desk_state::images::ImportState {
    desk_state::images::ImportState {
        target: target_of(s),
        file: "/tmp/redis.tar".into(),
        phase,
    }
}

fn sample_files() -> desk_state::images::FilesState {
    use desk_model::{FileEntry, FileKind};
    let e = |name: &str, kind: FileKind, size: i64| FileEntry {
        path: format!("/{name}"),
        name: name.into(),
        kind,
        size,
        modified: None,
        mode: String::new(),
        link_target: None,
    };
    desk_state::images::FilesState {
        container: Some("scratch".into()),
        path: "/".into(),
        entries: vec![
            e("bin", FileKind::Directory, 0),
            e("etc", FileKind::Directory, 0),
            e("usr", FileKind::Directory, 0),
            e("var", FileKind::Directory, 0),
            e("entrypoint.sh", FileKind::File, 1_840),
        ],
        truncated: false,
        loading: false,
        error: None,
    }
}

pub const STATES: &[&str] = &[
    "loading",
    "empty",
    "error",
    "list-selected",
    "info-used-by",
    "list-search",
    "search-no-match",
    "list-sorted-size",
    "unused-open",
    "files-tab",
    "terminal-tab",
    "sort-menu",
    "delete-confirm",
    "delete-blocked",
    "prune-confirm",
    "prune-result",
    "toast",
    "pull-form",
    "pull-invalid",
    "pull-results",
    "pull-tags",
    "pull-offline",
    "pull-progress",
    "pull-done",
    "pull-failed",
    "import-path",
    "import-sending",
    "import-done",
    "import-failed",
    "engine-off.stopped",
    "engine-off.stopped-other",
    "engine-off.none",
    "engine-off.no-colima",
    "engine-off.starting",
    "engine-off.failed",
    "waiting-docker",
    "list-busy",
    "list-long-names",
    "list-many",
];

/// An id kept on one line: the start, an ellipsis and the end.
fn middle(id: &str) -> String {
    let chars: Vec<char> = id.chars().collect();
    if chars.len() <= 44 {
        return id.to_string();
    }
    format!(
        "{}…{}",
        chars[..22].iter().collect::<String>(),
        chars[chars.len() - 14..].iter().collect::<String>()
    )
}
