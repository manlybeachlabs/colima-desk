// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Kubernetes page view, shared by Pods and Services: one `KubeState` and its reducer (`desk_state::kube`), the effects carried out
//! by an `EffectRunner`, the toolbar, the list and the detail, the menus, the delete and Turn On questions and the toast.
//! The view reads state and sends actions; it holds no copy of the data. The tick is the view's timer (a picture does not wait for it).

use super::{detail, rows, states};
use crate::{runtime::EffectRunner, PageEnv, PageId};
use castle_kit::{
    compact_menu::{compact_menu, CompactItem},
    keep_menu,
    list_detail::{tab_bar, DetailTab, ListDetail, ListDetailEvent, ListDetailState},
    popover::{CloseCause, Popover},
    sheet::{Sheet, SheetButton, SheetRole, SheetWidth},
    sheet_host,
    table::{TableEvent, TableState},
    test_id::TestIdExt as _,
    toast::toast,
    toolbar::{ToolbarItem, ToolbarSpec},
    Button, ButtonRole, ButtonSize, ThemeExt as _,
};
use castle_tokens::{color, metrics};
use desk_state::kube::{
    reducer, AlertAction, ClusterState, KubeAction, KubeState, Load, Problem, Section, TurnOn,
};
use desk_state::{AlertState, ButtonRole as AlertRole, Effect, PresentationAction, Reducer};
use gpui::{
    div, prelude::*, px, AnyView, App, Context, Entity, IntoElement, ScrollHandle, SharedString,
    Window,
};
use std::rc::Rc;

/// The menus of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    Namespace,
    Sort,
}

/// What a named state (`--state`) draws instead of what the world says.
#[derive(Clone, Debug, PartialEq)]
pub enum Fixed {
    EngineOff(states::EngineOff),
    Loading,
}

pub struct KubePage {
    pub(crate) state: KubeState,
    reducer: Box<dyn Reducer<State = KubeState, Action = KubeAction>>,
    runner: EffectRunner<KubeAction>,
    toolbar: crate::shell::ToolbarSlots,
    pub(crate) table: Entity<TableState>,
    list_detail: Entity<ListDetailState>,
    tab_sync: castle_kit::list_detail::TabSync,
    pub(crate) log_scroll: ScrollHandle,
    pub(crate) details_open: bool,
    menu: Option<MenuKind>,
    fixed: Option<Fixed>,
    script: Option<String>,
    synced_logs: usize,
    /// A named state of Turn On shows the step before the download.
    pub(crate) starting_only: bool,
}

pub fn view(section: Section, env: &PageEnv, _window: &mut Window, cx: &mut App) -> AnyView {
    let env = env.clone();
    cx.new(|cx| KubePage::new(section, &env, cx)).into()
}

impl KubePage {
    /// Whether a command of the Container menu (Show Pod Logs, Delete Pod, Open Pod Terminal) can act: Pods is on show with a pod
    /// selected (`kubernetes-*` of the Swift app: the same test as its reducer's).
    pub(crate) fn menu_enabled(&self, command: crate::shell::page_menu::PageCommand) -> bool {
        use crate::shell::page_menu::PageCommand as C;
        matches!(command, C::ShowPodLogs | C::DeletePod | C::OpenPodTerminal)
            && self.fixed.is_none()
            && self.state.section == Section::Pods
            && self.state.pod_detail().is_some()
    }

    pub(crate) fn menu_run(
        &mut self,
        command: crate::shell::page_menu::PageCommand,
        cx: &mut Context<Self>,
    ) {
        use crate::shell::page_menu::PageCommand as C;
        let id = match command {
            C::ShowPodLogs => "kubernetes-logs",
            C::DeletePod => "kubernetes-delete",
            C::OpenPodTerminal => "kubernetes-terminal",
            _ => return,
        };
        self.dispatch(KubeAction::MenuCommand(id.into()), cx);
    }

