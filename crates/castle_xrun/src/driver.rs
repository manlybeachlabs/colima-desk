// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! How a press and a key reach the app: the in-app channel, or real input on a private X display with `xdotool`.

use crate::client::Client;
use std::process::Command;

pub trait Driver {
    fn name(&self) -> &'static str;
    fn press(&mut self, client: &Client, id: &str) -> Result<(), String>;
    fn key(&mut self, client: &Client, chord: &str) -> Result<(), String>;
    /// Moves the pointer onto an element and leaves it there (a tooltip shows after its delay). Only real input can: the channel cannot.
    fn hover(&mut self, _client: &Client, id: &str) -> Result<(), String> {
        Err(format!(
            "hover {id}: this driver has no pointer; run the flow on the xdo driver (Linux with xdotool and Xvfb)"
        ))
    }
    /// Types text into whatever has the keyboard, as a person types it (each character with its text, so a field takes it).
    fn type_text(&mut self, client: &Client, text: &str) -> Result<(), String>;
}

/// The app sends the events into its own window (`press <id>`, `key <chord>` on its socket). No real input.
pub struct Channel;

impl Driver for Channel {
    fn name(&self) -> &'static str {
        "channel"
    }
    fn press(&mut self, client: &Client, id: &str) -> Result<(), String> {
        client.command(&format!("press {id}"))
    }
    fn key(&mut self, client: &Client, chord: &str) -> Result<(), String> {
        // The channel is GPUI's own parser, which reads ⌘ as the Super key: off the Mac say the chord as this system has it (as `xdo` does).
        let c = if std::env::consts::OS == "macos" {
            chord.to_string()
        } else {
            channel_chord(chord)
                .ok_or_else(|| format!("\"{chord}\" is not a key the runner knows"))?
        };
        client.command(&format!("key {c}"))
    }
    fn type_text(&mut self, client: &Client, text: &str) -> Result<(), String> {
        client.command(&format!("type {text}"))
    }
}

/// Real X events on the runner's own Xvfb display (`display`, like `:97`): never the person's display.
pub struct Xdo {
    pub display: String,
    /// The app's process id, to find its X window.
    pub pid: u32,
}

