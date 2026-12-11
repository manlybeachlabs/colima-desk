// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Logs tab (spec `docs/spec-containers-logs-terminal.md`, S20 to S35, S40): the kit's log view and toolbar over the reducer of
//! `desk_state::containers_tabs::logs`, which is a child of the Containers page (`ContainersState::tabs`). The reducer owns the stream
//! (start, resume after the last line, stop with the child, save, toasts); the kit's `LogViewState` owns the lines, follow, search,
//! selection and copy. This view holds only the kit widgets: it sends actions to the page and shows what the page's child says.

use super::common::{clock_time, toast_overlay};
use super::{Link, TabContext};
use castle_kit::log_view::{LogEntry, LogEvent, LogToolbar, LogView, LogViewState, StreamState};
use castle_kit::test_id::TestIdExt as _;
use desk_model::{LogLine, LogStream};
use desk_state::containers_tabs::failure_words;
use desk_state::containers_tabs::logs::{LogsAction, Phase};
use desk_state::containers_tabs::TabsAction;
use gpui::{div, prelude::*, AnyView, App, Context, Entity, IntoElement, Render, Window};

pub fn view(ctx: TabContext, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| LogsTab::new(ctx, window, cx)).into()
}

struct LogsTab {
    link: Link,
    logs: Entity<LogViewState>,
    /// Whether the first draw has decided where the keyboard goes.
    placed: bool,
}

/// One line of the stream as the kit shows it.
fn entry_of(line: &LogLine, utc: bool) -> LogEntry {
    let text = line.text.trim_end_matches(['\n', '\r']).to_string();
    let mut e = LogEntry::new(text);
    if let Some(t) = line.time {
        e = e.at(clock_time(t, utc));
    }
    if line.stream == LogStream::Stderr {
        e = e.error();
    }
    e
}

fn stream_of(phase: &Phase) -> StreamState {
    match phase {
        Phase::Connecting => StreamState::Connecting,
        Phase::Streaming => StreamState::Streaming,
        Phase::Ended => StreamState::Ended,
        Phase::Failed(e) => StreamState::Failed(failure_words(e)),
    }
}

impl LogsTab {
    fn new(ctx: TabContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let link = Link::new(&ctx);
        let logs = cx.new(|cx| LogViewState::new(window, cx));
        let tab = Self {
            link,
            logs,
            placed: false,
        };
        let utc = tab.link.picture.is_some();
        tab.link.listen(cx, move |this: &mut Self, a, cx| {
            if let TabsAction::Logs(a) = a {
                this.follow(a, utc, cx);
            }
        });
        cx.subscribe(&tab.logs, |this, _, ev: &LogEvent, cx| match ev {
            LogEvent::ClearRequested => {
                this.logs.update(cx, |s, cx| s.clear(cx));
                this.send(LogsAction::Cleared, cx);
            }
            LogEvent::ReconnectRequested => this.send(LogsAction::Reconnect, cx),
            // The reducer asks the desktop where to save (`deps.host`) and the answer comes back as an action.
            LogEvent::SaveRequested(text) => this.send(LogsAction::SaveRequested(text.clone()), cx),
            _ => {}
        })
        .detach();
        // The Container menu's Find, Next, Previous, Save and Clear act on this view.
        if let Some(page) = tab.link.page() {
            cx.subscribe_in(
                &page,
                window,
                |this: &mut Self, _, ev: &super::TabCommand, window, cx| {
                    use crate::shell::page_menu::PageCommand as C;
                    this.logs.update(cx, |s, cx| match ev.0 {
                        C::LogsFind => s.focus_search(window, cx),
                        C::LogsNext => s.next_match(cx),
                        C::LogsPrevious => s.previous_match(cx),
                        C::LogsSave => s.request_save(cx),
                        C::LogsClear => s.request_clear(cx),
                        _ => {}
                    });
                },
            )
            .detach();
        }
        // The page is drawing now: the first action goes in once it is done.
        match tab.link.picture.clone() {
            Some(name) => super::later(cx, move |this: &mut Self, cx| this.draw_state(&name, cx)),
            None => tab
                .link
                .send_later(TabsAction::Logs(LogsAction::OnAppear), cx),
        }
        tab
    }

    fn send(&self, action: LogsAction, cx: &mut Context<Self>) {
        self.link.send(TabsAction::Logs(action), cx);
    }

    /// What the page's reducer just did with an action of this tab: the kit's view takes the lines and the stream's state.
    fn follow(&mut self, action: &LogsAction, utc: bool, cx: &mut Context<Self>) {
        if let LogsAction::Lines(batch) = action {
            let entries: Vec<LogEntry> = batch.iter().map(|l| entry_of(l, utc)).collect();
            self.logs.update(cx, |s, cx| s.push(entries, cx));
        }
        if let Some(st) = self.link.state(cx).and_then(|t| t.logs()) {
            let stream = stream_of(&st.phase);
            self.logs.update(cx, |s, cx| {
                if *s.stream() != stream {
                    s.set_stream(stream, cx);
                }
            });
        }
        cx.notify();
    }

