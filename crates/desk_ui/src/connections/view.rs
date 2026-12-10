// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Connections page: the list in sections on the left, the detail of the selected connection on the right.

use super::fleet::{self, FleetHost};
use super::seed;
use super::sheet;
use crate::runtime::EffectRunner;
use crate::PageEnv;
use castle_kit::gpui_base::input::InputEvent;
use castle_kit::list_detail::{ListDetail, ListDetailState};
use castle_kit::table::{Column, GroupHead, RowAction, Table, TableEvent, TableRow, TableState};
use castle_kit::toolbar::{ToolbarItem, ToolbarSpec};
use castle_kit::{
    badge::text_badge, icon, new_single_line, sentence_banner, status_dot, test_id::TestIdExt as _,
    text_field, text_style, Button, ButtonRole, ButtonSize, EmptyState, FieldEditor, MenuRow,
    SentenceTone, Sheet, SheetButton, SheetRole, SheetWidth, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{ConnectionStatus, DeskError, Reachability, TargetId, TargetKind};
use desk_state::compose::{ButtonRole as AlertRole, PresentationAction};
use desk_state::connections::{
    address_of, ago, kind_word, reducer, ConnectionsAction as A, ConnectionsState, EditAction,
    EditSheet, Load, SheetAction, TestState,
};
use desk_state::{binding, Reducer};
use gpui::{
    div, prelude::*, px, AnyElement, AnyView, App, ClickEvent, Context, Entity, FocusHandle,
    IntoElement, KeyDownEvent, Render, SharedString, Subscription, Window,
};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

pub const LIST_WIDTH: f32 = 360.0;

pub struct ConnectionsView {
    pub(super) state: ConnectionsState,
    runner: EffectRunner<A>,
    toolbar: crate::shell::ToolbarSlots,
    reducer: Arc<dyn Reducer<State = ConnectionsState, Action = A>>,
    pub(super) filter: FieldEditor,
    pub(super) typed: FieldEditor,
    pub(super) socket: FieldEditor,
    pub(super) kube_path: FieldEditor,
    pub(super) edit_name: FieldEditor,
    pub(super) edit_tags: FieldEditor,
    /// Selecting several connections, the Run sheet and the watch on favourites (`fleet/`).
    pub(super) fleet: FleetHost,
    focus: FocusHandle,
    pub(super) table: Entity<TableState>,
    layout: Entity<ListDetailState>,
    _subs: Vec<Subscription>,
}

pub fn build(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    let seeded = seed::state_for(env.state.as_deref(), &env.clients);
    let env = env.clone();
    cx.new(|cx| ConnectionsView::new(&env, seeded, window, cx))
        .into()
}

/// Sends `action` to the view from a handler that has only the app.
pub(super) fn sender(
    view: &gpui::Entity<ConnectionsView>,
    action: A,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let view = view.downgrade();
    move |_, _, cx| {
        let action = action.clone();
        view.update(cx, |this, cx| this.dispatch(action, cx)).ok();
    }
}

impl ConnectionsView {
    fn new(
        env: &PageEnv,
        seeded: Option<ConnectionsState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = new_single_line("Filter connections", window, cx);
        let typed = new_single_line("deploy@203.0.113.7:2222", window, cx);
        let socket = new_single_line("/var/run/docker.sock", window, cx);
        let kube_path = new_single_line("~/.kube/config", window, cx);
        let edit_name = new_single_line("Name", window, cx);
        let edit_tags = new_single_line("prod, ci", window, cx);
        let mut subs = Vec::new();
        let mut watch = |editor: &FieldEditor, make: fn(String) -> A, window: &mut Window| {
            let watched = editor.clone();
            if let Some(entity) = editor.single_state() {
                subs.push(cx.subscribe_in(
                    entity,
                    window,
                    move |this: &mut Self, _, event: &InputEvent, _, cx| {
                        if matches!(event, InputEvent::Change) {
                            let text = watched.value(cx);
                            this.dispatch(make(text), cx);
                        }
                    },
                ));
            }
        };
        watch(&filter, A::FilterChanged, window);
        watch(
            &typed,
            |t| A::sheet(SheetAction::SshTypedChanged(t)),
            window,
        );
        watch(
            &socket,
            |t| A::sheet(SheetAction::SshSocketChanged(t)),
            window,
        );
        watch(
            &kube_path,
            |t| A::sheet(SheetAction::KubePathChanged(t)),
            window,
        );
        watch(
            &edit_name,
            |t| A::edit(EditAction::Binding(binding!(EditSheet, name, t))),
            window,
        );
        watch(
            &edit_tags,
            |t| A::edit(EditAction::Binding(binding!(EditSheet, tags, t))),
            window,
        );
        let table = cx.new(TableState::new);
        let layout = cx.new(ListDetailState::new);
        subs.push(cx.subscribe_in(
            &table,
            window,
            |this: &mut Self, _, event: &TableEvent, window, cx| this.on_table(event, window, cx),
        ));
        let fleet_seed = fleet::state_for(env.state.as_deref(), &env.clients);
        let fleet = FleetHost::new(window, cx, &mut subs);
        let mut view = Self {
            state: ConnectionsState::default(),
            runner: EffectRunner::with_deps(fleet::deps_for(env)),
            toolbar: env.toolbar.clone(),
            reducer: Arc::new(reducer()),
            filter,
            typed,
            socket,
            kube_path,
            edit_name,
            edit_tags,
            fleet,
            focus: cx.focus_handle(),
            table,
            layout,
            _subs: subs,
        };
        match seeded {
            Some(state) => {
                view.state = state;
                if let Some(e) = view.state.edit.as_ref() {
                    let (name, tags) = (e.name.clone(), e.tags.clone());
                    view.edit_name.set_value(&name, window, cx);
                    view.edit_tags.set_value(&tags, window, cx);
                }
                if let Some(s) = view.state.sheet.as_ref() {
                    let (t, k, p) = (
                        s.ssh.typed.clone(),
                        s.ssh.socket.clone(),
                        s.kube.path.clone(),
                    );
                    view.typed.set_value(&t, window, cx);
                    view.socket.set_value(&k, window, cx);
                    view.kube_path.set_value(&p, window, cx);
                }
                view.sync_table(cx);
                let filter = view.state.filter.clone();
                view.filter.set_value(&filter, window, cx);
                view.fill_fleet_fields(window, cx);
            }
            None => {
                view.dispatch(A::OnAppear, cx);
                view.fleet_dispatch(desk_state::fleet::FleetAction::OnAppear, cx);
                // First run's "Add a Remote Host…" opens this page on its Add connection sheet (shell-S69).
                if env.toolbar.open_add_asked() {
                    view.open_add(window, cx);
                }
            }
        }
        // A picture of a fleet state (`--state fleet-...`) starts from the state its seed made.
        if let Some(seed) = fleet_seed {
            view.state.fleet = seed;
            view.fill_fleet_fields(window, cx);
        }
        view
    }

    pub(super) fn dispatch(&mut self, action: A, cx: &mut Context<Self>) {
        // The page tells the window that connections were added, removed or edited: the sidebar rows and the chip's menu read the
        // list again (shell-S70). The window is this page's parent; it hears through the navigator.
        if matches!(
            action,
            A::Delegate(desk_state::connections::Delegate::ConnectionsChanged)
        ) {
            self.toolbar
                .navigator()
                .open(desk_state::deps::NavigationRequest::refresh_targets());
        }
        let effect = self.reducer.reduce(&mut self.state, action);
        self.runner
            .run_effect(effect, cx, |this, action, cx| this.dispatch(action, cx));
        self.sync_selection_to_table(cx);
        self.sync_table(cx);
        cx.notify();
    }

    /// The name of the selected connection: the key of its table row.
    fn selected_name(&self) -> Option<String> {
        self.state.selected_row().map(|r| r.connection.name.clone())
    }

    /// Makes the table's selection the page's (the table keeps rows that left out of it).
    pub(super) fn sync_table(&mut self, cx: &mut Context<Self>) {
        // While rows are ticked the table holds several; the fleet keeps it in step with its ticks.
        if self.state.fleet.selecting {
            return;
        }
        let want = self.selected_name();
        let have = self
            .table
            .read(cx)
            .selection()
            .single()
            .map(|k| k.to_string());
        if want != have {
            match want {
                Some(name) => {
                    // The list line of the row: the rows and the group headers above it.
                    let mut line = 0;
                    'find: for (_, rows) in self.state.sections() {
                        line += 1;
                        for r in rows {
                            if r.connection.name == name {
                                break 'find;
                            }
                            line += 1;
                        }
                    }
                    self.table.update(cx, |t, cx| {
                        t.select(&SharedString::from(name), cx);
                        t.scroll_handle()
                            .scroll_to_item(line, gpui::ScrollStrategy::Nearest);
                    })
                }
                None => self.table.update(cx, |t, cx| t.clear_selection(cx)),
            }
        }
    }

    fn id_of(&self, name: &str) -> Option<TargetId> {
        self.state
            .rows
            .iter()
            .find(|r| r.connection.name == name)
            .map(|r| r.connection.id())
    }

    fn on_table(&mut self, event: &TableEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            TableEvent::SelectionChanged => {
                if self.fleet_takes_table_selection(cx) {
                    return;
                }
                let picked = self
                    .table
                    .read(cx)
                    .selection()
                    .single()
                    .map(|k| k.to_string());
                if let Some(id) = picked.and_then(|n| self.id_of(&n)) {
                    if self.state.selected.as_ref() != Some(&id) {
                        self.dispatch(A::Select(id), cx);
                    }
                }
            }
            TableEvent::RowAction { key, action } if action.as_ref() == "star" => {
                if let Some(id) = self.id_of(key) {
                    self.dispatch(A::ToggleFavourite(id), cx);
                }
            }
            TableEvent::MenuPick { keys, index } => {
                let Some(id) = keys.first().and_then(|k| self.id_of(k)) else {
                    return;
                };
                self.dispatch(A::Select(id.clone()), cx);
                match index {
                    0 => self.open_edit(id, window, cx),
                    1 => self.dispatch(A::RetestPressed(id), cx),
                    _ => self.dispatch(A::RemovePressed(id), cx),
                }
            }
            _ => {}
        }
    }

    fn open_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dispatch(A::AddPressed, cx);
        self.typed.set_value("", window, cx);
        self.socket.set_value("", window, cx);
        self.kube_path.set_value("~/.kube/config", window, cx);
    }

    fn open_edit(&mut self, id: TargetId, window: &mut Window, cx: &mut Context<Self>) {
        self.dispatch(A::EditPressed(id), cx);
        if let Some(e) = self.state.edit.as_ref() {
            let (name, tags) = (e.name.clone(), e.tags.clone());
            self.edit_name.set_value(&name, window, cx);
            self.edit_tags.set_value(&tags, window, cx);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
            "n" if m.platform || m.control => self.open_add(window, cx),
            _ => {}
        }
    }
}

