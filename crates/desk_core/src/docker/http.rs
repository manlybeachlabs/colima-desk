//! docker::http: HTTP/1.1 over any [`Transport`], and the versioned Engine API plumbing on top of it ([`DockerEngine`]).
//!
//! One connection per request, as the Docker CLI does for streams. Supports `Content-Length`, chunked and read-until-close bodies,
//! `101 Switching Protocols` (hijacked streams for exec and attach), timeouts, and cancellation by drop: dropping a [`BodyStream`] or
//! a pending request closes its connection.
//!
//! Counterpart of `HTTPMessage.swift`, `HTTPResponseParser.swift`, `UnixHTTPClient.swift` and `DockerEngine.swift`.

use super::errors;
use super::transport::{with_timeout, StreamHandle, Transport};
use desk_model::{DeskError, DeskResult, ErrorCode};
use serde::de::DeserializeOwned;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

// ---------------------------------------------------------------------------------------------------------------------------------
// Messages

/// Case-insensitive header list that keeps wire order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Headers(Vec<(String, String)>);

impl Headers {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_pairs(pairs: &[(&str, &str)]) -> Self {
        Self(
            pairs
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect(),
        )
    }

    /// First value of a header, matched case-insensitively.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn add(&mut self, name: &str, value: &str) {
        self.0.push((name.to_string(), value.to_string()));
    }

    pub fn fields(&self) -> &[(String, String)] {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: String,
    /// Path with the query string, e.g. `/v1.44/containers/json?all=1`.
    pub target: String,
    pub headers: Headers,
    pub body: Option<Vec<u8>>,
}

impl HttpRequest {
    pub fn new(method: &str, target: impl Into<String>) -> Self {
        Self {
            method: method.to_string(),
            target: target.into(),
            headers: Headers::new(),
            body: None,
        }
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.add(name, value);
        self
    }

    pub fn with_body(mut self, body: Vec<u8>) -> Self {
        self.body = Some(body);
        self
    }

