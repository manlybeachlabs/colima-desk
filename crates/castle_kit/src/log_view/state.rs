// Colima Desk's own: written for castle_kit (MIT).
//! What a log view remembers: the lines, the search, follow, wrap, the text size and the selection. The page makes one with
//! `cx.new(|cx| LogViewState::new(window, cx))`, feeds it with [`LogViewState::push`] and listens to its [`LogEvent`]s.

use super::model::*;
use crate::{new_single_line, text_field::watch_composition, FieldEditor};
use gpui::{
    px, Context, EventEmitter, FocusHandle, ListAlignment, ListState, Subscription, Window,
};
use gpui_base::input::InputEvent;
use std::collections::BTreeSet;

/// Lines kept above a match the view scrolled to.
const CONTEXT_LINES: usize = 6;

/// Where the stream behind the log stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamState {
    Connecting,
    Streaming,
    Ended,
    /// The message and the way out, in plain words.
    Failed(String),
}

/// What the view tells its page.
#[derive(Clone, Debug, PartialEq)]
pub enum LogEvent {
    /// The person scrolled up (follow went off) or pressed Follow or Pause.
    FollowChanged(bool),
    SelectionChanged,
    /// The marked match moved (or the search changed).
    SearchChanged,
    /// The text was written to the clipboard (the Copy button says "Copied" for a moment).
    Copied,
    /// Save: the text of the shown lines, for the page to write to a file it asks for.
    SaveRequested(String),
    ClearRequested,
    ReconnectRequested,
    /// A switch, the wrap or the text size changed (the page keeps them across launches).
    ViewChanged,
}

pub struct LogViewState {
    pub(crate) buffer: LogBuffer,
    pub(crate) list: ListState,
    pub(crate) following: bool,
    pub(crate) new_while_paused: usize,
    pub(crate) timestamps: bool,
    pub(crate) colours: bool,
    pub(crate) wrap: bool,
    pub(crate) text_size: f32,
    pub(crate) selection: BTreeSet<u64>,
    pub(crate) anchor: Option<u64>,
    pub(crate) members: Vec<String>,
    pub(crate) filter: Option<String>,
    /// Buffer indices of the lines a service filter lets through (`None`: every line).
    pub(crate) shown: Option<Vec<usize>>,
    pub(crate) stream: StreamState,
    pub(crate) copied: bool,
    /// The width the toolbar was drawn at last frame (it chooses labels or icons by it).
    pub(crate) toolbar_width: f32,
    pub(crate) search: FieldEditor,
    pub(crate) focus: FocusHandle,
    _sub: Subscription,
}

impl EventEmitter<LogEvent> for LogViewState {}

