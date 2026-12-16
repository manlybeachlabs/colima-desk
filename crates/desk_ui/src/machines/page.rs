// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Machines page view: the toolbar, the list column, the detail pane, the sheet and the dialogs. It owns the `MachinesState`, the
//! reducer and the effect runner (`docs/rust-page-contract.md`); every press sends an `Action`, no view calls a client.

use super::{detail, sample, sheet, words};
use crate::runtime::EffectRunner;
use crate::PageEnv;
use castle_kit::Tone;
use castle_kit::{
    list_detail::{tab_bar, DetailTab as KitTab, ListDetail, ListDetailEvent, ListDetailState},
    table::{Column, Table, TableEvent, TableRow, TableState},
    test_id::TestIdExt as _,
    text_style,
    toolbar::{ToolbarItem, ToolbarSpec},
    Button, ButtonRole, ButtonSize, MenuRow, StatusSize, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::*;
use desk_state::machines::*;
use desk_state::Reducer;
use gpui::{
    div, prelude::*, px, AnyElement, AnyView, App, Context, Entity, FocusHandle, IntoElement,
    Render, SharedString, Subscription, Window,
};
use std::rc::Rc;

/// What a view closure calls to send an action to the page.
pub type Dispatch = Rc<dyn Fn(Action, &mut App)>;

pub struct MachinesView {
    pub(super) state: MachinesState,
    runner: EffectRunner<Action>,
    toolbar_slots: crate::shell::ToolbarSlots,
    reducer: Box<dyn Reducer<State = MachinesState, Action = Action>>,
    pub(super) table: Entity<TableState>,
    pub(super) ld: Entity<ListDetailState>,
    tab_sync: castle_kit::list_detail::TabSync,
    pub(super) forms: sheet::SheetForms,
    pub(super) term_ed: castle_kit::FieldEditor,
    pub(super) scroll: gpui::ScrollHandle,
    pub(super) focus: FocusHandle,
    /// A picture: the state is made up and nothing the clients say changes it.
    pub(super) frozen: bool,
    /// `--state <name>`: applied once the list has loaded.
    pending_state: Option<String>,
    /// The install page, built the first time the page says Colima is not installed (spec install-S01).
    install: Option<Entity<crate::install::InstallView>>,
    install_seed: Option<String>,
    clients: DeskClients,
    navigator: desk_state::Navigator,
    _subs: Vec<Subscription>,
}

/// The page's view. Draws the sheet or menu named by `env.state` open (one of [`STATES`](super::STATES)).
pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    let env = env.clone();
    cx.new(|cx| MachinesView::new(env, window, cx)).into()
}

impl MachinesView {
    fn new(env: PageEnv, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let target = env.target_handle.clone();
        let state = MachinesState::new(target).with_jobs(env.jobs.clone());
        let table = cx.new(TableState::new);
        let ld = cx.new(ListDetailState::new);
        let focus = table.read(cx).focus_handle().clone();
        ld.update(cx, |s, _| s.set_list_focus(focus));
        let term_ed = castle_kit::new_single_line("Type a command", window, cx);
        let forms = sheet::SheetForms::new(window, cx);
        let mut subs = vec![];
        subs.push(cx.subscribe(&table, |this, table, ev: &TableEvent, cx| {
            this.on_table(table, ev, cx)
        }));
        subs.push(cx.subscribe(&ld, |this, _, _: &ListDetailEvent, cx| {
            let have = DetailTab::ALL
                .iter()
                .position(|t| *t == this.state.tab)
                .unwrap_or(0);
            if let Some(i) = this.tab_sync.heard(&this.ld, have, cx) {
                this.dispatch(Action::TabSelected(DetailTab::ALL[i.min(3)]), cx);
            }
        }));
        subs.extend(forms.subscribe(window, cx));
        let loading = env.state.as_deref() == Some("loading");
        let mut me = Self {
            runner: EffectRunner::for_page(&env),
            toolbar_slots: env.toolbar.clone(),
            reducer: Box::new(machines_reducer()),
            pending_state: env.state.clone(),
            install: None,
            install_seed: env.state.clone().filter(|n| n.starts_with("install-")),
            clients: env.clients.clone(),
            navigator: env.toolbar.navigator(),
            frozen: loading,
            state,
            table,
            ld,
            tab_sync: castle_kit::list_detail::TabSync::new(),
            forms,
            term_ed,
            scroll: gpui::ScrollHandle::new(),
            focus: cx.focus_handle(),
            _subs: subs,
        };
        if loading {
            me.state.is_loading = true;
            cx.notify();
        } else {
            me.dispatch(Action::OnAppear, cx);
            me.dispatch(Action::ObserveTarget, cx);
        }
        me
    }

