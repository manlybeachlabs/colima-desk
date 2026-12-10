// Colima Desk's own: written for castle_kit (MIT); `grid`, `keys` and `selection` are adapted from Blitz's `blitz_term`.
//! The terminal view (KIT-010): an `alacritty_terminal` grid drawn in GPUI over a [`TerminalLink`] (the page adapts `desk_model::TerminalSession` to it) (a container's shell, a
//! Colima machine's, a pod's). Typing, Ctrl keys, colours, resize, scrollback, selection, copy and paste.
//!
//! The page makes one [`TerminalState`] entity, calls [`TerminalState::connect`] with the session its `Exec` client opened, draws
//! [`TerminalView`] (the toolbar, the screen and the status line) and listens to [`TerminalEvent`]s. Test ids: `terminal-pane`,
//! `terminal-view`, `terminal-font-smaller`, `terminal-font-reset`, `terminal-font-bigger`, `terminal-copy`, `terminal-paste`,
//! `terminal-clear`, `terminal-status`, `terminal-reconnect`.

pub mod grid;
pub mod keys;
pub mod selection;
pub mod session;
pub mod state;
pub mod view;

pub use grid::{
    CellFlags, ColorSpec, CursorKind, CursorPos, GridEvent, ModeFlags, Screen, ScreenLine,
    SelectedSpan, StyledRun, TermGrid, MIN_COLUMNS, MIN_ROWS,
};
pub use keys::{encode_key, Key, Mods};
pub use selection::SelectionKind;
pub use session::{LinkFuture, TerminalLink, TerminalSize};
pub use state::{TermStatus, TerminalEvent, TerminalState, DEFAULT_FONT_SIZE, DEFAULT_SCROLLBACK};
pub use view::{ansi_colour, TerminalView};

#[cfg(test)]
mod tests;
