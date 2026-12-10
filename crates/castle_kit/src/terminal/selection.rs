// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Selection on the grid (TERM-05): drag, word (double click), line (triple click), block, select all, copy text.
//! Coordinates are viewport (row, column); the grid keeps them anchored to the content while it scrolls.
use super::grid::{SelectedSpan, TermGrid};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionKind {
    /// Drag: cell to cell.
    Simple,
    /// Alt-drag: a rectangle.
    Block,
    /// Double click: the word.
    Word,
    /// Triple click: the whole line.
    Line,
}

impl From<SelectionKind> for SelectionType {
    fn from(k: SelectionKind) -> Self {
        match k {
            SelectionKind::Simple => SelectionType::Simple,
            SelectionKind::Block => SelectionType::Block,
            SelectionKind::Word => SelectionType::Semantic,
            SelectionKind::Line => SelectionType::Lines,
        }
    }
}

impl TermGrid {
    /// Starts a selection at the viewport cell; `right_half` is whether the pointer is in the right half of the cell.
    pub fn start_selection(&mut self, kind: SelectionKind, row: u16, col: u16, right_half: bool) {
        let p = self.point_of(row, col);
        let side = if right_half { Side::Right } else { Side::Left };
        self.term.selection = Some(Selection::new(kind.into(), p, side));
    }

    pub fn update_selection(&mut self, row: u16, col: u16, right_half: bool) {
        let p = self.point_of(row, col);
        let side = if right_half { Side::Right } else { Side::Left };
        if let Some(s) = self.term.selection.as_mut() {
            s.update(p, side);
        }
    }

    pub fn clear_selection(&mut self) {
        self.term.selection = None;
    }

    pub fn has_selection(&self) -> bool {
        self.term
            .selection
            .as_ref()
            .map(|s| !s.is_empty())
            .unwrap_or(false)
    }

    /// Selects everything: the scrollback and the screen.
    pub fn select_all(&mut self) {
        let top = Point::new(self.term.topmost_line(), Column(0));
        let bottom = Point::new(self.term.bottommost_line(), self.term.last_column());
        let mut s = Selection::new(SelectionType::Simple, top, Side::Left);
        s.update(bottom, Side::Right);
        self.term.selection = Some(s);
    }

    /// The selected text (what Copy puts on the clipboard); None when nothing is selected.
    pub fn selection_text(&self) -> Option<String> {
        let t = self.term.selection_to_string()?;
        let t = t.trim_end_matches('\n').to_string();
        (!t.is_empty()).then_some(t)
    }

    /// The selection as spans of the viewport rows (a row outside the view is left out).
    pub fn selected_spans(&self) -> Vec<SelectedSpan> {
        let Some(sel) = self.term.selection.as_ref() else {
            return vec![];
        };
        let Some(range) = sel.to_range(&self.term) else {
            return vec![];
        };
        let offset = self.display_offset() as i32;
        let rows = self.rows() as i32;
        let cols = self.columns() as usize;
        let mut spans = vec![];
        for row in 0..rows {
            let line = Line(row - offset);
            if line < range.start.line || line > range.end.line {
                continue;
            }
            let (a, b) = if range.is_block {
                (
                    range.start.column.0.min(range.end.column.0),
                    range.start.column.0.max(range.end.column.0),
                )
            } else {
                let a = if line == range.start.line {
                    range.start.column.0
                } else {
                    0
                };
                let b = if line == range.end.line {
                    range.end.column.0
                } else {
                    cols - 1
                };
                (a, b)
            };
            spans.push(SelectedSpan {
                row: row as u16,
                col_start: a as u16,
                col_end: b.min(cols - 1) as u16,
            });
        }
        spans
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g() -> TermGrid {
        let mut g = TermGrid::new(40, 6, 100);
        g.feed(b"alpha beta gamma\r\nsecond line here\r\nthird");
        g
    }

    #[test]
    fn a_drag_selects_cells_and_copies_the_text() {
        let mut g = g();
        g.start_selection(SelectionKind::Simple, 0, 0, false);
        g.update_selection(0, 4, true);
        assert_eq!(g.selection_text().unwrap(), "alpha");
        assert_eq!(
            g.screen().selection,
            vec![SelectedSpan {
                row: 0,
                col_start: 0,
                col_end: 4
            }]
        );
        g.clear_selection();
        assert!(g.selection_text().is_none() && g.screen().selection.is_empty());
    }

    #[test]
    fn a_drag_over_two_lines_takes_the_rest_of_the_first_and_the_start_of_the_second() {
        let mut g = g();
        g.start_selection(SelectionKind::Simple, 0, 6, false);
        g.update_selection(1, 5, true);
        assert_eq!(g.selection_text().unwrap(), "beta gamma\nsecond");
    }

    #[test]
    fn double_click_selects_a_word_triple_click_the_line() {
        let mut g = g();
        g.start_selection(SelectionKind::Word, 0, 7, false);
        assert_eq!(g.selection_text().unwrap(), "beta");
        g.start_selection(SelectionKind::Line, 1, 3, false);
        assert_eq!(g.selection_text().unwrap(), "second line here");
    }

    #[test]
    fn block_selection_is_a_rectangle() {
        let mut g = g();
        g.start_selection(SelectionKind::Block, 0, 0, false);
        g.update_selection(1, 4, true);
        assert_eq!(g.selection_text().unwrap(), "alpha\nsecon");
    }

    #[test]
    fn select_all_takes_the_scrollback_too() {
        let mut g = TermGrid::new(40, 5, 100);
        for i in 0..12 {
            g.feed(format!("row {i}\r\n").as_bytes());
        }
        g.select_all();
        let t = g.selection_text().unwrap();
        assert!(t.starts_with("row 0\n") && t.contains("row 11"));
    }

    #[test]
    fn the_selection_stays_on_its_content_while_the_view_scrolls() {
        let mut g = TermGrid::new(40, 5, 100);
        for i in 0..12 {
            g.feed(format!("row {i}\r\n").as_bytes());
        }
        g.scroll_to_top();
        g.start_selection(SelectionKind::Line, 0, 0, false);
        assert_eq!(g.selection_text().unwrap(), "row 0");
        g.scroll_to_bottom();
        assert!(
            g.screen().selection.is_empty(),
            "the selected line is out of view"
        );
        g.scroll_to_top();
        assert_eq!(g.screen().selection.len(), 1);
    }
}
