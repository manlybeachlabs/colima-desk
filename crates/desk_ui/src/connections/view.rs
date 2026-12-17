// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Connections page: the list in sections on the left, the detail of the selected connection on the right.

use super::fleet::{self, FleetHost};
use super::menus;
use super::seed;
use super::sheet;
use crate::runtime::EffectRunner;
use crate::PageEnv;
use castle_kit::gpui_base::input::InputEvent;
use castle_kit::symbols::Weight;
use castle_kit::table::{
    Column, GroupHead, Sort, SortDir, Table, TableEvent, TableRow, TableState,
};
use castle_kit::toolbar::{ToolbarItem, ToolbarSpec};
use castle_kit::{
    badge::text_badge, icon, new_single_line, sentence_banner, status_dot, test_id::TestIdExt as _,
    text_field, text_style, Button, ButtonRole, ButtonSize, CompactItem, EmptyState, FieldEditor,
    MenuRow, SentenceTone, Sheet, SheetButton, SheetRole, SheetWidth, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{ConnectionStatus, DeskError, Reachability, TargetId, TargetKind};
use desk_state::compose::{ButtonRole as AlertRole, PresentationAction};
use desk_state::connections::{
    address_of, ago, engine_label, kind_word, reducer, used_label, ConnectionsAction as A,
    ConnectionsState, EditAction, EditSheet, GroupBy, Load, SheetAction, SortKey, TestState,
};
use desk_state::{binding, Reducer};
use gpui::{
    div, prelude::*, px, AnyElement, AnyView, App, ClickEvent, Context, Entity, FocusHandle,
    IntoElement, KeyDownEvent, Render, SharedString, Subscription, Window,
};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// The width of the detail card.
pub const DETAIL_WIDTH: f32 = 300.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Menu {
    Group,
    Sort,
    More,
}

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
    pub(super) edit_address: FieldEditor,
    pub(super) edit_identity: FieldEditor,
    pub(super) edit_socket: FieldEditor,
    /// The filter over the hosts of `~/.ssh/config` and the tag the new hosts get (the Add sheet's SSH tab).
    pub(super) host_filter: FieldEditor,
    pub(super) ssh_tag: FieldEditor,
    /// Which menu is open: Group, Sort, the detail's ⋯.
    pub(super) menu: Option<Menu>,
    /// The letters typed on the table, to select by name; forgotten after a second.
    type_ahead: (String, Option<std::time::Instant>),
    /// Selecting several connections, the Run sheet and the watch on favourites (`fleet/`).
    pub(super) fleet: FleetHost,
    focus: FocusHandle,
    pub(super) table: Entity<TableState>,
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
        let filter = new_single_line("Search name, address or tag", window, cx);
        let typed = new_single_line("deploy@203.0.113.7:2222", window, cx);
        let socket = new_single_line("/var/run/docker.sock", window, cx);
        let kube_path = new_single_line("~/.kube/config", window, cx);
        let edit_name = new_single_line("Name", window, cx);
        let edit_tags = new_single_line("prod, ci", window, cx);
        let edit_address = new_single_line("deploy@203.0.113.7:2222", window, cx);
        let edit_identity = new_single_line("~/.ssh/id_ed25519", window, cx);
        let edit_socket = new_single_line("/var/run/docker.sock", window, cx);
        let host_filter = new_single_line("Filter ~/.ssh/config", window, cx);
        let ssh_tag = new_single_line("lab", window, cx);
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
        watch(
            &edit_address,
            |t| A::edit(EditAction::Binding(binding!(EditSheet, address, t))),
            window,
        );
        watch(
            &edit_identity,
            |t| A::edit(EditAction::Binding(binding!(EditSheet, identity, t))),
            window,
        );
        watch(
            &edit_socket,
            |t| A::edit(EditAction::Binding(binding!(EditSheet, socket, t))),
            window,
        );
        watch(
            &host_filter,
            |t| A::sheet(SheetAction::SshHostFilterChanged(t)),
            window,
        );
        watch(
            &ssh_tag,
            |t| A::sheet(SheetAction::SshTagChanged(t)),
            window,
        );
        let table = cx.new(TableState::new);
        subs.push(cx.subscribe_in(
            &table,
            window,
            |this: &mut Self, _, event: &TableEvent, window, cx| this.on_table(event, window, cx),
        ));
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
            edit_address,
            edit_identity,
            edit_socket,
            host_filter,
            ssh_tag,
            // The pictures of the menus: the state names the menu that is open.
            menu: match env.state.as_deref() {
                Some("menu-more") => Some(Menu::More),
                Some("menu-group") => Some(Menu::Group),
                Some("menu-sort") => Some(Menu::Sort),
                _ => None,
            },
            type_ahead: (String::new(), None),
            fleet,
            focus: cx.focus_handle(),
            table,
            _subs: subs,
        };
        // The window's jobs: a run started here goes on when the person opens another page, and its row is here when they come back.
        view.state.fleet.jobs = env.jobs.clone();
        match seeded {
            Some(state) => {
                view.state = state;
                view.state.fleet.jobs = env.jobs.clone();
                view.fill_edit_fields(window, cx);
                if let Some(s) = view.state.sheet.as_ref() {
                    let (t, k, p, f, g) = (
                        s.ssh.typed.clone(),
                        s.ssh.socket.clone(),
                        s.kube.path.clone(),
                        s.ssh.host_filter.clone(),
                        s.ssh.tag.clone(),
                    );
                    view.typed.set_value(&t, window, cx);
                    view.socket.set_value(&k, window, cx);
                    view.kube_path.set_value(&p, window, cx);
                    view.host_filter.set_value(&f, window, cx);
                    view.ssh_tag.set_value(&g, window, cx);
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
                    // An address typed in the manager's search starts the SSH tab (ia-S31).
                    if let Some(address) = env.toolbar.add_address() {
                        view.typed.set_value(&address, window, cx);
                    }
                }
            }
        }
        // A picture of a fleet state (`--state fleet-...`) starts from the state its seed made.
        if let Some(seed) = fleet::state_for(env.state.as_deref(), view.state.rows.clone()) {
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
            TableEvent::SortChanged(sort) => {
                if let Some(key) = SortKey::from_id(&sort.column) {
                    // The table turned its own arrow; the page's state decides the order (a new column starts ascending).
                    self.dispatch(A::SortPressed(key), cx);
                }
            }
            TableEvent::MenuPick { keys, index } => {
                let Some(id) = keys.first().and_then(|k| self.id_of(k)) else {
                    return;
                };
                self.dispatch(A::Select(id.clone()), cx);
                match index {
                    0 => self.dispatch(A::UsePressed(id), cx),
                    1 => self.open_edit(id, window, cx),
                    2 => self.dispatch(A::RetestPressed(id), cx),
                    3 => self.open_duplicate(id, window, cx),
                    4 => self.dispatch(A::CopySshCommandPressed(id), cx),
                    5 => self.dispatch(A::OpenInTerminalPressed(id), cx),
                    _ => self.dispatch(A::RemovePressed(id), cx),
                }
            }
            _ => {}
        }
    }

    pub(super) fn open_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dispatch(A::AddPressed, cx);
        self.typed.set_value("", window, cx);
        self.socket.set_value("", window, cx);
        self.host_filter.set_value("", window, cx);
        self.ssh_tag.set_value("", window, cx);
        self.kube_path.set_value("~/.kube/config", window, cx);
    }

    fn open_edit(&mut self, id: TargetId, window: &mut Window, cx: &mut Context<Self>) {
        self.dispatch(A::EditPressed(id), cx);
        self.fill_edit_fields(window, cx);
    }

    fn open_duplicate(&mut self, id: TargetId, window: &mut Window, cx: &mut Context<Self>) {
        self.dispatch(A::DuplicatePressed(id), cx);
        self.fill_edit_fields(window, cx);
    }

    /// The Edit sheet's text fields start with what the sheet's state says.
    pub(super) fn fill_edit_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(e) = self.state.edit.as_ref() {
            let (name, tags, address, identity, socket) = (
                e.name.clone(),
                e.tags.clone(),
                e.address.clone(),
                e.identity.clone(),
                e.socket.clone(),
            );
            self.edit_name.set_value(&name, window, cx);
            self.edit_tags.set_value(&tags, window, cx);
            self.edit_address.set_value(&address, window, cx);
            self.edit_identity.set_value(&identity, window, cx);
            self.edit_socket.set_value(&socket, window, cx);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        match key {
            "n" if m.platform || m.control => self.open_add(window, cx),
            // Ctrl+F (⌘F) puts the keyboard in the search field.
            "f" if m.platform || m.control => {
                let filter = self.filter.clone();
                filter.focus(window, cx);
                cx.stop_propagation();
            }
            // Escape in the search field clears it.
            "escape" if self.filter.is_focused(window, cx) && !self.state.filter.is_empty() => {
                self.filter.set_value("", window, cx);
                self.dispatch(A::FilterChanged(String::new()), cx);
                cx.stop_propagation();
            }
            // Letters typed on the table select the first connection whose name starts with them.
            k if k.chars().count() == 1
                && !m.control
                && !m.platform
                && !m.alt
                && self.table.read(cx).focus_handle().is_focused(window)
                && !self.state.sheet.is_presented() =>
            {
                let now = std::time::Instant::now();
                let fresh = self
                    .type_ahead
                    .1
                    .is_some_and(|t| now.duration_since(t).as_millis() < 1000);
                if !fresh {
                    self.type_ahead.0.clear();
                }
                self.type_ahead.0.push_str(k);
                self.type_ahead.1 = Some(now);
                let typed = self.type_ahead.0.clone();
                self.dispatch(A::TypeAhead(typed), cx);
            }
            _ => {}
        }
    }
}