    /// A picture: invented lines (the same on every machine), no stream.
    fn draw_state(&mut self, name: &str, cx: &mut Context<Self>) {
        let container = self
            .link
            .state(cx)
            .and_then(|t| t.logs())
            .map(|s| s.name.clone())
            .unwrap_or_default();
        let quiet = |this: &mut Self, a: LogsAction, cx: &mut Context<Self>| {
            this.link.quiet(TabsAction::Logs(a.clone()), cx);
            this.follow(&a, true, cx);
        };
        let lines = |n: i64| picture_lines(&container, n);
        match name {
            "logs-empty" => {
                quiet(self, LogsAction::Lines(vec![]), cx);
                self.logs
                    .update(cx, |s, cx| s.set_stream(StreamState::Streaming, cx));
            }
            "logs-connecting" => {}
            "logs-error" => {
                let e = desk_model::DeskError::new(
                    desk_model::ErrorCode::CommandFailed,
                    "The engine stopped answering",
                )
                .with_recovery("Check that Docker is running");
                quiet(self, LogsAction::StreamFailed(e), cx);
            }
            "logs-many-rows" => quiet(self, LogsAction::Lines(lines(100_000)), cx),
            "logs-long-lines" => {
                let mut v = lines(24);
                for (i, l) in v.iter_mut().enumerate().filter(|(i, _)| i % 4 == 1) {
                    l.text = format!(
                        "{} request {i} {}",
                        container,
                        "GET /api/orders?customer=42&include=items,shipping,billing&sort=created_desc&page=3&per_page=100 ".repeat(3)
                    );
                }
                quiet(self, LogsAction::Lines(v), cx);
            }
            _ => {
                let mut v = lines(120);
                if name.starts_with("logs-colours") {
                    v.push(LogLine {
                        stream: LogStream::Stdout,
                        time: v.last().and_then(|l| l.time),
                        text: format!("{container} | \u{1b}[32mOK\u{1b}[0m migrations applied, \u{1b}[33mwarning\u{1b}[0m: 2 deprecated settings"),
                    });
                }
                quiet(self, LogsAction::Lines(v), cx);
                match name {
                    "logs-ended" => quiet(self, LogsAction::StreamEnded, cx),
                    "logs-paused" => self.logs.update(cx, |s, cx| s.pause(cx)),
                    "logs-search" => self.logs.update(cx, |s, cx| s.set_search("slow query", cx)),
                    "logs-search-none" => self
                        .logs
                        .update(cx, |s, cx| s.set_search("no such text", cx)),
                    "logs-no-timestamps" => {
                        self.logs.update(cx, |s, cx| s.set_timestamps(false, cx))
                    }
                    "logs-no-wrap" => self.logs.update(cx, |s, cx| s.set_wrap(false, cx)),
                    "logs-text-bigger" => self.logs.update(cx, |s, cx| {
                        for _ in 0..3 {
                            s.bigger(cx)
                        }
                    }),
                    "logs-colours" => self.logs.update(cx, |s, cx| s.set_colours(true, cx)),
                    "logs-selected" => self.logs.update(cx, |s, cx| {
                        let ids: Vec<u64> = s
                            .buffer()
                            .lines()
                            .iter()
                            .rev()
                            .take(3)
                            .map(|l| l.id)
                            .collect();
                        for (i, id) in ids.into_iter().enumerate() {
                            s.click_line(id, i > 0, false, cx);
                        }
                    }),
                    "logs-toast" => {
                        quiet(self, LogsAction::Saved(Ok(format!("{container}.log"))), cx)
                    }
                    _ => {}
                }
            }
        }
        cx.notify();
    }
}

/// Invented lines that look like the fake world's (a web service), oldest first, one a second.
fn picture_lines(container: &str, n: i64) -> Vec<LogLine> {
    const MESSAGES: [&str; 6] = [
        "GET / 200 0.8ms",
        "GET /health 200 0.2ms",
        "worker heartbeat",
        "POST /api/orders 201 12ms",
        "cache miss for key session:",
        "WARN slow query 210ms",
    ];
    (0..n)
        .map(|i| {
            let m = MESSAGES[(i % 6) as usize];
            let text = if m.ends_with("session:") {
                format!("{container} | {m}{i}")
            } else {
                format!("{container} | {m}")
            };
            LogLine {
                stream: if i % 9 == 8 {
                    LogStream::Stderr
                } else {
                    LogStream::Stdout
                },
                time: desk_model::Timestamp::from_timestamp(1_795_000_000 - (n - i), 123_000_000),
                text,
            }
        })
        .collect()
}

impl Render for LogsTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.placed {
            self.placed = true;
            let focus = self.logs.read(cx).focus_handle().clone();
            super::common::take_keyboard(&self.link, &focus, window, cx);
        }
        let mut root = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .child(LogToolbar::new("logs", &self.logs))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(LogView::new("logs", &self.logs)),
            );
        let toast = self
            .link
            .state(cx)
            .and_then(|t| t.logs())
            .and_then(|s| s.toast.clone());
        if let Some(text) = toast {
            root = root.child(toast_overlay(&text, "logs-toast", cx));
        }
        root.test_id("containers.logs")
    }
}
