// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The test driver's socket (`COLIMA_DESK_TEST_IDS=<unix socket path | tcp://127.0.0.1:port>`). One line in, one line out:
//!
//! * `ping` → `pong`
//! * `snapshot` → `{"window":{"w","h","scale","x","y"},"page":"<id>","ids":[{"id","x","y","w","h","enabled","focused","text"}]}` from a fresh frame
//!   (`duplicates`: the ids two elements drew in that frame; the runner's `expectUniqueIds` fails on any)
//! * `press <id>` → `ok`, or `error: <words>`: a mouse move, press and release at the element's centre, sent into the window in this
//!   process (no real input, no screen). The same press as a person's click reaches the element through GPUI's hit testing.
//! * `key <chord>` → `ok` or `error: ...`: one key (`ctrl+1`, `down`, `enter`) sent into the window the same way.
//! * `type <text>` → `ok`: the text typed into what has the keyboard, one key per character, each with its text (as a keyboard sends it).
//! * `quit` → `ok`, and the app ends.
//!
//! The ids table is only filled while the socket is on (`castle_kit::test_id::enable`).

use castle_kit::test_id;
use gpui::{
    point, px, AnyWindowHandle, App, KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PlatformInput, Window, WindowHandle,
};
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Read, Write};
use std::rc::Rc;
use std::sync::mpsc;

enum Request {
    Snapshot(mpsc::Sender<String>),
    Press(String, mpsc::Sender<String>),
    Key(String, mpsc::Sender<String>),
    Type(String, mpsc::Sender<String>),
    Quit(mpsc::Sender<String>),
}

impl Request {
    fn reply(&self) -> Option<&mpsc::Sender<String>> {
        Some(match self {
            Request::Snapshot(r) | Request::Quit(r) => r,
            Request::Press(_, r) | Request::Key(_, r) | Request::Type(_, r) => r,
        })
    }
}

/// Runs `then` after the next frame that draws (GPUI runs a next-frame callback just before that frame draws: the second one runs after).
fn after_frame(w: &mut Window, then: impl FnOnce(&mut Window, &mut App) + 'static) {
    w.refresh();
    w.on_next_frame(move |w, _| {
        w.on_next_frame(move |w, cx| then(w, cx));
    });
}

fn snapshot_json(window: u64, w: &Window) -> String {
    let (b, zoom) = (w.bounds(), w.zoom());
    let ids = test_id::snapshot_window(window);
    let page = ids
        .iter()
        .find_map(|e| e.id.strip_prefix("page."))
        .unwrap_or("");
    let list: Vec<_> = ids
        .iter()
        .map(|e| serde_json::json!({"id": e.id, "x": e.x, "y": e.y, "w": e.w, "h": e.h, "enabled": e.enabled, "focused": e.focused, "text": e.text}))
        .collect();
    serde_json::json!({
        "window": {"w": f32::from(b.size.width) / zoom, "h": f32::from(b.size.height) / zoom, "scale": w.scale_factor(), "x": f32::from(b.origin.x), "y": f32::from(b.origin.y)},
        "page": page,
        "ids": list,
        "duplicates": test_id::duplicate_ids(window),
    })
    .to_string()
}

fn press(w: &mut Window, cx: &mut App, id: &str) -> Result<(), String> {
    let window = w.window_handle().window_id().as_u64();
    let entry = test_id::snapshot_window(window)
        .into_iter()
        .find(|e| e.id == id)
        .ok_or_else(|| format!("no element with the id {id} is on screen"))?;
    if !entry.enabled {
        return Err(format!("the element {id} is on screen but disabled"));
    }
    let position = point(px(entry.x + entry.w / 2.0), px(entry.y + entry.h / 2.0));
    let none = Modifiers::default();
    w.dispatch_event(
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: None,
            modifiers: none,
        }),
        cx,
    );
    w.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers: none,
            click_count: 1,
            first_mouse: false,
        }),
        cx,
    );
    w.dispatch_event(
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position,
            modifiers: none,
            click_count: 1,
        }),
        cx,
    );
    Ok(())
}

fn key(w: &mut Window, cx: &mut App, chord: &str) -> Result<(), String> {
    let dashed = chord.replace('+', "-");
    let keystroke = Keystroke::parse_with_os(&dashed, gpui::OperatingSystem::Linux)
        .map_err(|e| format!("\"{chord}\" is not a key: {e}"))?;
    // A key is a press and a release, as a keyboard sends them: GPUI turns a focused element's Enter or Space into a click on the
    // release, so a driver that only pressed would miss the clicks (and the double handling of one key) that real input shows. The
    // press goes through `dispatch_keystroke`, which also hands a printable key's text to the focused field, as the platform does.
    // The release is its own update, after the press's effects (a table's selection event) have reached the page: sent in the same
    // update, GPUI draws the page before that event is heard and the page's own sync undoes the key (Down on Volumes selected nothing).
    w.dispatch_keystroke(keystroke.clone(), cx);
    w.defer(cx, move |w, cx| {
        w.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
    });
    Ok(())
}

