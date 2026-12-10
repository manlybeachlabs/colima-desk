//! Currently only support utf8 mode

#![no_std]

extern crate alloc;

#[cfg(feature = "std")]
extern crate std;

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

#[cfg(feature = "std")]
use std::io::{self, Write};

const UTF8_START: &[u8] = &[0x1B, 0x25, 0x47];
const UTF8_END: &[u8] = &[0x1B, 0x25, 0x40];

/// Wrapper for reduce allocation
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct CText<'s> {
    utf8: &'s str,
}

impl<'s> fmt::Debug for CText<'s> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.utf8)
    }
}

impl<'s> fmt::Display for CText<'s> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.utf8)
    }
}

impl<'s> CText<'s> {
    pub const fn new(utf8: &'s str) -> Self {
        Self { utf8 }
    }

    pub const fn len(self) -> usize {
        self.utf8.len() + UTF8_START.len() + UTF8_END.len()
    }

    #[cfg(feature = "std")]
    pub fn write(self, mut out: impl Write) -> io::Result<usize> {
        let mut writed = 0;
        writed += out.write(UTF8_START)?;
        writed += out.write(self.utf8.as_bytes())?;
        writed += out.write(UTF8_END)?;
        Ok(writed)
    }
}

/// Encoding utf8 to COMPOUND_TEXT with utf8 escape
pub fn utf8_to_compound_text(text: &str) -> Vec<u8> {
    let mut ret = Vec::with_capacity(text.len() + 6);
    ret.extend_from_slice(UTF8_START);
    ret.extend_from_slice(text.as_bytes());
    ret.extend_from_slice(UTF8_END);
    ret
}

#[derive(Debug, Clone)]
pub enum DecodeError {
    InvalidEncoding,
    UnsupportedEncoding,
    Utf8Error(alloc::string::FromUtf8Error),
}

impl From<alloc::string::FromUtf8Error> for DecodeError {
    fn from(err: alloc::string::FromUtf8Error) -> Self {
        DecodeError::Utf8Error(err)
    }
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEncoding => write!(f, "Invalid compound text"),
            Self::UnsupportedEncoding => write!(f, "This encoding is not supported yet"),
            Self::Utf8Error(e) => write!(f, "Not a valid utf8 {}", e),
        }
    }
}

macro_rules! decode {
    ($decoder:expr, $out:expr, $bytes:expr, $last:expr) => {
        loop {
            let (ret, _, _) = $decoder.decode_to_string($bytes, $out, $last);

            match ret {
                encoding_rs::CoderResult::InputEmpty => break,
                encoding_rs::CoderResult::OutputFull => {
                    $out.reserve(
                        $decoder
                            .max_utf8_buffer_length($bytes.len())
                            .unwrap_or_default(),
                    );
                }
            }
        }
    };
}

pub fn compound_text_to_utf8(bytes: &[u8]) -> Result<String, DecodeError> {
    // Whole-string ISO-2022 multi-byte escapes keep their old handling.
    if bytes.starts_with(&[0x1B, 0x24, 0x28]) {
        let mut iter = bytes[3..].iter();
        return match iter.next() {
            // JP
            Some(0x42) => {
                let left = iter.as_slice();
                let mut decoder = encoding_rs::ISO_2022_JP.new_decoder_without_bom_handling();
                let mut out = String::new();

                decode!(decoder, &mut out, &[0x1B, 0x24, 0x42], false);
                decode!(decoder, &mut out, left, true);

                Ok(out)
            }
            // CN, KR
            Some(0x41) | Some(0x43) => Err(DecodeError::UnsupportedEncoding),
            _ => Err(DecodeError::InvalidEncoding),
        };
    }
    Ok(decode_segments(bytes))
}

/// The 96-character right-hand sets selected by `ESC - <F>`.
fn right_half_set(final_byte: u8) -> &'static encoding_rs::Encoding {
    match final_byte {
        b'B' => encoding_rs::ISO_8859_2,
        b'C' => encoding_rs::ISO_8859_3,
        b'D' => encoding_rs::ISO_8859_4,
        b'F' => encoding_rs::ISO_8859_7,
        b'G' => encoding_rs::ISO_8859_6,
        b'H' => encoding_rs::ISO_8859_8,
        b'L' => encoding_rs::ISO_8859_5,
        b'M' => encoding_rs::ISO_8859_15, // stands in for ISO 8859-9 (Latin-5), which encoding_rs does not carry; 0xD0 0xDD 0xDE 0xF0 0xFD 0xFE differ
        // 'A' and anything unknown: Latin-1, the default of COMPOUND_TEXT.
        _ => encoding_rs::WINDOWS_1252,
    }
}

