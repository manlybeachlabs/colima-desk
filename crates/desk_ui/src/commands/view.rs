// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Commands view: state, builder and reducer in `desk_state::commands`.

use crate::runtime::EffectRunner;
use crate::settings::ui;
use crate::PageEnv;
use castle_kit::{
    icon, pill, scroll_area, symbols::Weight, test_id::TestIdExt as _, text_style, ButtonRole,
    EmptyState, Theme, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{
    ContainerRuntime, DeskError, ErrorCode, Machine, MachineConfig, MachineStatus, TargetId,
};
use desk_state::commands::{
    self, CommandGroup, CommandItem, CommandsAction as A, CommandsState, GetStarted, Phase, Shown,
    StoppedBanner,
};
use desk_state::Shared;
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Entity, IntoElement, Render, ScrollHandle,
    Window,
};

pub const STATES: &[&str] = &[
    "default",
    "loading",
    "no-machine",
    "none-create",
    "stopped",
    "stopped-start",
    "kubernetes",
    "containerd",
    "long-command",
    "error",
    "not-installed",
    "in-use",
    "differs",
    "differs-other-app",
    "docker-computer",
];

fn machine(name: &str, status: MachineStatus) -> Machine {
    let mut m = Machine::new(name, status);
    m.cpus = 2;
    m.memory_bytes = 4 << 30;
    m.disk_bytes = 100 << 30;
    m.docker_socket = Some(format!("/home/dev/.colima/{name}/docker.sock"));
    m
}

fn loaded(m: Machine, cfg: MachineConfig, context: Option<&str>) -> CommandsState {
    let mut s = CommandsState::new(Shared::new(Some(TargetId::colima(&m.name))));
    s.groups = commands::machine_groups(&m, &cfg);
    s.shown = Some(Shown::Machine(m));
    s.phase = Phase::Loaded;
    s.docker_context = context.map(Into::into);
    s
}

/// A fixed state for a named picture (no effects run): the Swift `CommandsFixtures`.
fn named(name: &str) -> Option<CommandsState> {
    let run = machine("default", MachineStatus::Running);
    let cfg = MachineConfig::new("default");
    let none = || CommandsState::new(Shared::new(None));
    Some(match name {
        "default" => loaded(run, cfg, None),
        "loading" => {
            let mut s = none();
            s.phase = Phase::Loading;
            s
        }
        "no-machine" | "none-create" => none(),
        "stopped" => loaded(machine("default", MachineStatus::Stopped), cfg, None),
        "stopped-start" => loaded(
            machine("default", MachineStatus::Stopped),
            cfg,
            Some("colima-work"),
        ),
        "kubernetes" => {
            let mut c = cfg;
            c.kubernetes = true;
            c.kubernetes_version = Some("v1.33.4+k3s1".into());
            loaded(run, c, None)
        }
        "containerd" => {
            let mut c = cfg;
            c.runtime = ContainerRuntime::Containerd;
            loaded(run, c, None)
        }
        "long-command" => {
            let mut c = MachineConfig::new("client-project");
            c.mounts = vec![
                desk_model::MachineMount {
                    location: "/home/dev/work/client-project/services/api".into(),
                    writable: true,
                },
                desk_model::MachineMount {
                    location: "/home/dev/work/shared libraries/common".into(),
                    writable: false,
                },
            ];
            c.dns = vec!["10.0.0.2".into(), "10.0.0.3".into()];
            c.hostname = Some("client-project.internal.example".into());
            loaded(machine("client-project", MachineStatus::Running), c, None)
        }
        "error" => {
            let mut s = none();
            s.phase = Phase::Failed(
                DeskError::new(ErrorCode::CommandFailed, "Colima did not answer")
                    .with_recovery("Run colima status in Terminal"),
            );
            s
        }
        "not-installed" => {
            let mut s = none();
            s.phase = Phase::NotInstalled;
            s
        }
        "in-use" => loaded(run, cfg, Some("colima")),
        "differs" => loaded(run, cfg, Some("colima-work")),
        "differs-other-app" => loaded(run, cfg, Some("default")),
        // This computer's own Docker engine, no Colima (E7): the Docker group alone, built with its socket.
        "docker-computer" => {
            let endpoint = "unix:///var/run/docker.sock";
            let mut s = CommandsState::new(Shared::new(Some(TargetId::new(format!(
                "docker/{endpoint}"
            )))));
            s.groups = commands::docker_target_groups("Docker", endpoint);
            s.shown = Some(Shown::Docker {
                name: "Docker".into(),
                endpoint: endpoint.into(),
            });
            s.phase = Phase::Loaded;
            s
        }
        _ => return None,
    })
}

