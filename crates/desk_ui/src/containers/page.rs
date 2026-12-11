// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The page view: owns the state, the effect runner and the view-only things (focus, scroll, where a menu stands).

use crate::runtime::EffectRunner;
use crate::{containers::tabs::TabContext, PageEnv};
use castle_kit::{
    list_detail::{DetailTab, ListDetailEvent, ListDetailState},
    scroll_area::page_fill,
    sheet_host,
    test_id::TestIdExt as _,
    text_field::new_single_line,
    toast, ThemeExt as _,
};
use castle_tokens::metrics;
use desk_model::{ContainerAction, DeskError, ErrorCode};
use desk_state::containers::*;
use desk_state::containers_tabs::{ActiveTab, TabsAction, TabsState};
use desk_state::JobKind;
use desk_state::{Deps, Effect, PresentationAction};
use gpui::{
    anchored, deferred, div, point, prelude::*, px, AnyView, App, Context, Entity, FocusHandle,
    Focusable, KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Point, ScrollHandle,
    UniformListScrollHandle, Window,
};

/// What the sheets of the page are (the key of the sheet host).
#[derive(Clone, PartialEq)]
pub(super) enum SheetKind {
    Confirm,
    New,
}

/// The New Container sheet's rows that are only the view's: how many rows of each list, and the pickers.
#[derive(Clone, Default)]
pub(super) struct NewUi {
    pub ports: usize,
    pub env: usize,
    pub volumes: usize,
    pub platform: usize,
    pub restart: usize,
    /// Whether each published port row is UDP (tcp when the row has no entry).
    pub port_udp: Vec<bool>,
    /// The editors of the sheet's fields by key (`image`, `port-0-host`…): made while the sheet draws, read when a button is pressed.
    pub fields:
        std::rc::Rc<std::cell::RefCell<std::collections::HashMap<String, castle_kit::FieldEditor>>>,
    pub auto_remove: bool,
    pub privileged: bool,
    /// Values a picture asks the fields to hold (applied at the next draw).
    pub prefill: Vec<(String, String)>,
}

impl NewUi {
    /// The sheet's rows and pickers for a form that was typed before (a failed row's Edit…): the fields take their values at the next draw.
    pub(super) fn from_form(f: &NewForm) -> NewUi {
        let mut ui = NewUi::default();
        if *f == NewForm::default() {
            return ui;
        }
        let mut put = |k: String, v: &str| ui.prefill.push((k, v.to_string()));
        put("image".into(), &f.image);
        put("name".into(), &f.name);
        put("command".into(), &f.command);
        put("entrypoint".into(), &f.entrypoint);
        put("workdir".into(), &f.workdir);
        for (i, p) in f.ports.iter().enumerate() {
            put(format!("port-{i}-host"), &p.host);
            put(format!("port-{i}-container"), &p.container);
        }
        for (i, (k, v)) in f.env.iter().enumerate() {
            put(format!("env-{i}-key"), k);
            put(format!("env-{i}-value"), v);
        }
        for (i, (src, dst)) in f.volumes.iter().enumerate() {
            put(format!("volume-{i}-source"), src);
            put(format!("volume-{i}-target"), dst);
        }
        ui.ports = f.ports.len();
        ui.env = f.env.len();
        ui.volumes = f.volumes.len();
        ui.port_udp = f.ports.iter().map(|p| p.udp).collect();
        ui.platform = ["auto", "linux/arm64", "linux/amd64"]
            .iter()
            .position(|p| *p == f.platform)
            .unwrap_or(0);
        ui.restart = ["no", "always", "unless-stopped", "on-failure"]
            .iter()
            .position(|p| *p == f.restart)
            .unwrap_or(0);
        ui.auto_remove = f.auto_remove;
        ui.privileged = f.privileged;
        ui
    }
}

/// A sheet's own action as the page's.
pub(super) fn nw(a: desk_state::containers::NewAction) -> ContainersAction {
    ContainersAction::New(PresentationAction::Presented(a))
}

