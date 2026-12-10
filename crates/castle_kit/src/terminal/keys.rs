// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Keyboard to bytes (TERM-04): what a key press sends to the program, xterm style, honouring application cursor mode and
//! "Option sends Esc+". Which keys the app keeps for itself is `program::route_key`.
use super::grid::ModeFlags;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Tab,
    Backspace,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    F(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

impl Mods {
    pub const NONE: Self = Self {
        shift: false,
        alt: false,
        ctrl: false,
    };
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
    pub const ALT: Self = Self {
        alt: true,
        ..Self::NONE
    };
    pub const CTRL: Self = Self {
        ctrl: true,
        ..Self::NONE
    };

    fn param(self) -> u8 {
        1 + self.shift as u8 + 2 * self.alt as u8 + 4 * self.ctrl as u8
    }
    fn any(self) -> bool {
        self.shift || self.alt || self.ctrl
    }
}

/// `option_is_meta`: Alt is sent as an Esc prefix (the "Option sends Esc+" setting, on by default).
pub fn encode_key(key: Key, mods: Mods, mode: &ModeFlags, option_is_meta: bool) -> Option<Vec<u8>> {
    let csi_letter = |letter: u8, app_ok: bool| -> Vec<u8> {
        if mods.any() {
            format!("\x1b[1;{}{}", mods.param(), letter as char).into_bytes()
        } else if app_ok && mode.app_cursor {
            vec![0x1b, b'O', letter]
        } else {
            vec![0x1b, b'[', letter]
        }
    };
    let tilde = |n: u8| -> Vec<u8> {
        if mods.any() {
            format!("\x1b[{};{}~", n, mods.param()).into_bytes()
        } else {
            format!("\x1b[{n}~").into_bytes()
        }
    };
    let bytes = match key {
        Key::Char(c) => {
            let mut out = if mods.ctrl {
                let b = match c {
                    'a'..='z' => c as u8 - 0x60,
                    'A'..='Z' => c as u8 - 0x40,
                    '@' | ' ' | '2' => 0,
                    '[' | '3' => 0x1b,
                    '\\' | '4' => 0x1c,
                    ']' | '5' => 0x1d,
                    '^' | '6' => 0x1e,
                    '_' | '7' | '/' => 0x1f,
                    '?' | '8' => 0x7f,
                    _ => return None,
                };
                vec![b]
            } else {
                c.to_string().into_bytes()
            };
            if mods.alt && option_is_meta {
                out.insert(0, 0x1b);
            }
            return Some(out);
        }
        Key::Enter => vec![b'\r'],
        Key::Tab if mods.shift => b"\x1b[Z".to_vec(),
        Key::Tab => vec![b'\t'],
        Key::Backspace if mods.ctrl => vec![0x08],
        Key::Backspace => vec![0x7f],
        Key::Escape => vec![0x1b],
        Key::Left if mods.alt && option_is_meta && !mods.ctrl && !mods.shift => vec![0x1b, b'b'],
        Key::Right if mods.alt && option_is_meta && !mods.ctrl && !mods.shift => vec![0x1b, b'f'],
        Key::Up => csi_letter(b'A', true),
        Key::Down => csi_letter(b'B', true),
        Key::Right => csi_letter(b'C', true),
        Key::Left => csi_letter(b'D', true),
        Key::Home => csi_letter(b'H', true),
        Key::End => csi_letter(b'F', true),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::F(n @ 1..=4) => {
            let letter = b'P' + (n - 1);
            if mods.any() {
                format!("\x1b[1;{}{}", mods.param(), letter as char).into_bytes()
            } else {
                vec![0x1b, b'O', letter]
            }
        }
        Key::F(n) => {
            let code = match n {
                5 => 15,
                6 => 17,
                7 => 18,
                8 => 19,
                9 => 20,
                10 => 21,
                11 => 23,
                12 => 24,
                _ => return None,
            };
            tilde(code)
        }
    };
    // Alt on a non-character key without a dedicated rule above: Esc prefix only for the keys that have no modifier form.
    let mut out = bytes;
    if mods.alt
        && option_is_meta
        && matches!(key, Key::Enter | Key::Backspace | Key::Escape | Key::Tab)
    {
        out.insert(0, 0x1b);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(k: Key, m: Mods) -> Vec<u8> {
        encode_key(k, m, &ModeFlags::default(), true).unwrap()
    }

    #[test]
    fn text_and_controls() {
        assert_eq!(enc(Key::Char('a'), Mods::NONE), b"a");
        assert_eq!(enc(Key::Char('é'), Mods::NONE), "é".as_bytes());
        assert_eq!(enc(Key::Char('c'), Mods::CTRL), [3]);
        assert_eq!(enc(Key::Char('d'), Mods::CTRL), [4]);
        assert_eq!(enc(Key::Char('['), Mods::CTRL), [0x1b]);
        assert_eq!(enc(Key::Char(' '), Mods::CTRL), [0]);
        assert_eq!(enc(Key::Enter, Mods::NONE), b"\r");
        assert_eq!(enc(Key::Tab, Mods::NONE), b"\t");
        assert_eq!(enc(Key::Tab, Mods::SHIFT), b"\x1b[Z");
        assert_eq!(enc(Key::Backspace, Mods::NONE), [0x7f]);
        assert_eq!(enc(Key::Escape, Mods::NONE), [0x1b]);
        assert!(encode_key(Key::Char('é'), Mods::CTRL, &ModeFlags::default(), true).is_none());
    }

    #[test]
    fn option_sends_esc_plus_and_jumps_words() {
        assert_eq!(enc(Key::Char('b'), Mods::ALT), b"\x1bb");
        assert_eq!(enc(Key::Left, Mods::ALT), b"\x1bb");
        assert_eq!(enc(Key::Right, Mods::ALT), b"\x1bf");
        assert_eq!(
            encode_key(Key::Char('b'), Mods::ALT, &ModeFlags::default(), false).unwrap(),
            b"b"
        );
        assert_eq!(
            encode_key(Key::Left, Mods::ALT, &ModeFlags::default(), false).unwrap(),
            b"\x1b[1;3D"
        );
    }

    #[test]
    fn arrows_follow_application_cursor_mode_and_modifiers() {
        let app = ModeFlags {
            app_cursor: true,
            ..Default::default()
        };
        assert_eq!(enc(Key::Up, Mods::NONE), b"\x1b[A");
        assert_eq!(
            encode_key(Key::Up, Mods::NONE, &app, true).unwrap(),
            b"\x1bOA"
        );
        assert_eq!(enc(Key::Right, Mods::CTRL), b"\x1b[1;5C");
        assert_eq!(enc(Key::Left, Mods::SHIFT), b"\x1b[1;2D");
        assert_eq!(enc(Key::Home, Mods::NONE), b"\x1b[H");
        assert_eq!(enc(Key::End, Mods::NONE), b"\x1b[F");
    }

    #[test]
    fn editing_and_function_keys() {
        assert_eq!(enc(Key::Delete, Mods::NONE), b"\x1b[3~");
        assert_eq!(enc(Key::PageUp, Mods::NONE), b"\x1b[5~");
        assert_eq!(enc(Key::PageDown, Mods::CTRL), b"\x1b[6;5~");
        assert_eq!(enc(Key::F(1), Mods::NONE), b"\x1bOP");
        assert_eq!(enc(Key::F(4), Mods::NONE), b"\x1bOS");
        assert_eq!(enc(Key::F(5), Mods::NONE), b"\x1b[15~");
        assert_eq!(enc(Key::F(12), Mods::SHIFT), b"\x1b[24;2~");
        assert!(encode_key(Key::F(20), Mods::NONE, &ModeFlags::default(), true).is_none());
    }
}