pub struct CommandsView {
    state: CommandsState,
    runner: EffectRunner<A>,
    scroll: ScrollHandle,
    toolbar: crate::shell::ToolbarSlots,
    /// Why the shell has no target (Colima is not installed, there is no machine…): the page says the same.
    no_target: Option<desk_state::shell::NoTarget>,
}

impl CommandsView {
    pub fn new(env: &PageEnv, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            state: CommandsState::new(env.target_handle.clone()),
            runner: EffectRunner::for_page(env),
            scroll: ScrollHandle::new(),
            toolbar: env.toolbar.clone(),
            no_target: env.no_target.clone(),
        };
        match env.state.as_deref().and_then(named) {
            Some(s) => this.state = s,
            None => this.dispatch(A::OnAppear, cx),
        }
        this
    }

    fn dispatch(&mut self, action: A, cx: &mut Context<Self>) {
        let effects = commands::reduce(&mut self.state, action);
        self.runner
            .run(effects, cx, |this, action, cx| this.dispatch(action, cx));
        cx.notify();
    }
}

type Press = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static>;

fn send(this: &Entity<CommandsView>, action: A) -> Press {
    let this = this.clone();
    Box::new(move |_, _, cx| this.update(cx, |s, cx| s.dispatch(action.clone(), cx)))
}

impl Render for CommandsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The machine's state after the picker, as the Swift page's toolbar says it ("running").
        self.toolbar.set_subtitle(self.state.subtitle(), cx);
        let theme = cx.theme();
        let this = cx.entity();
        let colima_missing = matches!(self.no_target, Some(desk_state::shell::NoTarget::NoColima));
        let phase = match &self.state.phase {
            // No target because Colima is not installed: say that, not "No machine yet".
            Phase::NoTarget if colima_missing => &Phase::NotInstalled,
            p => p,
        };
        let body: AnyElement = match phase {
            Phase::NoTarget => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    EmptyState::new("commands.no-machine", "No machine yet")
                        .glyph("terminal")
                        .message("Create a machine and its commands show up here.")
                        .action("Create a Machine…", {
                            let t = this.clone();
                            move |_, _, cx| {
                                t.update(cx, |s, cx| s.dispatch(A::CreateMachineTapped, cx))
                            }
                        }),
                )
                .test_id("commands.no-machine")
                .into_any_element(),
            Phase::Loading => ui::loading("commands.loading", "Loading commands", &theme),
            Phase::Failed(e) => ui::error_screen(
                "commands.error",
                "Can't read the machine",
                &e.message,
                e.recovery.as_deref(),
                send(&this, A::RetryTapped),
                window,
                cx,
            ),
            // The shared "Colima is not installed" screen: Install Colima ends the row, Check Again stands beside it.
            Phase::NotInstalled => {
                let retry = send(&this, A::RetryTapped);
                let retry: crate::screens::Press = std::rc::Rc::new(move |e, w, a| retry(e, w, a));
                crate::screens::draw(
                    crate::screens::no_colima("commands.not-installed"),
                    "commands.not-installed",
                    window,
                    cx,
                    &|_| retry.clone(),
                )
            }
            Phase::Loaded => self.loaded(&this, &theme, window, cx),
        };
        div()
            .size_full()
            .bg(ui::page_bg(&theme))
            .child(body)
            .test_id("page.commands")
            .text("Commands")
    }
}

fn t(
    theme: &Theme,
    style: TextStyle,
    ink: &'static castle_tokens::ColorToken,
    s: impl Into<gpui::SharedString>,
) -> gpui::Div {
    text_style(div(), style)
        .text_color(theme.color(ink))
        .child(s.into())
}