/// The tabs of the detail as the kit lays them out.
pub(super) fn detail_tabs() -> Vec<DetailTab> {
    Tab::ALL
        .iter()
        .map(|t| DetailTab::new(t.id(), t.title()))
        .collect()
}

pub struct ContainersView {
    pub(super) env: PageEnv,
    pub(super) state: ContainersState,
    runner: EffectRunner<ContainersAction>,
    pub(super) focus: FocusHandle,
    /// The search field's editor: made once here, never in an event handler (a key press has no current view to key a state to).
    search: castle_kit::FieldEditor,
    /// The kit's list-and-detail layout: which tab is chosen, and where the keys go.
    pub(super) ld: Entity<ListDetailState>,
    /// Keeps the page's tab and the bar's in step without a loop (`TabSync`).
    tab_sync: castle_kit::list_detail::TabSync,
    pub(super) list_scroll: UniformListScrollHandle,
    /// The row the list last scrolled to (so a click on a visible row does not move the list).
    pub(super) scrolled_to: Option<RowKey>,
    pub(super) info_scroll: ScrollHandle,
    pub(super) filter_menu: bool,
    pub(super) menu_at: Point<Pixels>,
    pub(super) tab_view: Option<(desk_state::containers_tabs::TabsKey, AnyView)>,
    /// A picture's named state for the open tab (one of `tabs::STATES`).
    tab_state: Option<String>,
    pub(super) new_ui: NewUi,
    pending_state: Option<String>,
    /// A picture's full-page screen (engine off, no machine…): drawn instead of the list.
    pub(super) screen: Option<String>,
}

impl ContainersView {
    pub fn new(env: PageEnv, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = new_single_line("Search", window, cx);
        if let Some(input) = search.single_state() {
            cx.subscribe(
                input,
                |_, _, _: &castle_kit::gpui_base::input::InputEvent, cx| cx.notify(),
            )
            .detach();
        }
        let mut view = Self {
            search,
            runner: EffectRunner::with_deps(if env.state.is_some() {
                // A picture: the clock stands still, so a toast stays for the shot.
                Deps::live(env.clients.clone()).with_test_clock()
            } else {
                Deps::live(env.clients.clone())
            }),
            state: ContainersState::new(env.target_handle.clone()).with_jobs(env.jobs.clone()),
            focus: cx.focus_handle(),
            ld: cx.new(ListDetailState::new),
            tab_sync: castle_kit::list_detail::TabSync::new(),
            list_scroll: UniformListScrollHandle::new(),
            scrolled_to: None,
            info_scroll: ScrollHandle::new(),
            filter_menu: false,
            menu_at: point(px(300.0), px(260.0)),
            tab_view: None,
            tab_state: None,
            new_ui: NewUi::default(),
            pending_state: env.state.clone(),
            screen: None,
            env,
        };
        if view.env.state.as_deref() == Some("loading") {
            // A picture of the loading line: the page asks for nothing, so it stays there.
            let _ = reduce(&mut view.state, ContainersAction::OnAppear);
            view.pending_state = None;
        } else if view.env.target.is_none() {
            let _ = reduce(&mut view.state, ContainersAction::OnAppear);
            view.pending_state = None;
            // No target because the machines failed, are absent or Colima is missing: the screen that says so, not "No target".
            view.screen = view
                .env
                .no_target
                .as_ref()
                .filter(|r| r.error().is_some())
                .map(|r| r.screen().to_string());
        } else {
            view.dispatch(ContainersAction::OnAppear, cx);
        }
        cx.subscribe(&view.ld, |this, _, _: &ListDetailEvent, cx| {
            // The bar's tab now, not the one the event carries: an event that waited may be stale.
            let have = Tab::ALL
                .iter()
                .position(|t| *t == this.state.tab)
                .unwrap_or(0);
            if let Some(want) = this.tab_sync.heard(&this.ld, have, cx) {
                if let Some(t) = Tab::ALL.get(want) {
                    this.dispatch(ContainersAction::SelectTab(*t), cx);
                }
            }
        })
        .detach();
        window.focus(&view.focus, cx);
        view
    }