    fn new(section: Section, env: &PageEnv, cx: &mut Context<Self>) -> Self {
        let target = env.target_handle.clone();
        let table = cx.new(TableState::new);
        let list_detail = cx.new(ListDetailState::new);
        let focus = table.read(cx).focus_handle().clone();
        list_detail.update(cx, |s, _| s.set_list_focus(focus));
        cx.subscribe(&table, |this, _, ev: &TableEvent, cx| {
            this.table_event(ev, cx)
        })
        .detach();
        cx.subscribe(&list_detail, |this, _, _: &ListDetailEvent, cx| {
            let have = desk_state::kube::PodTab::ALL
                .iter()
                .position(|t| *t == this.state.pod_tab)
                .unwrap_or(0);
            if let Some(ix) = this.tab_sync.heard(&this.list_detail, have, cx) {
                if let Some(tab) = desk_state::kube::PodTab::ALL.get(ix) {
                    this.dispatch(KubeAction::SetPodTab(*tab), cx);
                }
            }
        })
        .detach();
        let mut page = Self {
            state: KubeState::new(target, section),
            reducer: Box::new(reducer()),
            runner: EffectRunner::with_deps(
                desk_state::Deps::live(env.clients.clone())
                    .with_navigator(env.toolbar.navigator())
                    .with_clock(std::sync::Arc::new(GpuiClock(
                        cx.background_executor().clone(),
                    ))),
            ),
            toolbar: env.toolbar.clone(),
            table,
            list_detail,
            tab_sync: castle_kit::list_detail::TabSync::new(),
            log_scroll: ScrollHandle::new(),
            details_open: false,
            menu: None,
            fixed: None,
            script: env.state.clone(),
            synced_logs: 0,
            starting_only: false,
        };
        page.fix_state(env.state.as_deref());
        page.dispatch(KubeAction::OnAppear, cx);
        page
    }

    /// The states that show a fixed screen, whatever the world says.
    fn fix_state(&mut self, name: Option<&str>) {
        use states::EngineOff as E;
        self.fixed = match name {
            Some("loading") => Some(Fixed::Loading),
            Some("engine-off.stopped") => Some(Fixed::EngineOff(E::Stopped {
                machine: "default".into(),
                other_running: None,
            })),
            Some("engine-off.stopped-other") => Some(Fixed::EngineOff(E::Stopped {
                machine: "default".into(),
                other_running: Some("work".into()),
            })),
            Some("engine-off.starting") => Some(Fixed::EngineOff(E::Starting {
                machine: "default".into(),
                step: "Starting Docker…".into(),
                elapsed: "0:12".into(),
            })),
            Some("engine-off.restarting-kubernetes") => Some(Fixed::EngineOff(E::Restarting {
                machine: "default".into(),
                step: "Downloading Kubernetes · 42 of about 240 MB".into(),
                elapsed: "0:38".into(),
            })),
            Some("engine-off.none") => Some(Fixed::EngineOff(E::NoMachine)),
            Some("engine-off.no-colima") => Some(Fixed::EngineOff(E::NoColima)),
            Some("engine-off.failed") => Some(Fixed::EngineOff(E::Failed {
                machine: "default".into(),
                message: "The virtual machine could not start: not enough free disk space".into(),
            })),
            _ => None,
        };
    }

    pub(crate) fn dispatch(&mut self, action: KubeAction, cx: &mut Context<Self>) {
        let effect: Effect<KubeAction> = self.reducer.reduce(&mut self.state, action);
        self.runner
            .run_effect(effect, cx, |this, action, cx| this.dispatch(action, cx));
        // A named state runs once the first answer is in, whatever it was (a list, Kubernetes off, an error).
        let settled = (!matches!(self.state.load, Load::Idle | Load::Loading)
            && self.state.cluster().is_some())
            || matches!(self.state.cluster, ClusterState::NoCluster { .. })
            || matches!(self.state.load, Load::Failed(_))
            || self.state.target.get().is_none();
        if settled {
            if let Some(name) = self.script.take() {
                self.run_script(&name, cx);
            }
        }
        self.sync(cx);
        cx.notify();
    }

