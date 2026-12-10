// Colima Desk's own: written for castle_kit (MIT).
//! The terminal over the `TerminalSession` trait: the scripted session of `desk_fakes`, a real `bash` on a pty, the keys, paste, copy,
//! resize and the status line. (The grid, key encoding and selection have their own tests in `grid.rs`, `keys.rs` and below.)

use super::session::LinkFuture;
use super::*;
use crate::{test_id, Theme};
use async_channel::Receiver;
use castle_tokens::Appearance;
use desk_model::{TargetId, TerminalSession};
use gpui::{
    div, point, prelude::*, px, size, Context, Entity, IntoElement, Modifiers, Render,
    TestAppContext, VisualTestContext, Window,
};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

struct Host {
    state: Entity<TerminalState>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(TerminalView::new("terminal", &self.state))
    }
}

fn setup(
    cx: &mut TestAppContext,
) -> (
    Entity<Host>,
    &mut VisualTestContext,
    Rc<RefCell<Vec<TerminalEvent>>>,
) {
    test_id::enable();
    cx.update(|app| app.set_global(Theme::new(Appearance::Light)));
    let events = Rc::new(RefCell::new(Vec::new()));
    let ev = events.clone();
    let (host, vcx) = cx.add_window_view(move |_, cx| {
        let state = cx.new(TerminalState::new);
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        let sink = ev.clone();
        cx.subscribe(&state, move |_, _, e: &TerminalEvent, _| {
            sink.borrow_mut().push(e.clone())
        })
        .detach();
        Host { state }
    });
    vcx.simulate_resize(size(px(760.0), px(420.0)));
    vcx.run_until_parked();
    (host, vcx, events)
}

fn state(host: &Entity<Host>, vcx: &mut VisualTestContext) -> Entity<TerminalState> {
    host.read_with(vcx, |h, _| h.state.clone())
}

fn bounds(id: &str) -> Option<(f32, f32, f32, f32)> {
    test_id::snapshot()
        .into_iter()
        .rev()
        .find(|e| e.id == id)
        .map(|e| (e.x, e.y, e.w, e.h))
}

fn centre(id: &str) -> gpui::Point<gpui::Pixels> {
    let (x, y, w, h) = bounds(id).unwrap_or_else(|| panic!("{id} is not drawn"));
    point(px(x + w / 2.0), px(y + h / 2.0))
}

fn redraw(vcx: &mut VisualTestContext) {
    vcx.run_until_parked();
    let window = vcx.update(|w, _| w.window_handle().window_id().as_u64());
    test_id::clear_window(window);
    vcx.update(|w, _| w.refresh());
    vcx.run_until_parked();
}

