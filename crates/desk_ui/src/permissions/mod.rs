// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Docker permission page (Linux): shown when the app cannot use `/var/run/docker.sock`. It explains why in plain words and shows
//! the exact commands to copy; it never runs `sudo` or anything else. Spec: `docs/spec-linux-platform.md` (linux-S16..S24).
//!
//! It keeps the three names every page folder exports (`view`, `DRIVER_IDS`, `STATES`) so the picture tool and the driver treat it
//! like a page, but it has no sidebar item: the app shows it when the Docker target of this machine is not reachable.

mod probe;

use crate::runtime::EffectRunner;
use crate::settings::ui;
use crate::PageEnv;
use castle_kit::{
    surface::SurfaceExt as _, test_id::TestIdExt as _, text_style, Button, ButtonRole, ButtonSize,
    ThemeExt as _,
};
use castle_tokens::{color, metrics, shadow::SurfaceLevel, TextStyle};
use desk_state::compose::Reducer as _;
use desk_state::permissions::{
    commands, diagnose, rootless_commands, CommandLine, Connect, Delegate, Diagnosis, Facts,
    FactsSource, FixedFacts, Permissions, PermissionsAction, PermissionsState, Phase,
};
use desk_state::Deps;
use gpui::{div, prelude::*, px, AnyElement, AnyView, App, Context, IntoElement, Render, Window};
use std::sync::Arc;

pub use probe::{read_facts, Sources};

/// Every test id the page puts on screen. The `permissions.command.*` and `permissions.copy.*` ids exist for the commands the facts
/// call for (`add-user`, `new-group`, ...), so the list names the ones every state of the page draws plus the rootless pair.
pub const DRIVER_IDS: &[&str] = &[
    "page.permissions",
    "permissions.lead",
    "permissions.body",
    "permissions.check-again",
    "permissions.command.rootless-setup",
    "permissions.copy.rootless-setup",
    "permissions.command.rootless-context",
    "permissions.copy.rootless-context",
];

/// The names `castle_render --state <name>` would accept for this page (see `fixture`).
pub const STATES: &[&str] = &[
    "docker-group",
    "new-login",
    "no-docker",
    "stopped",
    "reachable",
];

/// Facts for a named state: what the pictures and the tests show without a real socket.
pub fn fixture(name: &str) -> Option<Facts> {
    let facts = |connect, listed, session| Facts {
        user: Some("alex".into()),
        connect,
        group_exists: true,
        listed_in_group: listed,
        session_has_group: session,
        rootless_socket: None,
    };
    Some(match name {
        "docker-group" => facts(Connect::Denied, false, false),
        "new-login" => facts(Connect::Denied, true, false),
        "no-docker" => facts(Connect::Missing, false, false),
        "stopped" => facts(Connect::Refused, false, false),
        "reachable" => facts(Connect::Ok, true, true),
        _ => return None,
    })
}

/// The words for a diagnosis: the lead line and the explanation under it.
pub fn words(d: &Diagnosis) -> (String, String) {
    let (lead, body) = match d {
        Diagnosis::NotInGroup => (
            "Docker needs a permission",
            "Colima Desk can't use Docker's socket at /var/run/docker.sock. Your account isn't in the docker group, so Linux keeps the \
             socket to root. Add yourself to the group, then log in again. Colima Desk never runs these commands for you.",
        ),
        Diagnosis::NeedsNewLogin => (
            "Log in again to use Docker",
            "You are in the docker group, but this session started before that. Log out and back in, or run the command below in a \
             terminal and start Colima Desk from it.",
        ),
        Diagnosis::NoDocker => (
            "Docker isn't running here",
            "There is no Docker socket at /var/run/docker.sock. Install Docker Engine from your distribution if it is missing, then start it. \
             Colima Desk never runs these commands for you.",
        ),
        Diagnosis::DaemonStopped => (
            "Docker is stopped",
            "The Docker socket is there but nothing answers on it. Start Docker, then check again.",
        ),
        Diagnosis::Reachable => (
            "Docker is reachable",
            "Colima Desk can use /var/run/docker.sock. There is nothing to change.",
        ),
        Diagnosis::Other(m) => return ("Docker can't be reached".into(), format!("The socket at /var/run/docker.sock answered with: {m}.")),
    };
    (lead.into(), body.into())
}

pub struct PermissionsView {
    state: PermissionsState,
    reducer: Permissions,
    /// Made on the first dispatch, when there is a context to take GPUI's clock from.
    runner: Option<EffectRunner<PermissionsAction>>,
}

