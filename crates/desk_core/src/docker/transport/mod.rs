//! docker::transport: a duplex byte stream and the factory that opens one.
//!
//! The Docker Engine API is HTTP over *some* byte stream: a unix socket, the stdio of `ssh ... docker system dial-stdio`, a TLS
//! connection. This module is the one seam: [`Transport`] opens a [`ByteStream`], and [`super::http::HttpClient`] speaks HTTP/1.1 over it.
//! The unix socket transport is [`UnixTransport`]; the SSH and TLS jobs implement the same two traits.
//!
//! Counterpart of `Sources/DeskEngine/Docker/Transport/ByteStreamTransport.swift`.
//!
//! # Contract for implementors
//!
//! * [`Transport::connect`] opens a **new** connection each call (one connection per request, as the Docker CLI does for streams).
//!   It fails with a [`desk_model::DeskError`] that names the cause (see [`super::errors`]): `docker-unreachable` for a socket that
//!   is not there or refuses, `timeout` when it takes too long, `host-key-unknown` / `auth-failed` for SSH, and so on.
//! * [`ByteStream::send`] writes **all** the bytes or fails. [`ByteStream::receive`] returns the next bytes (never an empty vector),
//!   `Ok(None)` at end of stream. A reset or broken pipe is `Err(connection_closed)`, never a panic.
//! * [`ByteStream::close`] is idempotent, callable from any thread, and makes a pending `receive` return `Ok(None)` (or an error).
//!   Dropping the last handle also closes. This is how cancellation works: drop the future or the stream, the connection closes.
//! * `send` and `receive` may be called at the same time from two tasks (a terminal writes while it reads); two concurrent `receive`
//!   calls are not supported.
//! * Nothing here names an executor: futures are plain, timers come from `async-io`.

use async_trait::async_trait;
use desk_model::DeskResult;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

mod tls;
mod unix;
pub use tls::{parse_tcp_endpoint, TlsConfig, TlsTransport};
pub use unix::UnixTransport;

/// One open connection: a duplex byte stream.
#[async_trait]
pub trait ByteStream: Send + Sync {
    /// Writes all of `bytes`.
    async fn send(&self, bytes: &[u8]) -> DeskResult<()>;
    /// The next bytes (at least one); `None` at end of stream.
    async fn receive(&self) -> DeskResult<Option<Vec<u8>>>;
    /// Closes the connection. Idempotent; a pending `receive` ends.
    fn close(&self);
}

/// A shared handle to an open connection (named so it does not collide with `desk_model::Connection`, the stored connection).
pub type StreamHandle = Arc<dyn ByteStream>;

/// Opens connections to one Docker engine.
#[async_trait]
pub trait Transport: Send + Sync {
    /// Opens a new connection.
    async fn connect(&self) -> DeskResult<StreamHandle>;
    /// A short name for the endpoint, for messages and logs (`unix:///var/run/docker.sock`).
    fn describe(&self) -> String;
}

/// Runs `future`; `None` when it did not finish within `limit` (the future is dropped, which cancels it).
pub async fn with_timeout<T>(limit: Duration, future: impl Future<Output = T>) -> Option<T> {
    futures_lite::future::or(async { Some(future.await) }, async {
        async_io::Timer::after(limit).await;
        None
    })
    .await
}