    pub(super) fn dispatch(&mut self, action: ContainersAction, cx: &mut Context<Self>) {
        let loaded = matches!(action, ContainersAction::Loaded(_));
        let tab_action = match &action {
            ContainersAction::Tabs(a) => Some(a.clone()),
            _ => None,
        };
        let effects = reduce(&mut self.state, action);
        self.after(effects, cx);
        self.tell_tab(tab_action, cx);
        if loaded {
            if let Some(name) = self.pending_state.take() {
                self.apply_state(&name, cx);
            }
        }
    }

    /// The container that is chosen alone, when one is.
    pub(super) fn chosen_container(&self) -> Option<&desk_model::Container> {
        match self.state.selection.single() {
            Some(RowKey::Container(id)) => self.state.container(id),
            _ => None,
        }
    }

    fn after(&mut self, effects: Effect<ContainersAction>, cx: &mut Context<Self>) {
        let at = Tab::ALL
            .iter()
            .position(|t| *t == self.state.tab)
            .unwrap_or(0);
        self.tab_sync.follow(&self.ld, at, cx);
        if !self.state.new.is_presented() && !self.new_ui.fields.borrow().is_empty() {
            // The sheet closed: the next one starts empty.
            self.new_ui = NewUi::default();
        }
        if let Some(sheet) = self.state.new.as_ref() {
            // Edit… on a failed row: the sheet opens with what was typed.
            if self.new_ui.fields.borrow().is_empty() && self.new_ui.prefill.is_empty() {
                self.new_ui = NewUi::from_form(&sheet.initial);
            }
        }
        self.runner
            .run_effect(effects, cx, |this, action, cx| this.dispatch(action, cx));
        cx.notify();
    }

    /// Reduces an action and drops its effects: a picture's way to reach a state without waiting on an engine.
    fn quiet(&mut self, action: ContainersAction) {
        let _ = reduce(&mut self.state, action);
    }

    /// Tells the open tab's view what its reducer just did (its kit widgets follow the state: log lines, the terminal's session).
    /// An action for a tab that is no longer there (its state went first) is not passed on.
    fn tell_tab(&mut self, action: Option<TabsAction>, cx: &mut Context<Self>) {
        let (Some(a), Some(t)) = (action, self.state.tabs.as_ref()) else {
            return;
        };
        let same = matches!(
            (&a, &t.tab),
            (TabsAction::Logs(_), ActiveTab::Logs(_))
                | (TabsAction::Terminal(_), ActiveTab::Terminal(_))
                | (TabsAction::Stats(_), ActiveTab::Stats(_))
                | (TabsAction::Files(_), ActiveTab::Files(_))
        );
        if same {
            cx.emit(super::tabs::TabEvent(a));
        }
    }

    /// A picture: the open tab's action without effects (the tab's invented lines, readings and folders).
    pub(super) fn tab_quiet(&mut self, action: TabsAction, cx: &mut Context<Self>) {
        self.quiet(ContainersAction::Tabs(action));
        cx.notify();
    }

    /// A picture: the open tab's made-up state goes in as an action (`TabsAction::Stage`), like any change.
    pub(super) fn tab_draw(&mut self, f: impl FnOnce(&mut TabsState), cx: &mut Context<Self>) {
        if let Some(mut made) = self.state.tabs.clone() {
            f(&mut made);
            self.dispatch(
                ContainersAction::Tabs(TabsAction::Stage(Box::new(made))),
                cx,
            );
        }
    }

    fn key_of(&self, name: &str) -> Option<RowKey> {
        self.state
            .containers
            .iter()
            .find(|c| c.name == name)
            .map(|c| RowKey::Container(c.id.clone()))
    }

