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
    reduce, shortened, ConnectionState, ContainerEntry, HostCommand, IconState, MachineRow,
    MenuBarAction, MenuBarState, Phase, NAME_LIMIT,
};
use gpui::{
    div, prelude::*, px, App, ClickEvent, Context, FocusHandle, Focusable, IntoElement,
    KeyDownEvent, Render, SharedString, Window,
};
use std::rc::Rc;

/// The height the window opens with, before anything is read; a picture of the panel is this tall. The real window follows its content
/// ([`content_height`]), up to [`MAX_HEIGHT`].
pub const ESTIMATED_HEIGHT: f32 = 460.0;
/// The tallest the panel grows; what does not fit scrolls.
pub const MAX_HEIGHT: f32 = 640.0;

/// How tall the panel's content is for `state`: the header, Open, the machine rows, the Containers section, Check for Updates…,
/// Settings… and Quit. Pure, so a test states it.
pub fn content_height(state: &MenuBarState) -> f32 {
    const PADDING: f32 = 12.0;
    const HEADER: f32 = 40.0;
    const ROW: f32 = 32.0;
    const MACHINE: f32 = 36.0;
    const LABEL: f32 = 28.0;
    const SEPARATOR: f32 = 9.0;
    let mut h = PADDING + HEADER + ROW + SEPARATOR;
    let (rows, hidden) = state.visible_machines();
    h += if rows.is_empty() {
        ROW
    } else {
        LABEL + MACHINE * rows.len() as f32 + if hidden > 0 { ROW } else { 0.0 }
    };
    let sections = state.containers_section();
    if !sections.is_empty() {
        h += SEPARATOR;
    }
    for section in &sections {
        h += LABEL;
        h += ROW * (section.entries.len().max(1) + usize::from(section.more > 0)) as f32;
    }
    // The Connections section (menubar-S37): its label and rows when there are saved connections, then Connection Manager….
    h += SEPARATOR + ROW;
    if !state.connections.is_empty() {
        h += LABEL + ROW * state.connections.len() as f32;
    }
    h += SEPARATOR + ROW * 3.0;
    // An update that is ready: its row and the separator under it (menubar-S38).
    if state.update_ready.is_some() {
        h += ROW + SEPARATOR;
    }
    h.min(MAX_HEIGHT)
}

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
    /// The height the window has now; it follows [`content_height`] (a real panel only).
    height: f32,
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
            height: ESTIMATED_HEIGHT,
            _subscription: subscription,
        };
        // An update the updater has ready is the first row (menubar-S38).
        if let Some(hub) = cx.try_global::<crate::updates::UpdateHub>().cloned() {
            let snap = futures_lite::future::block_on(hub.port().status());
            if snap.is_ready() {
                let version = snap.release().map(|r| r.version.clone());
                this.dispatch(MenuBarAction::UpdateReadyChanged(version), window, cx);
            }
        }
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

fn connection_tone(state: ConnectionState) -> Tone {
    match state {
        ConnectionState::Connected => Tone::Green,
        ConnectionState::Checking => Tone::Gray,
        ConnectionState::NotAnswering | ConnectionState::SignInNeeded => Tone::Orange,
    }
}