/// A command or an address in the mono face. The face's `//` and `///` ligatures stay off: in `unix:///tmp/...` they draw the three
/// slashes with wide gaps.
fn code(
    theme: &Theme,
    ink: &'static castle_tokens::ColorToken,
    s: impl Into<gpui::SharedString>,
) -> gpui::Div {
    t(theme, TextStyle::Mono, ink, s).font_features(gpui::FontFeatures(std::sync::Arc::new(vec![
        ("calt".to_string(), 0),
        ("liga".to_string(), 0),
    ])))
}

impl CommandsView {
    fn loaded(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let st = &self.state;
        let mut col = div()
            .w_full()
            .max_w(px(720.0))
            .flex()
            .flex_col()
            .gap(px(metrics::S24));
        if let Some(banner) = st.stopped_banner() {
            col = col.child(self.banner(this, theme, &banner, window, cx));
        }
        if let Some(gs) = st.get_started() {
            col = col.child(self.get_started(this, theme, &gs, window, cx));
        }
        if let Some(p) = &st.problem {
            col = col.child(
                t(theme, TextStyle::Body, &color::RED_INK, p.clone())
                    .test_id("commands.problem")
                    .text(p.clone()),
            );
        }
        for g in st.visible_groups() {
            col = col.child(self.group(this, theme, &g, window, cx));
        }
        let bg = ui::page_bg(theme);
        scroll_area(
            "commands.scroll",
            &self.scroll,
            Some(bg),
            [div()
                .w_full()
                .px(px(metrics::size::PAGE_MARGIN))
                .pb(px(metrics::S24))
                .pt(px(metrics::S16))
                .child(col)
                .into_any_element()],
        )
        .into_any_element()
    }

