// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Runs a scenario: starts the app (on its own Xvfb display for the xdo driver), does the steps, stops the app.

use crate::client::{free_port, Client, Snapshot};
use crate::driver::{Channel, Driver, Xdo};
use crate::scenario::{Scenario, Step};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DriverChoice {
    /// xdo on Linux when `xdotool` and `Xvfb` are installed, else the channel.
    Auto,
    Channel,
    Xdo,
}

#[derive(Clone, Debug)]
pub struct Options {
    /// The app binary (`colima_desk`).
    pub bin: PathBuf,
    pub driver: DriverChoice,
    /// The picture tool for the `pictures` step; default: `castle_render` next to the app.
    pub render_bin: Option<PathBuf>,
}

#[derive(Debug)]
pub struct Report {
    pub name: String,
    pub driver: &'static str,
    pub steps: usize,
}

fn on_path(tool: &str) -> bool {
    Command::new("which")
        .arg(tool)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Whether this machine can drive the app with real input on a private display.
pub fn xdo_available() -> bool {
    std::env::consts::OS == "linux" && on_path("xdotool") && on_path("Xvfb")
}

struct Session {
    app: Option<Child>,
    xvfb: Option<Child>,
    client: Client,
    driver: Box<dyn Driver>,
    log: PathBuf,
    socket: Option<PathBuf>,
    /// The private Xvfb display of the xdo driver (where `screenshot` reads).
    display: Option<String>,
    /// The private fake environment of `--backend live` (taken down after the app is stopped).
    _live: Option<crate::live::Live>,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.client.request("quit");
        for c in [self.app.as_mut(), self.xvfb.as_mut()]
            .into_iter()
            .flatten()
        {
            let _ = c.kill();
            let _ = c.wait();
        }
        if let Some(p) = &self.socket {
            let _ = std::fs::remove_file(p);
        }
    }
}