    /// Brings the table's selection and the tab bar in line with the state (the reducer is the truth).
    fn sync(&mut self, cx: &mut Context<Self>) {
        let wanted = match self.state.section {
            Section::Pods => self.state.selected_pod.clone(),
            Section::Services => self.state.selected_service.clone(),
        };
        let current = self.table.read(cx).selection().single().cloned();
        if current.as_ref().map(|k| k.as_ref()) != wanted.as_deref() {
            self.table.update(cx, |t, cx| match &wanted {
                Some(key) => t.select(&SharedString::from(key.clone()), cx),
                None => t.clear_selection(cx),
            });
        }
        let shown = self.state.inactive_shown();
        let collapsed = self.table.read(cx).is_collapsed(rows::FINISHED);
        if collapsed == shown {
            self.table
                .update(cx, |t, cx| t.set_collapsed(rows::FINISHED, !shown, cx));
        }
        let tab = desk_state::kube::PodTab::ALL
            .iter()
            .position(|t| *t == self.state.pod_tab)
            .unwrap_or(0);
        self.tab_sync.follow(&self.list_detail, tab, cx);
        let lines = self.state.logs.as_ref().map(|l| l.lines.len()).unwrap_or(0);
        if lines != self.synced_logs {
            self.synced_logs = lines;
            self.log_scroll.scroll_to_bottom();
        }
    }

    fn table_event(&mut self, ev: &TableEvent, cx: &mut Context<Self>) {
        match ev {
            TableEvent::SelectionChanged => {
                let key = self
                    .table
                    .read(cx)
                    .selection()
                    .single()
                    .map(|k| k.to_string());
                let (current, section) = match self.state.section {
                    Section::Pods => (self.state.selected_pod.clone(), Section::Pods),
                    Section::Services => (self.state.selected_service.clone(), Section::Services),
                };
                if key != current {
                    let action = match section {
                        Section::Pods => KubeAction::SelectPod(key),
                        Section::Services => KubeAction::SelectService(key),
                    };
                    self.dispatch(action, cx);
                }
            }
            TableEvent::GroupToggled { group, collapsed }
                if group.as_ref() == rows::FINISHED
                    && *collapsed == self.state.inactive_shown() =>
            {
                self.dispatch(KubeAction::InactiveFoldToggled, cx);
            }
            _ => {}
        }
    }