    /// The wire form. Adds `Host`, `User-Agent` and `Content-Length` when missing.
    pub fn encoded(&self) -> Vec<u8> {
        let mut headers = self.headers.clone();
        if headers.get("Host").is_none() {
            headers.add("Host", "docker");
        }
        if headers.get("User-Agent").is_none() {
            headers.add("User-Agent", "ColimaDesk");
        }
        if let Some(body) = &self.body {
            if headers.get("Content-Length").is_none() {
                headers.add("Content-Length", &body.len().to_string());
            }
        }
        let mut text = format!("{} {} HTTP/1.1\r\n", self.method, self.target);
        for (name, value) in headers.fields() {
            text.push_str(&format!("{name}: {value}\r\n"));
        }
        text.push_str("\r\n");
        let mut bytes = text.into_bytes();
        if let Some(body) = &self.body {
            bytes.extend_from_slice(body);
        }
        bytes
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseHead {
    pub status: u16,
    pub reason: String,
    pub headers: Headers,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub head: ResponseHead,
    pub body: Vec<u8>,
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Parser

/// What the parser emits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Head(ResponseHead),
    Body(Vec<u8>),
    End,
}

enum State {
    Head,
    Fixed(usize),
    Chunked(ChunkedDecoder),
    UntilClose,
    Upgraded,
    Done,
}

/// Incremental HTTP/1.1 response parser: feed bytes as they arrive.
pub struct ResponseParser {
    state: State,
    buffer: Vec<u8>,
    method: String,
}

const MAX_HEAD: usize = 64 * 1024;

impl ResponseParser {
    pub fn new(request_method: &str) -> Self {
        Self {
            state: State::Head,
            buffer: Vec::new(),
            method: request_method.to_string(),
        }
    }

    pub fn is_done(&self) -> bool {
        matches!(self.state, State::Done)
    }

    pub fn feed(&mut self, bytes: &[u8]) -> DeskResult<Vec<Event>> {
        let mut events = Vec::new();
        let mut input: Vec<u8> = bytes.to_vec();
        while !input.is_empty() {
            match &mut self.state {
                State::Head => {
                    self.buffer.extend_from_slice(&input);
                    input.clear();
                    let Some(end) = find_head_end(&self.buffer) else {
                        if self.buffer.len() > MAX_HEAD {
                            return Err(errors::invalid_response("response head too large"));
                        }
                        break;
                    };
                    let head = parse_head(&self.buffer[..end])?;
                    let rest = self.buffer[end + 4..].to_vec();
                    self.buffer.clear();
                    input = rest;
                    if (100..200).contains(&head.status) && head.status != 101 {
                        continue; // interim response: the next head follows
                    }
                    self.state = self.body_state(&head);
                    events.push(Event::Head(head));
                    if matches!(self.state, State::Done) {
                        events.push(Event::End);
                    }
                }
                State::Fixed(remaining) => {
                    let take = (*remaining).min(input.len());
                    events.push(Event::Body(input[..take].to_vec()));
                    input.drain(..take);
                    *remaining -= take;
                    if *remaining == 0 {
                        self.state = State::Done;
                        events.push(Event::End);
                    }
                }
                State::Chunked(decoder) => {
                    let (payload, consumed) = decoder.decode(&input)?;
                    if !payload.is_empty() {
                        events.push(Event::Body(payload));
                    }
                    input.drain(..consumed);
                    if decoder.is_done() {
                        self.state = State::Done;
                        events.push(Event::End);
                    }
                }
                State::UntilClose | State::Upgraded => {
                    events.push(Event::Body(std::mem::take(&mut input)));
                }
                State::Done => input.clear(),
            }
        }
        Ok(events)
    }

    /// End of stream. Fails when the response was cut short.
    pub fn finish(&mut self) -> DeskResult<Vec<Event>> {
        match self.state {
            State::UntilClose | State::Upgraded => {
                self.state = State::Done;
                Ok(vec![Event::End])
            }
            State::Done => Ok(vec![]),
            _ => Err(errors::connection_closed()),
        }
    }

    fn body_state(&self, head: &ResponseHead) -> State {
        if head.status == 101 {
            return State::Upgraded;
        }
        if self.method == "HEAD" || head.status == 204 || head.status == 304 {
            return State::Done;
        }
        if head
            .headers
            .get("Transfer-Encoding")
            .is_some_and(|e| e.to_lowercase().contains("chunked"))
        {
            return State::Chunked(ChunkedDecoder::new());
        }
        if let Some(length) = head
            .headers
            .get("Content-Length")
            .and_then(|l| l.trim().parse::<usize>().ok())
        {
            return if length == 0 {
                State::Done
            } else {
                State::Fixed(length)
            };
        }
        State::UntilClose
    }
}

fn find_head_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|w| w == b"\r\n\r\n")
}

fn parse_head(bytes: &[u8]) -> DeskResult<ResponseHead> {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let mut parts = status_line.splitn(3, ' ').filter(|p| !p.is_empty());
    let (Some(version), Some(code)) = (parts.next(), parts.next()) else {
        return Err(errors::invalid_response(&format!(
            "bad status line: {status_line}"
        )));
    };
    let status = code
        .parse::<u16>()
        .ok()
        .filter(|_| version.starts_with("HTTP/"))
        .ok_or_else(|| errors::invalid_response(&format!("bad status line: {status_line}")))?;
    let reason = parts.next().unwrap_or("").to_string();
    let mut headers = Headers::new();
    for line in lines.filter(|l| !l.is_empty()) {
        if let Some((name, value)) = line.split_once(':') {
            headers.add(name.trim(), value.trim());
        }
    }
    Ok(ResponseHead {
        status,
        reason,
        headers,
    })
}

#[derive(Debug, PartialEq, Eq)]
enum ChunkState {
    SizeLine,
    Data(usize),
    DataEnd,
    Trailer,
    Done,
}

/// Incremental decoder for `Transfer-Encoding: chunked`.
#[derive(Debug)]
pub struct ChunkedDecoder {
    state: ChunkState,
    line: Vec<u8>,
}

impl Default for ChunkedDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkedDecoder {
    pub fn new() -> Self {
        Self {
            state: ChunkState::SizeLine,
            line: Vec::new(),
        }
    }

    pub fn is_done(&self) -> bool {
        self.state == ChunkState::Done
    }