impl LogViewState {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_capacity(DEFAULT_CAPACITY, window, cx)
    }

    pub fn with_capacity(capacity: usize, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = new_single_line("Search", window, cx);
        let sub = watch_composition(
            &search,
            window,
            cx,
            |this: &mut Self, ev, _, _window, cx| match ev {
                InputEvent::Change => {
                    let q = this.search.value(cx);
                    this.set_search(&q, cx);
                }
                InputEvent::PressEnter { shift, .. } => {
                    if *shift {
                        this.previous_match(cx)
                    } else {
                        this.next_match(cx)
                    }
                }
                _ => {}
            },
        );
        let list = ListState::new(0, ListAlignment::Top, px(600.0));
        list.set_follow_mode(gpui::FollowMode::Tail);
        let weak = cx.weak_entity();
        list.set_scroll_handler(move |ev, _, cx| {
            if !ev.is_following_tail {
                weak.update(cx, |s, cx| {
                    if s.following {
                        s.following = false;
                        cx.emit(LogEvent::FollowChanged(false));
                        cx.notify();
                    }
                })
                .ok();
            }
        });
        Self {
            buffer: LogBuffer::with_capacity(capacity),
            list,
            following: true,
            new_while_paused: 0,
            timestamps: true,
            colours: false,
            wrap: true,
            text_size: DEFAULT_TEXT_SIZE,
            selection: BTreeSet::new(),
            anchor: None,
            members: Vec::new(),
            filter: None,
            shown: None,
            stream: StreamState::Connecting,
            copied: false,
            toolbar_width: 0.0,
            search,
            focus: cx.focus_handle(),
            _sub: sub,
        }
    }

    // ---- reading

    pub fn buffer(&self) -> &LogBuffer {
        &self.buffer
    }
    pub fn line_count(&self) -> usize {
        self.buffer.len()
    }
    /// The lines the view draws (a service filter hides the others).
    pub fn shown_count(&self) -> usize {
        self.shown.as_ref().map_or(self.buffer.len(), |s| s.len())
    }
    pub(crate) fn shown_line(&self, ix: usize) -> Option<&Stored> {
        match &self.shown {
            Some(s) => s.get(ix).and_then(|&b| self.buffer.get(b)),
            None => self.buffer.get(ix),
        }
    }
    /// The position among the shown lines of the line with this id.
    pub(crate) fn shown_index_of(&self, id: u64) -> Option<usize> {
        let b = self.buffer.index_of(id)?;
        match &self.shown {
            Some(s) => s.binary_search(&b).ok(),
            None => Some(b),
        }
    }
    pub fn is_following(&self) -> bool {
        self.following
    }
    pub fn new_lines_while_paused(&self) -> usize {
        self.new_while_paused
    }
    pub fn dropped_lines(&self) -> usize {
        self.buffer.dropped
    }
    pub fn wraps(&self) -> bool {
        self.wrap
    }
    pub fn text_size(&self) -> f32 {
        self.text_size
    }
    pub fn shows_timestamps(&self) -> bool {
        self.timestamps
    }
    pub fn renders_colours(&self) -> bool {
        self.colours
    }
    pub fn selection(&self) -> &BTreeSet<u64> {
        &self.selection
    }
    pub fn stream(&self) -> &StreamState {
        &self.stream
    }
    pub fn search_summary(&self) -> Option<String> {
        self.buffer.summary()
    }
    pub fn match_count(&self) -> usize {
        self.buffer.matches().len()
    }
    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }
    pub fn search_editor(&self) -> &FieldEditor {
        &self.search
    }
    pub fn service_filter(&self) -> Option<&str> {
        self.filter.as_deref()
    }
    pub fn members(&self) -> &[String] {
        &self.members
    }
    pub fn is_combined(&self) -> bool {
        !self.members.is_empty()
    }
    /// The text a Copy or Save writes.
    pub fn export_text(&self, selection_only: bool) -> String {
        self.buffer.export_text(
            &self.selection,
            selection_only,
            self.timestamps,
            self.filter.as_deref(),
        )
    }
    /// The scroll position of the list, for tests and pictures.
    pub fn list_state(&self) -> &ListState {
        &self.list
    }

    // ---- feeding

    /// Appends lines (oldest first). While following the view stays at the end; while paused it counts them.
    pub fn push(&mut self, batch: impl IntoIterator<Item = LogEntry>, cx: &mut Context<Self>) {
        let shown_before = self.shown_count();
        let batch: Vec<LogEntry> = batch.into_iter().collect();
        let added = batch.len();
        if added == 0 {
            return;
        }
        for e in &batch {
            if let Some(s) = &e.source {
                if !self.members.contains(s) && self.members.len() < 64 {
                    self.members.push(s.clone());
                }
            }
        }
        let dropped = self.buffer.push(batch);
        match &mut self.shown {
            None => {
                self.list.splice(shown_before..shown_before, added);
                if dropped > 0 {
                    self.list.splice(0..dropped, 0);
                }
            }
            Some(shown) => {
                // Indices shift by what dropped; new lines of the service join.
                shown.retain_mut(|b| {
                    if *b < dropped {
                        false
                    } else {
                        *b -= dropped;
                        true
                    }
                });
                let start = self.buffer.len() - added.min(self.buffer.len());
                for b in start..self.buffer.len() {
                    let keep = self.filter.as_deref().is_some_and(|f| {
                        self.buffer.get(b).and_then(|l| l.entry.source.as_deref()) == Some(f)
                    });
                    if keep {
                        shown.push(b);
                    }
                }
                self.list.reset(shown.len());
            }
        }
        if dropped > 0 {
            let first = self.buffer.get(0).map_or(0, |l| l.id);
            self.selection = self.selection.split_off(&first);
        }
        if !self.following {
            self.new_while_paused += added;
        }
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.buffer.clear();
        self.members.clear();
        self.filter = None;
        self.shown = None;
        self.selection.clear();
        self.new_while_paused = 0;
        self.list.reset(0);
        cx.notify();
    }

    pub fn set_stream(&mut self, stream: StreamState, cx: &mut Context<Self>) {
        if self.stream != stream {
            self.stream = stream;
            cx.notify();
        }
    }

    // ---- follow

    /// Follow: stick to the end until the person scrolls up.
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        self.following = true;
        self.new_while_paused = 0;
        self.list.set_follow_mode(gpui::FollowMode::Tail);
        cx.emit(LogEvent::FollowChanged(true));
        cx.notify();
    }
    /// Pause: the view stays where it is while lines keep coming in.
    pub fn pause(&mut self, cx: &mut Context<Self>) {
        self.following = false;
        self.list.pause_following_tail();
        cx.emit(LogEvent::FollowChanged(false));
        cx.notify();
    }
    pub fn toggle_follow(&mut self, cx: &mut Context<Self>) {
        if self.following {
            self.pause(cx)
        } else {
            self.follow(cx)
        }
    }

    // ---- view switches

    pub fn set_wrap(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.wrap != on {
            self.wrap = on;
            self.list.remeasure();
            cx.emit(LogEvent::ViewChanged);
            cx.notify();
        }
    }
    pub fn set_timestamps(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.timestamps != on {
            self.timestamps = on;
            self.list.remeasure();
            cx.emit(LogEvent::ViewChanged);
            cx.notify();
        }
    }
    pub fn set_colours(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.colours != on {
            self.colours = on;
            self.list.remeasure();
            cx.emit(LogEvent::ViewChanged);
            cx.notify();
        }
    }
    pub fn set_text_size(&mut self, size: f32, cx: &mut Context<Self>) {
        let size = size.clamp(MIN_TEXT_SIZE, MAX_TEXT_SIZE).round();
        if size != self.text_size {
            self.text_size = size;
            self.list.remeasure();
            cx.emit(LogEvent::ViewChanged);
            cx.notify();
        }
    }
    pub fn bigger(&mut self, cx: &mut Context<Self>) {
        self.set_text_size(self.text_size + 1.0, cx)
    }
    pub fn smaller(&mut self, cx: &mut Context<Self>) {
        self.set_text_size(self.text_size - 1.0, cx)
    }
    pub fn actual_size(&mut self, cx: &mut Context<Self>) {
        self.set_text_size(DEFAULT_TEXT_SIZE, cx)
    }
    /// Combined logs: only this service's lines (`None`: every member).
    pub fn set_service_filter(&mut self, service: Option<String>, cx: &mut Context<Self>) {
        if self.filter == service {
            return;
        }
        self.filter = service;
        self.shown = self.filter.as_ref().map(|f| {
            self.buffer
                .lines()
                .iter()
                .enumerate()
                .filter(|(_, l)| l.entry.source.as_deref() == Some(f.as_str()))
                .map(|(i, _)| i)
                .collect()
        });
        self.list.reset(self.shown_count());
        if self.following {
            self.list.set_follow_mode(gpui::FollowMode::Tail);
        }
        cx.emit(LogEvent::ViewChanged);
        cx.notify();
    }

    // ---- search

    pub fn set_search(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.buffer.query() == query {
            return;
        }
        self.buffer.set_query(query);
        self.reveal_current(cx);
        cx.emit(LogEvent::SearchChanged);
        cx.notify();
    }
    pub fn next_match(&mut self, cx: &mut Context<Self>) {
        if self.buffer.next_match().is_some() {
            self.reveal_current(cx);
            cx.emit(LogEvent::SearchChanged);
            cx.notify();
        }
    }
    pub fn previous_match(&mut self, cx: &mut Context<Self>) {
        if self.buffer.previous_match().is_some() {
            self.reveal_current(cx);
            cx.emit(LogEvent::SearchChanged);
            cx.notify();
        }
    }
    fn reveal_current(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.buffer.current_match() else {
            return;
        };
        if let Some(ix) = self.shown_index_of(m.id) {
            // Looking at a match is looking away from the end.
            if self.following {
                self.following = false;
                self.list.pause_following_tail();
                cx.emit(LogEvent::FollowChanged(false));
            }
            // The match sits a few lines under the top: about the middle of a tall view (the Swift app centres it).
            self.list.scroll_to(gpui::ListOffset {
                item_ix: ix.saturating_sub(CONTEXT_LINES),
                offset_in_item: px(0.0),
            });
        }
    }
    /// Puts the cursor in the search field (⌘F).
    pub fn focus_search(&self, window: &mut Window, cx: &mut gpui::App) {
        self.search.focus(window, cx);
    }

    // ---- selection and copy

    /// A click on a line: it alone is selected; with Command (Control elsewhere) it is added or taken out; with Shift the range from
    /// the last click is selected.
    pub fn click_line(&mut self, id: u64, toggle: bool, extend: bool, cx: &mut Context<Self>) {
        if extend {
            if let (Some(ai), Some(bi)) = (
                self.anchor.and_then(|a| self.shown_index_of(a)),
                self.shown_index_of(id),
            ) {
                let (lo, hi) = (ai.min(bi), ai.max(bi));
                if !toggle {
                    self.selection.clear();
                }
                for ix in lo..=hi {
                    if let Some(l) = self.shown_line(ix) {
                        let lid = l.id;
                        self.selection.insert(lid);
                    }
                }
            } else {
                self.selection.insert(id);
                self.anchor = Some(id);
            }
        } else if toggle {
            if !self.selection.remove(&id) {
                self.selection.insert(id);
            }
            self.anchor = Some(id);
        } else if self.selection.len() == 1 && self.selection.contains(&id) {
            self.selection.clear();
            self.anchor = None;
        } else {
            self.selection.clear();
            self.selection.insert(id);
            self.anchor = Some(id);
        }
        cx.emit(LogEvent::SelectionChanged);
        cx.notify();
    }
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selection = (0..self.shown_count())
            .filter_map(|i| self.shown_line(i).map(|l| l.id))
            .collect();
        cx.emit(LogEvent::SelectionChanged);
        cx.notify();
    }
    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            self.selection.clear();
            cx.emit(LogEvent::SelectionChanged);
            cx.notify();
        }
    }

    /// Writes the selected lines (or every line when none is selected) to the clipboard.
    pub fn copy(&mut self, cx: &mut Context<Self>) {
        let text = self.export_text(true);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.copied = true;
        cx.emit(LogEvent::Copied);
        cx.notify();
    }
    /// The Copy button shows "Copied" until the page calls this (about two seconds later).
    pub fn reset_copied(&mut self, cx: &mut Context<Self>) {
        if self.copied {
            self.copied = false;
            cx.notify();
        }
    }
    pub fn is_copied(&self) -> bool {
        self.copied
    }
    pub fn request_save(&mut self, cx: &mut Context<Self>) {
        cx.emit(LogEvent::SaveRequested(self.export_text(false)));
    }
    pub fn request_clear(&mut self, cx: &mut Context<Self>) {
        cx.emit(LogEvent::ClearRequested);
    }
    pub fn request_reconnect(&mut self, cx: &mut Context<Self>) {
        cx.emit(LogEvent::ReconnectRequested);
    }
}
