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

use desk_model::{Container, DeskClients, TargetId};
use desk_state::containers::Tab;

pub mod files;
pub mod logs;
pub mod stats;
pub mod terminal;

/// What a tab needs to know.
#[derive(Clone)]
pub struct TabContext {
    pub clients: DeskClients,
    pub target: TargetId,
    /// The host name when the target is an SSH host.
    pub host: Option<String>,
    pub container: Container,
    /// A picture's named state (`castle_render --state <name>`), one of [`STATES`]; `None` in the app. A tab that gets one draws it from
    /// invented lines and readings instead of opening streams, so the picture is the same on every machine.
    pub state: Option<String>,
    /// The folder the Terminal tab starts in (the Files tab's "Open in Terminal"); `None`: the shell's own start.
    pub terminal_dir: Option<String>,
    /// How a tab asks the page to show the Terminal tab in a folder (Files: Open in Terminal). `None` in a picture.
    pub open_terminal: Option<OpenTerminal>,
}

/// What a tab calls to have the page show its Terminal tab in a folder.
pub type OpenTerminal = std::rc::Rc<dyn Fn(String, &mut gpui::App)>;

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
