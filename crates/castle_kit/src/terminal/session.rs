// Colima Desk's own: written for castle_kit (MIT).
//! What the terminal view needs of a session. The page adapts its `desk_model::TerminalSession` to this (castle_kit does not know the
//! model crate): `output`, `write`, `resize`, `exit_code`, `close` mean the same.

use async_channel::Receiver;
use std::future::Future;
use std::pin::Pin;

/// Terminal grid size in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalSize {
    pub columns: u16,
    pub rows: u16,
}

impl Default for TerminalSize {
    fn default() -> Self {
        Self {
            columns: 80,
            rows: 24,
        }
    }
}

pub type LinkFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// An interactive session the view reads from and writes to.
pub trait TerminalLink: Send + Sync {
    /// Bytes the program prints. Closes when the session ends.
    fn output(&self) -> Receiver<Vec<u8>>;
    /// Sends bytes to the program; an error is the reason it could not.
    fn write<'a>(&'a self, bytes: &'a [u8]) -> LinkFuture<'a, Result<(), String>>;
    fn resize(&self, size: TerminalSize) -> LinkFuture<'_, Result<(), String>>;
    /// The exit code once the session has ended.
    fn exit_code(&self) -> LinkFuture<'_, Option<i32>>;
    fn close(&self) -> LinkFuture<'_, ()>;
}
