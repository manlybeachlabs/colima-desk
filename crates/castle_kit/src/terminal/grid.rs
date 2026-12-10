// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The terminal grid of one tab: `alacritty_terminal` (Apache-2.0) fed with the program's bytes, read as styled runs.
//! The painter (U2) asks `screen(scroll)` for what to draw; the host reads `take_events()` for the bell, the title, an OSC 52
//! write and the answers a program asked for (they go back to the pty).
use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Osc52, TermMode};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Processor};
use alacritty_terminal::Term;
use std::sync::{Arc, Mutex};

pub const MIN_COLUMNS: u16 = 20;
pub const MIN_ROWS: u16 = 5;

/// A color as the program set it; the painter maps it to the theme (the ANSI palette of the design tokens).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSpec {
    Default,
    /// 0..=15 the ANSI colors, 16..=255 the cube and the grays.
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellFlags {
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikeout: bool,
    pub inverse: bool,
    pub hidden: bool,
}

/// Cells of one line with the same style, from column `col`; `text` holds one char per cell except wide ones (`width` cells).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyledRun {
    pub col: u16,
    pub text: String,
    pub cells: u16,
    pub fg: ColorSpec,
    pub bg: ColorSpec,
    pub flags: CellFlags,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScreenLine {
    pub runs: Vec<StyledRun>,
    /// The line continues on the next row (the program's line was wider than the grid).
    pub wrapped: bool,
}