    /// A named state: what to do once the lists have come (open a pod, a tab, a question), or what to fake.
    fn run_script(&mut self, name: &str, cx: &mut Context<Self>) {
        use desk_state::kube::{PodFilter, PodSort, PodStats, PodTab, Stage};
        let pod = |s: &KubeState, f: &dyn Fn(&desk_model::Pod) -> bool| {
            s.pods.iter().find(|p| f(p)).map(|p| p.id())
        };
        let first_running = pod(&self.state, &|p| {
            p.phase == "Running" && p.restarts == 0 && p.name.starts_with("web")
        })
        .or_else(|| pod(&self.state, &|p| p.phase == "Running"));
        let crashing = pod(&self.state, &|p| p.restarts > 0);
        let pending = pod(&self.state, &|p| p.phase != "Running");
        let finished = pod(&self.state, &|p| desk_state::kube::is_finished(p));
        match name {
            "pod-selected" => self.dispatch(KubeAction::SelectPod(first_running), cx),
            "pod-crashing" => self.dispatch(KubeAction::SelectPod(crashing), cx),
            "pod-logs" => {
                self.dispatch(KubeAction::SelectPod(first_running), cx);
                self.dispatch(KubeAction::SetPodTab(PodTab::Logs), cx);
            }
            "pod-terminal" => {
                self.dispatch(KubeAction::SelectPod(first_running), cx);
                self.dispatch(KubeAction::SetPodTab(PodTab::Terminal), cx);
            }
            "pod-terminal-not-running" => {
                self.dispatch(KubeAction::SelectPod(finished.or(pending)), cx);
                self.dispatch(KubeAction::SetPodTab(PodTab::Terminal), cx);
            }
            "pod-stats" | "pod-stats-no-metrics" | "pod-stats-not-yet" => {
                self.dispatch(KubeAction::SelectPod(first_running), cx);
                self.dispatch(KubeAction::SetPodTab(PodTab::Stats), cx);
                if name != "pod-stats" {
                    let stats = if name == "pod-stats-no-metrics" {
                        PodStats::NoMetricsServer
                    } else {
                        PodStats::NotYet
                    };
                    self.dispatch(KubeAction::Stage(Stage::PodStats(stats)), cx);
                }
            }
            "delete-confirm" => {
                self.dispatch(KubeAction::SelectPod(first_running), cx);
                self.dispatch(KubeAction::DeleteTapped, cx);
            }
            "namespace-filtered" | "services-filtered" => {
                self.dispatch(KubeAction::SetNamespace(Some("default".into())), cx)
            }
            "namespace-menu" => self.menu = Some(MenuKind::Namespace),
            "sort-menu" => self.menu = Some(MenuKind::Sort),
            "sort-age" => {
                self.dispatch(KubeAction::SetPodSort(PodSort::Age), cx);
                self.menu = Some(MenuKind::Sort);
            }
            "sort-status-running" => {
                self.dispatch(KubeAction::SetPodSort(PodSort::Status), cx);
                self.dispatch(KubeAction::SetPodFilter(PodFilter::Running), cx);
                self.menu = Some(MenuKind::Sort);
            }
            "filter-running-empty" => {
                let pods = self
                    .state
                    .pods
                    .iter()
                    .filter(|p| p.phase != "Running")
                    .cloned()
                    .collect();
                self.dispatch(KubeAction::Stage(Stage::Pods(pods)), cx);
                self.dispatch(KubeAction::SetPodFilter(PodFilter::Running), cx);
            }
            "pods-finished-open" => self.dispatch(KubeAction::InactiveFoldToggled, cx),
            "toast" => self.dispatch(
                KubeAction::Stage(Stage::Toast("Deleted pod web-7d4b9c8f6d-2xkqj".into())),
                cx,
            ),
            "empty-pods" => self.dispatch(KubeAction::Stage(Stage::Pods(vec![])), cx),
            "empty-services" => self.dispatch(KubeAction::Stage(Stage::Services(vec![])), cx),
            "long-names" => {
                let mut pods = self.state.pods.clone();
                for p in &mut pods {
                    p.name = format!(
                        "{}-a-very-long-generated-pod-name-from-a-deployment",
                        p.name
                    );
                }
                let mut services = self.state.services.clone();
                for s in &mut services {
                    s.name = format!("{}-a-very-long-service-name-from-a-chart", s.name);
                }
                self.dispatch(KubeAction::Stage(Stage::Pods(pods)), cx);
                self.dispatch(KubeAction::Stage(Stage::Services(services)), cx);
            }
            "many-rows" => {
                let mut pods = self.state.pods.clone();
                let base = pods.clone();
                for i in 0..3 {
                    for p in &base {
                        let mut q = p.clone();
                        q.name = format!("{}-{i}", p.name);
                        pods.push(q);
                    }
                }
                let mut services = self.state.services.clone();
                let base = services.clone();
                for i in 0..4 {
                    for s in &base {
                        let mut q = s.clone();
                        q.name = format!("{}-{i}", s.name);
                        services.push(q);
                    }
                }
                self.dispatch(KubeAction::Stage(Stage::Pods(pods)), cx);
                self.dispatch(KubeAction::Stage(Stage::Services(services)), cx);
            }
            "turn-on-confirm" => self.dispatch(KubeAction::TurnOnTapped, cx),
            "turn-off-confirm" => self.dispatch(KubeAction::TurnOffTapped, cx),
            "turn-on-progress" | "turn-on-downloading" => {
                self.starting_only = name == "turn-on-progress";
                self.dispatch(KubeAction::Stage(Stage::TurnOn(TurnOn::Running)), cx)
            }
            "turn-on-failed" => self.dispatch(
                KubeAction::Stage(Stage::TurnOn(TurnOn::Failed(
                    "Colima could not start Kubernetes".into(),
                ))),
                cx,
            ),
            "service-selected" => {
                self.dispatch(KubeAction::SelectService(Some("default/web".into())), cx)
            }
            "service-no-selector" => self.dispatch(
                KubeAction::SelectService(Some("default/kubernetes".into())),
                cx,
            ),
            "service-open-failed" => {
                self.dispatch(KubeAction::SelectService(Some("default/web".into())), cx);
                self.dispatch(KubeAction::Stage(Stage::Opening("default/web".into())), cx);
                self.dispatch(
                    KubeAction::Forwarded(Err(desk_model::DeskError::new(
                        desk_model::ErrorCode::CommandFailed,
                        "error: cannot attach: Service is defined without a selector",
                    ))),
                    cx,
                );
                self.details_open = true;
            }
            "error" => {
                let failed = Load::Failed(desk_model::DeskError::new(
                    desk_model::ErrorCode::CommandFailed,
                    "The cluster did not return its pods",
                ));
                self.dispatch(KubeAction::Stage(Stage::Load(failed)), cx);
            }
            "expired-token" | "no-kubectl" | "unreachable" => {
                let (code, message) = match name {
                    "expired-token" => (
                        desk_model::ErrorCode::KubeAuthExpired,
                        "The credentials have expired",
                    ),
                    "no-kubectl" => (
                        desk_model::ErrorCode::KubectlMissing,
                        "kubectl was not found",
                    ),
                    _ => (
                        desk_model::ErrorCode::HostUnreachable,
                        "Connection timed out after 10 s",
                    ),
                };
                let failed = Load::Failed(desk_model::DeskError::new(code, message));
                self.dispatch(KubeAction::Stage(Stage::Load(failed)), cx);
            }
            "no-cluster" => {
                let none = ClusterState::NoCluster {
                    target_name: "prod-1".into(),
                };
                self.dispatch(KubeAction::Stage(Stage::Cluster(none)), cx);
            }
            _ => {}
        }
    }

