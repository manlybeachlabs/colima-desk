// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The window's shortcuts (shell-S61): Ctrl+1 to Ctrl+9 and Ctrl+0 show the pages, Ctrl+, shows Settings, and one chord folds the
//! sidebar. On the Mac the secondary key is ⌘; the chords are written once in Mac terms and `KeyChord` maps them (KIT-GAP shortcut
//! rules: never the Super key, never Ctrl+Alt, nothing a Linux desktop keeps for itself such as Alt+Tab, Ctrl+Alt+T or Super+letters).
//!
//! The sidebar chord is ⌃⌘S on the Mac (as macOS and OrbStack); that collapses to Ctrl+S off the Mac, which is Save in every
//! editor, so Linux and Windows take Ctrl+B (VS Code's sidebar chord).

use castle_kit::key_chord::{KeyChord, Mods, Platform};
use desk_state::shell::ShellPage;
use gpui::Keystroke;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Page(ShellPage),
    ToggleSidebar,
    /// Open in New Window (⌘I in Swift).
    OpenInNewWindow,
    /// An item of the Help menu (Colima Desk Help is ⌘?).
    Help(desk_state::help::HelpItem),
    /// File > Migrate from Docker Desktop… (the Mac's menu; no chord).
    MigrateFromDockerDesktop,
    /// Open the connection switcher (⌘⇧O; Ctrl+Shift+O elsewhere), shell-S77.
    OpenSwitcher,
    /// Choose the n-th connection of the switcher's list, 1 to 9 (⌃⌘n; Ctrl+Shift+n elsewhere), shell-S78.
    Host(u8),
}

/// The chord that opens the switcher: ⌘⇧O on the Mac, Ctrl+Shift+O elsewhere (Tower's Open Quickly, Xcode's).
pub fn switcher_chord() -> KeyChord {
    KeyChord::cmd("o").shift()
}

/// The chord of the n-th connection: ⌃⌘n on the Mac, Ctrl+Shift+n elsewhere. Not ⌘n or Ctrl+n, which are the pages, and not ⌘⇧n, which
/// are the Mac's screenshots. It is matched on the digit with Shift held, or the US symbol on that key (`!` for 1): `KeyChord::matches`
/// reads a shifted US symbol as its key plus Shift, so a US and an AZERTY layout both reach it.
pub fn host_chord(n: u8, platform: Platform) -> KeyChord {
    let key = n.to_string();
    if platform.is_mac() {
        KeyChord::new(&key, Mods::CTRL_CMD)
    } else {
        KeyChord::new(&key, Mods::CTRL_SHIFT)
    }
}

pub fn sidebar_chord(platform: Platform) -> KeyChord {
    if platform.is_mac() {
        KeyChord::new("s", Mods::CTRL_CMD)
    } else {
        KeyChord::cmd("b")
    }
}

pub fn settings_chord() -> KeyChord {
    KeyChord::cmd(",")
}

/// The chord that shows a page, `None` for a page without a key (About, first run).
pub fn page_chord(page: ShellPage) -> Option<KeyChord> {
    if page == ShellPage::Settings {
        return Some(settings_chord());
    }
    let at = ShellPage::NUMBERED.iter().position(|p| *p == page)?;
    let digit = if at == 9 { 0 } else { at + 1 };
    Some(KeyChord::cmd(&digit.to_string()))
}

/// Every chord of the window with what it does.
pub fn all(platform: Platform) -> Vec<(KeyChord, Command)> {
    let mut list: Vec<_> = ShellPage::NUMBERED
        .into_iter()
        .chain([ShellPage::Settings])
        .filter_map(|p| page_chord(p).map(|c| (c, Command::Page(p))))
        .collect();
    list.push((sidebar_chord(platform), Command::ToggleSidebar));
    list.push((KeyChord::cmd("i"), Command::OpenInNewWindow));
    list.push((switcher_chord(), Command::OpenSwitcher));
    for n in 1..=9u8 {
        list.push((host_chord(n, platform), Command::Host(n)));
    }
    list
}

pub fn command_for(keystroke: &Keystroke, platform: Platform) -> Option<Command> {
    all(platform)
        .into_iter()
        .find(|(chord, _)| chord.matches(keystroke, platform))
        .map(|(_, c)| c)
        .or_else(|| host_by_layout_symbol(keystroke, platform))
}

/// What Shift+digit types on the common layouts other than the US one, for the symbols that no other chord of the window uses: GPUI
/// reports the typed symbol as the key and drops the Shift (`third_party/gpui-pre`'s Linux `keystroke_from_xkb`; it exposes no physical
/// key code), so Ctrl+Shift+2 on a UK, German, Spanish or Nordic keyboard arrives as Ctrl and `"`, and on a UK one Ctrl+Shift+3 as Ctrl
/// and `£`. The US symbols (`!` for 1 …) are read by [`KeyChord::matches`]. A layout where Shift+digit types a digit (AZERTY) cannot be told
/// from Ctrl+digit, the page: it has no direct host chords, the switcher's popover and Ctrl+Shift+O stay.
const LAYOUT_SHIFTED_DIGITS: [(&str, u8); 4] = [("\"", 2), ("£", 3), ("§", 3), ("¤", 4)];

fn host_by_layout_symbol(keystroke: &Keystroke, platform: Platform) -> Option<Command> {
    let m = keystroke.modifiers;
    if platform.is_mac() || !m.control || m.alt || m.platform {
        return None;
    }
    LAYOUT_SHIFTED_DIGITS
        .iter()
        .find(|(symbol, _)| keystroke.key == *symbol)
        .map(|(_, n)| Command::Host(*n))
}

/// Linux keys a desktop keeps for itself; no chord of the window may be one of them.
pub fn reserved_on_linux(chord: &KeyChord) -> bool {
    let n = chord.native(Platform::Linux);
    let key = chord.key.as_str();
    n.meta
        || (n.alt && key == "tab")
        || (n.ctrl && n.alt)
        || (n.ctrl && n.alt && key == "t")
        || (n.alt && key == "f4")
        || (n.ctrl && key == "q")
        || (n.ctrl && n.alt && key == "delete")
}