impl ScreenLine {
    pub fn text(&self) -> String {
        self.runs
            .iter()
            .map(|r| r.text.as_str())
            .collect::<String>()
            .trim_end()
            .to_string()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorKind {
    Block,
    Underline,
    Beam,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorPos {
    pub row: u16,
    pub col: u16,
    pub kind: CursorKind,
}

/// A selected span in viewport coordinates (row, column), inclusive, for the painter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectedSpan {
    pub row: u16,
    pub col_start: u16,
    pub col_end: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModeFlags {
    pub bracketed_paste: bool,
    pub app_cursor: bool,
    pub app_keypad: bool,
    pub alt_screen: bool,
    pub mouse_report: bool,
    pub mouse_drag: bool,
    pub mouse_motion: bool,
    pub sgr_mouse: bool,
    pub focus_reporting: bool,
    pub alternate_scroll: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    pub rows: u16,
    pub cols: u16,
    pub lines: Vec<ScreenLine>,
    pub cursor: Option<CursorPos>,
    /// 0 at the bottom; lines scrolled back from it.
    pub display_offset: usize,
    pub history_size: usize,
    pub selection: Vec<SelectedSpan>,
    pub title: Option<String>,
    pub mode: ModeFlags,
}

impl Screen {
    pub fn text(&self) -> String {
        self.lines
            .iter()
            .map(|l| l.text())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// What the grid saw that is not drawing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GridEvent {
    Bell,
    Title(String),
    ResetTitle,
    /// OSC 52 write; the host decides with `decide_clipboard`.
    ClipboardStore(String),
    /// An answer to a query (cursor position, device attributes, ...): goes back to the pty.
    PtyWrite(Vec<u8>),
}

#[derive(Clone, Default)]
pub(crate) struct Listener(Arc<Mutex<Vec<GridEvent>>>);

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let mapped = match event {
            Event::Bell => GridEvent::Bell,
            Event::Title(t) => GridEvent::Title(t),
            Event::ResetTitle => GridEvent::ResetTitle,
            Event::ClipboardStore(_, text) => GridEvent::ClipboardStore(text),
            Event::PtyWrite(s) => GridEvent::PtyWrite(s.into_bytes()),
            // Reading the clipboard is never answered (REQ-TERM-016); colors and window size queries get no answer either.
            _ => return,
        };
        self.0.lock().unwrap().push(mapped);
    }
}

struct Size {
    cols: usize,
    rows: usize,
    history: usize,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows + self.history
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

pub(crate) fn clamp_size(cols: u16, rows: u16) -> (u16, u16) {
    (cols.max(MIN_COLUMNS), rows.max(MIN_ROWS))
}

fn map_color(c: Color) -> ColorSpec {
    match c {
        Color::Spec(rgb) => ColorSpec::Rgb(rgb.r, rgb.g, rgb.b),
        Color::Indexed(i) => ColorSpec::Indexed(i),
        Color::Named(n) => match n {
            NamedColor::Foreground | NamedColor::Background | NamedColor::Cursor => {
                ColorSpec::Default
            }
            NamedColor::BrightForeground => ColorSpec::Indexed(15),
            NamedColor::DimForeground => ColorSpec::Indexed(7),
            other => {
                let i = other as usize;
                match i {
                    0..=15 => ColorSpec::Indexed(i as u8),
                    // Dim black .. dim white are 260..=267 in the named range: the same hue as 0..=7.
                    _ => match other {
                        NamedColor::DimBlack => ColorSpec::Indexed(0),
                        NamedColor::DimRed => ColorSpec::Indexed(1),
                        NamedColor::DimGreen => ColorSpec::Indexed(2),
                        NamedColor::DimYellow => ColorSpec::Indexed(3),
                        NamedColor::DimBlue => ColorSpec::Indexed(4),
                        NamedColor::DimMagenta => ColorSpec::Indexed(5),
                        NamedColor::DimCyan => ColorSpec::Indexed(6),
                        NamedColor::DimWhite => ColorSpec::Indexed(7),
                        _ => ColorSpec::Default,
                    },
                }
            }
        },
    }
}

/// A virtual terminal.
pub struct TermGrid {
    pub(crate) term: Term<Listener>,
    parser: Processor,
    events: Arc<Mutex<Vec<GridEvent>>>,
    title: Option<String>,
}

impl TermGrid {
    pub fn new(cols: u16, rows: u16, scrollback: usize) -> Self {
        let (cols, rows) = clamp_size(cols, rows);
        let listener = Listener::default();
        let events = listener.0.clone();
        let config = Config {
            scrolling_history: scrollback,
            osc52: Osc52::OnlyCopy,
            ..Config::default()
        };
        let term = Term::new(
            config,
            &Size {
                cols: cols as usize,
                rows: rows as usize,
                history: 0,
            },
            listener,
        );
        Self {
            term,
            parser: Processor::new(),
            events,
            title: None,
        }
    }

    /// Feeds the program's bytes.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
        for e in self.events.lock().unwrap().iter() {
            match e {
                GridEvent::Title(t) => self.title = Some(t.clone()),
                GridEvent::ResetTitle => self.title = None,
                _ => {}
            }
        }
    }

    /// What the grid saw besides drawing, oldest first.
    pub fn take_events(&mut self) -> Vec<GridEvent> {
        std::mem::take(&mut *self.events.lock().unwrap())
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let (cols, rows) = clamp_size(cols, rows);
        let crop = self.prompt_line_to_crop(cols as usize);
        self.term.resize(Size {
            cols: cols as usize,
            rows: rows as usize,
            history: 0,
        });
        if crop {
            self.crop_reflowed_cursor_line(cols as usize);
        }
    }

    /// Whether the line the cursor ends is one unwrapped row wider than `new_cols` (a shell's prompt: it drew it at the old width and
    /// will redraw it with `\r ESC[K` on SIGWINCH, as if the row had not wrapped). Only the main screen: a full-screen program redraws all.
    fn prompt_line_to_crop(&self, new_cols: usize) -> bool {
        if self.term.mode().contains(TermMode::ALT_SCREEN) || self.term.grid().display_offset() != 0
        {
            return false;
        }
        let cursor = self.term.grid().cursor.point;
        let cols = self.term.columns();
        if new_cols >= cols || cursor.line.0 < 0 {
            return false;
        }
        let row = &self.term.grid()[cursor.line];
        if row[Column(cols - 1)].flags.contains(Flags::WRAPLINE) {
            return false;
        }
        if cursor.line.0 > 0
            && self.term.grid()[Line(cursor.line.0 - 1)][Column(cols - 1)]
                .flags
                .contains(Flags::WRAPLINE)
        {
            return false;
        }
        let Some(last) = (0..cols)
            .rev()
            .find(|c| row[Column(*c)].c != ' ' && row[Column(*c)].c != '\0')
        else {
            return false;
        };
        last >= new_cols && cursor.column.0 > last
    }

    /// After the reflow the cursor line takes several rows; keep the first (as xterm does, which does not reflow) and put the cursor
    /// at its end, so the shell's `\r ESC[K` redraw lands on the row its prompt started on and the prompt shows once.
    fn crop_reflowed_cursor_line(&mut self, new_cols: usize) {
        let mut top = self.term.grid().cursor.point.line.0;
        let bottom = top;
        while top > 0
            && self.term.grid()[Line(top - 1)][Column(new_cols - 1)]
                .flags
                .contains(Flags::WRAPLINE)
        {
            top -= 1;
        }
        if top == bottom {
            return;
        }
        self.term.grid_mut()[Line(top)][Column(new_cols - 1)]
            .flags
            .remove(Flags::WRAPLINE);
        // Down to the second row, erase from there to the end of the screen, back up, to the last column.
        let seq = format!(
            "\x1b[{}A\x1b[B\r\x1b[J\x1b[A\x1b[{}G",
            bottom - top,
            new_cols
        );
        self.parser.advance(&mut self.term, seq.as_bytes());
    }

    pub fn columns(&self) -> u16 {
        self.term.columns() as u16
    }
    pub fn rows(&self) -> u16 {
        self.term.screen_lines() as u16
    }
    pub fn history_size(&self) -> usize {
        self.term.history_size()
    }
    pub fn display_offset(&self) -> usize {
        self.term.grid().display_offset()
    }
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn scroll_lines(&mut self, delta: i32) {
        self.term.scroll_display(Scroll::Delta(delta));
    }
    pub fn scroll_page_up(&mut self) {
        self.term.scroll_display(Scroll::PageUp);
    }
    pub fn scroll_page_down(&mut self) {
        self.term.scroll_display(Scroll::PageDown);
    }
    pub fn scroll_to_top(&mut self) {
        self.term.scroll_display(Scroll::Top);
    }
    pub fn scroll_to_bottom(&mut self) {
        self.term.scroll_display(Scroll::Bottom);
    }
    /// Scrolls so that absolute line `line` (0 = the oldest line kept) is in view.
    pub fn scroll_to_absolute_line(&mut self, line: usize) {
        let hist = self.history_size() as i32;
        let rows = self.rows() as i32;
        // A line is visible at offset `o` when top = hist - o <= line < top + rows.
        let want_top = (line as i32 - rows / 2).clamp(0, hist);
        let offset = (hist - want_top).clamp(0, hist);
        let cur = self.display_offset() as i32;
        self.term.scroll_display(Scroll::Delta(offset - cur));
    }

    /// "Clear scrollback": drops the history, keeps the screen.
    pub fn clear_scrollback(&mut self) {
        self.feed(b"\x1b[3J");
        self.scroll_to_bottom();
    }

    pub fn mode_flags(&self) -> ModeFlags {
        let m = self.term.mode();
        ModeFlags {
            bracketed_paste: m.contains(TermMode::BRACKETED_PASTE),
            app_cursor: m.contains(TermMode::APP_CURSOR),
            app_keypad: m.contains(TermMode::APP_KEYPAD),
            alt_screen: m.contains(TermMode::ALT_SCREEN),
            mouse_report: m.contains(TermMode::MOUSE_REPORT_CLICK),
            mouse_drag: m.contains(TermMode::MOUSE_DRAG),
            mouse_motion: m.contains(TermMode::MOUSE_MOTION),
            sgr_mouse: m.contains(TermMode::SGR_MOUSE),
            focus_reporting: m.contains(TermMode::FOCUS_IN_OUT),
            alternate_scroll: m.contains(TermMode::ALTERNATE_SCROLL),
        }
    }

    fn line_runs(&self, line: Line) -> ScreenLine {
        let cols = self.term.columns();
        let row = &self.term.grid()[line];
        let mut runs: Vec<StyledRun> = vec![];
        for c in 0..cols {
            let cell = &row[Column(c)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                // the wide char before it already covers this cell (its run counts two)
                continue;
            }
            let flags = CellFlags {
                bold: cell.flags.contains(Flags::BOLD),
                dim: cell.flags.contains(Flags::DIM),
                italic: cell.flags.contains(Flags::ITALIC),
                underline: cell.flags.intersects(Flags::ALL_UNDERLINES),
                strikeout: cell.flags.contains(Flags::STRIKEOUT),
                inverse: cell.flags.contains(Flags::INVERSE),
                hidden: cell.flags.contains(Flags::HIDDEN),
            };
            let (fg, bg) = (map_color(cell.fg), map_color(cell.bg));
            let mut text = String::new();
            text.push(cell.c);
            for z in cell.zerowidth().into_iter().flatten() {
                text.push(*z);
            }
            let cells = if cell.flags.contains(Flags::WIDE_CHAR) {
                2
            } else {
                1
            };
            match runs.last_mut() {
                Some(last)
                    if last.fg == fg
                        && last.bg == bg
                        && last.flags == flags
                        && last.col + last.cells == c as u16 =>
                {
                    last.text.push_str(&text);
                    last.cells += cells;
                }
                _ => runs.push(StyledRun {
                    col: c as u16,
                    text,
                    cells,
                    fg,
                    bg,
                    flags,
                }),
            }
        }
        // Trailing default-styled blanks are not worth a run.
        if let Some(last) = runs.last_mut() {
            if last.bg == ColorSpec::Default && !last.flags.inverse && !last.flags.underline {
                let trimmed = last.text.trim_end_matches(' ').len();
                let removed = last.text.len() - trimmed;
                last.text.truncate(trimmed);
                last.cells -= removed as u16;
                if last.text.is_empty() {
                    runs.pop();
                }
            }
        }
        let wrapped = cols > 0 && row[Column(cols - 1)].flags.contains(Flags::WRAPLINE);
        ScreenLine { runs, wrapped }
    }

    /// What to draw now: the `rows` of the viewport as styled runs, the cursor, the selection.
    pub fn screen(&self) -> Screen {
        let rows = self.rows();
        let offset = self.display_offset();
        let mut lines = Vec::with_capacity(rows as usize);
        for r in 0..rows as i32 {
            lines.push(self.line_runs(Line(r - offset as i32)));
        }
        let cur = self.term.grid().cursor.point;
        let style = self.term.cursor_style();
        let cursor_row = cur.line.0 + offset as i32;
        let visible = self.term.mode().contains(TermMode::SHOW_CURSOR)
            && cursor_row >= 0
            && cursor_row < rows as i32;
        let kind = match style.shape {
            CursorShape::Block | CursorShape::HollowBlock => CursorKind::Block,
            CursorShape::Underline => CursorKind::Underline,
            CursorShape::Beam => CursorKind::Beam,
            CursorShape::Hidden => CursorKind::Hidden,
        };
        let cursor = visible.then_some(CursorPos {
            row: cursor_row as u16,
            col: cur.column.0 as u16,
            kind,
        });
        Screen {
            rows,
            cols: self.columns(),
            lines,
            cursor,
            display_offset: offset,
            history_size: self.history_size(),
            selection: self.selected_spans(),
            title: self.title.clone(),
            mode: self.mode_flags(),
        }
    }

    /// Plain text of a viewport row range (no styling), for tests and the "last lines" of a tab.
    pub fn visible_text(&self) -> String {
        self.screen().text()
    }

    /// The text of line `absolute` (0 = oldest kept line), trimmed on the right.
    pub fn absolute_line_text(&self, absolute: usize) -> Option<String> {
        let hist = self.history_size();
        if absolute >= hist + self.rows() as usize {
            return None;
        }
        Some(self.line_runs(Line(absolute as i32 - hist as i32)).text())
    }

    pub fn total_lines(&self) -> usize {
        self.history_size() + self.rows() as usize
    }

    pub(crate) fn point_of(&self, row: u16, col: u16) -> Point {
        Point::new(
            Line(row as i32 - self.display_offset() as i32),
            Column((col as usize).min(self.term.columns() - 1)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> TermGrid {
        TermGrid::new(40, 8, 1000)
    }

    #[test]
    fn plain_text_lands_on_the_screen_and_the_cursor_follows() {
        let mut g = grid();
        g.feed(b"hello\r\nworld");
        let s = g.screen();
        assert_eq!(s.lines[0].text(), "hello");
        assert_eq!(s.lines[1].text(), "world");
        assert_eq!(
            s.cursor,
            Some(CursorPos {
                row: 1,
                col: 5,
                kind: CursorKind::Block
            })
        );
        assert!(!s.mode.alt_screen && !s.mode.bracketed_paste);
    }

    #[test]
    fn colors_and_attributes_become_runs() {
        let mut g = grid();
        g.feed(b"a\x1b[1;31mred\x1b[0m \x1b[38;2;1;2;3mrgb\x1b[48;5;200m!\x1b[0m");
        let l = &g.screen().lines[0];
        assert_eq!(l.runs[0].text, "a");
        assert_eq!(l.runs[1].text, "red");
        assert_eq!(l.runs[1].fg, ColorSpec::Indexed(1));
        assert!(l.runs[1].flags.bold);
        let rgb = l.runs.iter().find(|r| r.text == "rgb").unwrap();
        assert_eq!(rgb.fg, ColorSpec::Rgb(1, 2, 3));
        let bang = l.runs.iter().find(|r| r.text == "!").unwrap();
        assert_eq!(bang.bg, ColorSpec::Indexed(200));
        assert_eq!(l.runs[1].col, 1);
    }

    #[test]
    fn wide_characters_take_two_cells() {
        let mut g = grid();
        g.feed("a世b".as_bytes());
        let l = &g.screen().lines[0];
        assert_eq!(l.text(), "a世b");
        let total: u16 = l.runs.iter().map(|r| r.cells).sum();
        assert_eq!(total, 4);
    }

    #[test]
    fn scrollback_keeps_lines_and_scrolling_shows_them() {
        let mut g = TermGrid::new(40, 5, 100);
        for i in 0..30 {
            g.feed(format!("line {i}\r\n").as_bytes());
        }
        assert!(g.history_size() >= 25);
        assert_eq!(g.display_offset(), 0);
        g.scroll_to_top();
        let s = g.screen();
        assert_eq!(s.lines[0].text(), "line 0");
        assert!(s.cursor.is_none(), "the cursor is below the view");
        g.scroll_to_bottom();
        assert_eq!(g.display_offset(), 0);
        g.scroll_lines(3);
        assert_eq!(g.display_offset(), 3);
        assert_eq!(g.absolute_line_text(0).unwrap(), "line 0");
    }

    #[test]
    fn the_scrollback_is_capped_by_the_setting() {
        let mut g = TermGrid::new(40, 5, 50);
        for i in 0..200 {
            g.feed(format!("l{i}\r\n").as_bytes());
        }
        assert_eq!(g.history_size(), 50);
        g.clear_scrollback();
        assert_eq!(g.history_size(), 0);
    }

    #[test]
    fn the_alternate_screen_and_bracketed_paste_are_modes() {
        let mut g = grid();
        g.feed(b"main\x1b[?1049h\x1b[H\x1b[?2004hvim");
        let s = g.screen();
        assert!(s.mode.alt_screen && s.mode.bracketed_paste);
        assert_eq!(s.lines[0].text(), "vim");
        g.feed(b"\x1b[?1049l");
        assert_eq!(g.screen().lines[0].text(), "main");
    }

    #[test]
    fn bell_title_and_osc52_are_events_and_queries_get_answers() {
        let mut g = grid();
        g.feed(b"\x07\x1b]0;my title\x07\x1b]52;c;aGVsbG8=\x07");
        assert_eq!(g.title(), Some("my title"));
        let ev = g.take_events();
        assert!(ev.contains(&GridEvent::Bell));
        assert!(ev.contains(&GridEvent::Title("my title".into())));
        assert!(ev.contains(&GridEvent::ClipboardStore("hello".into())));
        assert!(g.take_events().is_empty());
        g.feed(b"ab\x1b[6n");
        let ev = g.take_events();
        assert!(
            ev.contains(&GridEvent::PtyWrite(b"\x1b[1;3R".to_vec())),
            "{ev:?}"
        );
    }

    #[test]
    fn a_prompt_row_wider_than_the_new_width_is_cropped_so_the_shells_redraw_shows_it_once() {
        let mut g = TermGrid::new(80, 10, 100);
        g.feed(b"ls\r\nfile\r\n0123456789abcdefghij0123456789abcdefghij0123456789$ ");
        g.resize(30, 10);
        // The shell redraws on SIGWINCH as if its prompt were still one row.
        g.feed(b"\r\x1b[K0123456789abcdefghij0123456789abcdefghij0123456789$ ");
        let rows: Vec<String> = (0..g.total_lines())
            .filter_map(|i| g.absolute_line_text(i))
            .collect();
        let at = rows.iter().position(|r| r == "file").unwrap();
        assert_eq!(
            &rows[at..at + 4],
            [
                "file",
                "0123456789abcdefghij0123456789",
                "abcdefghij0123456789$",
                ""
            ],
            "{rows:?}"
        );
        assert_eq!(
            rows.iter()
                .filter(|r| r.starts_with("0123456789abcdefghij0123456789"))
                .count(),
            1,
            "{rows:?}"
        );
    }

    #[test]
    fn plain_output_without_a_newline_and_a_wrapped_line_still_reflow() {
        let mut g = TermGrid::new(40, 6, 100);
        g.feed(b"0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij");
        g.resize(30, 6);
        let rows: Vec<String> = (0..g.total_lines())
            .filter_map(|i| g.absolute_line_text(i))
            .collect();
        assert!(
            rows.iter().any(|r| r == "0123456789abcdefghij0123456789"),
            "{rows:?}"
        );
    }

    #[test]
    fn a_resize_never_goes_below_20_by_5_and_reflows() {
        let mut g = grid();
        g.resize(3, 2);
        assert_eq!((g.columns(), g.rows()), (20, 5));
        g.resize(100, 30);
        assert_eq!((g.columns(), g.rows()), (100, 30));
    }

    #[test]
    fn a_long_line_wraps_and_says_so() {
        let mut g = TermGrid::new(20, 5, 100);
        g.feed("x".repeat(30).as_bytes());
        let s = g.screen();
        assert!(s.lines[0].wrapped);
        assert_eq!(s.lines[1].text().len(), 10);
    }

    #[test]
    fn a_hidden_cursor_is_not_reported() {
        let mut g = grid();
        g.feed(b"\x1b[?25l");
        assert!(g.screen().cursor.is_none());
        g.feed(b"\x1b[?25h");
        assert!(g.screen().cursor.is_some());
    }
}