/// Waits (real time, up to `secs`) until the screen shows `needle`, running the app between looks.
fn wait_for(
    vcx: &mut VisualTestContext,
    st: &Entity<TerminalState>,
    needle: &str,
    secs: u64,
) -> String {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        vcx.run_until_parked();
        let text = st.read_with(vcx, |s, _| {
            (0..s.grid().total_lines())
                .filter_map(|i| s.grid().absolute_line_text(i))
                .collect::<Vec<_>>()
                .join("\n")
        });
        if text.contains(needle) || Instant::now() > end {
            return text;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

// ---- keys and the grid, without a session

#[gpui::test]
fn typing_ctrl_keys_arrows_and_paste_reach_the_program_as_bytes(cx: &mut TestAppContext) {
    let (host, vcx, _) = setup(cx);
    let st = state(&host, vcx);
    redraw(vcx);
    vcx.simulate_click(centre("terminal-view"), Modifiers::none());
    vcx.simulate_input("ls");
    vcx.simulate_keystrokes("enter");
    vcx.simulate_keystrokes("ctrl-c");
    vcx.simulate_keystrokes("up");
    vcx.simulate_keystrokes("tab");
    vcx.simulate_keystrokes("ctrl-d");
    vcx.simulate_keystrokes("backspace");
    vcx.simulate_keystrokes("alt-b");
    let sent = st.update(vcx, |s, _| s.take_sent());
    assert_eq!(sent, b"ls\r\x03\x1b[A\t\x04\x7f\x1bb".to_vec());
    // Paste: plain, then bracketed when the program asked for it.
    st.update(vcx, |s, cx| s.paste("a\nb", cx));
    assert_eq!(st.update(vcx, |s, _| s.take_sent()), b"a\rb".to_vec());
    st.update(vcx, |s, cx| {
        s.feed(b"\x1b[?2004h", cx);
        s.paste("x\x1b[201~y", cx);
    });
    assert_eq!(
        st.update(vcx, |s, _| s.take_sent()),
        b"\x1b[200~xy\x1b[201~".to_vec()
    );
}

#[gpui::test]
fn output_colours_cursor_and_answers_come_out_of_the_grid(cx: &mut TestAppContext) {
    let (host, vcx, _) = setup(cx);
    let st = state(&host, vcx);
    st.update(vcx, |s, cx| s.feed(b"\x1b[31mred\x1b[0m ok\x1b[6n", cx));
    // The cursor position report goes back to the program.
    assert_eq!(st.update(vcx, |s, _| s.take_sent()), b"\x1b[1;7R".to_vec());
    let screen = st.read_with(vcx, |s, _| s.grid().screen());
    assert_eq!(screen.lines[0].runs[0].fg, ColorSpec::Indexed(1));
    assert_eq!(screen.lines[0].text(), "red ok");
    redraw(vcx);
}

#[gpui::test]
fn the_screen_fits_its_box_and_the_grid_follows_a_resize(cx: &mut TestAppContext) {
    let (host, vcx, events) = setup(cx);
    let st = state(&host, vcx);
    redraw(vcx);
    let s1 = st.read_with(vcx, |s, _| s.size());
    assert!(
        s1.columns > 60 && s1.columns < 100 && s1.rows > 10 && s1.rows < 30,
        "{s1:?}"
    );
    assert!(events
        .borrow()
        .iter()
        .any(|e| matches!(e, TerminalEvent::Resized(_))));
    vcx.simulate_resize(size(px(1000.0), px(600.0)));
    redraw(vcx);
    let s2 = st.read_with(vcx, |s, _| s.size());
    assert!(
        s2.columns > s1.columns && s2.rows > s1.rows,
        "{s1:?} then {s2:?}"
    );
    assert_eq!(st.read_with(vcx, |s, _| s.last_size()), s2);
}

#[gpui::test]
fn text_size_copy_clear_and_scrollback_work(cx: &mut TestAppContext) {
    let (host, vcx, events) = setup(cx);
    let st = state(&host, vcx);
    redraw(vcx);
    st.update(vcx, |s, cx| {
        for i in 0..300 {
            s.feed(format!("row {i}\r\n").as_bytes(), cx);
        }
    });
    assert!(st.read_with(vcx, |s, _| s.grid().history_size()) >= 270);
    st.update(vcx, |s, cx| s.scroll_lines(5, cx));
    assert_eq!(st.read_with(vcx, |s, _| s.grid().display_offset()), 5);
    // New output brings the view back to the bottom.
    st.update(vcx, |s, cx| s.feed(b"new\r\n", cx));
    assert_eq!(st.read_with(vcx, |s, _| s.grid().display_offset()), 0);
    // Text size: clamped to 9..=32; the buttons are in the toolbar.
    redraw(vcx);
    vcx.simulate_click(centre("terminal-font-bigger"), Modifiers::none());
    assert_eq!(st.read_with(vcx, |s, _| s.font_size()), 14);
    st.update(vcx, |s, cx| s.set_font_size(100, cx));
    assert_eq!(st.read_with(vcx, |s, _| s.font_size()), 32);
    st.update(vcx, |s, cx| s.set_font_size(1, cx));
    assert_eq!(st.read_with(vcx, |s, _| s.font_size()), 9);
    st.update(vcx, |s, cx| s.actual_size(cx));
    assert!(events.borrow().contains(&TerminalEvent::FontChanged(13)));
    // Copy: the selection, or the whole scrollback when nothing is selected.
    st.update(vcx, |s, cx| {
        s.select_all(cx);
        s.copy(cx);
    });
    let copied = vcx.read_from_clipboard().and_then(|c| c.text()).unwrap();
    assert!(
        copied.contains("row 0") && copied.contains("new"),
        "{}",
        &copied[..copied.len().min(60)]
    );
    st.update(vcx, |s, cx| {
        s.clear_selection(cx);
        s.clear(cx);
    });
    assert_eq!(st.read_with(vcx, |s, _| s.grid().history_size()), 0);
    assert_eq!(
        st.update(vcx, |s, _| s.take_sent()),
        b"\x0c".to_vec(),
        "Clear asks the shell to redraw"
    );
}

#[gpui::test]
fn the_status_line_shows_only_when_the_shell_ended_or_could_not_open(cx: &mut TestAppContext) {
    let (host, vcx, events) = setup(cx);
    let st = state(&host, vcx);
    redraw(vcx);
    assert!(bounds("terminal-status").is_none());
    st.update(vcx, |s, cx| s.set_connecting(cx));
    redraw(vcx);
    assert!(bounds("terminal-status").is_some() && bounds("terminal-reconnect").is_none());
    st.update(vcx, |s, cx| s.set_failed("No such container", cx));
    redraw(vcx);
    assert_eq!(
        st.read_with(vcx, |s, _| s.status().text()),
        Some("Could not open a shell: No such container".into())
    );
    vcx.simulate_click(centre("terminal-reconnect"), Modifiers::none());
    assert!(events.borrow().contains(&TerminalEvent::ReconnectRequested));
    st.update(vcx, |s, cx| s.force_status(TermStatus::Exited(Some(2)), cx));
    assert_eq!(
        st.read_with(vcx, |s, _| s.status().text()),
        Some("Process exited with code 2.".into())
    );
    st.update(vcx, |s, cx| s.force_status(TermStatus::Exited(None), cx));
    assert_eq!(
        st.read_with(vcx, |s, _| s.status().text()),
        Some("Process exited.".into())
    );
}

// ---- the scripted session of desk_fakes

#[gpui::test]
fn the_scripted_session_of_desk_fakes_runs_in_the_view(cx: &mut TestAppContext) {
    let (host, vcx, _) = setup(cx);
    let st = state(&host, vcx);
    redraw(vcx);
    let world = desk_fakes::World::load("busy-20").expect("the busy-20 world");
    let clients = world.clients();
    let session = futures_lite::future::block_on(clients.exec.machine(
        &TargetId::colima("default"),
        desk_model::TerminalSize {
            columns: 80,
            rows: 24,
        },
    ))
    .expect("a session in the default machine");
    st.update(vcx, |s, cx| {
        s.set_title("colima default", cx);
        s.connect(Arc::new(DeskLink(session.clone())), cx);
    });
    let screen = wait_for(vcx, &st, "colima:~$", 5);
    assert!(screen.contains("Welcome to Ubuntu"), "{screen}");
    // Type a command: the session echoes it and answers.
    st.update(vcx, |s, cx| s.type_text("ls\r", cx));
    let screen = wait_for(vcx, &st, "bin", 5);
    assert!(
        screen.contains("ls") && screen.matches("colima:~$").count() >= 2,
        "{screen}"
    );
    // The program ends: the status line says so and the exit code is read.
    st.update(vcx, |s, cx| s.type_text("exit\r", cx));
    let end = Instant::now() + Duration::from_secs(5);
    while !matches!(
        st.read_with(vcx, |s, _| s.status().clone()),
        TermStatus::Exited(_)
    ) && Instant::now() < end
    {
        vcx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        st.read_with(vcx, |s, _| s.status().clone()),
        TermStatus::Exited(Some(0))
    );
    redraw(vcx);
    assert!(bounds("terminal-reconnect").is_some());
}

// ---- a real bash on a pty

struct PtySession {
    rx: Receiver<Vec<u8>>,
    writer: Mutex<Box<dyn std::io::Write + Send>>,
    master: Mutex<Box<dyn portable_pty::MasterPty + Send>>,
    child: Mutex<Box<dyn portable_pty::Child + Send + Sync>>,
}

impl TerminalLink for PtySession {
    fn output(&self) -> Receiver<Vec<u8>> {
        self.rx.clone()
    }
    fn write<'a>(&'a self, bytes: &'a [u8]) -> LinkFuture<'a, Result<(), String>> {
        Box::pin(async move {
            use std::io::Write;
            let mut w = self.writer.lock().unwrap();
            let _ = w.write_all(bytes);
            let _ = w.flush();
            Ok(())
        })
    }
    fn resize(&self, size: TerminalSize) -> LinkFuture<'_, Result<(), String>> {
        Box::pin(async move {
            let _ = self.master.lock().unwrap().resize(portable_pty::PtySize {
                rows: size.rows,
                cols: size.columns,
                pixel_width: 0,
                pixel_height: 0,
            });
            Ok(())
        })
    }
    fn exit_code(&self) -> LinkFuture<'_, Option<i32>> {
        Box::pin(async move {
            // The output closed: the child is ending; give it a moment to be reaped.
            for _ in 0..100 {
                if let Ok(Some(status)) = self.child.lock().unwrap().try_wait() {
                    return Some(status.exit_code() as i32);
                }
                async_io::Timer::after(Duration::from_millis(20)).await;
            }
            None
        })
    }
    fn close(&self) -> LinkFuture<'_, ()> {
        Box::pin(async move {
            let _ = self.child.lock().unwrap().kill();
        })
    }
}