fn poll<T>(timeout: f64, mut f: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    let end = Instant::now() + Duration::from_secs_f64(timeout);
    loop {
        match f() {
            Ok(v) => return Ok(v),
            Err(e) if Instant::now() >= end => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// An Xvfb that is stopped when this goes out of scope, until the session takes it over.
struct XvfbGuard(Option<Child>);

impl Drop for XvfbGuard {
    fn drop(&mut self) {
        if let Some(c) = self.0.as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Starts a private Xvfb and says which display it took. Xvfb picks the number itself (`-displayfd`: it writes the number to the pipe once
/// the display is up), so a stale socket in `/tmp/.X11-unix` (a host that has run hundreds of runs leaves one for every number) or another
/// person's Xvfb on `:97` is never mistaken for ours: counting from 97 for "a number without a socket" ended on `:97` when all of 97..200 had
/// a stale one, and the runner then typed into someone else's display.
fn start_xvfb() -> Result<(Child, String), String> {
    use std::io::BufRead;
    let mut child = Command::new("Xvfb")
        .args([
            "-displayfd",
            "1",
            "-screen",
            "0",
            "1600x1000x24",
            "-nolisten",
            "tcp",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Xvfb did not start ({e}); the xdo driver needs Xvfb"))?;
    let out = child.stdout.take().ok_or("Xvfb has no output to read")?;
    let mut line = String::new();
    // Xvfb writes the number once the display is up, and closes the pipe if it cannot start: this ends either way.
    let read = std::io::BufReader::new(out).read_line(&mut line);
    let number = line.trim();
    if read.is_err() || number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Xvfb did not come up (no display number from -displayfd)".into());
    }
    Ok((child, format!(":{number}")))
}

fn start(s: &Scenario, o: &Options, arg: &serde_json::Value) -> Result<Session, String> {
    let use_xdo = match o.driver {
        DriverChoice::Xdo => true,
        DriverChoice::Channel => false,
        DriverChoice::Auto => xdo_available(),
    };
    let stamp = format!(
        "{}-{}",
        std::process::id(),
        Instant::now().elapsed().subsec_nanos()
    );
    let tmp = std::env::temp_dir();
    let (target, socket) = if cfg!(unix) {
        let p = tmp.join(format!("cdesk-xrun-{stamp}.sock"));
        (p.to_string_lossy().to_string(), Some(p))
    } else {
        (
            format!(
                "tcp://127.0.0.1:{}",
                free_port().map_err(|e| e.to_string())?
            ),
            None,
        )
    };
    // Held until the session owns it: a start that fails on the way (the fake tools missing, the app not starting) must not leave the
    // display running.
    let mut xvfb = XvfbGuard(None);
    let mut display = None;
    if use_xdo {
        let (child, d) = start_xvfb()?;
        xvfb = XvfbGuard(Some(child));
        display = Some(d);
    }
    let log = tmp.join(format!("cdesk-xrun-{stamp}.log"));
    let mut cmd = Command::new(&o.bin);
    // `{"launch": {"backend": "live"}}`: the live clients over the fake tools in a private folder (see `live.rs`).
    let live = if arg.get("backend").and_then(|b| b.as_str()) == Some("live") {
        Some(crate::live::Live::prepare(&stamp, arg, &o.bin)?)
    } else {
        None
    };
    cmd.arg("--backend")
        .arg(if live.is_some() { "live" } else { "fake" });
    for (flag, key) in [
        ("--world", "world"),
        ("--page", "page"),
        ("--appearance", "appearance"),
        ("--size", "size"),
        ("--target", "target"),
    ] {
        if live.is_some() && key == "world" {
            continue; // the live app has no world: the fake tools got it
        }
        if let Some(v) = arg.get(key).and_then(|v| v.as_str()) {
            cmd.arg(flag).arg(v);
        }
    }
    if let Some(live) = &live {
        for name in &live.removed {
            cmd.env_remove(name);
        }
        cmd.envs(live.envs.iter().map(|(k, v)| (k, v)));
    }
    cmd.envs(&s.env).env("COLIMA_DESK_TEST_IDS", &target);
    if let Some(d) = &display {
        cmd.env("DISPLAY", d).env_remove("WAYLAND_DISPLAY");
    }
    let logfile = std::fs::File::create(&log).map_err(|e| e.to_string())?;
    cmd.stdout(logfile.try_clone().map_err(|e| e.to_string())?)
        .stderr(logfile);
    let app = cmd
        .spawn()
        .map_err(|e| format!("The app did not start from {}: {e}", o.bin.display()))?;
    let pid = app.id();
    let shown_on = display.clone();
    let driver: Box<dyn Driver> = match display {
        Some(display) => Box::new(Xdo { display, pid }),
        None => Box::new(Channel),
    };
    let mut session = Session {
        app: Some(app),
        xvfb: xvfb.0.take(),
        client: Client::new(target),
        driver,
        log,
        socket,
        display: shown_on,
        _live: live,
    };
    let up = poll(30.0, || {
        if let Some(status) = session
            .app
            .as_mut()
            .and_then(|a| a.try_wait().ok().flatten())
        {
            return Err(format!(
                "The app ended at start ({status}). Its output:\n{}",
                tail(&session.log)
            ));
        }
        if session.client.ping() {
            Ok(())
        } else {
            Err("the app's test socket did not answer".into())
        }
    });
    match up {
        Ok(()) => Ok(session),
        Err(e) => Err(e),
    }
}

fn tail(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(15)..].join("\n")
}

fn context(snap: &Snapshot) -> String {
    let ids: Vec<&str> = snap.ids.iter().map(|e| e.id.as_str()).take(40).collect();
    format!("page \"{}\", ids on screen: {}", snap.page, ids.join(", "))
}

fn do_step(sess: &mut Session, o: &Options, step: &Step) -> Result<(), String> {
    let need_id = || {
        step.id()
            .ok_or_else(|| format!("The step {} needs an id", step.kind))
    };
    match step.kind.as_str() {
        "note" | "launch" => Ok(()),
        "pause" => {
            std::thread::sleep(Duration::from_secs_f64(step.arg.as_f64().unwrap_or(0.5)));
            Ok(())
        }
        "waitFor" => {
            let id = need_id()?;
            poll(step.timeout(10.0), || {
                let snap = sess.client.snapshot()?;
                if snap.find(id).is_some() {
                    Ok(())
                } else {
                    Err(format!("the id {id} did not appear ({})", context(&snap)))
                }
            })
        }
        "press" => {
            let id = need_id()?;
            // The element may only just have been drawn: wait for it, then press.
            poll(step.timeout(5.0), || {
                let snap = sess.client.snapshot()?;
                if snap.find(id).is_some() {
                    Ok(())
                } else {
                    Err(format!(
                        "there is no element with the id {id} ({})",
                        context(&snap)
                    ))
                }
            })?;
            sess.driver.press(&sess.client, id)
        }
        // The pointer rests on the element (a tooltip comes after its delay: `waitFor` the tooltip next).
        "hover" => {
            let id = need_id()?;
            poll(step.timeout(5.0), || {
                let snap = sess.client.snapshot()?;
                if snap.find(id).is_some() {
                    Ok(())
                } else {
                    Err(format!(
                        "there is no element with the id {id} ({})",
                        context(&snap)
                    ))
                }
            })?;
            sess.driver.hover(&sess.client, id)
        }
        // One chord, or a list of them pressed one after the other (`["tab", "tab", "enter"]`).
        "key" => {
            let chords: Vec<&str> = match &step.arg {
                serde_json::Value::String(c) => vec![c.as_str()],
                serde_json::Value::Array(list) => {
                    list.iter().filter_map(|c| c.as_str()).collect::<Vec<_>>()
                }
                _ => Vec::new(),
            };
            if chords.is_empty() {
                return Err("key needs a chord like ctrl+1, or a list of them".into());
            }
            for chord in chords {
                sess.driver.key(&sess.client, chord)?;
            }
            Ok(())
        }
        // Text typed into what has the keyboard (a field takes it as it takes a person's keys).
        "type" => {
            let text = step.arg.as_str().ok_or("type needs the text to type")?;
            sess.driver.type_text(&sess.client, text)
        }
        // Tab (or Shift+Tab with `"back": true`) until the element has the keyboard: `{"id": "containers-new", "back": false}`.
        "tabTo" => {
            let id = need_id()?;
            let back = step
                .arg
                .get("back")
                .and_then(|b| b.as_bool())
                .unwrap_or(false);
            let max = step.arg.get("max").and_then(|m| m.as_u64()).unwrap_or(80);
            let chord = if back { "shift+tab" } else { "tab" };
            // The element may only just have been drawn: wait for it before the first Tab.
            poll(step.timeout(3.0), || {
                let snap = sess.client.snapshot()?;
                if snap.find(id).is_some() {
                    Ok(())
                } else {
                    Err(format!(
                        "there is no element with the id {id} to Tab to ({})",
                        context(&snap)
                    ))
                }
            })?;
            for _ in 0..=max {
                let snap = sess.client.snapshot()?;
                match snap.find(id) {
                    Some(e) if e.focused => return Ok(()),
                    Some(_) => {}
                    None => {
                        return Err(format!(
                            "there is no element with the id {id} to Tab to ({})",
                            context(&snap)
                        ))
                    }
                }
                sess.driver.key(&sess.client, chord)?;
            }
            let snap = sess.client.snapshot()?;
            let now: Vec<&str> = snap
                .ids
                .iter()
                .filter(|e| e.focused)
                .map(|e| e.id.as_str())
                .collect();
            Err(format!(
                "{max} Tabs did not reach {id} (focused now: {})",
                now.join(", ")
            ))
        }
        // The element has the keyboard (after Tab or a click): the ids table says `focused`.
        "expectFocused" => {
            let id = need_id()?;
            poll(step.timeout(3.0), || {
                let snap = sess.client.snapshot()?;
                match snap.find(id) {
                    Some(e) if e.focused => Ok(()),
                    Some(_) => {
                        let now: Vec<&str> = snap
                            .ids
                            .iter()
                            .filter(|e| e.focused)
                            .map(|e| e.id.as_str())
                            .collect();
                        Err(format!(
                            "{id} has no focus (focused now: {})",
                            now.join(", ")
                        ))
                    }
                    None => Err(format!(
                        "there is no element with the id {id} ({})",
                        context(&snap)
                    )),
                }
            })
        }
        // The element is drawn and does not have the keyboard (a sheet took it from the page under it).
        "expectNotFocused" => {
            let id = need_id()?;
            poll(step.timeout(3.0), || {
                let snap = sess.client.snapshot()?;
                match snap.find(id) {
                    Some(e) if !e.focused => Ok(()),
                    Some(_) => Err(format!("{id} has the focus but should not")),
                    None => Err(format!(
                        "there is no element with the id {id} ({})",
                        context(&snap)
                    )),
                }
            })
        }
        // `{id, text}`: the words are exactly these; `{id, contains}`: they include these.
        "expectText" => {
            let id = need_id()?;
            let exact = step.text_of("text");
            let part = step.text_of("contains");
            if exact.is_none() && part.is_none() {
                return Err("expectText needs {id, text} or {id, contains}".into());
            }
            let want = exact.or(part).unwrap_or_default();
            poll(step.timeout(3.0), || {
                let snap = sess.client.snapshot()?;
                match snap.find(id) {
                    Some(e) if exact.is_some() && e.text == want => Ok(()),
                    Some(e) if exact.is_none() && e.text.contains(want) => Ok(()),
                    Some(e) => Err(format!("{id} says \"{}\", not \"{want}\"", e.text)),
                    None => Err(format!(
                        "there is no element with the id {id} ({})",
                        context(&snap)
                    )),
                }
            })
        }
        "expectAbsent" => {
            let id = need_id()?;
            poll(step.timeout(3.0), || {
                let snap = sess.client.snapshot()?;
                if snap.find(id).is_none() {
                    Ok(())
                } else {
                    Err(format!("the id {id} is on screen but should be gone"))
                }
            })
        }
        "expectPage" => {
            let want = step.arg.as_str().ok_or("expectPage needs a page id")?;
            poll(5.0, || {
                let snap = sess.client.snapshot()?;
                if snap.page == want {
                    Ok(())
                } else {
                    Err(format!(
                        "the app shows the page \"{}\", not \"{want}\"",
                        snap.page
                    ))
                }
            })
        }
        "expectCount" => {
            let prefix = step
                .text_of("prefix")
                .ok_or("expectCount needs {prefix, count}")?;
            let want = step
                .arg
                .get("count")
                .and_then(|c| c.as_u64())
                .ok_or("expectCount needs {prefix, count}")? as usize;
            poll(3.0, || {
                let snap = sess.client.snapshot()?;
                let n = snap.ids.iter().filter(|e| e.id.starts_with(prefix)).count();
                if n == want {
                    Ok(())
                } else {
                    Err(format!("{n} ids start with {prefix}, not {want}"))
                }
            })
        }
        // No two elements on the screen share an id (a press on the id would reach only one of them).
        "expectUniqueIds" => poll(3.0, || {
            let snap = sess.client.snapshot()?;
            if snap.duplicates.is_empty() {
                Ok(())
            } else {
                Err(format!(
                    "two elements share an id: {}",
                    snap.duplicates.join(", ")
                ))
            }
        }),
        "pictures" => pictures(o, step),
        // `{"screenshot": "/tmp/shots/name.png"}`: the whole X screen as it is now (`import -window root`, ImageMagick), for a person
        // to look at; a run with no display or no ImageMagick says so and goes on.
        "screenshot" => {
            let path = step.arg.as_str().unwrap_or("screenshot.png");
            std::thread::sleep(Duration::from_millis(400));
            // `CASTLE_XRUN_SCREENSHOT=<program>`: that program takes the picture (called with the path), e.g. the Mac's window capture
            // with its corners and shadow (Scripts/shots/mac-window-shot.sh) for the README and website pictures.
            if let Ok(program) = std::env::var("CASTLE_XRUN_SCREENSHOT") {
                match Command::new(&program).arg(path).status() {
                    Ok(s) if s.success() => {}
                    other => eprintln!("castle_xrun: no screenshot {path} ({program}): {other:?}"),
                }
                return Ok(());
            }
            let mut import = Command::new("import");
            if let Some(d) = &sess.display {
                import.env("DISPLAY", d);
            }
            match import.args(["-window", "root", path]).status() {
                Ok(s) if s.success() => {}
                other => eprintln!("castle_xrun: no screenshot {path}: {other:?}"),
            }
            Ok(())
        }
        // `{"killDockerd": "default"}` (a live run only): that machine's fake dockerd dies, as when Docker stops answering inside it.
        "killDockerd" => {
            let machine = step.arg.as_str().unwrap_or("default");
            match &sess._live {
                Some(live) => live.kill_dockerd(machine),
                None => Err("killDockerd needs a launch with \"backend\": \"live\"".into()),
            }
        }
        "quit" => {
            sess.client.request("quit").ok();
            Ok(())
        }
        other => Err(format!("The step {other} is not done by this runner")),
    }
}

/// `{"pictures": {"out": "tmp/snaps-flow", "world": "busy-20"}}`: the picture tool draws every page, light and dark.
fn pictures(o: &Options, step: &Step) -> Result<(), String> {
    let render = o
        .render_bin
        .clone()
        .unwrap_or_else(|| o.bin.with_file_name("castle_render"));
    if !render.exists() {
        return Err(format!("The picture tool is not built at {} (cargo build -p castle_render --features pictures)", render.display()));
    }
    let out = step.text_of("out").unwrap_or("tmp/snaps-flow");
    let world = step.text_of("world").unwrap_or("busy-20");
    let status = Command::new(&render)
        .args([
            "--page",
            "all",
            "--world",
            world,
            "--appearance",
            "both",
            "--size",
            "1280x800",
            "--scale",
            "1",
            "--out",
            out,
        ])
        .status()
        .map_err(|e| format!("The picture tool did not start: {e}"))?;
    if !status.success() {
        return Err(format!("The picture tool failed ({status})"));
    }
    for page in [
        "containers",
        "images",
        "volumes",
        "networks",
        "pods",
        "services",
        "machines",
        "connections",
        "monitor",
        "commands",
        "settings",
        "about",
        "first_run",
    ] {
        for look in ["light", "dark"] {
            let file = Path::new(out)
                .join(page)
                .join(format!("{world}-{look}-1280x800.png"));
            if !file.exists() {
                return Err(format!("The picture {} is missing", file.display()));
            }
        }
    }
    Ok(())
}

pub fn run(s: &Scenario, o: &Options) -> Result<Report, String> {
    let launch = s
        .steps
        .iter()
        .find(|st| st.kind == "launch")
        .map(|st| st.arg.clone())
        .unwrap_or_default();
    let needs_app = s
        .steps
        .iter()
        .any(|st| st.kind != "pictures" && st.kind != "note");
    let mut session = if needs_app {
        Some(start(s, o, &launch).map_err(|e| format!("{}: {e}", s.name))?)
    } else {
        None
    };
    let driver = session.as_ref().map(|x| x.driver.name()).unwrap_or("none");
    for (i, step) in s.steps.iter().enumerate() {
        let result = match session.as_mut() {
            Some(sess) => do_step(sess, o, step),
            None => pictures(o, step),
        };
        result.map_err(|e| {
            format!(
                "{}: step {} ({}) failed: {e}",
                s.name,
                i + 1,
                step.describe()
            )
        })?;
    }
    Ok(Report {
        name: s.name.clone(),
        driver,
        steps: s.steps.len(),
    })
}
