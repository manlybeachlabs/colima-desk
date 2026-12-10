// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The launcher panel's view: one [`MenuBarState`], its reducer and the effects against the clients (docs/spec-linux-platform.md).

use super::position::PANEL_WIDTH;
use crate::runtime::EffectRunner;
use castle_kit::{
    button::{Button, ButtonRole, ButtonSize},
    floating::floating_panel,
    icon,
    test_id::TestIdExt as _,
    text_style, ThemeExt as _,
};
use castle_tokens::{color, color::Tone, metrics, Radius, TextStyle};
use desk_model::{DeskClients, MachineStatus};
use desk_state::menubar::{
    reduce, shortened, HostCommand, IconState, MachineRow, MenuBarAction, MenuBarState, Phase,
    NAME_LIMIT,
};
use gpui::{
    div, prelude::*, px, App, ClickEvent, Context, FocusHandle, Focusable, IntoElement,
    KeyDownEvent, Render, SharedString, Window,
};
use std::rc::Rc;

/// The height the window opens with (the content is about this tall with two machines); the window does not resize.
pub const ESTIMATED_HEIGHT: f32 = 300.0;

/// What the app gives the panel: where the commands that only the app can carry out go.
type OnCommand = Box<dyn Fn(HostCommand, &mut App)>;

pub struct PanelHost {
    pub on_command: OnCommand,
}

impl PanelHost {
    pub fn new(on_command: impl Fn(HostCommand, &mut App) + 'static) -> Self {
        Self {
            on_command: Box::new(on_command),
        }
    }
}

pub struct PanelView {
    state: MenuBarState,
    runner: EffectRunner<MenuBarAction>,
    host: Option<Rc<PanelHost>>,
    focus: FocusHandle,
    /// The window closed by itself already (focus lost or Escape): not twice.
    closing: bool,
    /// A picture of a named state: it keeps the first load on show.
    _subscription: Option<gpui::Subscription>,
}

impl PanelView {
    pub fn new(
        clients: DeskClients,
        state_name: Option<&str>,
        host: Option<Rc<PanelHost>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        // Closes on focus loss (linux-S32), but only for the real window (one with a host): a picture or a test window is never "active".
        let subscription = host.as_ref().map(|_| {
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.close(window, cx);
                }
            })
        });
        let _ = state_name;
        let mut this = Self {
            state: MenuBarState::default(),
            runner: EffectRunner::new(clients),
            host,
            focus,
            closing: false,
            _subscription: subscription,
        };
        this.dispatch(MenuBarAction::Opened, window, cx);
        this
    }

    /// The panel's state, for the app (the tray menu is drawn from the same one) and for tests.
    pub fn state(&self) -> &MenuBarState {
        &self.state
    }

    /// Sends an action (a press, or a reply from the tray menu). Carries out the effects and passes the host commands on.
    pub fn dispatch(&mut self, action: MenuBarAction, window: &mut Window, cx: &mut Context<Self>) {
        let effects = reduce(&mut self.state, action);
        self.runner.run(effects, cx, Self::deliver);
        self.drain(window, cx);
        cx.notify();
    }

    /// A reply of a client (the machines read, a start done). Replies never ask the app for anything, so they need no window.
    fn deliver(&mut self, action: MenuBarAction, cx: &mut Context<Self>) {
        let effects = reduce(&mut self.state, action);
        self.runner.run(effects, cx, Self::deliver);
        cx.notify();
    }

    fn drain(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for command in self.state.take_outbox() {
            match command {
                HostCommand::ClosePanel => self.close(window, cx),
                other => {
                    if let Some(host) = self.host.clone() {
                        (host.on_command)(other, cx);
                    }
                }
            }
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        self.closing = true;
        // The state hears of it through its action, as of every other change.
        self.dispatch(MenuBarAction::Closed, window, cx);
        // The window of a real panel goes; a picture's or a test's stays (it has no host).
        if self.host.is_some() {
            window.remove_window();
        }
        cx.notify();
    }

    fn press(
        action: MenuBarAction,
    ) -> impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) {
        move |this, _, window, cx| this.dispatch(action.clone(), window, cx)
    }
}

