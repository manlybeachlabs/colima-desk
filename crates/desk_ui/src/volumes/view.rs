// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Volumes page: list with In Use and Unused groups, detail with Info and Files, the New Volume sheet (create or import a
//! .tar), the delete, blocked and prune dialogs. The Rust twin of `Sources/FeatureVolumes/VolumesView.swift`.

use crate::images::{files_tab, shared};
use crate::{runtime::EffectRunner, PageEnv};
use castle_kit::{
    forms::{FormCard, LabelledField, SheetRow},
    list_detail::{self, DetailTab as KitTab, ListDetail, ListDetailEvent, ListDetailState},
    new_single_line,
    sheet::{Sheet, SheetButton, SheetRole, SheetWidth},
    sheet_host::sheet_host,
    table::{Column, GroupHead, RowAction, Table, TableEvent, TableRow, TableState},
    test_id::TestIdExt as _,
    text_field, text_style,
    toolbar::{ToolbarItem, ToolbarSpec},
    Button, ButtonRole, EmptyState, FieldEditor, MenuRow, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::Volume;
use desk_state::images::{fmt, is_engine_off};
use desk_state::volumes::{
    Action, DetailTab, Dialog, NewVolumeAction, NewVolumeState, Stage, Status, VolumeSort,
    VolumesState,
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

type Step = fn(&mut VolumesState);
type Click = shared::Click;

pub struct VolumesView {
    state: VolumesState,
    runner: EffectRunner<Action>,
    table: Entity<TableState>,
    ld: Entity<ListDetailState>,
    tab_sync: castle_kit::list_detail::TabSync,
    search: FieldEditor,
    name: FieldEditor,
    file: FieldEditor,
    sort_menu: bool,
    script: Vec<Step>,
    scripted: bool,
    focus: FocusHandle,
    toolbar: crate::shell::ToolbarSlots,
}

impl VolumesView {
    pub fn new(env: &PageEnv, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let table = cx.new(TableState::new);
        cx.observe(&table, |_, _, cx| cx.notify()).detach();
        let ld = cx.new(ListDetailState::new);
        cx.observe(&ld, |_, _, cx| cx.notify()).detach();
        let focus_table = table.read(cx).focus_handle().clone();
        ld.update(cx, |s, _| s.set_list_focus(focus_table));
        let search = new_single_line("Search", window, cx);
        let name = new_single_line("my-data", window, cx);
        let file = new_single_line("/path/to/archive.tar", window, cx);
        for editor in [&search, &name, &file] {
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
        cx.subscribe(&ld, |this, _, _: &ListDetailEvent, cx| {
            let have = usize::from(this.state.detail_tab != DetailTab::Info);
            if let Some(ix) = this.tab_sync.heard(&this.ld, have, cx) {
                let tab = [DetailTab::Info, DetailTab::Files][ix.min(1)];
                this.dispatch(Action::DetailTabSelected(tab), cx);
            }
        })
        .detach();
        let name_of_state = env.state.clone().unwrap_or_default();
        let script = script_for(&name_of_state);
        let forced_loading = name_of_state == "loading";
        let mut me = Self {
            state: VolumesState::new(env.target_handle.clone()).with_jobs(env.jobs.clone()),
            runner: EffectRunner::new(env.clients.clone()),
            toolbar: env.toolbar.clone(),
            table,
            ld,
            tab_sync: castle_kit::list_detail::TabSync::new(),
            search,
            name,
            file,
            sort_menu: name_of_state == "sort-menu",
            script,
            scripted: false,
            focus: cx.focus_handle(),
        };
        if forced_loading {
            me.dispatch(Action::Stage(Stage::Loading), cx);
            me.scripted = true;
        } else if env.state.as_deref() == Some("empty") {
            me.dispatch(Action::Stage(Stage::Loaded), cx);
            me.scripted = true;
            for step in std::mem::take(&mut me.script) {
                me.dispatch(Action::Stage(Stage::Script(step)), cx);
            }
        } else {
            me.dispatch(Action::OnAppear, cx);
        }
        me
    }

    fn dispatch(&mut self, action: Action, cx: &mut Context<Self>) {
        let effect = desk_state::volumes::reducer().reduce(&mut self.state, action);
        self.runner
            .run_effect(effect, cx, |this, a, cx| this.dispatch(a, cx));
        if !self.scripted && matches!(self.state.status, Status::Loaded | Status::Failed(_)) {
            self.scripted = true;
            for step in std::mem::take(&mut self.script) {
                self.dispatch(Action::Stage(Stage::Script(step)), cx);
            }
        }
        cx.notify();
    }

    fn fields_changed(&mut self, cx: &mut Context<Self>) {
        let search = self.search.value(cx);
        if search != self.state.query {
            self.dispatch(Action::QueryChanged(search), cx);
        }
        let name = self.name.value(cx);
        if self.state.create.as_ref().is_some_and(|c| c.name != name) {
            self.dispatch(
                Action::Create(PresentationAction::Presented(NewVolumeAction::NameChanged(
                    name,
                ))),
                cx,
            );
        }
        let file = self.file.value(cx);
        if self
            .state
            .create
            .as_ref()
            .is_some_and(|c| c.file_path != file)
        {
            self.dispatch(
                Action::Create(PresentationAction::Presented(
                    NewVolumeAction::FilePathChanged(file),
                )),
                cx,
            );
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
                    self.dispatch(Action::CopyMountpointTapped, cx);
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
                if let Some(name) = self.state.selection.clone() {
                    self.dispatch(Action::DeleteTapped(name), cx)
                }
            }
            "n" if command => self.dispatch(Action::NewVolumeTapped, cx),
            "r" if command => self.dispatch(Action::RetryTapped, cx),
            "k" if command && k.modifiers.shift => self.dispatch(Action::PruneTapped, cx),
            _ => {}
        }
    }

    fn sheet_kind(&self) -> Option<SheetKind> {
        match &self.state.dialog {
            Some(Dialog::ConfirmDelete(_)) => Some(SheetKind::Delete),
            Some(Dialog::Blocked { .. }) => Some(SheetKind::Blocked),
            Some(Dialog::ConfirmPrune { .. }) => Some(SheetKind::Prune),
            None => self.state.create.is_presented().then_some(SheetKind::New),
        }
    }
}

impl Render for VolumesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let me = cx.entity();
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        shared::sync_field(&self.search, &self.state.query, window, cx);
        if let Some(c) = self.state.create.as_ref() {
            shared::sync_field(&self.name, &c.name, window, cx);
            shared::sync_field(&self.file, &c.file_path, window, cx);
        }

        let loaded = self.state.is_loaded();
        let selected = self.state.selected().cloned();
        let engine_off = matches!(&self.state.status, Status::Failed(e) if is_engine_off(e))
            || self.state.engine_starting;
        let mut bar = ToolbarSpec::new();
        let mut subtitle = None;
        if !engine_off {
            subtitle = Some(self.state.subtitle());
            bar = bar
                .list_item(
                    ToolbarItem::icon("refresh", "refresh-cw", "Refresh Volumes", {
                        let c = shared::send(&me, Action::RetryTapped, d);
                        move |e, w, a| c(e, w, a)
                    })
                    .enabled(loaded || matches!(self.state.status, Status::Failed(_))),
                )
                .list_item(
                    ToolbarItem::icon("prune", "trash:trash.slash", "Prune Unused Volumes", {
                        let c = shared::send(&me, Action::PruneTapped, d);
                        move |e, w, a| c(e, w, a)
                    })
                    .enabled(loaded),
                )
                .lead_item(
                    ToolbarItem::icon("new", "plus", "New Volume", {
                        let c = shared::send(&me, Action::NewVolumeTapped, d);
                        move |e, w, a| c(e, w, a)
                    })
                    .enabled(loaded),
                );
        }
        let tabs = [KitTab::new("info", "Info"), KitTab::new("files", "Files")];
        let want_tab = if self.state.detail_tab == DetailTab::Info {
            0
        } else {
            1
        };
        self.tab_sync.follow(&self.ld, want_tab, cx);
        if selected.is_some() && loaded {
            let (ld, tab_set) = (self.ld.clone(), tabs.clone());
            bar = bar.tabs(
                "volumes-tabs",
                castle_kit::list_detail::tab_bar_width(tabs.len()),
                move |window, cx| list_detail::tab_bar("volumes", &ld, &tab_set, window, cx),
            );
        }
        self.toolbar.set_toolbar("volumes", bar, cx);
        self.toolbar.set_subtitle(subtitle, cx);

        let body: AnyElement = match self.state.status.clone() {
            Status::Idle => div().size_full().into_any_element(),
            Status::Loading => shared::centre_text("Loading volumes…", "volumes-loading", &theme),
            Status::Failed(error) => {
                let machine = shared::machine_name(self.state.target.get());
                let m2 = me.clone();
                shared::engine_screen(
                    "volumes",
                    "volumes",
                    &error,
                    &machine,
                    self.state.target.get(),
                    self.state.engine_starting,
                    &move |t| shared::send(&m2, Action::EngineOff(t), d),
                    shared::send(&me, Action::RetryTapped, d),
                    window,
                    cx,
                )
            }
            Status::Loaded if self.state.volumes.is_empty() => shared::empty_screen(
                "volumes-empty",
                "hard-drive:externaldrive",
                "No volumes",
                "A volume keeps a container's data after the container is gone.",
                "New Volume",
                "volumes-empty-new",
                shared::send(&me, Action::NewVolumeTapped, d),
                cx,
            ),
            Status::Loaded => self.list_and_detail(&tabs, selected.as_ref(), &me, window, cx),
        };

        let mut root = div()
            .id("volumes-page")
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
            "volumes-sheets",
            current,
            &theme,
            window,
            cx,
            |kind, window, cx| this.sheet(kind, &me, window, cx),
        ) {
            root = root.child(overlay);
        }
        root.test_id("page.volumes").text("Volumes")
    }
}