    /// Decodes as much of `input` as possible: the payload and the number of input bytes consumed (bytes after the end are not).
    pub fn decode(&mut self, input: &[u8]) -> DeskResult<(Vec<u8>, usize)> {
        let mut payload = Vec::new();
        let mut index = 0;
        while index < input.len() {
            match self.state {
                ChunkState::SizeLine => {
                    if let Some(line) = self.take_line(input, &mut index) {
                        let text = String::from_utf8_lossy(&line).to_string();
                        let size_text = text.split(';').next().unwrap_or("").trim();
                        let size = usize::from_str_radix(size_text, 16).map_err(|_| {
                            errors::invalid_response(&format!("bad chunk size: {size_text}"))
                        })?;
                        self.state = if size == 0 {
                            ChunkState::Trailer
                        } else {
                            ChunkState::Data(size)
                        };
                    }
                }
                ChunkState::Data(remaining) => {
                    let take = remaining.min(input.len() - index);
                    payload.extend_from_slice(&input[index..index + take]);
                    index += take;
                    self.state = if remaining == take {
                        ChunkState::DataEnd
                    } else {
                        ChunkState::Data(remaining - take)
                    };
                }
                ChunkState::DataEnd => {
                    if let Some(line) = self.take_line(input, &mut index) {
                        if !line.is_empty() {
                            return Err(errors::invalid_response("missing chunk terminator"));
                        }
                        self.state = ChunkState::SizeLine;
                    }
                }
                ChunkState::Trailer => {
                    if let Some(line) = self.take_line(input, &mut index) {
                        if line.is_empty() {
                            self.state = ChunkState::Done;
                        }
                    }
                }
                ChunkState::Done => break,
            }
        }
        Ok((payload, index))
    }

    fn take_line(&mut self, input: &[u8], index: &mut usize) -> Option<Vec<u8>> {
        while *index < input.len() {
            let byte = input[*index];
            *index += 1;
            if byte == b'\n' {
                let mut line = std::mem::take(&mut self.line);
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                return Some(line);
            }
            self.line.push(byte);
            if self.line.len() > 8 * 1024 {
                self.line.drain(..self.line.len() - 8 * 1024);
            }
        }
        None
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Client

/// Closes the stream when dropped: cancellation by drop.
struct CloseOnDrop(Option<StreamHandle>);

impl CloseOnDrop {
    fn new(stream: StreamHandle) -> Self {
        Self(Some(stream))
    }

    fn stream(&self) -> &StreamHandle {
        self.0.as_ref().expect("armed")
    }

    /// Keeps the connection open (it is handed to the caller).
    fn disarm(mut self) {
        self.0 = None;
    }
}

impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        if let Some(stream) = &self.0 {
            stream.close();
        }
    }
}

/// A response whose body streams after the head.
pub struct StreamingResponse {
    pub head: ResponseHead,
    pub body: BodyStream,
}

/// The decoded body of a streaming response. Dropping it closes the connection.
pub struct BodyStream {
    guard: CloseOnDrop,
    parser: ResponseParser,
    pending: VecDeque<Vec<u8>>,
    ended: bool,
}

impl BodyStream {
    /// The next piece of body; `None` at the end of the response.
    pub async fn next(&mut self) -> DeskResult<Option<Vec<u8>>> {
        loop {
            if let Some(bytes) = self.pending.pop_front() {
                return Ok(Some(bytes));
            }
            if self.ended {
                return Ok(None);
            }
            let chunk = self.guard.stream().receive().await?;
            let events = match &chunk {
                Some(bytes) => self.parser.feed(bytes)?,
                None => self.parser.finish()?,
            };
            for event in events {
                match event {
                    Event::Body(bytes) if !bytes.is_empty() => self.pending.push_back(bytes),
                    Event::End => self.ended = true,
                    _ => {}
                }
            }
            if chunk.is_none() {
                self.ended = true;
            }
        }
    }

    /// Reads to the end (an error body).
    pub async fn collect(&mut self) -> DeskResult<Vec<u8>> {
        let mut all = Vec::new();
        while let Some(bytes) = self.next().await? {
            all.extend_from_slice(&bytes);
        }
        Ok(all)
    }
}

/// A connection taken over after `101 Switching Protocols`.
pub struct Hijacked {
    pub head: ResponseHead,
    pub stream: StreamHandle,
    /// Bytes that arrived with the response head.
    pub initial: Vec<u8>,
}