/// One character typed: its key and its text. A letter's key is lowercase and a shifted one says so, as a keyboard does.
fn type_char(w: &mut Window, cx: &mut App, c: char) {
    let key = if c == ' ' {
        "space".to_string()
    } else {
        c.to_lowercase().to_string()
    };
    let keystroke = Keystroke {
        modifiers: Modifiers {
            shift: c.is_uppercase(),
            ..Modifiers::default()
        },
        key,
        key_char: Some(c.to_string()),
    };
    w.dispatch_keystroke(keystroke, cx);
}

/// Types the characters one frame apart, as a person types: a field that follows its page state sees each key's result before the next.
fn type_text(w: &mut Window, cx: &mut App, mut chars: Vec<char>, reply: mpsc::Sender<String>) {
    if chars.is_empty() {
        after_frame(w, move |_, _| {
            let _ = reply.send("ok".into());
        });
        return;
    }
    let c = chars.remove(0);
    type_char(w, cx, c);
    after_frame(w, move |w, cx| type_text(w, cx, chars, reply));
}

/// The socket on one window (the demo's scenario panel).
pub fn start<V: 'static>(target: &str, window: WindowHandle<V>, cx: &mut App) {
    let any: AnyWindowHandle = window.into();
    start_following(target, Rc::new(RefCell::new(Some(any))), cx);
}

/// The socket on the window `driven` names when a request comes in: the app points it at the window it opened or brought forward last
/// (the Connection Manager, then a connection's window), so a flow follows the person from one window to the next.
pub fn start_following(target: &str, driven: Rc<RefCell<Option<AnyWindowHandle>>>, cx: &mut App) {
    let (tx, rx) = async_channel::unbounded::<Request>();
    if let Err(e) = listen(target, tx) {
        eprintln!("colima_desk: COLIMA_DESK_TEST_IDS: cannot listen on {target}: {e}");
        return;
    }
    cx.spawn(async move |cx| {
        while let Ok(req) = rx.recv().await {
            let Some(window) = *driven.borrow() else {
                if let Some(reply) = req.reply() {
                    let _ = reply.send("error: no window is open".into());
                }
                continue;
            };
            let _ = window.update(cx, |_, w, cx| match req {
                Request::Snapshot(reply) => {
                    let id = w.window_handle().window_id().as_u64();
                    test_id::clear_window(id);
                    after_frame(w, move |w, _| {
                        let _ = reply.send(snapshot_json(id, w));
                    });
                }
                Request::Press(id, reply) => match press(w, cx, &id) {
                    Ok(()) => after_frame(w, move |_, _| {
                        let _ = reply.send("ok".into());
                    }),
                    Err(e) => {
                        let _ = reply.send(format!("error: {e}"));
                    }
                },
                Request::Key(chord, reply) => match key(w, cx, &chord) {
                    Ok(()) => after_frame(w, move |_, _| {
                        let _ = reply.send("ok".into());
                    }),
                    Err(e) => {
                        let _ = reply.send(format!("error: {e}"));
                    }
                },
                Request::Type(text, reply) => type_text(w, cx, text.chars().collect(), reply),
                Request::Quit(reply) => {
                    let _ = reply.send("ok".into());
                    cx.quit();
                }
            });
        }
    })
    .detach();
}

fn listen(target: &str, tx: async_channel::Sender<Request>) -> std::io::Result<()> {
    if let Some(addr) = target.strip_prefix("tcp://") {
        let listener = std::net::TcpListener::bind(addr)?;
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let tx = tx.clone();
                std::thread::spawn(move || {
                    if let Ok(w) = conn.try_clone() {
                        serve(conn, w, tx)
                    }
                });
            }
        });
        return Ok(());
    }
    #[cfg(unix)]
    {
        let _ = std::fs::remove_file(target);
        let listener = std::os::unix::net::UnixListener::bind(target)?;
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let tx = tx.clone();
                std::thread::spawn(move || {
                    if let Ok(w) = conn.try_clone() {
                        serve(conn, w, tx)
                    }
                });
            }
        });
        Ok(())
    }
    #[cfg(not(unix))]
    Err(std::io::Error::other(
        "a socket path works on Unix; use tcp://127.0.0.1:port",
    ))
}

fn serve(read: impl Read, mut write: impl Write, tx: async_channel::Sender<Request>) {
    for line in BufReader::new(read).lines().map_while(Result::ok) {
        let line = line.trim().to_string();
        let (rtx, rrx) = mpsc::channel();
        let (cmd, arg) = line.split_once(' ').unwrap_or((line.as_str(), ""));
        let request = match cmd {
            "ping" => {
                let _ = writeln!(write, "pong");
                continue;
            }
            "snapshot" => Request::Snapshot(rtx),
            "press" => Request::Press(arg.to_string(), rtx),
            "key" => Request::Key(arg.to_string(), rtx),
            "type" => Request::Type(arg.to_string(), rtx),
            "quit" => Request::Quit(rtx),
            other => {
                let _ = writeln!(write, "error: unknown command {other}");
                continue;
            }
        };
        if tx.send_blocking(request).is_err() {
            return;
        }
        let answer = rrx
            .recv_timeout(std::time::Duration::from_secs(8))
            .unwrap_or_else(|_| "error: the app did not answer in 8 seconds".into());
        if writeln!(write, "{answer}").is_err() {
            return;
        }
    }
}
