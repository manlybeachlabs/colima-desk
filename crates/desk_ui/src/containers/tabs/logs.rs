// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Logs tab (spec `docs/spec-containers-logs-terminal.md`, S20 to S35, S40): the kit's log view and toolbar over the reducer of
//! `desk_state::containers_tabs::logs`. The reducer owns the stream (start, resume after the last line, stop on drop, save, toasts);
//! the kit's `LogViewState` owns the lines, follow, search, selection and copy.

use super::common::{clock_time, toast_overlay};
use super::TabContext;
use crate::runtime::EffectRunner;
use castle_kit::log_view::{LogEntry, LogEvent, LogToolbar, LogView, LogViewState, StreamState};
use castle_kit::test_id::TestIdExt as _;
use desk_model::{LogLine, LogStream};
use desk_state::containers_tabs::failure_words;
use desk_state::containers_tabs::logs::{reduce, LogsAction, LogsState, Phase};
use desk_state::Deps;
use gpui::{div, prelude::*, AnyView, App, Context, Entity, IntoElement, Render, Window};

pub fn view(ctx: TabContext, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| LogsTab::new(ctx, window, cx)).into()
}

struct LogsTab {
    state: LogsState,
    runner: EffectRunner<LogsAction>,
    logs: Entity<LogViewState>,
}

impl Drop for LogsTab {
    /// The stream stops when the tab goes (the container or the tab changed).
    fn drop(&mut self) {
        self.runner.cancel_all();
    }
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
        let picture = ctx.state.clone();
        let deps = if picture.is_some() {
            Deps::live(ctx.clients.clone()).with_test_clock()
        } else {
            Deps::live(ctx.clients.clone())
        };
        let logs = cx.new(|cx| LogViewState::new(window, cx));
        let mut tab = Self {
            state: LogsState::new(
                ctx.target.clone(),
                ctx.container.id.clone(),
                ctx.container.name.clone(),
            ),
            runner: EffectRunner::with_deps(deps),
            logs,
        };
        cx.subscribe(&tab.logs, |this, _, ev: &LogEvent, cx| match ev {
            LogEvent::ClearRequested => {
                this.logs.update(cx, |s, cx| s.clear(cx));
                this.dispatch(LogsAction::Cleared, cx);
            }
            LogEvent::ReconnectRequested => this.dispatch(LogsAction::Reconnect, cx),
            LogEvent::SaveRequested(text) => {
                let name = this.state.file_name();
                let dir = std::env::home_dir().unwrap_or_default().join("Downloads");
                let wait = cx.prompt_for_new_path(&dir, Some(&name));
                let text = text.clone();
                cx.spawn(async move |this, cx| {
                    if let Ok(Ok(Some(path))) = wait.await {
                        this.update(cx, |t, cx| {
                            t.dispatch(LogsAction::SaveTo { path, text }, cx)
                        })
                        .ok();
                    }
                })
                .detach();
            }
            _ => {}
        })
        .detach();
        window.focus(&tab.logs.read(cx).focus_handle().clone(), cx);
        match picture {
            Some(name) => tab.draw_state(&name, cx),
            None => tab.dispatch(LogsAction::OnAppear, cx),
        }
        tab
    }

    fn dispatch(&mut self, action: LogsAction, cx: &mut Context<Self>) {
        if let LogsAction::Lines(batch) = &action {
            let entries: Vec<LogEntry> = batch.iter().map(|l| entry_of(l, false)).collect();
            self.logs.update(cx, |s, cx| s.push(entries, cx));
        }
        let fx = reduce(&mut self.state, action);
        let stream = stream_of(&self.state.phase);
        self.logs.update(cx, |s, cx| {
            if *s.stream() != stream {
                s.set_stream(stream, cx);
            }
        });
        self.runner
            .run_effect(fx, cx, |this, a, cx| this.dispatch(a, cx));
        for out in std::mem::take(&mut self.state.outbox) {
            match out {
                desk_state::containers_tabs::Outside::Copy(text) => {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text))
                }
            }
        }
        cx.notify();
    }

    /// A picture: invented lines (the same on every machine), no stream.
    fn draw_state(&mut self, name: &str, cx: &mut Context<Self>) {
        let container = self.state.name.clone();
        let quiet = |this: &mut Self, a: LogsAction, cx: &mut Context<Self>| {
            if let LogsAction::Lines(batch) = &a {
                let entries: Vec<LogEntry> = batch.iter().map(|l| entry_of(l, true)).collect();
                this.logs.update(cx, |s, cx| s.push(entries, cx));
            }
            let _ = reduce(&mut this.state, a);
            let stream = stream_of(&this.state.phase);
            this.logs.update(cx, |s, cx| s.set_stream(stream, cx));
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
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        if let Some(text) = self.state.toast.clone() {
            root = root.child(toast_overlay(&text, "logs-toast", cx));
        }
        root.test_id("containers.logs")
    }
}
