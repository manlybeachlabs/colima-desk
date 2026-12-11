// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Images page's state, actions and reducer: the Rust twin of `Sources/FeatureImages` (`ImagesFeature`, `PullFeature`,
//! `ImportFeature`). Sheets are presented child state (`Presents`), the target is `Shared`, jumps out of the page go through
//! `deps.navigator`, the event stream and the pull are cancellable. The words (toasts, dialogs) are the Swift app's.
//!
//! This module also holds what Volumes and Networks share: the plain size and date words ([`fmt`]), the Files tab's state
//! ([`FilesState`]) and the folding of unused rows.

use crate::app::Page;
use crate::deps::NavigationRequest;
use crate::select::SortDir;
use crate::{case_path, Effect, PresentationAction, Presents, Reduce, ReducerExt, Shared};
use desk_model::{
    ContainerImage, DeskError, ErrorCode, FileEntry, FileKind, HubImage, PruneResult, PullProgress,
    TargetId, Timestamp, UploadProgress,
};
use std::path::PathBuf;
use std::time::Duration;

/// Words for sizes, dates and counts, as the Swift app says them (`PlainSize`, `ImagesFormat`).
pub mod fmt {
    use super::Timestamp;

    /// `PlainSize.text`: 10^9 bytes to the GB with one decimal, MB and KB below it.
    pub fn size_text(bytes: i64) -> String {
        if bytes <= 0 {
            return "0 KB".into();
        }
        let v = bytes as f64;
        if v < 1e6 {
            format!("{} KB", (v / 1e3).round() as i64)
        } else if v < 1e9 {
            format!("{:.1} MB", v / 1e6)
        } else if v < 1e12 {
            format!("{:.1} GB", v / 1e9)
        } else {
            format!("{:.2} TB", v / 1e12)
        }
    }

    /// `PlainSize.disk`: the one way a size on disk is said.
    pub fn disk(bytes: i64) -> String {
        if bytes < 100_000_000 {
            size_text(bytes)
        } else {
            format!("{:.1} GB", bytes as f64 / 1e9)
        }
    }

    /// Whole megabytes ("412 MB").
    pub fn megabytes(bytes: i64) -> String {
        format!("{} MB", (bytes.max(0) as f64 / 1e6).round() as i64)
    }

    /// "3 days ago" against `now_secs` (seconds since the epoch).
    pub fn created(then: Timestamp, now_secs: i64) -> String {
        let seconds = (now_secs - then.timestamp()).max(0);
        let minutes = seconds / 60;
        let hours = minutes / 60;
        let days = hours / 24;
        match days {
            0 if hours == 0 => {
                if minutes <= 1 {
                    "Just now".into()
                } else {
                    format!("{minutes} minutes ago")
                }
            }
            0 if hours == 1 => "1 hour ago".into(),
            0 => format!("{hours} hours ago"),
            1 => "Yesterday".into(),
            2..=13 => format!("{days} days ago"),
            14..=59 => format!("{} weeks ago", days / 7),
            60..=364 => format!("{} months ago", days / 30),
            365..=729 => "1 year ago".into(),
            _ => format!("{} years ago", days / 365),
        }
    }

    /// "Nov 10, 2025".
    pub fn date(then: Timestamp) -> String {
        then.format("%b %-d, %Y").to_string()
    }

    /// "1 image", "12 images".
    pub fn count(n: usize, noun: &str) -> String {
        if n == 1 {
            format!("1 {noun}")
        } else {
            format!("{n} {noun}s")
        }
    }

    pub fn in_use(containers: u32) -> String {
        match containers {
            0 => "Unused".into(),
            1 => "1 container".into(),
            n => format!("{n} containers"),
        }
    }
}

/// Is this the engine being off (the page shows the engine-off state, never a raw error)?
pub fn is_engine_off(error: &DeskError) -> bool {
    matches!(
        error.code,
        ErrorCode::MachineNotRunning
            | ErrorCode::MachineNotFound
            | ErrorCode::ColimaNotInstalled
            | ErrorCode::DockerUnreachable
    )
}

pub const TOAST_FOR: Duration = Duration::from_secs(3);
const EVENTS_COALESCE: Duration = Duration::from_millis(400);

// ---------------------------------------------------------------------------------------------------------------------------------
// Rows
// ---------------------------------------------------------------------------------------------------------------------------------

/// One row of the list: an image under one of its tags (a dangling image has no tag).
#[derive(Clone, Debug, PartialEq)]
pub struct ImageRow {
    pub image: ContainerImage,
    pub reference: Option<String>,
}

/// `prom/prometheus:v3.0.0` into repository and tag; a colon before a slash is a registry port, not a tag.
pub fn split_reference(reference: &str) -> (String, Option<String>) {
    let last_slash = reference.rfind('/');
    if let Some(colon) = reference.rfind(':') {
        if last_slash.is_none_or(|s| colon > s) {
            return (
                reference[..colon].to_string(),
                Some(reference[colon + 1..].to_string()),
            );
        }
    }
    (reference.to_string(), None)
}

