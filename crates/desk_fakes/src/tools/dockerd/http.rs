// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! A small HTTP/1.1 server on a unix socket: one thread per connection, with the helpers the Docker API needs
//! (chunked streams, hijacked connections, peer-closed detection).

use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct Request {
    pub method: String,
    pub path: String,
    pub query: HashMap<String, String>,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn flag(&self, name: &str, default: bool) -> bool {
        match self.query.get(name) {
            None => default,
            Some(v) => v == "1" || v.eq_ignore_ascii_case("true"),
        }
    }

    pub fn q(&self, name: &str) -> Option<&str> {
        self.query.get(name).map(String::as_str)
    }
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub struct Conn {
    stream: UnixStream,
    buf: Vec<u8>,
    pub closed: bool,
    server_headers: Vec<(String, String)>,
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn reason(status: u16) -> &'static str {
    match status {
        101 => "UPGRADED",
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        304 => "Not Modified",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        _ => "Status",
    }
}

impl Conn {
    pub fn new(stream: UnixStream, server_headers: Vec<(String, String)>) -> Conn {
        Conn {
            stream,
            buf: vec![],
            closed: false,
            server_headers,
        }
    }

    fn fill(&mut self) -> bool {
        let _ = self.stream.set_read_timeout(None);
        let mut chunk = [0u8; 16384];
        match self.stream.read(&mut chunk) {
            Ok(0) | Err(_) => {
                self.closed = true;
                false
            }
            Ok(n) => {
                self.buf.extend_from_slice(&chunk[..n]);
                true
            }
        }
    }

    pub fn read_request(&mut self) -> Option<Request> {
        let head_end = loop {
            if let Some(i) = find(&self.buf, b"\r\n\r\n") {
                break i + 4;
            }
            if !self.fill() {
                return None;
            }
        };
        let head = String::from_utf8_lossy(&self.buf[..head_end - 4]).to_string();
        self.buf.drain(..head_end);
        let mut lines = head.split("\r\n");
        let first = lines.next()?;
        let mut parts = first.splitn(3, ' ');
        let method = parts.next()?.to_string();
        let target = parts.next()?.to_string();
        let mut headers = HashMap::new();
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                headers.insert(k.to_lowercase(), v.trim().to_string());
            }
        }
        let mut body = vec![];
        if headers
            .get("transfer-encoding")
            .is_some_and(|t| t.to_lowercase().contains("chunked"))
        {
            loop {
                let line_end = loop {
                    if let Some(i) = find(&self.buf, b"\r\n") {
                        break i;
                    }
                    if !self.fill() {
                        return None;
                    }
                };
                let size_text = String::from_utf8_lossy(&self.buf[..line_end]).to_string();
                self.buf.drain(..line_end + 2);
                let size =
                    usize::from_str_radix(size_text.split(';').next().unwrap_or("0").trim(), 16)
                        .unwrap_or(0);
                while self.buf.len() < size + 2 {
                    if !self.fill() {
                        return None;
                    }
                }
                body.extend_from_slice(&self.buf[..size]);
                self.buf.drain(..size + 2);
                if size == 0 {
                    break;
                }
            }
        } else if let Some(len) = headers
            .get("content-length")
            .and_then(|l| l.parse::<usize>().ok())
        {
            while self.buf.len() < len {
                if !self.fill() {
                    return None;
                }
            }
            body = self.buf.drain(..len).collect();
        }
        let (raw_path, raw_query) = target.split_once('?').unwrap_or((&target, ""));
        let mut query = HashMap::new();
        for item in raw_query.split('&').filter(|i| !i.is_empty()) {
            let (k, v) = item.split_once('=').unwrap_or((item, ""));
            query.insert(percent_decode(k), percent_decode(v));
        }
        Some(Request {
            method,
            path: percent_decode(raw_path),
            query,
            headers,
            body,
        })
    }

    // ---- writing ----

    pub fn write(&mut self, bytes: &[u8]) -> bool {
        if self.closed {
            return false;
        }
        if self.stream.write_all(bytes).is_err() || self.stream.flush().is_err() {
            self.closed = true;
            return false;
        }
        true
    }

    pub fn write_text(&mut self, text: &str) -> bool {
        self.write(text.as_bytes())
    }

    fn head_block(&self, status: u16, headers: &[(&str, String)]) -> String {
        let mut s = format!("HTTP/1.1 {status} {}\r\n", reason(status));
        for (k, v) in &self.server_headers {
            s.push_str(&format!("{k}: {v}\r\n"));
        }
        for (k, v) in headers {
            s.push_str(&format!("{k}: {v}\r\n"));
        }
        s.push_str("\r\n");
        s
    }

    /// A complete response with a body.
    pub fn respond(
        &mut self,
        status: u16,
        content_type: &str,
        body: &[u8],
        headers: &[(&str, String)],
        head: bool,
    ) {
        let mut h: Vec<(&str, String)> = vec![];
        if status != 204 && status != 304 {
            h.push(("Content-Type", content_type.to_string()));
        }
        h.extend(headers.iter().cloned());
        h.push(("Content-Length", body.len().to_string()));
        let block = self.head_block(status, &h);
        self.write_text(&block);
        if !head {
            self.write(body);
        }
    }

    pub fn respond_empty(&mut self, status: u16) {
        self.respond(status, "application/json", b"", &[], false);
    }

    pub fn json(&mut self, status: u16, value: &Value) {
        self.json_head(status, value, false);
    }

    pub fn json_head(&mut self, status: u16, value: &Value, head: bool) {
        let body = serde_json::to_vec(value).unwrap_or_else(|_| b"null".to_vec());
        self.respond(status, "application/json", &body, &[], head);
    }

    pub fn error(&mut self, status: u16, message: &str) {
        self.json(status, &serde_json::json!({"message": message}));
    }

    pub fn start_chunked(&mut self, content_type: &str, extra: &[(&str, String)]) {
        let mut h = vec![
            ("Content-Type", content_type.to_string()),
            ("Transfer-Encoding", "chunked".to_string()),
        ];
        h.extend(extra.iter().cloned());
        let block = self.head_block(200, &h);
        self.write_text(&block);
    }

    pub fn chunk(&mut self, bytes: &[u8]) -> bool {
        if bytes.is_empty() {
            return !self.closed;
        }
        let mut out = format!("{:x}\r\n", bytes.len()).into_bytes();
        out.extend_from_slice(bytes);
        out.extend_from_slice(b"\r\n");
        self.write(&out)
    }

    pub fn end_chunked(&mut self) {
        self.write_text("0\r\n\r\n");
    }

    /// Switches to the raw stream after `101 UPGRADED`.
    pub fn hijack(&mut self, content_type: &str) {
        let block = self.head_block(
            101,
            &[
                ("Content-Type", content_type.to_string()),
                ("Connection", "Upgrade".to_string()),
                ("Upgrade", "tcp".to_string()),
            ],
        );
        self.write_text(&block);
    }

    /// Waits up to `wait`; true if the peer closed the connection meanwhile.
    pub fn peer_closed(&mut self, wait: Duration) -> bool {
        if self.closed {
            return true;
        }
        if !self.buf.is_empty() {
            return false;
        }
        let mut probe = [0u8; 256];
        let result = if wait.is_zero() {
            let _ = self.stream.set_nonblocking(true);
            let r = self.stream.read(&mut probe);
            let _ = self.stream.set_nonblocking(false);
            r
        } else {
            let _ = self.stream.set_read_timeout(Some(wait));
            let r = self.stream.read(&mut probe);
            let _ = self.stream.set_read_timeout(None);
            r
        };
        match result {
            Ok(0) => {
                self.closed = true;
                true
            }
            Ok(n) => {
                // Bytes the client sent meanwhile belong to what it says next.
                self.buf.extend_from_slice(&probe[..n]);
                false
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) =>
            {
                false
            }
            Err(_) => {
                self.closed = true;
                true
            }
        }
    }

    /// Reads raw bytes (for hijacked streams). None at end of stream; empty after the timeout.
    pub fn read_raw(&mut self, timeout: Duration) -> Option<Vec<u8>> {
        if !self.buf.is_empty() {
            return Some(std::mem::take(&mut self.buf));
        }
        if self.closed {
            return None;
        }
        let _ = self.stream.set_read_timeout(Some(timeout));
        let mut chunk = [0u8; 4096];
        match self.stream.read(&mut chunk) {
            Ok(0) => {
                self.closed = true;
                None
            }
            Ok(n) => Some(chunk[..n].to_vec()),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) =>
            {
                Some(vec![])
            }
            Err(_) => {
                self.closed = true;
                None
            }
        }
    }

    pub fn close(&mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
        self.closed = true;
    }
}

