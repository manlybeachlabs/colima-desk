// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The first run view: state and reducer in `desk_state::first_run`.

use crate::runtime::EffectRunner;
use crate::settings::ui;
use crate::PageEnv;
use castle_kit::{
    forms::FormRow, pill, test_id::TestIdExt as _, text_style, ButtonRole, EmptyState, Theme,
    ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{DeskError, ErrorCode, TargetId};
use desk_state::first_run::{
    self, EngineKind, EngineState, FirstRunAction as A, FirstRunState, Load, LocalEngine,
};
use gpui::{div, prelude::*, px, AnyElement, App, Context, Entity, IntoElement, Render, Window};

pub const STATES: &[&str] = &[
    "all-ready",
    "mixed",
    "docker-only",
    "no-machine",
    "checking",
    "loading",
    "error",
    "not-running",
    "choosing",
    // The install steps in place (spec install-colima), over a world without Colima.
    "install-plan",
    "install-run",
    "install-fail",
    "install-done",
];

fn engine(kind: EngineKind, name: &str, socket: &str, state: EngineState) -> LocalEngine {
    LocalEngine {
        kind,
        name: name.into(),
        socket: socket.into(),
        state,
        target: match kind {
            EngineKind::Colima => TargetId::colima(name),
            _ => TargetId::new(format!("docker/{socket}")),
        },
    }
}

fn running(v: &str) -> EngineState {
    EngineState::Running {
        version: Some(v.into()),
    }
}

fn sample(name: &str) -> Option<FirstRunState> {
    let mut s = FirstRunState::new();
    s.load = Load::Loaded;
    let docker = engine(
        EngineKind::Docker,
        "Docker",
        "unix:///var/run/docker.sock",
        running("29.4.1"),
    );
    let rootless = engine(
        EngineKind::RootlessDocker,
        "Rootless Docker",
        "unix:///run/user/1000/docker.sock",
        running("29.4.1"),
    );
    let podman = engine(
        EngineKind::Podman,
        "Podman",
        "unix:///run/user/1000/podman/podman.sock",
        running("5.6.2"),
    );
    let colima = engine(
        EngineKind::Colima,
        "default",
        "unix:///home/dev/.colima/default/docker.sock",
        running("29.4.1"),
    );
    match name {
        "all-ready" => s.engines = vec![docker, rootless, podman, colima],
        "mixed" => {
            s.engines = vec![
                engine(
                    EngineKind::Docker,
                    "Docker",
                    "unix:///var/run/docker.sock",
                    EngineState::NotRunning,
                ),
                podman,
                engine(
                    EngineKind::Colima,
                    "default",
                    "unix:///home/dev/.colima/default/docker.sock",
                    EngineState::Starting,
                ),
                engine(
                    EngineKind::Colima,
                    "work",
                    "unix:///home/dev/.colima/work/docker.sock",
                    EngineState::NotRunning,
                ),
            ]
        }
        // A Linux host with Docker and no Colima (H3): Docker is the one suggested engine.
        "docker-only" | "install-plan" | "install-run" | "install-fail" | "install-done" => {
            s.colima_missing = true;
            s.installing = name.starts_with("install-");
            s.engines = vec![
                docker,
                engine(
                    EngineKind::Podman,
                    "Podman",
                    "unix:///run/user/1000/podman/podman.sock",
                    EngineState::NotRunning,
                ),
            ]
        }
        "not-running" => {
            s.engines = vec![engine(
                EngineKind::Docker,
                "Docker",
                "unix:///var/run/docker.sock",
                EngineState::NotRunning,
            )];
            s.toast =
                Some("Docker is not running. Start it yourself, then press Check Again.".into());
        }
        "choosing" => {
            s.engines = vec![docker, podman];
            s.choosing = Some("docker".into());
        }
        "no-machine" => {}
        "checking" | "loading" => s.load = Load::Loading,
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

const LEAD: &str = "Colima Desk works with the engine you already have. It found these on this computer. Pick the one to start with; you can change it any time. Nothing is installed or started for you.";

impl Render for FirstRunView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let this = cx.entity();
        let body = match &self.state.load {
            Load::Loading => ui::loading("first-run.loading", "Looking at this computer…", &theme),
            Load::Failed(e) => ui::error_screen(
                "first-run.error",
                "Colima Desk could not look at this computer",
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

impl FirstRunView {
    /// The Colima row of a computer without Colima: "Not installed" and Install… (spec install-S12).
    fn colima_missing_row(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let state = pill("Not installed", Tone::Orange, None, theme)
            .test_id("first-run.state-colima")
            .text("Not installed");
        let install = ui::small_button(
            "first-run.install",
            "Install…",
            ButtonRole::Primary,
            window,
            cx,
            send(this, A::InstallTapped),
        );
        FormRow::new("first-run.row-colima", "Colima".to_string())
            .help("Runs the Linux machines that hold your containers.".to_string())
            .control(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .child(state)
                    .child(install),
            )
            .build(cx)
    }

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
            "Back to the Engines",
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
        let tile = div()
            .size(px(96.0))
            .flex_none()
            .child(ui::app_icon(96.0))
            .test_id("first-run.app-icon");
        let head = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(metrics::S4))
            .child(tile)
            .child(
                text_style(div(), TextStyle::LargeTitle)
                    .text_size(px(34.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.color(&color::TEXT))
                    .pt(px(metrics::S8))
                    .pb(px(metrics::S8))
                    .child("Welcome to Colima Desk"),
            )
            .child(
                div().max_w(px(520.0)).text_center().child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT2))
                        .child(LEAD)
                        .test_id("first-run.lead")
                        .text(LEAD),
                ),
            );
        let list: AnyElement = if self.state.engines.is_empty() {
            EmptyState::new("first-run.none", "No engine found")
                .glyph("box")
                .message("Docker, Podman and Colima are not running here. Start one and press Check Again, or add a remote host.")
                .into_any_element()
        } else {
            let n = self.state.engines.len() + usize::from(self.state.colima_missing);
            let mut rows = vec![];
            for (i, e) in self.state.engines.iter().enumerate() {
                rows.push(self.engine_row(this, theme, e, i + 1 < n, window, cx));
            }
            if self.state.colima_missing {
                rows.push(self.colima_missing_row(this, theme, window, cx));
            }
            div()
                .w_full()
                .max_w(px(520.0))
                .child(ui::group("Engines on this computer", theme, rows))
                .test_id("first-run.engines")
                .into_any_element()
        };
        let again = ui::small_button(
            "first-run.check-again",
            "Check Again",
            ButtonRole::Secondary,
            window,
            cx,
            send(this, A::CheckAgain),
        );
        let remote = ui::small_button(
            "first-run.add-remote",
            "Add a Remote Host…",
            ButtonRole::Secondary,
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
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(metrics::S16))
            .p(px(metrics::size::PAGE_MARGIN))
            .child(head)
            .child(list)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .child(remote)
                    .child(again)
                    .child(skip),
            )
            .children(self.state.colima_missing.then(|| {
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::TEXT3))
                    .child("Install… opens the same steps as the Machines page, with every command shown before it runs.")
                    .test_id("first-run.install-note")
            }))
            .into_any_element()
    }

    fn engine_row(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        e: &LocalEngine,
        divider: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let key = e.key();
        let tone = match e.state {
            EngineState::Running { .. } => Tone::Green,
            EngineState::Starting => Tone::Orange,
            EngineState::NotRunning => Tone::Gray,
        };
        let state = pill(&e.state.words(), tone, None, theme)
            .test_id(format!("first-run.state-{key}"))
            .text(e.state.words());
        let busy = self.state.choosing.as_deref() == Some(key.as_str());
        let id = format!("first-run.use-{key}");
        let use_button = ui::small_button(
            id,
            if busy { "Opening…" } else { "Use" },
            if self.state.suggested().as_deref() == Some(key.as_str()) {
                ButtonRole::Primary
            } else {
                ButtonRole::Secondary
            },
            window,
            cx,
            send(this, A::UseTapped(key.clone())),
        );
        let title = match e.kind {
            EngineKind::Colima => format!("Colima · {}", e.name),
            k => k.title().to_string(),
        };
        let control = div()
            .flex()
            .items_center()
            .gap(px(metrics::S8))
            .child(state)
            .child(use_button);
        FormRow::new(format!("first-run.row-{key}"), title)
            .help(e.socket.clone())
            .divider(divider)
            .control(control)
            .build(cx)
    }
}
