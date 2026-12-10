//! docker::archive: the `Archive` client trait (the Files tab) for a Docker target, over `GET /containers/{id}/archive?path=...`
//! (the engine answers with a tar stream), and the incremental tar reader it needs.
//!
//! Counterpart of `Sources/DeskEngine/Docker/Archive/*.swift`. A folder comes back as a tar of the folder and everything below it,
//! depth first. The listing keeps only the direct children and never holds content: the tar is read as it arrives and the connection
//! is closed once enough has been seen ([`MAX_SCANNED_ENTRIES`], [`LIST_TIME_LIMIT`]), so a huge tree costs time, not memory. A file
//! comes back as a tar of one entry; its bytes are kept up to the limit and the connection is closed after that.

use super::containers::{EngineSource, StaticEngines};
use super::http::{escape, query_value, DockerEngine, StreamingResponse};
use super::stats::support::{epoch, natural_cmp};
use super::transport::with_timeout;
use async_trait::async_trait;
use desk_model::clients::Archive;
use desk_model::*;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Upper bound on entries looked at for one listing.
pub const MAX_SCANNED_ENTRIES: usize = 100_000;
/// How long one listing may scan.
pub const LIST_TIME_LIMIT: Duration = Duration::from_secs(20);
const MAX_LINK_HOPS: usize = 8;

// ---------------------------------------------------------------------------------------------------------------------------------
// Tar

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TarKind {
    File,
    Directory,
    Symlink,
    Hardlink,
    Other,
}

/// One entry header of a tar archive (ustar, GNU long names and pax records are understood).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TarEntry {
    pub name: String,
    pub kind: TarKind,
    pub size: i64,
    pub mode: u32,
    pub modified: i64,
    pub link_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TarEvent {
    Entry(TarEntry),
    Data(Vec<u8>),
    EndEntry,
}

enum TarState {
    Header,
    Content {
        remaining: i64,
        padding: usize,
    },
    Meta {
        remaining: i64,
        padding: usize,
        kind: u8,
    },
    SkipPadding(usize),
    Ended,
}

/// An incremental tar parser: feed it pieces of any size, it reports headers and the content bytes of each entry. Content is handed on
/// as it arrives, never collected, so a large file costs no memory here.
pub struct TarReader {
    buffer: Vec<u8>,
    state: TarState,
    pending_name: Option<String>,
    pending_link: Option<String>,
    pending_pax: HashMap<String, String>,
    meta: Vec<u8>,
    in_entry: bool,
}

impl Default for TarReader {
    fn default() -> Self {
        Self::new()
    }
}

impl TarReader {
    pub fn new() -> Self {
        Self {
            buffer: Vec::new(),
            state: TarState::Header,
            pending_name: None,
            pending_link: None,
            pending_pax: HashMap::new(),
            meta: Vec::new(),
            in_entry: false,
        }
    }

    pub fn is_finished(&self) -> bool {
        matches!(self.state, TarState::Ended)
    }