/// Decode COMPOUND_TEXT as X11 writes it: ASCII in the left half, ISO 8859-1 in the right half unless `ESC - <F>` picks another set,
/// and UTF-8 between `ESC % G` and `ESC % @` (and in an extended segment `ESC % / 1 <M> <L> utf-8 STX ...`). Never fails: a byte
/// that cannot be read becomes U+FFFD. (The first version of this crate read every unescaped string as UTF-8, so IBus's
/// "Tiê" came back as an error and the caller panicked: the Vietnamese Telex bug of LNX-DESKTOP.)
fn decode_segments(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    let mut right: &'static encoding_rs::Encoding = encoding_rs::WINDOWS_1252;
    let mut latin1 = true;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            0x1B => {
                let rest = &bytes[i + 1..];
                match rest {
                    // UTF-8 segment, to ESC % @ (or the end).
                    [0x25, 0x47, tail @ ..] => {
                        let end = tail.windows(3).position(|w| w == UTF8_END).unwrap_or(tail.len());
                        out.push_str(&String::from_utf8_lossy(&tail[..end]));
                        i += 1 + 2 + end + if end < tail.len() { 3 } else { 0 };
                    }
                    // Back to the standard set.
                    [0x25, 0x40, ..] => i += 3,
                    // Extended segment: ESC % / <1..4> <M> <L> <charset name> STX <data>.
                    [0x25, 0x2F, _width, m, l, ..] if *m >= 0x80 && *l >= 0x80 => {
                        let len = ((*m as usize & 0x7F) << 7) | (*l as usize & 0x7F);
                        let body_start = i + 1 + 5;
                        let body_end = (body_start + len).min(bytes.len());
                        let body = &bytes[body_start.min(body_end)..body_end];
                        if let Some(stx) = body.iter().position(|&c| c == 0x02) {
                            let name = String::from_utf8_lossy(&body[..stx]).to_ascii_lowercase();
                            let data = &body[stx + 1..];
                            if name.starts_with("iso10646-1") {
                                let (text, _, _) = encoding_rs::UTF_16BE.decode(data);
                                out.push_str(&text);
                            } else if name.starts_with("utf-8") || name.starts_with("iso10646") {
                                out.push_str(&String::from_utf8_lossy(data));
                            } else {
                                out.push('\u{FFFD}');
                            }
                        }
                        i = body_end;
                    }
                    // Right half set.
                    [0x2D, f, ..] => {
                        latin1 = *f == b'A';
                        right = right_half_set(*f);
                        i += 3;
                    }
                    // Left half: ASCII (B) or JIS Roman (J), both read as ASCII; 94-sets of the right half are skipped.
                    [0x28, _, ..] | [0x29, _, ..] => i += 3,
                    // Anything else: drop the ESC.
                    _ => i += 1,
                }
            }
            0x00..=0x7F => {
                out.push(b as char);
                i += 1;
            }
            0xA0..=0xFF => {
                if latin1 {
                    out.push(char::from(b));
                } else {
                    let buf = [b];
                    let (text, _) = right.decode_without_bom_handling(&buf);
                    out.push_str(&text);
                }
                i += 1;
            }
            // C1 controls: not text.
            _ => i += 1,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn korean() {
        const UTF8: &str = "가나다";
        const COMP: &[u8] = &[
            27, 37, 71, 234, 176, 128, 235, 130, 152, 235, 139, 164, 27, 37, 64,
        ];
        assert_eq!(crate::utf8_to_compound_text(UTF8), COMP);
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), UTF8);
    }

    #[test]
    fn iso_2011_jp() {
        const UTF8: &str = "東京";
        const COMP: &[u8] = &[27, 36, 40, 66, 69, 108, 53, 126];
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), UTF8);
    }

    #[test]
    fn latin1_without_escapes_is_not_an_error() {
        // What ibus-x11 sends for the preedit "Tiê" in a UTF-8 locale: bytes of ISO 8859-1.
        assert_eq!(crate::compound_text_to_utf8(&[84, 105, 234]).unwrap(), "Tiê");
        assert_eq!(crate::compound_text_to_utf8(b"plain").unwrap(), "plain");
        assert_eq!(crate::compound_text_to_utf8(b"").unwrap(), "");
    }

    #[test]
    fn utf8_segment_after_latin1_text() {
        // "Ti" + "ê" (Latin-1) + a UTF-8 segment with "ế" (U+1EBF).
        let mut c = alloc::vec![b'T', b'i', 234];
        c.extend_from_slice(&[0x1B, 0x25, 0x47]);
        c.extend_from_slice("ế".as_bytes());
        c.extend_from_slice(&[0x1B, 0x25, 0x40]);
        c.push(b'!');
        assert_eq!(crate::compound_text_to_utf8(&c).unwrap(), "Tiêế!");
    }

    #[test]
    fn extended_segments() {
        // ESC % / 1 <M><L> "utf-8" STX data, and ESC % / 2 <M><L> "iso10646-1" STX UCS-2BE.
        let mut c = alloc::vec![0x1B, 0x25, 0x2F, b'1', 0x80, 0x80 + 6 + 3];
        c.extend_from_slice(b"utf-8\x02");
        c.extend_from_slice("ệ".as_bytes());
        assert_eq!(crate::compound_text_to_utf8(&c).unwrap(), "ệ");
        let mut d = alloc::vec![0x1B, 0x25, 0x2F, b'2', 0x80, 0x80 + 11 + 2];
        d.extend_from_slice(b"iso10646-1\x02");
        d.extend_from_slice(&[0x1E, 0xC7]);
        assert_eq!(crate::compound_text_to_utf8(&d).unwrap(), "\u{1EC7}");
    }

    #[test]
    fn right_half_set_and_garbage_never_fail() {
        // ESC - L: ISO 8859-5 (Cyrillic): 0xD0 is U+0430.
        assert_eq!(crate::compound_text_to_utf8(&[0x1B, 0x2D, b'L', 0xD0]).unwrap(), "\u{0430}");
        assert!(crate::compound_text_to_utf8(&[0x1B]).is_ok());
        assert!(crate::compound_text_to_utf8(&[0x1B, 0x25]).is_ok());
        assert!(crate::compound_text_to_utf8(&[0x1B, 0x25, 0x2F, b'1', 0xFF, 0xFF, 1, 2]).is_ok());
        assert!(crate::compound_text_to_utf8(&[0x80, 0x90, 0xFF]).is_ok());
    }
}
