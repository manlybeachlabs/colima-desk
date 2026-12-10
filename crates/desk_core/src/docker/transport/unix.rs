//! The unix domain socket transport (`/var/run/docker.sock`, Colima's `docker.sock`, rootless Docker's `$XDG_RUNTIME_DIR/docker.sock`).

use super::{with_timeout, ByteStream, StreamHandle, Transport};
use crate::docker::errors;
use async_io::Async;
use async_trait::async_trait;
use desk_model::DeskResult;
use futures_lite::io::{AsyncReadExt, AsyncWriteExt};
use std::io::ErrorKind;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Connects to a unix socket.
#[derive(Debug, Clone)]
pub struct UnixTransport {
    path: PathBuf,
    connect_timeout: Duration,
}

impl UnixTransport {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            connect_timeout: Duration::from_secs(5),
        }
    }

    pub fn with_connect_timeout(mut self, timeout: Duration) -> Self {
        self.connect_timeout = timeout;
        self
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[async_trait]
impl Transport for UnixTransport {
    async fn connect(&self) -> DeskResult<StreamHandle> {
        let shown = self.path.display().to_string();
        if !self.path.exists() {
            return Err(errors::socket_unavailable(&shown, "no such file"));
        }
        let stream = match with_timeout(
            self.connect_timeout,
            Async::<UnixStream>::connect(&self.path),
        )
        .await
        {
            None => return Err(errors::socket_unavailable(&shown, "connect timed out")),
            Some(Err(e)) if e.kind() == ErrorKind::PermissionDenied => {
                return Err(errors::socket_permission_denied(&shown))
            }
            Some(Err(e)) => return Err(errors::socket_unavailable(&shown, &errors::io_reason(&e))),
            Some(Ok(stream)) => stream,
        };
        Ok(Arc::new(UnixByteStream {
            stream,
            closed: AtomicBool::new(false),
        }))
    }

    fn describe(&self) -> String {
        format!("unix://{}", self.path.display())
    }
}

struct UnixByteStream {
    stream: Async<UnixStream>,
    closed: AtomicBool,
}

#[async_trait]
impl ByteStream for UnixByteStream {
    async fn send(&self, bytes: &[u8]) -> DeskResult<()> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(errors::connection_closed());
        }
        // `&Async<UnixStream>` is an `AsyncWrite`: a write does not block a read in another task.
        let mut writer = &self.stream;
        writer
            .write_all(bytes)
            .await
            .map_err(|_| errors::connection_closed())?;
        writer
            .flush()
            .await
            .map_err(|_| errors::connection_closed())
    }

    async fn receive(&self) -> DeskResult<Option<Vec<u8>>> {
        if self.closed.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let mut buffer = vec![0u8; 64 * 1024];
        let mut reader = &self.stream;
        match reader.read(&mut buffer).await {
            Ok(0) => Ok(None),
            Ok(n) => {
                buffer.truncate(n);
                Ok(Some(buffer))
            }
            Err(_) if self.closed.load(Ordering::SeqCst) => Ok(None),
            Err(_) => Err(errors::connection_closed()),
        }
    }

    fn close(&self) {
        if !self.closed.swap(true, Ordering::SeqCst) {
            let _ = self.stream.get_ref().shutdown(Shutdown::Both);
        }
    }
}

impl Drop for UnixByteStream {
    fn drop(&mut self) {
        self.close();
    }
}
