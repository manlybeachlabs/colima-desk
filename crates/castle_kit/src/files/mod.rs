// Colima Desk's own: written for castle_kit (MIT); the rules are those of `Sources/DeskFiles/FilesModel.swift`.
//! The file browser (KIT-011): a tree in a table (Name, Date Modified, Size, Kind) whose folders open in place, a path line over it when
//! the view is away from its root, and a text preview under it. The Files tab of the Swift app, drawn from data the page hands over
//! (the page's reducer owns the listing, the open folders, the selection and the preview; this only draws them and reports the
//! person's moves as [`FilesEvent`]s).
//!
//! Test ids, for a view whose id is `containers-files`: `containers-files-row-<name>`, `-toggle-<name>`, `-sort-<column>`, `-header`,
//! `-list`, `-up`, `-crumb-<n>`, `-path`, `-loading`, `-error`, `-empty`, `-truncated`, `-preview`, `-no-preview`, `-menu`.

pub mod model;
pub mod view;

pub use model::{
    crumbs, crumbs_in, format_size, is_inside, kind_word, parent_of, preview_decision,
    resolve_link, sort_nodes, text_of, Crumb, FileNode, FileRow, FolderState, Listing, NodeKind,
    Preview, PreviewDecision, SortColumn, DOWNLOAD_LIMIT, PREVIEW_LIMIT,
};
pub use view::{
    FilesData, FilesEvent, FilesMenuCommand, FilesView, FilesViewState, DATE_WIDTH, HEADER_HEIGHT,
    INDENT, KIND_WIDTH, PREVIEW_HEIGHT, ROW_HEIGHT, SIZE_WIDTH,
};

#[cfg(test)]
mod tests;
