//! docker::images: the `Images` client trait for a Docker target: list with in-use counts and architectures, pull with progress per
//! layer, remove, prune, load from a file with upload progress, the scratch containers of the Files tab, and Docker Hub search and
//! tags behind a [`HubClient`] that tests fake.
//!
//! Counterpart of `Sources/DeskEngine/Docker/Images/*.swift` (words, limits and error handling are the Swift engine's).

use super::containers::{EngineSource, StaticEngines};
use super::http::{escape, query_value, DockerEngine, HttpRequest};
use super::stats::support::{date, epoch, error_message, join_all, raw, spawn_stream};
use super::volumes::HELPER_LABEL;
use async_trait::async_trait;
use desk_model::clients::{EventStream, Images};
use desk_model::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// A delete or a prune of a big image set may take minutes; past the default 30 s the app would call it a timeout while the engine
/// keeps deleting.
const LONG_TIMEOUT: Duration = Duration::from_secs(600);
/// How many images are inspected at once for their architecture.
const INSPECT_BATCH: usize = 8;

// ---------------------------------------------------------------------------------------------------------------------------------
// Image references

/// A Docker image reference: `[registry/]repository[:tag][@digest]`, with Docker's grammar: lowercase path components, an optional
/// registry host (a first component with a dot or a port, or `localhost`), tags of up to 128 word characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ImageReference {
    /// Repository including its registry host, e.g. `nginx` or `ghcr.io/owner/app`.
    pub repository: String,
    pub tag: Option<String>,
    /// Content digest, e.g. `sha256:...`; wins over the tag.
    pub digest: Option<String>,
}

/// The tag Docker assumes when none is given.
pub const DEFAULT_TAG: &str = "latest";

impl ImageReference {
    pub fn parse(text: &str) -> Option<Self> {
        let mut rest = text.trim().to_string();
        if rest.is_empty() {
            return None;
        }
        let mut digest = None;
        if let Some(at) = rest.find('@') {
            let value = rest[at + 1..].to_string();
            if !is_digest(&value) {
                return None;
            }
            digest = Some(value);
            rest.truncate(at);
        }
        let mut tag = None;
        let last_slash = rest.rfind('/');
        if let Some(colon) = rest.rfind(':') {
            if last_slash.is_none_or(|s| colon > s) {
                let value = rest[colon + 1..].to_string();
                if !is_tag(&value) {
                    return None;
                }
                tag = Some(value);
                rest.truncate(colon);
            }
        }
        if !is_valid_repository(&rest) {
            return None;
        }
        Some(Self {
            repository: rest,
            tag,
            digest,
        })
    }

    /// `(fromImage, tag)` of a pull. The tag is never empty: an empty tag makes Docker pull every tag of the repository.
    pub fn pull_parameters(&self) -> (String, String) {
        (
            self.repository.clone(),
            self.digest
                .clone()
                .or_else(|| self.tag.clone())
                .unwrap_or_else(|| DEFAULT_TAG.to_string()),
        )
    }

    /// Namespace and name on Docker Hub (`library` for official images); none for other registries.
    pub fn docker_hub_repository(&self) -> Option<(String, String)> {
        let mut parts: Vec<&str> = self.repository.split('/').collect();
        if is_registry_host(parts[0]) {
            if !["docker.io", "index.docker.io", "registry-1.docker.io"].contains(&parts[0]) {
                return None;
            }
            parts.remove(0);
        }
        match parts.as_slice() {
            [name] => Some(("library".into(), (*name).into())),
            [namespace, name] => Some(((*namespace).into(), (*name).into())),
            _ => None,
        }
    }
}

impl std::fmt::Display for ImageReference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.digest {
            Some(digest) => write!(f, "{}@{digest}", self.repository),
            None => write!(
                f,
                "{}:{}",
                self.repository,
                self.tag.as_deref().unwrap_or(DEFAULT_TAG)
            ),
        }
    }
}

fn is_registry_host(component: &str) -> bool {
    component.contains('.') || component.contains(':') || component == "localhost"
}

