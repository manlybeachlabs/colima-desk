// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The first run view: state and reducer in `desk_state::first_run`.
//!
//! The app opens on the engine that runs, so this page is only seen while it looks (a moment) and when nothing runs. On a Mac it is the
//! Swift app's three steps (`Sources/FeatureFirstRun`: Colima is installed, A machine for Docker, docker commands in Terminal) with the
//! "Other engines on this Mac" the person has below; on Linux it is the list of engines. One button is the green one: the thing to do.

use crate::runtime::EffectRunner;
use crate::settings::ui;
use crate::PageEnv;
use castle_kit::{
    charts::meter, forms::FormRow, icon, pill, test_id::TestIdExt as _, text_style, Button,
    ButtonRole, ButtonSize, Theme, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{DeskContext, DeskError, ErrorCode, TargetId};
use desk_state::first_run::{
    self, names::EngineKind, EngineState, FirstRunAction as A, FirstRunState, Load, LocalEngine,
    Primary, Working,
};
use gpui::{div, prelude::*, px, AnyElement, App, Context, Entity, IntoElement, Render, Window};

pub const STATES: &[&str] = &[
    // The Mac: Swift's three steps.
    "all-ready",
    "no-machine",
    "machine-stopped",
    "starting",
    "creating",
    "create-failed",
    "docker-not-colima",
    "colima-missing",
    "no-brew",
    "owner",
    // Linux: the engines.
    "linux-owner",
    "linux-no-machine",
    // Every system.
    "checking",
    "toast",
    "loading",
    "error",
    // The install steps in place (spec install-colima), over a world without Colima.
    "install-plan",
    "install-run",
    "install-fail",
    "install-done",
];

fn engine(
    kind: EngineKind,
    name: &str,
    detail: &str,
    path: &str,
    state: EngineState,
) -> LocalEngine {
    LocalEngine {
        kind,
        name: name.into(),
        detail: detail.into(),
        socket: format!("unix://{path}"),
        state,
        target: match kind {
            EngineKind::Colima => TargetId::colima(name.trim_start_matches("Colima · ")),
            _ => TargetId::new(format!("docker/unix://{path}")),
        },
        context: None,
        current: false,
    }
}

fn colima(machine: &str, state: EngineState) -> LocalEngine {
    engine(
        EngineKind::Colima,
        &format!("Colima · {machine}"),
        &format!("~/.colima/{machine}/docker.sock"),
        &format!("/Users/name/.colima/{machine}/docker.sock"),
        state,
    )
}

fn contexts(current: &str, colima_too: bool) -> Vec<DeskContext> {
    let mut v = vec![DeskContext {
        name: "default".into(),
        endpoint: "unix:///var/run/docker.sock".into(),
        is_current: current == "default",
    }];
    if colima_too {
        v.push(DeskContext {
            name: "colima".into(),
            endpoint: "unix:///Users/name/.colima/default/docker.sock".into(),
            is_current: current == "colima",
        });
    }
    v
}

/// The owner's other engines, none of them running.
fn owner_others(home: &str) -> Vec<LocalEngine> {
    let stopped = || EngineState::NotRunning;
    vec![
        engine(
            EngineKind::Docker,
            "Docker",
            "System Docker socket · /var/run/docker.sock",
            "/var/run/docker.sock",
            stopped(),
        ),
        engine(
            EngineKind::OrbStack,
            "OrbStack",
            "~/.orbstack/run/docker.sock",
            &format!("{home}/.orbstack/run/docker.sock"),
            stopped(),
        ),
        engine(
            EngineKind::Other,
            "arcbox",
            "~/.arcbox/run/docker.sock",
            &format!("{home}/.arcbox/run/docker.sock"),
            stopped(),
        ),
        engine(
            EngineKind::Other,
            "kiri",
            "~/.kiri/run/docker.sock",
            &format!("{home}/.kiri/run/docker.sock"),
            stopped(),
        ),
    ]
}

fn sample(name: &str) -> Option<FirstRunState> {
    let mut s = FirstRunState::new();
    s.load = Load::Loaded;
    s.mac = true;
    s.brew = true;
    s.colima_path = Some("/opt/homebrew/bin/colima".into());
    s.contexts = contexts("default", false);
    let stopped = || colima("default", EngineState::NotRunning);
    match name {
        // Colima installed with the default machine running: the app is opening on it (the page is there for a moment).
        "all-ready" => {
            s.engines = vec![colima("default", EngineState::Running { version: None })];
            s.contexts = contexts("colima", true);
            s.opening = Some("colima/default".into());
        }
        "no-machine" => {}
        "machine-stopped" => s.engines = vec![stopped()],
        "starting" => {
            s.engines = vec![stopped()];
            s.working = Some(Working {
                creating: false,
                machine: "default".into(),
                line: Some("starting colima".into()),
                fraction: None,
            });
        }
        "creating" => {
            s.working = Some(Working {
                creating: true,
                machine: "default".into(),
                line: Some("Downloading disk image… 42% of 300 MiB".into()),
                fraction: Some(0.42),
            });
        }
        "create-failed" => {
            s.work_error =
                Some("Couldn't create default: error starting vm: exit status 1.".into());
        }
        "docker-not-colima" => {
            s.engines = vec![stopped()];
            s.contexts = contexts("default", true);
        }
        "colima-missing" | "install-plan" | "install-run" | "install-fail" | "install-done" => {
            s.colima_missing = true;
            s.colima_path = None;
            s.installing = name.starts_with("install-");
        }
        "no-brew" => {
            s.colima_missing = true;
            s.colima_path = None;
            s.brew = false;
        }
        // The owner's computer, nothing running: Colima's default machine is stopped, and four other engines are found.
        "owner" => {
            s.engines = owner_others("/Users/name");
            s.engines.push(stopped());
        }
        "linux-owner" => {
            s.mac = false;
            s.brew = false;
            s.engines = owner_others("/home/quin");
            s.engines.push(stopped());
        }
        "linux-no-machine" => {
            s.mac = false;
            s.engines = owner_others("/home/quin")[..1].to_vec();
        }
        "toast" => {
            s.engines = vec![stopped()];
            s.toast = Some("Couldn't start default: colima exited with status 1.".into());
        }
        "checking" => {
            s.engines = vec![stopped()];
            s.checking = true;
        }
        "loading" => s.load = Load::Loading,
        "error" => {
            s.load = Load::Failed(
                DeskError::new(ErrorCode::CommandFailed, "The engines could not be read")
                    .with_recovery("Check that the app may read your user's sockets"),
            )
        }
        _ => return None,
    }
    Some(s)
}

pub struct FirstRunView {
    state: FirstRunState,
    runner: EffectRunner<A>,
    /// The install steps, built the first time Install… is pressed.
    install: Option<Entity<crate::install::InstallView>>,
    install_seed: Option<String>,
    clients: desk_model::DeskClients,
    navigator: desk_state::Navigator,
    _sub: Option<gpui::Subscription>,
}

impl FirstRunView {
    pub fn new(env: &PageEnv, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            state: FirstRunState::new(),
            runner: EffectRunner::for_page(env),
            install: None,
            install_seed: env.state.clone().filter(|n| n.starts_with("install-")),
            clients: env.clients.clone(),
            navigator: env.toolbar.navigator(),
            _sub: None,
        };
        match env.state.as_deref().and_then(sample) {
            Some(s) => this.state = s,
            None => this.dispatch(A::OnAppear, cx),
        }
        this
    }

    fn dispatch(&mut self, action: A, cx: &mut Context<Self>) {
        let effects = first_run::reduce(&mut self.state, action);
        self.runner
            .run(effects, cx, |this, action, cx| this.dispatch(action, cx));
        cx.notify();
    }
}