    fn banner(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        banner: &StoppedBanner,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let failed = matches!(banner, StoppedBanner::Failed(_));
        let (fill, mark) = if failed {
            (&color::RED_BG, &color::RED)
        } else {
            (&color::ORANGE_BG, &color::ORANGE)
        };
        let mut row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(metrics::S12))
            .p(px(metrics::S12))
            .rounded(px(metrics::RADIUS_CARD))
            .bg(theme.color(fill))
            // Swift's `NoticeBox` here holds only the sentence and a Start button: no symbol, so the Lucide mark stays.
            .child(
                icon(
                    if failed {
                        "octagon-x-fill"
                    } else {
                        "triangle-alert-fill"
                    },
                    16.0,
                    theme.color(mark),
                )
                .lucide(),
            )
            .child(
                div().flex_1().child(
                    t(theme, TextStyle::Body, &color::TEXT, banner.sentence())
                        .test_id("commands.stopped-line")
                        .text(banner.sentence()),
                ),
            );
        if let Some(title) = banner.button() {
            row = row.child(ui::small_button(
                "commands.start",
                &title,
                ButtonRole::Primary,
                window,
                cx,
                send(this, A::StartTapped),
            ));
        }
        row.test_id("commands.stopped-note").into_any_element()
    }

    fn get_started(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        gs: &GetStarted,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let st = &self.state;
        let mut sentence = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(metrics::S8))
            .child(
                t(theme, TextStyle::Body, &color::TEXT, gs.sentence())
                    .test_id("commands.docker-target")
                    .text(gs.sentence()),
            );
        sentence = match gs {
            GetStarted::InUse(_) => sentence.child(
                pill("In use", Tone::Green, None, theme)
                    .test_id("commands.docker-in-use")
                    .text("In use"),
            ),
            GetStarted::Waiting(_) => sentence.child(
                pill("Waiting", Tone::Orange, None, theme)
                    .test_id("commands.docker-waiting")
                    .text("Waiting"),
            ),
            GetStarted::Differs { machine, .. } | GetStarted::Elsewhere { machine, .. } => sentence
                .child(ui::small_button(
                    "commands.docker-use",
                    &format!("Use {machine} for docker"),
                    ButtonRole::Secondary,
                    window,
                    cx,
                    send(this, A::UseForDockerTapped),
                )),
        };
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(metrics::S8))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    // Swift `GetStartedView`: `.font(.system(size: CastleScale.callout))`.
                    .child(
                        icon("sparkles", 15.0, theme.color(&color::TEXT2))
                            .point(15.0)
                            .weight(Weight::Regular),
                    )
                    .child(t(theme, TextStyle::Title, &color::TEXT, "Get started")),
            )
            .child(sentence);
        for item in commands::get_started() {
            col = col.child(self.item(this, theme, &item, window, cx));
        }
        if let Some((line, value)) = st.socket_line() {
            let socket_copied = st.copied.as_deref() == Some("docker-sock-host");
            let copy = ui::small_button_glyph(
                "commands.socket-copy",
                if socket_copied { "Copied" } else { "Copy" },
                if socket_copied { "check" } else { "copy" },
                ButtonRole::Secondary,
                window,
                cx,
                send(
                    this,
                    A::CopyTapped {
                        id: "docker-sock-host".into(),
                        command: value.clone(),
                    },
                ),
            );
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::S4))
                    .child(
                        t(theme, TextStyle::Body, &color::TEXT2, line)
                            .test_id("commands.socket-line"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(metrics::S8))
                            .child(
                                // The same grey chip as every other command on the page.
                                div()
                                    .min_w_0()
                                    .px(px(metrics::S8))
                                    .py(px(metrics::S4))
                                    .rounded(px(metrics::RADIUS_CONTROL))
                                    .bg(theme.color(&color::FILL2))
                                    .child(
                                        code(theme, &color::TEXT, value.clone())
                                            .test_id("commands.socket-value")
                                            .text(value),
                                    )
                                    .test_id("commands.socket-chip"),
                            )
                            .child(copy),
                    )
                    .test_id("commands.socket"),
            );
        }
        col.test_id("commands.get-started").into_any_element()
    }

    fn group(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        g: &CommandGroup,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(metrics::S8))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    // Swift `GroupView`: `group.symbol` (shippingbox, terminal, helm) at callout 15. The Kubernetes group's own mark is helm.
                    .child({
                        let glyph = icon(g.icon, 15.0, theme.color(&color::TEXT2))
                            .point(15.0)
                            .weight(Weight::Regular);
                        if g.id == "kubernetes" {
                            glyph.symbol("helm")
                        } else {
                            glyph
                        }
                    })
                    .child(
                        t(theme, TextStyle::Title, &color::TEXT, g.title.clone())
                            .test_id(format!("commands.group-{}", g.id))
                            .text(g.title.clone()),
                    ),
            )
            .child(
                t(theme, TextStyle::Body, &color::TEXT2, g.line.clone())
                    .test_id(format!("commands.group-{}-line", g.id)),
            );
        for item in &g.items {
            col = col.child(self.item(this, theme, item, window, cx));
        }
        col.into_any_element()
    }

    /// One copyable command: its name, a line of help, the command and Copy.
    fn item(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        item: &CommandItem,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let copied = self.state.copied.as_deref() == Some(item.id.as_str());
        let copy = ui::small_button_glyph(
            format!("commands.copy-{}", item.id),
            if copied { "Copied" } else { "Copy" },
            if copied { "check" } else { "copy" },
            ButtonRole::Secondary,
            window,
            cx,
            send(
                this,
                A::CopyTapped {
                    id: item.id.clone(),
                    command: item.command.clone(),
                },
            ),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(metrics::S4))
            .pt(px(metrics::S8))
            .child(t(
                theme,
                TextStyle::BodySemibold,
                &color::TEXT,
                item.name.clone(),
            ))
            .child(t(theme, TextStyle::Body, &color::TEXT2, item.line.clone()))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(metrics::S8))
                    .child(
                        div()
                            .min_w_0()
                            .px(px(metrics::S8))
                            .py(px(metrics::S4))
                            .rounded(px(metrics::RADIUS_CONTROL))
                            .bg(theme.color(&color::FILL2))
                            .child(code(theme, &color::TEXT, item.command.clone()))
                            .test_id(format!("commands.text-{}", item.id))
                            .text(item.command.clone()),
                    )
                    .child(copy),
            )
            .into_any_element()
    }
}