/// `[a-z0-9]+(?:[.+_-][a-z0-9]+)*:[a-fA-F0-9]{32,}`
fn is_digest(text: &str) -> bool {
    let Some((algorithm, hex)) = text.split_once(':') else {
        return false;
    };
    hex.len() >= 32
        && hex.chars().all(|c| c.is_ascii_hexdigit())
        && !algorithm.is_empty()
        && algorithm.split(['.', '+', '_', '-']).all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// `[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}`
fn is_tag(text: &str) -> bool {
    let mut chars = text.chars();
    text.len() <= 128
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
}

/// `[A-Za-z0-9](?:[A-Za-z0-9.-]*[A-Za-z0-9])?(?::[0-9]+)?`
fn is_registry(text: &str) -> bool {
    let (host, port) = match text.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (text, None),
    };
    if port.is_some_and(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit())) {
        return false;
    }
    let bytes = host.as_bytes();
    !bytes.is_empty()
        && bytes[0].is_ascii_alphanumeric()
        && bytes[bytes.len() - 1].is_ascii_alphanumeric()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// `[a-z0-9]+(?:(?:[._]|__|-+)[a-z0-9]+)*`
fn is_path_component(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let word = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    if chars.is_empty() || !word(chars[0]) || !word(chars[chars.len() - 1]) {
        return false;
    }
    let mut i = 0;
    while i < chars.len() {
        if word(chars[i]) {
            i += 1;
            continue;
        }
        // A separator run: one `.` or `_`, `__`, or dashes; always followed by a word character.
        let start = i;
        while i < chars.len() && !word(chars[i]) {
            i += 1;
        }
        let run: String = chars[start..i].iter().collect();
        let ok = run == "." || run == "_" || run == "__" || run.chars().all(|c| c == '-');
        if !ok {
            return false;
        }
    }
    true
}

fn is_valid_repository(text: &str) -> bool {
    let mut components: Vec<&str> = text.split('/').collect();
    if components[0].is_empty() {
        return false;
    }
    if components.len() > 1 && is_registry_host(components[0]) {
        if !is_registry(components[0]) {
            return false;
        }
        components.remove(0);
    }
    components.iter().all(|c| is_path_component(c))
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Docker Hub

/// One answer of an HTTPS GET.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HubResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

/// Fetches an HTTPS resource for Docker Hub's catalogue. The app uses [`CurlHub`]; tests script the answers
/// (the real Docker Hub is never reached from a test).
#[async_trait]
pub trait HubClient: Send + Sync {
    /// A `GET` that asks for JSON. A network failure is an `Err`; any HTTP status is an `Ok`.
    async fn get(&self, url: &str) -> DeskResult<HubResponse>;
}

/// A Hub that is not reachable (a computer with no network; `DESK_FAKE_HUB=offline`).
pub struct OfflineHub;

#[async_trait]
impl HubClient for OfflineHub {
    async fn get(&self, _url: &str) -> DeskResult<HubResponse> {
        Err(hub_unavailable("Docker Hub is not reachable"))
    }
}

/// Docker Hub over the `curl` program (HTTPS without a TLS library in this crate; the TLS client of the TCP transport can replace it).
pub struct CurlHub;

#[async_trait]
impl HubClient for CurlHub {
    async fn get(&self, url: &str) -> DeskResult<HubResponse> {
        let url = url.to_string();
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let output = std::process::Command::new("curl")
                .args([
                    "-sS",
                    "--max-time",
                    "15",
                    "-H",
                    "Accept: application/json",
                    "-w",
                    "\n%{http_code}",
                    &url,
                ])
                .output();
            let _ = tx.send_blocking(output);
        });
        let output = rx
            .recv()
            .await
            .ok()
            .and_then(|o| o.ok())
            .filter(|o| o.status.success())
            .ok_or_else(|| hub_unavailable("Docker Hub is not reachable"))?;
        let mut body = output.stdout;
        let cut = body.iter().rposition(|b| *b == b'\n').unwrap_or(0);
        let status = std::str::from_utf8(&body[cut..])
            .ok()
            .and_then(|s| s.trim().parse::<u16>().ok())
            .ok_or_else(|| hub_unavailable("Docker Hub sent an answer this app cannot read"))?;
        body.truncate(cut);
        Ok(HubResponse { status, body })
    }
}

fn hub_unavailable(message: &str) -> DeskError {
    DeskError::new(ErrorCode::CommandFailed, message)
        .with_recovery("Check the internet connection; the images on the machine still work")
}