impl VolumesView {
    fn list_and_detail(
        &mut self,
        tabs: &[KitTab],
        selected: Option<&Volume>,
        me: &Entity<Self>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        let visible = self.state.visible();
        let (used, unused): (Vec<&Volume>, Vec<&Volume>) =
            visible.iter().partition(|v| !v.used_by.is_empty());
        let grouped = !unused.is_empty();
        let ordered: Vec<Volume> = used
            .iter()
            .chain(unused.iter())
            .map(|v| (*v).clone())
            .collect();
        let rows: Rc<[TableRow]> = ordered
            .iter()
            .map(|v| {
                let row = TableRow::new(v.name.clone());
                if grouped {
                    row.group(if v.used_by.is_empty() {
                        "unused"
                    } else {
                        "inuse"
                    })
                } else {
                    row
                }
            })
            .collect::<Vec<_>>()
            .into();
        let by_key: Rc<std::collections::HashMap<String, Volume>> = Rc::new(
            ordered
                .iter()
                .map(|v| (v.name.clone(), v.clone()))
                .collect(),
        );
        let counts = (used.len(), unused.len());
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
        let table = Table::new("volumes", &self.table)
            .columns([Column::new("name", "Name")
                .grow()
                .min_width(90.0)
                .sortable(false)])
            .rows(rows)
            .header(false)
            .row_height(48.0)
            .actions_always(true)
            .backdrop(color::PAGE)
            .cell(move |key, _, _, cx| {
                let Some(v) = cells.get(key) else {
                    return div().into_any_element();
                };
                shared::name_cell(
                    "hard-drive:externaldrive",
                    &v.name,
                    &v.size_bytes
                        .map(fmt::disk)
                        .unwrap_or_else(|| "Size unknown".into()),
                    cx,
                )
            })
            .row_actions(|_, _| vec![RowAction::new("delete", "trash", "Delete")])
            .context_menu(|_, _| {
                vec![
                    MenuRow::new("Copy Mountpoint"),
                    MenuRow::new("Delete").danger(true),
                ]
            })
            .group_head(move |g, _, _, _| {
                let (n, title) = if g == "unused" {
                    (counts.1, "Unused")
                } else {
                    (counts.0, "In Use")
                };
                GroupHead::new(title).trailing(n.to_string())
            })
            .empty_state(
                EmptyState::new("volumes-no-match", "No volumes match")
                    .glyph("search")
                    .message(format!(
                        "Nothing has “{}” in its name.",
                        self.state.query.trim()
                    ))
                    .action("Clear Search", {
                        let c = shared::send(me, Action::ClearQueryTapped, d);
                        move |e, w, a| c(e, w, a)
                    }),
            );
        let search = text_field(&self.search).icon("search").build(window, cx);
        let sort = {
            let (toggle, close, pick) = (me.clone(), me.clone(), me.clone());
            shared::sort_control(
                "volumes",
                shared::SortSpec {
                    fields: &VolumeSort::ALL.map(|f| (f.id(), f.title())),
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
                            v.dispatch(Action::SortTapped(VolumeSort::ALL[ix]), cx)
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
        // What New Volume's buttons started and is still going (or failed): rows above the list, so the app stays usable meanwhile.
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
            crate::job_row::job_rows("volumes", &self.state.job_rows(), &actions, window, cx);
        let left = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .child(shared::search_bar("volumes", search, sort))
            .children(jobs)
            .child(div().flex_1().min_h_0().child(table));
        let detail = selected.map(|v| self.detail_pane(v, me, cx));
        let wide = detail.is_none();
        ListDetail::new("volumes", &self.ld)
            .list(left)
            .detail(detail)
            // Nothing selected: the list takes the room, one sentence style with Containers (r07 M5, L2).
            .wide_list(wide)
            .empty_text("Select a volume to see its details.")
            .tabs(tabs.iter().cloned())
            .tabs_in_pane(false)
            .into_any_element()
    }

    fn detail_pane(&self, v: &Volume, me: &Entity<Self>, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        if self.state.detail_tab == DetailTab::Files {
            let files = self.state.files.clone().unwrap_or_default();
            return files_tab("volumes", &files, me, Action::Files, d, cx);
        }
        let copy = {
            let c = shared::send(me, Action::CopyMountpointTapped, d);
            Button::new("volumes-copy-mountpoint", ButtonRole::Icon)
                .glyph("copy")
                .tip("Copy mount point")
                .on_click(move |e, w, a| c(e, w, a))
                .test_id("volumes-copy-mountpoint")
        };
        let mountpoint = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .min_w_0()
            .child(
                text_style(div(), TextStyle::Mono)
                    .text_color(theme.color(&color::TEXT2))
                    .min_w_0()
                    .truncate()
                    .child(v.mountpoint.clone()),
            )
            .child(copy)
            .into_any_element();
        let info = shared::info_card(
            vec![
                shared::Row::bold("Name", v.name.clone()).id("volumes-detail-name"),
                shared::Row::text("Driver", v.driver.clone()),
                shared::Row::text(
                    "Size",
                    v.size_bytes
                        .map(fmt::disk)
                        .unwrap_or_else(|| "Unknown".into()),
                ),
                shared::Row::text("Created", fmt::date(v.created)),
                shared::Row {
                    label: "Mountpoint".into(),
                    value: shared::Value::Element(mountpoint),
                    id: Some("volumes-mountpoint".into()),
                },
            ],
            cx,
        );
        let mut column = div()
            .id("volumes-detail")
            .size_full()
            .overflow_y_scroll()
            .p(px(24.0))
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(shared::section("Info", info, &theme));
        let users: Vec<(String, Option<String>, Click, String)> = v
            .used_by
            .iter()
            .map(|name| {
                (
                    name.clone(),
                    Some("Show".to_string()),
                    shared::send(me, Action::ShowContainerTapped(name.clone()), d),
                    format!("volumes-show-{name}"),
                )
            })
            .collect();
        column = column.child(shared::section(
            "Used by",
            if users.is_empty() {
                shared::info_card(vec![shared::Row::text("Containers", "Unused")], cx)
            } else {
                shared::link_card(users, cx)
            },
            &theme,
        ));
        if !v.labels.is_empty() {
            let items = v
                .labels
                .iter()
                .map(|(k, val)| (k.clone(), val.clone()))
                .collect();
            column = column.child(shared::section(
                "Labels",
                shared::stack_card(items, cx),
                &theme,
            ));
        }
        let delete = {
            let c = shared::send(me, Action::DeleteTapped(v.name.clone()), d);
            Button::new("volumes-delete", ButtonRole::Destructive)
                .label("Delete Volume")
                .on_click(move |e, w, a| c(e, w, a))
                .test_id("volumes-delete")
        };
        column
            .child(div().flex().flex_row().child(delete))
            .test_id("volumes-details")
            .into_any_element()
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
        let theme = cx.theme();
        match (kind, &self.state.dialog) {
            (SheetKind::Delete, Some(Dialog::ConfirmDelete(name))) => shared::confirm(
                "volumes-delete-confirm",
                &format!("Delete {name}?"),
                "The data in this volume is removed. This cannot be undone.",
                vec![
                    SheetButton::new("Cancel", SheetRole::Cancel, click(Action::DialogDismissed))
                        .test_id("volumes-delete-confirm-cancel"),
                    SheetButton::new(
                        "Delete",
                        SheetRole::Danger,
                        click(Action::ConfirmDeleteTapped),
                    )
                    .test_id("volumes-delete-confirm-confirm"),
                ],
                None,
            ),
            (SheetKind::Blocked, Some(Dialog::Blocked { name, users })) => shared::confirm(
                "volumes-blocked",
                &format!("{name} is in use"),
                &format!("{} use it. Remove them first.", users.join(", ")),
                vec![
                    SheetButton::new("OK", SheetRole::Cancel, click(Action::DialogDismissed))
                        .default_button(true)
                        .test_id("volumes-blocked-ok"),
                ],
                None,
            ),
            (SheetKind::Prune, Some(Dialog::ConfirmPrune { count, bytes })) => shared::confirm(
                "volumes-prune-confirm",
                "Remove unused volumes?",
                &format!(
                    "This removes {} and frees {}. This cannot be undone.",
                    fmt::count(*count, "volume"),
                    fmt::disk(*bytes)
                ),
                vec![
                    SheetButton::new("Cancel", SheetRole::Cancel, click(Action::DialogDismissed))
                        .test_id("volumes-prune-confirm-cancel"),
                    SheetButton::new(
                        "Remove",
                        SheetRole::Danger,
                        click(Action::ConfirmPruneTapped),
                    )
                    .test_id("volumes-prune-confirm-confirm"),
                ],
                None,
            ),
            (SheetKind::New, _) => {
                let Some(c) = self.state.create.as_ref() else {
                    return div().into_any_element();
                };
                self.new_sheet(c, me, window, cx)
            }
            _ => div().into_any_element(),
        }
        .into_any_element()
        .tap(|_| {
            let _ = &theme;
        })
    }

    fn new_sheet(
        &self,
        c: &NewVolumeState,
        me: &Entity<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let theme = cx.theme();
        let d: fn(&mut Self, Action, &mut Context<Self>) = Self::dispatch;
        let sheet_action = |a: NewVolumeAction| Action::Create(PresentationAction::Presented(a));
        let click = |a: Action| {
            let c = shared::send(me, a, d);
            move |e: &gpui::ClickEvent, w: &mut Window, app: &mut App| c(e, w, app)
        };
        let mut sheet = Sheet::new("volumes-new-sheet", "New Volume", SheetWidth::Form);
        if c.choosing_file {
            let path = c.file_path.trim().to_string();
            let can = !path.is_empty();
            let pick = {
                let me = me.clone();
                move |_: &gpui::ClickEvent, _: &mut Window, app: &mut App| {
                    let p = path.clone();
                    me.update(app, |v, cx| {
                        v.dispatch(
                            Action::Create(PresentationAction::Presented(
                                NewVolumeAction::ImportFileChosen(Some(p.into())),
                            )),
                            cx,
                        )
                    })
                }
            };
            return sheet
                .message("Fill the new volume from a .tar archive.")
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(metrics::S4))
                        .child(
                            LabelledField::new("volumes-import-file", "Archive file", &self.file)
                                .mono(true)
                                .build(window, cx),
                        )
                        .into_any_element(),
                )
                .buttons(vec![
                    SheetButton::new(
                        "Back",
                        SheetRole::Cancel,
                        click(sheet_action(NewVolumeAction::ImportFileChosen(None))),
                    )
                    .test_id("volumes-import-back"),
                    SheetButton::new("Import", SheetRole::Action, pick)
                        .default_button(true)
                        .enabled(can)
                        .test_id("volumes-import-start"),
                ])
                .into_any_element();
        }
        // "inside the machine default" only on a Colima machine; another engine or a host is named as it is called (fr2 sweep).
        let on = match self.state.target.get() {
            Some(t) if crate::screens::is_colima_machine(t.as_str()) => {
                format!("inside the machine {}", shared::machine_name(Some(t)))
            }
            Some(t) => format!("on {}", desk_state::containers::target_name_of(&t)),
            None => "inside the engine".to_string(),
        };
        sheet = sheet.message(format!(
            "A volume keeps container data {on}, apart from any container, so it survives when the container is deleted."
        ));
        let mut body = div().flex().flex_col().gap(px(metrics::S8)).child(
            FormCard::new().child(
                SheetRow::new("Name")
                    .divider(false)
                    .control(
                        div().w(px(236.0)).child(
                            text_field(&self.name)
                                .error(c.problem().is_some())
                                .test_id("volumes-new-name")
                                .build(window, cx),
                        ),
                    )
                    .build(cx),
            ),
        );
        if let Some(problem) = c.problem() {
            body = body.child(
                castle_kit::validation::problem(problem, &theme).test_id("volumes-new-problem"),
            );
        }
        let import = {
            let cl = click(sheet_action(NewVolumeAction::ImportTapped));
            Button::new("volumes-new-import", ButtonRole::Plain)
                .label("Import from File…")
                .on_click(move |e, w, a| cl(e, w, a))
                .test_id("volumes-new-import")
        };
        body = body.child(div().flex().flex_row().child(import));
        sheet = sheet.child(body.into_any_element()).buttons(vec![
            SheetButton::new(
                "Cancel",
                SheetRole::Cancel,
                click(sheet_action(NewVolumeAction::CancelTapped)),
            )
            .test_id("volumes-new-cancel"),
            SheetButton::new(
                "Create",
                SheetRole::Action,
                click(sheet_action(NewVolumeAction::CreateTapped)),
            )
            .default_button(true)
            .enabled(c.can_create() && !c.name.is_empty())
            .test_id("volumes-new-create"),
        ]);
        sheet.into_any_element()
    }
}

/// Small helper so `match` arms of different element types end as one `AnyElement`.
trait Tap: Sized {
    fn tap(self, f: impl FnOnce(&Self)) -> Self {
        f(&self);
        self
    }
}
impl Tap for AnyElement {}

// ---------------------------------------------------------------------------------------------------------------------------------
// Named states
// ---------------------------------------------------------------------------------------------------------------------------------

fn pick(s: &VolumesState, name: &str) -> Option<String> {
    s.volumes
        .iter()
        .find(|v| v.name == name)
        .map(|v| v.name.clone())
}

fn first_used(s: &VolumesState) -> Option<String> {
    s.volumes
        .iter()
        .find(|v| !v.used_by.is_empty())
        .map(|v| v.name.clone())
}

fn first_unused(s: &VolumesState) -> Option<String> {
    s.volumes
        .iter()
        .find(|v| v.used_by.is_empty())
        .map(|v| v.name.clone())
}

fn new_sheet_state(s: &VolumesState) -> NewVolumeState {
    NewVolumeState::new(
        s.target
            .get()
            .unwrap_or_else(|| desk_model::TargetId::colima("default")),
        s.volumes.iter().map(|v| v.name.clone()).collect(),
    )
}

/// A picture: the New Volume row in the list in one of its states, from a store that runs nothing.
fn seed_job(s: &mut VolumesState, which: &str) {
    use desk_state::jobs::{Jobs, JobsAction as J};
    let Some(target) = s.target.get() else {
        return;
    };
    let jobs = Jobs::manual(desk_state::Deps::test()).0;
    let import = which.starts_with("import");
    let kind = if import || which == "import-failed" {
        desk_state::JobKind::ImportVolume {
            name: "restored".into(),
            file: "/tmp/backup.tar".into(),
        }
    } else {
        desk_state::JobKind::NewVolume {
            name: "reports-data".into(),
        }
    };
    jobs.send(J::Start {
        kind,
        target,
        host_name: "default".into(),
    });
    let id = jobs.state().jobs[0].id;
    match which {
        "importing" => jobs.send(J::Sent(
            id,
            desk_model::UploadProgress {
                sent_bytes: 2_100_000,
                total_bytes: 4_000_000,
                made: None,
            },
        )),
        "failed" => jobs.send(J::Failed(
            id,
            desk_model::DeskError::new(
                desk_model::ErrorCode::CommandFailed,
                "Docker could not create the volume",
            )
            .with_recovery("Check that the engine is running and try again"),
        )),
        "import-failed" => jobs.send(J::Failed(
            id,
            desk_model::DeskError::new(
                desk_model::ErrorCode::InvalidInput,
                "Docker could not unpack this file: unexpected EOF",
            )
            .with_recovery("Choose a .tar archive"),
        )),
        "done" => jobs.send(J::Succeeded(id, "Created reports-data".into())),
        _ => {}
    }
    s.jobs = jobs;
}

fn script_for(name: &str) -> Vec<Step> {
    match name {
        "selected" => {
            vec![|s| s.selection = pick(s, "shop_db-data").or_else(|| first_used(s))]
        }
        "selected-unused" => vec![|s| s.selection = first_unused(s).or_else(|| first_used(s))],
        "list-search" => vec![|s| s.query = "data".into()],
        "search-none" => vec![|s| s.query = "zzz".into()],
        "sorted-size" => vec![|s| {
            s.sort = VolumeSort::Size;
            s.ascending = false;
        }],
        "unused-open" => vec![|s| s.inactive_open = true],
        "files-tab" => vec![|s| {
            s.selection = first_used(s);
            s.detail_tab = DetailTab::Files;
            s.files = Some(sample_files());
        }],
        "empty" => vec![|s| s.volumes.clear()],
        "confirm-delete" => vec![|s| {
            if let Some(n) = first_unused(s) {
                s.dialog = Some(Dialog::ConfirmDelete(n))
            }
        }],
        "blocked-in-use" => vec![|s| {
            if let Some(v) = s.volumes.iter().find(|v| !v.used_by.is_empty()) {
                s.dialog = Some(Dialog::Blocked {
                    name: v.name.clone(),
                    users: v.used_by.clone(),
                })
            }
        }],
        "confirm-prune" => vec![|s| {
            s.dialog = Some(Dialog::ConfirmPrune {
                count: s.unused().len(),
                bytes: s.unused_bytes(),
            })
        }],
        "toast" => vec![|s| s.toast = Some("Created reports-data".into())],
        "sheet-new" => vec![|s| s.create.present(new_sheet_state(s))],
        "sheet-invalid" => vec![|s| {
            let mut c = new_sheet_state(s);
            c.name = "-bad".into();
            s.create.present(c)
        }],
        "sheet-import-path" => vec![|s| {
            let mut c = new_sheet_state(s);
            c.name = "restored".into();
            c.choosing_file = true;
            s.create.present(c)
        }],
        // The sheet closed: its work is a row above the list (a picture's own store never runs the work).
        "new-job-running" => vec![|s| seed_job(s, "running")],
        "new-job-importing" => vec![|s| seed_job(s, "importing")],
        "new-job-failed" => vec![|s| seed_job(s, "failed")],
        "new-job-import-failed" => vec![|s| seed_job(s, "import-failed")],
        "new-job-done" => vec![|s| seed_job(s, "done")],
        "engine-off.stopped" | "engine-off.stopped-other" => vec![|s| {
            s.status = Status::Failed(desk_model::DeskError::machine_not_running("default"))
        }],
        "engine-off.none" => {
            vec![|s| s.status = Status::Failed(desk_model::DeskError::machine_not_found("default"))]
        }
        "engine-off.no-colima" => {
            vec![|s| s.status = Status::Failed(desk_model::DeskError::colima_not_installed())]
        }
        "engine-off.starting" | "waiting-docker" => vec![|s| {
            s.status = Status::Failed(desk_model::DeskError::machine_not_running("default"));
            s.engine_starting = true;
        }],
        "engine-off.failed" | "error" => vec![|s| {
            s.status = Status::Failed(desk_model::DeskError::new(
                desk_model::ErrorCode::CommandFailed,
                "Docker refused the list of volumes",
            ))
        }],
        "long-names" => vec![|s| {
            for v in s.volumes.iter_mut() {
                v.name = format!(
                    "platform-team-internal-services-{}-persistent-storage-volume",
                    v.name
                );
            }
        }],
        "many" => vec![|s| {
            let base = s.volumes.clone();
            for k in 1..5 {
                for v in &base {
                    let mut c = v.clone();
                    c.name = format!("{}-{k}", c.name);
                    s.volumes.push(c);
                }
            }
        }],
        "none-in-use" => vec![|s| {
            for v in s.volumes.iter_mut() {
                v.used_by.clear();
            }
        }],
        "prune-none" => vec![|s| {
            for v in s.volumes.iter_mut().filter(|v| v.used_by.is_empty()) {
                v.used_by.push("kept-1".into());
            }
            s.toast = Some("Nothing to remove".into());
        }],
        _ => vec![],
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
        container: Some("helper".into()),
        path: "/".into(),
        entries: vec![
            e("base", FileKind::Directory, 0),
            e("pg_wal", FileKind::Directory, 0),
            e("PG_VERSION", FileKind::File, 3),
            e("postgresql.conf", FileKind::File, 29_300),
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
    "selected",
    "selected-unused",
    "list-search",
    "search-none",
    "sorted-size",
    "unused-open",
    "files-tab",
    "sort-menu",
    "confirm-delete",
    "blocked-in-use",
    "confirm-prune",
    "toast",
    "sheet-new",
    "sheet-invalid",
    "sheet-import-path",
    "new-job-running",
    "new-job-importing",
    "new-job-failed",
    "new-job-import-failed",
    "new-job-done",
    "engine-off.stopped",
    "engine-off.stopped-other",
    "engine-off.none",
    "engine-off.no-colima",
    "engine-off.starting",
    "engine-off.failed",
    "waiting-docker",
    "long-names",
    "many",
    "none-in-use",
    "prune-none",
];

impl VolumesView {
    /// Whether the File menu's New Volume and Prune Unused Volumes… can run now: the same as the toolbar buttons.
    pub(crate) fn menu_enabled(&self, command: crate::shell::page_menu::PageCommand) -> bool {
        use crate::shell::page_menu::PageCommand as C;
        matches!(command, C::NewVolume | C::PruneVolumes) && self.state.is_loaded()
    }

    pub(crate) fn menu_run(
        &mut self,
        command: crate::shell::page_menu::PageCommand,
        cx: &mut Context<Self>,
    ) {
        use crate::shell::page_menu::PageCommand as C;
        match command {
            C::NewVolume => self.dispatch(Action::NewVolumeTapped, cx),
            C::PruneVolumes => self.dispatch(Action::PruneTapped, cx),
            _ => {}
        }
    }
}
