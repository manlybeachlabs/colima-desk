// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The window around the pages (SHL-T1): the sidebar, the toolbar row with the target picker, the keyboard shortcuts, the toast and
//! the current page. `Shell::new(env, page, window, cx)` and `ShellEnv` are what the app and the picture tool call.
//!
//! State is `desk_state::app::RootState` and its `root_reducer` (the shell reducer with the picker and the docker popover as presented
//! children, the chosen target as a `Shared` handle, page jumps arriving as `Navigate` from the navigator, and what only the root
//! knows). This file holds that state, sends every action through that reducer, draws the result and carries out its effects: there is
//! no second copy of the logic here, so the reducer the tests drive is the one that runs.
//! The page on show is built again whenever the page or the chosen target changes, so every page reads `PageEnv::target` fresh,
//! and gets a new `ToolbarSlots` handle to fill the toolbar row with.
//!
//! Named states for pictures (`--state`, [`STATES`]): the shell's own are drawn here and not handed to the page; any other name,
//! and any name the page lists in its own `STATES`, goes to the page.

mod keys;
pub mod page_menu;
mod sidebar;
mod slots;
mod switcher;
mod toolbar;

pub use keys::{
    all as all_chords, command_for, host_chord, page_chord, reserved_on_linux, settings_chord,
    sidebar_chord, switcher_chord, Command,
};
pub use slots::ToolbarSlots;

use crate::{entry, runtime::EffectRunner, PageEnv, PageId, WorldInfo};
use castle_kit::{
    keyboard_navigation::KeyboardNavigationRoot as _, test_id::TestIdExt as _, toast,
    ThemeExt as _, Tone,
};
use castle_tokens::color;
use desk_model::{
    Connection, ConnectionStatus, DeskClients, DeskError, ErrorCode, Reachability, TargetId,
    TargetKind,
};
use desk_state::app::{root_reducer, RootAction, RootState};
use desk_state::shell::{
    dot_of, DockerTarget, DotTone, NoTarget, ShellAction, ShellDelegate, ShellPage, ShellState,
};
use desk_state::{Deps, PresentationAction, Reducer};
use gpui::{
    div, prelude::*, px, size, AnyView, Bounds, Context, EntityId, FocusHandle, IntoElement,
    KeyDownEvent, Render, Stateful, Window,
};

/// The states the shell draws itself.
pub const STATES: &[&str] = &[
    // The connection switcher open (with `--world busy-54-linux` it folds into Recent), filtered, and with an address typed.
    "switcher-open",
    "switcher-filter",
    "switcher-add",
    // The engine picker open.
    "chip-open",
    "picker-open",
    "picker-other-app",
    // docker commands go to kiri (a named engine that is not a Colima machine): the picker open (`--world engines-picker`).
    "picker-docker-kiri",
    "picker-differs-open",
    "picker-creating",
    "chip-same",
    "chip-other-app",
    "chip-waiting",
    "many-machines",
    "long-name",
    "badges",
    "sidebar-hidden",
    "toast",
    "host-unreachable",
    "loading",
    "targets-failed",
    // The keyboard is on the Images row of the sidebar after Tab: the focus ring (finding H7).
    "tab-focus",
    // File > Migrate from Docker Desktop…: the sheet with the choices (`--world migrate`), Docker Desktop not running
    // (`--world migrate-not-running`), a copy under way, ended well, and ended with one volume failed (`--world migrate`).
    "migrate",
    "migrate-not-running",
    "migrate-progress",
    "migrate-done",
    "migrate-failed",
    "migrate-failed-details",
];

/// Every test id the shell puts on screen with the busy-20 world (the registry test checks each is drawn).
pub const DRIVER_IDS: &[&str] = &[
    "toolbar",
    "toolbar.title",
    "toolbar.connection",
    "toolbar.engine",
    "toolbar.open-window",
    "shell.toggle",
    "shell.switcher",
    "sidebar.containers",
    "sidebar.volumes",
    "sidebar.images",
    "sidebar.networks",
    "sidebar.pods",
    "sidebar.services",
    "sidebar.machines",
    "sidebar.monitor",
    "sidebar.commands",
    "sidebar.about",
    "sidebar.settings",
];

/// Whether a page's named state says "there is no usable machine" (the machines cannot be read, there is none, Colima is missing).
/// The page then shows that in words, and the shell's toolbar and sidebar must not contradict it with a target chip and a count
/// (Swift `containers.no-machine`: no target, no badge; review finding M14).
pub fn state_has_no_target(page: ShellPage, state: &str) -> bool {
    match page {
        ShellPage::Containers => matches!(
            state,
            "machines-error" | "no-colima" | "no-machine" | "engine-off.none"
        ),
        ShellPage::Machines => matches!(state, "error" | "empty" | "not-installed"),
        _ => false,
    }
}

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

pub struct Shell {
    env: ShellEnv,
    /// The window's state: the shell's and what the root adds (`desk_state::app`). Only [`root_reducer`] changes it (a picture's
    /// named state, [`Shell::seed`], aside).
    pub(crate) root: RootState,
    /// The slots of the page on show (a new handle each time a page is built).
    pub(crate) slots: ToolbarSlots,
    /// The window's background jobs (`desk_state::jobs`).
    pub(crate) jobs: desk_state::Jobs,
    _jobs_task: Option<gpui::Task<()>>,
    /// File > Migrate from Docker Desktop…: the sheet, and the steps of a copy the row's Details opens.
    migrate: gpui::Entity<crate::migrate::MigrateView>,
    /// The jobs whose end is in the app's log (`applog`).
    logged: std::collections::BTreeSet<desk_state::JobId>,
    page_view: AnyView,
    /// What the page view was built for: the page, the target (none for a page that follows the shared target, which is built once),
    /// and why there is no target.
    built_for: BuiltFor,
    reducer: Box<dyn Reducer<State = RootState, Action = RootAction>>,
    navigator: desk_state::Navigator,
    runner: EffectRunner<RootAction>,
    /// The window's own keyboard handle: it has the keyboard whenever the control that had it is gone (a page change, the sidebar
    /// folding, a sheet closing), so the chords always reach `key_down`.
    focus: FocusHandle,
    sidebar_was_open: bool,
    /// A shell state still to apply once the targets are loaded.
    pending_state: Option<String>,
    shell_state: Option<String>,
    /// The answers a named state waits for (the targets and the Docker context arrive in either order).
    seen_targets: bool,
    seen_docker: bool,
    /// The sidebar row (by id) to give the keyboard at the next draw, with Tab's navigation on (the `tab-focus` picture).
    pending_focus: Option<&'static str>,
    /// The title the window has now (set again when the page changes).
    window_title: String,
    /// The switcher's filter field: one editor for the life of the window (its changes are `FilterChanged`).
    switcher_field: castle_kit::text_field::FieldEditor,
    /// The popover was open at the last draw (the keyboard goes to its field when it opens, back to its button when it shuts).
    switcher_was_open: bool,
    /// Text a picture's named state types into the field once there is a window to do it in.
    pending_filter: Option<String>,
    _subs: Vec<gpui::Subscription>,
    /// The commands of the Machine and Container menus the window handles now (see `page_menu`), and the watch on the page that keeps
    /// them current: the shell is drawn again only when this set changes, not on every change of the page.
    menu_on: Vec<page_menu::PageCommand>,
    page_watch: Option<gpui::Subscription>,
}