    // ---- the menus --------------------------------------------------------------------------------------------------------------

    fn menu_items(&self, kind: MenuKind) -> Vec<CompactItem> {
        use desk_state::kube::{PodFilter, PodSort};
        match kind {
            MenuKind::Namespace => {
                let mut items = vec![
                    CompactItem::new("All namespaces").checked(self.state.namespace.is_none())
                ];
                for (i, ns) in self.state.namespaces.iter().enumerate() {
                    items.push(
                        CompactItem::new(ns.clone())
                            .checked(self.state.namespace.as_deref() == Some(ns.as_str()))
                            .separator_before(i == 0),
                    );
                }
                items
            }
            MenuKind::Sort => {
                let mut items = vec![CompactItem::new("Sort By").disabled(true)];
                for sort in PodSort::ALL {
                    items.push(CompactItem::new(sort.title()).checked(self.state.pod_sort == sort));
                }
                items.push(
                    CompactItem::new("Show")
                        .disabled(true)
                        .separator_before(true),
                );
                for filter in PodFilter::ALL {
                    items.push(
                        CompactItem::new(filter.title()).checked(self.state.pod_filter == filter),
                    );
                }
                items
            }
        }
    }

    fn pick(&mut self, kind: MenuKind, row: usize, cx: &mut Context<Self>) {
        use desk_state::kube::{PodFilter, PodSort};
        self.menu = None;
        match kind {
            MenuKind::Namespace => {
                let ns = if row == 0 {
                    None
                } else {
                    self.state.namespaces.get(row - 1).cloned()
                };
                self.dispatch(KubeAction::SetNamespace(ns), cx);
            }
            MenuKind::Sort => match row {
                1..=3 => self.dispatch(KubeAction::SetPodSort(PodSort::ALL[row - 1]), cx),
                5..=6 => self.dispatch(KubeAction::SetPodFilter(PodFilter::ALL[row - 5]), cx),
                _ => self.menu = Some(kind),
            },
        }
        cx.notify();
    }

    fn menu_popover(
        &mut self,
        kind: MenuKind,
        id: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let theme = cx.theme();
        let open = self.menu == Some(kind);
        let held = keep_menu(
            SharedString::from(format!("{id}-held")),
            open.then(|| self.menu_items(kind)),
            window,
            cx,
        );
        let (items, _) = held?;
        let this = cx.entity();
        let (p1, p3) = (this.clone(), this);
        // The kit's menu is the keyboard's: the popover puts the keyboard on its rows, Down and Up walk them, Return picks, Escape closes.
        let menu = compact_menu(
            SharedString::from(format!("{id}-menu")),
            &items,
            None,
            &theme,
            Rc::new(move |row, _, cx| {
                p1.update(cx, |p, cx| p.pick(kind, row, cx));
            }),
            Rc::new(|_, _, _| {}),
            window,
            cx,
        );
        Popover::new(SharedString::from(format!("{id}-pop")), open)
            .on_close(move |_: CloseCause, _, cx| {
                p3.update(cx, |p, cx| {
                    p.menu = None;
                    cx.notify();
                });
            })
            .content(menu)
            .build(&theme, window, cx)
    }
}

impl Drop for KubePage {
    fn drop(&mut self) {
        self.runner.cancel_all();
    }
}