    pub fn feed(&mut self, data: &[u8]) -> Vec<TarEvent> {
        self.buffer.extend_from_slice(data);
        let mut events = Vec::new();
        let mut at = 0usize; // bytes of `buffer` already used
        loop {
            let available = self.buffer.len() - at;
            match &self.state {
                TarState::Ended => {
                    self.buffer.clear();
                    return events;
                }
                TarState::Header => {
                    if available < 512 {
                        break;
                    }
                    let block: Vec<u8> = self.buffer[at..at + 512].to_vec();
                    at += 512;
                    if block.iter().all(|b| *b == 0) {
                        self.state = TarState::Ended;
                        continue;
                    }
                    let Some(mut entry) = parse_header(&block) else {
                        self.state = TarState::Ended;
                        continue;
                    };
                    let kind = block[156];
                    let padding = ((512 - entry.size % 512) % 512) as usize;
                    if matches!(kind, b'L' | b'K' | b'x' | b'g') {
                        self.meta.clear();
                        self.state = TarState::Meta {
                            remaining: entry.size,
                            padding,
                            kind,
                        };
                        continue;
                    }
                    if let Some(name) = self
                        .pending_pax
                        .get("path")
                        .cloned()
                        .or(self.pending_name.take())
                    {
                        entry.name = name;
                    }
                    if let Some(link) = self
                        .pending_pax
                        .get("linkpath")
                        .cloned()
                        .or(self.pending_link.take())
                    {
                        entry.link_name = link;
                    }
                    if let Some(size) = self.pending_pax.get("size").and_then(|s| s.parse().ok()) {
                        entry.size = size;
                    }
                    self.pending_name = None;
                    self.pending_link = None;
                    self.pending_pax.clear();
                    let content = if entry.kind == TarKind::File {
                        entry.size
                    } else {
                        0
                    };
                    let pad = ((512 - content % 512) % 512) as usize;
                    let (kind_not_file, size) = (entry.kind != TarKind::File, entry.size);
                    events.push(TarEvent::Entry(entry));
                    if content == 0 {
                        events.push(TarEvent::EndEntry);
                        self.state = TarState::Header;
                        // Non-file entries may still carry data blocks (rare): skip them.
                        if kind_not_file && size > 0 {
                            self.in_entry = false;
                            self.state = TarState::Content {
                                remaining: size,
                                padding: ((512 - size % 512) % 512) as usize,
                            };
                        }
                    } else {
                        self.in_entry = true;
                        self.state = TarState::Content {
                            remaining: content,
                            padding: pad,
                        };
                    }
                }
                TarState::Content { remaining, padding } => {
                    if available == 0 {
                        break;
                    }
                    let (remaining, padding) = (*remaining, *padding);
                    let take = (available as i64).min(remaining) as usize;
                    if self.in_entry {
                        events.push(TarEvent::Data(self.buffer[at..at + take].to_vec()));
                    }
                    at += take;
                    let left = remaining - take as i64;
                    if left == 0 {
                        if self.in_entry {
                            events.push(TarEvent::EndEntry);
                            self.in_entry = false;
                        }
                        self.state = if padding > 0 {
                            TarState::SkipPadding(padding)
                        } else {
                            TarState::Header
                        };
                    } else {
                        self.state = TarState::Content {
                            remaining: left,
                            padding,
                        };
                    }
                }
                TarState::Meta {
                    remaining,
                    padding,
                    kind,
                } => {
                    let (remaining, padding, kind) = (*remaining, *padding, *kind);
                    if available == 0 && remaining > 0 {
                        break;
                    }
                    let take = (available as i64).min(remaining) as usize;
                    self.meta.extend_from_slice(&self.buffer[at..at + take]);
                    at += take;
                    let left = remaining - take as i64;
                    if left > 0 {
                        self.state = TarState::Meta {
                            remaining: left,
                            padding,
                            kind,
                        };
                        continue;
                    }
                    match kind {
                        b'L' => self.pending_name = Some(c_string(&self.meta)),
                        b'K' => self.pending_link = Some(c_string(&self.meta)),
                        b'x' => {
                            for (k, v) in parse_pax(&self.meta) {
                                self.pending_pax.insert(k, v);
                            }
                        }
                        _ => {}
                    }
                    self.state = if padding > 0 {
                        TarState::SkipPadding(padding)
                    } else {
                        TarState::Header
                    };
                }
                TarState::SkipPadding(count) => {
                    if available == 0 {
                        break;
                    }
                    let count = *count;
                    let take = count.min(available);
                    at += take;
                    self.state = if take == count {
                        TarState::Header
                    } else {
                        TarState::SkipPadding(count - take)
                    };
                }
            }
        }
        self.buffer.drain(..at);
        events
    }
}