/// Minimal HTTP/1.1 client over a [`Transport`].
#[derive(Clone)]
pub struct HttpClient {
    transport: Arc<dyn Transport>,
    /// How long the engine may take to answer (for a stream: to send the head).
    pub request_timeout: Duration,
}

const MAX_BODY: usize = 32 * 1024 * 1024;

/// Reads one buffered response from a stream whose request was sent.
async fn read_response(stream: &StreamHandle, method: &str) -> DeskResult<HttpResponse> {
    let mut parser = ResponseParser::new(method);
    let mut head = None;
    let mut body = Vec::new();
    loop {
        let chunk = stream.receive().await?;
        let events = match &chunk {
            Some(bytes) => parser.feed(bytes)?,
            None => parser.finish()?,
        };
        for event in events {
            match event {
                Event::Head(h) => head = Some(h),
                Event::Body(bytes) => {
                    body.extend_from_slice(&bytes);
                    if body.len() > MAX_BODY {
                        return Err(errors::invalid_response("response body too large"));
                    }
                }
                Event::End => {
                    let head =
                        head.ok_or_else(|| errors::invalid_response("missing response head"))?;
                    return Ok(HttpResponse { head, body });
                }
            }
        }
        if chunk.is_none() {
            return Err(errors::connection_closed());
        }
    }
}

fn file_error(path: &std::path::Path, error: &std::io::Error) -> DeskError {
    DeskError::new(
        ErrorCode::InvalidInput,
        format!(
            "Cannot read {}: {}",
            path.display(),
            errors::io_reason(error)
        ),
    )
    .with_recovery("Choose the file again")
}

impl HttpClient {
    pub fn new(transport: Arc<dyn Transport>) -> Self {
        Self {
            transport,
            request_timeout: Duration::from_secs(30),
        }
    }

    pub fn with_request_timeout(mut self, timeout: Duration) -> Self {
        self.request_timeout = timeout;
        self
    }

    pub fn describe(&self) -> String {
        self.transport.describe()
    }

    /// Runs `work` against a new connection under a deadline; on timeout the connection is closed and the error says so.
    async fn within<T>(
        &self,
        limit: Duration,
        stream: &StreamHandle,
        work: impl std::future::Future<Output = DeskResult<T>>,
    ) -> DeskResult<T> {
        match with_timeout(limit, work).await {
            Some(result) => result,
            None => {
                stream.close();
                Err(errors::engine_timeout(limit))
            }
        }
    }

    /// Sends a request and buffers the body. `timeout` replaces the client's limit for slow actions (stop, restart).
    pub async fn send(
        &self,
        request: &HttpRequest,
        timeout: Option<Duration>,
    ) -> DeskResult<HttpResponse> {
        let stream = self.transport.connect().await?;
        let _guard = CloseOnDrop::new(stream.clone());
        let limit = timeout.unwrap_or(self.request_timeout);
        self.within(limit, &stream, async {
            stream.send(&request.encoded()).await?;
            read_response(&stream, &request.method).await
        })
        .await
    }

    /// Sends a request whose body is a file (`docker load`, a volume import): the head with `Content-Length`, then the file in pieces,
    /// calling `progress(sent, total)` after each piece. Then reads the answer (up to `answer_timeout`: the engine unpacks before it
    /// answers). When the engine answers early and closes (a refused upload), its answer is returned instead of a broken pipe.
    pub async fn upload(
        &self,
        request: &HttpRequest,
        file: &std::path::Path,
        answer_timeout: Duration,
        progress: &mut (dyn FnMut(i64, i64) + Send),
    ) -> DeskResult<HttpResponse> {
        use std::io::Read;
        let mut handle = std::fs::File::open(file).map_err(|e| file_error(file, &e))?;
        let total = handle.metadata().map_err(|e| file_error(file, &e))?.len();
        let mut request = request.clone();
        request.body = None;
        request.headers.add("Content-Length", &total.to_string());
        let stream = self.transport.connect().await?;
        let _guard = CloseOnDrop::new(stream.clone());
        self.within(
            self.request_timeout,
            &stream,
            stream.send(&request.encoded()),
        )
        .await?;
        let mut sent: u64 = 0;
        let mut buffer = vec![0u8; 64 * 1024];
        progress(0, total as i64);
        while sent < total {
            let read = handle.read(&mut buffer).map_err(|e| file_error(file, &e))?;
            if read == 0 {
                break;
            }
            if stream.send(&buffer[..read]).await.is_err() {
                // The engine closed on us: its answer says why.
                break;
            }
            sent += read as u64;
            progress(sent as i64, total as i64);
        }
        self.within(
            answer_timeout,
            &stream,
            read_response(&stream, &request.method),
        )
        .await
    }