fn alert_sheet(alert: &AlertState<AlertAction>, this: &Entity<KubePage>, delete: bool) -> Sheet {
    let id = if delete {
        "pods.delete-dialog"
    } else {
        "pods.turn-dialog"
    };
    let mut buttons = vec![];
    for b in &alert.buttons {
        let role = match b.role {
            AlertRole::Cancel => SheetRole::Cancel,
            AlertRole::Destructive => SheetRole::Danger,
            AlertRole::Default => SheetRole::Action,
        };
        let this = this.clone();
        let action = match &b.action {
            Some(a) => PresentationAction::Presented(a.clone()),
            None => PresentationAction::Dismiss,
        };
        let tid = if role == SheetRole::Cancel {
            format!("{id}.cancel")
        } else {
            format!("{id}.confirm")
        };
        buttons.push(
            SheetButton::new(b.label.clone(), role, move |_, _, cx| {
                let action = action.clone();
                this.update(cx, |p, cx| p.dispatch(KubeAction::Alert(action), cx));
            })
            .test_id(tid)
            .default_button(role == SheetRole::Action),
        );
    }
    let mut sheet = Sheet::new(id, alert.title.clone(), SheetWidth::Alert);
    if let Some(m) = &alert.message {
        sheet = sheet.message(m.clone());
    }
    sheet.buttons(buttons)
}

