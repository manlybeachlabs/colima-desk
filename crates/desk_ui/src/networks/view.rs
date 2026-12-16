// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Networks page: list (built-in and yours), detail with the Details and Containers cards, the New Network sheet (name,
//! driver, subnet), the delete, blocked and prune dialogs. The Rust twin of `Sources/FeatureNetworks/NetworksView.swift`.

use crate::images::shared;
use crate::{runtime::EffectRunner, PageEnv};
use castle_kit::{
    forms::{FormCard, Picker, SheetRow, ToggleRow},
    list_detail::{ListDetail, ListDetailState},
    new_single_line,
    pill::Tone,
    sheet::{Sheet, SheetButton, SheetRole, SheetWidth},
    sheet_host::sheet_host,
    table::{Column, GroupHead, RowAction, Table, TableEvent, TableRow, TableState},
    test_id::TestIdExt as _,
    text_field,
    toolbar::{ToolbarItem, ToolbarSpec},
    validation, Button, ButtonRole, EmptyState, FieldEditor, MenuRow, ThemeExt as _,
};
use castle_tokens::{color, metrics};
use desk_model::Network;
use desk_state::images::{fmt, is_engine_off};
use desk_state::networks::{
    is_unused, Action, CreateAction, CreateNetworkState, NetworkSort, NetworksState, Phase, DRIVERS,
};
use desk_state::{PresentationAction, Reducer};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Entity, FocusHandle, KeyDownEvent, Render,
    SharedString, Window,
};
use std::rc::Rc;

#[derive(Clone, PartialEq, Debug)]
enum SheetKind {
    Delete,
    Blocked,
    Prune,
    New,
}

type Step = fn(&mut NetworksState);
type Click = shared::Click;

pub struct NetworksView {
    state: NetworksState,
    runner: EffectRunner<Action>,
    table: Entity<TableState>,
    ld: Entity<ListDetailState>,
    search: FieldEditor,
    name: FieldEditor,
    subnet: FieldEditor,
    sort_menu: bool,
    script: Vec<Step>,
    scripted: bool,
    focus: FocusHandle,
    toolbar: crate::shell::ToolbarSlots,
}

