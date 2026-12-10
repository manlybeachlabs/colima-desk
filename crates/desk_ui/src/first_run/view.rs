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
        "docker-only" => {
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
}

impl FirstRunView {
    pub fn new(env: &PageEnv, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            state: FirstRunState::new(),
            runner: EffectRunner::for_page(env),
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
            let n = self.state.engines.len();
            let mut rows = vec![];
            for (i, e) in self.state.engines.iter().enumerate() {
                rows.push(self.engine_row(this, theme, e, i + 1 < n, window, cx));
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