impl Render for KubePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let this = cx.entity();
        let section = self.state.section;
        let page = match section {
            Section::Pods => PageId::Pods,
            Section::Services => PageId::Services,
        };
        let ids = match section {
            Section::Pods => "pods",
            Section::Services => "services",
        };
        let loaded = self.fixed.is_none()
            && matches!(self.state.load, Load::Loaded)
            && self.state.turn_on.is_none()
            && self.state.cluster().is_some();

        // ---- the toolbar (the window's toolbar row draws it) ----
        let mut toolbar = ToolbarSpec::new();
        let mut subtitle = None;
        let mut sort_popover = None;
        let mut list_count = 0;
        if loaded {
            let words = self.state.subtitle();
            subtitle = Some(words.split(" · ").skip(1).collect::<Vec<_>>().join(" · "));
            if section == Section::Pods {
                let filtered = self.state.pod_filter != desk_state::kube::PodFilter::All;
                toolbar = toolbar.list_item(
                    ToolbarItem::icon(
                        "sort-filter",
                        // Swift `ToolbarMenuLabel`: the circled filter symbol, filled while a filter is on.
                        if filtered {
                            "list-filter-sf:line.3.horizontal.decrease.circle.fill"
                        } else {
                            "list-filter-sf:line.3.horizontal.decrease.circle"
                        },
                        "Sort & Filter",
                        {
                            let this = this.clone();
                            move |_, _, cx| {
                                this.update(cx, |p, cx| {
                                    p.menu = if p.menu == Some(MenuKind::Sort) {
                                        None
                                    } else {
                                        Some(MenuKind::Sort)
                                    };
                                    cx.notify();
                                })
                            }
                        },
                    )
                    .on(filtered),
                );
                list_count += 1;
                sort_popover = self.menu_popover(MenuKind::Sort, "pods-sort-menu", window, cx);
            }
            toolbar = toolbar.list_item(ToolbarItem::icon("refresh", "refresh-cw", "Refresh", {
                let this = this.clone();
                move |_, _, cx| this.update(cx, |p, cx| p.dispatch(KubeAction::Reload, cx))
            }));
            list_count += 1;
            if self.state.cluster().is_some_and(|c| c.is_colima()) {
                toolbar = toolbar.list_item(ToolbarItem::icon(
                    "turn-off",
                    "power",
                    "Turn Off Kubernetes…",
                    {
                        let this = this.clone();
                        move |_, _, cx| {
                            this.update(cx, |p, cx| p.dispatch(KubeAction::TurnOffTapped, cx))
                        }
                    },
                ));
                list_count += 1;
            }
            if section == Section::Pods && self.state.pod_detail().is_some() {
                let (ld, ids_for_tabs) = (self.list_detail.clone(), ids);
                toolbar = toolbar
                    .tabs(
                        "pods-tabs",
                        castle_kit::list_detail::tab_bar_width(4),
                        move |window, cx| {
                            let tabs = [
                                DetailTab::new("info", "Info"),
                                DetailTab::new("logs", "Logs"),
                                DetailTab::new("terminal", "Terminal"),
                                DetailTab::new("stats", "Stats"),
                            ];
                            tab_bar(ids_for_tabs, &ld, &tabs, window, cx)
                        },
                    )
                    .tail_item(ToolbarItem::icon("delete", "trash", "Delete Pod…", {
                        let this = this.clone();
                        move |_, _, cx| {
                            this.update(cx, |p, cx| p.dispatch(KubeAction::DeleteTapped, cx))
                        }
                    }));
            }
        }
        self.toolbar.set_toolbar(ids, toolbar, cx);
        self.toolbar.set_subtitle(subtitle, cx);
        // The sort menu opens under its round button in the window's toolbar: the page puts it at the top of its own area, at the button.
        let sort_popover = sort_popover.map(|pop| {
            div()
                .absolute()
                .top_0()
                .left(px((castle_kit::list_detail::list_width()
                    - 8.0
                    - list_count as f32 * 48.0)
                    .max(0.0)))
                .child(pop)
        });

        // ---- the content ----
        let content: gpui::AnyElement = if let Some(fixed) = self.fixed.clone() {
            match fixed {
                Fixed::Loading => states::loading(section, cx),
                Fixed::EngineOff(kind) => states::engine_off(&kind, section, self, window, cx),
            }
        } else if let ClusterState::NoCluster { target_name } = self.state.cluster.clone() {
            states::no_cluster(&target_name, window, cx)
        } else if matches!(self.state.turn_on, Some(TurnOn::Running | TurnOn::Reading)) {
            states::turn_progress(self, window, cx)
        } else {
            match self.state.load.clone() {
                Load::Idle | Load::Loading => states::loading(section, cx),
                Load::Off => states::off(self, window, cx),
                Load::Failed(error) => {
                    match desk_state::kube::problem_of(&error, self.state.machine_stopping) {
                        Problem::MachineStopped { stopping } => {
                            let machine = self
                                .state
                                .cluster()
                                .map(|c| c.name.clone())
                                .unwrap_or_else(|| "default".into());
                            let kind = if stopping {
                                states::EngineOff::Stopping { machine }
                            } else {
                                states::EngineOff::Stopped {
                                    machine,
                                    other_running: None,
                                }
                            };
                            states::engine_off(&kind, section, self, window, cx)
                        }
                        p => states::problem(self, p, window, cx),
                    }
                }
                Load::Loaded => self.loaded(window, cx),
            }
        };

        // ---- overlays ----
        let toast_el = self.state.toast.clone().map(|text| {
            div()
                .absolute()
                .bottom(px(metrics::S24))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    toast(text.clone(), &theme)
                        .test_id(format!("{ids}.toast"))
                        .text(text),
                )
        });
        let alert = self.state.alert.as_ref().cloned();
        let delete = alert
            .as_ref()
            .is_some_and(|a| a.title.starts_with("Delete"));
        let sheet = sheet_host(
            SharedString::from(format!("{ids}-alert-host")),
            alert,
            &theme,
            window,
            cx,
            {
                let this = this.clone();
                move |a: &AlertState<AlertAction>, _, _| {
                    alert_sheet(a, &this, delete).into_any_element()
                }
            },
        );

        let key_this = this.clone();
        div()
            .id(SharedString::from(format!("{ids}-page-root")))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.color(&color::PAGE))
            .on_key_down(move |ev, window, cx| {
                let m = ev.keystroke.modifiers;
                let key = ev.keystroke.key.as_str();
                let action = match (m.platform || m.control, m.alt, key) {
                    (true, false, "r") => Some(KubeAction::Reload),
                    (true, false, "l") => Some(KubeAction::MenuCommand("kubernetes-logs".into())),
                    (true, true, "1") => Some(KubeAction::SelectSection(Section::Pods)),
                    (true, true, "2") => Some(KubeAction::SelectSection(Section::Services)),
                    _ => None,
                };
                let _ = window;
                if let Some(action) = action {
                    key_this.update(cx, |p, cx| p.dispatch(action, cx));
                    cx.stop_propagation();
                }
            })
            .child(div().flex_1().min_h_0().child(content))
            .children(sort_popover)
            .children(toast_el)
            .children(sheet)
            .test_id(format!("page.{ids}"))
            .text(page.title())
    }
}