fn xdotool(display: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new("xdotool")
        .env("DISPLAY", display)
        .args(args)
        .output()
        .map_err(|e| format!("xdotool did not start ({e}); install xdotool and Xvfb to drive the app with real input"))?;
    if !out.status.success() {
        return Err(format!(
            "xdotool {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Splits `ctrl+1`, `ctrl-1`, `cmd+,` or `ctrl+-` into its modifiers and its key. A `+` or `-` at the very end, after a separator or alone,
/// is the key itself (`ctrl+-` is Ctrl and the minus key).
fn split_chord(lower: &str) -> (Vec<&str>, &str) {
    let is_sep = |c: char| c == '+' || c == '-';
    let n = lower.len();
    let (mods, key) = if n == 1 {
        ("", lower)
    } else if lower.ends_with(is_sep) && lower[..n - 1].ends_with(is_sep) {
        (&lower[..n - 2], &lower[n - 1..])
    } else {
        match lower.rsplit_once(is_sep) {
            Some((m, k)) => (m, k),
            None => ("", lower),
        }
    };
    (mods.split(is_sep).filter(|m| !m.is_empty()).collect(), key)
}

/// The keys both drivers know, as (the name GPUI gives it, the name X gives it, the other spellings a flow may use). The two drivers
/// share this one table, so a key a flow can press through the channel can be pressed with real input too, and the other way round.
const NAMED_KEYS: &[(&str, &str, &[&str])] = &[
    ("enter", "Return", &["return"]),
    ("escape", "Escape", &["esc"]),
    ("tab", "Tab", &[]),
    ("space", "space", &[]),
    ("backspace", "BackSpace", &[]),
    ("delete", "Delete", &["del"]),
    ("insert", "Insert", &["ins"]),
    ("up", "Up", &[]),
    ("down", "Down", &[]),
    ("left", "Left", &[]),
    ("right", "Right", &[]),
    ("home", "Home", &[]),
    ("end", "End", &[]),
    ("pageup", "Prior", &["pgup", "page_up", "prior"]),
    ("pagedown", "Next", &["pgdn", "page_down", "next"]),
    (",", "comma", &["comma"]),
    (".", "period", &["period"]),
    ("/", "slash", &["slash"]),
    ("-", "minus", &["minus"]),
    ("=", "equal", &["equal"]),
    (";", "semicolon", &["semicolon"]),
    ("'", "apostrophe", &["apostrophe"]),
    ("[", "bracketleft", &["bracketleft"]),
    ("]", "bracketright", &["bracketright"]),
    ("\\", "backslash", &["backslash"]),
    ("`", "grave", &["grave"]),
];

/// A chord of a scenario read once: the modifiers on this system (`ctrl`, `alt`, `shift`) and the key as GPUI and as X name it.
#[derive(Debug, PartialEq, Eq)]
struct Parsed {
    mods: Vec<&'static str>,
    gpui_key: String,
    x_key: String,
}

/// Reads `ctrl+1`, `ctrl-1`, `cmd+,`, `ctrl+cmd+2`, `delete` ... `None` for a key or a modifier it does not know. A scenario writes a chord
/// in the Mac's terms, and the app's own rules (`castle_kit::key_chord`) say what it is elsewhere: ⌘ is Ctrl, ⌃⌘ is Ctrl+Shift (the
/// connection chords, which are not Ctrl+n: that is a page) and ⌥⌘ is Alt+Shift (never Ctrl+Alt, which is AltGr on Windows).
fn parse_chord(chord: &str) -> Option<Parsed> {
    let lower = chord.to_ascii_lowercase();
    let (mods, key) = split_chord(&lower);
    let (mut control, mut command, mut alt, mut shift) = (false, false, false, false);
    for m in &mods {
        match *m {
            "cmd" => command = true,
            "ctrl" | "control" => control = true,
            "alt" | "opt" | "option" => alt = true,
            "shift" => shift = true,
            _ => return None,
        }
    }
    let (ctrl, alt, shift) = if command && control {
        (true, alt, true)
    } else if command && alt && !shift {
        (false, true, true)
    } else {
        (command || control, alt, shift)
    };
    let (gpui_key, x_key) = if let Some((g, x, _)) = NAMED_KEYS
        .iter()
        .find(|(g, x, others)| key == *g || key == x.to_ascii_lowercase() || others.contains(&key))
    {
        (g.to_string(), x.to_string())
    } else if key.len() == 1 && key.chars().all(|c| c.is_ascii_alphanumeric()) {
        (key.to_string(), key.to_string())
    } else {
        let n = key
            .strip_prefix('f')
            .and_then(|n| n.parse::<u8>().ok())
            .filter(|n| (1..=12).contains(n))?;
        (format!("f{n}"), format!("F{n}"))
    };
    let mut mods = Vec::new();
    for (on, name) in [(ctrl, "ctrl"), (alt, "alt"), (shift, "shift")] {
        if on {
            mods.push(name);
        }
    }
    Some(Parsed {
        mods,
        gpui_key,
        x_key,
    })
}

/// A chord as an `xdotool key` chord (`ctrl+shift+2`), `None` for a key it does not know.
pub fn xdo_chord(chord: &str) -> Option<String> {
    let p = parse_chord(chord)?;
    let mut parts = p.mods;
    parts.push(&p.x_key);
    Some(parts.join("+"))
}

/// A chord as the app's channel reads it (`ctrl-shift-2`: GPUI's spelling), the same chord [`xdo_chord`] gives, for a system where ⌘ is Ctrl.
pub fn channel_chord(chord: &str) -> Option<String> {
    let p = parse_chord(chord)?;
    let mut parts = p.mods;
    parts.push(&p.gpui_key);
    Some(parts.join("-"))
}

/// The screen position of a point of the window: the X window's origin plus the point times the scale.
pub fn screen_point(origin: (f64, f64), scale: f64, point: (f64, f64)) -> (i64, i64) {
    (
        (origin.0 + point.0 * scale).round() as i64,
        (origin.1 + point.1 * scale).round() as i64,
    )
}

impl Xdo {
    /// The X window the test socket follows: with several windows (one per connection and the Connection Manager), the one whose place
    /// and size the snapshot gives; else the newest.
    fn window(&self, snap: &crate::client::Snapshot) -> Result<(String, (f64, f64)), String> {
        let pid = self.pid.to_string();
        let ids = xdotool(&self.display, &["search", "--onlyvisible", "--pid", &pid])?;
        let mut found = Vec::new();
        for wid in ids.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let geometry = xdotool(&self.display, &["getwindowgeometry", "--shell", wid])?;
            let get = |k: &str| {
                geometry
                    .lines()
                    .find_map(|l| l.strip_prefix(k))
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0)
            };
            found.push((
                wid.to_string(),
                get("X="),
                get("Y="),
                get("WIDTH="),
                get("HEIGHT="),
            ));
        }
        let near = |a: f64, b: f64| (a - b).abs() <= 4.0;
        let s = snap.scale;
        let chosen = found
            .iter()
            .rev()
            .find(|(_, x, y, w, h)| {
                near(*x, snap.x * s)
                    && near(*y, snap.y * s)
                    && near(*w, snap.w * s)
                    && near(*h, snap.h * s)
            })
            .or_else(|| {
                found
                    .iter()
                    .rev()
                    .find(|(_, _, _, w, h)| near(*w, snap.w * s) && near(*h, snap.h * s))
            })
            .or(found.last())
            .ok_or("the app has no visible X window yet")?;
        Ok((chosen.0.clone(), (chosen.1, chosen.2)))
    }

    /// Gives the followed window the keyboard (there is no window manager on the private display to do it).
    fn focus(&self, client: &Client) {
        if let Ok(snap) = client.snapshot() {
            if let Ok((wid, _)) = self.window(&snap) {
                let _ = xdotool(&self.display, &["windowraise", &wid]);
                let _ = xdotool(&self.display, &["windowfocus", &wid]);
            }
        }
    }
}

impl Driver for Xdo {
    fn name(&self) -> &'static str {
        "xdo"
    }

    fn press(&mut self, client: &Client, id: &str) -> Result<(), String> {
        let snap = client.snapshot()?;
        let e = snap
            .find(id)
            .ok_or_else(|| format!("no element with the id {id} is on screen"))?;
        if !e.enabled {
            return Err(format!("the element {id} is on screen but disabled"));
        }
        // The windows may overlap (each opens centred): the followed one comes to the top first, so the click lands on it.
        let (wid, origin) = self.window(&snap)?;
        let _ = xdotool(&self.display, &["windowraise", &wid]);
        let (x, y) = screen_point(origin, snap.scale, e.centre());
        let (xs, ys) = (x.to_string(), y.to_string());
        xdotool(&self.display, &["mousemove", &xs, &ys, "click", "1"])?;
        Ok(())
    }

    fn hover(&mut self, client: &Client, id: &str) -> Result<(), String> {
        let snap = client.snapshot()?;
        let e = snap
            .find(id)
            .ok_or_else(|| format!("no element with the id {id} is on screen"))?;
        let (wid, origin) = self.window(&snap)?;
        let _ = xdotool(&self.display, &["windowraise", &wid]);
        // There is no window manager: a tooltip waits for an active window, so the window takes the focus first.
        self.focus(client);
        let (x, y) = screen_point(origin, snap.scale, e.centre());
        // Two moves, one pixel apart: a pointer that arrives and stops is not always a move the window saw.
        let (a, b) = ((x - 1).to_string(), (y - 1).to_string());
        xdotool(&self.display, &["mousemove", &a, &b])?;
        let (xs, ys) = (x.to_string(), y.to_string());
        xdotool(&self.display, &["mousemove", &xs, &ys])?;
        Ok(())
    }

    fn key(&mut self, client: &Client, chord: &str) -> Result<(), String> {
        let c =
            xdo_chord(chord).ok_or_else(|| format!("\"{chord}\" is not a key the runner knows"))?;
        self.focus(client);
        xdotool(&self.display, &["key", &c])?;
        Ok(())
    }

    fn type_text(&mut self, client: &Client, text: &str) -> Result<(), String> {
        self.focus(client);
        xdotool(&self.display, &["type", "--delay", "20", "--", text])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_become_xdotool_chords() {
        assert_eq!(xdo_chord("ctrl+1").as_deref(), Some("ctrl+1"));
        assert_eq!(xdo_chord("cmd-K").as_deref(), Some("ctrl+k"));
        assert_eq!(xdo_chord("shift+down").as_deref(), Some("shift+Down"));
        assert_eq!(xdo_chord("enter").as_deref(), Some("Return"));
        assert_eq!(xdo_chord("ctrl+F5").as_deref(), Some("ctrl+F5"));
        assert_eq!(xdo_chord("hyper+x"), None);
        assert_eq!(xdo_chord("pagefoo"), None);
    }

    #[test]
    fn every_key_a_flow_presses_is_known_to_both_drivers() {
        // The keys of the flows (and the ones next to them): the xdo driver once lacked `delete`.
        for (chord, xdo, channel) in [
            ("delete", "Delete", "delete"),
            ("del", "Delete", "delete"),
            ("insert", "Insert", "insert"),
            ("pageup", "Prior", "pageup"),
            ("pgdn", "Next", "pagedown"),
            ("home", "Home", "home"),
            ("end", "End", "end"),
            ("backspace", "BackSpace", "backspace"),
            ("ctrl+backspace", "ctrl+BackSpace", "ctrl-backspace"),
            ("shift+tab", "shift+Tab", "shift-tab"),
            ("esc", "Escape", "escape"),
            ("space", "space", "space"),
            ("f6", "F6", "f6"),
            ("ctrl+[", "ctrl+bracketleft", "ctrl-["),
            ("ctrl+;", "ctrl+semicolon", "ctrl-;"),
            ("e", "e", "e"),
        ] {
            assert_eq!(xdo_chord(chord).as_deref(), Some(xdo), "xdo {chord}");
            assert_eq!(
                channel_chord(chord).as_deref(),
                Some(channel),
                "channel {chord}"
            );
        }
        // The two drivers know the same set.
        for k in NAMED_KEYS {
            assert!(
                xdo_chord(k.0).is_some() && channel_chord(k.0).is_some(),
                "{}",
                k.0
            );
            assert!(xdo_chord(k.1).is_some(), "{}", k.1);
        }
        assert_eq!(channel_chord("pagefoo"), None);
        assert_eq!(channel_chord("hyper+x"), None);
    }

    #[test]
    fn the_mac_chords_of_a_flow_are_the_chords_of_this_system() {
        // The app's own rule (`castle_kit::key_chord`): ⌘ is Ctrl, ⌃⌘ is Ctrl+Shift, ⌥⌘ is Alt+Shift.
        assert_eq!(xdo_chord("cmd+3").as_deref(), Some("ctrl+3"));
        assert_eq!(xdo_chord("ctrl+cmd+2").as_deref(), Some("ctrl+shift+2"));
        assert_eq!(xdo_chord("cmd+ctrl+9").as_deref(), Some("ctrl+shift+9"));
        assert_eq!(xdo_chord("ctrl+shift+2").as_deref(), Some("ctrl+shift+2"));
        assert_eq!(xdo_chord("opt+cmd+f").as_deref(), Some("alt+shift+f"));
        assert_eq!(channel_chord("ctrl+cmd+2").as_deref(), Some("ctrl-shift-2"));
        assert_eq!(channel_chord("cmd+,").as_deref(), Some("ctrl-,"));
        assert_eq!(
            channel_chord("cmd+shift+o").as_deref(),
            Some("ctrl-shift-o")
        );
    }

    #[test]
    fn the_punctuation_chords_of_the_app_are_known() {
        // shell-main presses cmd+, (Settings); the others are the keys of the chords the pages and the sheets use.
        assert_eq!(xdo_chord("cmd+,").as_deref(), Some("ctrl+comma"));
        assert_eq!(xdo_chord("cmd+.").as_deref(), Some("ctrl+period"));
        assert_eq!(xdo_chord("cmd+/").as_deref(), Some("ctrl+slash"));
        assert_eq!(xdo_chord("cmd+-").as_deref(), Some("ctrl+minus"));
        assert_eq!(xdo_chord("ctrl+=").as_deref(), Some("ctrl+equal"));
        assert_eq!(
            xdo_chord("ctrl-shift-,").as_deref(),
            Some("ctrl+shift+comma")
        );
        assert_eq!(xdo_chord(",").as_deref(), Some("comma"));
        assert_eq!(xdo_chord("-").as_deref(), Some("minus"));
        assert_eq!(xdo_chord("shift+down").as_deref(), Some("shift+Down"));
        assert_eq!(xdo_chord("ctrl+"), None);
        assert_eq!(xdo_chord("pagefoo"), None);
    }

    #[test]
    fn a_point_of_the_window_lands_on_the_screen_by_origin_and_scale() {
        assert_eq!(screen_point((100.0, 50.0), 1.0, (10.5, 20.0)), (111, 70));
        assert_eq!(screen_point((0.0, 0.0), 2.0, (10.0, 20.0)), (20, 40));
    }
}