    pub(super) fn dispatch(&mut self, action: Action, cx: &mut Context<Self>) {
        if self.frozen
            && matches!(
                action,
                Action::Loaded(_)
                    | Action::OperationsUpdated(_)
                    | Action::UsageReceived(_)
                    | Action::DockerTargetLoaded(_)
                    | Action::DetailLoaded { .. }
                    | Action::LogsLoaded(_)
            )
        {
            return;
        }
        let effect = self.reducer.reduce(&mut self.state, action);
        self.runner
            .run_effect(effect, cx, |this, a, cx| this.dispatch(a, cx));
        self.after(cx);
    }

    /// What follows every action: the table and tab bar follow the state, a named state is applied once there is a list.
    pub(super) fn after(&mut self, cx: &mut Context<Self>) {
        let want = self.state.selection.clone();
        let have = self
            .table
            .read(cx)
            .selection()
            .single()
            .map(|k| k.to_string());
        if want != have {
            self.table.update(cx, |t, cx| match &want {
                Some(k) => t.select(&SharedString::from(k.clone()), cx),
                None => t.clear_selection(cx),
            });
        }
        let ix = DetailTab::ALL
            .iter()
            .position(|t| *t == self.state.tab)
            .unwrap_or(0);
        self.tab_sync.follow(&self.ld, ix, cx);
        self.forms.sync(&self.state, cx);
        if self.state.has_loaded && self.pending_state.is_some() {
            if let Some(name) = self.pending_state.take() {
                sample::apply(self, &name, cx);
            }
        }
        cx.notify();
    }

    fn on_table(&mut self, table: Entity<TableState>, ev: &TableEvent, cx: &mut Context<Self>) {
        match ev {
            TableEvent::SelectionChanged => {
                let key = table.read(cx).selection().single().map(|k| k.to_string());
                if key != self.state.selection {
                    self.dispatch(Action::Selected(key), cx);
                }
            }
            TableEvent::MenuPick { keys, index } => {
                let Some(name) = keys.first().map(|k| k.to_string()) else {
                    return;
                };
                let Some(m) = self.state.machine(&name).cloned() else {
                    return;
                };
                if let Some((_, action)) = menu_for(&m).into_iter().nth(*index) {
                    self.dispatch(action(&name), cx);
                }
            }
            _ => {}
        }
    }

    pub(super) fn dispatcher(&self, cx: &mut Context<Self>) -> Dispatch {
        let this = cx.entity();
        Rc::new(move |a, cx| this.update(cx, |v, cx| v.dispatch(a, cx)))
    }
}

type MenuAction = Box<dyn Fn(&str) -> Action>;

