//! Frames: how bytes on the stream become JSON-RPC messages and channel data. See `docs/spec-agent.md`, "Wire format".

use std::io::{self, Read, Write};

/// The agent writes these 8 bytes first; a reader discards anything before them (a login shell's banner).
pub const PREAMBLE: [u8; 8] = [0, b'd', b'e', b's', b'k', b'd', b'1', b'\n'];
/// The longest frame (kind byte and payload).
pub const MAX_FRAME: usize = 16 * 1024 * 1024;

const KIND_JSON: u8 = 0;
const KIND_DATA: u8 = 1;

/// One frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// One JSON-RPC message (UTF-8 JSON).
    Json(Vec<u8>),
    /// Bytes of a channel.
    Data { channel: u32, bytes: Vec<u8> },
}

impl Frame {
    pub fn encode(&self) -> Vec<u8> {
        let (kind, head, body): (u8, Vec<u8>, &[u8]) = match self {
            Frame::Json(bytes) => (KIND_JSON, Vec::new(), bytes),
            Frame::Data { channel, bytes } => (KIND_DATA, channel.to_be_bytes().to_vec(), bytes),
        };
        let length = 1 + head.len() + body.len();
        let mut out = Vec::with_capacity(4 + length);
        out.extend_from_slice(&(length as u32).to_be_bytes());
        out.push(kind);
        out.extend_from_slice(&head);
        out.extend_from_slice(body);
        out
    }

    fn parse(payload: &[u8]) -> io::Result<Frame> {
        match payload.split_first() {
            Some((&KIND_JSON, rest)) => Ok(Frame::Json(rest.to_vec())),
            Some((&KIND_DATA, rest)) if rest.len() >= 4 => Ok(Frame::Data {
                channel: u32::from_be_bytes([rest[0], rest[1], rest[2], rest[3]]),
                bytes: rest[4..].to_vec(),
            }),
            Some((&KIND_DATA, _)) => Err(bad("a data frame without a channel id")),
            Some((kind, _)) => Err(bad(&format!("unknown frame kind {kind}"))),
            None => Err(bad("an empty frame")),
        }
    }
}

fn bad(detail: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("bad frame: {detail}"))
}

/// Incremental decoder: feed it bytes as they come (any split), take frames out. Skips noise before the preamble when asked to.
#[derive(Debug)]
pub struct FrameDecoder {
    buffer: Vec<u8>,
    need_preamble: bool,
}

impl FrameDecoder {
    /// A decoder that first looks for the preamble (the app's side).
    pub fn expecting_preamble() -> Self {
        Self {
            buffer: Vec::new(),
            need_preamble: true,
        }
    }

    /// A decoder that starts with frames (the agent's side: the app sends no preamble).
    pub fn new() -> Self {
        Self {
            buffer: Vec::new(),
            need_preamble: false,
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// The next whole frame, `Ok(None)` when more bytes are needed, an error when the stream is broken.
    pub fn next_frame(&mut self) -> io::Result<Option<Frame>> {
        if self.need_preamble {
            match find(&self.buffer, &PREAMBLE) {
                Some(at) => {
                    self.buffer.drain(..at + PREAMBLE.len());
                    self.need_preamble = false;
                }
                None => {
                    // keep a tail that could be the start of the preamble
                    let keep = PREAMBLE.len() - 1;
                    if self.buffer.len() > keep {
                        let cut = self.buffer.len() - keep;
                        self.buffer.drain(..cut);
                    }
                    return Ok(None);
                }
            }
        }
        if self.buffer.len() < 4 {
            return Ok(None);
        }
        let length = u32::from_be_bytes([
            self.buffer[0],
            self.buffer[1],
            self.buffer[2],
            self.buffer[3],
        ]) as usize;
        if length == 0 {
            return Err(bad("an empty frame"));
        }
        if length > MAX_FRAME {
            return Err(bad(&format!(
                "{length} bytes is over the {MAX_FRAME} limit"
            )));
        }
        if self.buffer.len() < 4 + length {
            return Ok(None);
        }
        let frame = Frame::parse(&self.buffer[4..4 + length])?;
        self.buffer.drain(..4 + length);
        Ok(Some(frame))
    }
}

impl Default for FrameDecoder {
    fn default() -> Self {
        Self::new()
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Reads frames from a blocking reader.
pub struct FrameReader<R> {
    reader: R,
    decoder: FrameDecoder,
}

impl<R: Read> FrameReader<R> {
    pub fn new(reader: R, decoder: FrameDecoder) -> Self {
        Self { reader, decoder }
    }

    /// The next frame; `Ok(None)` at a clean end of stream (between frames). A stream that ends inside a frame, or before the preamble
    /// when one is expected, is an `UnexpectedEof` error.
    pub fn read(&mut self) -> io::Result<Option<Frame>> {
        let mut chunk = [0u8; 16 * 1024];
        loop {
            if let Some(frame) = self.decoder.next_frame()? {
                return Ok(Some(frame));
            }
            let n = loop {
                match self.reader.read(&mut chunk) {
                    Ok(n) => break n,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                }
            };
            if n == 0 {
                return if self.decoder.need_preamble {
                    Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "the stream ended before the agent's preamble",
                    ))
                } else if self.decoder.buffer.is_empty() {
                    Ok(None)
                } else {
                    Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "the stream ended inside a frame",
                    ))
                };
            }
            self.decoder.feed(&chunk[..n]);
        }
    }
}

/// Writes a frame and flushes.
pub fn write_frame<W: Write>(writer: &mut W, frame: &Frame) -> io::Result<()> {
    writer.write_all(&frame.encode())?;
    writer.flush()
}

/// Writes the preamble.
pub fn write_preamble<W: Write>(writer: &mut W) -> io::Result<()> {
    writer.write_all(&PREAMBLE)?;
    writer.flush()
}