impl Focusable for PanelView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn tone(icon: IconState) -> Tone {
    match icon {
        IconState::Running => Tone::Green,
        IconState::Changing => Tone::Accent,
        IconState::Stopped => Tone::Gray,
        IconState::Error => Tone::Red,
    }
}

fn machine_tone(status: MachineStatus) -> Tone {
    match status {
        MachineStatus::Running => Tone::Green,
        MachineStatus::Starting | MachineStatus::Stopping => Tone::Accent,
        MachineStatus::Stopped => Tone::Gray,
        MachineStatus::Error => Tone::Red,
    }
}

impl Render for PanelView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let scale = window.scale_factor();
        let state = self.state.clone();
        let header_tone = tone(state.icon());

        let row = |id: &str,
                   glyph: &'static str,
                   label: &str,
                   action: MenuBarAction,
                   cx: &mut Context<Self>| {
            div()
                .id(SharedString::from(id.to_string()))
                .h(px(32.0))
                .px(px(metrics::S8))
                .flex()
                .items_center()
                .gap(px(metrics::S8))
                .rounded(px(metrics::RADIUS_CONTROL))
                .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
                .cursor_pointer()
                .child(icon(glyph, 16.0, theme.color(&color::TEXT2)))
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT))
                        .child(label.to_string()),
                )
                .on_click(cx.listener(Self::press(action)))
                .test_id(id.to_string())
                .text(label.to_string())
        };
        let separator = || {
            div()
                .h(px(metrics::size::HAIRLINE))
                .mx(px(metrics::S8))
                .my(px(metrics::S4))
                .bg(theme.color(&color::SEP))
        };
        let section_label = |text: &str| {
            text_style(div(), TextStyle::CaptionSemibold)
                .px(px(metrics::S8))
                .pt(px(metrics::S8))
                .pb(px(metrics::S4))
                .text_color(theme.color(&color::TEXT3))
                .child(text.to_string())
        };

        let mut body = div().flex().flex_col();
        // the header: a dot for the icon's state and the sentence
        body = body.child(
            div()
                .px(px(metrics::S8))
                .pt(px(metrics::S4))
                .pb(px(metrics::S8))
                .flex()
                .items_center()
                .gap(px(metrics::S8))
                .child(castle_kit::status_dot(header_tone, 8.0, &theme))
                .child(
                    text_style(div(), TextStyle::BodySemibold)
                        .text_color(theme.color(&color::TEXT))
                        .child(state.header()),
                )
                .test_id("menubar.header")
                .text(state.header()),
        );
        body = body.child(row(
            "menubar.open",
            "house",
            "Open Colima Desk",
            MenuBarAction::OpenPressed,
            cx,
        ));
        body = body.child(separator());

        match &state.phase {
            Phase::Idle | Phase::Loading if state.machines.is_empty() => {
                body = body.child(
                    text_style(div(), TextStyle::Body)
                        .px(px(metrics::S8))
                        .py(px(metrics::S8))
                        .text_color(theme.color(&color::TEXT3))
                        .child("Looking for machines…")
                        .test_id("menubar.loading")
                        .text("Looking for machines…"),
                );
            }
            Phase::Failed {
                message,
                not_installed,
            } => {
                let sentence = if *not_installed {
                    desk_model::install_colima_words().to_string()
                } else {
                    message.clone()
                };
                let retry = if *not_installed {
                    "Check Again"
                } else {
                    "Try Again"
                };
                body = body
                    .child(
                        text_style(div(), TextStyle::Body)
                            .px(px(metrics::S8))
                            .py(px(metrics::S4))
                            .text_color(theme.color(&color::TEXT2))
                            .child(sentence.clone())
                            .test_id("menubar.error")
                            .text(sentence),
                    )
                    .child(
                        div().px(px(metrics::S8)).py(px(metrics::S4)).child(
                            Button::new("menubar.retry", ButtonRole::Secondary)
                                .size(ButtonSize::Small)
                                .label(retry)
                                .on_click(cx.listener(Self::press(MenuBarAction::RetryPressed)))
                                .build(window, cx)
                                .test_id("menubar.retry")
                                .text(retry),
                        ),
                    );
            }
            _ if state.machines.is_empty() => {
                body = body.child(
                    text_style(div(), TextStyle::Body)
                        .px(px(metrics::S8))
                        .py(px(metrics::S8))
                        .text_color(theme.color(&color::TEXT3))
                        .child("No machines yet"),
                );
            }
            _ => {
                let (rows, hidden) = state.visible_machines();
                let mut machines = div().flex().flex_col().child(section_label("Machines"));
                for machine in rows {
                    machines =
                        machines.child(self.machine_row(machine, &state, &theme, window, cx));
                }
                if hidden > 0 {
                    let label = format!("{hidden} more in Colima Desk…");
                    machines = machines.child(row(
                        "menubar.more",
                        "arrow-up-right",
                        &label,
                        MenuBarAction::MorePressed,
                        cx,
                    ));
                }
                body = body.child(machines.test_id("menubar.machines"));
            }
        }
        body = body.child(separator());
        body = body.child(row(
            "menubar.settings",
            "settings",
            "Settings…",
            MenuBarAction::SettingsPressed,
            cx,
        ));
        body = body.child(row(
            "menubar.quit",
            "power",
            "Quit Colima Desk",
            MenuBarAction::QuitPressed,
            cx,
        ));

        div()
            .id("menubar.panel")
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.close(window, cx);
                }
            }))
            .child(
                floating_panel(&theme, Radius::Card, scale)
                    .w(px(PANEL_WIDTH))
                    .p(px(metrics::S4 + 2.0))
                    .child(body),
            )
            .test_id("menubar.panel")
    }
}