impl NetworksView {
    pub fn new(env: &PageEnv, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let table = cx.new(TableState::new);
        cx.observe(&table, |_, _, cx| cx.notify()).detach();
        let ld = cx.new(ListDetailState::new);
        cx.observe(&ld, |_, _, cx| cx.notify()).detach();
        let focus_table = table.read(cx).focus_handle().clone();
        ld.update(cx, |s, _| s.set_list_focus(focus_table));
        let search = new_single_line("Search", window, cx);
        let name = new_single_line("my-network", window, cx);
        let subnet = new_single_line("172.30.30.0/24", window, cx);
        for editor in [&search, &name, &subnet] {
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
        let state_name = env.state.clone().unwrap_or_default();
        let mut me = Self {
            state: NetworksState::new(env.target_handle.clone()).with_jobs(env.jobs.clone()),
            runner: EffectRunner::new(env.clients.clone()),
            toolbar: env.toolbar.clone(),
            table,
            ld,
            search,
            name,
            subnet,
            sort_menu: state_name == "sort-menu",
            script: script_for(&state_name),
            scripted: false,
            focus: cx.focus_handle(),
        };
        if state_name == "loading" {
            me.state.phase = Phase::Loading;
            me.scripted = true;
        } else if state_name == "empty" {
            me.state.phase = Phase::Loaded;
            me.scripted = true;
            for step in std::mem::take(&mut me.script) {
                step(&mut me.state);
            }
        } else {
            me.dispatch(Action::OnAppear, cx);
        }
        me
    }

    fn dispatch(&mut self, action: Action, cx: &mut Context<Self>) {
        let effect = desk_state::networks::reducer().reduce(&mut self.state, action);
        self.runner
            .run_effect(effect, cx, |this, a, cx| this.dispatch(a, cx));
        if !self.scripted && matches!(self.state.phase, Phase::Loaded | Phase::Failed(_)) {
            self.scripted = true;
            for step in std::mem::take(&mut self.script) {
                step(&mut self.state);
            }
        }
        cx.notify();
    }

    fn create_action(&mut self, a: CreateAction, cx: &mut Context<Self>) {
        self.dispatch(Action::Create(PresentationAction::Presented(a)), cx)
    }

    fn fields_changed(&mut self, cx: &mut Context<Self>) {
        let search = self.search.value(cx);
        if search != self.state.filter {
            self.dispatch(Action::FilterChanged(search), cx);
        }
        let name = self.name.value(cx);
        if self.state.create.as_ref().is_some_and(|c| c.name != name) {
            self.create_action(CreateAction::NameChanged(name), cx);
        }
        let subnet = self.subnet.value(cx);
        if self
            .state
            .create
            .as_ref()
            .is_some_and(|c| c.subnet != subnet)
        {
            self.create_action(CreateAction::SubnetChanged(subnet), cx);
        }
    }

    fn table_event(&mut self, table: Entity<TableState>, ev: &TableEvent, cx: &mut Context<Self>) {
        match ev {
            TableEvent::SelectionChanged => {
                let now = table.read(cx).selection().single().map(|k| k.to_string());
                if now != self.state.selection {
                    if let Some(id) = now.or_else(|| self.state.selection.clone()) {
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
                if *index == 0 {
                    if self.state.selection.as_deref() != Some(key.as_str()) {
                        self.dispatch(Action::RowTapped(key), cx);
                    }
                    self.dispatch(Action::CopyIdTapped, cx);
                } else {
                    self.dispatch(Action::DeleteTapped(key), cx);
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
            "n" if command => self.dispatch(Action::NewTapped, cx),
            "r" if command => self.dispatch(Action::RefreshTapped, cx),
            "k" if command && k.modifiers.shift => self.dispatch(Action::PruneTapped, cx),
            _ => {}
        }
    }

    fn sheet_kind(&self) -> Option<SheetKind> {
        if self.state.confirming_delete.is_some() {
            Some(SheetKind::Delete)
        } else if self.state.blocked_delete.is_some() {
            Some(SheetKind::Blocked)
        } else if self.state.confirming_prune {
            Some(SheetKind::Prune)
        } else if self.state.create.is_presented() {
            Some(SheetKind::New)
        } else {
            None
        }
    }
}

impl Render for NetworksView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let me = cx.entity();
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        shared::sync_field(&self.search, &self.state.filter, window, cx);
        if let Some(c) = self.state.create.as_ref() {
            shared::sync_field(&self.name, &c.name, window, cx);
            shared::sync_field(&self.subnet, &c.subnet, window, cx);
        }

        let loaded = self.state.is_loaded();
        let engine_off = matches!(&self.state.phase, Phase::Failed(e) if is_engine_off(e))
            || self.state.engine_starting;
        let mut bar = ToolbarSpec::new();
        let mut subtitle = None;
        if !engine_off {
            subtitle = Some(self.state.subtitle());
            bar = bar
                .list_item(
                    ToolbarItem::icon("refresh", "refresh-cw", "Refresh Networks", {
                        let c = shared::send(&me, Action::RefreshTapped, d);
                        move |e, w, a| c(e, w, a)
                    })
                    .enabled(loaded || matches!(self.state.phase, Phase::Failed(_))),
                )
                .list_item(
                    ToolbarItem::icon("prune", "trash:trash.slash", "Prune Unused Networks", {
                        let c = shared::send(&me, Action::PruneTapped, d);
                        move |e, w, a| c(e, w, a)
                    })
                    .enabled(self.state.can_prune()),
                )
                .lead_item(
                    ToolbarItem::icon("new", "plus", "New Network", {
                        let c = shared::send(&me, Action::NewTapped, d);
                        move |e, w, a| c(e, w, a)
                    })
                    .enabled(loaded),
                );
        }
        self.toolbar.set_toolbar("networks", bar, cx);
        self.toolbar.set_subtitle(subtitle, cx);
        let body: AnyElement = match self.state.phase.clone() {
            Phase::Idle => div().size_full().into_any_element(),
            Phase::Loading => shared::centre_text("Loading networks…", "networks-loading", &theme),
            Phase::Failed(error) => {
                let machine = shared::machine_name(self.state.target.get());
                let m2 = me.clone();
                shared::engine_screen(
                    "networks",
                    "networks",
                    &error,
                    &machine,
                    self.state.target.get(),
                    self.state.engine_starting,
                    &move |t| shared::send(&m2, Action::EngineOff(t), d),
                    shared::send(&me, Action::RefreshTapped, d),
                    window,
                    cx,
                )
            }
            Phase::Loaded if self.state.networks.is_empty() => {
                shared::empty_screen(
                    "networks-empty",
                    "network:point.3.connected.trianglepath.dotted",
                    "No networks",
                    "Containers on the same network reach each other by name. Compose makes one for each project.",
                    "New Network",
                    "networks-empty-new",
                    shared::send(&me, Action::NewTapped, d),
                    cx,
                )
            }
            Phase::Loaded => self.list_and_detail(&me, window, cx),
        };
        let mut root = div()
            .id("networks-page")
            .size_full()
            .relative()
            .bg(theme.color(&color::PAGE))
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| this.key_down(ev, cx)));
        if let Some(error) = self.state.notice.clone() {
            root = root.child(shared::error_note(
                &error,
                "networks-notice-dismiss",
                shared::send(&me, Action::DismissNotice, d),
                &theme,
            ));
        }
        root = root.child(div().flex_1().min_h_0().relative().child(body));
        if let Some(text) = self.state.toast.clone() {
            root = root.child(shared::toast_layer(&text, &theme));
        }
        let current = self.sheet_kind();
        let this: &Self = self;
        if let Some(overlay) = sheet_host(
            "networks-sheets",
            current,
            &theme,
            window,
            cx,
            |kind, window, cx| this.sheet(kind, &me, window, cx),
        ) {
            root = root.child(overlay);
        }
        root.test_id("page.networks").text("Networks")
    }
}

impl NetworksView {
    fn list_and_detail(
        &mut self,
        me: &Entity<Self>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        let visible = self.state.visible();
        let (idle, busy): (Vec<&Network>, Vec<&Network>) =
            visible.iter().partition(|n| is_unused(n));
        let grouped = !idle.is_empty();
        let ordered: Vec<Network> = busy
            .iter()
            .chain(idle.iter())
            .map(|n| (*n).clone())
            .collect();
        let rows: Rc<[TableRow]> = ordered
            .iter()
            .map(|n| {
                let row = TableRow::new(n.id.clone());
                if grouped {
                    row.group(if is_unused(n) { "unused" } else { "inuse" })
                } else {
                    row
                }
            })
            .collect::<Vec<_>>()
            .into();
        let by_key: Rc<std::collections::HashMap<String, Network>> =
            Rc::new(ordered.iter().map(|n| (n.id.clone(), n.clone())).collect());
        let counts = (busy.len(), idle.len());
        let shown = self.state.inactive_shown();
        let selection = self.state.selection.clone();
        self.table.update(cx, |t, cx| {
            t.rows_changed(&rows, cx);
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
        let cells = by_key.clone();
        let table = Table::new("networks", &self.table)
            .columns([Column::new("name", "Name")
                .grow()
                .min_width(90.0)
                .sortable(false)])
            .rows(rows)
            .header(false)
            .row_height(48.0)
            .actions_always(true)
            .backdrop(color::PAGE)
            .cell(move |key, _column, _, cx| {
                let Some(n) = cells.get(key) else {
                    return div().into_any_element();
                };
                // The badge ends the name cell (Swift `networks.list`): a column of its own was cut to "Bu".
                let second = n.subnet.clone().unwrap_or_else(|| n.driver.clone());
                shared::name_cell_with_badge(
                    "network:point.3.connected.trianglepath.dotted",
                    &n.name,
                    &second,
                    n.is_built_in().then_some(("Built-in", Tone::Gray)),
                    cx,
                )
            })
            .row_actions({
                let cells = by_key.clone();
                move |key, _| {
                    // A built-in network cannot be deleted: the button is drawn grey (Swift `networks.list`).
                    let built_in = cells.get(key).is_some_and(|n| n.is_built_in());
                    vec![RowAction::new("delete", "trash", "Delete").enabled(!built_in)]
                }
            })
            .context_menu(|_, _| vec![MenuRow::new("Copy ID"), MenuRow::new("Delete").danger(true)])
            .group_head(move |g, _, _, _| {
                let (n, title) = if g == "unused" {
                    (counts.1, "Unused")
                } else {
                    (counts.0, "In Use")
                };
                GroupHead::new(title).trailing(n.to_string())
            })
            .empty_state(
                EmptyState::new("networks-no-match", "No networks match")
                    .glyph("search")
                    .message(format!(
                        "Nothing has “{}” in its name, driver or subnet.",
                        self.state.filter.trim()
                    ))
                    .action("Clear Search", {
                        let c = shared::send(me, Action::ClearFilterTapped, d);
                        move |e, w, a| c(e, w, a)
                    }),
            );
        let search = text_field(&self.search).icon("search").build(window, cx);
        let sort = {
            let (toggle, close, pick) = (me.clone(), me.clone(), me.clone());
            shared::sort_control(
                "networks",
                shared::SortSpec {
                    fields: &NetworkSort::ALL.map(|f| (f.id(), f.title())),
                    chosen: self.state.sort.title(),
                    ascending: self.state.ascending,
                    open: self.sort_menu,
                    on_toggle: Rc::new(move |_, app| {
                        toggle.update(app, |v, cx| {
                            v.sort_menu = !v.sort_menu;
                            cx.notify()
                        })
                    }),
                    on_pick: Rc::new(move |ix, _, app| {
                        pick.update(app, |v, cx| {
                            v.sort_menu = false;
                            v.dispatch(Action::SortTapped(NetworkSort::ALL[ix]), cx)
                        })
                    }),
                    on_close: Rc::new(move |_, app| {
                        close.update(app, |v, cx| {
                            v.sort_menu = false;
                            cx.notify()
                        })
                    }),
                },
                &theme,
                window,
                cx,
            )
        };
        // What Create started and is still going (or failed): rows above the list, so the app stays usable meanwhile.
        let actions = {
            let job_act = |make: fn(desk_state::JobId) -> Action| {
                let me = me.clone();
                Rc::new(move |id, _: &mut Window, cx: &mut App| {
                    me.update(cx, |this, cx| this.dispatch(make(id), cx))
                }) as Rc<dyn Fn(desk_state::JobId, &mut Window, &mut App)>
            };
            crate::job_row::JobRowActions {
                retry: job_act(Action::RetryJob),
                edit: job_act(Action::EditJob),
                cancel: job_act(Action::CancelJob),
                dismiss: job_act(Action::DismissJob),
            }
        };
        let jobs =
            crate::job_row::job_rows("networks", &self.state.job_rows(), &actions, window, cx);
        let left = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .child(shared::search_bar("networks", search, sort))
            .children(jobs)
            .child(div().flex_1().min_h_0().child(table));
        let detail = self
            .state
            .selected()
            .cloned()
            .map(|n| self.detail_pane(&n, me, cx));
        let wide = detail.is_none();
        ListDetail::new("networks", &self.ld)
            .list(left)
            .detail(detail)
            // Nothing selected: the list takes the room, one sentence style with Containers (r07 M5, L2).
            .wide_list(wide)
            .empty_text("Select a network to see its details.")
            .into_any_element()
    }

    fn detail_pane(&self, n: &Network, me: &Entity<Self>, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        let mut rows = vec![
            name_row(n, &theme),
            shared::Row::mono("ID", middle(&n.id)),
            shared::Row::text("Driver", n.driver.clone()),
            shared::Row::text("Scope", n.scope.clone()),
        ];
        if let Some(s) = &n.subnet {
            rows.push(shared::Row::text("Subnet", s.clone()));
        }
        if let Some(g) = &n.gateway {
            rows.push(shared::Row::text("Gateway", g.clone()));
        }
        rows.push(shared::Row::text(
            "Internal",
            if n.is_internal { "Yes" } else { "No" },
        ));
        rows.push(shared::Row::text("Created", fmt::date(n.created)));
        if !n.labels.is_empty() {
            let lines = n
                .labels
                .iter()
                .map(|(k, v)| {
                    castle_kit::text_style(div(), castle_tokens::TextStyle::Body)
                        .text_color(theme.color(&color::TEXT2))
                        .child(format!("{k}={v}"))
                })
                .collect::<Vec<_>>();
            rows.push(shared::Row {
                label: "Labels".into(),
                value: shared::Value::Element(
                    div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .children(lines)
                        .into_any_element(),
                ),
                id: None,
            });
        }
        let mut column = div()
            .id("networks-detail")
            .size_full()
            .overflow_y_scroll()
            .p(px(24.0))
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(shared::section(
                "Details",
                shared::info_card(rows, cx),
                &theme,
            ));
        let users: Vec<(String, Option<String>, Click, String)> = n
            .containers
            .iter()
            .map(|c| {
                (
                    c.clone(),
                    None,
                    shared::send(me, Action::OpenContainerTapped(c.clone()), d),
                    format!("networks-show-{c}"),
                )
            })
            .collect();
        column = column.child(shared::section(
            "Containers",
            if users.is_empty() {
                shared::info_card(vec![shared::Row::text("Containers", "None")], cx)
            } else {
                shared::link_card(users, cx)
            },
            &theme,
        ));
        let copy = {
            let c = shared::send(me, Action::CopyIdTapped, d);
            Button::new("networks-copy-id", ButtonRole::Secondary)
                .label("Copy ID")
                .on_click(move |e, w, a| c(e, w, a))
                .test_id("networks-copy-id")
        };
        // A built-in network cannot be deleted: Delete is drawn grey and a line says why (Swift `networks.selected-builtin`).
        let c = shared::send(me, Action::DeleteTapped(n.id.clone()), d);
        let delete = Button::new("networks-delete", ButtonRole::Destructive)
            .label("Delete")
            .disabled(n.is_built_in())
            .on_click(move |e, w, a| c(e, w, a))
            .test_id("networks-delete");
        let buttons = div()
            .flex()
            .flex_row()
            .gap(px(10.0))
            .child(copy)
            .child(delete);
        column = column.child(buttons);
        if let Some(note) = desk_state::networks::delete_note(n) {
            column = column.child(
                castle_kit::text_style(div(), castle_tokens::TextStyle::Caption)
                    .text_color(theme.color(&color::TEXT2))
                    .child(note.to_string())
                    .test_id("networks-builtin-note")
                    .text(note),
            );
        }
        column.test_id("networks-details").into_any_element()
    }

    fn sheet(
        &self,
        kind: &SheetKind,
        me: &Entity<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        let click = |a: Action| {
            let c = shared::send(me, a, d);
            move |e: &gpui::ClickEvent, w: &mut Window, app: &mut App| c(e, w, app)
        };
        match kind {
            SheetKind::Delete => {
                let Some(n) = self.state.deleting() else {
                    return div().into_any_element();
                };
                shared::confirm(
                    "networks-delete-confirm",
                    &format!("Delete {}?", n.name),
                    "Containers can no longer reach each other through it.",
                    vec![
                        SheetButton::new(
                            "Cancel",
                            SheetRole::Cancel,
                            click(Action::DeleteCancelled),
                        )
                        .test_id("networks-delete-confirm-cancel"),
                        SheetButton::new(
                            "Delete",
                            SheetRole::Danger,
                            click(Action::DeleteConfirmed),
                        )
                        .test_id("networks-delete-confirm-confirm"),
                    ],
                    None,
                )
            }
            SheetKind::Blocked => {
                let Some(n) = self.state.blocked() else {
                    return div().into_any_element();
                };
                shared::confirm(
                    "networks-blocked",
                    &format!("{} is in use", n.name),
                    &format!(
                        "{} are connected to it. Disconnect or remove them first.",
                        n.containers.join(", ")
                    ),
                    vec![
                        SheetButton::new("OK", SheetRole::Cancel, click(Action::BlockedDismissed))
                            .test_id("networks-blocked-ok"),
                        SheetButton::new(
                            "Show Container",
                            SheetRole::Action,
                            click(Action::BlockedShowContainerTapped),
                        )
                        .default_button(true)
                        .test_id("networks-blocked-show"),
                    ],
                    None,
                )
            }
            SheetKind::Prune => {
                let n = self.state.unused().len();
                shared::confirm(
                    "networks-prune-confirm",
                    "Remove unused networks?",
                    &if n == 0 {
                        "There are no unused networks.".to_string()
                    } else {
                        format!("This removes {}.", fmt::count(n, "network"))
                    },
                    vec![
                        SheetButton::new(
                            "Cancel",
                            SheetRole::Cancel,
                            click(Action::PruneCancelled),
                        )
                        .test_id("networks-prune-confirm-cancel"),
                        SheetButton::new(
                            "Remove",
                            SheetRole::Danger,
                            click(Action::PruneConfirmed),
                        )
                        .test_id("networks-prune-confirm-confirm"),
                    ],
                    None,
                )
            }
            SheetKind::New => {
                let Some(c) = self.state.create.as_ref() else {
                    return div().into_any_element();
                };
                self.new_sheet(c, me, window, cx)
            }
        }
    }

    fn new_sheet(
        &self,
        c: &CreateNetworkState,
        me: &Entity<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let theme = cx.theme();
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        let sheet_action = |a: CreateAction| Action::Create(PresentationAction::Presented(a));
        let click = |a: Action| {
            let c = shared::send(me, a, d);
            move |e: &gpui::ClickEvent, w: &mut Window, app: &mut App| c(e, w, app)
        };
        let me_c = me.clone();
        let adv_click = move |_: &gpui::ClickEvent, _: &mut Window, app: &mut App| {
            me_c.update(app, |v, cx| {
                v.create_action(CreateAction::AdvancedToggled, cx)
            })
        };
        let mut body = div().flex().flex_col().gap(px(metrics::S8)).child(
            FormCard::new().child(
                SheetRow::new("Name")
                    .divider(false)
                    .control(
                        div().w(px(236.0)).child(
                            text_field(&self.name)
                                .error(c.problem().is_some())
                                .test_id("networks-new-name")
                                .build(window, cx),
                        ),
                    )
                    .build(cx),
            ),
        );
        if let Some(why) = c.problem() {
            body = body.child(validation::problem(why, &theme).test_id("networks-new-problem"));
        }
        body = body.child(
            div()
                .id("networks-new-advanced")
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .on_click(adv_click)
                // Swift `CreateNetworkSheet`: `chevron.right` at `.castle(.caption, .semibold)`, turned 90 degrees when open.
                .child(
                    castle_kit::icon(
                        if c.shows_advanced {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        12.0,
                        theme.color(&color::TEXT2),
                    )
                    .point(11.0)
                    .weight(castle_kit::symbols::Weight::Semibold),
                )
                .child(
                    castle_kit::text_style(div(), castle_tokens::TextStyle::BodyMedium)
                        .text_color(theme.color(&color::TEXT))
                        .child("Advanced"),
                )
                .test_id("networks-new-advanced"),
        );
        if c.shows_advanced {
            let me_d = me.clone();
            let me_6 = me.clone();
            let ipv6 = ToggleRow::new("networks-new-ipv6", "IPv6", c.ipv6)
                .on_change(move |on, _, app| {
                    me_6.update(app, |v, cx| {
                        v.create_action(CreateAction::Ipv6Changed(on), cx)
                    })
                })
                .control(window, cx);
            let driver = Picker::new("networks-new-driver", "Driver", DRIVERS, c.driver_index)
                .help("macvlan and ipvlan attach to the machine's network, not your Mac's.")
                .on_change(move |i, _, app| {
                    me_d.update(app, |v, cx| {
                        v.create_action(CreateAction::DriverSelected(i), cx)
                    })
                })
                .build(window, cx);
            let help = c
                .subnet_problem()
                .unwrap_or_else(|| "Leave empty to let Docker choose.".into());
            let subnet = SheetRow::new("Subnet (IPv4)").help(help).control(
                div().w(px(236.0)).child(
                    text_field(&self.subnet)
                        .error(c.subnet_problem().is_some())
                        .build(window, cx),
                ),
            );
            body = body.child(
                FormCard::new()
                    .child(
                        SheetRow::new("IPv6")
                            .divider(false)
                            .switch_height()
                            .control(ipv6)
                            .build(cx),
                    )
                    .child(subnet.build(cx))
                    .child(driver),
            );
        }
        let can = c.can_submit();
        Sheet::new("networks-new-sheet", "New Network", SheetWidth::Form)
            .message("Containers on the same network reach each other by name. Compose makes one for each project, so you rarely need to make one yourself.")
            .child(body.into_any_element())
            .buttons(vec![
                SheetButton::new(
                    "Cancel",
                    SheetRole::Cancel,
                    click(sheet_action(CreateAction::Cancel)),
                )
                .test_id("networks-new-cancel"),
                SheetButton::new(
                    "Create",
                    SheetRole::Action,
                    click(sheet_action(CreateAction::Submit)),
                )
                .default_button(true)
                .enabled(can)
                .test_id("networks-new-create"),
            ])
            .into_any_element()
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Named states
// ---------------------------------------------------------------------------------------------------------------------------------

fn by_name(s: &NetworksState, name: &str) -> Option<String> {
    s.networks
        .iter()
        .find(|n| n.name == name)
        .map(|n| n.id.clone())
}

fn new_state(s: &NetworksState) -> CreateNetworkState {
    CreateNetworkState::new(
        s.target
            .get()
            .unwrap_or_else(|| desk_model::TargetId::colima("default")),
        s.networks.iter().map(|n| n.name.clone()).collect(),
    )
}

/// A picture: the Create row in the list in one of its states, from a store that runs nothing.
fn seed_job(s: &mut NetworksState, which: &str) {
    use desk_state::jobs::{Jobs, JobsAction as J};
    let Some(target) = s.target.get() else {
        return;
    };
    let jobs = Jobs::manual(desk_state::Deps::test()).0;
    jobs.send(J::Start {
        kind: desk_state::JobKind::NewNetwork {
            spec: desk_model::NetworkCreateSpec::new("reports_net"),
        },
        target,
        host_name: "default".into(),
    });
    let id = jobs.state().jobs[0].id;
    match which {
        "failed" => jobs.send(J::Failed(
            id,
            desk_model::DeskError::new(
                desk_model::ErrorCode::CommandFailed,
                "Pool overlaps with other one on this address space",
            ),
        )),
        "done" => jobs.send(J::Succeeded(id, "Created reports_net".into())),
        _ => {}
    }
    s.jobs = jobs;
}

fn script_for(name: &str) -> Vec<Step> {
    match name {
        "selected" => vec![|s| s.selection = by_name(s, "shop_default")],
        "selected-builtin" => vec![|s| s.selection = by_name(s, "bridge")],
        "filtered" => vec![|s| s.filter = "shop".into()],
        "filter-no-match" => vec![|s| s.filter = "zzz".into()],
        "unused-open" => vec![|s| s.inactive_open = true],
        "empty-list" => vec![|s| s.networks.clear()],
        "delete-confirm" => vec![|s| s.confirming_delete = by_name(s, "shop_default")],
        "delete-blocked" => vec![|s| s.blocked_delete = by_name(s, "shop_default")],
        "prune-confirm" => vec![|s| s.confirming_prune = true],
        "toast" => vec![|s| s.toast = Some("Created reports_net".into())],
        "notice" => vec![|s| {
            s.notice = Some(desk_model::DeskError::new(
                desk_model::ErrorCode::CommandFailed,
                "Could not delete shop_default: network has active endpoints",
            ))
        }],
        "create-sheet" => vec![|s| s.create.present(new_state(s))],
        "create-sheet-advanced" => vec![|s| {
            let mut c = new_state(s);
            c.name = "reports_net".into();
            c.shows_advanced = true;
            c.subnet = "172.30.30.0/24".into();
            s.create.present(c)
        }],
        "create-sheet-bad-subnet" => vec![|s| {
            let mut c = new_state(s);
            c.name = "reports_net".into();
            c.shows_advanced = true;
            c.subnet = "not-a-range".into();
            s.create.present(c)
        }],
        // The sheet closed: its work is a row above the list (a picture's own store never runs the work).
        "create-job-running" => vec![|s| seed_job(s, "running")],
        "create-job-failed" => vec![|s| seed_job(s, "failed")],
        "create-job-done" => vec![|s| seed_job(s, "done")],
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
        "engine-off.failed" | "error" => vec![|s| {
            s.phase = Phase::Failed(desk_model::DeskError::new(
                desk_model::ErrorCode::CommandFailed,
                "Docker refused the list of networks",
            ))
        }],
        "create-sheet-problem" => vec![|s| {
            let mut c = new_state(s);
            c.name = "-bad name".into();
            s.create.present(c)
        }],
        "long-names" => vec![|s| {
            for n in s.networks.iter_mut().filter(|n| !n.is_built_in()) {
                n.name = format!(
                    "platform-team-internal-services-{}-backend-overlay-network",
                    n.name
                );
            }
        }],
        "many-rows" => vec![|s| {
            let base: Vec<_> = s
                .networks
                .iter()
                .filter(|n| !n.is_built_in())
                .cloned()
                .collect();
            for k in 1..14 {
                for n in &base {
                    let mut c = n.clone();
                    c.id = format!("{}{k}", c.id);
                    c.name = format!("{}-{k}", c.name);
                    s.networks.push(c);
                }
            }
        }],
        "selected-no-containers" => vec![|s| {
            if let Some(n) = s.networks.iter_mut().find(|n| n.name == "shop_default") {
                n.containers.clear();
                s.selection = Some(n.id.clone());
            }
        }],
        "unused-folded" => vec![|s| {
            if let Some(n) = s.networks.iter_mut().find(|n| n.name == "shop_default") {
                n.containers.clear();
            }
        }],
        "sorted-driver" => vec![|s| s.sort = NetworkSort::Driver],
        _ => vec![],
    }
}

pub const STATES: &[&str] = &[
    "loading",
    "empty-list",
    "error",
    "selected",
    "selected-builtin",
    "filtered",
    "filter-no-match",
    "unused-open",
    "sort-menu",
    "delete-confirm",
    "delete-blocked",
    "prune-confirm",
    "toast",
    "notice",
    "create-sheet",
    "create-sheet-advanced",
    "create-sheet-bad-subnet",
    "create-job-running",
    "create-job-failed",
    "create-job-done",
    "engine-off.stopped",
    "engine-off.stopped-other",
    "engine-off.none",
    "engine-off.no-colima",
    "engine-off.starting",
    "engine-off.failed",
    "waiting-docker",
    "long-names",
    "many-rows",
    "selected-no-containers",
    "unused-folded",
    "sorted-driver",
    "create-sheet-problem",
];

/// An id kept on one line: the start, an ellipsis and the end.
/// The Name row: the whole name in bold, its badges after it (Built-in, Internal), as Swift `networks.detail`.
fn name_row(n: &Network, theme: &castle_kit::Theme) -> shared::Row {
    let mut line = div().flex().flex_row().items_center().gap(px(8.0)).child(
        castle_kit::text_style(div(), castle_tokens::TextStyle::BodySemibold)
            .text_color(theme.color(&color::TEXT))
            .child(n.name.clone()),
    );
    if n.is_built_in() {
        line = line.child(castle_kit::text_badge("Built-in", Tone::Gray, false, theme));
    }
    if n.is_internal {
        line = line.child(castle_kit::text_badge(
            "Internal",
            Tone::Orange,
            false,
            theme,
        ));
    }
    shared::Row {
        label: "Name".into(),
        value: shared::Value::Element(line.into_any_element()),
        id: Some("networks-detail-name".into()),
    }
}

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

impl NetworksView {
    /// Whether the File menu's New Network and Prune Unused Networks… can run now: the same as the toolbar buttons.
    pub(crate) fn menu_enabled(&self, command: crate::shell::page_menu::PageCommand) -> bool {
        use crate::shell::page_menu::PageCommand as C;
        match command {
            C::NewNetwork => self.state.is_loaded(),
            C::PruneNetworks => self.state.can_prune(),
            _ => false,
        }
    }

    pub(crate) fn menu_run(
        &mut self,
        command: crate::shell::page_menu::PageCommand,
        cx: &mut Context<Self>,
    ) {
        use crate::shell::page_menu::PageCommand as C;
        match command {
            C::NewNetwork => self.dispatch(Action::NewTapped, cx),
            C::PruneNetworks => self.dispatch(Action::PruneTapped, cx),
            _ => {}
        }
    }
}
