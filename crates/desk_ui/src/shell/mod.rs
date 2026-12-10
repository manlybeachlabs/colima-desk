// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The window around the pages (SHL-T1): the sidebar, the toolbar row with the target chip, the keyboard shortcuts, the toast and
//! the current page. `Shell::new(env, page, window, cx)` and `ShellEnv` are what the app and the picture tool call.
//!
//! State is `desk_state::shell` (one reducer); this file only draws it and carries out its effects. The page on show is built again
//! whenever the page or the chosen target changes, so every page reads `PageEnv::target` fresh.
//!
//! Named states for pictures (`--state`, [`STATES`]): the shell's own are drawn here and not handed to the page; any other name
//! goes to the page.

mod keys;
mod sidebar;
mod toolbar;

pub use keys::{
    all as all_chords, command_for, page_chord, reserved_on_linux, settings_chord, sidebar_chord,
    Command,
};

use crate::{entry, runtime::EffectRunner, PageEnv, PageId, WorldInfo};
use castle_kit::{test_id::TestIdExt as _, toast, ThemeExt as _, Tone};
use castle_tokens::color;
use desk_model::{DeskClients, TargetId};
use desk_state::shell::{
    dot_of, reduce, DotTone, ShellAction, ShellPage, ShellState, TargetsLoad, TOAST_SECONDS,
};
use gpui::{
    div, prelude::*, px, AnyView, Context, FocusHandle, IntoElement, KeyDownEvent, Render,
    Stateful, Window,
};
use std::time::Duration;

/// The states the shell draws itself.
pub const STATES: &[&str] = &[
    "chip-open",
    "sidebar-hidden",
    "toast",
    "unreachable",
    "loading",
    "targets-failed",
];

/// Every test id the shell puts on screen with the busy-20 world (the registry test checks each is drawn).
pub const DRIVER_IDS: &[&str] = &[
    "toolbar",
    "toolbar.title",
    "toolbar.target",
    "shell.toggle",
    "sidebar.containers",
    "sidebar.volumes",
    "sidebar.images",
    "sidebar.networks",
    "sidebar.pods",
    "sidebar.services",
    "sidebar.machines",
    "sidebar.connections",
    "sidebar.monitor",
    "sidebar.commands",
    "sidebar.about",
    "sidebar.settings",
];

/// What the shell starts with.
#[derive(Clone)]
pub struct ShellEnv {
    pub clients: DeskClients,
    pub world: WorldInfo,
    /// `--target <id>`: chosen once the targets are loaded.
    pub target: Option<String>,
    /// `--state <name>`: one of the shell's [`STATES`], else handed to the page.
    pub state: Option<String>,
}

/// What a page may put in the toolbar row (KIT-SWAP: the list-detail page of job u2-kit-table fills these).
#[derive(Default)]
pub struct ToolbarSlots {
    pub actions: Option<AnyView>,
    pub search: Option<AnyView>,
}

pub struct Shell {
    env: ShellEnv,
    pub(crate) state: ShellState,
    pub(crate) slots: ToolbarSlots,
    page_view: AnyView,
    /// The page and target the page view was built for.
    built_for: (ShellPage, Option<TargetId>),
    runner: EffectRunner<ShellAction>,
    wanted_target: Option<TargetId>,
    focus: FocusHandle,
    /// A shell state still to apply once the targets are loaded.
    pending_state: Option<String>,
    shell_state: Option<String>,
}

pub(crate) fn dot_tone(t: &desk_model::ConnectionStatus) -> Tone {
    match dot_of(t) {
        DotTone::Green => Tone::Green,
        DotTone::Accent => Tone::Accent,
        DotTone::Gray => Tone::Gray,
        DotTone::Orange => Tone::Orange,
    }
}