    /// Sends a request whose body is another engine's answer, piped as it comes (`docker save` into `docker load`, a volume's tar into
    /// another volume): HTTP/1.1 chunked transfer, so nothing is held whole in memory or written to a file. `progress(sent)` gets the bytes
    /// sent so far. Then reads the answer (up to `answer_timeout`: the engine unpacks before it answers). When the engine answers early and
    /// closes (a refused upload), its answer is returned instead of a broken pipe. Dropping the future closes both connections.
    pub async fn upload_stream(
        &self,
        request: &HttpRequest,
        body: &mut BodyStream,
        answer_timeout: Duration,
        progress: &mut (dyn FnMut(i64) + Send),
    ) -> DeskResult<HttpResponse> {
        let mut request = request.clone();
        request.body = None;
        request.headers.add("Transfer-Encoding", "chunked");
        let stream = self.transport.connect().await?;
        let _guard = CloseOnDrop::new(stream.clone());
        self.within(
            self.request_timeout,
            &stream,
            stream.send(&request.encoded()),
        )
        .await?;
        let mut sent: i64 = 0;
        progress(0);
        while let Some(piece) = body.next().await? {
            let mut framed = format!("{:x}\r\n", piece.len()).into_bytes();
            framed.extend_from_slice(&piece);
            framed.extend_from_slice(b"\r\n");
            if stream.send(&framed).await.is_err() {
                // The engine closed on us: its answer says why.
                break;
            }
            sent += piece.len() as i64;
            progress(sent);
        }
        // The last chunk; a failure here is the same closed engine.
        let _ = stream.send(b"0\r\n\r\n").await;
        self.within(
            answer_timeout,
            &stream,
            read_response(&stream, &request.method),
        )
        .await
    }

    /// Sends a request and returns once the head arrived; the body streams afterwards.
    pub async fn stream(&self, request: &HttpRequest) -> DeskResult<StreamingResponse> {
        let stream = self.transport.connect().await?;
        let guard = CloseOnDrop::new(stream.clone());
        let (head, parser, pending, ended) = self
            .within(self.request_timeout, &stream, async {
                stream.send(&request.encoded()).await?;
                let mut parser = ResponseParser::new(&request.method);
                let mut pending = VecDeque::new();
                let mut ended = false;
                let mut head = None;
                while head.is_none() {
                    let chunk = stream.receive().await?;
                    let events = match &chunk {
                        Some(bytes) => parser.feed(bytes)?,
                        None => parser.finish()?,
                    };
                    for event in events {
                        match event {
                            Event::Head(h) => head = Some(h),
                            Event::Body(bytes) if !bytes.is_empty() => pending.push_back(bytes),
                            Event::Body(_) => {}
                            Event::End => ended = true,
                        }
                    }
                    if chunk.is_none() && head.is_none() {
                        return Err(errors::connection_closed());
                    }
                }
                Ok((head.expect("head set"), parser, pending, ended))
            })
            .await?;
        Ok(StreamingResponse {
            head,
            body: BodyStream {
                guard,
                parser,
                pending,
                ended,
            },
        })
    }