/// The context menu of a row (the same actions as the detail and toolbar; the index of a pick says which).
fn menu_for(m: &Machine) -> Vec<(&'static str, MenuAction)> {
    let mut v: Vec<(&'static str, MenuAction)> = vec![];
    let row = |a: RowAction| -> MenuAction {
        Box::new(move |n| Action::RowAction {
            name: n.to_string(),
            action: a,
        })
    };
    match m.status {
        MachineStatus::Running => {
            v.push(("Stop", row(RowAction::Stop)));
            v.push(("Restart", row(RowAction::Restart)));
        }
        MachineStatus::Stopped | MachineStatus::Error => v.push(("Start", row(RowAction::Start))),
        _ => {}
    }
    v.push(("Edit…", Box::new(|n| Action::EditTapped(n.to_string()))));
    if m.status == MachineStatus::Running {
        v.push((
            "Show Containers",
            Box::new(|n| Action::ShowContainersTapped(n.to_string())),
        ));
    }
    v.push(("Delete…", Box::new(|n| Action::DeleteTapped(n.to_string()))));
    v
}

/// What the list draws for one machine.
#[derive(Clone)]
struct RowData {
    name: String,
    facts: String,
    status: MachineStatus,
    busy: Option<words::Busy>,
    error: Option<String>,
    badges: Vec<(String, bool)>,
}

impl Clone for words::Busy {
    fn clone(&self) -> Self {
        words::Busy {
            word: self.word.clone(),
            line: self.line.clone(),
            fraction: self.fraction,
        }
    }
}

fn row_data(state: &MachinesState) -> Vec<RowData> {
    state
        .machines
        .iter()
        .map(|m| {
            let busy = words::busy(state, m);
            let mut badges = vec![];
            if busy.is_none() {
                let ctx = if m.name == "default" {
                    "colima".to_string()
                } else {
                    format!("colima-{}", m.name)
                };
                if state.docker_target.as_deref() == Some(ctx.as_str()) {
                    badges.push(("Docker".to_string(), true));
                }
                badges.push((words::engine_badge(m.vm_type).to_string(), false));
                if m.kubernetes {
                    badges.push(("K8s".to_string(), false));
                }
            }
            RowData {
                name: m.name.clone(),
                facts: words::facts(m),
                status: m.status,
                busy,
                error: state.row_errors.get(&m.name).cloned().or_else(|| {
                    (m.status == MachineStatus::Error).then(|| "Colima reports a problem…".into())
                }),
                badges,
            }
        })
        .collect()
}

impl Render for MachinesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let dispatch = self.dispatcher(cx);
        let s = self.state.clone();
        let page = if s.load_state_is_loading() {
            self.loading(cx)
        } else if let (true, Some(err)) = (s.colima_missing, s.error.as_ref()) {
            self.not_installed(err, &dispatch, window, cx)
        } else if let Some(err) = s.error.as_ref().filter(|_| s.machines.is_empty()) {
            self.failed(err, s.error_details_open, &dispatch, cx)
        } else if s.machines.is_empty() && s.creating.is_none() && s.job_rows().is_empty() {
            self.empty(&dispatch, window, cx)
        } else {
            self.list_and_detail(&dispatch, window, cx)
        };
        self.toolbar(&dispatch, window, cx);
        let toast = s.toast.clone().map(|t| {
            div()
                .absolute()
                .bottom(px(24.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(castle_kit::toast(t, &theme).test_id("machines-toast"))
        });
        let delete = s
            .delete
            .as_ref()
            .cloned()
            .map(|d| detail::delete_dialog(&d, &dispatch, window, cx));
        let kube = s
            .kube_notice
            .as_ref()
            .cloned()
            .map(|n| detail::kube_dialog(&n, &dispatch, window, cx));
        let question = s.question.as_ref().map(|q| {
            let id = match q {
                CreateQuestion::Stop(id) | CreateQuestion::DeleteAndTryAgain(id) => *id,
            };
            let name = s
                .jobs
                .state()
                .job(id)
                .map(|j| j.title())
                .unwrap_or_default();
            detail::question_dialog(q, &name, &dispatch, window, cx)
        });
        let sheet_el = sheet::host(self, &dispatch, window, cx);
        // A dialog that is not drawn gives the keyboard back to where it was.
        for (key, open) in [
            ("machines-delete-frame", delete.is_some()),
            ("machines-kube-frame", kube.is_some()),
            ("machines-sheet-frame", sheet_el.is_some()),
            ("machines-question-frame", question.is_some()),
        ] {
            if !open {
                castle_kit::sheet_host::modal_closed(key, window, cx);
            }
        }
        let d2 = dispatch.clone();
        div()
            .id("machines-page")
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(theme.color(&color::PAGE))
            .track_focus(&self.focus)
            .on_key_down(move |ev, _, cx| {
                let m = ev.keystroke.modifiers;
                if (m.platform || m.control) && ev.keystroke.key == "n" {
                    d2(Action::NewTapped, cx);
                    cx.stop_propagation();
                }
            })
            .child(div().flex_1().min_h_0().child(page))
            .children(toast)
            .children(delete)
            .children(kube)
            .children(sheet_el)
            .children(question)
            .test_id("page.machines")
            .text("Machines")
    }
}

impl MachinesView {
    fn toolbar(&mut self, dispatch: &Dispatch, window: &mut Window, cx: &mut Context<Self>) {
        let s = &self.state;
        let d = dispatch.clone();
        let d2 = dispatch.clone();
        let installing = self.install.clone();
        let subtitle = if s.colima_missing {
            installing
                .as_ref()
                .map(|v| v.read(cx).subtitle())
                .unwrap_or_else(|| "Colima is not installed".to_string())
        } else if s.error.is_some() && s.machines.is_empty() {
            "Cannot read the machines".to_string()
        } else if s.load_state_is_loading() {
            "Loading machines".to_string()
        } else {
            s.subtitle()
        };
        let mut bar = ToolbarSpec::new().list_item(ToolbarItem::icon(
            "refresh",
            "refresh-cw",
            "Refresh",
            move |_, _, cx| d(Action::RetryTapped, cx),
        ));
        // Without Colima there is nothing to create a machine with: the install page's last step is Create a Machine…
        if !s.colima_missing {
            bar = bar.lead_item(ToolbarItem::icon(
                "new",
                "plus",
                "New Machine",
                move |_, _, cx| d2(Action::NewTapped, cx),
            ));
        }
        if let Some(m) = s
            .selected()
            .filter(|_| s.creating.as_deref() != Some(s.selection.as_deref().unwrap_or("")))
        {
            let tabs: Vec<KitTab> = DetailTab::ALL
                .iter()
                .map(|t| KitTab::new(t.id(), t.title()))
                .collect();
            let ld = self.ld.clone();
            // A narrow window (the 900 pt minimum) has no room for the tabs beside the toolbar's buttons: they go over the detail
            // instead, whole (r07 M1).
            if !tabs_in_pane(window) {
                bar = bar.tabs(
                    "machines-tabs",
                    castle_kit::list_detail::tab_bar_width(tabs.len()),
                    move |window, cx| tab_bar("machines", &ld, &tabs, window, cx),
                );
            }
            let name = m.name.clone();
            let busy = words::busy(s, m).is_some();
            let (d3, d4) = (dispatch.clone(), dispatch.clone());
            let n3 = name.clone();
            bar = bar.tail_item(
                ToolbarItem::icon(
                    "restart",
                    // Swift `MachinesView.lifecycleButtons`: `arrow.clockwise.circle`.
                    "rotate-cw:arrow.clockwise.circle",
                    format!("Restart {name}"),
                    move |_, _, cx| {
                        d3(
                            Action::RowAction {
                                name: n3.clone(),
                                action: RowAction::Restart,
                            },
                            cx,
                        )
                    },
                )
                .enabled(m.status == MachineStatus::Running && !busy),
            );
            let running = m.status == MachineStatus::Running;
            let n4 = name.clone();
            bar = bar.tail_item(
                if running {
                    ToolbarItem::icon(
                        "stop",
                        "stop-fill",
                        format!("Stop {name}"),
                        move |_, _, cx| {
                            d4(
                                Action::RowAction {
                                    name: n4.clone(),
                                    action: RowAction::Stop,
                                },
                                cx,
                            )
                        },
                    )
                } else {
                    ToolbarItem::icon(
                        "start",
                        "play-fill",
                        format!("Start {name}"),
                        move |_, _, cx| {
                            d4(
                                Action::RowAction {
                                    name: n4.clone(),
                                    action: RowAction::Start,
                                },
                                cx,
                            )
                        },
                    )
                }
                .enabled(
                    !busy && !matches!(m.status, MachineStatus::Starting | MachineStatus::Stopping),
                ),
            );
        }
        self.toolbar_slots.set_toolbar("machines", bar, cx);
        self.toolbar_slots.set_subtitle(Some(subtitle), cx);
    }

    fn loading(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(metrics::S12))
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT2))
                    .child("Loading machines"),
            )
            .child(
                div()
                    .w(px(160.0))
                    .child(castle_kit::charts::indeterminate_meter(
                        "machines-loading-bar",
                        4.0,
                        &theme,
                    )),
            )
            .test_id("machines-loading")
            .text("Loading machines")
            .into_any_element()
    }

    fn failed(
        &mut self,
        err: &DeskError,
        details_open: bool,
        dispatch: &Dispatch,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (d, d2) = (dispatch.clone(), dispatch.clone());
        let msg = if err.message.is_empty() {
            "Colima did not answer. Try again in a moment.".to_string()
        } else {
            err.message.clone()
        };
        centered(
            &theme,
            tile(&theme, "triangle-alert", true),
            "Machines cannot be read",
            Some(msg.clone()),
            vec![
                Button::new("machines-retry", ButtonRole::Primary)
                    .size(ButtonSize::Regular)
                    .label("Try Again")
                    .on_click(move |_, _, cx| d(Action::RetryTapped, cx))
                    .test_id("machines-retry")
                    .text("Try Again")
                    .into_any_element(),
                // Swift has Try Again and Details; Details says more under the sentence.
                Button::new("machines-error-details", ButtonRole::Secondary)
                    .size(ButtonSize::Regular)
                    .label("Details")
                    .on_click(move |_, _, cx| d2(Action::ErrorDetailsTapped, cx))
                    .test_id("machines-error-details")
                    .text("Details")
                    .into_any_element(),
            ],
            details_open.then(|| {
                err.recovery
                    .clone()
                    .unwrap_or_else(|| "Run colima list in a terminal for the full output.".into())
            }),
        )
        .test_id("machines-error")
        .text(msg)
        .into_any_element()
    }

    fn empty(
        &mut self,
        dispatch: &Dispatch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (d1, d2) = (dispatch.clone(), dispatch.clone());
        let lines = vec![
            Button::new("machines-customize", ButtonRole::Secondary)
                .label("Customize…")
                .on_click(move |_, _, cx| d1(Action::NewTapped, cx))
                .build(window, cx)
                .test_id("machines-customize")
                .text("Customize…")
                .into_any_element(),
            Button::new("machines-create-default", ButtonRole::Primary)
                .label("Create Default Machine")
                .on_click(move |_, _, cx| d2(Action::NewTapped, cx))
                .build(window, cx)
                .test_id("machines-create-default")
                .text("Create Default Machine")
                .into_any_element(),
        ];
        let host = if self.state.mac_engines {
            "Mac"
        } else {
            "computer"
        };
        centered(
            &theme,
            tile(&theme, "server", false),
            "No machines yet",
            Some(format!(
                "Colima runs Docker inside a small Linux machine on your {host}. The machine has a name, each machine has its own containers, and docker works only while it runs."
            )),
            lines,
            Some("2 CPUs · 4 GB memory limit · 100 GB disk limit\nabout 300 MB to download, 1 to 5 minutes".into()),
        )
        .test_id("machines-empty")
        .text("No machines yet")
        .into_any_element()
    }

    /// Colima is not there (install-S01): the install page, with the plan for this computer (spec `spec-install-colima.md`).
    fn not_installed(
        &mut self,
        _err: &DeskError,
        _dispatch: &Dispatch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.install.is_none() {
            let (clients, navigator, seed) = (
                self.clients.clone(),
                self.navigator.clone(),
                self.install_seed.clone(),
            );
            let view = cx.new(|cx| {
                crate::install::InstallView::new(clients, Some(navigator), None, seed, window, cx)
            });
            self._subs.push(cx.subscribe(
                &view,
                |this, _, ev: &crate::install::InstallViewEvent, cx| match ev {
                    crate::install::InstallViewEvent::Installed => {}
                    // The page's subtitle follows the install ("installing Colima").
                    crate::install::InstallViewEvent::Changed => cx.notify(),
                    // Colima is there: read the machines again, then the New Machine sheet.
                    crate::install::InstallViewEvent::CreateMachine => {
                        this.install = None;
                        this.dispatch(Action::RetryTapped, cx);
                        this.dispatch(Action::NewTapped, cx);
                    }
                },
            ));
            self.install = Some(view);
        }
        let view = self.install.clone().expect("the install view");
        div()
            .size_full()
            .child(view)
            .test_id("machines-not-installed")
            .text("What Colima Desk needs")
            .into_any_element()
    }

    fn list_and_detail(
        &mut self,
        dispatch: &Dispatch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rows = row_data(&self.state);
        let keys: Vec<TableRow> = rows.iter().map(|r| TableRow::new(r.name.clone())).collect();
        let data: Rc<Vec<RowData>> = Rc::new(rows);
        let by_name: Rc<std::collections::HashMap<String, usize>> = Rc::new(
            data.iter()
                .enumerate()
                .map(|(i, r)| (r.name.clone(), i))
                .collect(),
        );
        let machines = Rc::new(self.state.machines.clone());
        self.table.update(cx, |t, cx| t.rows_changed(&keys, cx));
        let table = Table::new("machines", &self.table)
            .columns([Column::new("machine", "Machine").grow().sortable(false)])
            .rows(keys)
            .header(false)
            .row_height(56.0)
            .cell(move |key, _, _, cx| {
                let Some(&i) = by_name.get(key) else {
                    return div().into_any_element();
                };
                row_cell(&data[i], cx)
            })
            .context_menu(move |keys, _| {
                let Some(m) = keys
                    .first()
                    .and_then(|k| machines.iter().find(|m| m.name == k.as_ref()))
                else {
                    return vec![];
                };
                menu_for(m)
                    .into_iter()
                    .map(|(label, _)| {
                        let r = MenuRow::new(label);
                        if label.starts_with("Delete") {
                            r.danger(true).group(None)
                        } else {
                            r
                        }
                    })
                    .collect()
            });
        let detail = if self.state.selected().is_some() || self.state.creating.is_some() {
            Some(detail::detail(self, dispatch, window, cx))
        } else {
            None
        };
        let tabs: Vec<KitTab> = DetailTab::ALL
            .iter()
            .map(|t| KitTab::new(t.id(), t.title()))
            .collect();
        // A failed create or edit, and a create whose machine is not in the list yet, are rows above the machines.
        let (d1, d2, d3, d4) = (
            dispatch.clone(),
            dispatch.clone(),
            dispatch.clone(),
            dispatch.clone(),
        );
        let actions = crate::job_row::JobRowActions {
            retry: Rc::new(move |id, _, cx| d1(Action::RetryJobTapped(id), cx)),
            edit: Rc::new(move |id, _, cx| d2(Action::EditJobTapped(id), cx)),
            cancel: Rc::new(move |_, _, cx| d3(Action::StopCreatingTapped, cx)),
            dismiss: Rc::new(move |id, _, cx| d4(Action::DismissJobTapped(id), cx)),
        };
        let jobs =
            crate::job_row::job_rows("machines", &self.state.job_rows(), &actions, window, cx);
        let list = div()
            .size_full()
            .flex()
            .flex_col()
            .children(jobs)
            .child(div().flex_1().min_h_0().child(table));
        ListDetail::new("machines", &self.ld)
            .list(list)
            .detail(detail)
            .tabs(tabs)
            .tabs_in_pane(tabs_in_pane(window))
            .into_any_element()
    }
}