impl PanelView {
    fn machine_row(
        &mut self,
        machine: &MachineRow,
        state: &MenuBarState,
        theme: &castle_kit::Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let name = machine.name.clone();
        let id = format!("menubar.machine.{name}");
        let word = state.state_word(machine);
        let running = machine.status == MachineStatus::Running;
        let mut line = div()
            .h(px(36.0))
            .px(px(metrics::S8))
            .flex()
            .items_center()
            .gap(px(metrics::S8))
            .child(castle_kit::status_dot(
                machine_tone(machine.status),
                8.0,
                theme,
            ))
            .child(
                text_style(div(), TextStyle::Body)
                    .flex_1()
                    .min_w_0()
                    .text_color(theme.color(&color::TEXT))
                    .whitespace_nowrap()
                    .child(shortened(&name, NAME_LIMIT)),
            )
            .child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::TEXT3))
                    .child(word),
            );
        if state.can_change(machine) {
            let (label, suffix, action) = if running {
                ("Stop", "stop", MenuBarAction::StopPressed(name.clone()))
            } else {
                ("Start", "start", MenuBarAction::StartPressed(name.clone()))
            };
            let button_id = format!("{id}.{suffix}");
            line = line.child(
                Button::new(SharedString::from(button_id.clone()), ButtonRole::Secondary)
                    .size(ButtonSize::Small)
                    .label(label)
                    .on_click(cx.listener(Self::press(action)))
                    .build(window, cx)
                    .test_id(button_id)
                    .text(label),
            );
        }
        let mut column = div().flex().flex_col().child(line);
        if let Some(problem) = &machine.problem {
            column = column.child(
                text_style(div(), TextStyle::Caption)
                    .px(px(metrics::S8 + 16.0))
                    .pb(px(metrics::S4))
                    .text_color(theme.color(&color::RED_INK))
                    .child(problem.clone()),
            );
        }
        column
            .test_id(id)
            .text(format!("{} · {word}", machine.name))
    }
}