    /// Puts the page in the named state (`--state`), after the list loaded.
    fn apply_state(&mut self, name: &str, cx: &mut Context<Self>) {
        use ContainersAction as A;
        let web = self.key_of("shop-web-1").or_else(|| {
            self.state
                .keys()
                .into_iter()
                .find(|k| matches!(k, RowKey::Container(_)))
        });
        let click = |key: RowKey, shift: bool| A::Click {
            key,
            mods: Mods { shift, ctrl: false },
        };
        match name {
            n if super::screens::is_screen(n) => {
                if n == "empty" || n == "empty-migrate" || n == "empty-not-target" {
                    self.quiet(A::Loaded(Ok(vec![])));
                }
                self.screen = Some(n.to_string());
            }
            n if super::tabs::tab_of_state(n).is_some() => {
                if let (Some(k), Some(tab)) = (web.clone(), super::tabs::tab_of_state(n)) {
                    self.quiet(click(k, false));
                    self.quiet(A::SelectTab(tab));
                    self.tab_state = Some(n.to_string());
                }
            }
            "list" | "hover" | "group-hover" => {}
            "running" => self.quiet(A::SetFilter(Filter::Running)),
            "busy-row" => {
                if let Some(k) = web {
                    self.quiet(A::Act {
                        keys: vec![k],
                        action: desk_model::ContainerAction::Stop,
                    });
                }
            }
            "collapsed" => {
                for p in ["blog", "metrics", "shop"] {
                    self.quiet(A::ToggleProject(p.into()));
                }
            }
            "many" => {
                let order = self.state.keys();
                if order.len() > 6 {
                    self.dispatch(click(order[1].clone(), false), cx);
                    self.dispatch(click(order[6].clone(), true), cx);
                }
            }
            "sorted-created" => self.quiet(A::SetSort(SortKey::Created)),
            "stopped-by-status" => self.quiet(A::SetSort(SortKey::Status)),
            "inactive-none-active" => {
                let mut list = self.state.containers.clone();
                for c in &mut list {
                    c.state = desk_model::ContainerState::Exited;
                }
                self.quiet(A::Loaded(Ok(list)));
                self.quiet(A::ToggleInactive);
            }
            "inactive-project" => {
                let mut list = self.state.containers.clone();
                for c in &mut list {
                    if c.compose_project.as_deref() == Some("blog") {
                        c.state = desk_model::ContainerState::Exited;
                    }
                }
                self.quiet(A::Loaded(Ok(list)));
                self.quiet(A::ToggleInactive);
            }
            "long-names" => {
                let mut list = self.state.containers.clone();
                for (i, c) in list.iter_mut().enumerate().take(6) {
                    c.name = format!(
                        "{}-with-a-very-long-service-name-that-does-not-fit-{i}",
                        c.name
                    );
                    c.image = format!(
                        "registry.example.com/team/{}:2026.12.10-release-candidate",
                        c.image
                    );
                }
                self.quiet(A::Loaded(Ok(list)));
            }
            "error" => {
                let e = DeskError::new(ErrorCode::CommandFailed, "Could not load containers")
                    .with_recovery("Docker on default does not answer. Restart the machine.");
                self.quiet(A::Loaded(Err(e)));
            }
            "delete-confirm" => {
                if let Some(k) = web {
                    self.quiet(click(k, false));
                    self.quiet(A::AskRemove(vec![]));
                }
            }
            "multi-delete-confirm" => {
                let order = self.state.keys();
                if order.len() > 4 {
                    self.quiet(click(order[1].clone(), false));
                    self.quiet(click(order[3].clone(), true));
                    self.quiet(A::AskRemove(vec![]));
                }
            }
            "unreachable" => {
                let e = DeskError::new(ErrorCode::HostUnreachable, "prod-1 does not answer")
                    .with_recovery("Check the network and try again");
                self.quiet(A::Loaded(Err(e)));
            }
            "selected" => {
                if let Some(k) = web {
                    self.dispatch(click(k, false), cx);
                }
            }
            "project-selected" => self.dispatch(click(RowKey::Project("shop".into()), false), cx),
            "multi" => {
                let order = self.state.keys();
                if order.len() > 4 {
                    self.dispatch(click(order[1].clone(), false), cx);
                    self.dispatch(click(order[4].clone(), true), cx);
                }
            }
            "search" => self.quiet(A::SetSearch("nginx".into())),
            "search-none" => self.quiet(A::SetSearch("zzz".into())),
            "inactive-open" => self.quiet(A::ToggleInactive),
            "removed" => {
                if let Some(k) = self.key_of("cache") {
                    self.quiet(click(k.clone(), false));
                    let id = if let RowKey::Container(id) = &k {
                        id.clone()
                    } else {
                        String::new()
                    };
                    // The container disappears outside the app.
                    let mut list = self.state.containers.clone();
                    list.retain(|c| c.id != id);
                    self.quiet(A::Loaded(Ok(list)));
                    self.state.detail = Detail::Removed("cache".into());
                }
            }
            "toast" => self.quiet(A::Copy {
                label: "ID".into(),
                text: String::new(),
            }),
            "menu-row" => {
                if let Some(k) = web {
                    self.dispatch(A::OpenMenu(k), cx);
                }
            }
            "menu-project" => self.dispatch(A::OpenMenu(RowKey::Project("shop".into())), cx),
            "menu-filter" => self.filter_menu = true,
            "confirm-remove" => {
                if let Some(k) = web {
                    self.quiet(click(k, false));
                    self.quiet(A::AskRemove(vec![]));
                }
            }
            "confirm-remove-many" => {
                let order = self.state.keys();
                if order.len() > 4 {
                    self.quiet(click(order[1].clone(), false));
                    self.quiet(click(order[3].clone(), true));
                    self.quiet(A::AskRemove(vec![]));
                }
            }
            n if n.starts_with("new-") => self.apply_new_state(n),
            _ => {}
        }
        // A state that selects a container needs its detail: ask for it as a person's click would.
        cx.notify();
    }

