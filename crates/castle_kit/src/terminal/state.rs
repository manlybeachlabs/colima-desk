// Colima Desk's own: written for castle_kit (MIT); the rules are those of `Sources/DeskTerminal/TerminalModel.swift`.
//! What a terminal remembers: the grid, the session behind it, the status, the text size and the selection.

use super::grid::{GridEvent, TermGrid};
use super::keys::{encode_key, Key, Mods};
use super::selection::SelectionKind;
use desk_model::{TerminalSession, TerminalSize};
use gpui::{AppContext as _, Context, EventEmitter, FocusHandle, Pixels, Point, Size, Task};
use std::rc::Rc;
use std::sync::Arc;

pub const DEFAULT_FONT_SIZE: u16 = 13;
pub const MIN_FONT_SIZE: u16 = 9;
pub const MAX_FONT_SIZE: u16 = 32;
pub const DEFAULT_SCROLLBACK: usize = 10_000;

/// Where the session stands (`TerminalModel.State`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TermStatus {
    Idle,
    Connecting,
    Connected,
    /// The process ended, with its exit code when known.
    Exited(Option<i32>),
    Failed(String),
}

impl TermStatus {
    /// The status line under the screen; `None` while nothing needs saying.
    pub fn text(&self) -> Option<String> {
        match self {
            TermStatus::Idle | TermStatus::Connected => None,
            TermStatus::Connecting => Some("Connecting…".into()),
            TermStatus::Exited(Some(c)) => Some(format!("Process exited with code {c}.")),
            TermStatus::Exited(None) => Some("Process exited.".into()),
            TermStatus::Failed(r) => Some(format!("Could not open a shell: {r}")),
        }
    }
    pub fn can_reconnect(&self) -> bool {
        matches!(self, TermStatus::Exited(_) | TermStatus::Failed(_))
    }
}

/// What the terminal tells its page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalEvent {
    /// The Reconnect button: the page opens a new session and calls [`TerminalState::connect`].
    ReconnectRequested,
    /// The screen's size changed: the page may pass it to the next session it opens.
    Resized(TerminalSize),
    Title(String),
    Bell,
    Copied,
    /// The text size changed (the page keeps it across launches).
    FontChanged(u16),
}

pub struct TerminalState {
    pub(crate) grid: TermGrid,
    pub(crate) status: TermStatus,
    pub(crate) title: String,
    pub(crate) font_size: u16,
    pub(crate) focus: FocusHandle,
    pub(crate) session: Option<Arc<dyn TerminalSession>>,
    pump: Option<Task<()>>,
    /// What the person types, in order, to the task that writes it to the session (writes must not overtake each other).
    writes: Option<async_channel::Sender<Vec<u8>>>,
    writer: Option<Task<()>>,
    /// Where the screen is drawn and the size of one cell, set by the view while it draws.
    pub(crate) origin: Point<Pixels>,
    pub(crate) viewport: Size<Pixels>,
    pub(crate) cell: (f32, f32),
    pub(crate) copied: bool,
    pub(crate) scroll_remainder: f32,
    /// Bytes that go to a program when no session is attached (tests read them).
    sent: Vec<u8>,
    sink: Option<Rc<dyn Fn(Vec<u8>)>>,
    last_size: TerminalSize,
}

impl EventEmitter<TerminalEvent> for TerminalState {}