fn status_of(row: &ConnectionStatus) -> (Tone, &'static str) {
    match row.reachability {
        Reachability::Reachable { .. } => (Tone::Green, "Reachable"),
        Reachability::Connecting => (Tone::Orange, "Connecting"),
        Reachability::Unreachable { .. } => (Tone::Red, "Unreachable"),
    }
}

fn kind_icon(row: &ConnectionStatus) -> &'static str {
    match row.connection.kind {
        TargetKind::Kube { .. } => "package",
        TargetKind::Docker {
            endpoint: desk_model::DockerEndpoint::Tcp { .. },
        } => "lock",
        _ => "server",
    }
}

/// "38 ms · Docker 29.1.0 · 14 containers" for a reachable row; the facts that are known.
fn facts_line(row: &ConnectionStatus) -> String {
    let mut parts: Vec<String> = vec![];
    if let Reachability::Reachable { latency_ms } = row.reachability {
        parts.push(format!("{latency_ms} ms"));
    }
    if let Some(v) = &row.engine_version {
        parts.push(format!("Docker {v}"));
    }
    if let Some(v) = &row.kube_version {
        parts.push(format!("Kubernetes {v}"));
    }
    if let Some(n) = row.containers {
        parts.push(format!("{n} container{}", if n == 1 { "" } else { "s" }));
    }
    if let Some(n) = row.pods {
        parts.push(format!("{n} pod{}", if n == 1 { "" } else { "s" }));
    }
    parts.join(" · ")
}