/// The tone and the word of a row's status ("Reachable", "Connecting", "Unreachable").
fn status_of(row: &ConnectionStatus) -> (Tone, &'static str) {
    match row.reachability {
        Reachability::Reachable { .. } => (Tone::Green, "Reachable"),
        Reachability::Connecting => (Tone::Orange, "Connecting"),
        Reachability::Unreachable { .. } => (Tone::Orange, "Unreachable"),
    }
}

/// "Reachable · 38 ms", "Connecting…" or "Unreachable": the Status column.
fn status_text(row: &ConnectionStatus) -> String {
    match row.reachability {
        Reachability::Reachable { latency_ms } => format!("Reachable · {latency_ms} ms"),
        Reachability::Connecting => "Connecting…".to_string(),
        Reachability::Unreachable { .. } => "Unreachable".to_string(),
    }
}

fn kind_icon(row: &ConnectionStatus) -> &'static str {
    match row.connection.kind {
        // Kubernetes is `circle.hexagongrid` in the Swift sidebar (Pods); a Docker host is `server.rack` (Machines).
        TargetKind::Kube { .. } => "package:circle.hexagongrid",
        TargetKind::Docker {
            endpoint: desk_model::DockerEndpoint::Tcp { .. },
        } => "lock",
        _ => "server",
    }
}