type Press = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static>;

fn send(this: &Entity<FirstRunView>, action: A) -> Press {
    let this = this.clone();
    Box::new(move |_, _, cx| this.update(cx, |s, cx| s.dispatch(action.clone(), cx)))
}

/// The Swift lead (Mac).
const MAC_LEAD: &str = "Colima runs Docker inside a small Linux machine on your Mac. You can see the machine, and docker works only while it runs. Each machine has its own containers, images, volumes and networks.";
/// The lead when nothing runs on a Linux computer.
const LINUX_LEAD: &str = "Colima Desk opens on the engine that runs, and you can change it any time from the top of the window. Nothing runs on this computer yet. Nothing is installed or started for you.";

fn is_mac_host(state: &FirstRunState) -> bool {
    // Before the look ends the page does not know the computer; the window's own system stands in for the words.
    state.mac || (state.load != Load::Loaded && castle_kit::key_chord::Platform::current().is_mac())
}

impl Render for FirstRunView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let this = cx.entity();
        let this_computer = if is_mac_host(&self.state) {
            "this Mac"
        } else {
            "this computer"
        };
        let body = match &self.state.load {
            Load::Loading => ui::loading(
                "first-run.loading",
                &format!("Looking at {this_computer}…"),
                &theme,
            ),
            Load::Failed(e) => ui::error_screen(
                "first-run.error",
                &format!("Colima Desk could not look at {this_computer}"),
                &e.message,
                e.recovery.as_deref(),
                send(&this, A::CheckAgain),
                window,
                cx,
            ),
            Load::Loaded if self.state.installing => self.installing(&this, &theme, window, cx),
            Load::Loaded => self.loaded(&this, &theme, window, cx),
        };
        let mut root = div()
            .relative()
            .size_full()
            .bg(ui::page_bg(&theme))
            .child(body);
        if let Some(t) = &self.state.toast {
            root = root.child(ui::toast_overlay(t, &theme));
        }
        root.test_id("page.first_run").text("First run")
    }
}