/// Below this window width the detail's tabs stand over the detail, not in the toolbar row (r07 M1).
const NARROW_WINDOW: f32 = 1100.0;

fn tabs_in_pane(window: &Window) -> bool {
    window.viewport_size().width < gpui::px(NARROW_WINDOW)
}

/// The page-level frame of an empty state: the tile, the title, the words, buttons and a small line.
fn centered(
    theme: &castle_kit::Theme,
    art: AnyElement,
    title: &str,
    message: Option<String>,
    buttons: Vec<AnyElement>,
    small: Option<String>,
) -> gpui::Div {
    let mut col = div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(metrics::S12))
        .child(art)
        .child(
            text_style(div(), TextStyle::Title)
                .text_color(theme.color(&color::TEXT))
                .child(title.to_string()),
        );
    if let Some(m) = message {
        col = col.child(
            text_style(div(), TextStyle::Body)
                .max_w(px(470.0))
                .text_center()
                .text_color(theme.color(&color::TEXT2))
                .child(m),
        );
    }
    if !buttons.is_empty() {
        col = col.child(
            div()
                .flex()
                .flex_row()
                .gap(px(metrics::S12))
                .children(buttons),
        );
    }
    if let Some(s) = small {
        col = col.child(
            text_style(div(), TextStyle::Caption)
                .max_w(px(470.0))
                .text_center()
                .text_color(theme.color(&color::TEXT2))
                .child(s),
        );
    }
    col
}