/// What a page view is built for; the shell builds it again when this changes (see [`PageId::follows_target`]): the page, the target
/// (for a page that does not follow it), why there is no target, and the ask for the Add connection sheet.
type BuiltFor = (ShellPage, Option<TargetId>, Option<NoTarget>, Option<u32>);

pub(crate) fn dot_tone(t: &ConnectionStatus) -> Tone {
    match dot_of(t) {
        DotTone::Green => Tone::Green,
        DotTone::Accent => Tone::Accent,
        DotTone::Gray => Tone::Gray,
        DotTone::Orange => Tone::Orange,
        DotTone::Red => Tone::Red,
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

/// Enter or Space on a focused row does what a click does, once. It acts on the press and takes the key before the element sees it
/// (capture phase, default prevented), so GPUI does not press the same element again on the release: acting on the press and letting
/// the release click too opened and shut the target chip's menu with real input (q2 N2).
pub(crate) fn act_on_enter(
    el: Stateful<gpui::Div>,
    f: impl Fn(&KeyDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> Stateful<gpui::Div> {
    el.capture_key_down(move |e, window, cx| {
        if matches!(e.keystroke.key.as_str(), "enter" | "space")
            && !e.keystroke.modifiers.modified()
        {
            f(e, window, cx);
            window.prevent_default();
            cx.stop_propagation();
        }
    })
}

impl Shell {
    pub fn new(env: ShellEnv, page: PageId, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // The install view drawn inside a notice reads the clients from here (J2's `install::provide`).
        crate::install::provide(&env.clients, cx);
        // A state the page names itself goes to the page (the Connections page has its own `loading`).
        let shell_state = env
            .state
            .clone()
            .filter(|s| STATES.contains(&s.as_str()) && !entry(page).states.contains(&s.as_str()));
        let page_state = if shell_state.is_some() {
            None
        } else {
            env.state.clone()
        };
        let first = ShellPage::from_id(page.id()).unwrap_or(ShellPage::Containers);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let slots = ToolbarSlots::new();
        let navigator = desk_state::Navigator::new();
        // The window's background jobs live as long as the window: a page that goes takes none of them with it. A picture's clock
        // stands still, so a finished row stays for the shot.
        let jobs = if env.state.as_deref().is_some_and(|s| {
            matches!(
                s,
                "migrate-progress" | "migrate-done" | "migrate-failed" | "migrate-failed-details"
            )
        }) {
            // The pictures of a copy are made from the steps the reducer was told of: nothing runs behind them.
            desk_state::Jobs::manual(Deps::live(env.clients.clone()).with_test_clock()).0
        } else {
            desk_state::Jobs::new(
                if env.state.is_some() {
                    Deps::live(env.clients.clone()).with_test_clock()
                } else {
                    Deps::live(env.clients.clone())
                },
                std::sync::Arc::new(crate::runtime::GpuiSpawn::new(cx)),
            )
        };
        let migrate = {
            let (clients, jobs) = (env.clients.clone(), jobs.clone());
            cx.new(|_| crate::migrate::MigrateView::new(clients, jobs))
        };
        // The sidebar's running counts follow the jobs.
        let changes = jobs.changes();
        let jobs_task = cx.spawn(async move |this, cx| {
            while changes.recv().await.is_ok() {
                if this
                    .update(cx, |shell, cx| {
                        shell.log_ended_jobs(cx);
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        let state = ShellState {
            app_version: crate::about::app_version().to_string(),
            system_version: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
            page: first,
            sidebar_open: shell_state.as_deref() != Some("sidebar-hidden"),
            computer_name: if castle_kit::key_chord::Platform::current().is_mac() {
                "This Mac"
            } else {
                "This computer"
            },
            ..ShellState::default()
        };
        let switcher_field =
            castle_kit::text_field::new_single_line("Filter or add a host…", window, cx);
        let mut subs = Vec::new();
        if let Some(entity) = switcher_field.single_state() {
            let watched = switcher_field.clone();
            subs.push(cx.subscribe_in(
                entity,
                window,
                move |this: &mut Self,
                      _,
                      event: &castle_kit::gpui_base::input::InputEvent,
                      _,
                      cx| {
                    if matches!(event, castle_kit::gpui_base::input::InputEvent::Change) {
                        let text = watched.value(cx);
                        // The field and the state agree already when the window itself set the text (opening the popover empties it).
                        let same = this
                            .root
                            .shell
                            .switcher
                            .as_ref()
                            .is_none_or(|s| s.filter == text);
                        if !same {
                            this.dispatch(
                                ShellAction::Switcher(PresentationAction::Presented(
                                    desk_state::shell::SwitcherAction::FilterChanged(text),
                                )),
                                cx,
                            );
                        }
                    }
                },
            ));
        }
        let root = RootState::new(state).starting_on(env.target.as_deref().map(TargetId::new));
        let pending_focus =
            (shell_state.as_deref() == Some("tab-focus")).then_some("sidebar.images");
        let mut this = Self {
            reducer: Box::new(root_reducer()),
            navigator: navigator.clone(),
            runner: EffectRunner::with_deps(
                Deps::live(env.clients.clone()).with_navigator(navigator.clone()),
            ),
            page_view: Self::build(
                &env,
                page,
                &root.shell.target,
                None,
                root.shell.no_target(),
                None,
                page_state.clone(),
                &slots,
                cx.entity_id(),
                &navigator,
                &jobs,
                window,
                cx,
            ),
            jobs: jobs.clone(),
            _jobs_task: Some(jobs_task),
            migrate,
            logged: Default::default(),
            root,
            slots,
            built_for: if first == ShellPage::FirstRun {
                (first, None, None, None)
            } else {
                (first, None, Some(NoTarget::Loading), None)
            },
            env,
            focus,
            sidebar_was_open: true,
            pending_state: shell_state.clone(),
            shell_state,
            seen_targets: false,
            seen_docker: false,
            pending_focus,
            window_title: page_title(page),
            switcher_field,
            switcher_was_open: false,
            pending_filter: None,
            _subs: subs,
            menu_on: vec![],
            page_watch: None,
        };
        this.watch_page(cx);
        match this.shell_state.as_deref() {
            // These draw the shell before or without the answer of the targets.
            Some("loading") => {}
            Some("targets-failed") => this.dispatch(
                ShellAction::Loaded(Err(DeskError::new(
                    ErrorCode::DockerUnreachable,
                    "The connections could not be read",
                )
                .with_recovery("Try again in a moment"))),
                cx,
            ),
            _ => this.dispatch_root(RootAction::OnAppear, cx),
        }
        this
    }

    #[allow(clippy::too_many_arguments)] // what a page is built from: the env, the page, its target, its state, its slots and its owner
    fn build(
        env: &ShellEnv,
        page: PageId,
        handle: &desk_state::Shared<Option<TargetId>>,
        target: Option<TargetId>,
        no_target: Option<NoTarget>,
        open_add: Option<u32>,
        state: Option<String>,
        slots: &ToolbarSlots,
        owner: EntityId,
        navigator: &desk_state::Navigator,
        jobs: &desk_state::Jobs,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> AnyView {
        slots.attach(owner, navigator.clone());
        slots.set_open_add(open_add.is_some());
        let page_env = PageEnv {
            clients: env.clients.clone(),
            world: env.world.clone(),
            target,
            target_handle: handle.clone(),
            no_target,
            state,
            toolbar: slots.clone(),
            jobs: jobs.clone(),
        };
        (entry(page).view)(&page_env, window, cx)
    }

    /// What the page on show is built for now. A page that follows the shared target is not built again when the target changes: it
    /// reads the handle and gets `TargetChanged`.
    fn built_key(&self) -> BuiltFor {
        // Machines does not read the target or the no-target words it is built for: its own selection writes the shared handle (and
        // clearing it reads as "no target" for a moment), and building the page again for that dropped the list and the keyboard with
        // it (q2 N6).
        if self.page() == PageId::Machines {
            return (self.root.shell.page, None, None, self.root.shell.open_add);
        }
        // The first run reads neither the target nor why there is none: it looks at the computer itself. Built again each time the list of
        // targets or Colima's answer arrived, it went back to "Looking at this computer…" under the person's pointer, and a press on Skip for
        // Now in that moment landed on nothing (fr6: the dead Skip button).
        if self.root.shell.page == ShellPage::FirstRun {
            return (self.root.shell.page, None, None, self.root.shell.open_add);
        }
        let follows = self.page().follows_target();
        (
            self.root.shell.page,
            if follows {
                None
            } else {
                self.root.shell.target_id()
            },
            self.root.shell.no_target(),
            self.root.shell.open_add,
        )
    }

    /// Whether the keyboard is on one of the window's own controls, which stay when the page changes: a sidebar row, the target chip,
    /// the docker chip, the toggle or the open-window button.
    fn window_control_focused(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut ids: Vec<String> = ShellPage::NUMBERED
            .into_iter()
            .chain([ShellPage::About, ShellPage::Settings])
            .map(|p| format!("sidebar.{}", p.id()))
            .collect();
        ids.extend(
            [
                "toolbar.engine",
                "toolbar.docker",
                "shell-switcher",
                "toolbar-open-window",
                "shell-toggle",
            ]
            .map(String::from),
        );
        ids.into_iter().any(|id| {
            castle_kit::focus_ring::keyed_focus_handle(
                gpui::ElementId::from((gpui::ElementId::from(id), "focus")),
                window,
                cx,
            )
            .is_focused(window)
        })
    }

    /// The entity of the page view on show (a test sees whether the shell built the page again).
    pub fn page_entity_id(&self) -> EntityId {
        self.page_view.entity_id()
    }

    /// The title the window has now: "Containers — Colima Desk".
    pub fn window_title(&self) -> &str {
        &self.window_title
    }

    pub fn page(&self) -> PageId {
        PageId::from_id(self.root.shell.page.id()).unwrap_or(PageId::Containers)
    }

    /// The window's background jobs (what a sheet's main button started); the sidebar counts the running ones.
    pub fn jobs(&self) -> desk_state::Jobs {
        self.jobs.clone()
    }

    /// The navigator the shell listens on (the pages get it as `PageEnv::toolbar.navigator()`).
    pub fn navigator(&self) -> desk_state::Navigator {
        self.navigator.clone()
    }

    /// The target the pages show now.
    pub fn target(&self) -> Option<TargetId> {
        self.root.shell.target_id()
    }

    /// The window's state: the root's (`desk_state::app`).
    /// The connection clients (a notice's own buttons read them while the shell draws: the entity cannot be read then).
    pub fn clients(&self) -> &DeskClients {
        &self.env.clients
    }

    pub fn root(&self) -> &RootState {
        &self.root
    }

    pub fn state(&self) -> &ShellState {
        &self.root.shell
    }

    /// The notice the page on show opens with, when the chosen target cannot show it (shell-S71). It takes the place of the page's
    /// body and its toolbar buttons.
    pub(crate) fn notice(&self) -> Option<desk_state::shell::PageNotice> {
        if self.shell_state.is_some() || self.env.state.is_some() {
            // A picture of a named state of the page draws that state, not the notice.
            return None;
        }
        self.root.shell.notice()
    }

    /// The notice a host or cluster that does not answer gives the page on show (shell-S71); a picture of the shell's `host-unreachable` state
    /// shows it, any other named state draws the page's own.
    pub(crate) fn unreachable(&self) -> Option<desk_state::shell::UnreachableNotice> {
        let picture = self.shell_state.as_deref();
        if picture.is_some_and(|s| s != "host-unreachable")
            || (picture.is_none() && self.env.state.is_some())
        {
            return None;
        }
        self.root
            .shell
            .unreachable_notice(self.root.shell.page, std::time::SystemTime::now())
    }

    /// A notice takes the place of the page's body (and its toolbar buttons).
    pub(crate) fn covered(&self) -> bool {
        self.unreachable().is_some() || self.notice().is_some()
    }

    /// The popover's highlighted row moves under the pointer.
    pub(crate) fn highlight(&mut self, pick: usize, cx: &mut Context<Self>) {
        let moved = self
            .root
            .shell
            .switcher
            .as_ref()
            .is_some_and(|s| s.highlight != Some(pick));
        if moved {
            self.dispatch(
                ShellAction::Switcher(PresentationAction::Presented(
                    desk_state::shell::SwitcherAction::Highlight(pick),
                )),
                cx,
            );
        }
    }

    /// A key at the popover: the arrows, Return and Tab move or choose, Escape closes (shell-S78); anything else goes on to the field.
    pub(crate) fn switcher_key(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match switcher::key_of(e) {
            Some(switcher::PopoverKey::Move(key)) => {
                self.dispatch(ShellAction::SwitcherKey(key), cx);
            }
            Some(switcher::PopoverKey::Close) => {
                self.dispatch(ShellAction::Switcher(PresentationAction::Dismiss), cx);
            }
            None => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    /// The page on show is a "no machine" screen: no target chip in the toolbar and no counts in the sidebar.
    pub(crate) fn no_target(&self) -> bool {
        self.shell_state.is_none()
            && self
                .env
                .state
                .as_deref()
                .is_some_and(|n| state_has_no_target(self.root.shell.page, n))
    }

    /// Shows a page from outside the sidebar (the tray, a menu): it opens whether or not the target can show it.
    pub fn show(&mut self, page: PageId, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = ShellPage::from_id(page.id()) {
            self.act(ShellAction::Open(p), cx);
        }
    }

    pub fn act(&mut self, action: ShellAction, cx: &mut Context<Self>) {
        self.dispatch(action, cx);
    }

    fn dispatch(&mut self, action: ShellAction, cx: &mut Context<Self>) {
        self.dispatch_root(RootAction::Shell(action), cx);
    }

    /// Every action of the window goes through `root_reducer`; the effects it returns are carried out here and what they send comes
    /// back to this method.
    fn dispatch_root(&mut self, action: RootAction, cx: &mut Context<Self>) {
        // Settings is a window of its own where the app says so (the Mac): the page on show stays and the window opens or comes forward.
        if matches!(
            action,
            RootAction::Shell(
                ShellAction::ShowPage(ShellPage::Settings) | ShellAction::Open(ShellPage::Settings)
            )
        ) {
            if let Some(opener) = cx
                .try_global::<crate::settings::SettingsWindowOpener>()
                .cloned()
            {
                let open = opener.0;
                cx.defer(move |cx| open(cx));
                return;
            }
        }
        let (loaded, docker_read) = match &action {
            RootAction::Shell(ShellAction::Loaded(_)) => (true, false),
            RootAction::Shell(ShellAction::DockerRead(_)) => (false, true),
            _ => (false, false),
        };
        self.seen_targets |= loaded;
        self.seen_docker |= docker_read;
        if let RootAction::Shell(ShellAction::Delegate(ShellDelegate::OpenInNewWindow {
            page,
            target,
        })) = &action
        {
            self.open_in_new_window(*page, target.clone(), cx);
        }
        let effect = self.reducer.reduce(&mut self.root, action);
        self.runner.run_effect(effect, cx, |this, action, cx| {
            this.dispatch_root(action, cx)
        });
        let wants_docker = self.pending_state.as_deref().is_some_and(|n| {
            !matches!(
                n,
                "toast"
                    | "host-unreachable"
                    | "badges"
                    | "targets-failed"
                    | "sidebar-hidden"
                    | "tab-focus"
                    | "switcher-open"
                    | "switcher-filter"
                    | "switcher-add"
            )
        });
        if self.seen_targets && (self.seen_docker || !wants_docker) {
            self.apply_pending_state(cx);
        }
        cx.notify();
    }

    /// A picture's named state writes the shell's state directly (`--state`; no live path calls this).
    fn seed(&mut self, f: impl FnOnce(&mut ShellState)) {
        f(&mut self.root.shell);
    }

    /// Open in New Window: the page on show and the chosen target, in a window of its own (the same fake world and clients).
    fn open_in_new_window(
        &mut self,
        page: ShellPage,
        target: Option<TargetId>,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = PageId::from_id(page.id()) else {
            return;
        };
        let env = ShellEnv {
            target: target.map(|t| t.as_str().to_string()),
            state: None,
            ..self.env.clone()
        };
        cx.defer(move |cx| {
            let bounds = Bounds::centered(None, size(px(1040.0), px(680.0)), cx);
            let options = crate::main_window_options(bounds, &page_title(page));
            let _ = cx.open_window(options, move |window, cx| {
                cx.new(|cx| Shell::new(env, page, window, cx))
            });
        });
    }

    /// Puts the shell in the named state once the targets are there (`--state`).
    fn apply_pending_state(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.pending_state.take() else {
            return;
        };
        let docker = |s: &mut Self, d: DockerTarget, cx: &mut Context<Self>| {
            s.dispatch(ShellAction::DockerRead(Some(d)), cx)
        };
        match name.as_str() {
            "switcher-open" | "switcher-filter" | "switcher-add" => {
                self.dispatch(ShellAction::SwitcherTapped, cx);
                self.pending_filter = match name.as_str() {
                    "switcher-filter" => Some("ci-run".into()),
                    "switcher-add" => Some("deploy@203.0.113.7".into()),
                    _ => None,
                };
                if let Some(text) = self.pending_filter.clone() {
                    self.dispatch(
                        ShellAction::Switcher(PresentationAction::Presented(
                            desk_state::shell::SwitcherAction::FilterChanged(text),
                        )),
                        cx,
                    );
                }
                // The picture keeps the answers the world gave: no test of the rows is left to change them.
                self.runner.cancel_all();
            }
            "chip-open" | "picker-open" => self.dispatch(ShellAction::PickerTapped, cx),
            "picker-other-app" => {
                docker(self, DockerTarget::Other, cx);
                self.dispatch(ShellAction::PickerTapped, cx);
            }
            "picker-docker-kiri" => {
                docker(self, DockerTarget::from_context("kiri"), cx);
                self.dispatch(ShellAction::PickerTapped, cx);
            }
            "picker-differs-open" => {
                self.pick_other_machine(cx);
                self.dispatch(ShellAction::PickerTapped, cx);
            }
            "picker-creating" | "chip-same" => {
                if let Some(m) = self.root.shell.picked_machine().map(str::to_string) {
                    docker(self, DockerTarget::Colima(m), cx);
                }
            }
            "chip-other-app" => docker(self, DockerTarget::Other, cx),
            "chip-waiting" => {
                self.pick_stopped_machine(cx);
                if let Some(m) = self.root.shell.picked_machine().map(str::to_string) {
                    docker(self, DockerTarget::Colima(m), cx);
                }
            }
            "many-machines" | "long-name" => {
                let list = synthetic_machines();
                let first = list[0].connection.id();
                self.dispatch(ShellAction::Loaded(Ok(list)), cx);
                if name == "many-machines" {
                    // `--state many-machines` opens the picker, as the Swift picture does (with `builder` chosen).
                    self.dispatch(ShellAction::SelectTarget(TargetId::colima("builder")), cx);
                    self.dispatch(ShellAction::PickerTapped, cx);
                } else {
                    // `long-name`: the machine with the long name is the one on show; its label is cut.
                    self.dispatch(ShellAction::SelectTarget(first), cx);
                }
                self.runner.cancel_all();
                self.seed(|s| s.toast = None);
            }
            "badges" => {
                self.seed(|s| {
                    s.badges = desk_state::shell::Badges {
                        unhealthy_containers: 3,
                        pods_not_running: 12,
                    }
                });
            }
            "toast" => {
                self.pick_other_machine(cx);
                // The picture keeps the toast: its timer would take it away before the picture is drawn.
                self.runner.cancel_all();
                if self.root.shell.toast.is_none() {
                    self.seed(|s| s.toast = Some("Showing work".into()));
                }
            }
            "migrate" | "migrate-not-running" => self.open_migrate(cx),
            "migrate-progress" | "migrate-done" | "migrate-failed" | "migrate-failed-details" => {
                self.seed_copy(&name, cx)
            }
            "host-unreachable" => {
                let down = self
                    .root
                    .shell
                    .targets
                    .iter()
                    .filter(|t| matches!(dot_of(t), DotTone::Orange | DotTone::Red))
                    // A host or cluster first: the notice is for them, a machine in error has its own page.
                    .min_by_key(|t| {
                        desk_state::shell::ConnKind::of(&t.connection.kind)
                            == desk_state::shell::ConnKind::Computer
                    })
                    .map(|t| t.connection.id());
                if let Some(id) = down {
                    self.dispatch(ShellAction::SelectTarget(id), cx);
                    self.runner.cancel_all();
                    self.seed(|s| s.toast = None);
                }
            }
            _ => {}
        }
    }

    /// One line in the app's log for each background job that ended (done or failed), once.
    fn log_ended_jobs(&mut self, cx: &mut Context<Self>) {
        use desk_state::JobPhase;
        for job in self.jobs.state().jobs {
            let line = match &job.phase {
                JobPhase::Running => continue,
                JobPhase::Done(text) => format!("{}: done. {text}", job.title()),
                JobPhase::Failed(reason) => format!("{}: failed. {reason}", job.title()),
            };
            if self.logged.insert(job.id) {
                crate::applog::log(cx, &line);
            }
        }
    }

    /// File > Migrate from Docker Desktop…: the sheet over the window (not on the first run or the pages that have no engine to copy to).
    pub fn open_migrate(&mut self, cx: &mut Context<Self>) {
        if self.bare_first_run() {
            return;
        }
        let target = self.root.shell.target_id();
        let host = self
            .root
            .shell
            .selected()
            .map(|t| t.connection.name.clone())
            .unwrap_or_default();
        self.migrate.update(cx, |m, cx| m.open(target, host, cx));
    }

    /// The row of a copy from Docker Desktop, under the toolbar: Cancel and Details while it runs, Try Again's Details and Dismiss after.
    fn copy_rows(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        use crate::job_row::{job_rows_with, ExtraButton, JobRowActions};
        use desk_state::{JobPage, JobsAction};
        use std::rc::Rc;
        let rows = self.jobs.rows(JobPage::Migrate);
        if rows.is_empty() {
            return None;
        }
        let me = cx.entity();
        let jobs = self.jobs.clone();
        let send = |make: fn(desk_state::JobId) -> JobsAction| -> crate::job_row::JobRowAction {
            let jobs = jobs.clone();
            Rc::new(move |id, _, _| jobs.send(make(id)))
        };
        let actions = JobRowActions {
            retry: send(JobsAction::Retry),
            edit: Rc::new(|_, _, _| {}),
            cancel: send(JobsAction::Cancel),
            dismiss: send(JobsAction::Dismiss),
        };
        let extra = [ExtraButton {
            suffix: "details",
            label: desk_state::migrate::words::DETAILS,
            act: Rc::new(move |id, _, app| {
                me.update(app, |this, cx| {
                    this.migrate
                        .update(cx, |m, cx| m.open_details(id, false, cx))
                })
            }),
            while_running: true,
        }];
        job_rows_with("migrate", &rows, &actions, &extra, window, cx)
    }

    /// A picture of a copy: the plan Docker Desktop's fake gives, started in the (idle) jobs and brought to the step the state names.
    fn seed_copy(&mut self, state: &str, cx: &mut Context<Self>) {
        use desk_model::{DockerDesktopStatus, MigrationKind, MigrationPlan};
        use desk_state::{JobKind, JobsAction};
        let (clients, jobs, state) = (
            self.env.clients.clone(),
            self.jobs.clone(),
            state.to_string(),
        );
        let target = self.root.shell.target_id();
        cx.spawn(async move |this, cx| {
            let DockerDesktopStatus::Running { socket } = clients.migration.find().await else {
                return;
            };
            let (Ok(inventory), Ok(names)) = (
                clients.migration.inventory(&socket).await,
                clients.migration.target_names("default").await,
            ) else {
                return;
            };
            let plan = MigrationPlan::make(
                &inventory,
                &names,
                &MigrationKind::ALL.into_iter().collect(),
            );
            let request = desk_state::migrate::MigrationRequest {
                socket,
                machine: "default".into(),
                items: plan.items,
                skipped: plan.skipped,
            };
            let count = request.items.len();
            let failing = request
                .items
                .iter()
                .position(|i| i.kind() == MigrationKind::Volumes)
                .unwrap_or(0);
            jobs.send(JobsAction::Start {
                kind: JobKind::Migrate {
                    request: Box::new(request),
                },
                target: target.unwrap_or_else(|| TargetId::new("default")),
                host_name: "default".into(),
            });
            let id = jobs.state().jobs[0].id;
            // Under way: the images are over and a volume is half copied. Done: all of it. Failed: all of it, one volume refused.
            let till = if state == "migrate-progress" {
                failing + 1
            } else {
                count
            };
            for at in 0..till {
                if state.starts_with("migrate-failed") && at == failing {
                    jobs.send(JobsAction::MigrationItemDone(
                        id,
                        Err(DeskError::new(
                            ErrorCode::CommandFailed,
                            "archive/tar: write too long",
                        )),
                    ));
                } else {
                    jobs.send(JobsAction::MigrationItemDone(id, Ok(())));
                }
            }
            if state == "migrate-progress" {
                let half = jobs
                    .state()
                    .jobs
                    .first()
                    .and_then(|j| j.migration.as_ref())
                    .and_then(|run| run.current().map(|i| i.size() / 2))
                    .unwrap_or(0);
                jobs.send(JobsAction::MigrationBytes(id, half));
            }
            let _ = this.update(cx, |this, cx| {
                this.migrate.update(cx, |m, cx| {
                    m.open_details(id, state == "migrate-failed-details", cx)
                });
            });
        })
        .detach();
    }

    fn pick_other_machine(&mut self, cx: &mut Context<Self>) {
        let other = self
            .root
            .shell
            .targets
            .iter()
            .map(|t| t.connection.id())
            .find(|id| Some(id) != self.root.shell.target_id().as_ref());
        if let Some(id) = other {
            self.dispatch(ShellAction::SelectTarget(id), cx);
        }
    }

    fn pick_stopped_machine(&mut self, cx: &mut Context<Self>) {
        let stopped = self
            .root
            .shell
            .targets
            .iter()
            .find(|t| dot_of(t) == DotTone::Gray)
            .map(|t| t.connection.id());
        if let Some(id) = stopped {
            self.dispatch(ShellAction::SelectTarget(id), cx);
        }
    }

    fn key_down(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let platform = castle_kit::key_chord::Platform::current();
        if e.keystroke.key == "escape" {
            if self.root.shell.switcher.is_presented() {
                self.dispatch(ShellAction::Switcher(PresentationAction::Dismiss), cx);
                return;
            }
            if self.root.shell.chip_open() {
                self.dispatch(ShellAction::Picker(PresentationAction::Dismiss), cx);
                return;
            }
            if self.root.shell.docker_popover.is_presented() {
                self.dispatch(ShellAction::DockerPopover(PresentationAction::Dismiss), cx);
                return;
            }
        }
        if let Some(command) = command_for(&e.keystroke, platform) {
            self.run_command(command, cx);
        }
    }

    /// Whether the page on show can take a command of the Machine or Container menu now (the right page, not behind a notice, a row
    /// selected that the command fits).
    pub fn page_command_enabled(&self, command: page_menu::PageCommand, cx: &gpui::App) -> bool {
        if self.covered() {
            return false;
        }
        let Some(page) = command.page() else {
            // Copy Docker Context Command: on every page, while the chosen target is a Colima machine.
            return self.root.shell.picked_machine().is_some();
        };
        if self.root.shell.page != page {
            return false;
        }
        let view = self.page_view.clone();
        match page {
            ShellPage::Machines => view
                .downcast::<crate::machines::MachinesView>()
                .is_ok_and(|v| v.read(cx).menu_enabled(command)),
            ShellPage::Images => view
                .downcast::<crate::images::ImagesView>()
                .is_ok_and(|v| v.read(cx).menu_enabled(command)),
            ShellPage::Volumes => view
                .downcast::<crate::volumes::VolumesView>()
                .is_ok_and(|v| v.read(cx).menu_enabled(command)),
            ShellPage::Networks => view
                .downcast::<crate::networks::NetworksView>()
                .is_ok_and(|v| v.read(cx).menu_enabled(command)),
            ShellPage::Pods => view
                .downcast::<crate::pods::page::KubePage>()
                .is_ok_and(|v| v.read(cx).menu_enabled(command)),
            _ => view
                .downcast::<crate::containers::ContainersView>()
                .is_ok_and(|v| v.read(cx).menu_enabled(command)),
        }
    }

    /// The commands of the page menus the page on show takes now.
    fn page_commands_on(&self, cx: &gpui::App) -> Vec<page_menu::PageCommand> {
        page_menu::PageCommand::ALL
            .into_iter()
            .filter(|c| self.page_command_enabled(*c, cx))
            .collect()
    }

    /// Watches the page just built: when what its menu can do changes (a row selected, a machine started), the window is drawn again so
    /// its handlers follow.
    fn watch_page(&mut self, cx: &mut Context<Self>) {
        self.page_watch = None;
        let page_view = self.page_view.clone();
        let check = |this: &mut Self, cx: &mut Context<Self>| {
            let on = this.page_commands_on(cx);
            if on != this.menu_on {
                cx.notify();
            }
        };
        macro_rules! watch {
            ($view:ty) => {
                if let Ok(v) = page_view.clone().downcast::<$view>() {
                    self.page_watch = Some(cx.observe(&v, move |this, _, cx| check(this, cx)));
                    return;
                }
            };
        }
        watch!(crate::machines::MachinesView);
        watch!(crate::images::ImagesView);
        watch!(crate::volumes::VolumesView);
        watch!(crate::networks::NetworksView);
        watch!(crate::pods::page::KubePage);
        watch!(crate::containers::ContainersView);
    }

    /// Does a command of the Machine or Container menu on the page's selected row.
    pub fn run_page_command(&mut self, command: page_menu::PageCommand, cx: &mut Context<Self>) {
        if !self.page_command_enabled(command, cx) {
            return;
        }
        let Some(page) = command.page() else {
            if let Some(machine) = self.root.shell.picked_machine() {
                let text = format!(
                    "docker context use {}",
                    desk_state::settings::context_of_machine(machine)
                );
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            }
            return;
        };
        let view = self.page_view.clone();
        macro_rules! run {
            ($view:ty) => {
                if let Ok(v) = view.downcast::<$view>() {
                    v.update(cx, |v, cx| v.menu_run(command, cx));
                }
            };
        }
        match page {
            ShellPage::Machines => run!(crate::machines::MachinesView),
            ShellPage::Images => run!(crate::images::ImagesView),
            ShellPage::Volumes => run!(crate::volumes::VolumesView),
            ShellPage::Networks => run!(crate::networks::NetworksView),
            ShellPage::Pods => run!(crate::pods::page::KubePage),
            _ => run!(crate::containers::ContainersView),
        }
    }

    /// Whether the window is the Mac's first run: the Swift window has no sidebar and no toolbar, only the title.
    fn bare_first_run(&self) -> bool {
        castle_kit::key_chord::Platform::current().is_mac() && self.page() == PageId::FirstRun
    }

    /// Does what a window chord does. The key handler calls it, and so do the Mac's menu items (the menu bar has the same commands with
    /// their keys beside them).
    pub fn run_command(&mut self, command: Command, cx: &mut Context<Self>) {
        match command {
            Command::Page(p) => self.dispatch(ShellAction::ShowPage(p), cx),
            Command::ToggleSidebar => self.dispatch(ShellAction::ToggleSidebar, cx),
            Command::OpenInNewWindow
                if self.root.shell.target_id().is_some()
                    && !matches!(
                        self.root.shell.page,
                        ShellPage::Settings | ShellPage::About | ShellPage::FirstRun
                    ) =>
            {
                self.dispatch(ShellAction::OpenInNewWindowTapped, cx)
            }
            Command::OpenInNewWindow => {}
            Command::MigrateFromDockerDesktop => self.open_migrate(cx),
            Command::Help(item) => self.dispatch(ShellAction::HelpTapped(item), cx),
            Command::OpenSwitcher => self.dispatch(ShellAction::SwitcherTapped, cx),
            Command::Host(n) => self.dispatch(ShellAction::ChooseNumber(n), cx),
        }
    }
}

/// The band of the Mac's first run: the app's name centred between the traffic lights and the right edge, as the Swift title bar.
fn title_band(theme: &castle_kit::Theme) -> gpui::AnyElement {
    div()
        .h(px(sidebar::BAND))
        .flex_none()
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            castle_kit::text_style(div(), castle_tokens::TextStyle::CalloutSemibold)
                .text_color(theme.color(&color::TEXT))
                .child(crate::launch::APP_NAME),
        )
        .test_id("toolbar")
        .into_any_element()
}

/// Eleven machines in every state, one with a long name: the picker's `many-machines` and `long-name` pictures (the Swift fakes).
fn synthetic_machines() -> Vec<ConnectionStatus> {
    use desk_model::{DeskError, ErrorCode};
    let since = desk_model::Timestamp::default();
    let up = Reachability::Reachable { latency_ms: 1 };
    let stopped = || Reachability::Unreachable {
        error: DeskError::new(ErrorCode::MachineNotRunning, "Machine is not running"),
        since,
    };
    let broken = || Reachability::Unreachable {
        error: DeskError::new(ErrorCode::CommandFailed, "The machine failed to start"),
        since,
    };
    let rows: Vec<(&str, Reachability)> = vec![
        (
            "integration-tests-with-a-very-long-project-name",
            up.clone(),
        ),
        ("default", up.clone()),
        ("work", stopped()),
        ("builder", Reachability::Connecting),
        ("k3s", up.clone()),
        ("legacy-x86", stopped()),
        ("broken", broken()),
        ("scratch", Reachability::Connecting),
        ("db", up.clone()),
        ("ci-runner-01", stopped()),
        ("ci-runner-02", stopped()),
    ];
    rows.into_iter()
        .map(|(name, reachability)| ConnectionStatus {
            connection: Connection::new(
                name,
                TargetKind::Colima {
                    profile: name.to_string(),
                },
            ),
            reachability,
            engine_version: None,
            kube_version: None,
            containers: None,
            pods: None,
            last_seen: None,
        })
        .collect()
}

/// The notice of a page the chosen target cannot show, drawn as the shared full-page screen. Install Colima opens the install page
/// (`screens::draw` does it); Switch host opens the list of connections.
fn notice_view(
    n: &desk_state::shell::PageNotice,
    shell: &Shell,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> gpui::AnyElement {
    let me = cx.entity();
    // A page's own notice (J3's: Pods, Services, Commands, Docker pages on a cluster, with working buttons) wins over the generic one.
    if let Some(el) = crate::notices::draw_page_notice(n, shell, &me, window, cx) {
        return el;
    }
    let prefix = format!("{}.notice", n.page.id());
    let screen = crate::screens::draw(
        crate::screens::notice(n),
        &prefix,
        window,
        cx,
        &|g| match g {
            crate::screens::Go::SwitchHost => {
                let me = me.clone();
                std::rc::Rc::new(move |_, _, cx| {
                    me.update(cx, |s, cx| s.act(ShellAction::OpenSwitcher, cx))
                })
            }
            _ => std::rc::Rc::new(|_, _, _| {}),
        },
    );
    // The page's own id stays (`page.machines`, text: the page title), so a flow that opens a page finds it whether the page or its
    // notice is on show.
    div()
        .size_full()
        .child(screen)
        .test_id(format!("page.{}", n.page.id()))
        .text(n.page.title())
        .into_any_element()
}

/// The title of a window on `page`: "Containers — Colima Desk"; the first run is just "Colima Desk".
fn page_title(page: PageId) -> String {
    crate::window_title((page != PageId::FirstRun).then(|| page.title()))
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let want = self.built_key();
        // A page the chosen target cannot show is not built: its notice is drawn in its place. (Built behind the notice, the Machines
        // page would write its own choice into the shared target, and every page would read the target and start work for nothing.)
        // The page is built when the target changes to one that can show it, because the key then differs from the page last built.
        if !self.covered() && self.built_for != want {
            let page_state = if self.shell_state.is_some() {
                None
            } else {
                self.env.state.clone()
            };
            // A page that is gone takes its buttons with it: the new page gets its own handle.
            self.slots.release();
            self.slots = ToolbarSlots::new();
            self.slots
                .set_add_address(self.root.shell.add_address.clone());
            let focused_before = window.focused(cx);
            self.page_view = Self::build(
                &self.env,
                self.page(),
                &self.root.shell.target,
                self.root.shell.target_id(),
                want.2.clone(),
                want.3,
                page_state,
                &self.slots,
                cx.entity_id(),
                &self.navigator,
                &self.jobs,
                window,
                cx,
            );
            self.built_for = want;
            self.watch_page(cx);
            // The page that had the keyboard is gone with its controls (a button of its toolbar, a row of its list). A new page that took
            // the keyboard as it was built (its list, as on Swift) keeps it; otherwise, unless the keyboard is on one of the window's own
            // controls, which stay, the window takes it, so the next chord works (N1).
            let page_took_it = window
                .focused(cx)
                .is_some_and(|f| Some(&f) != focused_before.as_ref());
            if !page_took_it && !self.window_control_focused(window, cx) {
                window.focus(&self.focus, cx);
            }
        }
        // The control that had the keyboard is gone (the page changed, the sidebar folded, a sheet closed): the window takes it, so the
        // next chord, Tab or Escape works (N1). A control that is still there (a sidebar row after a chord) keeps it.
        let sidebar_open = self.root.shell.sidebar_open;
        if self.sidebar_was_open != sidebar_open || window.focused(cx).is_none() {
            self.sidebar_was_open = sidebar_open;
            window.focus(&self.focus, cx);
        }
        if let Some(id) = self.pending_focus.take() {
            // As if the person had pressed Tab until this row: the ring shows while the keyboard navigates.
            castle_kit::focus_ring::keyed_focus_handle(
                gpui::ElementId::from((gpui::ElementId::from(id), "focus")),
                window,
                cx,
            )
            .focus(window, cx);
            castle_kit::keyboard_navigation::note_key(&gpui::Keystroke::parse("tab").unwrap(), cx);
        }
        // The window's title follows the page (the desktop shows it in the overview and Alt+Tab).
        let title = page_title(self.page());
        if title != self.window_title {
            window.set_window_title(&title);
            self.window_title = title;
        }
        let theme = cx.theme();
        // The Mac's first run is the Swift window: no sidebar and no toolbar, the app's name in the title band between the traffic lights
        // (the pages stay off until an engine is chosen). Elsewhere it is a page of the shell.
        let bare_first_run = self.bare_first_run();
        let sidebar = (self.root.shell.sidebar_open && !bare_first_run)
            .then(|| sidebar::render(self, window, cx));
        let toolbar = if bare_first_run {
            title_band(&theme)
        } else {
            toolbar::render(self, window, cx)
        };
        let menu = toolbar::menu(self, window, cx);
        let copy_row = self.copy_rows(window, cx);
        let migrate = self.migrate.clone();
        let toast_line = self.root.shell.toast.clone();
        // A page the chosen target cannot show: its notice in place of the page (the page behind it is still built, so the target may
        // change under it and the page is there when the person switches host).
        let body: gpui::AnyElement = match (self.unreachable(), self.notice()) {
            (Some(u), _) => {
                let page = u.page;
                div()
                    .size_full()
                    .child(switcher::unreachable_view(&u, window, cx))
                    .test_id(format!("page.{}", page.id()))
                    .text(page.title())
                    .into_any_element()
            }
            (None, Some(n)) => notice_view(&n, &*self, window, cx),
            (None, None) => self.page_view.clone().into_any_element(),
        };
        let switcher_open = self.root.shell.switcher.is_presented();
        if switcher_open && !self.switcher_was_open {
            // The popover just opened: its field is empty and has the keyboard.
            let field = self.switcher_field.clone();
            field.set_value(
                self.pending_filter.take().as_deref().unwrap_or(""),
                window,
                cx,
            );
            window.defer(cx, move |window, cx| field.focus(window, cx));
        }
        if !switcher_open && self.switcher_was_open && !self.window_control_focused(window, cx) {
            // Shut with the keyboard in its field, on the window or on the page that reloaded under it: it goes back to the button.
            let handle = castle_kit::focus_ring::keyed_focus_handle(
                gpui::ElementId::from((gpui::ElementId::from("shell-switcher"), "focus")),
                window,
                cx,
            );
            window.defer(cx, move |window, cx| handle.focus(window, cx));
        }
        self.switcher_was_open = switcher_open;
        let switcher_popover = switcher::popover(self, window, cx);
        // The Machine and Container menus: a command's handler is on the window only while the page can take it, so the menu item is
        // greyed otherwise (GPUI asks whether the action is available on the focused path).
        let on = self.page_commands_on(cx);
        self.menu_on = on.clone();
        let mut root = div()
            .key_context(page_menu::key_context(self.root.shell.page))
            .size_full()
            .relative()
            .flex()
            .bg(theme.color(&color::PAGE))
            .track_focus(&self.focus)
            // A mouse down turns the focus ring off; Tab and Shift+Tab move focus along the tab stops (spec shell-S60).
            .keyboard_navigation()
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.key_down(e, cx)))
            .children(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .relative()
                    .flex()
                    .flex_col()
                    .child(toolbar)
                    .children(copy_row)
                    .child(div().flex_1().min_h_0().child(body))
                    .children(menu),
            )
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
            .children(switcher_popover)
            .child(migrate);
        macro_rules! take {
            ($command:expr, $action:ty) => {
                if on.contains(&$command) {
                    root =
                        root.on_action(cx.listener(|this, _: &$action, _, cx| {
                            this.run_page_command($command, cx)
                        }));
                }
            };
        }
        use page_menu::PageCommand as C;
        take!(C::NewMachine, page_menu::NewMachine);
        take!(C::StartMachine, page_menu::StartMachine);
        take!(C::StopMachine, page_menu::StopMachine);
        take!(C::RestartMachine, page_menu::RestartMachine);
        take!(C::DeleteMachine, page_menu::DeleteMachine);
        take!(C::RefreshMachines, page_menu::RefreshMachines);
        take!(C::NewContainer, page_menu::NewContainer);
        take!(C::StartContainer, page_menu::StartContainer);
        take!(C::StopContainer, page_menu::StopContainer);
        take!(C::RestartContainer, page_menu::RestartContainer);
        take!(C::PauseContainer, page_menu::PauseContainer);
        take!(C::ResumeContainer, page_menu::ResumeContainer);
        take!(C::CopyDockerContext, page_menu::CopyDockerContext);
        take!(C::StatsTogglePause, page_menu::StatsTogglePause);
        take!(C::FilesEnclosingFolder, page_menu::FilesEnclosingFolder);
        take!(C::FilesCopyPath, page_menu::FilesCopyPath);
        take!(C::FilesDownload, page_menu::FilesDownload);
        take!(C::LogsFind, page_menu::LogsFind);
        take!(C::LogsNext, page_menu::LogsNext);
        take!(C::LogsPrevious, page_menu::LogsPrevious);
        take!(C::LogsSave, page_menu::LogsSave);
        take!(C::LogsClear, page_menu::LogsClear);
        take!(C::PullImage, page_menu::PullImage);
        take!(C::ImportImage, page_menu::ImportImage);
        take!(C::PruneImages, page_menu::PruneImages);
        take!(C::NewVolume, page_menu::NewVolume);
        take!(C::PruneVolumes, page_menu::PruneVolumes);
        take!(C::NewNetwork, page_menu::NewNetwork);
        take!(C::PruneNetworks, page_menu::PruneNetworks);
        take!(C::ShowPodLogs, page_menu::ShowPodLogs);
        take!(C::DeletePod, page_menu::DeletePod);
        take!(C::OpenPodTerminal, page_menu::OpenPodTerminal);
        root.test_id("shell.root").focus(&self.focus)
    }
}