impl TerminalState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self::with_scrollback(DEFAULT_SCROLLBACK, cx)
    }

    pub fn with_scrollback(scrollback: usize, cx: &mut Context<Self>) -> Self {
        Self {
            grid: TermGrid::new(80, 24, scrollback),
            status: TermStatus::Idle,
            title: String::new(),
            font_size: DEFAULT_FONT_SIZE,
            focus: cx.focus_handle(),
            session: None,
            pump: None,
            writes: None,
            writer: None,
            origin: Point::default(),
            viewport: Size::default(),
            cell: (0.0, 0.0),
            copied: false,
            scroll_remainder: 0.0,
            sent: Vec::new(),
            sink: None,
            last_size: TerminalSize::default(),
        }
    }

    // ---- reading

    pub fn grid(&self) -> &TermGrid {
        &self.grid
    }
    pub fn status(&self) -> &TermStatus {
        &self.status
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn set_title(&mut self, title: impl Into<String>, cx: &mut Context<Self>) {
        self.title = title.into();
        cx.notify();
    }
    pub fn font_size(&self) -> u16 {
        self.font_size
    }
    pub fn size(&self) -> TerminalSize {
        TerminalSize {
            columns: self.grid.columns(),
            rows: self.grid.rows(),
        }
    }
    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }
    pub fn is_copied(&self) -> bool {
        self.copied
    }
    /// The text of the screen as lines (tests and pictures).
    pub fn visible_text(&self) -> String {
        self.grid.visible_text()
    }
    /// What was sent to the program since the last call (when no session is attached).
    pub fn take_sent(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.sent)
    }

    // ---- the session

    /// Attaches a session: its output is fed to the grid until it ends, then the status says how.
    pub fn connect(&mut self, session: Arc<dyn TerminalSession>, cx: &mut Context<Self>) {
        self.detach();
        self.grid = TermGrid::new(
            self.grid.columns(),
            self.grid.rows(),
            self.grid_scrollback(),
        );
        self.status = TermStatus::Connected;
        let rx = session.output();
        self.session = Some(session.clone());
        let (tx, queue) = async_channel::unbounded::<Vec<u8>>();
        self.writes = Some(tx);
        let target = session.clone();
        self.writer = Some(cx.background_spawn(async move {
            while let Ok(bytes) = queue.recv().await {
                if target.write(&bytes).await.is_err() {
                    break;
                }
            }
        }));
        self.pump = Some(cx.spawn(async move |this, cx| {
            while let Ok(bytes) = rx.recv().await {
                if this.update(cx, |s, cx| s.feed(&bytes, cx)).is_err() {
                    return;
                }
            }
            let code = session.exit_code().await;
            this.update(cx, |s, cx| {
                s.status = TermStatus::Exited(code);
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn grid_scrollback(&self) -> usize {
        DEFAULT_SCROLLBACK
    }

    /// Sets the status by hand (a page that opens sessions itself, a picture).
    pub fn force_status(&mut self, status: TermStatus, cx: &mut Context<Self>) {
        self.status = status;
        cx.notify();
    }

    /// Marks the state "connecting" (the page is opening the session).
    pub fn set_connecting(&mut self, cx: &mut Context<Self>) {
        self.status = TermStatus::Connecting;
        cx.notify();
    }
    /// The page could not open a session.
    pub fn set_failed(&mut self, reason: impl Into<String>, cx: &mut Context<Self>) {
        self.status = TermStatus::Failed(reason.into());
        cx.notify();
    }

    /// Lets go of the session without closing it.
    fn detach(&mut self) {
        self.pump = None;
        self.writer = None;
        self.writes = None;
        self.session = None;
    }

    /// Ends the session (the tab went away): no more output is delivered.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        let ending = self.session.take();
        self.pump = None;
        self.writer = None;
        self.writes = None;
        if matches!(self.status, TermStatus::Connecting | TermStatus::Connected) {
            self.status = TermStatus::Idle;
        }
        if let Some(s) = ending {
            cx.background_spawn(async move { s.close().await }).detach();
        }
        cx.notify();
    }

    /// Sends the bytes to the program (to the session, else to `take_sent`).
    pub fn send(&mut self, bytes: Vec<u8>, _cx: &mut Context<Self>) {
        if let Some(sink) = &self.sink {
            sink(bytes);
        } else if let Some(tx) = &self.writes {
            let _ = tx.try_send(bytes);
        } else {
            self.sent.extend(bytes);
        }
    }

    /// Feeds what the program printed.
    pub fn feed(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        self.grid.feed(bytes);
        for e in self.grid.take_events() {
            match e {
                GridEvent::PtyWrite(b) => self.send(b, cx),
                GridEvent::Title(t) => {
                    self.title = t.clone();
                    cx.emit(TerminalEvent::Title(t));
                }
                GridEvent::Bell => cx.emit(TerminalEvent::Bell),
                GridEvent::ClipboardStore(text) => {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text))
                }
                GridEvent::ResetTitle => {}
            }
        }
        // New output brings the view back to the bottom, as a terminal does.
        if self.grid.display_offset() != 0 && !self.grid.has_selection() {
            self.grid.scroll_to_bottom();
        }
        cx.notify();
    }

    // ---- size

    /// The view measured itself: the grid takes the new size and the session is told.
    pub(crate) fn fit(&mut self, columns: u16, rows: u16, cx: &mut Context<Self>) {
        let (columns, rows) = (columns.max(1), rows.max(1));
        let size = TerminalSize { columns, rows };
        if self.grid.columns() == columns && self.grid.rows() == rows {
            return;
        }
        self.grid.resize(columns, rows);
        let now = self.size();
        self.last_size = now;
        if let Some(s) = self.session.clone() {
            cx.background_spawn(async move {
                let _ = s.resize(size).await;
            })
            .detach();
        }
        cx.emit(TerminalEvent::Resized(now));
        cx.notify();
    }

    /// The size of the grid the last time the view fitted it (the size a new session opens at).
    pub fn last_size(&self) -> TerminalSize {
        self.last_size
    }

    // ---- keys, paste, copy

    /// A key press, as the program should see it.
    pub fn press(&mut self, key: Key, mods: Mods, cx: &mut Context<Self>) {
        if self.grid.display_offset() != 0 {
            self.grid.scroll_to_bottom();
        }
        if let Some(bytes) = encode_key(key, mods, &self.grid.mode_flags(), true) {
            self.send(bytes, cx);
            cx.notify();
        }
    }
    /// Typed text (what the keyboard or an input method produced).
    pub fn type_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.grid.display_offset() != 0 {
            self.grid.scroll_to_bottom();
        }
        self.send(text.as_bytes().to_vec(), cx);
    }
    /// Paste: in bracketed-paste mode the text is wrapped so the program knows it is a paste.
    pub fn paste(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = text.replace("\r\n", "\r").replace('\n', "\r");
        let bytes = if self.grid.mode_flags().bracketed_paste {
            let clean = text.replace("\x1b[201~", "");
            format!("\x1b[200~{clean}\x1b[201~").into_bytes()
        } else {
            text.into_bytes()
        };
        self.send(bytes, cx);
    }
    pub fn paste_from_clipboard(&mut self, cx: &mut Context<Self>) {
        if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
            self.paste(&t, cx);
        }
    }
    /// Copies the selection (or, when nothing is selected, the whole screen with its scrollback).
    pub fn copy(&mut self, cx: &mut Context<Self>) {
        let text = self.grid.selection_text().unwrap_or_else(|| {
            (0..self.grid.total_lines())
                .filter_map(|i| self.grid.absolute_line_text(i))
                .collect::<Vec<_>>()
                .join("\n")
                .trim_end()
                .to_string()
        });
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.copied = true;
        cx.emit(TerminalEvent::Copied);
        cx.notify();
    }
    pub fn reset_copied(&mut self, cx: &mut Context<Self>) {
        if self.copied {
            self.copied = false;
            cx.notify();
        }
    }
    /// Clear: the screen and the scrollback, and the shell redraws its prompt.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.grid.clear_scrollback();
        self.send(b"\x0c".to_vec(), cx);
        cx.notify();
    }
    pub fn request_reconnect(&mut self, cx: &mut Context<Self>) {
        if self.status.can_reconnect() {
            cx.emit(TerminalEvent::ReconnectRequested);
        }
    }

    // ---- text size

    pub fn set_font_size(&mut self, size: u16, cx: &mut Context<Self>) {
        let size = size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        if size != self.font_size {
            self.font_size = size;
            cx.emit(TerminalEvent::FontChanged(size));
            cx.notify();
        }
    }
    pub fn bigger(&mut self, cx: &mut Context<Self>) {
        self.set_font_size(self.font_size + 1, cx)
    }
    pub fn smaller(&mut self, cx: &mut Context<Self>) {
        self.set_font_size(self.font_size.saturating_sub(1), cx)
    }
    pub fn actual_size(&mut self, cx: &mut Context<Self>) {
        self.set_font_size(DEFAULT_FONT_SIZE, cx)
    }
    pub fn can_grow(&self) -> bool {
        self.font_size < MAX_FONT_SIZE
    }
    pub fn can_shrink(&self) -> bool {
        self.font_size > MIN_FONT_SIZE
    }

    // ---- scrolling and selection

    pub fn scroll_lines(&mut self, lines: i32, cx: &mut Context<Self>) {
        self.grid.scroll_lines(lines);
        cx.notify();
    }
    pub fn scroll_page(&mut self, up: bool, cx: &mut Context<Self>) {
        if up {
            self.grid.scroll_page_up()
        } else {
            self.grid.scroll_page_down()
        }
        cx.notify();
    }
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.grid.select_all();
        cx.notify();
    }
    pub(crate) fn begin_selection(
        &mut self,
        kind: SelectionKind,
        row: u16,
        col: u16,
        right: bool,
        cx: &mut Context<Self>,
    ) {
        self.grid.start_selection(kind, row, col, right);
        cx.notify();
    }
    pub(crate) fn extend_selection(
        &mut self,
        row: u16,
        col: u16,
        right: bool,
        cx: &mut Context<Self>,
    ) {
        self.grid.update_selection(row, col, right);
        cx.notify();
    }
    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        if self.grid.has_selection() {
            self.grid.clear_selection();
            cx.notify();
        }
    }
    /// Gives the bytes the program receives to a closure instead of a session (a test or a picture).
    pub fn set_sink(&mut self, sink: Option<Rc<dyn Fn(Vec<u8>)>>) {
        self.sink = sink;
    }
}