/// The rounded tile with a glyph (the empty and error pages).
fn tile(theme: &castle_kit::Theme, glyph: &'static str, warn: bool) -> AnyElement {
    let (bg, ink) = if warn {
        (
            theme.color(&color::ORANGE_BG),
            theme.color(&color::ORANGE_INK),
        )
    } else {
        (theme.color(&color::FILL), theme.color(&color::TEXT2))
    };
    div()
        .size(px(metrics::size::EMPTY_TILE + 12.0))
        .rounded(px(metrics::tile_radius(56.0)))
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        // Swift `MachinesView.emptyPage` (`server.rack`) and `ErrorScreen` (`exclamationmark.triangle`): 28 regular.
        .child(
            castle_kit::icon(glyph, 28.0, ink)
                .point(28.0)
                .weight(castle_kit::symbols::Weight::Regular),
        )
        .into_any_element()
}

/// One row of the list: the tile, the name over its line, the badges and the status (or the busy word) and, while busy, its bar.
fn row_cell(r: &RowData, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let warn = r.error.is_some();
    let line_ink = if warn {
        &color::ORANGE_INK
    } else {
        &color::TEXT2
    };
    let line = match (&r.error, &r.busy) {
        (Some(e), _) => e.clone(),
        (None, Some(b)) => b.line.clone(),
        _ => r.facts.clone(),
    };
    let (shape, word) = match &r.busy {
        Some(b) => (castle_kit::StatusShape::Arc, b.word.clone()),
        None => (
            words::status_shape(r.status),
            words::status_word(r.status).to_string(),
        ),
    };
    let mut right = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .flex_none();
    for (text, docker) in &r.badges {
        let tone = if *docker { Tone::Green } else { Tone::Gray };
        right = right.child(if *docker {
            // Swift: `Label("Docker", systemImage: "apple.terminal")`; Linux has no symbols and draws the word alone.
            castle_kit::text_badge_with_symbol(text, "terminal:apple.terminal", tone, false, &theme)
        } else {
            castle_kit::text_badge(text, tone, false, &theme)
        });
    }
    right = right.child(
        castle_kit::status_view(
            shape,
            &word,
            StatusSize::Row,
            true,
            false,
            1.0,
            format!("machines-status-{}", r.name),
            &theme,
        )
        .test_id(format!("machines-row-{}-state", r.name))
        .text(word.clone()),
    );
    let mut cell = div()
        .relative()
        .size_full()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(
            div()
                .size(px(32.0))
                .flex_none()
                .rounded(px(8.0))
                .bg(theme.color(&color::FILL))
                .flex()
                .items_center()
                .justify_center()
                // Swift `ListRow`: the symbol at callout 15 regular.
                .child(
                    castle_kit::icon("server", 18.0, theme.color(&color::TEXT2))
                        .point(15.0)
                        .weight(castle_kit::symbols::Weight::Regular),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    text_style(div(), TextStyle::BodyMedium)
                        .text_color(theme.color(&color::TEXT))
                        .truncate()
                        .child(r.name.clone()),
                )
                .child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(line_ink))
                        .truncate()
                        .child(line),
                ),
        )
        .child(right);
    if let Some(b) = &r.busy {
        let f = b.fraction.unwrap_or(0.1).clamp(0.0, 1.0);
        cell = cell.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(2.0))
                .child(castle_kit::charts::meter(f, 4.0, &theme)),
        );
    }
    cell.test_id(format!("machines-row-{}-cell", r.name))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::{Machine, MachineStatus};

    fn labels(status: MachineStatus) -> Vec<&'static str> {
        let m = Machine::new("default", status);
        menu_for(&m).into_iter().map(|(l, _)| l).collect()
    }

    #[test]
    fn machines_s37_context_menu_by_state() {
        assert_eq!(
            labels(MachineStatus::Running),
            ["Stop", "Restart", "Edit…", "Show Containers", "Delete…"]
        );
        assert_eq!(
            labels(MachineStatus::Stopped),
            ["Start", "Edit…", "Delete…"]
        );
    }
}