    #[allow(clippy::field_reassign_with_default)]
    fn apply_new_state(&mut self, name: &str) {
        use desk_state::containers::NewAction as N;
        use ContainersAction as A;
        self.quiet(A::OpenNew(None));
        let mut form = NewForm::default();
        form.image = "nginx:1.27".into();
        form.name = "web".into();
        match name {
            "new-sheet" => {}
            "new-filled" => {
                self.new_ui = NewUi {
                    ports: 1,
                    env: 1,
                    volumes: 1,
                    // The Swift picture shows unless-stopped.
                    restart: 2,
                    ..NewUi::default()
                };
                self.new_ui.prefill = vec![
                    ("image".into(), "postgres:17".into()),
                    ("name".into(), "db".into()),
                    ("port-0-host".into(), "5432".into()),
                    ("port-0-container".into(), "5432".into()),
                    ("env-0-key".into(), "POSTGRES_PASSWORD".into()),
                    ("env-0-value".into(), "example".into()),
                    ("volume-0-source".into(), "pgdata".into()),
                    ("volume-0-target".into(), "/var/lib/postgresql/data".into()),
                ];
            }
            "new-name-taken" => {
                self.new_ui.prefill = vec![
                    ("image".into(), "nginx:1.27".into()),
                    ("name".into(), "cache".into()),
                ];
                if let Some(sheet) = self.state.new.as_mut() {
                    sheet.name_problem =
                        Some("A container named cache already exists on default.".into());
                }
            }
            // The sheet is closed: its work shows as a row above the list (a picture's own store never runs the work).
            "new-job-pulling"
            | "new-job-creating"
            | "new-job-failed"
            | "new-job-start-failed"
            | "new-job-done" => {
                self.quiet(A::New(PresentationAction::Dismiss));
                self.show_job(name);
            }
            _ => {}
        }
        let _ = form;
        let _ = N::HelpTapped;
    }