fn error_of(row: &ConnectionStatus) -> Option<&DeskError> {
    match &row.reachability {
        Reachability::Unreachable { error, .. } => Some(error),
        _ => None,
    }
}

impl Render for ConnectionsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let me = cx.entity();
        let body: AnyElement = match &self.state.load {
            Load::Loading => centred(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT2))
                    .child("Loading connections")
                    .test_id("connections.loading")
                    .text("Loading connections"),
            ),
            Load::Failed(e) => centred(
                EmptyState::new("connections-error", "Connections could not be read")
                    .message(e.plain_text())
                    .glyph("triangle-alert")
                    .action("Try Again", sender(&me, A::Load)),
            ),
            Load::Loaded if self.state.rows.is_empty() => centred(
                EmptyState::new("connections-empty", "No connections yet")
                    .message("A connection is another machine Colima Desk can manage: a Docker host you reach over SSH or TLS, or a Kubernetes cluster from your kubeconfig.")
                    .glyph("plug")
                    .action("Add Connection", {
                        let me = me.downgrade();
                        move |_, window, cx| {
                            me.update(cx, |this, cx| this.open_add(window, cx)).ok();
                        }
                    }),
            ),
            Load::Loaded => self.loaded_page(window, cx),
        };
        let mut root = div()
            .id("connections-page")
            .relative()
            .size_full()
            .bg(theme.color(&color::PAGE))
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|this, ev: &KeyDownEvent, window, cx| this.on_key(ev, window, cx)),
            )
            .child(body);
        if let Some(overlay) = self.sheets(window, cx) {
            root = root.child(overlay);
        }
        root.test_id("page.connections").text("Connections")
    }
}

