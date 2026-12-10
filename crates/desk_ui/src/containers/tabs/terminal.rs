// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Terminal tab (spec S36 to S39): the kit's terminal view over a shell the `Exec` client opens in the container. The reducer
//! (`desk_state::containers_tabs::terminal`) opens and reopens the session; the kit's `TerminalState` pumps the bytes, draws the screen,
//! resizes the session and shows the exit line with its Reconnect button.

use super::TabContext;
use crate::runtime::EffectRunner;
use castle_kit::empty_state::EmptyState;
use castle_kit::terminal::{
    LinkFuture, TermStatus, TerminalEvent, TerminalLink, TerminalSize as KitSize,
    TerminalState as Screen, TerminalView,
};
use castle_kit::test_id::TestIdExt as _;
use desk_model::TerminalSession;
use desk_state::containers_tabs::terminal::{reduce, Phase, TerminalAction, TerminalState};
use desk_state::Deps;
use gpui::{div, prelude::*, AnyView, App, Context, Entity, IntoElement, Render, Window};
use std::sync::Arc;

pub fn view(ctx: TabContext, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| TerminalTab::new(ctx, window, cx)).into()
}

/// How the model's session is adapted to the kit's link (castle_kit does not know the model crate).
struct DeskLink(Arc<dyn TerminalSession>);

impl TerminalLink for DeskLink {
    fn output(&self) -> async_channel::Receiver<Vec<u8>> {
        self.0.output()
    }
    fn write<'a>(&'a self, bytes: &'a [u8]) -> LinkFuture<'a, Result<(), String>> {
        Box::pin(async move { self.0.write(bytes).await.map_err(|e| e.message) })
    }
    fn resize(&self, size: KitSize) -> LinkFuture<'_, Result<(), String>> {
        Box::pin(async move {
            let size = desk_model::TerminalSize {
                columns: size.columns,
                rows: size.rows,
            };
            self.0.resize(size).await.map_err(|e| e.message)
        })
    }
    fn exit_code(&self) -> LinkFuture<'_, Option<i32>> {
        Box::pin(self.0.exit_code())
    }
    fn close(&self) -> LinkFuture<'_, ()> {
        Box::pin(self.0.close())
    }
}

struct TerminalTab {
    state: TerminalState,
    runner: EffectRunner<TerminalAction>,
    term: Entity<Screen>,
}

impl Drop for TerminalTab {
    /// The session closes when the tab goes (another container or tab was chosen).
    fn drop(&mut self) {
        self.runner.cancel_all();
    }
}

fn size_of(s: KitSize) -> desk_model::TerminalSize {
    desk_model::TerminalSize {
        columns: s.columns,
        rows: s.rows,
    }
}

impl TerminalTab {
    fn new(ctx: TabContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let picture = ctx.state.clone();
        let c = &ctx.container;
        let mut state = TerminalState::new(
            ctx.target.clone(),
            c.id.clone(),
            c.name.clone(),
            c.state.is_running(),
        );
        state.dir = ctx.terminal_dir.clone();
        let term = cx.new(Screen::new);
        term.update(cx, |t, cx| t.set_title(state.title(), cx));
        let deps = if picture.is_some() {
            Deps::live(ctx.clients.clone()).with_test_clock()
        } else {
            Deps::live(ctx.clients.clone())
        };
        let mut tab = Self {
            state,
            runner: EffectRunner::with_deps(deps),
            term,
        };
        cx.subscribe(&tab.term, |this, term, ev: &TerminalEvent, cx| {
            if let TerminalEvent::ReconnectRequested = ev {
                let size = size_of(term.read(cx).last_size());
                this.dispatch(TerminalAction::Reconnect(size), cx);
            }
        })
        .detach();
        window.focus(&tab.term.read(cx).focus_handle().clone(), cx);
        match picture {
            Some(name) => tab.draw_state(&name, cx),
            None => {
                let size = size_of(tab.term.read(cx).last_size());
                tab.dispatch(TerminalAction::OnAppear(size), cx);
            }
        }
        tab
    }