    /// Sends an upgrade request (`Connection: Upgrade`, `Upgrade: tcp`) and hands over the raw connection. Docker answers
    /// `101 UPGRADED` and then streams raw bytes both ways. Any other status is read and returned as a `DeskError`.
    pub async fn upgrade(&self, original: &HttpRequest) -> DeskResult<Hijacked> {
        let mut request = original.clone();
        request.headers.add("Connection", "Upgrade");
        request.headers.add("Upgrade", "tcp");
        let stream = self.transport.connect().await?;
        let guard = CloseOnDrop::new(stream.clone());
        let (head, initial, error_body) = self
            .within(self.request_timeout, &stream, async {
                stream.send(&request.encoded()).await?;
                let mut parser = ResponseParser::new(&request.method);
                let mut initial = Vec::new();
                let mut error_body = Vec::new();
                let mut head: Option<ResponseHead> = None;
                let mut ended = false;
                while !ended {
                    let chunk = stream.receive().await?;
                    let events = match &chunk {
                        Some(bytes) => parser.feed(bytes)?,
                        None => parser.finish()?,
                    };
                    for event in events {
                        match event {
                            Event::Head(h) => head = Some(h),
                            Event::Body(bytes) => {
                                if head.as_ref().is_some_and(|h| h.status == 101) {
                                    initial.extend(bytes)
                                } else {
                                    error_body.extend(bytes)
                                }
                            }
                            Event::End => ended = true,
                        }
                    }
                    if head
                        .as_ref()
                        .is_some_and(|h| h.status == 101 || h.status == 200)
                        || chunk.is_none()
                    {
                        break;
                    }
                }
                Ok((head, initial, error_body))
            })
            .await?;
        let head = head.ok_or_else(errors::connection_closed)?;
        if head.status != 101 && head.status != 200 {
            return Err(errors::docker_api(
                head.status,
                &errors::message_from_body(&error_body),
            ));
        }
        let initial = if head.status == 200 {
            error_body
        } else {
            initial
        };
        guard.disarm();
        Ok(Hijacked {
            head,
            stream,
            initial,
        })
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Engine API

/// Engine API version as `major.minor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ApiVersion(pub u32, pub u32);

impl ApiVersion {
    pub fn parse(text: &str) -> Option<Self> {
        let (a, b) = text.split_once('.')?;
        Some(Self(a.parse().ok()?, b.parse().ok()?))
    }
}

impl std::fmt::Display for ApiVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.0, self.1)
    }
}

/// The Docker Engine API of one target: versioned paths, JSON and stream plumbing. Every area builds its calls on this type.
pub struct DockerEngine {
    pub http: HttpClient,
    version: Mutex<Option<ApiVersion>>,
    version_requests: std::sync::atomic::AtomicUsize,
}

/// The API version this app is written against. Docker 25 to 29 accept it.
pub const PINNED_VERSION: ApiVersion = ApiVersion(1, 44);
/// The oldest API the adapters are written for (Docker 20.10).
pub const OLDEST_VERSION: ApiVersion = ApiVersion(1, 41);

impl DockerEngine {
    pub fn new(transport: Arc<dyn Transport>) -> Self {
        Self {
            http: HttpClient::new(transport),
            version: Mutex::new(None),
            version_requests: Default::default(),
        }
    }