fn c_string(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn number(field: &[u8]) -> i64 {
    if field.first().is_some_and(|b| b & 0x80 != 0) {
        // GNU base-256 for very large sizes.
        let mut value = (field[0] & 0x7F) as i64;
        for byte in &field[1..] {
            value = (value << 8) | *byte as i64;
        }
        return value;
    }
    let text = c_string(field);
    i64::from_str_radix(text.trim(), 8).unwrap_or(0)
}

fn parse_header(block: &[u8]) -> Option<TarEntry> {
    let mut name = c_string(&block[0..100]);
    if c_string(&block[257..263]).starts_with("ustar") {
        let prefix = c_string(&block[345..500]);
        if !prefix.is_empty() {
            name = format!("{prefix}/{name}");
        }
    }
    let type_flag = block[156];
    if name.is_empty() && !matches!(type_flag, b'L' | b'x' | b'g' | b'K') {
        return None;
    }
    let kind = match type_flag {
        0 | b'0' | b'7' => {
            if name.ends_with('/') {
                TarKind::Directory
            } else {
                TarKind::File
            }
        }
        b'5' => TarKind::Directory,
        b'2' => TarKind::Symlink,
        b'1' => TarKind::Hardlink,
        _ => TarKind::Other,
    };
    Some(TarEntry {
        name,
        kind,
        size: number(&block[124..136]),
        mode: number(&block[100..108]) as u32,
        modified: number(&block[136..148]),
        link_name: c_string(&block[157..257]),
    })
}

/// Pax records: `<length> <key>=<value>\n`.
fn parse_pax(data: &[u8]) -> Vec<(String, String)> {
    let mut result = Vec::new();
    let mut index = 0;
    while index < data.len() {
        let Some(space) = data[index..]
            .iter()
            .position(|b| *b == b' ')
            .map(|p| p + index)
        else {
            break;
        };
        let Some(length) = std::str::from_utf8(&data[index..space])
            .ok()
            .and_then(|t| t.parse::<usize>().ok())
            .filter(|l| *l > 0 && index + l <= data.len())
        else {
            break;
        };
        let record = &data[space + 1..index + length - 1];
        if let Some(equals) = record.iter().position(|b| *b == b'=') {
            result.push((
                String::from_utf8_lossy(&record[..equals]).into_owned(),
                String::from_utf8_lossy(&record[equals + 1..]).into_owned(),
            ));
        }
        index += length;
    }
    result
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Names

/// `/a/./b/../c` is `/a/c`.
pub fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("/{}", parts.join("/"))
}

fn trim(name: &str) -> String {
    let mut name = name;
    while let Some(rest) = name.strip_prefix("./") {
        name = rest;
    }
    let mut name = name.to_string();
    while name.ends_with('/') && name.len() > 1 {
        name.pop();
    }
    name
}

/// The part of `name` below `root`; none when it is not below it. A root of `/`, `.` or empty means the whole name.
fn relative_name(name: &str, root: &str) -> Option<String> {
    let name = trim(name);
    if ["", ".", "/"].contains(&root) {
        return Some(name.strip_prefix('/').unwrap_or(&name).to_string());
    }
    name.strip_prefix(&format!("{root}/")).map(str::to_string)
}

fn parent_of(path: &str) -> String {
    match path.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(at) => path[..at].to_string(),
    }
}

/// `-rw-r--r--` style.
pub fn mode_string(mode: u32, kind: FileKind) -> String {
    let lead = match kind {
        FileKind::Directory => 'd',
        FileKind::Symlink => 'l',
        FileKind::File => '-',
        FileKind::Other => '?',
    };
    let bits: Vec<char> = "rwxrwxrwx".chars().collect();
    let mut text = String::from(lead);
    for (index, bit) in bits.iter().enumerate() {
        text.push(if mode & (1 << (8 - index)) != 0 {
            *bit
        } else {
            '-'
        });
    }
    text
}

fn file_entry(entry: &TarEntry, name: &str, parent: &str, path: Option<&str>) -> FileEntry {
    let kind = match entry.kind {
        TarKind::Directory => FileKind::Directory,
        TarKind::File | TarKind::Hardlink => FileKind::File,
        TarKind::Symlink => FileKind::Symlink,
        TarKind::Other => FileKind::Other,
    };
    FileEntry {
        path: path.map(str::to_string).unwrap_or_else(|| {
            if parent == "/" {
                format!("/{name}")
            } else {
                format!("{parent}/{name}")
            }
        }),
        name: name.to_string(),
        kind,
        size: if entry.kind == TarKind::Directory {
            0
        } else {
            entry.size
        },
        modified: Some(epoch(entry.modified)),
        mode: mode_string(entry.mode, kind),
        link_target: (entry.kind == TarKind::Symlink).then(|| entry.link_name.clone()),
    }
}

/// Folders first, then names in order.
fn sort_entries(entries: &mut [FileEntry]) {
    entries.sort_by(|a, b| {
        (b.kind == FileKind::Directory)
            .cmp(&(a.kind == FileKind::Directory))
            .then_with(|| natural_cmp(&a.name, &b.name))
    });
}

