// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! A key and its modifiers, and how it is drawn and matched on each system. Mac twin: `Commands/KeyChord.swift`.
//!
//! A chord is written once, in the Mac's terms (⌃ control, ⌥ option, ⇧ shift, ⌘ command). On macOS it is drawn with the glyphs
//! (`⇧⌘B`); on Windows and Linux ⌘ means the platform's secondary key, Ctrl, and it is drawn as words (`Ctrl+Shift+B`, P16). The
//! *secondary* modifier is the one that opens commands: ⌘ on macOS, Ctrl elsewhere. Matching a GPUI keystroke goes through the same
//! mapping, so a chord never needs the Super key (the bug of `shell.rs` and `composer/input.rs`, KIT-GAP 5).

use gpui::Keystroke;

/// The system the chords are drawn and matched for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
    Linux,
}

impl Platform {
    /// The platform the app runs on. `CASTLE_PLATFORM=linux|mac|windows` makes a picture or a test draw another platform's layout and key
    /// names (the Linux window on a Mac that renders the pictures); the app itself never sets it.
    pub fn current() -> Platform {
        match std::env::var("CASTLE_PLATFORM").as_deref() {
            Ok("linux") => return Platform::Linux,
            Ok("mac") => return Platform::Mac,
            Ok("windows") => return Platform::Windows,
            _ => {}
        }
        if std::env::consts::OS == "macos" {
            Platform::Mac
        } else if std::env::consts::OS == "windows" {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }

    pub const fn is_mac(self) -> bool {
        matches!(self, Platform::Mac)
    }
}

/// The glyphs of the four Mac modifiers.
pub const MAC_GLYPHS: &str = "⌃⌥⇧⌘";

/// The four modifiers of the Mac's terms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mods {
    pub control: bool,
    pub option: bool,
    pub shift: bool,
    pub command: bool,
}

impl Mods {
    pub const NONE: Mods = Mods {
        control: false,
        option: false,
        shift: false,
        command: false,
    };
    pub const CMD: Mods = Mods {
        command: true,
        ..Mods::NONE
    };
    pub const SHIFT_CMD: Mods = Mods {
        command: true,
        shift: true,
        ..Mods::NONE
    };
    pub const OPT_CMD: Mods = Mods {
        command: true,
        option: true,
        ..Mods::NONE
    };
    pub const CTRL_CMD: Mods = Mods {
        command: true,
        control: true,
        ..Mods::NONE
    };
    pub const SHIFT: Mods = Mods {
        shift: true,
        ..Mods::NONE
    };
    pub const CTRL: Mods = Mods {
        control: true,
        ..Mods::NONE
    };
    pub const CTRL_SHIFT: Mods = Mods {
        control: true,
        shift: true,
        ..Mods::NONE
    };
}

/// What a chord is on a system: the three words that Windows and Linux have, plus shift.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NativeMods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// macOS ⌘ or the Windows/Linux Super key (never used by a chord of ours elsewhere).
    pub meta: bool,
}

/// One chord: a key name in GPUI's spelling (`"n"`, `"tab"`, `"enter"`, `"escape"`, `"backspace"`, `"space"`, `"f6"`, `"up"`, `"["`,
/// `"+"`) and the Mac modifiers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KeyChord {
    pub key: String,
    pub mods: Mods,
}

impl KeyChord {
    /// A chord in the Mac's glyphs (`⌥⇧⌘F`, `⌘[`, `⌥↓`, `⌃\``, `⌥⌘⌫`) as the kit's chord.
    pub fn from_mac_glyphs(text: &str) -> Option<KeyChord> {
        let mut mods = Mods::NONE;
        let mut rest = text;
        loop {
            let mut chars = rest.chars();
            match chars.next() {
                Some('⌃') => mods.control = true,
                Some('⌥') => mods.option = true,
                Some('⇧') => mods.shift = true,
                Some('⌘') => mods.command = true,
                _ => break,
            }
            rest = chars.as_str();
        }
        let key = match rest {
            "" => return None,
            "⌫" => "backspace",
            "↑" => "up",
            "↓" => "down",
            "←" => "left",
            "→" => "right",
            "↩" => "enter",
            "⇥" => "tab",
            "⎋" => "escape",
            other => other,
        };
        Some(KeyChord::new(key, mods))
    }