impl PermissionsView {
    /// A page that reads the real system now, and again on Check again.
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self::with_sources(Sources::system(), cx)
    }

    /// A page that shows these facts (a picture, a test); Check again shows them again.
    pub fn with_facts(facts: Facts) -> Self {
        Self {
            state: PermissionsState {
                phase: Phase::Done(facts.clone()),
                copied: None,
            },
            reducer: Permissions::new(Arc::new(FixedFacts(facts))),
            runner: None,
        }
    }

    /// A page that reads these sources.
    pub fn with_sources(sources: Sources, cx: &mut Context<Self>) -> Self {
        Self::reading(Arc::new(sources), cx)
    }

    fn reading(source: Arc<dyn FactsSource>, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            state: PermissionsState::default(),
            reducer: Permissions::new(source),
            runner: None,
        };
        this.dispatch(PermissionsAction::Check, cx);
        this
    }

    pub fn state(&self) -> &PermissionsState {
        &self.state
    }

    pub fn dispatch(&mut self, action: PermissionsAction, cx: &mut Context<Self>) {
        // The reducer is pure: the facts are read and the mark is timed by effects the runner carries out, off the UI thread. What it
        // asks of the host (the clipboard) is a delegate, done here.
        if let PermissionsAction::Delegate(Delegate::Copy(text)) = &action {
            ui::copy_to_clipboard(cx, text);
        }
        let effect = self.reducer.reduce(&mut self.state, action);
        self.runner
            .get_or_insert_with(|| EffectRunner::with_deps(page_deps(cx)))
            .run_effect(effect, cx, |this, action, cx| this.dispatch(action, cx));
        cx.notify();
    }

    fn command_box(
        &self,
        c: &CommandLine,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let id = c.id;
        let copied = self.state.copied == Some(id);
        let copy = Button::new(format!("copy-{id}"), ButtonRole::Secondary)
            .size(ButtonSize::Regular)
            .label(if copied { "Copied" } else { "Copy" })
            .on_click(
                cx.listener(move |this, _, _, cx| this.dispatch(PermissionsAction::Copy(id), cx)),
            )
            .build(window, cx)
            .test_id(format!("permissions.copy.{id}"))
            .text(if copied { "Copied" } else { "Copy" });
        div()
            .flex()
            .flex_col()
            .gap(px(metrics::S4))
            .child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::TEXT3))
                    .child(c.label),
            )
            .child(
                div()
                    .surface(SurfaceLevel::Card, &theme)
                    .px(px(metrics::S12))
                    .py(px(metrics::S8))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(metrics::S12))
                    .child(
                        text_style(div(), TextStyle::Mono)
                            .text_color(theme.color(&color::TEXT))
                            .child(c.text.clone())
                            .test_id(format!("permissions.command.{id}"))
                            .text(c.text.clone()),
                    )
                    .child(copy),
            )
            .into_any_element()
    }
}

impl Render for PermissionsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let mut column = div()
            .w_full()
            .max_w(px(560.0))
            .flex()
            .flex_col()
            .gap(px(metrics::S12));
        column = column.child(
            text_style(div(), TextStyle::Title)
                .text_color(theme.color(&color::TEXT))
                .child("Docker permission"),
        );
        match self.state.phase.clone() {
            Phase::Checking => {
                column = column.child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT2))
                        .child("Checking the Docker socket…"),
                );
            }
            Phase::Done(facts) => {
                let diagnosis = diagnose(&facts);
                let (lead, body) = words(&diagnosis);
                column = column
                    .child(
                        text_style(div(), TextStyle::CalloutSemibold)
                            .text_color(theme.color(&color::TEXT))
                            .child(lead.clone())
                            .test_id("permissions.lead")
                            .text(lead),
                    )
                    .child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT2))
                            .child(body.clone())
                            .test_id("permissions.body")
                            .text(body),
                    );
                if let Some(path) = &facts.rootless_socket {
                    column = column.child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT2))
                            .child(format!("A Docker that runs as you was found at {path}."))
                            .test_id("permissions.rootless-found")
                            .text(path.clone()),
                    );
                }
                for c in commands(&facts) {
                    column = column.child(self.command_box(&c, window, cx));
                }
                let check = Button::new("check-again", ButtonRole::Primary)
                    .label("Check again")
                    .on_click(
                        cx.listener(|this, _, _, cx| this.dispatch(PermissionsAction::Check, cx)),
                    )
                    .build(window, cx)
                    .test_id("permissions.check-again")
                    .text("Check again");
                column = column.child(div().flex().flex_row().mt(px(metrics::S4)).child(check));
                if diagnosis != Diagnosis::Reachable {
                    column = column
                        .child(
                            text_style(div(), TextStyle::CaptionSemibold)
                                .text_color(theme.color(&color::TEXT3))
                                .mt(px(metrics::S16))
                                .child("Or run Docker as yourself"),
                        )
                        .child(
                            text_style(div(), TextStyle::Body)
                                .text_color(theme.color(&color::TEXT2))
                                .child("Rootless Docker needs no group and no root. Run these in a terminal."),
                        );
                    for c in rootless_commands() {
                        column = column.child(self.command_box(&c, window, cx));
                    }
                }
            }
        }
        div()
            .size_full()
            .bg(theme.color(&color::PAGE))
            .p(px(metrics::size::PAGE_MARGIN))
            .child(column)
            .test_id("page.permissions")
            .text("Docker permission")
    }
}

/// The page's effects touch only the clock (the clients stay unset: touching one panics, naming it), and the clock sleeps on GPUI's
/// executor so a headless test can move it.
fn page_deps(cx: &App) -> Deps {
    Deps::test().with_clock(Arc::new(ui::GpuiClock::new(cx)))
}

/// The page's view. With `env.state` set to one of [`STATES`] it shows that state's facts; otherwise it reads the real system.
pub fn view(env: &PageEnv, _window: &mut Window, cx: &mut App) -> AnyView {
    match env.state.as_deref().and_then(fixture) {
        Some(facts) => cx.new(|_| PermissionsView::with_facts(facts)).into(),
        None => cx.new(PermissionsView::new).into(),
    }
}