    /// A picture: the New Container row in the list in one of its states, from a store that runs nothing.
    fn show_job(&mut self, name: &str) {
        use desk_model::PullProgress;
        use desk_state::jobs::{Jobs, JobsAction as J};
        let Some(target) = self.state.target() else {
            return;
        };
        let jobs = Jobs::manual(Deps::test().with_clients(self.env.clients.clone())).0;
        let form = NewForm {
            image: "nginx:1.27".into(),
            name: "web".into(),
            ..NewForm::default()
        };
        jobs.send(J::Start {
            kind: JobKind::NewContainer {
                form: Box::new(form),
                start: true,
            },
            target,
            host_name: "default".into(),
        });
        let id = jobs.state().jobs[0].id;
        match name {
            "new-job-pulling" => {
                for (layer, c, t) in [("a1", 40_000_000, 40_000_000), ("b2", 0, 80_000_000)] {
                    jobs.send(J::Pulled(
                        id,
                        PullProgress {
                            layer: Some(layer.into()),
                            status: "Downloading".into(),
                            current_bytes: Some(c),
                            total_bytes: Some(t),
                        },
                    ));
                }
                jobs.send(J::Pulled(
                    id,
                    PullProgress {
                        layer: Some("b2".into()),
                        status: "Downloading".into(),
                        current_bytes: Some(12_000_000),
                        total_bytes: Some(80_000_000),
                    },
                ));
            }
            "new-job-creating" => jobs.send(J::Words(id, "Starting…".into())),
            "new-job-failed" => jobs.send(J::Failed(
                id,
                DeskError::new(
                    ErrorCode::CommandFailed,
                    "Docker could not create the container",
                )
                .with_recovery("Check the image and try again"),
            )),
            "new-job-start-failed" => {
                jobs.send(J::Created(id, "x".into()));
                jobs.send(J::Failed(
                    id,
                    DeskError::new(ErrorCode::CommandFailed, "Port 8080 is already in use"),
                ));
            }
            _ => jobs.send(J::Succeeded(id, "Started web".into())),
        }
        self.state.jobs = jobs;
    }