    fn dispatch(&mut self, action: TerminalAction, cx: &mut Context<Self>) {
        if let TerminalAction::Opened(Ok(session)) = &action {
            let link = Arc::new(DeskLink(session.0.clone()));
            self.term.update(cx, |t, cx| t.connect(link, cx));
        }
        let fx = reduce(&mut self.state, action);
        match &self.state.phase {
            Phase::Connecting => self.term.update(cx, |t, cx| t.set_connecting(cx)),
            Phase::Failed(why) => {
                let why = why.clone();
                self.term.update(cx, |t, cx| t.set_failed(why, cx))
            }
            _ => {}
        }
        self.runner
            .run_effect(fx, cx, |this, a, cx| this.dispatch(a, cx));
        cx.notify();
    }

    /// A picture: scripted bytes on the screen, no session.
    fn draw_state(&mut self, name: &str, cx: &mut Context<Self>) {
        const GREEN: &str = "\x1b[32m";
        const BLUE: &str = "\x1b[1;34m";
        const RESET: &str = "\x1b[0m";
        let container = self.state.name.clone();
        let prompt = format!("{GREEN}{container}{RESET}:{BLUE}/app{RESET}$ ");
        let shell = format!(
            "Welcome to {container}\r\n{prompt}ls\r\nindex.html  config.json  {BLUE}static{RESET}  {BLUE}node_modules{RESET}\r\n{prompt}ps\r\nPID   USER     TIME  COMMAND\r\n    1 root      0:03 nginx: master process\r\n   24 nginx     0:00 nginx: worker process\r\n{prompt}"
        );
        let feed = |this: &mut Self, text: &str, cx: &mut Context<Self>| {
            this.term.update(cx, |t, cx| {
                t.force_status(TermStatus::Connected, cx);
                t.feed(text.as_bytes(), cx)
            });
        };
        match name {
            "terminal-connecting" => {
                self.state.phase = Phase::Connecting;
                self.term.update(cx, |t, cx| t.set_connecting(cx));
            }
            "terminal-failed" => self.term.update(cx, |t, cx| {
                t.set_failed("The container refused the shell", cx)
            }),
            "terminal-not-running" => {
                self.state.running = false;
                self.state.phase = Phase::NotRunning;
            }
            "terminal-exited" => {
                feed(self, &format!("{shell}exit\r\n"), cx);
                self.term
                    .update(cx, |t, cx| t.force_status(TermStatus::Exited(Some(0)), cx));
            }
            "terminal-big-text" => {
                feed(self, &shell, cx);
                self.term.update(cx, |t, cx| {
                    for _ in 0..4 {
                        t.bigger(cx)
                    }
                });
            }
            "terminal-long-line" => {
                feed(self, &format!("{prompt}cat /var/log/app.log\r\n{}\r\n{prompt}", "2026-12-10T14:02:11Z INFO request id=8f2c handled path=/api/orders/42/items?include=shipping,billing,history status=200 ".repeat(4)), cx)
            }
            "terminal-many-rows" => {
                let mut s = String::new();
                for i in 1..=120 {
                    s.push_str(&format!("line {i}: the quick brown fox jumps over the lazy dog\r\n"));
                }
                feed(self, &format!("{s}{prompt}"), cx);
            }
            _ => feed(self, &shell, cx),
        }
        cx.notify();
    }
}

impl Render for TerminalTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.state.phase == Phase::NotRunning {
            let view = cx.entity();
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    EmptyState::new("terminal-not-running", "Start the container first")
                        .glyph("terminal")
                        .action("Try Again", move |_, _, cx| {
                            view.update(cx, |this, cx| {
                                let size = size_of(this.term.read(cx).last_size());
                                this.dispatch(TerminalAction::TryAgain(size), cx)
                            })
                        }),
                )
                .test_id("terminal-root");
        }
        let _ = window;
        div()
            .size_full()
            .child(TerminalView::new("terminal", &self.term))
            .test_id("terminal-root")
    }
}
