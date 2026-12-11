// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The four tabs of the detail pane that job u7-containers-tabs fills: Logs, Terminal, Stats and Files. Each is a module with the same
//! fixed constructor:
//!
//! ```ignore
//! pub fn view(ctx: TabContext, window: &mut Window, cx: &mut App) -> AnyView
//! ```
//!
//! The page builds the view once for a container and tab and keeps it while both stay the same (so a log stream lives as long as the
//! tab shows), and builds a new one when the person chooses another container or tab (the old view is dropped, which stops its streams).
//! The view fills the whole body of the pane under the tab bar; its root should be `size_full()`.

use super::page::ContainersView;
use desk_state::containers::{ContainersAction, Tab};
use desk_state::containers_tabs::{TabsAction, TabsState};
use gpui::{App, Context, Entity, WeakEntity};

pub mod files;
pub mod logs;
pub mod stats;
pub mod terminal;

/// What a tab needs to know: the page that owns its state.
#[derive(Clone)]
pub struct TabContext {
    pub page: WeakEntity<ContainersView>,
    /// A picture's named state (`castle_render --state <name>`), one of [`STATES`]; `None` in the app. A tab that gets one draws it from
    /// invented lines and readings instead of opening streams, so the picture is the same on every machine.
    pub state: Option<String>,
}

/// Runs `f` on the view once the current update is over (a view is built while the page renders, and the page cannot be reached then).
pub(crate) fn later<V: 'static>(
    cx: &mut Context<V>,
    f: impl FnOnce(&mut V, &mut Context<V>) + 'static,
) {
    let me = cx.entity().downgrade();
    cx.defer(move |cx| {
        me.update(cx, f).ok();
    });
}

/// What the page tells the open tab's view after its reducer ran an action of that tab (the view moves its kit widgets with it).
#[derive(Clone, Debug)]
pub struct TabEvent(pub TabsAction);

impl gpui::EventEmitter<TabEvent> for ContainersView {}

/// A command of the Container menu for the log view (Find in Logs, Next and Previous Match, Save Logs, Clear Logs): the kit's widget does
/// it, so the page tells the open Logs tab.
#[derive(Clone, Copy, Debug)]
pub struct TabCommand(pub crate::shell::page_menu::PageCommand);

impl gpui::EventEmitter<TabCommand> for ContainersView {}

/// How a tab view reaches its state: the page's `ContainersState::tabs` child. The view never owns the state or an effect runner; it
/// sends the tab's actions to the page, reads the child in `render`, and listens for [`TabEvent`].
#[derive(Clone)]
pub(crate) struct Link {
    page: WeakEntity<ContainersView>,
    /// A picture's named state; `None` in the app.
    pub picture: Option<String>,
}

impl Link {
    pub fn new(ctx: &TabContext) -> Self {
        Self {
            page: ctx.page.clone(),
            picture: ctx.state.clone(),
        }
    }

    /// A person's (or a widget's) action for the tab, through the page's reducer.
    pub fn send(&self, action: TabsAction, cx: &mut App) {
        self.page
            .update(cx, |p, cx| p.dispatch(ContainersAction::Tabs(action), cx))
            .ok();
    }

    /// The same, once the page has finished drawing: a view is built while the page renders, and the page cannot be reached then.
    pub fn send_later(&self, action: TabsAction, cx: &mut App) {
        let link = self.clone();
        cx.defer(move |cx| link.send(action, cx));
    }

    /// A picture's action, without effects (invented lines and readings). The view follows it itself, so the kit calls and the
    /// reducer's steps keep the order the picture was written in.
    pub fn quiet(&self, action: TabsAction, cx: &mut App) {
        self.page.update(cx, |p, cx| p.tab_quiet(action, cx)).ok();
    }

    /// A picture's made-up state: it goes in as an action of the tab (`TabsAction::Stage`).
    pub fn draw(&self, f: impl FnOnce(&mut TabsState), cx: &mut App) {
        self.page.update(cx, |p, cx| p.tab_draw(f, cx)).ok();
    }

    /// The page's tab child, while there is one.
    pub fn state<'a>(&self, cx: &'a App) -> Option<&'a TabsState> {
        self.page
            .upgrade()
            .and_then(|p| p.read(cx).state.tabs.as_ref())
    }

    /// The page, to listen to.
    pub fn page(&self) -> Option<Entity<ContainersView>> {
        self.page.upgrade()
    }

    /// Calls `f` for each [`TabEvent`] of the page.
    pub fn listen<V: 'static>(
        &self,
        cx: &mut Context<V>,
        f: impl Fn(&mut V, &TabsAction, &mut Context<V>) + 'static,
    ) {
        if let Some(page) = self.page() {
            cx.subscribe(&page, move |this, _, ev: &TabEvent, cx| f(this, &ev.0, cx))
                .detach();
        }
    }
}

/// The tab each named state of this folder shows, and the names themselves. The page selects the tab and builds it with the name.
pub const STATES: &[(&str, desk_state::containers::Tab)] = &[
    ("tab-logs", Tab::Logs),
    ("logs-following", Tab::Logs),
    ("logs-paused", Tab::Logs),
    ("logs-search", Tab::Logs),
    ("logs-search-none", Tab::Logs),
    ("logs-no-timestamps", Tab::Logs),
    ("logs-no-wrap", Tab::Logs),
    ("logs-text-bigger", Tab::Logs),
    ("logs-colours", Tab::Logs),
    ("logs-colours-stripped", Tab::Logs),
    ("logs-empty", Tab::Logs),
    ("logs-connecting", Tab::Logs),
    ("logs-ended", Tab::Logs),
    ("logs-error", Tab::Logs),
    ("logs-long-lines", Tab::Logs),
    ("logs-many-rows", Tab::Logs),
    ("logs-selected", Tab::Logs),
    ("logs-toast", Tab::Logs),
    ("terminal-shell", Tab::Terminal),
    ("terminal-connecting", Tab::Terminal),
    ("terminal-exited", Tab::Terminal),
    ("terminal-failed", Tab::Terminal),
    ("terminal-not-running", Tab::Terminal),
    ("terminal-big-text", Tab::Terminal),
    ("terminal-long-line", Tab::Terminal),
    ("terminal-many-rows", Tab::Terminal),
    ("stats-live", Tab::Stats),
    ("stats-loading", Tab::Stats),
    ("stats-paused", Tab::Stats),
    ("stats-not-running", Tab::Stats),
    ("stats-error", Tab::Stats),
    ("stats-long-name", Tab::Stats),
    ("files-list", Tab::Files),
    ("files-folder", Tab::Files),
    ("files-deep-path", Tab::Files),
    ("files-empty", Tab::Files),
    ("files-error", Tab::Files),
    ("files-loading", Tab::Files),
    ("files-long-names", Tab::Files),
    ("files-many-rows", Tab::Files),
    ("files-preview-text", Tab::Files),
    ("files-preview-binary", Tab::Files),
    ("files-preview-link", Tab::Files),
    ("files-preview-truncated", Tab::Files),
    ("files-menu", Tab::Files),
    ("files-toast", Tab::Files),
];

/// The tab a named state of this folder shows, when `name` is one of them.
pub fn tab_of_state(name: &str) -> Option<desk_state::containers::Tab> {
    STATES.iter().find(|(n, _)| *n == name).map(|(_, t)| *t)
}

pub(crate) mod common;