fn hub_rate_limited() -> DeskError {
    DeskError::new(ErrorCode::CommandFailed, "Docker Hub is limiting requests")
        .with_recovery("Wait a minute and try again")
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct HubSearchRow {
    repo_name: Option<String>,
    short_description: Option<String>,
    star_count: Option<u32>,
    is_official: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct HubSearchPage {
    results: Vec<HubSearchRow>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct HubPlatform {
    os: Option<String>,
    architecture: Option<String>,
    variant: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct HubTagRow {
    name: String,
    last_updated: Option<String>,
    images: Option<Vec<HubPlatform>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct HubTagPage {
    results: Vec<HubTagRow>,
}

/// Exact name match first, then official images, then by stars.
fn rank(results: &mut [HubImage], term: &str) {
    let wanted = term.trim().to_lowercase();
    let library = format!("library/{wanted}");
    let exact = |r: &HubImage| r.name == wanted || r.name == library;
    results.sort_by(|a, b| {
        exact(b)
            .cmp(&exact(a))
            .then(b.official.cmp(&a.official))
            .then(b.stars.cmp(&a.stars))
            .then_with(|| a.name.cmp(&b.name))
    });
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Payloads

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiImage {
    #[serde(rename = "Id")]
    id: String,
    #[serde(rename = "RepoTags")]
    repo_tags: Option<Vec<String>>,
    #[serde(rename = "Created")]
    created: Option<i64>,
    #[serde(rename = "Size")]
    size: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiContainerRef {
    #[serde(rename = "ImageID")]
    image_id: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiImageInspect {
    #[serde(rename = "Architecture")]
    architecture: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiPruneItem {
    #[serde(rename = "Untagged")]
    untagged: Option<String>,
    #[serde(rename = "Deleted")]
    deleted: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiPrune {
    #[serde(rename = "ImagesDeleted")]
    images_deleted: Option<Vec<ApiPruneItem>>,
    #[serde(rename = "SpaceReclaimed")]
    space_reclaimed: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct LoadLine {
    stream: Option<String>,
    error: Option<String>,
    #[serde(rename = "errorDetail")]
    error_detail: Option<LoadDetail>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct LoadDetail {
    message: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PullLine {
    id: Option<String>,
    status: Option<String>,
    error: Option<String>,
    #[serde(rename = "progressDetail")]
    progress_detail: Option<PullDetail>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PullDetail {
    current: Option<i64>,
    total: Option<i64>,
}

#[derive(Deserialize)]
struct Created {
    #[serde(rename = "Id")]
    id: String,
}

/// An image id names its content, so the architecture found for it is kept for good (as the Swift engine does).
fn architecture_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// One message of the pull stream, in the words of the Images page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PullMessage {
    Progress(PullProgress),
    Error(String),
}

/// Splits the pull stream into messages: one JSON object per line, lines end in CRLF, and network chunks split lines anywhere.
#[derive(Default)]
pub struct PullDecoder(Vec<u8>);

impl PullDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Vec<PullMessage> {
        self.0.extend_from_slice(bytes);
        let mut messages = Vec::new();
        while let Some(at) = self.0.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.0.drain(..=at).collect();
            messages.extend(Self::decode(&line[..line.len() - 1]));
        }
        messages
    }

    pub fn flush(&mut self) -> Vec<PullMessage> {
        let rest = std::mem::take(&mut self.0);
        Self::decode(&rest).into_iter().collect()
    }

    fn decode(line: &[u8]) -> Option<PullMessage> {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() {
            return None;
        }
        let parsed: PullLine = serde_json::from_slice(line).ok()?;
        if let Some(error) = parsed.error {
            return Some(PullMessage::Error(error));
        }
        let status = parsed.status?;
        // "Pulling from library/redis" carries the tag as id: that is an overall line, not a layer.
        let is_layer = parsed.id.is_some() && !status.starts_with("Pulling from");
        let detail = parsed.progress_detail.unwrap_or_default();
        Some(PullMessage::Progress(PullProgress {
            layer: if is_layer { parsed.id } else { None },
            status,
            current_bytes: detail.current,
            total_bytes: detail.total.filter(|t| *t > 0),
        }))
    }
}

/// Colima Desk v0.1 does not send registry credentials (X-Registry-Auth): private images cannot be pulled from the app.
const PULL_RECOVERY: &str = "Check the name and the tag. Private registries need a sign-in, which Colima Desk does not support in v0.1";

fn pull_error(message: &str) -> DeskError {
    let lower = message.to_lowercase();
    if [
        "not found",
        "does not exist",
        "access denied",
        "manifest unknown",
    ]
    .iter()
    .any(|w| lower.contains(w))
    {
        DeskError::new(ErrorCode::ImageNotFound, message).with_recovery(PULL_RECOVERY)
    } else {
        DeskError::new(ErrorCode::CommandFailed, message)
    }
}

/// The references in a load answer (`{"stream":"Loaded image: redis:7\n"}` lines); an `error` line is an error in plain words.
pub fn loaded_references(body: &[u8]) -> DeskResult<Vec<String>> {
    let mut made = Vec::new();
    for line in body.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        let Ok(message) = serde_json::from_slice::<LoadLine>(line) else {
            continue;
        };
        if let Some(error) = message
            .error
            .or(message.error_detail.and_then(|d| d.message))
        {
            return Err(DeskError::new(
                ErrorCode::InvalidInput,
                format!("Docker could not load this file: {error}"),
            )
            .with_recovery("Choose an archive made by docker save"));
        }
        for text in message.stream.unwrap_or_default().split('\n') {
            for prefix in ["Loaded image: ", "Loaded image ID: "] {
                if let Some(rest) = text.strip_prefix(prefix) {
                    made.push(rest.trim().to_string());
                }
            }
        }
    }
    Ok(made)
}

/// An error answer of an image call, in the words of the Images page.
fn api_error(status: u16, message: &str, subject: Option<&str>, forced: bool) -> DeskError {
    let name = subject.unwrap_or("");
    match status {
        404 => DeskError::new(
            ErrorCode::ImageNotFound,
            format!("Image {name} not found").replace("  ", " "),
        )
        .with_recovery("List the images to see what exists"),
        409 if message.contains("referenced in multiple repositories") => DeskError::new(
            ErrorCode::InUse,
            format!("Image {name} has several tags: {message}"),
        )
        .with_recovery("Delete it by tag, or delete with force"),
        409 => DeskError::new(
            ErrorCode::InUse,
            format!("Image {name} is in use by a container"),
        )
        .with_recovery(if forced {
            "Remove the container first"
        } else {
            "Remove the container, or delete with force"
        }),
        _ => DeskError::new(ErrorCode::CommandFailed, message),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The client

/// Images of the Docker targets, and Docker Hub.
#[derive(Clone)]
pub struct DockerImages {
    engines: Arc<dyn EngineSource>,
    hub: Arc<dyn HubClient>,
}

impl DockerImages {
    pub fn new(engines: Arc<dyn EngineSource>, hub: Arc<dyn HubClient>) -> Self {
        Self { engines, hub }
    }

    pub fn with_static(engines: StaticEngines, hub: Arc<dyn HubClient>) -> Self {
        Self::new(Arc::new(engines), hub)
    }

    fn engine(&self, target: &TargetId) -> DeskResult<Arc<DockerEngine>> {
        self.engines.engine(target)
    }

    /// The architecture of each image (the row's badge). `/images/json` does not carry it, so each image is inspected once; a failed
    /// inspect leaves the architecture empty (no badge).
    async fn architectures(engine: &DockerEngine, ids: &[String]) -> HashMap<String, String> {
        let mut known: HashMap<String, String> = {
            let cache = architecture_cache().lock().unwrap();
            ids.iter()
                .filter_map(|id| cache.get(id).map(|a| (id.clone(), a.clone())))
                .collect()
        };
        let missing: Vec<&String> = ids.iter().filter(|id| !known.contains_key(*id)).collect();
        for batch in missing.chunks(INSPECT_BATCH) {
            let found = join_all(
                batch
                    .iter()
                    .map(|id| {
                        Box::pin(async move {
                            let suffix = format!("/images/{}/json", escape(id));
                            let response = raw(engine, "GET", &suffix, None, None).await.ok()?;
                            if !(200..300).contains(&response.head.status) {
                                return None;
                            }
                            let inspect: ApiImageInspect =
                                serde_json::from_slice(&response.body).ok()?;
                            Some((
                                (*id).clone(),
                                inspect.architecture.filter(|a| !a.is_empty())?,
                            ))
                        })
                            as std::pin::Pin<
                                Box<
                                    dyn std::future::Future<Output = Option<(String, String)>>
                                        + Send,
                                >,
                            >
                    })
                    .collect(),
            )
            .await;
            let mut cache = architecture_cache().lock().unwrap();
            for (id, arch) in found.into_iter().flatten() {
                cache.insert(id.clone(), arch.clone());
                known.insert(id, arch);
            }
        }
        known
    }

    async fn create_container(
        engine: &DockerEngine,
        body: serde_json::Value,
    ) -> DeskResult<String> {
        let response = engine
            .post_json("/containers/create", &body, &[201])
            .await?;
        let created: Created = super::http::decode(&response.body, "/containers/create")?;
        Ok(created.id)
    }
}

#[async_trait]
impl Images for DockerImages {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<ContainerImage>> {
        let engine = self.engine(target)?;
        let (images, containers) = futures_lite::future::zip(
            engine.send("GET", "/images/json", None, &[200], None),
            engine.send("GET", "/containers/json?all=1", None, &[200], None),
        )
        .await;
        let (images, containers) = (images?, containers?);
        let rows: Vec<ApiImage> = super::http::decode(&images.body, "/images/json")?;
        let users: Vec<ApiContainerRef> =
            super::http::decode(&containers.body, "/containers/json")?;
        let mut counts: HashMap<&str, u32> = HashMap::new();
        for user in &users {
            if let Some(id) = &user.image_id {
                *counts.entry(id.as_str()).or_default() += 1;
            }
        }
        let ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
        let architectures = Self::architectures(&engine, &ids).await;
        let mut list: Vec<ContainerImage> = rows
            .iter()
            .map(|row| ContainerImage {
                id: row.id.clone(),
                tags: row
                    .repo_tags
                    .clone()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|t| t != "<none>:<none>")
                    .collect(),
                size_bytes: row.size.unwrap_or(0),
                created: epoch(row.created.unwrap_or(0)),
                containers: counts.get(row.id.as_str()).copied().unwrap_or(0),
                architecture: architectures.get(&row.id).cloned().unwrap_or_default(),
            })
            .collect();
        list.sort_by_key(|i| std::cmp::Reverse(i.created));
        Ok(list)
    }

    async fn pull(
        &self,
        target: &TargetId,
        reference: &str,
    ) -> DeskResult<EventStream<PullProgress>> {
        let engine = self.engine(target)?;
        let parsed = ImageReference::parse(reference).ok_or_else(|| {
            DeskError::new(
                ErrorCode::InvalidInput,
                format!("“{reference}” is not a valid image name"),
            )
            .with_recovery("Use a name like nginx:latest or ghcr.io/owner/app:1.0")
        })?;
        let (from_image, tag) = parsed.pull_parameters();
        let suffix = format!(
            "/images/create?fromImage={}&tag={}",
            query_value(&from_image),
            query_value(&tag)
        );
        let request = HttpRequest::new("POST", engine.path(&suffix).await?);
        let mut response = engine.http.stream(&request).await?;
        if response.head.status != 200 {
            let body = response.body.collect().await.unwrap_or_default();
            let message = super::errors::message_from_body(&body);
            let message = if message.is_empty() {
                format!("HTTP {}", response.head.status)
            } else {
                message
            };
            return Err(match response.head.status {
                401 | 403 | 404 => {
                    DeskError::new(ErrorCode::ImageNotFound, message).with_recovery(PULL_RECOVERY)
                }
                _ => DeskError::new(ErrorCode::CommandFailed, message),
            });
        }
        Ok(spawn_stream(move |tx| async move {
            let mut decoder = PullDecoder::new();
            while let Some(chunk) = response.body.next().await? {
                for message in decoder.feed(&chunk) {
                    match message {
                        PullMessage::Error(error) => return Err(pull_error(&error)),
                        PullMessage::Progress(progress) => {
                            if tx.send(Ok(progress)).await.is_err() {
                                return Ok(());
                            }
                        }
                    }
                }
            }
            for message in decoder.flush() {
                match message {
                    PullMessage::Error(error) => return Err(pull_error(&error)),
                    PullMessage::Progress(progress) => {
                        let _ = tx.send(Ok(progress)).await;
                    }
                }
            }
            Ok(())
        }))
    }

    async fn remove(&self, target: &TargetId, id: &str, force: bool) -> DeskResult<()> {
        let engine = self.engine(target)?;
        let suffix = format!(
            "/images/{}?force={}&noprune=0",
            escape(id),
            if force { 1 } else { 0 }
        );
        let response = raw(&engine, "DELETE", &suffix, None, Some(LONG_TIMEOUT)).await?;
        if (200..300).contains(&response.head.status) {
            return Ok(());
        }
        Err(api_error(
            response.head.status,
            &error_message(&response),
            Some(id),
            force,
        ))
    }

    async fn prune(&self, target: &TargetId, all: bool) -> DeskResult<PruneResult> {
        let engine = self.engine(target)?;
        let filters = format!(
            r#"{{"dangling":["{}"]}}"#,
            if all { "false" } else { "true" }
        );
        let suffix = format!("/images/prune?filters={}", query_value(&filters));
        let response = raw(&engine, "POST", &suffix, None, Some(LONG_TIMEOUT)).await?;
        if !(200..300).contains(&response.head.status) {
            return Err(api_error(
                response.head.status,
                &error_message(&response),
                None,
                false,
            ));
        }
        let report: ApiPrune = super::http::decode(&response.body, "/images/prune")?;
        Ok(PruneResult {
            deleted: report
                .images_deleted
                .unwrap_or_default()
                .into_iter()
                .filter_map(|i| i.deleted.or(i.untagged))
                .collect(),
            reclaimed_bytes: report.space_reclaimed.unwrap_or(0),
        })
    }

    async fn search(&self, term: &str, limit: usize) -> DeskResult<Vec<HubImage>> {
        let url = format!(
            "https://hub.docker.com/v2/search/repositories/?query={}&page_size={limit}",
            query_value(term)
        );
        let page: HubSearchPage = self.hub_get(&url, None).await?;
        let mut results: Vec<HubImage> = page
            .results
            .into_iter()
            .filter_map(|r| {
                let name = r.repo_name.filter(|n| !n.is_empty())?;
                Some(HubImage {
                    name,
                    description: r.short_description.unwrap_or_default(),
                    stars: r.star_count.unwrap_or(0),
                    official: r.is_official.unwrap_or(false),
                })
            })
            .collect();
        rank(&mut results, term);
        Ok(results)
    }

    /// Recent tags, newest first; none when the repository belongs to another registry.
    async fn tags(&self, repository: &str) -> DeskResult<Vec<HubTag>> {
        let Some((namespace, name)) =
            ImageReference::parse(repository).and_then(|r| r.docker_hub_repository())
        else {
            return Ok(Vec::new());
        };
        let url = format!(
            "https://hub.docker.com/v2/namespaces/{}/repositories/{}/tags?page_size=50&ordering=last_updated",
            escape(&namespace),
            escape(&name)
        );
        let page: HubTagPage = self.hub_get(&url, Some(HubTagPage::default())).await?;
        Ok(page
            .results
            .into_iter()
            .map(|tag| {
                // Only linux platforms: "unknown" entries are build attestations, other systems cannot run in the machine.
                let mut platforms: Vec<String> = Vec::new();
                for image in tag.images.unwrap_or_default() {
                    if let (Some(os), Some(arch)) = (image.os, image.architecture) {
                        if os != "linux" {
                            continue;
                        }
                        let text = match image.variant.filter(|v| !v.is_empty()) {
                            Some(variant) => format!("{os}/{arch}/{variant}"),
                            None => format!("{os}/{arch}"),
                        };
                        if !platforms.contains(&text) {
                            platforms.push(text);
                        }
                    }
                }
                HubTag {
                    name: tag.name,
                    last_updated: tag
                        .last_updated
                        .as_deref()
                        .map(|t| date(Some(t)))
                        .filter(|t| t.timestamp() != 0),
                    platforms,
                }
            })
            .collect())
    }

    /// Loads the images of a `docker save` archive (`POST /images/load?quiet=1`), with the bytes sent so far; the last message names
    /// what Docker loaded. Docker reports a bad archive inside a 200 answer: that ends the stream with its message.
    async fn load(
        &self,
        target: &TargetId,
        file: &Path,
    ) -> DeskResult<EventStream<UploadProgress>> {
        let engine = self.engine(target)?;
        let file = file.to_path_buf();
        Ok(spawn_stream(move |tx| async move {
            let total = std::sync::atomic::AtomicI64::new(0);
            let progress_tx = tx.clone();
            let mut progress = |sent: i64, all: i64| {
                total.store(all, std::sync::atomic::Ordering::SeqCst);
                let _ = progress_tx.try_send(Ok(UploadProgress {
                    sent_bytes: sent,
                    total_bytes: all,
                    made: None,
                }));
            };
            let response = engine
                .upload(
                    "POST",
                    "/images/load?quiet=1",
                    &file,
                    LONG_TIMEOUT,
                    &mut progress,
                )
                .await?;
            if !(200..300).contains(&response.head.status) {
                return Err(api_error(
                    response.head.status,
                    &error_message(&response),
                    None,
                    false,
                ));
            }
            let made = loaded_references(&response.body)?;
            let size = total.load(std::sync::atomic::Ordering::SeqCst);
            let _ = tx
                .send(Ok(UploadProgress {
                    sent_bytes: size,
                    total_bytes: size,
                    made: Some(made),
                }))
                .await;
            Ok(())
        }))
    }

    /// A temporary container of an image for its Terminal tab: created with a shell as its process (kept alive by an open stdin) and
    /// started; the caller removes it when the tab closes. An image without `/bin/sh` says so in plain words.
    async fn start_scratch(&self, target: &TargetId, reference: &str) -> DeskResult<String> {
        let engine = self.engine(target)?;
        let id = Self::create_container(
            &engine,
            serde_json::json!({
                "Image": reference,
                "Entrypoint": ["/bin/sh"],
                "Cmd": [],
                "Tty": true,
                "OpenStdin": true,
                "Labels": { HELPER_LABEL: "image" },
                "HostConfig": { "AutoRemove": false },
            }),
        )
        .await?;
        let started = raw(
            &engine,
            "POST",
            &format!("/containers/{}/start", escape(&id)),
            None,
            None,
        )
        .await;
        let failure = match started {
            Ok(r) if [204, 304].contains(&r.head.status) => return Ok(id),
            Ok(r) => super::errors::docker_api(r.head.status, &error_message(&r)),
            Err(error) => error,
        };
        self.remove_scratch(target, &id).await;
        let message = &failure.message;
        if message.contains("/bin/sh")
            || message.contains("no such file")
            || message.contains("executable file not found")
        {
            return Err(DeskError::new(
                ErrorCode::CommandFailed,
                format!("{reference} has no shell (/bin/sh), so it has no terminal"),
            )
            .with_recovery("Use the Files tab to look inside it"));
        }
        Err(failure)
    }

    /// A container of the image that is created and never started: the archive API reads its files (the image's Files tab).
    async fn create_scratch(&self, target: &TargetId, reference: &str) -> DeskResult<String> {
        let engine = self.engine(target)?;
        Self::create_container(
            &engine,
            serde_json::json!({
                "Image": reference,
                "Cmd": ["true"],
                "Labels": { HELPER_LABEL: "image-files" },
            }),
        )
        .await
    }

    async fn remove_scratch(&self, target: &TargetId, id: &str) {
        if let Ok(engine) = self.engine(target) {
            let _ = raw(
                &engine,
                "DELETE",
                &format!("/containers/{}?force=1&v=1", escape(id)),
                None,
                None,
            )
            .await;
        }
    }
}

impl DockerImages {
    /// GET on the Hub and decode; 404 gives `not_found` when there is one.
    async fn hub_get<T: serde::de::DeserializeOwned>(
        &self,
        url: &str,
        not_found: Option<T>,
    ) -> DeskResult<T> {
        let response = self.hub.get(url).await.map_err(|error| {
            if error.recovery.is_some() {
                error
            } else {
                hub_unavailable("Docker Hub is not reachable")
            }
        })?;
        match response.status {
            200 => serde_json::from_slice(&response.body)
                .map_err(|_| hub_unavailable("Docker Hub sent an answer this app cannot read")),
            404 => not_found.ok_or_else(|| hub_unavailable("Docker Hub answered with HTTP 404")),
            429 => Err(hub_rate_limited()),
            other => Err(hub_unavailable(&format!(
                "Docker Hub answered with HTTP {other}"
            ))),
        }
    }
}