fn error_of(row: &ConnectionStatus) -> Option<&DeskError> {
    match &row.reachability {
        Reachability::Unreachable { error, .. } => Some(error),
        _ => None,
    }
}

fn is_ssh(row: &ConnectionStatus) -> bool {
    desk_state::connections::ssh_command(&row.connection).is_some()
}

impl Render for ConnectionsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // In the Connection Manager only the Add connection sheet is drawn, over the manager (ia-S35); it tells the manager when it goes.
        if self.toolbar.sheet_only() {
            if !self.state.sheet.is_presented() {
                self.toolbar.close_sheet(cx);
            }
            return div()
                .size_full()
                .children(self.sheets(window, cx))
                .into_any_element();
        }
        self.render_page(window, cx).into_any_element()
    }
}

impl ConnectionsView {
    fn render_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            Load::Loaded if self.state.rows.is_empty() => {
                let config = self.state.config_has_hosts;
                let empty = EmptyState::new("connections-empty", "No connections yet")
                    .message("A connection is another machine Colima Desk can manage: a Docker host you reach over SSH or TLS, or a Kubernetes cluster from your kubeconfig.")
                    .glyph("plug:server.rack")
                    .action("Add Connection", {
                        let me = me.downgrade();
                        move |_, window, cx| {
                            me.update(cx, |this, cx| this.open_add(window, cx)).ok();
                        }
                    });
                let second = config.then(|| {
                    Button::new("connections-empty-config", ButtonRole::Secondary)
                        .glyph("file-text")
                        .label("Add from ~/.ssh/config")
                        .on_click({
                            let me = me.downgrade();
                            move |_, window, cx| {
                                me.update(cx, |this, cx| this.open_add(window, cx)).ok();
                            }
                        })
                        .build(window, cx)
                        .test_id("connections.empty.add-from-config")
                });
                centred(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(metrics::S12))
                        .child(empty)
                        .children(second),
                )
            }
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
    fn set_menu(&mut self, menu: Option<Menu>, cx: &mut Context<Self>) {
        self.menu = menu;
        cx.notify();
    }

    /// The page with rows: the toolbar over the list header, the table and the detail card.
    fn loaded_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let me = cx.entity();
        let selecting = self.state.fleet.selecting;
        let mut toolbar = ToolbarSpec::new()
            .list_item(ToolbarItem::icon(
                "refresh",
                "rotate-cw",
                "Refresh",
                sender(&me, A::Load),
            ))
            .list_item(
                ToolbarItem::icon("select", "list-checks:checklist", "Select", {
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
        let toolbar = toolbar.lead_item(ToolbarItem::label("add", "plus", "Add Connection", {
            let me = me.downgrade();
            move |_, window, cx| {
                me.update(cx, |this, cx| this.open_add(window, cx)).ok();
            }
        }));
        self.toolbar.set_toolbar("connections", toolbar, cx);
        self.toolbar.set_subtitle(Some(self.state.subtitle()), cx);
        let header = self.list_header(window, cx);
        let list = self.list_card(window, cx);
        let detail = if self.state.fleet.selecting {
            Some(fleet::selection_detail(self, window, cx))
        } else {
            self.state
                .selected_row()
                .is_some()
                .then(|| self.detail_pane(window, cx))
        };
        let watch_banners = fleet::banners(self, window, cx);
        // "Run on N connections" runs as a row above the table, so the page stays usable while it goes.
        let runs = fleet::job_rows(self, window, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(watch_banners)
            .child(header)
            .children(runs)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .gap(px(metrics::S12))
                    .px(px(metrics::size::PAGE_MARGIN))
                    .pb(px(metrics::size::PAGE_MARGIN))
                    .child(div().flex_1().min_w_0().h_full().child(list))
                    .child(
                        div()
                            .flex_none()
                            .w(px(DETAIL_WIDTH))
                            .h_full()
                            .child(detail.unwrap_or_else(|| self.no_detail(cx))),
                    ),
            )
            .into_any_element()
    }

    fn no_detail(&self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        div()
            .size_full()
            .rounded(px(metrics::RADIUS_CARD))
            .bg(theme.color(&color::CARD))
            .flex()
            .items_center()
            .justify_center()
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT3))
                    .child("Select a connection"),
            )
            .into_any_element()
    }

    /// The header of the list: the search field, the chips (All, one per tag, Unreachable) and the Group and Sort menus.
    fn list_header(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let me = cx.entity();
        let filter = self.filter.clone();
        let search = div().w(px(250.0)).flex_none().child(
            text_field(&filter)
                .icon("search")
                .test_id("connections.search")
                .build(window, cx),
        );
        let narrowed_by_chip = self.state.tag.is_some() || self.state.only_unreachable;
        let mut chips = div().flex().flex_wrap().items_center().gap(px(metrics::S4));
        let all = format!("All {}", self.state.rows.len());
        chips = chips.child(
            Button::new("connections.tag.all", ButtonRole::Secondary)
                .size(ButtonSize::Small)
                .label(all.clone())
                .on(!narrowed_by_chip)
                .on_click(sender(&me, A::TagChosen(None)))
                .build(window, cx)
                .test_id("connections.tag.all")
                .text(all),
        );
        for (tag, count) in self.state.tag_counts() {
            let on =
                self.state.tag.as_deref() == Some(tag.as_str()) && !self.state.only_unreachable;
            let id = format!("connections.tag.{tag}");
            let label = format!("{tag} {count}");
            chips = chips.child(
                Button::new(SharedString::from(id.clone()), ButtonRole::Secondary)
                    .size(ButtonSize::Small)
                    .label(label.clone())
                    .on(on)
                    .on_click(sender(&me, A::TagChosen(Some(tag))))
                    .build(window, cx)
                    .test_id(id)
                    .text(label),
            );
        }
        let bad = self.state.unreachable_count();
        if bad > 0 {
            let press: menus::Press = {
                let me = me.downgrade();
                Rc::new(move |_, cx| {
                    me.update(cx, |this, cx| this.dispatch(A::StatusChipPressed, cx))
                        .ok();
                })
            };
            chips = chips.child(menus::dot_chip(
                "connections.chip.unreachable",
                format!("Unreachable {bad}"),
                Tone::Orange,
                self.state.only_unreachable,
                press,
                window,
                cx,
            ));
        }
        let group_items: Vec<CompactItem> = GroupBy::ALL
            .iter()
            .map(|g| {
                let mut i = CompactItem::new(g.title());
                i.checked = *g == self.state.group;
                i
            })
            .collect();
        let sort_items: Vec<CompactItem> = SortKey::MENU
            .iter()
            .map(|k| {
                let mut i = CompactItem::new(k.menu_title());
                i.checked = *k == self.state.sort;
                i
            })
            .collect();
        let group = menus::menu_button(
            menus::MenuButton {
                id: "connections.group",
                label: format!("Group: {}", self.state.group.title()),
                glyph: None,
                items: group_items,
                open: self.menu == Some(Menu::Group),
                on_toggle: self.menu_toggle(&me, Menu::Group),
                on_pick: {
                    let me = me.downgrade();
                    Rc::new(move |i, _, cx| {
                        me.update(cx, |this, cx| {
                            this.menu = None;
                            this.dispatch(A::GroupChosen(GroupBy::ALL[i]), cx)
                        })
                        .ok();
                    })
                },
                on_close: self.menu_close(&me),
                align_end: true,
                menu_width: 150.0,
            },
            window,
            cx,
        );
        let sort_label = self.state.sort.menu_title();
        let sort = menus::menu_button(
            menus::MenuButton {
                id: "connections.sort",
                label: format!("Sort: {sort_label}"),
                glyph: None,
                items: sort_items,
                open: self.menu == Some(Menu::Sort),
                on_toggle: self.menu_toggle(&me, Menu::Sort),
                on_pick: {
                    let me = me.downgrade();
                    Rc::new(move |i, _, cx| {
                        me.update(cx, |this, cx| {
                            this.menu = None;
                            this.dispatch(A::SortChosen(SortKey::MENU[i]), cx)
                        })
                        .ok();
                    })
                },
                on_close: self.menu_close(&me),
                align_end: true,
                menu_width: 170.0,
            },
            window,
            cx,
        );
        div()
            .px(px(metrics::size::PAGE_MARGIN))
            .py(px(metrics::S8))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(metrics::S12))
            .child(search)
            .child(div().flex_1().min_w_0().child(chips))
            .child(group)
            .child(sort)
            .into_any_element()
    }

    fn menu_toggle(&self, me: &Entity<Self>, menu: Menu) -> menus::Press {
        let me = me.downgrade();
        Rc::new(move |_, cx| {
            me.update(cx, |this, cx| {
                let open = if this.menu == Some(menu) {
                    None
                } else {
                    Some(menu)
                };
                this.set_menu(open, cx)
            })
            .ok();
        })
    }

    fn menu_close(&self, me: &Entity<Self>) -> menus::Press {
        let me = me.downgrade();
        Rc::new(move |_, cx| {
            me.update(cx, |this, cx| this.set_menu(None, cx)).ok();
        })
    }

    /// The card with the selection bar and the table: a header of columns, one line per connection, sections that fold.
    fn list_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let me = cx.entity();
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
                    let row = TableRow::new(r.connection.name.clone());
                    keys.push(if title.is_empty() {
                        row
                    } else {
                        row.group(title.clone())
                    });
                    by_name.insert(r.connection.name.clone(), r.clone());
                }
            }
            let now = self.state.reference_time();
            let by_name = Rc::new(by_name);
            let for_menu = by_name.clone();
            let direction = if self.state.descending {
                SortDir::Descending
            } else {
                SortDir::Ascending
            };
            let want = Sort {
                column: SharedString::from(self.state.sort.id()),
                dir: direction,
            };
            self.table.update(cx, |t, cx| {
                if t.sort() != Some(&want) {
                    t.set_sort(Some(want), cx);
                }
            });
            let sortable =
                |id: &'static str, title: &'static str| Column::new(id, title).sortable(true);
            Table::new("connections", &self.table)
                .columns([
                    Column::new("star", "").width(34.0).sortable(false),
                    sortable("name", "Name")
                        .width(140.0)
                        .min_width(110.0)
                        .grow(),
                    sortable("address", "Address").width(140.0),
                    sortable("status", "Status").width(140.0),
                    sortable("engine", "Engine").width(120.0),
                    Column::new("tags", "Tags").width(90.0).sortable(false),
                    sortable("used", "Used").width(58.0),
                ])
                .rows(keys)
                .row_height(34.0)
                .backdrop(color::CARD)
                .cell({
                    let me = me.clone();
                    let selecting = self.state.fleet.selecting;
                    let ticked = self.state.fleet.selected.clone();
                    move |key, column, window, cx| {
                        let row = &by_name[key];
                        let content = Self::cell(&me, row, column, now, window, cx);
                        if selecting && column == "name" {
                            let id = row.connection.id();
                            let on = ticked.contains(&id);
                            fleet::with_check(&me, id, key, on, content, window, cx)
                        } else {
                            content
                        }
                    }
                })
                .context_menu(move |keys, _| {
                    let ssh = keys
                        .first()
                        .and_then(|k| for_menu.get(k.as_ref()))
                        .is_some_and(is_ssh);
                    vec![
                        MenuRow::new("Use").icon("check"),
                        MenuRow::new("Edit…").icon("pencil"),
                        MenuRow::new("Test Connection").icon("rotate-cw"),
                        MenuRow::new("Duplicate").icon("copy"),
                        MenuRow::new("Copy SSH Command")
                            .icon("terminal")
                            .disabled(!ssh),
                        MenuRow::new("Open in Terminal")
                            .icon("terminal")
                            .disabled(!ssh),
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
            .rounded(px(metrics::RADIUS_CARD))
            .bg(theme.color(&color::CARD))
            .overflow_hidden()
            .flex()
            .flex_col()
            .children(bar)
            .child(div().flex_1().min_h_0().child(body))
            .test_id("connections-list")
            .into_any_element()
    }

    /// One cell of a row, by the column's id.
    fn cell(
        me: &Entity<Self>,
        row: &ConnectionStatus,
        column: &str,
        now: Option<desk_model::Timestamp>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let theme = cx.theme();
        let name = row.connection.name.clone();
        match column {
            "star" => {
                let fav = row.connection.favourite;
                let id = format!("connections-row-{name}-star");
                let id_of = row.connection.id();
                let button = castle_kit::icon_button(
                    SharedString::from(id.clone()),
                    if fav { "star-fill" } else { "star" },
                    if fav {
                        "Remove from favourites"
                    } else {
                        "Add to favourites"
                    },
                    true,
                    false,
                    1.0,
                    &theme,
                    window,
                    cx,
                )
                .on_click({
                    let me = me.downgrade();
                    move |_, _, cx| {
                        cx.stop_propagation();
                        let id = id_of.clone();
                        me.update(cx, |this, cx| this.dispatch(A::ToggleFavourite(id), cx))
                            .ok();
                    }
                })
                .test_id(id)
                .text(if fav { "Remove Favourite" } else { "Favourite" });
                div().child(button).into_any_element()
            }
            "name" => text_style(div(), TextStyle::BodyMedium)
                .text_color(theme.color(&color::TEXT))
                .truncate()
                .child(name)
                .into_any_element(),
            "address" => text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .truncate()
                .child(address_of(&row.connection))
                .into_any_element(),
            "status" => {
                let (tone, _) = status_of(row);
                let unreachable = error_of(row).is_some();
                let dot = if matches!(row.reachability, Reachability::Connecting) {
                    Tone::Gray
                } else {
                    tone
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .min_w_0()
                    .child(status_dot(dot, metrics::size::DOT, &theme))
                    .child(
                        text_style(div(), TextStyle::Body)
                            .truncate()
                            .text_color(theme.color(if unreachable {
                                &color::ORANGE_INK
                            } else {
                                &color::TEXT
                            }))
                            .child(status_text(row)),
                    )
                    .into_any_element()
            }
            "engine" => text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT))
                .truncate()
                .child(engine_label(row))
                .into_any_element(),
            "tags" => {
                let mut d = div().flex().items_center().gap(px(metrics::S4)).min_w_0();
                for t in row.connection.tags.iter().take(2) {
                    d = d.child(text_badge(
                        t,
                        if t == "prod" { Tone::Red } else { Tone::Gray },
                        false,
                        &theme,
                    ));
                }
                d.into_any_element()
            }
            _ => text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .child(used_label(now, row))
                .into_any_element(),
        }
    }

    /// The detail card: the name and status, the actions, the facts.
    fn detail_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let me = cx.entity();
        let Some(row) = self.state.selected_row().cloned() else {
            return self.no_detail(cx);
        };
        let id = row.connection.id();
        let (tone, _) = status_of(&row);
        let testing = self.state.testing.as_ref() == Some(&id);
        let last = self
            .state
            .last_test
            .clone()
            .filter(|(t, _)| *t == id)
            .map(|(_, s)| s);
        let now = self.state.reference_time();
        let c = &row.connection;
        let mut facts: Vec<(&'static str, String, Option<AnyElement>)> = vec![];
        facts.push(("Address", address_of(c), None));
        if is_ssh(&row) {
            facts.push((
                "From",
                match &c.ssh_alias {
                    Some(a) => format!("~/.ssh/config (Host {a})"),
                    None => "Added by hand".to_string(),
                },
                None,
            ));
            facts.push((
                "Key",
                match (&c.identity_file, &c.ssh_alias) {
                    (Some(k), _) => k.clone(),
                    (None, Some(_)) => "As ~/.ssh/config says".to_string(),
                    (None, None) => "Default".to_string(),
                },
                None,
            ));
            let socket = match &c.kind {
                TargetKind::Docker {
                    endpoint: desk_model::DockerEndpoint::Ssh { socket, .. },
                } => socket.clone(),
                _ => None,
            };
            facts.push((
                "Docker socket",
                socket.unwrap_or_else(|| "Default".into()),
                None,
            ));
        } else {
            facts.push(("Kind", kind_word(c).to_string(), None));
        }
        if let Some(v) = &row.engine_version {
            let os = c
                .facts
                .os
                .as_deref()
                .map(|o| format!(" on {o}"))
                .unwrap_or_default();
            facts.push(("Engine", format!("Docker {v}{os}"), None));
        }
        if let Some(v) = &row.kube_version {
            facts.push(("Kubernetes", v.clone(), None));
        }
        match &c.facts.colima {
            Some(desk_model::ColimaOnHost::NotInstalled) => {
                let id = id.clone();
                let link = Button::new("connections-install-colima", ButtonRole::Plain)
                    .size(ButtonSize::Small)
                    .label("Install…")
                    .on_click({
                        let me = me.downgrade();
                        move |_, _, cx| {
                            let id = id.clone();
                            me.update(cx, |this, cx| {
                                this.dispatch(A::InstallColimaPressed(id), cx)
                            })
                            .ok();
                        }
                    })
                    .build(window, cx)
                    .test_id("connections.detail.install-colima")
                    .into_any_element();
                facts.push(("Colima", "Not installed".to_string(), Some(link)));
            }
            Some(desk_model::ColimaOnHost::Installed { version }) => {
                facts.push(("Colima", version.clone(), None))
            }
            None => {}
        }
        if let Some(n) = row.containers {
            facts.push(("Containers", n.to_string(), None));
        }
        if let Some(n) = row.pods {
            facts.push(("Pods", n.to_string(), None));
        }
        facts.push((
            "Tags",
            if c.tags.is_empty() {
                "None".to_string()
            } else {
                c.tags.join(", ")
            },
            None,
        ));
        facts.push((
            "Last used",
            match (now, c.last_used) {
                (Some(n), Some(t)) => ago(n, t),
                _ => "Never".to_string(),
            },
            None,
        ));
        if let (Some(n), Some(t)) = (now, row.last_seen) {
            facts.push(("Last seen", ago(n, t), None));
        }
        let mut list = div().flex().flex_col();
        for (label, value, extra) in facts {
            list = list.child(
                div()
                    .min_h(px(28.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(metrics::S8))
                    .child(
                        text_style(div(), TextStyle::Body)
                            .flex_none()
                            .text_color(theme.color(&color::TEXT2))
                            .child(label),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(metrics::S4))
                            .min_w_0()
                            .child(
                                text_style(div(), TextStyle::Body)
                                    .min_w_0()
                                    .truncate()
                                    .text_color(theme.color(&color::TEXT))
                                    .child(value.clone()),
                            )
                            .children(extra),
                    )
                    .test_id(format!("connections.fact.{label}"))
                    .text(value),
            );
        }
        let status_line = match row.reachability {
            Reachability::Reachable { latency_ms } => format!("Reachable · {latency_ms} ms"),
            Reachability::Connecting => "Connecting…".to_string(),
            Reachability::Unreachable { .. } => "Unreachable".to_string(),
        };
        let status_ink = match tone {
            Tone::Green => &color::GREEN_INK,
            _ => &color::ORANGE_INK,
        };
        let more_items = {
            let ssh = is_ssh(&row);
            let mut copy = CompactItem::new("Copy SSH Command");
            copy.disabled = !ssh;
            let mut term = CompactItem::new("Open in Terminal");
            term.disabled = !ssh;
            let mut remove = CompactItem::new("Remove…");
            remove.destructive = true;
            remove.separator_before = true;
            vec![CompactItem::new("Duplicate"), copy, term, remove]
        };
        let more = menus::menu_button(
            menus::MenuButton {
                id: "connections.detail.more",
                label: "More".to_string(),
                glyph: Some("ellipsis"),
                items: more_items,
                open: self.menu == Some(Menu::More),
                on_toggle: self.menu_toggle(&me, Menu::More),
                on_pick: {
                    let me = me.downgrade();
                    let id = id.clone();
                    Rc::new(move |i, window, cx| {
                        let id = id.clone();
                        me.update(cx, |this, cx| {
                            this.menu = None;
                            match i {
                                0 => this.open_duplicate(id, window, cx),
                                1 => this.dispatch(A::CopySshCommandPressed(id), cx),
                                2 => this.dispatch(A::OpenInTerminalPressed(id), cx),
                                _ => this.dispatch(A::RemovePressed(id), cx),
                            }
                        })
                        .ok();
                    })
                },
                on_close: self.menu_close(&me),
                align_end: true,
                menu_width: 200.0,
            },
            window,
            cx,
        );
        let mut pane = div()
            .size_full()
            .rounded(px(metrics::RADIUS_CARD))
            .bg(theme.color(&color::CARD))
            .id("connections-detail-scroll")
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(metrics::S12))
            .p(px(metrics::S16))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S12))
                    .child(
                        div()
                            .relative()
                            .size(px(36.0))
                            .flex_none()
                            .rounded(px(metrics::RADIUS_CONTROL))
                            .bg(theme.color(&color::ACCENT_SOFT))
                            .flex()
                            .items_center()
                            .justify_center()
                            // Swift `ListRow`'s symbol: callout (15) regular.
                            .child(
                                icon(kind_icon(&row), 18.0, theme.color(&color::ACCENT))
                                    .point(15.0)
                                    .weight(Weight::Regular),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .right(px(-2.0))
                                    .bottom(px(-2.0))
                                    .child(status_dot(tone, metrics::size::DOT, &theme)),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                text_style(div(), TextStyle::CalloutSemibold)
                                    .text_color(theme.color(&color::TEXT))
                                    .truncate()
                                    .child(c.name.clone())
                                    .test_id("connections.detail.name")
                                    .text(c.name.clone()),
                            )
                            .child(
                                text_style(div(), TextStyle::Caption)
                                    .text_color(theme.color(status_ink))
                                    .child(status_line.clone())
                                    .test_id("connections.detail.status")
                                    .text(match row.reachability {
                                        Reachability::Reachable { .. } => "Reachable",
                                        Reachability::Connecting => "Connecting",
                                        Reachability::Unreachable { .. } => "Unreachable",
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .child(
                        Button::new("connections-use", ButtonRole::Primary)
                            .size(ButtonSize::Small)
                            .label("Use")
                            .on_click(sender(&me, A::UsePressed(id.clone())))
                            .build(window, cx)
                            .test_id("connections.detail.use"),
                    )
                    .child(
                        Button::new("connections-retest", ButtonRole::Secondary)
                            .size(ButtonSize::Small)
                            .label(if testing { "Testing…" } else { "Test" })
                            .disabled(testing)
                            .on_click(sender(&me, A::RetestPressed(id.clone())))
                            .build(window, cx)
                            .test_id("connections.detail.test")
                            .focus_of("connections-retest")
                            .enabled(!testing),
                    )
                    .child(
                        Button::new("connections-edit", ButtonRole::Secondary)
                            .size(ButtonSize::Small)
                            .label("Edit…")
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
                    .child(more),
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
        if let Some(info) = &self.state.info {
            pane = pane.child(
                sentence_banner(
                    "connections-info",
                    SentenceTone::Info,
                    info.clone(),
                    None,
                    &theme,
                    window,
                    cx,
                )
                .test_id("connections.detail.info")
                .text(info.clone()),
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
        pane.child(list)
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