fn not_found(path: &str) -> DeskError {
    DeskError::new(
        ErrorCode::InvalidInput,
        format!("{path} was not found in the container"),
    )
    .with_recovery("Check the path")
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The client

/// Files inside the containers of Docker targets.
#[derive(Clone)]
pub struct DockerArchive {
    engines: Arc<dyn EngineSource>,
    max_scanned: usize,
    time_limit: Duration,
}

struct Scan {
    root_kind: Option<TarKind>,
    listing: FileListing,
}

enum ReadOnce {
    Data(Vec<u8>),
    Link(String),
}

impl DockerArchive {
    pub fn new(engines: Arc<dyn EngineSource>) -> Self {
        Self {
            engines,
            max_scanned: MAX_SCANNED_ENTRIES,
            time_limit: LIST_TIME_LIMIT,
        }
    }

    pub fn with_static(engines: StaticEngines) -> Self {
        Self::new(Arc::new(engines))
    }

    /// Lower limits for a listing (tests, and slow engines).
    pub fn with_limits(mut self, max_scanned: usize, time_limit: Duration) -> Self {
        self.max_scanned = max_scanned;
        self.time_limit = time_limit;
        self
    }

    fn engine(&self, target: &TargetId) -> DeskResult<Arc<DockerEngine>> {
        self.engines.engine(target)
    }

    /// Opens the tar of `path` in a container; the engine's errors in the words of this feature.
    async fn get(engine: &DockerEngine, id: &str, path: &str) -> DeskResult<StreamingResponse> {
        engine
            .stream(
                "GET",
                &format!(
                    "/containers/{}/archive?path={}",
                    escape(id),
                    query_value(path)
                ),
            )
            .await
            .map_err(|error| match error.code {
                ErrorCode::ContainerNotFound => {
                    let lower = error.message.to_lowercase();
                    if lower.contains("no such container") {
                        DeskError::new(
                            ErrorCode::ContainerNotFound,
                            format!("No container named or numbered {id}"),
                        )
                        .with_recovery("List the containers to see their names")
                    } else {
                        not_found(path)
                    }
                }
                // Docker's 404 with a message that does not start with its container wording still names a path.
                ErrorCode::InvalidInput
                    if error.message.to_lowercase().contains("could not find") =>
                {
                    not_found(path)
                }
                ErrorCode::InUse => DeskError::new(
                    ErrorCode::CommandFailed,
                    format!("The container {id} is not running"),
                )
                .with_recovery("Start the container first"),
                _ => error,
            })
    }

    async fn scan(
        &self,
        engine: &DockerEngine,
        id: &str,
        path: &str,
        request: &str,
    ) -> DeskResult<Scan> {
        let mut response = Self::get(engine, id, request).await?;
        let started = Instant::now();
        let mut reader = TarReader::new();
        let mut root: Option<String> = None;
        let mut root_entry: Option<TarEntry> = None;
        let mut entries: Vec<FileEntry> = Vec::new();
        let mut scanned = 0usize;
        let mut truncated = false;
        'outer: loop {
            let remaining = self.time_limit.saturating_sub(started.elapsed());
            let piece = match with_timeout(
                remaining.max(Duration::from_millis(1)),
                response.body.next(),
            )
            .await
            {
                Some(piece) => piece?,
                None => {
                    truncated = true;
                    break 'outer;
                }
            };
            let Some(piece) = piece else { break };
            for event in reader.feed(&piece) {
                if let TarEvent::Entry(entry) = event {
                    scanned += 1;
                    if root.is_none() {
                        root = Some(trim(&entry.name));
                        root_entry = Some(entry);
                        continue;
                    }
                    if root_entry.as_ref().map(|e| e.kind) != Some(TarKind::Directory) {
                        continue;
                    }
                    let Some(relative) = relative_name(&entry.name, root.as_deref().unwrap_or(""))
                    else {
                        continue;
                    };
                    if relative.is_empty() || relative.contains('/') {
                        continue;
                    }
                    entries.push(file_entry(&entry, &relative, path, None));
                    if scanned >= self.max_scanned {
                        // Checked per entry: one read can hold the whole tar, and the limit must still hold.
                        truncated = true;
                        break 'outer;
                    }
                }
            }
            if reader.is_finished() {
                break;
            }
            if scanned >= self.max_scanned || started.elapsed() > self.time_limit {
                truncated = true;
                break;
            }
        }
        let Some(root_entry) = root_entry else {
            return Err(not_found(path));
        };
        match root_entry.kind {
            TarKind::Symlink => Ok(Scan {
                root_kind: Some(TarKind::Symlink),
                listing: FileListing::default(),
            }),
            TarKind::Directory => {
                sort_entries(&mut entries);
                Ok(Scan {
                    root_kind: Some(TarKind::Directory),
                    listing: FileListing { entries, truncated },
                })
            }
            kind => {
                // A single file: shown as its own entry, like `ls file`, with its own size, mode and time.
                let name = trim(root.as_deref().unwrap_or(""))
                    .rsplit('/')
                    .next()
                    .map(str::to_string)
                    .unwrap_or_else(|| path.to_string());
                Ok(Scan {
                    root_kind: Some(kind),
                    listing: FileListing {
                        entries: vec![file_entry(&root_entry, &name, &parent_of(path), Some(path))],
                        truncated: false,
                    },
                })
            }
        }
    }

    async fn read_once(
        &self,
        engine: &DockerEngine,
        id: &str,
        path: &str,
        max_bytes: usize,
    ) -> DeskResult<ReadOnce> {
        let mut response = Self::get(engine, id, path).await?;
        let mut reader = TarReader::new();
        let mut data: Vec<u8> = Vec::new();
        let mut first: Option<TarEntry> = None;
        'outer: while let Some(piece) = response.body.next().await? {
            for event in reader.feed(&piece) {
                match event {
                    TarEvent::Entry(entry) => {
                        if first.is_none() {
                            match entry.kind {
                                TarKind::Directory => {
                                    return Err(DeskError::new(
                                        ErrorCode::InvalidInput,
                                        format!("{path} is a folder, not a file"),
                                    )
                                    .with_recovery("List it instead"))
                                }
                                TarKind::Symlink => return Ok(ReadOnce::Link(entry.link_name)),
                                TarKind::File => {}
                                _ => {
                                    return Err(DeskError::new(
                                        ErrorCode::InvalidInput,
                                        format!("{path} is not a regular file"),
                                    ))
                                }
                            }
                            first = Some(entry);
                        } else {
                            break 'outer;
                        }
                    }
                    TarEvent::Data(chunk) => {
                        if data.len() < max_bytes {
                            let room = max_bytes - data.len();
                            data.extend_from_slice(&chunk[..chunk.len().min(room)]);
                        }
                        if data.len() >= max_bytes {
                            break 'outer;
                        }
                    }
                    TarEvent::EndEntry => {}
                }
            }
            if reader.is_finished() {
                break;
            }
        }
        if first.is_none() {
            return Err(not_found(path));
        }
        Ok(ReadOnce::Data(data))
    }
}

