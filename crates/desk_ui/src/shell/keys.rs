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
    /// Open the Connection Manager (ia-S10, ia-S39): ⇧⌘1 and ⇧⌘K (Ctrl+Shift+1 and Ctrl+Shift+K elsewhere), and the switcher's old
    /// ⌘⇧O (Ctrl+Shift+O).
    OpenManager,
}

/// The chords that open the Connection Manager: "Connection Manager" ⇧⌘1, "Open Connection…" ⇧⌘K, and ⌘⇧O kept from the switcher.
pub fn manager_chords() -> [KeyChord; 3] {
    [
        KeyChord::cmd("1").shift(),
        KeyChord::cmd("k").shift(),
        KeyChord::cmd("o").shift(),
    ]
}

/// A chord as this system writes it for a tooltip ("Ctrl+B"; "⌘B" on the Mac).
pub fn chord_text(chord: &KeyChord) -> String {
    chord.display(Platform::current())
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
    for chord in manager_chords() {
        list.push((chord, Command::OpenManager));
    }
    list
}

pub fn command_for(keystroke: &Keystroke, platform: Platform) -> Option<Command> {
    all(platform)
        .into_iter()
        .find(|(chord, _)| chord.matches(keystroke, platform))
        .map(|(_, c)| c)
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