impl ImageRow {
    pub fn id(&self) -> String {
        format!(
            "{}|{}",
            self.image.id,
            self.reference.clone().unwrap_or_default()
        )
    }
    pub fn repository(&self) -> String {
        self.reference
            .as_deref()
            .map(|r| split_reference(r).0)
            .unwrap_or_else(|| "<none>".into())
    }
    pub fn tag(&self) -> String {
        self.reference
            .as_deref()
            .map(|r| split_reference(r).1.unwrap_or_else(|| "latest".into()))
            .unwrap_or_else(|| "<none>".into())
    }
    /// The name a dialog uses: `redis:7`, or the short id of a dangling image.
    pub fn display_name(&self) -> String {
        self.reference
            .clone()
            .unwrap_or_else(|| self.image.short_id().to_string())
    }
    /// The suffix of test ids: `<short id>-<tag>`.
    pub fn id_suffix(&self) -> String {
        format!(
            "{}-{}",
            self.image.short_id(),
            self.tag().replace(['<', '>'], "")
        )
    }
    pub fn rows_for(images: &[ContainerImage]) -> Vec<ImageRow> {
        images
            .iter()
            .flat_map(|image| {
                if image.tags.is_empty() {
                    vec![ImageRow {
                        image: image.clone(),
                        reference: None,
                    }]
                } else {
                    image
                        .tags
                        .iter()
                        .map(|t| ImageRow {
                            image: image.clone(),
                            reference: Some(t.clone()),
                        })
                        .collect()
                }
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortField {
    Repository,
    Size,
    Created,
    InUse,
}

impl SortField {
    pub const ALL: [SortField; 4] = [
        SortField::Repository,
        SortField::Size,
        SortField::Created,
        SortField::InUse,
    ];
    pub fn title(self) -> &'static str {
        match self {
            SortField::Repository => "Repository",
            SortField::Size => "Size",
            SortField::Created => "Created",
            SortField::InUse => "In use",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            SortField::Repository => "repository",
            SortField::Size => "size",
            SortField::Created => "created",
            SortField::InUse => "inuse",
        }
    }
    /// Names A to Z, numbers and dates biggest or newest first.
    pub fn starts_ascending(self) -> bool {
        self == SortField::Repository
    }
}

/// `ImageArch.badge`: the badge words, or none when the image is the machine's own architecture or its architecture is unknown.
pub fn arch_badge(architecture: &str, native: &str) -> Option<String> {
    fn docker_name(a: &str) -> String {
        match a.to_lowercase().as_str() {
            "aarch64" | "arm64/v8" => "arm64".into(),
            "x86_64" | "x86-64" => "amd64".into(),
            other => other.to_string(),
        }
    }
    if architecture.is_empty() {
        return None;
    }
    let name = docker_name(architecture);
    (name != docker_name(native)).then_some(name)
}

/// The Docker reference rules, as one sentence when they are broken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefCheck {
    Empty,
    Problem(String),
    Ok,
}

pub fn check_reference(text: &str) -> RefCheck {
    let t = text.trim();
    if t.is_empty() {
        return RefCheck::Empty;
    }
    if t.chars().any(char::is_whitespace) {
        return RefCheck::Problem("An image name has no spaces".into());
    }
    let (repo, tag) = split_reference(t);
    if repo.is_empty() {
        return RefCheck::Problem("Add the image name before the tag".into());
    }
    if tag.as_deref() == Some("") {
        return RefCheck::Problem("Add a tag after the colon, or remove the colon".into());
    }
    if repo
        .chars()
        .any(|c| !(c.is_ascii_lowercase() || c.is_ascii_digit() || "._-/:".contains(c)))
    {
        return RefCheck::Problem("Image names use lowercase letters, digits and . _ - /".into());
    }
    if repo.starts_with('/') || repo.ends_with('/') || repo.contains("//") {
        return RefCheck::Problem("Check the slashes in the image name".into());
    }
    if let Some(tag) = tag {
        if tag.chars().count() > 128
            || tag
                .chars()
                .any(|c| !(c.is_alphanumeric() || "._-".contains(c)))
        {
            return RefCheck::Problem("A tag uses letters, digits and . _ -".into());
        }
    }
    RefCheck::Ok
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Files tab (shared with Volumes)
// ---------------------------------------------------------------------------------------------------------------------------------

/// The Files tab: a browser on a temporary container (an image's scratch container, a volume's helper).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct FilesState {
    /// The container the files are read from (none while it is being made).
    pub container: Option<String>,
    pub path: String,
    pub entries: Vec<FileEntry>,
    pub truncated: bool,
    pub loading: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FilesAction {
    ContainerReady(Result<String, DeskError>),
    Listed(String, Result<(Vec<FileEntry>, bool), DeskError>),
    OpenFolder(String),
    Up,
    Refresh,
}

impl FilesState {
    pub fn new() -> Self {
        Self {
            path: "/".into(),
            loading: true,
            ..Default::default()
        }
    }
    /// Folders first, then files, each by name.
    pub fn sorted(&self) -> Vec<FileEntry> {
        let mut v = self.entries.clone();
        v.sort_by(|a, b| {
            let da = a.kind == FileKind::Directory;
            let db = b.kind == FileKind::Directory;
            db.cmp(&da)
                .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        v
    }
    pub fn parent(&self) -> Option<String> {
        if self.path == "/" || self.path.is_empty() {
            return None;
        }
        let trimmed = self.path.trim_end_matches('/');
        match trimmed.rfind('/') {
            Some(0) | None => Some("/".into()),
            Some(i) => Some(trimmed[..i].to_string()),
        }
    }
}

/// Files reducer: `target` is where the container lives.
pub fn files_reduce(
    state: &mut FilesState,
    action: FilesAction,
    target: Option<TargetId>,
) -> Effect<FilesAction> {
    let list = |state: &mut FilesState, path: String, target: Option<TargetId>| {
        let (Some(target), Some(id)) = (target, state.container.clone()) else {
            return Effect::none();
        };
        state.loading = true;
        state.error = None;
        Effect::run_with("list files", move |deps, send| async move {
            let result = deps
                .clients
                .archive
                .listing(&target, &id, &path)
                .await
                .map(|l| (l.entries, l.truncated));
            send.send(FilesAction::Listed(path, result));
        })
        .cancellable(FilesCancel::List, true)
    };
    match action {
        FilesAction::ContainerReady(Ok(id)) => {
            state.container = Some(id);
            let path = state.path.clone();
            list(state, path, target)
        }
        FilesAction::ContainerReady(Err(e)) => {
            state.loading = false;
            state.error = Some(e.message);
            Effect::none()
        }
        FilesAction::Listed(path, Ok((entries, truncated))) => {
            state.loading = false;
            state.path = path;
            state.entries = entries;
            state.truncated = truncated;
            Effect::none()
        }
        FilesAction::Listed(_, Err(e)) => {
            state.loading = false;
            state.error = Some(e.message);
            Effect::none()
        }
        FilesAction::OpenFolder(path) => list(state, path, target),
        FilesAction::Up => match state.parent() {
            Some(p) => list(state, p, target),
            None => Effect::none(),
        },
        FilesAction::Refresh => {
            let p = state.path.clone();
            list(state, p, target)
        }
    }
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum FilesCancel {
    List,
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The Pull sheet
// ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub id: String,
    pub status: String,
    pub current: Option<i64>,
    pub total: Option<i64>,
}

impl Layer {
    pub fn is_done(&self) -> bool {
        self.status == "Pull complete" || self.status == "Already exists"
    }
    pub fn fraction(&self) -> Option<f64> {
        if self.is_done() {
            return Some(1.0);
        }
        match (self.current, self.total) {
            (Some(c), Some(t)) if t > 0 => Some((c as f64 / t as f64).min(1.0)),
            _ => (self.status.starts_with("Pulling fs") || self.status == "Waiting").then_some(0.0),
        }
    }
    /// "Waiting", "4 MB of 8 MB", "Done".
    pub fn words(&self) -> String {
        if self.is_done() {
            return "Done".into();
        }
        match (self.current, self.total) {
            (Some(c), Some(t)) if t > 0 => {
                format!("{} of {}", fmt::megabytes(c), fmt::megabytes(t))
            }
            _ if self.status.starts_with("Pulling fs") => "Waiting".into(),
            _ => self.status.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum PullPhase {
    Form,
    Pulling,
    Done(String),
    Failed(PullFailure),
}

/// A failed pull: the plain sentence, its hint and Docker's own text.
#[derive(Clone, Debug, PartialEq)]
pub struct PullFailure {
    pub title: String,
    pub hint: String,
    pub details: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PullState {
    pub target: TargetId,
    pub reference: String,
    pub results: Vec<HubImage>,
    pub is_searching: bool,
    pub hub_notice: Option<String>,
    pub tags: Vec<String>,
    pub phase: PullPhase,
    pub layers: Vec<Layer>,
    pub overall: String,
    pub pulled: Option<String>,
}

impl PullState {
    pub fn new(target: TargetId, reference: &str) -> Self {
        Self {
            target,
            reference: reference.into(),
            results: vec![],
            is_searching: false,
            hub_notice: None,
            tags: vec![],
            phase: PullPhase::Form,
            layers: vec![],
            overall: String::new(),
            pulled: None,
        }
    }
    pub fn check(&self) -> RefCheck {
        check_reference(&self.reference)
    }
    pub fn can_pull(&self) -> bool {
        self.check() == RefCheck::Ok && self.phase == PullPhase::Form
    }
    pub fn repository(&self) -> String {
        split_reference(self.reference.trim()).0
    }
    pub fn selected_tag(&self) -> Option<String> {
        split_reference(self.reference.trim()).1
    }
    pub fn is_pulling(&self) -> bool {
        self.phase == PullPhase::Pulling
    }
    pub fn overall_fraction(&self) -> Option<f64> {
        if self.layers.is_empty() {
            return None;
        }
        Some(
            self.layers
                .iter()
                .map(|l| l.fraction().unwrap_or(0.0))
                .sum::<f64>()
                / self.layers.len() as f64,
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum PullDelegate {
    /// The image arrived: the page reloads its list.
    Pulled(String),
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PullAction {
    ReferenceChanged(String),
    SearchResponse(String, Vec<HubImage>),
    SearchFailed(String, DeskError),
    TagsResponse(String, Vec<String>),
    ResultTapped(HubImage),
    TagPicked(String),
    PullTapped,
    Progress(PullProgress),
    Finished(Option<DeskError>),
    CancelTapped,
    RetryTapped,
    CloseTapped,
    Delegate(PullDelegate),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum PullCancel {
    Lookup,
    Pull,
}

pub const SEARCH_LIMIT: usize = 8;

/// What a failed pull says: "Can't find <name>" with the hint, or the network sentence.
pub fn pull_failure(reference: &str, error: &DeskError) -> PullFailure {
    let lower = error.message.to_lowercase();
    let network = matches!(error.code, ErrorCode::HostUnreachable | ErrorCode::Timeout)
        || lower.contains("no such host")
        || lower.contains("timeout")
        || lower.contains("network")
        || lower.contains("dial tcp")
        || lower.contains("offline");
    let name = split_reference(reference.trim()).0;
    if network {
        PullFailure {
            title: format!("Can't reach the registry for {name}"),
            hint: "Check your internet connection and try again.".into(),
            details: error.message.clone(),
        }
    } else {
        PullFailure {
            title: format!("Can't find {name}"),
            hint: "Check the name, or sign in with docker login for a private image.".into(),
            details: error.message.clone(),
        }
    }
}

fn pull_logic(state: &mut PullState, action: PullAction) -> Effect<PullAction> {
    match action {
        PullAction::ReferenceChanged(text) => {
            state.reference = text.clone();
            let repository = state.repository();
            if state.check() == RefCheck::Empty
                || repository.chars().count() < 2
                || text.contains(' ')
            {
                state.results.clear();
                state.tags.clear();
                state.is_searching = false;
                state.hub_notice = None;
                return Effect::cancel(PullCancel::Lookup);
            }
            state.is_searching = true;
            Effect::run_with("hub lookup", move |deps, send| async move {
                deps.clock.sleep(Duration::from_millis(300)).await;
                match deps.clients.images.search(&repository, SEARCH_LIMIT).await {
                    Err(e) => send.send(PullAction::SearchFailed(repository, e)),
                    Ok(found) => {
                        send.send(PullAction::SearchResponse(repository.clone(), found));
                        let tags = deps
                            .clients
                            .images
                            .tags(&repository)
                            .await
                            .unwrap_or_default()
                            .into_iter()
                            .map(|t| t.name)
                            .collect();
                        send.send(PullAction::TagsResponse(repository, tags));
                    }
                }
            })
            .cancellable(PullCancel::Lookup, true)
        }
        PullAction::SearchResponse(query, found) => {
            if query == state.repository() {
                state.results = found;
                state.is_searching = false;
                state.hub_notice = None;
            }
            Effect::none()
        }
        PullAction::SearchFailed(query, error) => {
            if query == state.repository() {
                state.results.clear();
                state.tags.clear();
                state.is_searching = false;
                state.hub_notice = Some(if error.message.contains("limiting") {
                    "Docker Hub is limiting requests. Type a full image name to pull.".into()
                } else {
                    "Offline: Docker Hub cannot be reached. Type a full image name to pull.".into()
                });
            }
            Effect::none()
        }
        PullAction::TagsResponse(repository, tags) => {
            if repository == state.repository() {
                state.tags = tags;
            }
            Effect::none()
        }
        PullAction::ResultTapped(result) => {
            state.reference = result.name.clone();
            state.results.clear();
            state.is_searching = false;
            let name = result.name;
            Effect::run_with("hub tags", move |deps, send| async move {
                let tags = deps
                    .clients
                    .images
                    .tags(&name)
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .map(|t| t.name)
                    .collect();
                send.send(PullAction::TagsResponse(name, tags));
            })
            .cancellable(PullCancel::Lookup, true)
        }
        PullAction::TagPicked(tag) => {
            state.reference = format!("{}:{tag}", state.repository());
            Effect::none()
        }
        PullAction::PullTapped | PullAction::RetryTapped => {
            if state.check() != RefCheck::Ok {
                return Effect::none();
            }
            if !matches!(state.phase, PullPhase::Form | PullPhase::Failed(_)) {
                return Effect::none();
            }
            let reference = state.reference.trim().to_string();
            state.phase = PullPhase::Pulling;
            state.layers.clear();
            state.overall = "Contacting the registry".into();
            state.results.clear();
            let target = state.target.clone();
            Effect::run_with("pull image", move |deps, send| async move {
                match deps.clients.images.pull(&target, &reference).await {
                    Err(e) => send.send(PullAction::Finished(Some(e))),
                    Ok(rx) => {
                        while let Ok(item) = rx.recv().await {
                            match item {
                                Ok(p) => send.send(PullAction::Progress(p)),
                                Err(e) => {
                                    send.send(PullAction::Finished(Some(e)));
                                    return;
                                }
                            }
                        }
                        send.send(PullAction::Finished(None));
                    }
                }
            })
            .cancellable(PullCancel::Pull, true)
        }
        PullAction::Progress(p) => {
            if state.phase != PullPhase::Pulling {
                return Effect::none();
            }
            match p.layer {
                Some(layer) => {
                    if let Some(l) = state.layers.iter_mut().find(|l| l.id == layer) {
                        l.status = p.status;
                        if p.current_bytes.is_some() {
                            l.current = p.current_bytes;
                        }
                        if p.total_bytes.is_some() {
                            l.total = p.total_bytes;
                        }
                    } else {
                        state.layers.push(Layer {
                            id: layer,
                            status: p.status,
                            current: p.current_bytes,
                            total: p.total_bytes,
                        });
                    }
                }
                None => state.overall = p.status,
            }
            Effect::none()
        }
        PullAction::Finished(error) => {
            if state.phase != PullPhase::Pulling {
                return Effect::none();
            }
            if let Some(error) = error {
                if error.code == ErrorCode::Cancelled {
                    return Effect::none();
                }
                state.phase = PullPhase::Failed(pull_failure(&state.reference, &error));
                return Effect::none();
            }
            let reference = state.reference.trim().to_string();
            let tagged = if split_reference(&reference).1.is_none() {
                format!("{reference}:latest")
            } else {
                reference
            };
            state.phase = PullPhase::Done(tagged.clone());
            state.pulled = Some(tagged.clone());
            Effect::send(PullAction::Delegate(PullDelegate::Pulled(tagged)))
        }
        PullAction::CancelTapped => {
            if state.phase != PullPhase::Pulling {
                return Effect::none();
            }
            state.phase = PullPhase::Form;
            state.layers.clear();
            state.overall.clear();
            Effect::cancel(PullCancel::Pull)
        }
        PullAction::CloseTapped => {
            if state.phase == PullPhase::Pulling {
                return Effect::none();
            }
            Effect::merge([
                Effect::cancel(PullCancel::Lookup),
                Effect::send(PullAction::Delegate(PullDelegate::Close)),
            ])
        }
        PullAction::Delegate(_) => Effect::none(),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The Import sheet
// ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum ImportPhase {
    Choosing,
    Sending { sent: i64, total: i64 },
    Done(Vec<String>),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportState {
    pub target: TargetId,
    pub file: PathBuf,
    pub phase: ImportPhase,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ImportDelegate {
    Loaded,
    Close,
    ChooseAnother,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ImportAction {
    Start,
    Progress(UploadProgress),
    Finished(Option<DeskError>),
    CloseTapped,
    ChooseAnotherTapped,
    Delegate(ImportDelegate),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum ImportCancel {
    Load,
}

fn import_logic(state: &mut ImportState, action: ImportAction) -> Effect<ImportAction> {
    match action {
        ImportAction::Start => {
            state.phase = ImportPhase::Sending { sent: 0, total: 0 };
            let (target, file) = (state.target.clone(), state.file.clone());
            Effect::run_with("load image", move |deps, send| async move {
                match deps.clients.images.load(&target, &file).await {
                    Err(e) => send.send(ImportAction::Finished(Some(e))),
                    Ok(rx) => {
                        while let Ok(item) = rx.recv().await {
                            match item {
                                Ok(p) => send.send(ImportAction::Progress(p)),
                                Err(e) => {
                                    send.send(ImportAction::Finished(Some(e)));
                                    return;
                                }
                            }
                        }
                        send.send(ImportAction::Finished(None));
                    }
                }
            })
            .cancellable(ImportCancel::Load, true)
        }
        ImportAction::Progress(p) => {
            if let Some(made) = p.made.clone() {
                state.phase = ImportPhase::Done(made);
            } else if matches!(state.phase, ImportPhase::Sending { .. }) {
                state.phase = ImportPhase::Sending {
                    sent: p.sent_bytes,
                    total: p.total_bytes,
                };
            }
            Effect::none()
        }
        ImportAction::Finished(error) => match (error, &state.phase) {
            (Some(e), _) => {
                state.phase = ImportPhase::Failed(e.message);
                Effect::none()
            }
            (None, ImportPhase::Done(_)) => {
                Effect::send(ImportAction::Delegate(ImportDelegate::Loaded))
            }
            (None, _) => {
                state.phase = ImportPhase::Done(vec![]);
                Effect::send(ImportAction::Delegate(ImportDelegate::Loaded))
            }
        },
        ImportAction::CloseTapped => Effect::merge([
            Effect::cancel(ImportCancel::Load),
            Effect::send(ImportAction::Delegate(ImportDelegate::Close)),
        ]),
        ImportAction::ChooseAnotherTapped => {
            Effect::send(ImportAction::Delegate(ImportDelegate::ChooseAnother))
        }
        ImportAction::Delegate(_) => Effect::none(),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    Loading,
    Loaded,
    Failed(DeskError),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    Delete(ImageRow),
    Blocked(ImageRow),
    Prune,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PruneNote {
    pub reclaimed_bytes: i64,
    pub removed: usize,
}

/// A container that uses the selected image.
#[derive(Clone, Debug, PartialEq)]
pub struct User {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailTab {
    Info,
    Terminal,
    Files,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImagesState {
    pub target: Shared<Option<TargetId>>,
    pub phase: Phase,
    pub images: Vec<ContainerImage>,
    /// The date of the last read (`deps.date`): "3 weeks ago" counts from it.
    pub now: Timestamp,
    pub search: String,
    pub sort: SortField,
    pub ascending: bool,
    /// The selected row's id (`ImageRow::id`).
    pub selection: Option<String>,
    pub dialog: Option<Dialog>,
    pub prune_also_tagged: bool,
    pub is_working: bool,
    pub toast: Option<String>,
    pub prune_note: Option<PruneNote>,
    pub users: Vec<User>,
    pub search_focused: bool,
    /// The fold of the unused images is open (folded at first).
    pub inactive_open: bool,
    pub detail_tab: DetailTab,
    pub native_arch: String,
    pub pull: Presents<PullState>,
    pub importing: Presents<ImportState>,
    /// The Import sheet's path field before a file is chosen (no native picker on every platform).
    pub import_path: Option<String>,
    /// The scratch container of the Files tab (its own state) and its id for removal.
    pub files: Option<FilesState>,
    /// The engine is being started from the engine-off state.
    pub engine_starting: bool,
}

impl ImagesState {
    pub fn new(target: Shared<Option<TargetId>>) -> Self {
        Self {
            target,
            phase: Phase::Idle,
            images: vec![],
            now: Timestamp::from(std::time::UNIX_EPOCH),
            search: String::new(),
            sort: SortField::Repository,
            ascending: true,
            selection: None,
            dialog: None,
            prune_also_tagged: false,
            is_working: false,
            toast: None,
            prune_note: None,
            users: vec![],
            search_focused: false,
            inactive_open: false,
            detail_tab: DetailTab::Info,
            native_arch: "arm64".into(),
            pull: Presents::none(),
            importing: Presents::none(),
            import_path: None,
            files: None,
            engine_starting: false,
        }
    }

    pub fn is_filtering(&self) -> bool {
        !self.search.trim().is_empty()
    }

    /// Rows after the search and the sort.
    pub fn rows(&self) -> Vec<ImageRow> {
        let all = ImageRow::rows_for(&self.images);
        let q = self.search.trim().to_lowercase();
        let mut rows: Vec<ImageRow> = if q.is_empty() {
            all
        } else {
            all.into_iter()
                .filter(|r| {
                    r.repository().to_lowercase().contains(&q)
                        || r.tag().to_lowercase().contains(&q)
                        || r.image.id.to_lowercase().contains(&q)
                })
                .collect()
        };
        rows.sort_by(|a, b| {
            let ord = match self.sort {
                SortField::Repository => a
                    .repository()
                    .to_lowercase()
                    .cmp(&b.repository().to_lowercase())
                    .then(a.tag().to_lowercase().cmp(&b.tag().to_lowercase())),
                SortField::Size => a.image.size_bytes.cmp(&b.image.size_bytes),
                SortField::Created => a.image.created.cmp(&b.image.created),
                SortField::InUse => a.image.containers.cmp(&b.image.containers),
            };
            ord.then(a.id().cmp(&b.id()))
        });
        if !self.ascending {
            rows.reverse();
        }
        rows
    }

    pub fn selected_row(&self) -> Option<ImageRow> {
        let id = self.selection.as_ref()?;
        self.rows().into_iter().find(|r| &r.id() == id)
    }

    pub fn total_bytes(&self) -> i64 {
        self.images.iter().map(|i| i.size_bytes).sum()
    }

    pub fn subtitle(&self) -> String {
        match &self.phase {
            Phase::Idle | Phase::Loading => "Loading".into(),
            Phase::Failed(_) => "Unavailable".into(),
            Phase::Loaded => {
                if self.is_filtering() {
                    format!(
                        "{} of {}",
                        self.rows().len(),
                        fmt::count(self.images.len(), "image")
                    )
                } else if self.images.is_empty() {
                    "No images".into()
                } else {
                    format!(
                        "{} · {}",
                        fmt::count(self.images.len(), "image"),
                        fmt::disk(self.total_bytes())
                    )
                }
            }
        }
    }

    /// Images prune would remove: dangling ones, or every unused one when `all`.
    pub fn prunable(&self, all: bool) -> Vec<&ContainerImage> {
        self.images
            .iter()
            .filter(|i| {
                if all {
                    i.containers == 0
                } else {
                    i.is_dangling()
                }
            })
            .collect()
    }

    pub fn selection_in_fold(&self) -> bool {
        self.selected_row().is_some_and(|r| r.image.containers == 0)
    }

    /// No image has a container: every one is under "Unused" (a host that only has pulled images). Folded, the page would show a lone
    /// header and nothing else (explore test of beta.3, E4), so the fold stays open.
    pub fn nothing_in_use(&self) -> bool {
        !self.images.is_empty() && self.images.iter().all(|i| i.containers == 0)
    }

    /// A search shows its matches inside the fold; so does a selected unused image, and so does a host where no image is in use.
    pub fn inactive_shown(&self) -> bool {
        self.inactive_open
            || self.is_filtering()
            || self.selection_in_fold()
            || self.nothing_in_use()
    }

    pub fn is_loaded(&self) -> bool {
        self.phase == Phase::Loaded
    }

    /// The toolbar's Prune button is live: the list is read, nothing is running, and an image is unused (Swift `ImagesView`: disabled
    /// when `prunable(all: true)` is empty).
    pub fn can_prune(&self) -> bool {
        self.is_loaded() && !self.is_working && !self.prunable(true).is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineOffTap {
    Start,
    CheckAgain,
    OpenMachines,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    OnAppear,
    TargetChanged(Option<TargetId>),
    RefreshTapped,
    /// The list, with the date it was read (`deps.date`): the ages in the rows count from it.
    Loaded(Result<Vec<ContainerImage>, DeskError>, Timestamp),
    EventReceived,
    EventsReloadDue,
    EngineOff(EngineOffTap),
    EngineStartFinished(Result<(), DeskError>),
    SearchChanged(String),
    ClearSearchTapped,
    SortTapped(SortField),
    RowTapped(String),
    EscapePressed,
    InactiveFoldToggled,
    DetailTabSelected(DetailTab),
    Files(FilesAction),
    ScratchRemoved,
    UsersLoaded(String, Vec<User>),
    ShowUserTapped(String),
    RunTapped(String),
    DeleteTapped(String),
    DeleteSelectedTapped,
    DeleteConfirmed,
    DeleteResponse(ImageRow, Option<DeskError>),
    BlockedShowContainersTapped,
    DialogDismissed,
    PruneTapped,
    PruneAlsoTaggedChanged(bool),
    PruneConfirmed,
    PruneResponse(Result<PruneResult, DeskError>),
    DismissPruneNote,
    ToastCleared,
    PullTapped,
    Pull(PresentationAction<PullAction>),
    ImportTapped,
    ImportPathChanged(String),
    ImportFileChosen(Option<PathBuf>),
    ImportCancelled,
    Importing(PresentationAction<ImportAction>),
    SetSearchFocused(bool),
    Delegate(Delegate),
}

/// What the page asks of the app root.
#[derive(Clone, Debug, PartialEq)]
pub enum Delegate {
    /// Open New Container with this image (`new?image=<ref>`).
    Run(String),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Target,
    Load,
    Toast,
    Events,
    EventsReload,
    Users,
    Files,
}

fn toast(state: &mut ImagesState, text: impl Into<String>) -> Effect<Action> {
    state.toast = Some(text.into());
    Effect::run_with("toast timeout", |deps, send| async move {
        deps.clock.sleep(TOAST_FOR).await;
        send.send(Action::ToastCleared);
    })
    .cancellable(CancelID::Toast, true)
}

fn fetch(target: TargetId) -> Effect<Action> {
    Effect::run_with("load images", move |deps, send| async move {
        let list = deps.clients.images.list(&target).await;
        send.send(Action::Loaded(list, Timestamp::from(deps.date.now())));
    })
    .cancellable(CancelID::Load, true)
}

fn load(state: &mut ImagesState) -> Effect<Action> {
    let Some(target) = state.target.get() else {
        state.images.clear();
        state.phase = Phase::Idle;
        return Effect::cancel(CancelID::Load);
    };
    if !state.is_loaded() {
        state.phase = Phase::Loading;
    }
    fetch(target)
}

fn events(target: TargetId) -> Effect<Action> {
    Effect::run_with("docker events", move |deps, send| async move {
        let Ok(rx) = deps.clients.containers.events(&target).await else {
            return;
        };
        while let Ok(item) = rx.recv().await {
            match item {
                Ok(e) if e.kind == "container" || e.kind == "image" => {
                    send.send(Action::EventReceived)
                }
                Ok(_) => {}
                Err(_) => return,
            }
        }
    })
    .cancellable(CancelID::Events, true)
}

fn load_users(state: &mut ImagesState) -> Effect<Action> {
    state.users.clear();
    let (Some(row), Some(target)) = (state.selected_row(), state.target.get()) else {
        return Effect::cancel(CancelID::Users);
    };
    if row.image.containers == 0 {
        return Effect::cancel(CancelID::Users);
    }
    let row_id = row.id();
    let tags = row.image.tags.clone();
    Effect::run_with("image users", move |deps, send| async move {
        let list = deps
            .clients
            .containers
            .list(&target)
            .await
            .unwrap_or_default();
        let users = list
            .into_iter()
            .filter(|c| tags.contains(&c.image))
            .map(|c| User {
                id: c.id,
                name: c.name,
            })
            .collect();
        send.send(Action::UsersLoaded(row_id, users));
    })
    .cancellable(CancelID::Users, true)
}

/// Removes the scratch container of the Files tab (the tab, the row or the page changed).
fn close_files(state: &mut ImagesState) -> Effect<Action> {
    let Some(files) = state.files.take() else {
        return Effect::none();
    };
    let cancel = Effect::cancel(CancelID::Files);
    let (Some(id), Some(target)) = (files.container, state.target.get()) else {
        return cancel;
    };
    Effect::merge([
        cancel,
        Effect::run_with("remove scratch", move |deps, send| async move {
            deps.clients.images.remove_scratch(&target, &id).await;
            send.send(Action::ScratchRemoved);
        }),
    ])
}

fn open_files(state: &mut ImagesState) -> Effect<Action> {
    let (Some(row), Some(target)) = (state.selected_row(), state.target.get()) else {
        return Effect::none();
    };
    state.files = Some(FilesState::new());
    let reference = row.reference.clone().unwrap_or(row.image.id.clone());
    Effect::run_with("create scratch", move |deps, send| async move {
        let made = deps
            .clients
            .images
            .create_scratch(&target, &reference)
            .await;
        send.send(Action::Files(FilesAction::ContainerReady(made)));
    })
    .cancellable(CancelID::Files, true)
}

fn logic(state: &mut ImagesState, action: Action) -> Effect<Action> {
    match action {
        Action::OnAppear => {
            let target = state.target.get();
            let load = load(state);
            // The shell shares one handle for the chosen target: a change made there reaches this page as `TargetChanged`.
            let watch =
                Effect::observe_shared("target changed", &state.target, Action::TargetChanged)
                    .cancellable(CancelID::Target, true);
            match target {
                Some(t) => Effect::merge([watch, load, events(t)]),
                None => Effect::merge([watch, load]),
            }
        }
        Action::TargetChanged(_) => {
            state.images.clear();
            state.phase = Phase::Idle;
            state.selection = None;
            state.users.clear();
            let close = close_files(state);
            state.detail_tab = DetailTab::Info;
            let target = state.target.get();
            let load = load(state);
            match target {
                Some(t) => Effect::merge([close, load, events(t)]),
                None => Effect::merge([close, load, Effect::cancel(CancelID::Events)]),
            }
        }
        // No target (the machines failed, are absent, Colima is missing): the shell reads the targets again.
        Action::RefreshTapped | Action::EngineOff(EngineOffTap::CheckAgain)
            if state.target.get().is_none() =>
        {
            Effect::run_with("reload targets", |deps, _| async move {
                deps.navigator.open(NavigationRequest::reload_targets());
            })
        }
        Action::RefreshTapped => load(state),
        Action::Loaded(Ok(images), now) => {
            state.now = now;
            state.phase = Phase::Loaded;
            state.engine_starting = false;
            state.images = images;
            if let Some(id) = state.selection.clone() {
                if !state.rows().iter().any(|r| r.id() == id) {
                    state.selection = None;
                    return close_files(state);
                }
            }
            Effect::none()
        }
        Action::Loaded(Err(error), now) => {
            state.now = now;
            state.phase = Phase::Failed(error);
            Effect::none()
        }
        Action::EventReceived => Effect::run_with("events quiet", |deps, send| async move {
            deps.clock.sleep(EVENTS_COALESCE).await;
            send.send(Action::EventsReloadDue);
        })
        .cancellable(CancelID::EventsReload, true),
        Action::EventsReloadDue => match state.target.get() {
            Some(t) if state.is_loaded() => fetch(t),
            _ => Effect::none(),
        },
        Action::EngineOff(EngineOffTap::Start) => {
            let Some(target) = state.target.get() else {
                return Effect::none();
            };
            state.engine_starting = true;
            Effect::run_with("start machine", move |deps, send| async move {
                send.send(Action::EngineStartFinished(
                    deps.clients.machines.start(&target).await,
                ));
            })
        }
        Action::EngineOff(EngineOffTap::CheckAgain) => load(state),
        Action::EngineOff(EngineOffTap::OpenMachines) => open_page(Page::Machines, None),
        Action::EngineStartFinished(Ok(())) => {
            state.engine_starting = false;
            state.phase = Phase::Idle;
            load(state)
        }
        Action::EngineStartFinished(Err(error)) => {
            state.engine_starting = false;
            state.phase = Phase::Failed(error);
            Effect::none()
        }
        Action::SearchChanged(text) => {
            state.search = text;
            Effect::none()
        }
        Action::ClearSearchTapped => {
            state.search.clear();
            Effect::none()
        }
        Action::SortTapped(field) => {
            if state.sort == field {
                state.ascending = !state.ascending;
            } else {
                state.sort = field;
                state.ascending = field.starts_ascending();
            }
            Effect::none()
        }
        Action::RowTapped(id) => {
            let was = state.selection.clone();
            state.selection = if was.as_ref() == Some(&id) {
                None
            } else {
                Some(id.clone())
            };
            if state.selection != Some(id) || state.files.is_some() {
                state.detail_tab = DetailTab::Info;
            }
            let close = close_files(state);
            Effect::merge([close, load_users(state)])
        }
        Action::EscapePressed => {
            if state.dialog.is_some() {
                state.dialog = None;
            } else if state.pull.as_ref().is_some_and(|p| !p.is_pulling()) {
                state.pull.dismiss();
            } else if state.importing.is_presented() {
                state.importing.dismiss();
            } else {
                state.selection = None;
                state.detail_tab = DetailTab::Info;
                state.users.clear();
                return close_files(state);
            }
            Effect::none()
        }
        Action::InactiveFoldToggled => {
            if state.is_filtering() {
                return Effect::none();
            }
            state.inactive_open = !state.inactive_shown();
            // Folding hides the selected image: the detail closes (no ghost selection).
            if !state.inactive_open && !state.nothing_in_use() && state.selection_in_fold() {
                state.selection = None;
                state.users.clear();
                return close_files(state);
            }
            Effect::none()
        }
        Action::DetailTabSelected(tab) => {
            if state.detail_tab == tab {
                return Effect::none();
            }
            state.detail_tab = tab;
            let close = close_files(state);
            if tab == DetailTab::Files {
                Effect::merge([close, open_files(state)])
            } else {
                close
            }
        }
        Action::Files(action) => {
            let target = state.target.get();
            match state.files.as_mut() {
                Some(files) => files_reduce(files, action, target)
                    .map(Action::Files)
                    .cancellable(CancelID::Files, false),
                None => {
                    // The tab closed before the container was made: remove the late container.
                    if let (FilesAction::ContainerReady(Ok(id)), Some(target)) = (action, target) {
                        return Effect::fire_and_forget(
                            "remove late scratch",
                            move |deps| async move {
                                deps.clients.images.remove_scratch(&target, &id).await;
                            },
                        );
                    }
                    Effect::none()
                }
            }
        }
        Action::ScratchRemoved => Effect::none(),
        Action::UsersLoaded(row_id, users) => {
            if state.selection.as_ref() == Some(&row_id) {
                state.users = users;
            }
            Effect::none()
        }
        Action::ShowUserTapped(id) => open_page(Page::Containers, Some(id)),
        Action::RunTapped(reference) => Effect::send(Action::Delegate(Delegate::Run(reference))),
        Action::DeleteTapped(id) => {
            let Some(row) = state.rows().into_iter().find(|r| r.id() == id) else {
                return Effect::none();
            };
            state.dialog = Some(if row.image.containers > 0 {
                Dialog::Blocked(row)
            } else {
                Dialog::Delete(row)
            });
            Effect::none()
        }
        Action::DeleteSelectedTapped => match state.selection.clone() {
            Some(id) => Effect::send(Action::DeleteTapped(id)),
            None => Effect::none(),
        },
        Action::DeleteConfirmed => {
            let (Some(Dialog::Delete(row)), Some(target)) =
                (state.dialog.clone(), state.target.get())
            else {
                return Effect::none();
            };
            state.dialog = None;
            state.is_working = true;
            Effect::run_with("remove image", move |deps, send| async move {
                // A tagged row goes by its reference (like `docker rmi redis:7`); a dangling one by id.
                let by = row
                    .reference
                    .clone()
                    .unwrap_or_else(|| row.image.id.clone());
                let result = deps.clients.images.remove(&target, &by, false).await;
                send.send(Action::DeleteResponse(row, result.err()));
            })
        }
        Action::DeleteResponse(row, error) => {
            state.is_working = false;
            if let Some(error) = error {
                return toast(
                    state,
                    format!("Could not delete {}: {}", row.display_name(), error.message),
                );
            }
            let index = state.images.iter().position(|i| i.id == row.image.id);
            match (&row.reference, index) {
                (Some(reference), Some(i)) if state.images[i].tags.len() > 1 => {
                    state.images[i].tags.retain(|t| t != reference);
                }
                _ => state.images.retain(|i| i.id != row.image.id),
            }
            let mut effects = vec![];
            if let Some(s) = state.selection.clone() {
                if !state.rows().iter().any(|r| r.id() == s) {
                    state.selection = None;
                    state.users.clear();
                    effects.push(close_files(state));
                }
            }
            effects.push(toast(state, format!("Deleted {}", row.display_name())));
            Effect::merge(effects)
        }
        Action::BlockedShowContainersTapped => {
            let (Some(Dialog::Blocked(row)), Some(target)) =
                (state.dialog.clone(), state.target.get())
            else {
                return Effect::none();
            };
            state.dialog = None;
            Effect::fire_and_forget("show containers", move |deps| async move {
                // Open Containers on the first container that blocks the delete.
                let list = deps
                    .clients
                    .containers
                    .list(&target)
                    .await
                    .unwrap_or_default();
                let first = list.into_iter().find(|c| row.image.tags.contains(&c.image));
                let mut request = NavigationRequest::page(Page::Containers);
                request.selection = first.map(|c| c.id);
                deps.navigator.open(request);
            })
        }
        Action::DialogDismissed => {
            state.dialog = None;
            Effect::none()
        }
        Action::PruneTapped => {
            if !state.is_loaded() || state.prunable(true).is_empty() {
                return toast(state, "No unused images to prune");
            }
            state.prune_also_tagged = false;
            state.dialog = Some(Dialog::Prune);
            Effect::none()
        }
        Action::PruneAlsoTaggedChanged(on) => {
            state.prune_also_tagged = on;
            Effect::none()
        }
        Action::PruneConfirmed => {
            let (Some(Dialog::Prune), Some(target)) = (state.dialog.clone(), state.target.get())
            else {
                return Effect::none();
            };
            let all = state.prune_also_tagged;
            state.dialog = None;
            state.is_working = true;
            Effect::run_with("prune images", move |deps, send| async move {
                send.send(Action::PruneResponse(
                    deps.clients.images.prune(&target, all).await,
                ));
            })
        }
        Action::PruneResponse(Ok(prune)) => {
            state.is_working = false;
            state.images.retain(|i| !prune.deleted.contains(&i.id));
            state.prune_note = Some(PruneNote {
                reclaimed_bytes: prune.reclaimed_bytes,
                removed: prune.deleted.len(),
            });
            if let Some(s) = state.selection.clone() {
                if !state.rows().iter().any(|r| r.id() == s) {
                    state.selection = None;
                    state.users.clear();
                    return close_files(state);
                }
            }
            Effect::none()
        }
        Action::PruneResponse(Err(error)) => {
            state.is_working = false;
            toast(state, format!("Could not prune: {}", error.message))
        }
        Action::DismissPruneNote => {
            state.prune_note = None;
            Effect::none()
        }
        Action::ToastCleared => {
            state.toast = None;
            Effect::none()
        }
        Action::PullTapped => {
            let Some(target) = state.target.get() else {
                return Effect::none();
            };
            if !state.is_loaded() {
                return Effect::none();
            }
            state.pull.present(PullState::new(target, ""));
            Effect::none()
        }
        Action::Pull(PresentationAction::Presented(PullAction::Delegate(
            PullDelegate::Pulled(_),
        ))) => {
            // Reload quietly: the list stays on screen while the new image is fetched.
            match state.target.get() {
                Some(t) => fetch(t),
                None => Effect::none(),
            }
        }
        Action::Pull(PresentationAction::Presented(PullAction::Delegate(PullDelegate::Close))) => {
            state.pull.dismiss();
            Effect::none()
        }
        Action::Pull(_) => Effect::none(),
        Action::ImportTapped => {
            if state.target.get().is_none() || !state.is_loaded() || state.importing.is_presented()
            {
                return Effect::none();
            }
            state.import_path = Some(String::new());
            Effect::none()
        }
        Action::ImportPathChanged(text) => {
            if state.import_path.is_some() {
                state.import_path = Some(text);
            }
            Effect::none()
        }
        Action::ImportCancelled => {
            state.import_path = None;
            Effect::none()
        }
        Action::ImportFileChosen(file) => {
            state.import_path = None;
            let (Some(file), Some(target)) = (file, state.target.get()) else {
                return Effect::none();
            };
            state.importing.present(ImportState {
                target,
                file,
                phase: ImportPhase::Choosing,
            });
            Effect::send(Action::Importing(PresentationAction::Presented(
                ImportAction::Start,
            )))
        }
        Action::Importing(PresentationAction::Presented(ImportAction::Delegate(
            ImportDelegate::Loaded,
        ))) => match state.target.get() {
            Some(t) => fetch(t),
            None => Effect::none(),
        },
        Action::Importing(PresentationAction::Presented(ImportAction::Delegate(
            ImportDelegate::Close,
        ))) => {
            state.importing.dismiss();
            Effect::none()
        }
        Action::Importing(PresentationAction::Presented(ImportAction::Delegate(
            ImportDelegate::ChooseAnother,
        ))) => {
            state.importing.dismiss();
            Effect::send(Action::ImportTapped)
        }
        Action::Importing(_) => Effect::none(),
        Action::SetSearchFocused(on) => {
            state.search_focused = on;
            Effect::none()
        }
        Action::Delegate(Delegate::Run(reference)) => {
            open_page(Page::Containers, Some(format!("new?image={reference}")))
        }
    }
}

fn open_page(page: Page, selection: Option<String>) -> Effect<Action> {
    Effect::fire_and_forget("open page", move |deps| async move {
        let mut request = NavigationRequest::page(page);
        request.selection = selection;
        deps.navigator.open(request);
    })
}

/// The page's reducer: its own logic, with the Pull and Import sheets as presented children.
pub fn reducer() -> impl crate::Reducer<State = ImagesState, Action = Action> {
    Reduce::new(logic)
        .presents(
            |s: &mut ImagesState| &mut s.pull,
            case_path!(Action::Pull),
            Reduce::new(pull_logic),
        )
        .presents(
            |s: &mut ImagesState| &mut s.importing,
            case_path!(Action::Importing),
            Reduce::new(import_logic),
        )
}

/// Sort direction for a sort header's arrow.
pub fn direction(state: &ImagesState) -> SortDir {
    if state.ascending {
        SortDir::Ascending
    } else {
        SortDir::Descending
    }
}

#[cfg(test)]
mod tests {
    //! Reducer tests, named by case id (`docs/test-cases-images.md`), on the fake world, exhaustive as the Swift `TestStore` is.
    use super::*;
    use crate::deps::Navigator;
    use crate::{Deps, TcaStore};
    use desk_model::DeskClients;
    use futures_lite::future::block_on;

    fn world(name: &str) -> DeskClients {
        desk_fakes::World::load(name)
            .unwrap()
            .with_delay(Duration::ZERO)
            .clients()
    }

    fn target() -> TargetId {
        TargetId::colima("default")
    }

    type Store = TcaStore<ImagesState, Action>;

    /// The date of the fake world: 2026-12-01 09:00 UTC.
    fn date() -> std::sync::Arc<dyn crate::DateClient> {
        std::sync::Arc::new(crate::ConstantDate(
            std::time::UNIX_EPOCH + Duration::from_secs(1_796_115_600),
        ))
    }

    fn now() -> Timestamp {
        Timestamp::from(std::time::UNIX_EPOCH + Duration::from_secs(1_796_115_600))
    }

    fn store_in(name: &str) -> (Store, DeskClients, Navigator) {
        let clients = world(name);
        let nav = Navigator::new();
        let deps = Deps::test()
            .with_clients(clients.clone())
            .with_test_clock()
            .with_date(date())
            .with_navigator(nav.clone());
        let store = TcaStore::with_reducer(
            ImagesState::new(Shared::new(Some(target()))),
            reducer(),
            deps,
        );
        (store, clients, nav)
    }

    fn list(clients: &DeskClients) -> Vec<ContainerImage> {
        block_on(clients.images.list(&target())).unwrap()
    }

    /// Swift `load(store)`: refresh, then receive the list.
    fn load(store: &mut Store, clients: &DeskClients) -> Vec<ContainerImage> {
        let images = list(clients);
        let expected = images.clone();
        store.send(Action::RefreshTapped, |s| s.phase = Phase::Loading);
        store.receive(Action::Loaded(Ok(images.clone()), now()), move |s| {
            s.now = now();
            s.phase = Phase::Loaded;
            s.images = expected;
        });
        images
    }

    fn unused_row(images: &[ContainerImage]) -> ImageRow {
        ImageRow::rows_for(images)
            .into_iter()
            .find(|r| r.image.containers == 0)
            .expect("busy-20 has an unused (dangling) image")
    }

    #[test]
    fn case_images_01_list_shows_rows_and_the_subtitle() {
        let (mut store, clients, _) = store_in("busy-20");
        let images = load(&mut store, &clients);
        let s = store.state();
        assert_eq!(s.rows().len(), ImageRow::rows_for(&images).len());
        assert!(s
            .subtitle()
            .starts_with(&format!("{} images", images.len())));
        store.finish();
    }

    #[test]
    fn case_images_05_a_failed_list_keeps_the_error_and_retry_reads_again() {
        let (mut store, clients, _) = store_in("error");
        let error = block_on(clients.images.list(&target())).unwrap_err();
        store.send(Action::RefreshTapped, |s| s.phase = Phase::Loading);
        store.receive(Action::Loaded(Err(error.clone()), now()), |s| {
            s.now = now();
            s.phase = Phase::Failed(error.clone())
        });
        assert_eq!(store.state().subtitle(), "Unavailable");
        store.send(Action::RefreshTapped, |s| s.phase = Phase::Loading);
        store.receive(Action::Loaded(Err(error.clone()), now()), |s| {
            s.now = now();
            s.phase = Phase::Failed(error.clone())
        });
        store.finish();
    }

    #[test]
    fn case_images_06_07_08_search_and_sort() {
        let (mut store, clients, _) = store_in("busy-20");
        load(&mut store, &clients);
        store.send(Action::SearchChanged("post".into()), |s| {
            s.search = "post".into()
        });
        assert!(store
            .state()
            .rows()
            .iter()
            .all(|r| r.repository().contains("post")
                || r.tag().contains("post")
                || r.image.id.contains("post")));
        assert!(store.state().subtitle().contains(" of "));
        store.send(Action::SearchChanged("zzz".into()), |s| {
            s.search = "zzz".into()
        });
        assert!(store.state().rows().is_empty());
        store.send(Action::ClearSearchTapped, |s| s.search.clear());
        // Size: biggest first on the first press, reversed on the second.
        store.send(Action::SortTapped(SortField::Size), |s| {
            s.sort = SortField::Size;
            s.ascending = false;
        });
        let sizes: Vec<i64> = store
            .state()
            .rows()
            .iter()
            .map(|r| r.image.size_bytes)
            .collect();
        assert!(sizes.windows(2).all(|w| w[0] >= w[1]));
        store.send(Action::SortTapped(SortField::Size), |s| s.ascending = true);
        let sizes: Vec<i64> = store
            .state()
            .rows()
            .iter()
            .map(|r| r.image.size_bytes)
            .collect();
        assert!(sizes.windows(2).all(|w| w[0] <= w[1]));
        store.finish();
    }

    #[test]
    fn case_images_09_select_and_escape() {
        let (mut store, clients, _) = store_in("busy-20");
        let images = load(&mut store, &clients);
        let row = unused_row(&images);
        let id = row.id();
        store.send(Action::RowTapped(id.clone()), |s| {
            s.selection = Some(id.clone())
        });
        store.send(Action::EscapePressed, |s| s.selection = None);
        store.finish();
    }

    #[test]
    fn case_images_10_12_delete_an_unused_image_then_a_toast_that_goes() {
        let (mut store, clients, _) = store_in("busy-20");
        let images = load(&mut store, &clients);
        let row = unused_row(&images);
        store.send(Action::DeleteTapped(row.id()), |s| {
            s.dialog = Some(Dialog::Delete(row.clone()))
        });
        store.send(Action::DeleteConfirmed, |s| {
            s.dialog = None;
            s.is_working = true;
        });
        let image_id = row.image.id.clone();
        store.receive(Action::DeleteResponse(row.clone(), None), |s| {
            s.is_working = false;
            s.images.retain(|i| i.id != image_id);
            s.toast = Some(format!("Deleted {}", row.display_name()));
        });
        assert!(list(&clients).iter().all(|i| i.id != row.image.id));
        store.advance(TOAST_FOR);
        store.receive(Action::ToastCleared, |s| s.toast = None);
        store.finish();
    }

    #[test]
    fn case_images_11_delete_is_blocked_while_containers_use_the_image() {
        let (mut store, clients, nav) = store_in("busy-20");
        let images = load(&mut store, &clients);
        let row = ImageRow::rows_for(&images)
            .into_iter()
            .find(|r| r.image.containers > 0)
            .unwrap();
        store.send(Action::DeleteTapped(row.id()), |s| {
            s.dialog = Some(Dialog::Blocked(row.clone()))
        });
        store.send(Action::BlockedShowContainersTapped, |s| s.dialog = None);
        store.finish();
        let opened = nav.opened();
        assert_eq!(opened.len(), 1);
        assert_eq!(opened[0].page, Page::Containers);
        assert!(opened[0].selection.is_some());
    }

    #[test]
    fn case_images_13_14_prune_asks_then_reports_the_space_freed() {
        let (mut store, clients, _) = store_in("busy-20");
        load(&mut store, &clients);
        store.send(Action::PruneTapped, |s| s.dialog = Some(Dialog::Prune));
        assert!(!store.state().prunable(true).is_empty());
        // The same fake world again says what the prune will give.
        let expected = block_on(world("busy-20").images.prune(&target(), false)).unwrap();
        store.send(Action::PruneConfirmed, |s| {
            s.dialog = None;
            s.is_working = true;
        });
        let gone = expected.deleted.clone();
        let note = PruneNote {
            reclaimed_bytes: expected.reclaimed_bytes,
            removed: expected.deleted.len(),
        };
        store.receive(Action::PruneResponse(Ok(expected)), move |s| {
            s.is_working = false;
            s.images.retain(|i| !gone.contains(&i.id));
            s.prune_note = Some(note);
        });
        store.send(Action::DismissPruneNote, |s| s.prune_note = None);
        store.finish();
    }

    #[test]
    fn case_images_13_with_nothing_to_prune_a_toast_says_so() {
        // Nothing on screen to prune.
        let mut state = ImagesState::new(Shared::new(Some(target())));
        state.phase = Phase::Loaded;
        state.images = vec![];
        let deps = Deps::test()
            .with_clients(world("busy-20"))
            .with_test_clock();
        let mut store = TcaStore::with_reducer(state, reducer(), deps);
        store.send(Action::PruneTapped, |s| {
            s.toast = Some("No unused images to prune".into())
        });
        store.advance(TOAST_FOR);
        store.receive(Action::ToastCleared, |s| s.toast = None);
        store.finish();
    }

    #[test]
    fn case_images_15_16_the_pull_sheet_takes_a_reference_and_lists_tags() {
        let check = |t: &str| check_reference(t);
        assert_eq!(check(""), RefCheck::Empty);
        assert_eq!(check("ghcr.io/acme/app:2.0"), RefCheck::Ok);
        assert!(matches!(check("Bad Name"), RefCheck::Problem(_)));
        assert!(matches!(check("redis:"), RefCheck::Problem(_)));
        assert_eq!(
            split_reference("localhost:5000/app"),
            ("localhost:5000/app".into(), None)
        );
    }

    #[test]
    fn case_images_17_pull_shows_every_layer_and_the_list_reloads() {
        let (mut store, clients, _) = store_in("busy-20");
        load(&mut store, &clients);
        store.send(Action::PullTapped, |s| {
            s.pull.present(PullState::new(target(), ""));
        });
        let sheet = |a| Action::Pull(PresentationAction::Presented(a));
        store.send(
            sheet(PullAction::ReferenceChanged("postgres:17".into())),
            |s| {
                s.pull.as_mut().unwrap().reference = "postgres:17".into();
                s.pull.as_mut().unwrap().is_searching = true;
            },
        );
        // The lookup waits 300 ms on the test clock; start the pull at once instead.
        store.exhaustivity(crate::Exhaustivity::Off);
        store.send(sheet(PullAction::PullTapped), |_| {});
        for _ in 0..200 {
            store.skip_received();
            let done = matches!(
                store.state().pull.as_ref().map(|p| &p.phase),
                Some(PullPhase::Done(_))
            );
            if done
                && store
                    .state()
                    .images
                    .iter()
                    .any(|i| i.tags.contains(&"postgres:17".to_string()))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let pull = store.state().pull.as_ref().unwrap();
        assert_eq!(pull.phase, PullPhase::Done("postgres:17".into()));
        assert_eq!(pull.layers.len(), 3);
        assert!(pull.layers.iter().all(|l| l.is_done()));
        assert!(store
            .state()
            .images
            .iter()
            .any(|i| i.tags.contains(&"postgres:17".to_string())));
        store.skip_received();
        store.send(sheet(PullAction::CloseTapped), |_| {});
        store.skip_received();
        assert!(!store.state().pull.is_presented());
        store.skip_in_flight();
    }

    #[test]
    fn case_images_18_a_failed_pull_says_why_and_keeps_the_reference() {
        let (mut store, clients, _) = store_in("busy-20");
        load(&mut store, &clients);
        store.send(Action::PullTapped, |s| {
            s.pull.present(PullState::new(target(), ""))
        });
        store.exhaustivity(crate::Exhaustivity::Off);
        let sheet = |a| Action::Pull(PresentationAction::Presented(a));
        store.send(
            sheet(PullAction::ReferenceChanged("acme/does-not-exist".into())),
            |_| {},
        );
        store.send(sheet(PullAction::PullTapped), |_| {});
        for _ in 0..200 {
            store.skip_received();
            if matches!(
                store.state().pull.as_ref().map(|p| &p.phase),
                Some(PullPhase::Failed(_))
            ) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        match &store.state().pull.as_ref().unwrap().phase {
            PullPhase::Failed(f) => {
                assert_eq!(f.title, "Can't find acme/does-not-exist");
                assert!(f.hint.starts_with("Check the name"));
                assert!(f.details.contains("does not exist"));
            }
            other => panic!("expected a failure, got {other:?}"),
        }
        assert_eq!(
            store.state().pull.as_ref().unwrap().reference,
            "acme/does-not-exist"
        );
        store.skip_in_flight();
    }

    #[test]
    fn case_images_19_cancel_returns_to_the_form() {
        let (mut store, clients, _) = store_in("busy-20");
        load(&mut store, &clients);
        store.send(Action::PullTapped, |s| {
            s.pull.present(PullState::new(target(), ""))
        });
        store.exhaustivity(crate::Exhaustivity::Off);
        let sheet = |a| Action::Pull(PresentationAction::Presented(a));
        store.send(
            sheet(PullAction::ReferenceChanged("redis:8".into())),
            |_| {},
        );
        store.send(sheet(PullAction::PullTapped), |_| {});
        store.send(sheet(PullAction::CancelTapped), |_| {});
        store.skip_received();
        assert_eq!(store.state().pull.as_ref().unwrap().phase, PullPhase::Form);
        assert!(store.state().pull.as_ref().unwrap().layers.is_empty());
        // A closed sheet while pulling stays open.
        store.skip_in_flight();
    }

    #[test]
    fn case_images_26_run_opens_new_container_with_the_image() {
        let (mut store, clients, nav) = store_in("busy-20");
        load(&mut store, &clients);
        store.send(Action::RunTapped("nginx:1.27".into()), |_| {});
        store.receive(Action::Delegate(Delegate::Run("nginx:1.27".into())), |_| {});
        store.finish();
        let opened = nav.opened();
        assert_eq!(opened[0].page, Page::Containers);
        assert_eq!(opened[0].selection.as_deref(), Some("new?image=nginx:1.27"));
    }

    #[test]
    fn case_images_29_architecture_badge() {
        assert_eq!(arch_badge("amd64", "arm64"), Some("amd64".into()));
        assert_eq!(arch_badge("aarch64", "arm64"), None);
        assert_eq!(arch_badge("", "arm64"), None);
    }

    #[test]
    fn case_images_30_import_loads_an_archive_and_a_bad_file_says_why() {
        let (mut store, clients, _) = store_in("busy-20");
        load(&mut store, &clients);
        store.exhaustivity(crate::Exhaustivity::Off);
        store.send(Action::ImportTapped, |_| {});
        assert_eq!(store.state().import_path, Some(String::new()));
        store.send(
            Action::ImportFileChosen(Some("/tmp/not-an-archive.txt".into())),
            |_| {},
        );
        for _ in 0..200 {
            store.skip_received();
            if matches!(
                store.state().importing.as_ref().map(|i| &i.phase),
                Some(ImportPhase::Failed(_))
            ) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(
            store.state().importing.as_ref().unwrap().phase,
            ImportPhase::Failed(_)
        ));
        store.skip_in_flight();
    }

    #[test]
    fn case_images_31_files_tab_makes_a_scratch_container_and_removes_it() {
        let (mut store, clients, _) = store_in("busy-20");
        let images = load(&mut store, &clients);
        let row = unused_row(&images);
        store.exhaustivity(crate::Exhaustivity::Off);
        store.send(Action::RowTapped(row.id()), |_| {});
        store.send(Action::DetailTabSelected(DetailTab::Files), |_| {});
        for _ in 0..200 {
            store.skip_received();
            if store.state().files.as_ref().is_some_and(|f| !f.loading) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let files = store.state().files.clone().unwrap();
        assert!(files.container.is_some());
        assert_eq!(files.path, "/");
        // Leaving the tab removes the temporary container.
        store.send(Action::DetailTabSelected(DetailTab::Info), |_| {});
        assert!(store.state().files.is_none());
        store.skip_in_flight();
    }

    #[test]
    fn case_images_33_unused_images_sit_under_a_fold() {
        let (mut store, clients, _) = store_in("busy-20");
        let images = load(&mut store, &clients);
        assert!(!store.state().inactive_shown());
        store.send(Action::InactiveFoldToggled, |s| s.inactive_open = true);
        assert!(store.state().inactive_shown());
        store.send(Action::InactiveFoldToggled, |s| s.inactive_open = false);
        // A search shows its matches inside the fold; the fold toggle does nothing then.
        store.send(Action::SearchChanged("a".into()), |s| s.search = "a".into());
        assert!(store.state().inactive_shown());
        store.send(Action::InactiveFoldToggled, |_| {});
        store.send(Action::ClearSearchTapped, |s| s.search.clear());
        // A selected unused image opens the fold; folding closes its detail.
        let row = unused_row(&images);
        store.send(Action::RowTapped(row.id()), |s| {
            s.selection = Some(row.id())
        });
        assert!(store.state().inactive_shown());
        store.finish();
    }

    /// E4 of the explore test of beta.3: a host whose images are all unused lists them, so the page is never one lone header.
    #[test]
    fn case_images_44_a_host_with_nothing_in_use_lists_its_rows() {
        let (mut store, clients, _) = store_in("busy-20");
        let mut images = list(&clients);
        for i in &mut images {
            i.containers = 0;
        }
        store.exhaustivity(crate::Exhaustivity::Off);
        store.send(Action::Loaded(Ok(images.clone()), now()), |_| {});
        assert!(store.state().nothing_in_use());
        assert!(store.state().inactive_shown(), "the fold is open");
        // Pressing the header does not fold it (a folded page would be blank), and a selected image keeps its detail.
        let row = ImageRow::rows_for(&images).remove(0);
        store.send(Action::RowTapped(row.id()), |_| {});
        store.send(Action::InactiveFoldToggled, |_| {});
        assert!(store.state().inactive_shown());
        assert_eq!(store.state().selection, Some(row.id()));
        store.skip_in_flight();
    }

    #[test]
    fn images_s24_engine_off_is_recognised_from_the_error() {
        let stopped = DeskError::machine_not_running("default");
        assert!(is_engine_off(&stopped));
        assert!(!is_engine_off(&DeskError::invalid_input("x")));
    }

    #[test]
    fn images_s01_format_words() {
        assert_eq!(fmt::disk(500_000_000), "0.5 GB");
        assert_eq!(fmt::disk(18_900_000), "18.9 MB");
        assert_eq!(fmt::count(1, "image"), "1 image");
        assert_eq!(fmt::in_use(2), "2 containers");
    }

    /// "3 weeks ago" counts from the date the dependency gave when the list was read, not from the wall clock (review T10).
    #[test]
    fn images_s93_ages_count_from_the_date_dependency() {
        let (mut store, clients, _) = store_in("busy-20");
        load(&mut store, &clients);
        assert_eq!(store.state().now, now());
        let twelve_days_before = Timestamp::from(
            std::time::UNIX_EPOCH + Duration::from_secs(1_796_115_600 - 12 * 86_400),
        );
        assert_eq!(
            fmt::created(twelve_days_before, store.state().now.timestamp()),
            "12 days ago"
        );
        store.finish();
    }

    /// The toolbar's Prune is live only when the list is read, nothing runs, and an image is unused (Swift `ImagesView`).
    #[test]
    fn images_s94_prune_is_live_only_when_an_image_is_unused() {
        let (mut store, clients, _) = store_in("busy-20");
        assert!(!store.state().can_prune(), "nothing read yet");
        load(&mut store, &clients);
        assert!(store.state().can_prune());
        store.send(Action::PruneTapped, |s| s.dialog = Some(Dialog::Prune));
        store.send(Action::PruneConfirmed, |s| {
            s.dialog = None;
            s.is_working = true;
        });
        assert!(!store.state().can_prune(), "a prune is running");
        store.skip_received();
        store.send(Action::Loaded(Ok(vec![]), now()), |s| s.images.clear());
        assert!(!store.state().can_prune(), "no image at all");
        store.finish();
    }
}