/// A small button that can be dimmed.
#[allow(clippy::too_many_arguments)]
fn button(
    id: &str,
    label: &str,
    role: ButtonRole,
    disabled: bool,
    loading: bool,
    size: ButtonSize,
    window: &mut Window,
    cx: &mut App,
    on_click: Press,
) -> AnyElement {
    Button::new(id.to_string(), role)
        .size(size)
        .label(label.to_string())
        .disabled(disabled)
        .loading(loading)
        .on_click(on_click)
        .build(window, cx)
        .test_id(id.to_string())
        .text(label.to_string())
        .into_any_element()
}

fn role_of(primary: bool) -> ButtonRole {
    if primary {
        ButtonRole::Primary
    } else {
        ButtonRole::Secondary
    }
}

/// A row that tests can find by id.
fn tagged(id: &'static str, row: AnyElement) -> AnyElement {
    div().w_full().child(row).test_id(id).into_any_element()
}

/// The card of the steps (Swift's `RowsCard`): no title.
fn card(theme: &Theme, rows: Vec<AnyElement>) -> gpui::Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(px(metrics::RADIUS_CARD))
        .bg(theme.color(&color::CARD))
        .border(px(0.5))
        .border_color(theme.color(&color::SEP))
        .children(rows)
}

fn caption(text: String, ink: &castle_tokens::ColorToken, theme: &Theme) -> gpui::Div {
    text_style(div(), TextStyle::Caption)
        .text_color(theme.color(ink))
        .child(text)
}