    pub fn new(key: &str, mods: Mods) -> Self {
        Self {
            key: key.to_lowercase(),
            mods,
        }
    }

    /// ⌘ with the key (the Mac default of `KeyChord.init`).
    pub fn cmd(key: &str) -> Self {
        Self::new(key, Mods::CMD)
    }

    pub fn plain(key: &str) -> Self {
        Self::new(key, Mods::NONE)
    }

    pub fn shift(mut self) -> Self {
        self.mods.shift = true;
        self
    }

    pub fn option(mut self) -> Self {
        self.mods.option = true;
        self
    }

    pub fn control(mut self) -> Self {
        self.mods.control = true;
        self
    }

    /// ⌘ or ⌃ is held (a chord without one would take typing away from a text field).
    pub fn has_command_or_control(&self) -> bool {
        self.mods.command || self.mods.control
    }

    /// A letter, a number or a symbol: a key that types text, so it needs ⌘ or ⌃ to be a shortcut.
    pub fn is_printable(&self) -> bool {
        let mut chars = self.key.chars();
        matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_control() && c != ' ')
    }

    /// The modifiers as the system has them. ⌘ is the secondary key (Ctrl off the Mac); the Mac's ⌃ is Ctrl too when ⌘ is not held
    /// (so `⌃Tab` is `Ctrl+Tab`), and a chord that has both ⌃ and ⌘ collapses to Ctrl: give it its own chord for Windows and Linux
    /// ([`crate::command::CommandSpec::other`]).
    ///
    /// Off the Mac, ⌥⌘ becomes Alt+Shift, never Ctrl+Alt: Windows reports AltGr as Ctrl+Alt, so a Ctrl+Alt letter or digit would type a
    /// character on German, Polish, French and Nordic layouts or steal it from the message box (and Microsoft's guidance is never to use
    /// it). A chord that already has ⇧ keeps Ctrl+Alt+Shift (the table has none; a test says so).
    pub fn native(&self, platform: Platform) -> NativeMods {
        let m = self.mods;
        if platform.is_mac() {
            NativeMods {
                ctrl: m.control,
                alt: m.option,
                shift: m.shift,
                meta: m.command,
            }
        } else if m.command && m.option && !m.shift && !m.control {
            NativeMods {
                ctrl: false,
                alt: true,
                shift: true,
                meta: false,
            }
        } else {
            NativeMods {
                ctrl: m.command || m.control,
                alt: m.option,
                shift: m.shift,
                meta: false,
            }
        }
    }

    /// The chord as a menu or a hint draws it. Mac: `⌃⌥⇧⌘` then the key (`⇧⌘B`, `⌘[`, `⌃⇥`). Windows and Linux: words joined by `+`,
    /// `Ctrl+Alt+Shift+Key` (`Ctrl+Shift+B`, `Ctrl+Tab`).
    pub fn display(&self, platform: Platform) -> String {
        if platform.is_mac() {
            let mut out = String::new();
            let m = self.mods;
            for (on, glyph) in [
                (m.control, "⌃"),
                (m.option, "⌥"),
                (m.shift, "⇧"),
                (m.command, "⌘"),
            ] {
                if on {
                    out.push_str(glyph);
                }
            }
            out.push_str(&self.key_glyph());
            out
        } else {
            let n = self.native(platform);
            let mut parts: Vec<String> = Vec::new();
            for (on, word) in [(n.ctrl, "Ctrl"), (n.alt, "Alt"), (n.shift, "Shift")] {
                if on {
                    parts.push(word.to_string());
                }
            }
            parts.push(self.key_text());
            parts.join("+")
        }
    }

    /// The chord as GPUI writes a key binding or a simulated keystroke (`cmd-alt-y`, `alt-shift-y`, `ctrl-tab`), for `platform`.
    /// Off the Mac ⌥⌘ is Alt+Shift, never Ctrl+Alt (AltGr).
    pub fn binding(&self, platform: Platform) -> String {
        let n = self.native(platform);
        let mut out = String::new();
        for (on, word) in [
            (n.ctrl, "ctrl-"),
            (n.alt, "alt-"),
            (n.shift, "shift-"),
            (n.meta, "cmd-"),
        ] {
            if on {
                out.push_str(word);
            }
        }
        out.push_str(&self.key);
        out
    }

    /// [`binding`](Self::binding) for the system this runs on, as the `&'static str` that `KeyBinding::new` takes. Each distinct text is
    /// kept once for the life of the app (a dozen short strings, bound at start-up).
    pub fn binding_text(&self) -> &'static str {
        static KEPT: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
        let text = self.binding(Platform::current());
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(found) = kept.iter().find(|k| **k == text) {
            return found;
        }
        let leaked: &'static str = Box::leak(text.into_boxed_str());
        kept.push(leaked);
        leaked
    }

    /// `display` for the system this runs on.
    pub fn text(&self) -> String {
        self.display(Platform::current())
    }

    fn key_glyph(&self) -> String {
        match self.key.as_str() {
            "tab" => "⇥".into(),
            "enter" => "↩".into(),
            "backspace" | "delete" => "⌫".into(),
            "escape" => "⎋".into(),
            "space" => "Space".into(),
            "up" => "↑".into(),
            "down" => "↓".into(),
            "left" => "←".into(),
            "right" => "→".into(),
            other => upper(other),
        }
    }

    fn key_text(&self) -> String {
        match self.key.as_str() {
            "tab" => "Tab".into(),
            "enter" => "Enter".into(),
            "backspace" => "Backspace".into(),
            "delete" => "Delete".into(),
            "escape" => "Esc".into(),
            "space" => "Space".into(),
            "up" => "Up".into(),
            "down" => "Down".into(),
            "left" => "Left".into(),
            "right" => "Right".into(),
            other => upper(other),
        }
    }

    /// Whether a GPUI keystroke is this chord on `platform`. The Super key (Windows and Linux) never matches.
    pub fn matches(&self, keystroke: &Keystroke, platform: Platform) -> bool {
        let Some(got) = Self::native_of(keystroke, platform) else {
            return false;
        };
        got == self.canonical(platform)
    }

    /// The chord in the one form a keystroke is compared in (see [`canonical`]).
    pub fn canonical(&self, platform: Platform) -> (NativeMods, String) {
        canonical(self.native(platform), &self.key, platform)
    }

    /// The native modifiers and the normalised key of a keystroke; `None` when it holds the Super key off the Mac.
    pub fn native_of(keystroke: &Keystroke, platform: Platform) -> Option<(NativeMods, String)> {
        let m = keystroke.modifiers;
        if !platform.is_mac() && m.platform {
            return None;
        }
        let native = NativeMods {
            ctrl: m.control,
            alt: m.alt,
            shift: m.shift,
            meta: platform.is_mac() && m.platform,
        };
        Some(canonical(native, &keystroke.key.to_lowercase(), platform))
    }
}