fn centred(el: impl IntoElement) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(el)
        .into_any_element()
}

impl ConnectionsView {
    /// The page with rows: the toolbar over the list and detail layout of the kit.
    fn loaded_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let me = cx.entity();
        let filter = self.filter.clone();
        let selecting = self.state.fleet.selecting;
        let mut toolbar = ToolbarSpec::new()
            .list_item(ToolbarItem::icon(
                "refresh",
                "rotate-cw",
                "Refresh",
                sender(&me, A::Load),
            ))
            .list_item(
                ToolbarItem::icon("select", "list-checks", "Select", {
                    let me = me.downgrade();
                    move |_, _, cx| {
                        me.update(cx, |this, cx| {
                            let action = if this.state.fleet.selecting {
                                desk_state::fleet::FleetAction::SelectDonePressed
                            } else {
                                desk_state::fleet::FleetAction::SelectPressed
                            };
                            this.fleet_dispatch(action, cx)
                        })
                        .ok();
                    }
                })
                .on(selecting),
            );
        if let Some(label) = self.state.fleet.run_button() {
            toolbar = toolbar.lead_item(ToolbarItem::label("run", "play", label, {
                let me = me.downgrade();
                move |_, window, cx| {
                    me.update(cx, |this, cx| this.open_run(window, cx)).ok();
                }
            }));
        }
        let toolbar = toolbar
            .lead_item(ToolbarItem::label("add", "plus", "Add Connection", {
                let me = me.downgrade();
                move |_, window, cx| {
                    me.update(cx, |this, cx| this.open_add(window, cx)).ok();
                }
            }))
            .search(move |window, cx| text_field(&filter).icon("search").build(window, cx));
        self.toolbar.set_toolbar("connections", toolbar, cx);
        self.toolbar.set_subtitle(Some(self.state.subtitle()), cx);
        let list = self.list_column(window, cx);
        let detail = if self.state.fleet.selecting {
            Some(fleet::selection_detail(self, window, cx))
        } else {
            self.state
                .selected_row()
                .is_some()
                .then(|| self.detail_pane(window, cx))
        };
        let watch_banners = fleet::banners(self, window, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(watch_banners)
            .child(
                div().flex_1().min_h_0().child(
                    ListDetail::new("connections", &self.layout)
                        .list(list)
                        .detail(detail)
                        .empty_text("Select a connection")
                        .list_width(LIST_WIDTH),
                ),
            )
            .into_any_element()
    }