impl FirstRunView {
    /// The install steps in place of the engines, with the way back.
    fn installing(
        &mut self,
        this: &Entity<Self>,
        theme: &Theme,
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
            self._sub = Some(cx.subscribe(
                &view,
                |this, _, ev: &crate::install::InstallViewEvent, cx| {
                    // Colima is there (or the person goes on to a machine): the engines are read again.
                    if matches!(ev, crate::install::InstallViewEvent::CreateMachine) {
                        this.install = None;
                        this.dispatch(A::InstallClosed, cx);
                    }
                },
            ));
            self.install = Some(view);
        }
        let back = ui::small_button(
            "first-run.install-back",
            "Back",
            ButtonRole::Plain,
            window,
            cx,
            {
                let this = this.clone();
                move |_, _, cx| {
                    this.update(cx, |s, cx| {
                        s.install = None;
                        s.dispatch(A::InstallClosed, cx)
                    })
                }
            },
        );
        let view = self.install.clone().expect("the install view");
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(metrics::S16))
                    .pt(px(metrics::S12))
                    .flex()
                    .child(back),
            )
            .child(div().flex_1().min_h_0().child(view))
            .text_color(theme.color(&color::TEXT))
            .into_any_element()
    }

    fn loaded(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let st = &self.state;
        let tile = div()
            .size(px(64.0))
            .flex_none()
            .child(ui::app_icon(64.0))
            .test_id("first-run.app-icon");
        let lead = if st.mac { MAC_LEAD } else { LINUX_LEAD };
        let head = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(metrics::S4))
            .child(tile)
            .child(
                text_style(div(), TextStyle::LargeTitle)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.color(&color::TEXT))
                    .pt(px(metrics::S4))
                    .child("Welcome to Colima Desk"),
            )
            .child(
                div().max_w(px(520.0)).text_center().child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT2))
                        .child(lead)
                        .test_id("first-run.lead")
                        .text(lead),
                ),
            );
        let primary = st.primary();
        let list: AnyElement = if st.mac {
            self.mac_steps(this, theme, primary.as_ref(), window, cx)
        } else {
            self.engine_list(this, theme, primary.as_ref(), window, cx)
        };
        let mut column = div()
            .w_full()
            .max_w(px(520.0))
            .flex()
            .flex_col()
            .gap(px(metrics::S16))
            .child(list);
        // The engines of this Mac that are not Colima: named, with what to do. (Linux lists them in its one list.)
        if st.mac && st.others().next().is_some() {
            let n = st.others().count();
            let rows = st
                .others()
                .enumerate()
                .map(|(i, e)| self.engine_row(e, i + 1 < n && i > 0 || i > 0, theme, cx))
                .collect();
            column = column.child(
                ui::group("Other engines on this Mac", theme, rows).test_id("first-run.others"),
            );
        }
        let again = button(
            "first-run.check-again",
            "Check Again",
            role_of(primary == Some(Primary::CheckAgain)),
            false,
            st.checking,
            ButtonSize::Small,
            window,
            cx,
            send(this, A::CheckAgain),
        );
        let remote = button(
            "first-run.add-remote",
            "Add a Remote Host…",
            ButtonRole::Secondary,
            false,
            false,
            ButtonSize::Small,
            window,
            cx,
            send(this, A::AddRemoteHost),
        );
        let skip = ui::small_button(
            "first-run.skip",
            "Skip for Now",
            ButtonRole::Plain,
            window,
            cx,
            send(this, A::SkipTapped),
        );
        let mut footer = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(metrics::S12))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .child(remote)
                    .child(again)
                    .child(skip),
            );
        // The app is opening on an engine that runs: say which, and the Mac's Get Started waits with its spinner.
        if let Some(open) = st.engines.iter().find(|e| Some(e.key()) == st.opening) {
            let words = format!("Opening {}…", open.name);
            footer = footer.child(
                caption(words.clone(), &color::TEXT2, theme)
                    .test_id("first-run.opening")
                    .text(words),
            );
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(metrics::S24))
            .p(px(metrics::size::PAGE_MARGIN))
            .child(head)
            .child(column)
            .child(footer)
            .into_any_element()
    }

    /// The Mac: Swift's three steps.
    fn mac_steps(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        primary: Option<&Primary>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let st = &self.state;
        let done = |id: &str| {
            icon("circle-check-fill", 16.0, theme.color(&color::GREEN_INK))
                .test_id(id.to_string())
                .text("Done")
                .into_any_element()
        };
        // 1. Colima is installed.
        let colima_row = {
            let row = FormRow::new("first-run.step-colima", "Colima is installed").divider(false);
            let row = if st.colima_missing {
                let install = button(
                    "first-run.install",
                    st.install_label(),
                    role_of(primary == Some(&Primary::Install)),
                    false,
                    false,
                    ButtonSize::Small,
                    window,
                    cx,
                    send(this, A::InstallTapped),
                );
                row.help("Not installed yet.").control(install)
            } else {
                row.help(st.colima_path.clone().unwrap_or_default())
                    .control(done("first-run.done-colima"))
            }
            .build(cx);
            tagged("first-run.step-colima", row)
        };
        // 2. A machine for Docker.
        let machine = st
            .machine_to_start()
            .or_else(|| st.machines().next())
            .cloned();
        let machine_done = machine.as_ref().is_some_and(|m| m.state.is_running());
        let open_step = !st.colima_missing;
        let machine_row = {
            let row = FormRow::new("first-run.step-machine", "A machine for Docker");
            let row = if st.working.is_some() {
                row
            } else if machine_done {
                let name = machine
                    .as_ref()
                    .and_then(|m| m.machine())
                    .unwrap_or("default");
                row.help(format!("{name} is ready."))
                    .control(done("first-run.done-machine"))
            } else if let Some(m) = &machine {
                let name = m.machine().unwrap_or("default").to_string();
                if m.state == EngineState::Starting {
                    row.help(format!("{name} is starting…"))
                } else {
                    let start = button(
                        "first-run.start",
                        &format!("Start {name}"),
                        role_of(primary == Some(&Primary::Start(name.clone()))),
                        false,
                        false,
                        ButtonSize::Small,
                        window,
                        cx,
                        send(this, A::StartMachine(name.clone())),
                    );
                    row.help(format!("{name} is stopped.")).control(start)
                }
            } else {
                let customize = button(
                    "first-run.customize",
                    "Customize…",
                    ButtonRole::Secondary,
                    !open_step,
                    false,
                    ButtonSize::Small,
                    window,
                    cx,
                    send(this, A::Customize),
                );
                let create = button(
                    "first-run.create-default",
                    if st.work_error.is_some() {
                        "Try Again"
                    } else {
                        "Create Default Machine"
                    },
                    role_of(primary == Some(&Primary::Create)),
                    !open_step,
                    false,
                    ButtonSize::Small,
                    window,
                    cx,
                    send(this, A::CreateDefault),
                );
                row.help("None yet.").control(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(metrics::S8))
                        .child(customize)
                        .child(create),
                )
            }
            .build(cx);
            tagged("first-run.step-machine", row)
        };
        let machine_extra: Option<AnyElement> = if let Some(w) = &st.working {
            Some(self.progress(w, theme))
        } else if let Some(error) = &st.work_error {
            Some(
                caption(error.clone(), &color::RED_INK, theme)
                    .test_id("first-run.create-failed")
                    .text(error.clone())
                    .into_any_element(),
            )
        } else if machine.is_none() && open_step {
            let text = st.create_caption();
            Some(
                caption(text.clone(), &color::TEXT2, theme)
                    .test_id("first-run.create-caption")
                    .text(text)
                    .into_any_element(),
            )
        } else {
            None
        };
        let machine_block = div()
            .flex()
            .flex_col()
            .child(machine_row)
            .children(machine_extra.map(|e| {
                div()
                    .px(px(metrics::size::GROUP_PADDING))
                    .pb(px(metrics::S8))
                    .child(e)
            }));
        // 3. docker commands in Terminal.
        let docker_done = st.docker_machine().is_some();
        let docker_row = {
            let row = FormRow::new("first-run.step-docker", "docker commands in Terminal")
                .help(st.docker_line());
            let row = if docker_done {
                row.control(done("first-run.done-docker"))
            } else {
                row.control(button(
                    "first-run.use-colima",
                    "Use Colima",
                    ButtonRole::Secondary,
                    st.colima_context().is_none(),
                    false,
                    ButtonSize::Small,
                    window,
                    cx,
                    send(this, A::UseColima),
                ))
            }
            .build(cx);
            tagged("first-run.step-docker", row)
        };
        let steps = card(
            theme,
            vec![colima_row, machine_block.into_any_element(), docker_row],
        )
        .test_id("first-run.steps");
        // Get Started: the app is opening, so it waits with its spinner; it never asks for a pick.
        let get_started = st.opening.is_some().then(|| {
            button(
                "first-run.get-started",
                "Get Started",
                ButtonRole::Primary,
                true,
                true,
                ButtonSize::Regular,
                window,
                cx,
                send(this, A::SkipTapped),
            )
        });
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(metrics::S16))
            .child(steps)
            .children(get_started)
            .into_any_element()
    }

    /// The machine being made or started, in place: Colima's last line and a bar.
    fn progress(&self, w: &Working, theme: &Theme) -> AnyElement {
        let title = if w.creating {
            format!("Creating {}…", w.machine)
        } else {
            format!("Starting {}…", w.machine)
        };
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(metrics::S4))
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT))
                    .child(title.clone()),
            )
            .child(match w.fraction {
                Some(f) => meter(f as f32, 6.0, theme).into_any_element(),
                None => {
                    castle_kit::charts::indeterminate_meter("first-run.progress-bar", 6.0, theme)
                        .into_any_element()
                }
            });
        let line = w.line.clone().unwrap_or_default();
        if !line.is_empty() {
            col = col.child(caption(line, &color::TEXT2, theme));
        }
        col.test_id("first-run.progress")
            .text(title)
            .into_any_element()
    }

    /// Linux: the engines of this computer in one list, with Colima's row among them.
    fn engine_list(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        primary: Option<&Primary>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let st = &self.state;
        let mut rows: Vec<AnyElement> = vec![];
        for e in st.others() {
            rows.push(self.engine_row(e, !rows.is_empty(), theme, cx));
        }
        for e in st.machines() {
            let name = e.machine().unwrap_or("default").to_string();
            let slug = e.slug();
            let mut help = e.detail.clone();
            let control = if let Some(w) = st
                .working
                .as_ref()
                .filter(|w| w.machine == name && !w.creating)
            {
                help = w.line.clone().unwrap_or_else(|| "Starting…".into());
                pill("Starting", Tone::Orange, None, theme)
                    .test_id(format!("first-run.state-{slug}"))
                    .text("Starting")
                    .into_any_element()
            } else {
                let state = pill(&e.state.words(), tone_of(&e.state), None, theme)
                    .test_id(format!("first-run.state-{slug}"))
                    .text(e.state.words());
                let mut c = div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .child(state);
                if e.state == EngineState::NotRunning {
                    // Every row has its own id (`first-run.start-<key>`). The plain `first-run.start` is the page's one main action: it
                    // wraps the button of the row that action starts, and no other (F2: two rows shared it and a press started the
                    // other machine).
                    let is_main = primary == Some(&Primary::Start(name.clone()));
                    let own = button(
                        &format!("first-run.start-{}", first_run::slug(&name)),
                        "Start",
                        role_of(is_main),
                        false,
                        false,
                        ButtonSize::Small,
                        window,
                        cx,
                        send(this, A::StartMachine(name.clone())),
                    );
                    c = c.child(if is_main {
                        div()
                            .child(own)
                            .test_id("first-run.start")
                            .into_any_element()
                    } else {
                        own
                    });
                }
                c.into_any_element()
            };
            rows.push(
                FormRow::new(format!("first-run.row-{slug}"), e.name.clone())
                    .help(help)
                    .divider(!rows.is_empty())
                    .control(control)
                    .build(cx),
            );
        }
        if st.colima_missing {
            let state = pill("Not installed", Tone::Orange, None, theme)
                .test_id("first-run.state-colima")
                .text("Not installed");
            let install = button(
                "first-run.install",
                st.install_label(),
                role_of(primary == Some(&Primary::Install)),
                false,
                false,
                ButtonSize::Small,
                window,
                cx,
                send(this, A::InstallTapped),
            );
            rows.push(
                FormRow::new("first-run.row-colima", "Colima")
                    .help("Runs the Linux machines that hold your containers.")
                    .divider(!rows.is_empty())
                    .control(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(metrics::S8))
                            .child(state)
                            .child(install),
                    )
                    .build(cx),
            );
        } else if st.no_machine() {
            let machine_working = st.working.as_ref().filter(|w| w.creating);
            let control: AnyElement = if machine_working.is_some() {
                pill("Creating", Tone::Orange, None, theme).into_any_element()
            } else {
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .child(button(
                        "first-run.customize",
                        "Customize…",
                        ButtonRole::Secondary,
                        false,
                        false,
                        ButtonSize::Small,
                        window,
                        cx,
                        send(this, A::Customize),
                    ))
                    .child(button(
                        "first-run.create-default",
                        if st.work_error.is_some() {
                            "Try Again"
                        } else {
                            "Create Default Machine"
                        },
                        role_of(primary == Some(&Primary::Create)),
                        false,
                        false,
                        ButtonSize::Small,
                        window,
                        cx,
                        send(this, A::CreateDefault),
                    ))
                    .into_any_element()
            };
            let help = match (&st.work_error, machine_working) {
                (_, Some(w)) => w.line.clone().unwrap_or_else(|| "Creating default…".into()),
                (Some(e), None) => e.clone(),
                (None, None) => format!("No machine yet.\n{}", st.create_caption()),
            };
            rows.push(
                FormRow::new("first-run.row-colima", "Colima")
                    .help(help)
                    .divider(!rows.is_empty())
                    .control(control)
                    .build(cx),
            );
        }
        ui::group("Engines on this computer", theme, rows)
            .test_id("first-run.engines")
            .into_any_element()
    }

    /// An engine that is not a Colima machine: its real name, the socket (and where it points), its state and, when it does not run,
    /// what to do. Never a button that does nothing.
    fn engine_row(&self, e: &LocalEngine, divider: bool, theme: &Theme, cx: &App) -> AnyElement {
        let slug = e.slug();
        let state = pill(&e.state.words(), tone_of(&e.state), None, theme)
            .test_id(format!("first-run.state-{slug}"))
            .text(e.state.words());
        let help = if e.state.is_running() {
            e.detail.clone()
        } else {
            format!("{}\n{}", e.detail, e.hint())
        };
        let said = format!("{} · {}", e.name, help.replace('\n', " · "));
        let row = FormRow::new(format!("first-run.row-{slug}"), e.name.clone())
            .help(help)
            .divider(divider)
            .control(state)
            .build(cx);
        div()
            .w_full()
            .child(row)
            .test_id(format!("first-run.row-{slug}"))
            .text(said)
            .into_any_element()
    }
}

fn tone_of(state: &EngineState) -> Tone {
    match state {
        EngineState::Running { .. } => Tone::Green,
        EngineState::Starting => Tone::Orange,
        EngineState::NotRunning => Tone::Gray,
    }
}
