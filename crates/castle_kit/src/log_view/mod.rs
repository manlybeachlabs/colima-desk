// Colima Desk's own: written for castle_kit (MIT); the row list idea is Blitz's transcript list.
//! The log view (KIT-009): virtualised lines (100,000 and more cost what the screen holds), follow, pause, search with a match count,
//! wrap on and off, text size, copy and selection. See [`LogViewState`] (the page keeps one entity), [`LogView`] (the lines and the
//! footer notes) and [`LogToolbar`] (the search field and the buttons of the Logs tab).
//!
//! Test ids, for a view whose id is `logs`: `logs-list`, `logs-row-<n>`, `logs-empty`, `logs-error`, `logs-search`, `logs-search-summary`,
//! `logs-previous`, `logs-next`, `logs-timestamps`, `logs-colours`, `logs-wrap`, `logs-follow`, `logs-copy`, `logs-save`, `logs-clear`,
//! `logs-service`, `logs-new-lines`, `logs-dropped-note`, `logs-ended-note`, `logs-failed-note`, `logs-reconnect`.

pub mod model;
pub mod state;
pub mod view;

pub use model::{
    ansi_runs, ansi_strip, find_ranges, row_text, AnsiColour, AnsiRun, LogBuffer, LogEntry,
    MatchRef, RowText, DEFAULT_CAPACITY, DEFAULT_TEXT_SIZE, MAX_TEXT_SIZE, MIN_TEXT_SIZE,
};
pub use state::{LogEvent, LogViewState, StreamState};
pub use view::{error_screen, LogToolbar, LogView};

#[cfg(test)]
mod tests;
