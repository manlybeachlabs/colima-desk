// Colima Desk's own: written for castle_kit (MIT).
//! The data table (KIT-004): see [`Table`], [`TableState`] and [`TableEvent`].

pub mod model;
pub mod state;
pub mod view;

pub use model::{
    clamp_width, display_rows, nav_target, visible_keys, Align, ClickMods, Column, DisplayRow, Nav,
    Selection, Sort, SortDir, TableRow,
};
pub use state::{OpenMenu, TableEvent, TableState};
pub use view::{
    mono_cell, secondary_cell, status_cell, text_cell, GroupHead, RowAction, Table, CELL_INSET,
    HEADER_HEIGHT, ROW_HEIGHT, ROW_INSET,
};

#[cfg(test)]
mod tests;