/// The US key under a shifted symbol: GPUI on Windows and Linux reports Shift+`[` as `{` and Shift+1 as `!`, with the Shift dropped
/// (`gpui-pre-linux platform.rs:1494-1572`), so a chord written as Shift + `[` has to be found under the symbol too.
pub fn unshifted_symbol(key: &str) -> Option<&'static str> {
    Some(match key {
        "!" => "1",
        "@" => "2",
        "#" => "3",
        "$" => "4",
        "%" => "5",
        "^" => "6",
        "&" => "7",
        "*" => "8",
        "(" => "9",
        ")" => "0",
        "{" => "[",
        "}" => "]",
        "_" => "-",
        "<" => ",",
        ">" => ".",
        "?" => "/",
        ":" => ";",
        "\"" => "'",
        "|" => "\\",
        "~" => "`",
        _ => return None,
    })
}

/// One form for a chord or a keystroke, so the two compare equal however a system spells them: `+` is Shift and `=`; off the Mac a
/// shifted symbol is its US key plus Shift (`{` is Shift and `[`).
pub fn canonical(mut native: NativeMods, key: &str, platform: Platform) -> (NativeMods, String) {
    let mut key = key.to_string();
    if key == "+" {
        key = "=".into();
        native.shift = true;
    } else if !platform.is_mac() {
        if let Some(base) = unshifted_symbol(&key) {
            key = base.into();
            native.shift = true;
        }
    }
    (native, key)
}