    /// How many `/version` requests were sent (for tests).
    pub fn version_requests(&self) -> usize {
        self.version_requests
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Asks `/version` once and settles on `min(pinned, server's API version)`, never below the server's minimum.
    pub async fn negotiate(&self) -> DeskResult<ApiVersion> {
        if let Some(known) = *self.version.lock().unwrap() {
            return Ok(known);
        }
        self.version_requests
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let response = self
            .http
            .send(&HttpRequest::new("GET", "/version"), None)
            .await?;
        self.check(&response, &[200])?;
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Version {
            #[serde(rename = "ApiVersion")]
            api_version: Option<String>,
            #[serde(rename = "MinAPIVersion")]
            min_api_version: Option<String>,
        }
        let v: Version = decode(&response.body, "/version")?;
        let maximum = v
            .api_version
            .as_deref()
            .and_then(ApiVersion::parse)
            .unwrap_or(PINNED_VERSION);
        let minimum = v
            .min_api_version
            .as_deref()
            .and_then(ApiVersion::parse)
            .unwrap_or(ApiVersion(1, 24));
        if maximum < OLDEST_VERSION {
            return Err(errors::unsupported_engine(&format!(
                "API {maximum} is older than {OLDEST_VERSION}"
            )));
        }
        // Older engine: speak its newest version. Newer engine that dropped ours: speak its minimum.
        let chosen = PINNED_VERSION.min(maximum).max(minimum);
        *self.version.lock().unwrap() = Some(chosen);
        Ok(chosen)
    }

    /// A versioned path, e.g. `/v1.44/containers/json`.
    pub async fn path(&self, suffix: &str) -> DeskResult<String> {
        Ok(format!("/v{}{suffix}", self.negotiate().await?))
    }

    pub async fn send(
        &self,
        method: &str,
        suffix: &str,
        body: Option<Vec<u8>>,
        allowed: &[u16],
        timeout: Option<Duration>,
    ) -> DeskResult<HttpResponse> {
        let mut request = HttpRequest::new(method, self.path(suffix).await?);
        if let Some(body) = body {
            request = request
                .with_header("Content-Type", "application/json")
                .with_body(body);
        }
        let response = self.http.send(&request, timeout).await?;
        self.check(&response, allowed)?;
        Ok(response)
    }

    /// Sends a file as the body (`application/x-tar`), with `progress(sent, total)`. The answer is returned unchecked: the caller maps
    /// its status in its own words.
    pub async fn upload(
        &self,
        method: &str,
        suffix: &str,
        file: &std::path::Path,
        answer_timeout: Duration,
        progress: &mut (dyn FnMut(i64, i64) + Send),
    ) -> DeskResult<HttpResponse> {
        let request = HttpRequest::new(method, self.path(suffix).await?)
            .with_header("Content-Type", "application/x-tar");
        self.http
            .upload(&request, file, answer_timeout, progress)
            .await
    }

    pub async fn get_json<T: DeserializeOwned>(&self, suffix: &str) -> DeskResult<T> {
        let response = self.send("GET", suffix, None, &[200], None).await?;
        decode(&response.body, suffix)
    }

    pub async fn post_json<B: serde::Serialize>(
        &self,
        suffix: &str,
        body: &B,
        allowed: &[u16],
    ) -> DeskResult<HttpResponse> {
        let bytes =
            serde_json::to_vec(body).map_err(|e| errors::invalid_response(&e.to_string()))?;
        self.send("POST", suffix, Some(bytes), allowed, None).await
    }

    /// Sends the body of `body` (another engine's answer) as the request body, chunked, with `progress(sent)`. The answer is returned
    /// unchecked: the caller maps its status in its own words.
    pub async fn upload_stream(
        &self,
        method: &str,
        suffix: &str,
        content_type: &str,
        body: &mut BodyStream,
        answer_timeout: Duration,
        progress: &mut (dyn FnMut(i64) + Send),
    ) -> DeskResult<HttpResponse> {
        let request = HttpRequest::new(method, self.path(suffix).await?)
            .with_header("Content-Type", content_type);
        self.http
            .upload_stream(&request, body, answer_timeout, progress)
            .await
    }

    /// Opens a streaming request; an error status is read and returned as an error.
    pub async fn stream(&self, method: &str, suffix: &str) -> DeskResult<StreamingResponse> {
        let request = HttpRequest::new(method, self.path(suffix).await?);
        let mut response = self.http.stream(&request).await?;
        if response.head.status != 200 {
            let body = response.body.collect().await.unwrap_or_default();
            return Err(errors::docker_api(
                response.head.status,
                &errors::message_from_body(&body),
            ));
        }
        Ok(response)
    }

    pub fn check(&self, response: &HttpResponse, allowed: &[u16]) -> DeskResult<()> {
        if allowed.contains(&response.head.status) {
            Ok(())
        } else {
            Err(errors::docker_api(
                response.head.status,
                &errors::message_from_body(&response.body),
            ))
        }
    }
}

/// Decodes an Engine API payload (every field optional in the payload types, so engine drift does not break decoding).
pub fn decode<T: DeserializeOwned>(bytes: &[u8], endpoint: &str) -> DeskResult<T> {
    serde_json::from_slice(bytes).map_err(|e| errors::invalid_response(&format!("{endpoint}: {e}")))
}

/// Percent-encodes a query value; `+`, `&` and `=` must not reach the engine raw.
pub fn query_value(value: &str) -> String {
    encode(value, "-._~/:@")
}

/// Percent-encodes one path component.
pub fn escape(component: &str) -> String {
    encode(component, "-._~!$&'()*+,;=:@")
}

fn encode(value: &str, keep: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || keep.as_bytes().contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