/// A saved connection's row: the state dot, the name and the state in words; a press opens its window (menubar-S37).
fn connection_row(
    c: &desk_state::menubar::ConnectionRow,
    theme: &castle_kit::Theme,
    cx: &mut Context<PanelView>,
) -> impl IntoElement {
    let id = format!("menubar.connection.{}", c.id.as_str());
    let word = c.state.words();
    div()
        .id(SharedString::from(id.clone()))
        .h(px(32.0))
        .px(px(metrics::S8))
        .flex()
        .items_center()
        .gap(px(metrics::S8))
        .rounded(px(metrics::RADIUS_CONTROL))
        .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
        .cursor_pointer()
        .child(castle_kit::status_dot(connection_tone(c.state), 8.0, theme))
        .child(
            text_style(div(), TextStyle::Body)
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(theme.color(&color::TEXT))
                .child(shortened(&c.name, NAME_LIMIT)),
        )
        .child(
            text_style(div(), TextStyle::Caption)
                .flex_none()
                .text_color(theme.color(&color::TEXT3))
                .child(word),
        )
        .on_click(
            cx.listener(PanelView::press(MenuBarAction::ConnectionPressed(
                c.id.clone(),
            ))),
        )
        .test_id(id)
        .text(format!("{} · {word}", c.name))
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
        // A real panel is as tall as what it shows (the containers arrive after the machines).
        let want = content_height(&state);
        if self.host.is_some() && (want - self.height).abs() > 0.5 {
            self.height = want;
            window.resize(gpui::size(px(PANEL_WIDTH), px(want)));
        }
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
        // an update that is downloaded and ready: the first row (menubar-S38)
        if state.update_ready.is_some() {
            body = body
                .child(row(
                    "menubar.update-ready",
                    "refresh-cw",
                    desk_state::menubar::UPDATE_READY_LABEL,
                    MenuBarAction::UpdateReadyPressed,
                    cx,
                ))
                .child(separator());
        }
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
        for section in state.containers_section() {
            body = body.child(separator());
            body = body.child(self.containers_block(
                &section,
                state.containers_section().len() > 1,
                &theme,
                cx,
            ));
        }
        // The saved connections (menubar-S37): each opens its window; Connection Manager… reaches the rest.
        body = body.child(separator());
        if !state.connections.is_empty() {
            let mut block = div().flex().flex_col().child(section_label("Connections"));
            for c in &state.connections {
                block = block.child(connection_row(c, &theme, cx));
            }
            body = body.child(block.test_id("menubar.connections"));
        }
        body = body.child(row(
            "menubar.manager",
            "server",
            "Connection Manager…",
            MenuBarAction::ManagerPressed,
            cx,
        ));
        body = body.child(separator());
        body = body.child(row(
            "menubar.updates",
            "refresh-cw",
            "Check for Updates…",
            MenuBarAction::CheckForUpdatesPressed,
            cx,
        ));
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
    /// The Containers section of one running machine (menubar-S24 to S29): its projects, then its lone containers.
    fn containers_block(
        &mut self,
        section: &desk_state::menubar::MachineContainers,
        several: bool,
        theme: &castle_kit::Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let title = if several {
            format!("Containers on {}", shortened(&section.machine, NAME_LIMIT))
        } else {
            "Containers".to_string()
        };
        let mut block = div().flex().flex_col().child(
            text_style(div(), TextStyle::CaptionSemibold)
                .px(px(metrics::S8))
                .pt(px(metrics::S8))
                .pb(px(metrics::S4))
                .text_color(theme.color(&color::TEXT3))
                .child(title),
        );
        if section.entries.is_empty() {
            let words = if section.unknown {
                "Updating…"
            } else {
                "No containers running"
            };
            block = block.child(
                text_style(div(), TextStyle::Body)
                    .px(px(metrics::S8))
                    .h(px(32.0))
                    .flex()
                    .items_center()
                    .text_color(theme.color(&color::TEXT3))
                    .child(words)
                    .test_id("menubar.containers.none")
                    .text(words),
            );
        }
        for entry in &section.entries {
            let (glyph, name) = match entry {
                ContainerEntry::Project { name, .. } => ("layers", name.clone()),
                ContainerEntry::Container(c) => ("box", c.name.clone()),
            };
            let id = format!("menubar.container.{}.{name}", section.machine);
            let mut line = div()
                .id(SharedString::from(id.clone()))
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
                        .flex_1()
                        .min_w_0()
                        .text_color(theme.color(&color::TEXT))
                        .whitespace_nowrap()
                        .child(entry.label()),
                );
            if let Some(detail) = entry.detail() {
                line = line.child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT3))
                        .child(detail),
                );
            }
            block = block.child(
                line.on_click(cx.listener(Self::press(MenuBarAction::ContainerPressed {
                    machine: section.machine.clone(),
                    name,
                })))
                .test_id(id)
                .text(entry.label()),
            );
        }
        if section.more > 0 {
            let label = format!("{} more in Colima Desk…", section.more);
            block = block.child(
                div()
                    .id("menubar.containers.more")
                    .h(px(32.0))
                    .px(px(metrics::S8))
                    .flex()
                    .items_center()
                    .rounded(px(metrics::RADIUS_CONTROL))
                    .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
                    .cursor_pointer()
                    .child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT2))
                            .child(label.clone()),
                    )
                    .on_click(cx.listener(Self::press(MenuBarAction::OpenPressed)))
                    .test_id("menubar.containers.more")
                    .text(label),
            );
        }
        block
    }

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