fn upper(s: &str) -> String {
    if s.chars().count() == 1 {
        s.to_uppercase()
    } else {
        // "f6" is "F6".
        let mut c = s.chars();
        c.next()
            .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
            .unwrap_or_default()
    }
}

/// Ctrl, Alt or the system key is held: the key is a command, not typing (a menu closes on it, a field leaves it alone). Not a chord
/// match: a chord is always matched with [`KeyChord::matches`].
pub fn command_like(m: &gpui::Modifiers) -> bool {
    m.platform || m.control || m.alt
}

/// A key that types text with Ctrl and Alt held: AltGr on Windows arrives as Ctrl+Alt (`@`, `€`, `{` on German, Polish, French and
/// Nordic layouts). Not off Windows: on Linux and the Mac Alt (Option) typing arrives without Ctrl, and Ctrl+Alt+letter is a command.
/// `key_char` is what the key typed, if anything (WD-M6).
pub fn is_alt_gr_text(m: &gpui::Modifiers, key_char: Option<&str>) -> bool {
    (std::env::consts::OS == "windows")
        && m.control
        && m.alt
        && !m.platform
        && key_char.is_some_and(|t| !t.is_empty() && !t.chars().all(char::is_control))
}

/// No modifier but Shift: the key types or moves, it is not a command.
pub fn is_plain(m: &gpui::Modifiers) -> bool {
    !command_like(m) && !m.function
}

/// `secondary` for GPUI: a keystroke with ⌘ on macOS, Ctrl elsewhere (and nothing else but `shift` and `alt` as given).
pub fn has_secondary(keystroke: &Keystroke) -> bool {
    secondary_held(&keystroke.modifiers)
}