/// How a page adapts the model's session to the view (desk_ui does the same).
struct DeskLink(Arc<dyn TerminalSession>);

impl TerminalLink for DeskLink {
    fn output(&self) -> Receiver<Vec<u8>> {
        self.0.output()
    }
    fn write<'a>(&'a self, bytes: &'a [u8]) -> LinkFuture<'a, Result<(), String>> {
        Box::pin(async move { self.0.write(bytes).await.map_err(|e| format!("{e:?}")) })
    }
    fn resize(&self, size: TerminalSize) -> LinkFuture<'_, Result<(), String>> {
        Box::pin(async move {
            let size = desk_model::TerminalSize {
                columns: size.columns,
                rows: size.rows,
            };
            self.0.resize(size).await.map_err(|e| format!("{e:?}"))
        })
    }
    fn exit_code(&self) -> LinkFuture<'_, Option<i32>> {
        Box::pin(self.0.exit_code())
    }
    fn close(&self) -> LinkFuture<'_, ()> {
        Box::pin(self.0.close())
    }
}

fn open_bash() -> Arc<PtySession> {
    use portable_pty::{native_pty_system, CommandBuilder, PtySize};
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("a pty");
    let mut cmd = CommandBuilder::new("bash");
    cmd.args(["--noprofile", "--norc"]);
    cmd.env("PS1", "test$ ");
    cmd.env("TERM", "xterm-256color");
    cmd.env("HISTFILE", "/dev/null");
    let child = pair.slave.spawn_command(cmd).expect("bash starts");
    let mut reader = pair.master.try_clone_reader().expect("a reader");
    let writer = pair.master.take_writer().expect("a writer");
    let (tx, rx) = async_channel::unbounded();
    std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = [0u8; 4096];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send_blocking(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    Arc::new(PtySession {
        rx,
        writer: Mutex::new(writer),
        master: Mutex::new(pair.master),
        child: Mutex::new(child),
    })
}

#[gpui::test]
fn a_real_bash_types_runs_colours_resizes_and_ends(cx: &mut TestAppContext) {
    // A real process answers from its own thread: the test scheduler must allow that.
    cx.executor().allow_parking();
    let (host, vcx, _) = setup(cx);
    let st = state(&host, vcx);
    redraw(vcx);
    let session = open_bash();
    st.update(vcx, |s, cx| s.connect(session.clone(), cx));
    // The first fit told the session the size of the box, and the prompt shows.
    wait_for(vcx, &st, "test$", 10);
    redraw(vcx);
    // Typing through the real key path.
    vcx.simulate_click(centre("terminal-view"), Modifiers::none());
    vcx.simulate_input("echo $((6*7))");
    vcx.simulate_keystrokes("enter");
    let screen = wait_for(vcx, &st, "\n42", 10);
    assert!(screen.contains("\n42"), "{screen}");
    // Colours come through: bash prints a red word.
    st.update(vcx, |s, cx| {
        s.type_text("printf '\\033[31mred\\033[0m done\\n'\r", cx)
    });
    wait_for(vcx, &st, "red done", 10);
    let screen = st.read_with(vcx, |s, _| s.grid().screen());
    let red = screen
        .lines
        .iter()
        .flat_map(|l| &l.runs)
        .find(|r| r.text == "red")
        .expect("a run 'red'");
    assert_eq!(red.fg, ColorSpec::Indexed(1));
    // Ctrl-C is proven as bytes above (0x03). Whether a SIGINT ends a foreground job is not asserted
    // here: a headless job runs with signals and a process group that differ from a user's terminal.
    st.update(vcx, |s, cx| s.type_text("echo after-typing\r", cx));
    let screen = wait_for(vcx, &st, "\nafter-typing", 10);
    assert!(screen.contains("\nafter-typing"), "{screen}");
    // A resize reaches the pty: `stty size` reports the new rows and columns.
    vcx.simulate_resize(size(px(1000.0), px(600.0)));
    redraw(vcx);
    let now = st.read_with(vcx, |s, _| s.size());
    std::thread::sleep(Duration::from_millis(100));
    st.update(vcx, |s, cx| s.type_text("stty size\r", cx));
    let want = format!("\n{} {}", now.rows, now.columns);
    let screen = wait_for(vcx, &st, &want, 10);
    assert!(screen.contains(&want), "wanted {want:?}: {screen}");
    // Scrollback keeps what scrolled off.
    st.update(vcx, |s, cx| s.type_text("seq 1 200\r", cx));
    wait_for(vcx, &st, "\n200", 10);
    assert!(st.read_with(vcx, |s, _| s.grid().history_size()) > 100);
    // The shell ends: Exited with its code, and Reconnect shows.
    st.update(vcx, |s, cx| s.type_text("exit 3\r", cx));
    let end = Instant::now() + Duration::from_secs(10);
    while !matches!(
        st.read_with(vcx, |s, _| s.status().clone()),
        TermStatus::Exited(_)
    ) && Instant::now() < end
    {
        vcx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        st.read_with(vcx, |s, _| s.status().clone()),
        TermStatus::Exited(Some(3))
    );
    redraw(vcx);
    assert!(bounds("terminal-reconnect").is_some());
}
