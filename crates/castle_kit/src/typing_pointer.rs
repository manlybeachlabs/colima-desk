// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Hide the pointer while typing (RUI-POLISH-B, L7; Sonora GPUI fork `83aa544`, Apache-2.0, see NOTICE). On the Mac the system hides
//! the pointer once a key is typed and shows it on the first mouse move. GPUI's own rule hides it for every key that makes a character
//! anywhere in the window and for every key binding that runs an action (Ctrl+K too), so [`install`] turns that off and
//! [`hide_while_typing`] hides it on the keys that really type into a text field: a character, Backspace, Delete, Enter. Modifier keys
//! alone and chords (Ctrl, Alt or the platform key held) leave it. The platform shows it again on the first mouse move and when the
//! window loses focus (Windows `events.rs` `handle_activate_msg`; `gpui` test platform the same).

use gpui::{App, CursorHideMode, InteractiveElement, Keystroke};

/// Turns GPUI's own hide rule off; the kit hides the pointer itself, in text fields only. Call once when the app starts.
pub fn install(cx: &mut App) {
    cx.set_cursor_hide_mode(CursorHideMode::Never);
}

/// Does this keystroke, typed in a text field, hide the pointer?
pub fn hides_pointer(k: &Keystroke) -> bool {
    // Shift alone is still typing; Ctrl, Alt or the platform key make a chord (AltGr arrives as Ctrl+Alt on Windows, and does not hide).
    if !crate::key_chord::is_plain(&k.modifiers) {
        return false;
    }
    let modifier_key = matches!(
        k.key.as_str(),
        "shift" | "control" | "alt" | "platform" | "function" | "capslock"
    );
    if modifier_key {
        return false;
    }
    let types_text = k
        .key_char
        .as_deref()
        .is_some_and(|c| !c.is_empty() && !c.chars().any(char::is_control));
    types_text || matches!(k.key.as_str(), "backspace" | "delete" | "enter")
}

/// `el` hides the pointer when a typing key reaches it (put it on the field, the keys of its editor bubble through it).
pub fn hide_while_typing<E: InteractiveElement>(el: E) -> E {
    el.capture_key_down(
        |e: &gpui::KeyDownEvent, _: &mut gpui::Window, cx: &mut App| {
            if hides_pointer(&e.keystroke) {
                cx.hide_cursor();
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(spec: &'static str) -> Keystroke {
        // `parse` leaves `key_char` empty; a real key event carries the text the key types.
        let mut k = Keystroke::parse(spec).unwrap();
        k.key_char = match k.key.as_str() {
            "space" => Some(" ".into()),
            c if c.chars().count() == 1 => Some(if k.modifiers.shift {
                c.to_uppercase()
            } else {
                c.into()
            }),
            _ => None,
        };
        k
    }

    #[test]
    fn typing_hides_and_chords_and_modifiers_do_not() {
        for typed in ["a", "shift-a", "space", "backspace", "delete", "enter", "1"] {
            assert!(hides_pointer(&key(typed)), "{typed} hides");
        }
        for not in [
            "ctrl-k",
            "alt-shift-k",
            "alt-a",
            "cmd-k",
            "ctrl-shift-p",
            "escape",
            "left",
            "tab",
            "f5",
            "ctrl-alt-a",
        ] {
            assert!(!hides_pointer(&key(not)), "{not} leaves it");
        }
        for m in [
            "shift", "control", "alt", "platform", "function", "capslock",
        ] {
            let k = Keystroke {
                modifiers: Default::default(),
                key: m.into(),
                key_char: None,
            };
            assert!(!hides_pointer(&k), "{m} alone leaves it");
        }
    }
}