    /// The view of the open tab: made when the page's tab child appears and kept while the child's key stays the same (a stream or a
    /// shell of a container that stopped or started is over, and the tab starts again). The state is the page's; the view keeps the kit
    /// widgets that draw it.
    pub(super) fn tab_body(
        &mut self,
        c: &desk_model::Container,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyView> {
        let key = match self.state.tabs.as_ref() {
            Some(t) if t.key.id == c.id => t.key.clone(),
            _ => {
                self.tab_view = None;
                return None;
            }
        };
        if !matches!(&self.tab_view, Some((k, _)) if *k == key) {
            let ctx = TabContext {
                page: cx.entity().downgrade(),
                state: self.tab_state.clone(),
            };
            let view = match key.tab {
                Tab::Logs => super::tabs::logs::view(ctx, window, cx),
                Tab::Terminal => super::tabs::terminal::view(ctx, window, cx),
                Tab::Stats => super::tabs::stats::view(ctx, window, cx),
                Tab::Files => super::tabs::files::view(ctx, window, cx),
                Tab::Info => return None,
            };
            self.tab_view = Some((key, view));
        }
        self.tab_view.as_ref().map(|(_, v)| v.clone())
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        use ContainersAction as A;
        let k = &ev.keystroke;
        let key = k.key.as_str();
        let m = &k.modifiers;
        let ctrl = m.control || m.platform;
        let typing = self.search_editor().is_focused(window, cx);
        if self.state.new.is_presented() || self.state.confirm.is_presented() {
            return;
        }
        match (key, ctrl) {
            ("escape", _) => {
                if self.state.menu.is_some() || self.filter_menu {
                    self.filter_menu = false;
                    self.dispatch(A::CloseMenu, cx);
                } else if typing {
                    window.focus(&self.focus, cx);
                }
            }
            ("f", true) => self.search_editor().focus(window, cx),
            ("n", true) => self.dispatch(A::OpenNew(None), cx),
            _ if typing => {}
            ("a", true) => self.dispatch(A::SelectAll, cx),
            ("down", false) => self.dispatch(A::Move(1), cx),
            ("up", false) => self.dispatch(A::Move(-1), cx),
            ("delete" | "backspace", _) => {
                if m.shift {
                    self.dispatch(A::RemoveNow(vec![]), cx)
                } else {
                    self.dispatch(A::AskRemove(vec![]), cx)
                }
            }
            ("s", false) => {
                let running = self
                    .state
                    .containers_of(self.state.selection.ids())
                    .iter()
                    .any(|c| c.state.is_running());
                let action = if running {
                    ContainerAction::Stop
                } else {
                    ContainerAction::Start
                };
                self.dispatch(
                    A::Act {
                        keys: vec![],
                        action,
                    },
                    cx,
                )
            }
            ("r", false) => self.dispatch(
                A::Act {
                    keys: vec![],
                    action: ContainerAction::Restart,
                },
                cx,
            ),
            ("p", false) => self.dispatch(
                A::Act {
                    keys: vec![],
                    action: ContainerAction::Pause,
                },
                cx,
            ),
            ("k", false) => self.dispatch(
                A::Act {
                    keys: vec![],
                    action: ContainerAction::Kill,
                },
                cx,
            ),
            _ => {}
        }
    }

    pub(super) fn search_editor(&self) -> castle_kit::FieldEditor {
        self.search.clone()
    }
}

impl Focusable for ContainersView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ContainersView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        // The search field's words drive the list.
        let editor = self.search_editor();
        let typed = editor.value(cx);
        if typed != self.state.search {
            cx.defer_in(window, move |this, _, cx| {
                this.dispatch(ContainersAction::SetSearch(typed), cx)
            });
        }
        let head = self.head(cx);
        let screen = match (&self.screen, &self.state.phase) {
            (Some(n), _) => Some(n.clone()),
            (None, Phase::Ready) if self.state.containers.is_empty() => Some("empty".to_string()),
            _ => None,
        };
        let body = match &self.state.phase {
            _ if screen.is_some() => self.screen_view(&screen.unwrap_or_default(), window, cx),
            Phase::NoTarget => self.message(
                "containers.no-target",
                "No target",
                "Choose one in the toolbar.",
                None,
                cx,
            ),
            Phase::Loading => self.loading(cx),
            Phase::Failed(e) => self.failed(e.clone(), window, cx),
            Phase::Ready => self.split(window, cx),
        };
        let mut root = div()
            .id("containers.page")
            .key_context("Containers")
            // A Tab stop: the keyboard reaches the list (Up and Down choose, Return opens) without a click first (finding H7).
            .track_focus(&self.focus.clone().tab_stop(true))
            .on_key_down(
                cx.listener(|this, ev: &KeyDownEvent, window, cx| this.on_key(ev, window, cx)),
            )
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(page_fill(&theme))
            .child(head)
            .child(div().flex_1().min_h_0().child(body))
            .child(castle_kit::focus_edge(
                "containers-page-edge",
                self.focus.is_focused(window) && castle_kit::keyboard_navigation::is_navigating(cx),
                0.0,
                &theme,
                window,
                cx,
            ));
        if self.filter_menu || self.state.menu.is_some() {
            root = root.child(
                div()
                    .id("containers.menu.backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseDownEvent, _, cx| {
                            this.filter_menu = false;
                            this.dispatch(ContainersAction::CloseMenu, cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _: &MouseDownEvent, _, cx| {
                            this.filter_menu = false;
                            this.dispatch(ContainersAction::CloseMenu, cx);
                        }),
                    ),
            );
        }
        if let Some(menu) = self.context_menu(cx) {
            root = root.child(deferred(
                anchored()
                    .position(self.menu_at)
                    .snap_to_window_with_margin(px(8.0))
                    .child(menu),
            ));
        }
        if let Some(text) = self.state.toast.clone() {
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(metrics::S24))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        toast(text.clone(), &theme)
                            .test_id("containers.toast")
                            .text(text),
                    ),
            );
        }
        let current = if self.state.confirm.is_presented() {
            Some(SheetKind::Confirm)
        } else if self.state.new.is_presented() {
            Some(SheetKind::New)
        } else {
            None
        };
        let view = cx.entity();
        let snapshot = (
            self.state.confirm.as_ref().cloned(),
            self.state.new.as_ref().cloned(),
            self.state.host(),
            self.state.target(),
        );
        let new_ui = self.new_ui.clone();
        if let Some(sheet) = sheet_host(
            "containers.sheet",
            current,
            &theme,
            window,
            cx,
            move |kind, window, cx| {
                super::sheets::build(kind, &snapshot, &new_ui, &view, window, cx)
            },
        ) {
            root = root.child(sheet);
        }
        root.test_id("page.containers")
            .focus(&self.focus)
            .text("Containers")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::TargetId;
    use gpui::{TestAppContext, VisualTestContext};

    /// CASE-FR3-12 (the freeze of `keys-containers-tabs`): a key moves the tab bar and, before the bar's event is heard, an action of the
    /// page runs (a tab's view sends one as it appears). The page used to put the bar back where its own state was, and then answer the
    /// two events one after the other, each undoing the other, for ever: the window never answered again. A watchdog ends the run if it
    /// loops, because a loop inside the window's own update cannot fail by itself.
    #[gpui::test]
    fn case_fr3_12_a_key_and_an_action_that_cross_leave_the_tab_the_person_chose(
        cx: &mut TestAppContext,
    ) {
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = done.clone();
        std::thread::spawn(move || {
            for _ in 0..600 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                if flag.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
            }
            eprintln!("FROZEN: the tab bar and the page undo each other for ever");
            std::process::abort();
        });
        cx.executor().allow_parking();
        cx.update(|cx| {
            cx.set_global(castle_kit::Theme::new(castle_tokens::Appearance::Light));
            crate::init(cx, castle_tokens::Appearance::Light).expect("the kit starts");
        });
        let world = desk_fakes::World::load("busy-20").unwrap();
        let target = TargetId::colima("default");
        let env = PageEnv {
            clients: world.clients(),
            world: crate::WorldInfo {
                name: world.name().to_string(),
                summary: world.summary(),
            },
            target: Some(target.clone()),
            target_handle: desk_state::Shared::new(Some(target)),
            no_target: None,
            state: None,
            toolbar: crate::shell::ToolbarSlots::new(),
            jobs: Default::default(),
        };
        let (view, vcx): (_, &mut VisualTestContext) =
            cx.add_window_view(move |window, cx| ContainersView::new(env, window, cx));
        vcx.run_until_parked();
        let logs = Tab::ALL.iter().position(|t| *t == Tab::Logs).unwrap();
        let last = Tab::ALL.len() - 1;
        assert_ne!(logs, last);
        view.update(vcx, |v, cx| {
            v.dispatch(ContainersAction::SelectTab(Tab::Logs), cx)
        });
        vcx.run_until_parked();
        // The key moves the bar, then the page's action runs before the bar's event is heard.
        view.update(vcx, |v, cx| {
            let ld = v.ld.clone();
            ld.update(cx, |s, cx| s.set_tab(last, cx));
            v.dispatch(ContainersAction::SelectTab(Tab::Logs), cx);
        });
        vcx.run_until_parked();
        view.read_with(vcx, |v, cx| {
            assert_eq!(v.state.tab, Tab::ALL[last], "the page has the person's tab");
            assert_eq!(v.ld.read(cx).tab(), last, "and so does the bar");
        });
        done.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}
