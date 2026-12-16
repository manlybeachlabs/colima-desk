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
    /// A named state, and the target it last ran on: it runs again on the first answer of another target (the window may get its
    /// `--target` a moment after it opened on another one).
    script_later: Option<(String, Option<desk_model::TargetId>)>,
    /// The list's width beside an open detail, as the page last laid it out.
    pub(crate) list_beside: std::cell::Cell<f32>,
    synced_logs: usize,
    /// A named state of Turn On shows the step before the download.
    pub(crate) starting_only: bool,
    // ---- R07 (docs/spec-kube-remote.md)
    /// The search field above the list (Pods: `SetSearch`; the other kinds: `SetFilter`).
    pub(crate) search: castle_kit::FieldEditor,
    pub(crate) log_filter: castle_kit::FieldEditor,
    pub(crate) exec_field: castle_kit::FieldEditor,
    /// The search at the top of the namespace picker, when it has more than [`NAMESPACE_SEARCH_FROM`] namespaces.
    pub(crate) ns_search: castle_kit::FieldEditor,
    pub(crate) exec_scroll: ScrollHandle,
    synced_runs: usize,
    /// The pods list's rows, made again only when they change (kube-remote-S01).
    pub(crate) memo: std::cell::RefCell<Option<Rc<rows::PodsMemo>>>,
    /// The rows of a page of another kind, and of Services, made again only when they change.
    pub(crate) kinds_memo: std::cell::RefCell<Option<Rc<super::kinds::KindsMemo>>>,
    pub(crate) services_memo: std::cell::RefCell<Option<Rc<rows::ServicesMemo>>>,
    /// The width the list has while no pod is open.
    pub(crate) width: std::cell::Cell<f32>,
    _refresh: gpui::Task<()>,
}