/// The secondary key is held (⌘ on the Mac, Ctrl elsewhere), as for a click: Cmd-click, Ctrl-click.
pub fn secondary_held(m: &gpui::Modifiers) -> bool {
    if std::env::consts::OS == "macos" {
        m.platform
    } else {
        m.control && !m.platform
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ks(s: &'static str) -> Keystroke {
        Keystroke::parse(s).unwrap()
    }

    #[test]
    fn command_like_and_plain_are_each_others_opposite_except_shift() {
        let m = |s: &'static str| Keystroke::parse(s).unwrap().modifiers;
        assert!(is_plain(&m("a")) && is_plain(&m("shift-a")) && !command_like(&m("shift-a")));
        for k in ["ctrl-a", "alt-a", "cmd-a", "super-a"] {
            assert!(command_like(&m(k)) && !is_plain(&m(k)), "{k}");
        }
    }

    #[test]
    fn the_mac_draws_glyphs_in_the_menu_order() {
        let mac = Platform::Mac;
        assert_eq!(KeyChord::new("b", Mods::SHIFT_CMD).display(mac), "⇧⌘B");
        assert_eq!(KeyChord::new("s", Mods::CTRL_CMD).display(mac), "⌃⌘S");
        assert_eq!(KeyChord::new("o", Mods::OPT_CMD).display(mac), "⌥⌘O");
        assert_eq!(KeyChord::new("[", Mods::SHIFT_CMD).display(mac), "⇧⌘[");
        assert_eq!(KeyChord::new("tab", Mods::CTRL).display(mac), "⌃⇥");
        assert_eq!(KeyChord::plain("f6").display(mac), "F6");
        assert_eq!(KeyChord::new("f6", Mods::SHIFT).display(mac), "⇧F6");
        assert_eq!(
            KeyChord::new(
                "backspace",
                Mods {
                    option: true,
                    command: true,
                    ..Mods::NONE
                }
            )
            .display(mac),
            "⌥⌘⌫"
        );
        assert_eq!(KeyChord::plain("escape").display(mac), "⎋");
        assert_eq!(KeyChord::plain("enter").display(mac), "↩");
        assert_eq!(KeyChord::plain("space").display(mac), "Space");
    }

    #[test]
    fn a_binding_never_uses_ctrl_alt_off_the_mac() {
        let c = KeyChord::new("y", Mods::OPT_CMD);
        assert_eq!(c.binding(Platform::Mac), "alt-cmd-y");
        for p in [Platform::Windows, Platform::Linux] {
            assert_eq!(c.binding(p), "alt-shift-y");
        }
        assert_eq!(
            KeyChord::new("c", Mods::SHIFT_CMD).binding(Platform::Linux),
            "ctrl-shift-c"
        );
        assert_eq!(
            KeyChord::new("c", Mods::SHIFT_CMD).binding(Platform::Mac),
            "shift-cmd-c"
        );
        assert_eq!(
            KeyChord::new("tab", Mods::CTRL).binding(Platform::Mac),
            "ctrl-tab"
        );
    }

    #[test]
    fn windows_and_linux_draw_words() {
        for p in [Platform::Windows, Platform::Linux] {
            assert_eq!(
                KeyChord::new("k", Mods::SHIFT_CMD).display(p),
                "Ctrl+Shift+K"
            );
            assert_eq!(KeyChord::cmd("n").display(p), "Ctrl+N");
            assert_eq!(KeyChord::new("i", Mods::OPT_CMD).display(p), "Alt+Shift+I");
            assert_eq!(
                KeyChord::new("tab", Mods::CTRL_SHIFT).display(p),
                "Ctrl+Shift+Tab"
            );
            assert_eq!(KeyChord::plain("f6").display(p), "F6");
            assert_eq!(KeyChord::plain("escape").display(p), "Esc");
            assert_eq!(KeyChord::cmd(",").display(p), "Ctrl+,");
        }
    }

    #[test]
    fn a_keystroke_matches_on_the_secondary_key_of_each_system() {
        assert!(KeyChord::cmd("n").matches(&ks("cmd-n"), Platform::Mac));
        assert!(!KeyChord::cmd("n").matches(&ks("ctrl-n"), Platform::Mac));
        assert!(KeyChord::cmd("n").matches(&ks("ctrl-n"), Platform::Linux));
        assert!(KeyChord::cmd("n").matches(&ks("ctrl-n"), Platform::Windows));
        // The Super key must never be part of a match off the Mac: it was the bug.
        assert!(!KeyChord::cmd("n").matches(&ks("super-n"), Platform::Linux));
        assert!(!KeyChord::cmd("n").matches(&ks("ctrl-super-n"), Platform::Linux));
        assert!(KeyChord::new("s", Mods::SHIFT_CMD).matches(&ks("ctrl-shift-s"), Platform::Linux));
        assert!(!KeyChord::new("s", Mods::SHIFT_CMD).matches(&ks("ctrl-s"), Platform::Linux));
        assert!(KeyChord::new("tab", Mods::CTRL).matches(&ks("ctrl-tab"), Platform::Mac));
        assert!(KeyChord::plain("f6").matches(&ks("f6"), Platform::Linux));
    }

    #[test]
    fn plus_is_shift_equals() {
        assert!(KeyChord::cmd("+").matches(&ks("cmd-shift-="), Platform::Mac));
        assert!(KeyChord::cmd("-").matches(&ks("ctrl--"), Platform::Linux));
    }

    /// The keystroke GPUI really gives off the Mac: a shifted symbol arrives as the symbol, without Shift (H1 of the first review).
    fn real(key: &str, ctrl: bool, alt: bool, shift: bool) -> Keystroke {
        Keystroke {
            modifiers: gpui::Modifiers {
                control: ctrl,
                alt,
                shift,
                platform: false,
                function: false,
            },
            key: key.into(),
            key_char: None,
        }
    }

    #[test]
    fn shifted_symbols_match_on_windows_and_linux() {
        for p in [Platform::Linux, Platform::Windows] {
            // Ctrl+Shift+] and Ctrl+Shift+[ (next and previous tab) arrive as `}` and `{`.
            assert!(KeyChord::new("]", Mods::SHIFT_CMD).matches(&real("}", true, false, false), p));
            assert!(KeyChord::new("[", Mods::SHIFT_CMD).matches(&real("{", true, false, false), p));
            assert!(
                KeyChord::new("[", Mods::SHIFT_CMD).matches(&real("{", true, false, true), p),
                "with the Shift kept it still matches"
            );
            // Shift+1..3 arrive as `!`, `@`, `#`.
            assert!(KeyChord::new("1", Mods::CTRL_SHIFT).matches(&real("!", true, false, false), p));
            assert!(KeyChord::new("3", Mods::CTRL_SHIFT).matches(&real("#", true, false, false), p));
            // Alt+Shift+1 (an inspector) arrives as `!` with Alt.
            assert!(KeyChord::new("1", Mods::OPT_CMD).matches(&real("!", false, true, false), p));
            // Plain Ctrl+[ must not match the shifted chord, nor the other way round.
            assert!(!KeyChord::new("[", Mods::SHIFT_CMD).matches(&real("[", true, false, false), p));
            assert!(!KeyChord::new("[", Mods::CMD).matches(&real("{", true, false, false), p));
            assert!(KeyChord::new("[", Mods::CMD).matches(&real("[", true, false, false), p));
            // Ctrl++ (bigger) arrives as `+` on Linux and as `=` with Shift on Windows; Ctrl+- stays itself.
            assert!(KeyChord::cmd("+").matches(&real("+", true, false, false), p));
            assert!(KeyChord::cmd("+").matches(&real("=", true, false, true), p));
            assert!(KeyChord::cmd("-").matches(&real("-", true, false, false), p));
            assert!(
                !KeyChord::cmd("-").matches(&real("_", true, false, false), p),
                "Ctrl+_ is Ctrl+Shift+-"
            );
        }
        // On the Mac the key keeps its own name.
        let mac = Keystroke {
            modifiers: gpui::Modifiers {
                platform: true,
                shift: true,
                ..Default::default()
            },
            key: "]".into(),
            key_char: None,
        };
        assert!(KeyChord::new("]", Mods::SHIFT_CMD).matches(&mac, Platform::Mac));
    }

    #[test]
    fn option_command_is_alt_shift_off_the_mac() {
        let n = KeyChord::new("s", Mods::OPT_CMD).native(Platform::Windows);
        assert_eq!(
            n,
            NativeMods {
                ctrl: false,
                alt: true,
                shift: true,
                meta: false
            }
        );
        assert_eq!(
            KeyChord::new("s", Mods::OPT_CMD).display(Platform::Linux),
            "Alt+Shift+S"
        );
        // The Mac keeps ⌥⌘.
        assert_eq!(
            KeyChord::new("s", Mods::OPT_CMD).display(Platform::Mac),
            "⌥⌘S"
        );
    }

    #[test]
    fn printable_keys_are_single_characters() {
        assert!(KeyChord::plain("a").is_printable());
        assert!(KeyChord::plain("+").is_printable());
        assert!(!KeyChord::plain("tab").is_printable());
        assert!(!KeyChord::plain("space").is_printable());
        assert!(!KeyChord::plain("f6").is_printable());
        assert!(KeyChord::cmd("a").has_command_or_control());
        assert!(!KeyChord::new("a", Mods::SHIFT).has_command_or_control());
    }
}