impl KubePage {
    /// The list and the detail under the toolbar.
    fn loaded(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let theme = cx.theme();
        let this = cx.entity();
        let section = self.state.section;
        let ids = match section {
            Section::Pods => "pods",
            Section::Services => "services",
        };
        // The namespace button above the list.
        let label: SharedString = self
            .state
            .namespace
            .clone()
            .unwrap_or_else(|| "All namespaces".into())
            .into();
        let ns_button = Button::new("pods.namespace-btn", ButtonRole::Secondary)
            .size(ButtonSize::Small)
            .label(label.clone())
            .on_click({
                let this = this.clone();
                move |_, _, cx| {
                    this.update(cx, |p, cx| {
                        p.menu = if p.menu == Some(MenuKind::Namespace) {
                            None
                        } else {
                            Some(MenuKind::Namespace)
                        };
                        cx.notify();
                    })
                }
            })
            .build(window, cx)
            .test_id(format!("{ids}.namespace"))
            .text(label);
        let ns_popover = self.menu_popover(MenuKind::Namespace, "pods-namespace-menu", window, cx);
        let ns_row = div()
            .flex_none()
            .px(px(metrics::size::PAGE_MARGIN))
            .pt(px(metrics::S8))
            .pb(px(metrics::S8))
            .flex()
            .flex_row()
            .child(div().relative().child(ns_button).children(ns_popover));

        // The empty lists.
        let empty_running = section == Section::Pods
            && self.state.visible_pods().is_empty()
            && self.state.pod_filter == desk_state::kube::PodFilter::Running
            && self.state.pods.iter().any(|p| {
                self.state
                    .namespace
                    .as_deref()
                    .is_none_or(|n| p.namespace == n)
            });
        let nothing = match section {
            Section::Pods => self.state.visible_pods().is_empty(),
            Section::Services => self.state.visible_services().is_empty(),
        };
        let body: gpui::AnyElement = if empty_running {
            let this = this.clone();
            super::form::CentredState::new("pods.empty-running", "package:tray", "No running pods")
                .line("Every pod here is pending, failing or done.")
                .button(super::form::StateButton::new(
                    "pods.show-all",
                    "Show All Pods",
                    ButtonRole::Secondary,
                    ButtonSize::Regular,
                    move |_, _, cx| {
                        this.update(cx, |p, cx| {
                            p.dispatch(
                                KubeAction::SetPodFilter(desk_state::kube::PodFilter::All),
                                cx,
                            )
                        })
                    },
                ))
                .build(window, cx)
        } else if nothing {
            let (title, line) = match section {
                Section::Pods => ("No pods here", "This namespace has no pods."),
                Section::Services => ("No services here", "This namespace has no services."),
            };
            super::form::CentredState::new("pods.empty", "package:tray", title)
                .line(line)
                .build(window, cx)
        } else {
            let table = rows::table(self, window, cx);
            div()
                .size_full()
                .px(px(metrics::size::PAGE_MARGIN))
                .pb(px(metrics::S16))
                .child(
                    div()
                        .size_full()
                        .rounded(px(metrics::RADIUS_CARD))
                        .bg(theme.color(&color::CARD))
                        .overflow_hidden()
                        .child(table),
                )
                .into_any_element()
        };
        let list = div()
            .size_full()
            .flex()
            .flex_col()
            .child(ns_row)
            .child(div().flex_1().min_h_0().child(body));

        let detail: Option<gpui::AnyElement> = match section {
            Section::Pods => self
                .state
                .pod_detail()
                .map(|pod| detail::pod_detail(self, &pod, window, cx)),
            Section::Services => self
                .state
                .service_detail()
                .map(|s| detail::service_detail(self, &s, window, cx)),
        };
        ListDetail::new(ids, &self.list_detail)
            .list(list)
            .detail(detail)
            .tabs_in_pane(false)
            .into_any_element()
    }
}

/// The page's clock on GPUI's executor: real time in the app, and in a GPUI test the scheduler's own, so the page clock never wakes a
/// test from another thread.
struct GpuiClock(gpui::BackgroundExecutor);

impl desk_state::Clock for GpuiClock {
    fn now(&self) -> std::time::Duration {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed()
    }
    fn sleep(&self, duration: std::time::Duration) -> desk_state::effect::BoxFuture<()> {
        let executor = self.0.clone();
        Box::pin(async move { executor.timer(duration).await })
    }
}