#[async_trait]
impl Archive for DockerArchive {
    async fn list(&self, target: &TargetId, id: &str, path: &str) -> DeskResult<Vec<FileEntry>> {
        Ok(self.listing(target, id, path).await?.entries)
    }

    /// The direct children of a folder. `truncated` is true when the scan stopped at the limit before the end of the tar (the tar is
    /// depth first, so later direct children may be missing). A path that is a symbolic link is followed (the engine archives the link
    /// itself unless the path ends in `/.`).
    async fn listing(&self, target: &TargetId, id: &str, path: &str) -> DeskResult<FileListing> {
        let engine = self.engine(target)?;
        let path = normalize(path);
        let mut request = path.clone();
        let mut followed = false;
        loop {
            let scan = self.scan(&engine, id, &path, &request).await?;
            if scan.root_kind == Some(TarKind::Symlink) && !followed {
                followed = true;
                request = if path == "/" {
                    "/.".to_string()
                } else {
                    format!("{path}/.")
                };
                continue;
            }
            return Ok(scan.listing);
        }
    }

    /// The first `max_bytes` of a file. Follows a link to its target.
    async fn read(
        &self,
        target: &TargetId,
        id: &str,
        path: &str,
        max_bytes: usize,
    ) -> DeskResult<Vec<u8>> {
        let engine = self.engine(target)?;
        let mut current = normalize(path);
        for _ in 0..MAX_LINK_HOPS {
            match self.read_once(&engine, id, &current, max_bytes).await? {
                ReadOnce::Data(data) => return Ok(data),
                ReadOnce::Link(link) => {
                    current = if link.starts_with('/') {
                        normalize(&link)
                    } else {
                        normalize(&format!("{}/{link}", parent_of(&current)))
                    };
                }
            }
        }
        Err(DeskError::new(
            ErrorCode::InvalidInput,
            format!("Too many links to follow for {path}"),
        ))
    }
}