/// What the server tells the guard: how many connections are open and when one last spoke.
pub struct Activity {
    open: AtomicUsize,
    last_touch_ms: AtomicU64,
    start: Instant,
}

impl Activity {
    pub fn new() -> Activity {
        Activity {
            open: AtomicUsize::new(0),
            last_touch_ms: AtomicU64::new(0),
            start: Instant::now(),
        }
    }

    fn touch(&self) {
        self.last_touch_ms
            .store(self.start.elapsed().as_millis() as u64, Ordering::SeqCst);
    }

    /// True while a connection is open or one was handled within `within`.
    pub fn is_active(&self, within: Duration) -> bool {
        let idle =
            self.start.elapsed().as_millis() as u64 - self.last_touch_ms.load(Ordering::SeqCst);
        self.open.load(Ordering::SeqCst) > 0 || idle < within.as_millis() as u64
    }
}

impl Default for Activity {
    fn default() -> Self {
        Self::new()
    }
}

/// Binds the socket and serves it on a thread. `handler` returns true to keep the connection for another request.
/// Until `warm_until` every connection is closed unanswered (Docker still warming up).
pub fn serve<H>(
    socket: &Path,
    headers: Vec<(String, String)>,
    warm_until: Option<Instant>,
    activity: Arc<Activity>,
    handler: H,
) -> std::io::Result<()>
where
    H: Fn(&Request, &mut Conn) -> bool + Send + Sync + 'static,
{
    let _ = std::fs::remove_file(socket);
    let listener = UnixListener::bind(socket)?;
    let _ = std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600));
    let handler = Arc::new(handler);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            if warm_until.is_some_and(|t| Instant::now() < t) {
                drop(stream);
                continue;
            }
            let handler = handler.clone();
            let activity = activity.clone();
            let headers = headers.clone();
            activity.open.fetch_add(1, Ordering::SeqCst);
            activity.touch();
            std::thread::spawn(move || {
                let mut conn = Conn::new(stream, headers);
                while let Some(request) = conn.read_request() {
                    let keep = handler(&request, &mut conn);
                    if !keep
                        || conn.closed
                        || request
                            .headers
                            .get("connection")
                            .is_some_and(|c| c.eq_ignore_ascii_case("close"))
                    {
                        break;
                    }
                }
                conn.close();
                activity.open.fetch_sub(1, Ordering::SeqCst);
                activity.touch();
            });
        }
    });
    Ok(())
}