    fn list_column(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let me = cx.entity();
        // Tag chips: All, then each tag.
        let mut chips = div()
            .px(px(metrics::S16))
            .py(px(metrics::S8))
            .flex()
            .flex_wrap()
            .gap(px(metrics::S4));
        let mut tags = vec![None];
        tags.extend(self.state.tags().into_iter().map(Some));
        for tag in tags {
            let on = self.state.tag == tag;
            let label = tag.clone().unwrap_or_else(|| "All".to_string());
            let id = format!(
                "connections.tag.{}",
                tag.clone().unwrap_or_else(|| "all".into())
            );
            chips = chips.child(
                Button::new(SharedString::from(id.clone()), ButtonRole::Secondary)
                    .size(ButtonSize::Small)
                    .label(label.clone())
                    .on(on)
                    .on_click(sender(&me, A::TagChosen(tag)))
                    .build(window, cx)
                    .test_id(id)
                    .text(label),
            );
        }
        let sections: Vec<(String, Vec<ConnectionStatus>)> = self
            .state
            .sections()
            .into_iter()
            .map(|(t, r)| (t, r.into_iter().cloned().collect()))
            .collect();
        let body: AnyElement = if sections.is_empty() {
            div()
                .p(px(metrics::S24))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(metrics::S8))
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT2))
                        .child("No connection matches")
                        .test_id("connections.no-match")
                        .text("No connection matches"),
                )
                .child(
                    Button::new("connections-clear", ButtonRole::Secondary)
                        .label("Clear Filter")
                        .on_click(sender(&me, A::ClearFilter))
                        .build(window, cx)
                        .test_id("connections.clear-filter"),
                )
                .into_any_element()
        } else {
            let mut keys: Vec<TableRow> = Vec::new();
            let mut by_name: HashMap<String, ConnectionStatus> = HashMap::new();
            for (title, rows) in &sections {
                for r in rows {
                    keys.push(TableRow::new(r.connection.name.clone()).group(title.clone()));
                    by_name.insert(r.connection.name.clone(), r.clone());
                }
            }
            let now = self.state.reference_time();
            let by_name = Rc::new(by_name);
            let for_actions = by_name.clone();
            Table::new("connections", &self.table)
                .columns([Column::new("name", "Name").grow().sortable(false)])
                .rows(keys)
                .header(false)
                .row_height(64.0)
                .actions_always(true)
                .backdrop(color::PAGE)
                .cell({
                    let me = me.clone();
                    let selecting = self.state.fleet.selecting;
                    let ticked = self.state.fleet.selected.clone();
                    move |key, _, window, cx| {
                        let row = &by_name[key];
                        let content = Self::cell(row, now, cx);
                        if selecting {
                            let id = row.connection.id();
                            let on = ticked.contains(&id);
                            fleet::with_check(&me, id, key, on, content, window, cx)
                        } else {
                            content
                        }
                    }
                })
                .row_actions(move |key, _| {
                    let fav = for_actions.get(key).is_some_and(|r| r.connection.favourite);
                    vec![RowAction::new(
                        "star",
                        if fav { "star-fill" } else { "star" },
                        if fav { "Remove Favourite" } else { "Favourite" },
                    )]
                })
                .context_menu(|_, _| {
                    vec![
                        MenuRow::new("Edit…").icon("pencil"),
                        MenuRow::new("Test Connection").icon("rotate-cw"),
                        MenuRow::new("Remove…")
                            .icon("trash")
                            .danger(true)
                            .group(None),
                    ]
                })
                .group_head(|title, count, _, _| {
                    GroupHead::new(title.to_string()).trailing(count.to_string())
                })
                .into_any_element()
        };
        let visible: Vec<TargetId> = self
            .state
            .visible()
            .iter()
            .map(|r| r.connection.id())
            .collect();
        let bar = fleet::selection_bar(self, visible, window, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(bar)
            .child(chips)
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }

    /// The content of one row: kind icon, name with the prod badge, the facts and the last line, and the status.
    fn cell(
        row: &ConnectionStatus,
        now: Option<desk_model::Timestamp>,
        cx: &mut App,
    ) -> AnyElement {
        let theme = cx.theme();
        let (tone, word) = status_of(row);
        let second = if error_of(row).is_some() {
            address_of(&row.connection)
        } else {
            let f = facts_line(row);
            if f.is_empty() {
                address_of(&row.connection)
            } else {
                f
            }
        };
        let third = error_of(row).map(|e| e.message.clone()).or_else(|| {
            let (n, t) = (now?, row.last_seen?);
            Some(format!("Last seen {}", ago(n, t)))
        });
        let third_is_error = error_of(row).is_some();
        div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(metrics::S12))
            .min_w_0()
            .overflow_hidden()
            .child(
                div()
                    .size(px(32.0))
                    .flex_none()
                    .rounded(px(metrics::RADIUS_CONTROL))
                    .bg(theme.color(&color::FILL))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(kind_icon(row), 16.0, theme.color(&color::TEXT2))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(metrics::S8))
                            .child(
                                text_style(div(), TextStyle::BodyMedium)
                                    .text_color(theme.color(&color::TEXT))
                                    .truncate()
                                    .child(row.connection.name.clone()),
                            )
                            .when(row.connection.is_prod(), |d| {
                                d.child(text_badge("prod", Tone::Red, false, &theme))
                            })
                            .child(status_dot(tone, metrics::size::DOT, &theme))
                            .child(
                                text_style(div(), TextStyle::Caption)
                                    .text_color(theme.color(&color::TEXT2))
                                    .child(word),
                            ),
                    )
                    .child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT2))
                            .truncate()
                            .child(second),
                    )
                    .when_some(third, |d, t| {
                        d.child(
                            text_style(div(), TextStyle::Caption)
                                .text_color(theme.color(if third_is_error {
                                    &color::RED_INK
                                } else {
                                    &color::TEXT3
                                }))
                                .truncate()
                                .child(t),
                        )
                    }),
            )
            .into_any_element()
    }

    fn detail_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let me = cx.entity();
        let Some(row) = self.state.selected_row().cloned() else {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT3))
                        .child("Select a connection"),
                )
                .into_any_element();
        };
        let id = row.connection.id();
        let (tone, word) = status_of(&row);
        let testing = self.state.testing.as_ref() == Some(&id);
        let last = self
            .state
            .last_test
            .clone()
            .filter(|(t, _)| *t == id)
            .map(|(_, s)| s);
        let now = self.state.reference_time();
        let mut facts: Vec<(&str, String)> = vec![
            ("Address", address_of(&row.connection)),
            ("Kind", kind_word(&row.connection).to_string()),
        ];
        if let Some(v) = &row.engine_version {
            facts.push(("Docker engine", v.clone()));
        }
        if let Some(v) = &row.kube_version {
            facts.push(("Kubernetes", v.clone()));
        }
        if let Reachability::Reachable { latency_ms } = row.reachability {
            facts.push(("Latency", format!("{latency_ms} ms")));
        }
        if let Some(n) = row.containers {
            facts.push(("Containers", n.to_string()));
        }
        if let Some(n) = row.pods {
            facts.push(("Pods", n.to_string()));
        }
        if let (Some(n), Some(t)) = (now, row.last_seen) {
            facts.push(("Last seen", ago(n, t)));
        }
        facts.push((
            "Tags",
            if row.connection.tags.is_empty() {
                "None".to_string()
            } else {
                row.connection.tags.join(", ")
            },
        ));
        let mut card = div()
            .rounded(px(metrics::RADIUS_CARD))
            .bg(theme.color(&color::CARD))
            .flex()
            .flex_col();
        let n = facts.len();
        for (i, (label, value)) in facts.into_iter().enumerate() {
            card = card.child(
                div()
                    .h(px(40.0))
                    .px(px(metrics::S16))
                    .flex()
                    .items_center()
                    .justify_between()
                    .when(i + 1 < n, |d| {
                        d.border_b(px(metrics::size::HAIRLINE))
                            .border_color(theme.color(&color::SEP))
                    })
                    .child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT))
                            .child(label),
                    )
                    .child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT2))
                            .child(value.clone()),
                    )
                    .test_id(format!("connections.fact.{label}"))
                    .text(value),
            );
        }
        let mut pane = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(metrics::S12))
            .p(px(metrics::size::PAGE_MARGIN))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        text_style(div(), TextStyle::CalloutSemibold)
                            .text_color(theme.color(&color::TEXT))
                            .child(row.connection.name.clone())
                            .test_id("connections.detail.name")
                            .text(row.connection.name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(metrics::S8))
                            .child(status_dot(tone, metrics::size::DOT, &theme))
                            .child(
                                text_style(div(), TextStyle::BodyMedium)
                                    .text_color(theme.color(&color::TEXT))
                                    .child(word)
                                    .test_id("connections.detail.status")
                                    .text(word),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(metrics::S8))
                    .child(
                        Button::new("connections-use", ButtonRole::Primary)
                            .glyph("check")
                            .label("Use")
                            .on_click(sender(&me, A::UsePressed(id.clone())))
                            .build(window, cx)
                            .test_id("connections.detail.use"),
                    )
                    .child(
                        Button::new("connections-edit", ButtonRole::Secondary)
                            .glyph("pencil")
                            .label("Edit")
                            .on_click({
                                let me = me.downgrade();
                                let id = id.clone();
                                move |_, window, cx| {
                                    let id = id.clone();
                                    me.update(cx, |this, cx| this.open_edit(id, window, cx))
                                        .ok();
                                }
                            })
                            .build(window, cx)
                            .test_id("connections.detail.edit")
                            .focus_of("connections-edit"),
                    )
                    .child(
                        Button::new("connections-retest", ButtonRole::Secondary)
                            .glyph("rotate-cw")
                            .label(if testing { "Testing…" } else { "Test" })
                            .disabled(testing)
                            .on_click(sender(&me, A::RetestPressed(id.clone())))
                            .build(window, cx)
                            .test_id("connections.detail.test")
                            .focus_of("connections-retest")
                            .enabled(!testing),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("connections-remove", ButtonRole::Destructive)
                            .glyph("trash")
                            .label("Remove")
                            .on_click(sender(&me, A::RemovePressed(id.clone())))
                            .build(window, cx)
                            .test_id("connections.detail.remove")
                            .focus_of("connections-remove"),
                    ),
            );
        if let Some(b) = &self.state.banner {
            let text = b.plain_text();
            pane = pane.child(
                sentence_banner(
                    "connections-banner",
                    SentenceTone::Error,
                    text.clone(),
                    Some((
                        "Dismiss".into(),
                        Box::new({
                            let me = me.downgrade();
                            move |_, _, cx| {
                                me.update(cx, |this, cx| this.dispatch(A::DismissBanner, cx))
                                    .ok();
                            }
                        }),
                    )),
                    &theme,
                    window,
                    cx,
                )
                .test_id("connections.banner")
                .text(text),
            );
        }
        if let Some(e) = error_of(&row) {
            let text = e.plain_text();
            pane = pane.child(
                sentence_banner(
                    "connections-error-banner",
                    SentenceTone::Error,
                    text.clone(),
                    None,
                    &theme,
                    window,
                    cx,
                )
                .test_id("connections.detail.error")
                .text(text),
            );
        }
        match last {
            Some(TestState::Done(r)) => {
                let text = sheet::report_line(&r);
                pane = pane.child(
                    sentence_banner(
                        "connections-test-ok",
                        SentenceTone::Info,
                        text.clone(),
                        None,
                        &theme,
                        window,
                        cx,
                    )
                    .test_id("connections.detail.test-result")
                    .text(text),
                );
            }
            Some(TestState::Failed(e)) if error_of(&row).is_none() => {
                pane = pane.child(sentence_banner(
                    "connections-test-bad",
                    SentenceTone::Error,
                    e.plain_text(),
                    None,
                    &theme,
                    window,
                    cx,
                ));
            }
            _ => {}
        }
        pane.child(card)
            .test_id("connections.detail")
            .into_any_element()
    }

    /// The overlay of the open sheet (Add, Edit) or alert (Remove), if any.
    fn sheets(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme();
        let me = cx.entity();
        let (kind, content): (u8, Option<AnyElement>) = if self.state.sheet.is_presented() {
            (1, Some(sheet::add_sheet(self, window, cx)))
        } else if let Some(alert) = self.state.remove.as_ref().cloned() {
            let buttons = alert
                .buttons
                .iter()
                .map(|b| {
                    let (role, id) = match b.role {
                        AlertRole::Destructive => (SheetRole::Danger, "connections.alert.remove"),
                        AlertRole::Cancel => (SheetRole::Cancel, "connections.alert.cancel"),
                        AlertRole::Default => (SheetRole::Action, "connections.alert.default"),
                    };
                    let action = match &b.action {
                        Some(a) => A::Remove(PresentationAction::Presented(a.clone())),
                        None => A::dismiss_remove(),
                    };
                    SheetButton::new(b.label.clone(), role, sender(&me, action)).test_id(id)
                })
                .collect::<Vec<_>>();
            let mut sheet = Sheet::new(
                "connections-remove-alert",
                alert.title.clone(),
                SheetWidth::Alert,
            );
            if let Some(m) = alert.message.clone() {
                sheet = sheet.message(m);
            }
            (2, Some(sheet.buttons(buttons).into_any_element()))
        } else if self.state.edit.is_presented() {
            (3, Some(sheet::edit_sheet(self, window, cx)))
        } else if let Some((kind, overlay)) = fleet::overlay(self, window, cx) {
            (kind, Some(overlay))
        } else {
            (0, None)
        };
        let cell = std::cell::RefCell::new(content);
        castle_kit::sheet_host::sheet_host(
            "connections-sheet-host",
            (kind != 0).then_some(kind),
            &theme,
            window,
            cx,
            move |_, _, _| {
                cell.borrow_mut()
                    .take()
                    .unwrap_or_else(|| div().into_any_element())
            },
        )
    }
}