pub fn view(section: Section, env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
    let env = env.clone();
    let search = castle_kit::text_field::new_single_line(
        match section {
            Section::Pods => "Search pods",
            _ => "Search",
        },
        window,
        cx,
    );
    let log_filter = castle_kit::text_field::new_single_line("Filter lines", window, cx);
    let exec_field = castle_kit::text_field::new_single_line("Command, e.g. ls -la /", window, cx);
    let ns_search = castle_kit::text_field::new_single_line("Find a namespace", window, cx);
    cx.new(|cx| {
        KubePage::new(
            section,
            &env,
            [search, log_filter, exec_field, ns_search],
            cx,
        )
    })
    .into()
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

    fn new(
        section: Section,
        env: &PageEnv,
        fields: [castle_kit::FieldEditor; 4],
        cx: &mut Context<Self>,
    ) -> Self {
        let [search, log_filter, exec_field, ns_search] = fields;
        // The list reads the cluster again every 15 s while it shows, quietly (kube-remote-S06).
        let refresh = cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(desk_state::kube_more::REFRESH_EVERY)
                .await;
            let alive = this
                .update(cx, |p, cx| {
                    if p.fixed.is_none()
                        && p.script.is_none()
                        && matches!(p.state.load, Load::Loaded)
                        && !p.state.alert.is_presented()
                        && p.state.more.scale.is_none()
                    {
                        p.dispatch(KubeAction::ReloadQuietly, cx);
                    }
                })
                .is_ok();
            if !alive {
                break;
            }
        });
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
            script_later: None,
            list_beside: std::cell::Cell::new(rows::NARROW_LIST),
            synced_logs: 0,
            starting_only: false,
            search,
            log_filter,
            exec_field,
            ns_search,
            exec_scroll: ScrollHandle::new(),
            synced_runs: 0,
            memo: Default::default(),
            kinds_memo: Default::default(),
            services_memo: Default::default(),
            width: std::cell::Cell::new(castle_kit::list_detail::list_width()),
            _refresh: refresh,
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
        // A page of another kind has its answer once its lists are in (the cluster alone is not enough to pick a row).
        let listed = !self.state.section.is_more() || self.state.more.resources.is_some();
        let answered = (!matches!(self.state.load, Load::Idle | Load::Loading)
            && self.state.cluster().is_some()
            && listed)
            || matches!(self.state.cluster, ClusterState::NoCluster { .. })
            || matches!(self.state.load, Load::Failed(_));
        let target = self.state.target.get();
        if answered || target.is_none() {
            if let Some(name) = self.script.take() {
                self.script_later = Some((name.clone(), target.clone()));
                self.run_script(&name, cx);
            } else if answered {
                let again = match &self.script_later {
                    Some((name, ran_on)) if *ran_on != target => Some(name.clone()),
                    _ => None,
                };
                if let Some(name) = again {
                    self.script_later = Some((name.clone(), target));
                    self.run_script(&name, cx);
                }
            }
        }
        self.sync(cx);
        cx.notify();
    }

    /// Run: the typed command goes to the reducer, and the field is emptied for the next one.
    pub(crate) fn run_exec(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use desk_state::kube_more::MoreAction as M;
        let command = self.exec_field.value(cx);
        self.dispatch(KubeAction::More(M::SetExecCommand(command)), cx);
        self.dispatch(KubeAction::More(M::RunExec), cx);
        self.exec_field.set_value("", window, cx);
    }

    /// Brings the table's selection and the tab bar in line with the state (the reducer is the truth).
    fn sync(&mut self, cx: &mut Context<Self>) {
        let wanted = match self.state.section {
            Section::Pods => self.state.selected_pod.clone(),
            Section::Services => self.state.selected_service.clone(),
            _ => self.state.more.selected.clone(),
        };
        // The column the list is sorted by, as the header shows it.
        let sort = self
            .state
            .more
            .column
            .map(|(c, asc)| castle_kit::table::Sort {
                column: c.id().into(),
                dir: if asc {
                    castle_kit::table::SortDir::Ascending
                } else {
                    castle_kit::table::SortDir::Descending
                },
            });
        if self.state.section == Section::Pods && self.table.read(cx).sort() != sort.as_ref() {
            self.table.update(cx, |t, cx| t.set_sort(sort, cx));
        }
        // The open pod's whole (containers, env, events) is read once per pod.
        if self.state.section == Section::Pods && self.fixed.is_none() {
            let have = self.state.more.info.as_ref().map(|i| i.pod_id.clone());
            if self.state.selected_pod.is_some() && have != self.state.selected_pod {
                let entity = cx.entity();
                cx.defer(move |cx| {
                    entity.update(cx, |p, cx| {
                        p.dispatch(
                            KubeAction::More(desk_state::kube_more::MoreAction::LoadPodInfo),
                            cx,
                        )
                    });
                });
            }
        }
        let runs = self
            .state
            .more
            .exec
            .as_ref()
            .map(|e| e.runs.len())
            .unwrap_or(0);
        if runs != self.synced_runs {
            self.synced_runs = runs;
            self.exec_scroll.scroll_to_bottom();
        }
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
                    other => (self.state.more.selected.clone(), other),
                };
                if key != current {
                    let action = match section {
                        Section::Pods => KubeAction::SelectPod(key),
                        Section::Services => KubeAction::SelectService(key),
                        _ => KubeAction::More(desk_state::kube_more::MoreAction::Select(key)),
                    };
                    self.dispatch(action, cx);
                }
            }
            TableEvent::SortChanged(sort) if self.state.section == Section::Pods => {
                if let Some(column) = desk_state::kube_more::PodColumn::from_id(&sort.column) {
                    let asc = sort.dir == castle_kit::table::SortDir::Ascending;
                    if self.state.more.column != Some((column, asc)) {
                        self.dispatch(
                            KubeAction::More(desk_state::kube_more::MoreAction::SortColumn(column)),
                            cx,
                        );
                    }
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
                        "{}-a-very-long-generated-pod-name-from-a-deployment-of-the-checkout-team-in-production",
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
            // R07 (docs/spec-kube-remote.md): the whole pod, and the other kinds.
            "pod-exec" => {
                use desk_state::kube_more::MoreAction as M;
                self.dispatch(KubeAction::SelectPod(first_running), cx);
                self.dispatch(KubeAction::SetPodTab(PodTab::Terminal), cx);
                self.dispatch(
                    KubeAction::More(M::SetExecCommand("cat /etc/os-release".into())),
                    cx,
                );
                self.dispatch(KubeAction::More(M::RunExec), cx);
            }
            "pod-events" | "pod-yaml" | "pod-info" => {
                self.dispatch(KubeAction::SelectPod(crashing.or(first_running)), cx);
                let tab = match name {
                    "pod-events" => PodTab::Events,
                    "pod-yaml" => PodTab::Yaml,
                    _ => PodTab::Info,
                };
                self.dispatch(KubeAction::SetPodTab(tab), cx);
            }
            "failing-only" => self.dispatch(
                KubeAction::More(desk_state::kube_more::MoreAction::SetFailingOnly(true)),
                cx,
            ),
            "selected" | "secret-revealed" | "scale-sheet" => {
                use desk_state::kube_more::MoreAction as M;
                let ids = self.state.resource_ids();
                let pick = match self.state.section {
                    // A Deployment that has pods, a secret with keys.
                    Section::Workloads => self
                        .state
                        .visible_workloads()
                        .into_iter()
                        .find(|w| w.desired > 1)
                        .map(|w| w.id()),
                    Section::Secrets => self
                        .state
                        .visible_secrets()
                        .into_iter()
                        .find(|s| s.kind == "Opaque")
                        .map(|s| format!("{}/{}", s.namespace, s.name)),
                    _ => None,
                }
                .or_else(|| ids.first().cloned());
                self.dispatch(KubeAction::More(M::Select(pick.clone())), cx);
                if name == "secret-revealed" {
                    let key = self
                        .state
                        .visible_secrets()
                        .into_iter()
                        .find(|s| Some(format!("{}/{}", s.namespace, s.name)) == pick)
                        .and_then(|s| s.keys.first().cloned());
                    if let (Some(secret_id), Some(key)) = (pick, key) {
                        self.dispatch(KubeAction::More(M::Reveal { secret_id, key }), cx);
                    }
                } else if name == "scale-sheet" {
                    self.dispatch(KubeAction::More(M::ScaleTapped), cx);
                }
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

    /// The rows of the namespace picker for the words typed in its search: All namespaces (`None`) while nothing is typed, then every
    /// namespace whose name has the words.
    fn namespace_choices(&self, query: &str) -> Vec<Option<String>> {
        namespace_choices(&self.state.namespaces, query)
    }

    fn menu_items(&self, kind: MenuKind, query: &str) -> Vec<CompactItem> {
        use desk_state::kube::{PodFilter, PodSort};
        match kind {
            MenuKind::Namespace => {
                let mut items = vec![];
                for (i, ns) in self.namespace_choices(query).into_iter().enumerate() {
                    items.push(match ns {
                        None => CompactItem::new("All namespaces")
                            .checked(self.state.namespace.is_none()),
                        Some(ns) => CompactItem::new(ns.clone())
                            .checked(self.state.namespace.as_deref() == Some(ns.as_str()))
                            .separator_before(i == 1 && query.trim().is_empty()),
                    });
                }
                if items.is_empty() {
                    items.push(CompactItem::new("No namespace has these letters").disabled(true));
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
                let query = self.ns_search.value(cx);
                let Some(ns) = self.namespace_choices(&query).get(row).cloned() else {
                    return;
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
            open.then(|| {
                let query = if kind == MenuKind::Namespace {
                    self.ns_search.value(cx)
                } else {
                    String::new()
                };
                self.menu_items(kind, &query)
            }),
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
        // A long list (54 namespaces) scrolls inside the window and never runs off its bottom (kube-remote-S08); past
        // NAMESPACE_SEARCH_FROM namespaces a search sits at its top.
        let room = (f32::from(window.viewport_size().height) - MENU_BELOW_TOP).max(MENU_MIN_HEIGHT);
        let content: gpui::AnyElement =
            if kind == MenuKind::Namespace && self.state.namespaces.len() > NAMESPACE_SEARCH_FROM {
                let field = castle_kit::text_field(&self.ns_search)
                    .icon("search")
                    .build(window, cx);
                // The popover is the panel: what is in it draws no second one.
                div()
                    .id(SharedString::from(format!("{id}-box")))
                    .w(px(NAMESPACE_MENU_WIDTH))
                    .max_h(px(room))
                    .flex()
                    .flex_col()
                    .occlude()
                    .child(
                        div()
                            .flex_none()
                            .px(px(castle_kit::compact_menu::metrics::PADDING))
                            .pt(px(castle_kit::compact_menu::metrics::PADDING))
                            .pb(px(metrics::S4))
                            .child(field)
                            .test_id("pods.namespace-search"),
                    )
                    .child(
                        menu.bg(gpui::transparent_black())
                            .shadow(vec![])
                            .border_0()
                            .pt_0()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .test_id("pods.namespace-list"),
                    )
                    .into_any_element()
            } else {
                menu.bg(gpui::transparent_black())
                    .shadow(vec![])
                    .border_0()
                    .max_h(px(room))
                    .overflow_y_scroll()
                    .test_id(if kind == MenuKind::Namespace {
                        "pods.namespace-list".to_string()
                    } else {
                        format!("{id}-list")
                    })
                    .into_any_element()
            };
        Popover::new(SharedString::from(format!("{id}-pop")), open)
            .on_close(move |_: CloseCause, _, cx| {
                p3.update(cx, |p, cx| {
                    p.menu = None;
                    cx.notify();
                });
            })
            .content(content)
            .build(&theme, window, cx)
    }
}

/// Whether a pod's tabs fit in the window's toolbar row (from 960 wide, as every page's tabs: `tests/toolbar.rs`).
fn tabs_in_toolbar(window: &Window) -> bool {
    f32::from(window.viewport_size().width) >= 960.0
}

/// The least width a detail keeps beside the list, and the least the list keeps beside a detail.
const DETAIL_ROOM: f32 = 360.0;
const LIST_LEAST: f32 = 300.0;
const SIDEBAR_ROOM: f32 = 270.0;

/// The namespace picker has a search above its rows from this many namespaces on.
pub const NAMESPACE_SEARCH_FROM: usize = 15;
/// The window's height above a menu that opens under the list's buttons (title bar, toolbar, the row of buttons) and a margin below.
const MENU_BELOW_TOP: f32 = 150.0;
const MENU_MIN_HEIGHT: f32 = 160.0;
const NAMESPACE_MENU_WIDTH: f32 = 260.0;

/// The rows of the namespace picker for `query`: All namespaces (`None`) first while nothing is typed, then every namespace whose name
/// has each of the words (case does not matter).
pub fn namespace_choices(namespaces: &[String], query: &str) -> Vec<Option<String>> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut out = vec![];
    if words.is_empty() {
        out.push(None);
    }
    out.extend(
        namespaces
            .iter()
            .filter(|n| {
                let n = n.to_lowercase();
                words.iter().all(|w| n.contains(w.as_str()))
            })
            .map(|n| Some(n.clone())),
    );
    out
}

impl Drop for KubePage {
    fn drop(&mut self) {
        self.runner.cancel_all();
    }
}

fn alert_sheet(alert: &AlertState<AlertAction>, this: &Entity<KubePage>, ids: &str) -> Sheet {
    let id = if alert.title.starts_with("Delete") {
        "pods.delete-dialog".to_string()
    } else if alert.title.starts_with("Restart") {
        format!("{ids}.restart-dialog")
    } else {
        "pods.turn-dialog".to_string()
    };
    let id = id.as_str();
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
    let mut sheet = Sheet::new(
        SharedString::from(id.to_string()),
        alert.title.clone(),
        SheetWidth::Alert,
    );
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
        let page = PageId::from_id(section.id()).unwrap_or(PageId::Pods);
        let ids = section.id();
        // The search field's words drive the list (the Pods search, or the filter of another kind).
        let typed = self.search.value(cx);
        let have = if section == Section::Pods {
            self.state.more.search.clone()
        } else {
            self.state.more.filter.clone()
        };
        if typed != have {
            cx.defer_in(window, move |this, _, cx| {
                use desk_state::kube_more::MoreAction as M;
                let action = if this.state.section == Section::Pods {
                    M::SetSearch(typed)
                } else {
                    M::SetFilter(typed)
                };
                this.dispatch(KubeAction::More(action), cx)
            });
        }
        let typed = self.log_filter.value(cx);
        if typed != self.state.more.log_filter {
            cx.defer_in(window, move |this, _, cx| {
                this.dispatch(
                    KubeAction::More(desk_state::kube_more::MoreAction::SetLogFilter(typed)),
                    cx,
                )
            });
        }
        let viewport = f32::from(window.viewport_size().width);
        self.width
            .set((viewport - 240.0).max(castle_kit::list_detail::list_width()));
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
                if tabs_in_toolbar(window) {
                    toolbar = toolbar.tabs(
                        "pods-tabs",
                        castle_kit::list_detail::tab_bar_width(desk_state::kube::PodTab::ALL.len()),
                        move |window, cx| {
                            let tabs: Vec<DetailTab> = desk_state::kube::PodTab::ALL
                                .iter()
                                .map(|t| DetailTab::new(t.id(), t.title()))
                                .collect();
                            tab_bar(ids_for_tabs, &ld, &tabs, window, cx)
                        },
                    );
                }
                toolbar = toolbar
                    .tail_item(ToolbarItem::icon(
                        "restart",
                        "rotate-cw",
                        "Restart Pod…",
                        {
                            let this = this.clone();
                            move |_, _, cx| {
                                this.update(cx, |p, cx| {
                                    p.dispatch(
                                        KubeAction::More(
                                            desk_state::kube_more::MoreAction::RestartPodTapped,
                                        ),
                                        cx,
                                    )
                                })
                            }
                        },
                    ))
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
        let sheet = sheet_host(
            SharedString::from(format!("{ids}-alert-host")),
            alert,
            &theme,
            window,
            cx,
            {
                let this = this.clone();
                move |a: &AlertState<AlertAction>, _, _| {
                    alert_sheet(a, &this, ids).into_any_element()
                }
            },
        );
        // The Scale sheet of a workload (kube-remote-S16).
        let scale_body = super::kinds::scale_body(self, window, cx);
        let scale_title = self
            .state
            .workload_detail()
            .map(|w| format!("Scale {}", w.name))
            .unwrap_or_default();
        let scale_running = self.state.more.scale.as_ref().is_some_and(|d| d.running);
        let scale = sheet_host(
            SharedString::from(format!("{ids}-scale-host")),
            scale_body.is_some().then_some(()),
            &theme,
            window,
            cx,
            {
                let this = this.clone();
                let body = std::cell::RefCell::new(scale_body);
                move |_: &(), _, _| {
                    use desk_state::kube_more::MoreAction as M;
                    let (t1, t2) = (this.clone(), this.clone());
                    let mut sheet = Sheet::new(
                        "workloads.scale-sheet",
                        scale_title.clone(),
                        SheetWidth::Alert,
                    )
                    .message("How many pods should run.")
                    .buttons(vec![
                        SheetButton::new("Cancel", SheetRole::Cancel, move |_, _, cx| {
                            t1.update(cx, |p, cx| {
                                p.dispatch(KubeAction::More(M::ScaleCancelled), cx)
                            });
                        })
                        .test_id("workloads.scale-sheet.cancel"),
                        SheetButton::new(
                            if scale_running { "Scaling…" } else { "Scale" },
                            SheetRole::Action,
                            move |_, _, cx| {
                                t2.update(cx, |p, cx| {
                                    p.dispatch(KubeAction::More(M::ScaleConfirmed), cx)
                                });
                            },
                        )
                        .test_id("workloads.scale-sheet.confirm")
                        .default_button(true),
                    ]);
                    if let Some(b) = body.borrow_mut().take() {
                        sheet = sheet.child(b);
                    }
                    sheet.into_any_element()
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
                    (true, false, "f") => {
                        let editor = key_this.read(cx).search.clone();
                        editor.focus(window, cx);
                        cx.stop_propagation();
                        None
                    }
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
            .children(scale)
            .test_id(format!("page.{ids}"))
            .text(page.title())
    }
}

impl KubePage {
    /// The list and the detail under the toolbar.
    fn loaded(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        use desk_state::kube_more::MoreAction as M;
        let theme = cx.theme();
        let this = cx.entity();
        let section = self.state.section;
        let ids = section.id();
        // The namespace button above the list (Nodes have none).
        let label: SharedString = self
            .state
            .namespace
            .clone()
            .unwrap_or_else(|| "All namespaces".into())
            .into();
        let ns_button = Button::new("pods.namespace-btn", ButtonRole::Secondary)
            .size(ButtonSize::Small)
            .label(label.clone())
            .trailing_glyph("chevron-down")
            .on_click({
                let this = this.clone();
                move |_, window, cx| {
                    this.update(cx, |p, cx| {
                        p.menu = if p.menu == Some(MenuKind::Namespace) {
                            None
                        } else {
                            // A fresh search each time, with the keyboard in it when there is one.
                            p.ns_search.set_value("", window, cx);
                            if p.state.namespaces.len() > NAMESPACE_SEARCH_FROM {
                                p.ns_search.focus(window, cx);
                            }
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
        let search = castle_kit::text_field(&self.search)
            .icon("search")
            .build(window, cx);
        let mut ns_row = div()
            .flex_none()
            .px(px(metrics::size::PAGE_MARGIN))
            .pt(px(metrics::S8))
            .pb(px(metrics::S8))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(metrics::S8));
        if section != Section::Nodes {
            ns_row = ns_row.child(
                div()
                    .relative()
                    .flex_none()
                    .child(ns_button)
                    .children(ns_popover),
            );
        }
        ns_row = ns_row.child(
            div()
                .flex_1()
                .min_w(px(120.0))
                .max_w(px(360.0))
                .child(search)
                .test_id(format!("{ids}.search")),
        );
        if section == Section::Pods {
            // Failing pods stand out: their count, and a button that shows only them (kube-remote-S05).
            let failing = rows::pods_memo(self, window).failing;
            let on = self.state.more.failing_only;
            if failing > 0 || on {
                let words = format!("{failing} failing");
                ns_row = ns_row.child(div().flex_1()).child(
                    Button::new(
                        "pods.failing-only",
                        if on {
                            ButtonRole::Primary
                        } else {
                            ButtonRole::Destructive
                        },
                    )
                    .size(ButtonSize::Small)
                    .label(words.clone())
                    .on_click({
                        let this = this.clone();
                        move |_, _, cx| {
                            this.update(cx, |p, cx| {
                                p.dispatch(KubeAction::More(M::SetFailingOnly(!on)), cx)
                            })
                        }
                    })
                    .build(window, cx)
                    .test_id("pods.failing-only")
                    .text(words),
                );
            }
        }
        let controls = super::kinds::list_controls(self, window, cx);
        let controls_row = controls.map(|c| {
            div()
                .flex_none()
                .px(px(metrics::size::PAGE_MARGIN))
                .pb(px(metrics::S8))
                .child(c)
        });

        // The empty lists.
        let empty_running = section == Section::Pods
            && rows::pods_memo(self, window).rows.is_empty()
            && self.state.pod_filter == desk_state::kube::PodFilter::Running
            && self.state.more.search.is_empty()
            && self.state.pods.iter().any(|p| {
                self.state
                    .namespace
                    .as_deref()
                    .is_none_or(|n| p.namespace == n)
            });
        let nothing = match section {
            Section::Pods => rows::pods_memo(self, window).rows.is_empty(),
            Section::Services => rows::services_memo(self).rows.is_empty(),
            _ => super::kinds::kinds_memo(self).rows.is_empty(),
        };
        let searching = match section {
            Section::Pods => {
                !self.state.more.search.trim().is_empty() || self.state.more.failing_only
            }
            _ => !self.state.more.filter.trim().is_empty(),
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
        } else if nothing && searching {
            super::form::CentredState::new("pods.search-none", "magnifyingglass", "No matches")
                .line("Nothing here matches the search. Clear it to see the whole list.")
                .build(window, cx)
        } else if nothing {
            let (title, line) = match section {
                Section::Pods => ("No pods here", "This namespace has no pods."),
                Section::Services => ("No services here", "This namespace has no services."),
                Section::Workloads => ("None here", "No workloads of this kind in this scope."),
                Section::Events => (
                    "No events",
                    "Nothing to report. Kubernetes keeps events for about an hour.",
                ),
                _ => ("None here", "Nothing of this kind in this scope."),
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
            .children(controls_row)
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
            _ => super::kinds::detail(self, window, cx),
        };
        // A pod's detail leaves the list room for its name, status and age.
        // Every list takes the whole width while nothing is open (the pods' every column shows, kube-remote-S02; no "No Selection"
        // pane squeezed into a small window).
        if detail.is_none() {
            return list.test_id(format!("{ids}-list")).into_any_element();
        }
        let designed = match section {
            Section::Pods => rows::NARROW_LIST,
            Section::Services => castle_kit::list_detail::list_width(),
            Section::Workloads => 580.0,
            Section::Events => 540.0,
            _ => 440.0,
        };
        // In a small window the detail keeps room enough for its words (a pod's name, its status): the list gives way, never the
        // detail (a 900 × 600 window squeezed the detail to a column of letters).
        let width = if detail.is_some() {
            // The page's width is the window's less the sidebar (taken at its widest, so a folded sidebar only leaves more room).
            let page_width = f32::from(window.viewport_size().width) - SIDEBAR_ROOM;
            designed.min((page_width - DETAIL_ROOM).max(LIST_LEAST))
        } else {
            designed
        };
        self.list_beside.set(width);
        // A pod's tabs sit in the toolbar row; in a small window that row has no room for them, so they go over the detail.
        let pane_tabs = section == Section::Pods && !tabs_in_toolbar(window);
        let tabs: Vec<DetailTab> = if pane_tabs {
            desk_state::kube::PodTab::ALL
                .iter()
                .map(|t| DetailTab::new(t.id(), t.title()))
                .collect()
        } else {
            vec![]
        };
        ListDetail::new(ids, &self.list_detail)
            .list(list)
            .detail(detail)
            .list_width(width)
            .tabs(tabs)
            .tabs_in_pane(pane_tabs)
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

#[cfg(test)]
mod namespace_picker_tests {
    use super::namespace_choices;

    #[test]
    fn case_krm_03_the_namespace_picker_lists_all_then_every_namespace_and_searches() {
        let ns: Vec<String> = [
            "default",
            "kube-system",
            "payments-api",
            "payments-worker",
            "search",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let all = namespace_choices(&ns, "");
        assert_eq!(all.len(), 6);
        assert_eq!(all[0], None, "All namespaces first");
        let some = namespace_choices(&ns, "PAY work");
        assert_eq!(some, vec![Some("payments-worker".to_string())]);
        assert!(namespace_choices(&ns, "nothing-here").is_empty());
    }
}