/// A name as an id part: lower case, anything but letters and digits as `-` (`deploy@prod-1` is `deploy-prod-1`).
pub(crate) fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// Enter or Space on a focused row does what a click does.
pub(crate) fn act_on_enter(
    el: Stateful<gpui::Div>,
    f: impl Fn(&KeyDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> Stateful<gpui::Div> {
    el.on_key_down(move |e, window, cx| {
        if matches!(e.keystroke.key.as_str(), "enter" | "space")
            && !e.keystroke.modifiers.modified()
        {
            f(e, window, cx);
            cx.stop_propagation();
        }
    })
}

impl Shell {
    pub fn new(env: ShellEnv, page: PageId, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let shell_state = env.state.clone().filter(|s| STATES.contains(&s.as_str()));
        let page_state = if shell_state.is_some() {
            None
        } else {
            env.state.clone()
        };
        let first = ShellPage::from_id(page.id()).unwrap_or(ShellPage::Containers);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut this = Self {
            runner: EffectRunner::new(env.clients.clone()),
            wanted_target: env.target.as_deref().map(TargetId::new),
            page_view: Self::build(&env, page, None, page_state.clone(), window, cx),
            state: ShellState {
                page: first,
                sidebar_open: shell_state.as_deref() != Some("sidebar-hidden"),
                ..ShellState::default()
            },
            slots: ToolbarSlots::default(),
            built_for: (first, None),
            env,
            focus,
            pending_state: shell_state.clone(),
            shell_state,
        };
        match this.shell_state.as_deref() {
            // These two draw the shell before or without the answer of the targets.
            Some("loading") => {}
            Some("targets-failed") => this.dispatch(
                ShellAction::Loaded(Err(desk_model::DeskError::new(
                    desk_model::ErrorCode::DockerUnreachable,
                    "The connections could not be read",
                )
                .with_recovery("Try again in a moment"))),
                cx,
            ),
            _ => this.dispatch(ShellAction::Load, cx),
        }
        this
    }

    fn build(
        env: &ShellEnv,
        page: PageId,
        target: Option<TargetId>,
        state: Option<String>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> AnyView {
        let page_env = PageEnv {
            clients: env.clients.clone(),
            world: env.world.clone(),
            target,
            state,
        };
        (entry(page).view)(&page_env, window, cx)
    }

    pub fn page(&self) -> PageId {
        PageId::from_id(self.state.page.id()).unwrap_or(PageId::Containers)
    }

    /// The target the pages show now.
    pub fn target(&self) -> Option<&TargetId> {
        self.state.target.as_ref()
    }

    pub fn state(&self) -> &ShellState {
        &self.state
    }

    /// A page hands its own buttons to the toolbar row.
    pub fn set_actions(&mut self, view: Option<AnyView>, cx: &mut Context<Self>) {
        self.slots.actions = view;
        cx.notify();
    }

    pub fn set_search(&mut self, view: Option<AnyView>, cx: &mut Context<Self>) {
        self.slots.search = view;
        cx.notify();
    }

    /// Shows a page (a sidebar press).
    pub fn show(&mut self, page: PageId, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = ShellPage::from_id(page.id()) {
            self.act(ShellAction::ShowPage(p), cx);
        }
    }

    pub fn act(&mut self, action: ShellAction, cx: &mut Context<Self>) {
        self.dispatch(action, cx);
    }

    fn dispatch(&mut self, action: ShellAction, cx: &mut Context<Self>) {
        let loaded = matches!(action, ShellAction::Loaded(_));
        let toast_before = self.state.toast_seq;
        let effects = reduce(&mut self.state, action);
        self.runner
            .run(effects, cx, |this, action, cx| this.dispatch(action, cx));
        if loaded {
            if let Some(id) = self.wanted_target.take() {
                self.dispatch(ShellAction::SelectTarget(id), cx);
                // `--target` is the start, not a choice: no toast for it.
                self.state.toast = None;
            }
            self.apply_pending_state(cx);
        }
        if self.state.toast_seq != toast_before && self.state.toast.is_some() {
            let seq = self.state.toast_seq;
            // The picture of the toast state keeps it (the headless clock runs ahead).
            if self.shell_state.as_deref() != Some("toast") {
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_secs(TOAST_SECONDS))
                        .await;
                    let _ = this.update(cx, |t, cx| t.dispatch(ShellAction::DismissToast(seq), cx));
                })
                .detach();
            }
        }
        cx.notify();
    }

    /// Puts the shell in the named state once the targets are there (`--state`).
    fn apply_pending_state(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.pending_state.take() else {
            return;
        };
        match name.as_str() {
            "chip-open" => self.dispatch(ShellAction::ToggleChip, cx),
            "toast" => {
                let other = self
                    .state
                    .targets
                    .iter()
                    .map(|t| t.connection.id())
                    .find(|id| Some(id) != self.state.target.as_ref());
                if let Some(id) = other {
                    self.dispatch(ShellAction::SelectTarget(id), cx);
                }
            }
            "unreachable" => {
                let down = self
                    .state
                    .targets
                    .iter()
                    .find(|t| dot_of(t) == DotTone::Orange)
                    .map(|t| t.connection.id());
                if let Some(id) = down {
                    self.dispatch(ShellAction::SelectTarget(id), cx);
                    self.state.toast = None;
                }
            }
            _ => {}
        }
    }

    fn key_down(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let platform = castle_kit::key_chord::Platform::current();
        if self.state.chip_open && e.keystroke.key == "escape" {
            self.dispatch(ShellAction::CloseChip, cx);
            return;
        }
        match command_for(&e.keystroke, platform) {
            Some(Command::Page(p)) => self.dispatch(ShellAction::ShowPage(p), cx),
            Some(Command::ToggleSidebar) => self.dispatch(ShellAction::ToggleSidebar, cx),
            None => {}
        }
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let want = (self.state.page, self.state.target.clone());
        if self.built_for != want {
            let page_state = if self.shell_state.is_some() {
                None
            } else {
                self.env.state.clone()
            };
            self.page_view = Self::build(
                &self.env,
                self.page(),
                want.1.clone(),
                page_state,
                window,
                cx,
            );
            self.built_for = want;
        }
        let theme = cx.theme();
        let sidebar = self
            .state
            .sidebar_open
            .then(|| sidebar::render(self, window, cx));
        let toolbar = toolbar::render(self, window, cx);
        let menu = toolbar::menu(self, window, cx);
        let toast_line = self.state.toast.clone();
        let loading =
            matches!(self.state.load, TargetsLoad::Loading) && self.state.target.is_none();
        let _ = loading;
        div()
            .size_full()
            .relative()
            .flex()
            .bg(theme.color(&color::WIN))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.key_down(e, cx)))
            .children(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(toolbar)
                    .child(div().flex_1().min_h_0().child(self.page_view.clone())),
            )
            .children(menu)
            .children(toast_line.map(|line| {
                div()
                    .absolute()
                    .bottom(px(24.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        toast(line.clone(), &theme)
                            .test_id("shell.toast")
                            .text(line),
                    )
            }))
    }
}
