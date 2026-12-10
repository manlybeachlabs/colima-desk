// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The state, actions and reducers of the four detail tabs of a container: Logs, Terminal, Stats and Files (specs
//! `docs/spec-containers-logs-terminal.md`, `docs/spec-containers-stats-files.md`; Swift twins `LogsFeature`, `StatsFeature`,
//! `FilesFeature`, DeskTerminal's pane).
//!
//! Each tab is a module with its own `State`, `Action` and a pure `reduce`. The tab's view owns the state and the effect runner of its
//! tab: it lives while the tab shows and its `Drop` cancels the streams. What the desktop must do (copy text, ask where to save, write
//! a file) is an effect: on `deps.host` or against the filesystem, as in `desk_state::containers`.
//!
//! The lines of a log live in the log view's own buffer (`castle_kit::log_view`, 200,000 lines): the reducer counts and orders what the
//! stream brings and says what the view must do; it never holds a second copy of 100,000 lines.

use crate::Effect;
use desk_model::{DeskError, TargetId};
use std::time::Duration;

/// How long a toast stays.
pub const TOAST_FOR: Duration = Duration::from_secs(4);

pub fn failure_words(e: &DeskError) -> String {
    match &e.recovery {
        Some(r) => format!("{}. {}", e.message, r),
        None => e.message.clone(),
    }
}

// =================================================================================================================================
// Logs
// =================================================================================================================================

pub mod logs {
    use super::*;
    use desk_model::{LogLine, LogOptions, Timestamp};
    use std::path::PathBuf;

    #[derive(Hash, PartialEq, Eq, Debug)]
    enum CancelID {
        Stream,
        Toast,
        Save,
    }

    /// Lines to start with.
    pub const TAIL: u32 = 500;
    /// Most lines handed to the view in one action (a burst arrives as a few big batches, never one action per line).
    pub const BATCH: usize = 4_000;

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Phase {
        Connecting,
        Streaming,
        /// The container stopped (the stream closed cleanly).
        Ended,
        Failed(DeskError),
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct LogsState {
        pub target: TargetId,
        pub id: String,
        pub name: String,
        pub phase: Phase,
        /// The time of the newest line seen: a reconnect asks for what came after it.
        pub last_time: Option<Timestamp>,
        /// How many lines the stream has brought since the view was last cleared.
        pub lines: usize,
        pub toast: Option<String>,
    }

    impl LogsState {
        pub fn new(target: TargetId, id: impl Into<String>, name: impl Into<String>) -> Self {
            Self {
                target,
                id: id.into(),
                name: name.into(),
                phase: Phase::Connecting,
                last_time: None,
                lines: 0,
                toast: None,
            }
        }

        /// The file name a saved log gets (`shop-web-1.log`).
        pub fn file_name(&self) -> String {
            format!("{}.log", self.name)
        }

        /// What a (re)connect asks for: the tail the first time, then what came after the last line (a millisecond later, so no line
        /// shows twice).
        pub fn options(&self) -> LogOptions {
            match self.last_time {
                Some(t) => LogOptions {
                    tail: None,
                    follow: true,
                    since: Timestamp::from_timestamp_millis(t.timestamp_millis() + 1),
                    timestamps: true,
                },
                None => LogOptions {
                    tail: Some(TAIL),
                    follow: true,
                    since: None,
                    timestamps: true,
                },
            }
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    pub enum LogsAction {
        OnAppear,
        OnDisappear,
        Lines(Vec<LogLine>),
        StreamEnded,
        StreamFailed(DeskError),
        /// Reconnect and Try Again.
        Reconnect,
        /// The person cleared the view.
        Cleared,
        /// The person pressed Save: the desktop's save prompt asks where (`deps.host`); the text is the lines in view. A cancelled
        /// prompt ends here; a path comes back as [`LogsAction::SaveTo`].
        SaveRequested(String),
        /// The person chose where to save; the text is the lines in view.
        SaveTo {
            path: PathBuf,
            text: String,
        },
        Saved(Result<String, String>),
        DismissToast,
    }

    pub fn reduce(state: &mut LogsState, action: LogsAction) -> Effect<LogsAction> {
        use LogsAction as A;
        match action {
            A::OnAppear => {
                if state.phase != Phase::Connecting {
                    return Effect::none();
                }
                start(state)
            }
            A::OnDisappear => {
                if state.phase == Phase::Streaming {
                    state.phase = Phase::Connecting;
                }
                Effect::cancel(CancelID::Stream)
            }
            A::Lines(batch) => {
                state.phase = Phase::Streaming;
                state.lines += batch.len();
                if let Some(t) = batch.iter().filter_map(|l| l.time).max() {
                    if state.last_time.is_none_or(|old| t > old) {
                        state.last_time = Some(t);
                    }
                }
                Effect::none()
            }
            A::StreamEnded => {
                state.phase = Phase::Ended;
                Effect::none()
            }
            A::StreamFailed(e) => {
                state.phase = Phase::Failed(e);
                Effect::none()
            }
            A::Reconnect => {
                state.phase = Phase::Connecting;
                start(state)
            }
            A::Cleared => {
                state.lines = 0;
                state.last_time = None;
                Effect::none()
            }
            A::SaveRequested(text) => {
                let name = state.file_name();
                Effect::run_with(
                    "choose where to save the log",
                    move |deps, send| async move {
                        if let Ok(Some(path)) = deps.host.pick_save_path(name).recv().await {
                            send.send(A::SaveTo { path, text });
                        }
                    },
                )
                .cancellable(CancelID::Save, true)
            }
            A::SaveTo { path, text } => {
                Effect::run_with("save log", move |_deps, send| async move {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string());
                    let text = if text.ends_with('\n') || text.is_empty() {
                        text
                    } else {
                        text + "\n"
                    };
                    send.send(A::Saved(
                        std::fs::write(&path, text)
                            .map(|_| name)
                            .map_err(|e| e.to_string()),
                    ));
                })
            }
            A::Saved(Ok(name)) => say(state, format!("Saved {name}")),
            A::Saved(Err(why)) => say(state, format!("Could not save: {why}")),
            A::DismissToast => {
                state.toast = None;
                Effect::none()
            }
        }
    }

    fn say(state: &mut LogsState, text: String) -> Effect<LogsAction> {
        state.toast = Some(text);
        Effect::run_with("toast timeout", |deps, send| async move {
            deps.clock.sleep(TOAST_FOR).await;
            send.send(LogsAction::DismissToast);
        })
        .cancellable(CancelID::Toast, true)
    }

    fn start(state: &LogsState) -> Effect<LogsAction> {
        let (target, id, options) = (state.target.clone(), state.id.clone(), state.options());
        Effect::run_with("logs stream", move |deps, send| async move {
            let rx = match deps.clients.logs.container(&target, &id, options).await {
                Ok(rx) => rx,
                Err(e) => return send.send(LogsAction::StreamFailed(e)),
            };
            loop {
                let first = match rx.recv().await {
                    Ok(r) => r,
                    Err(_) => return send.send(LogsAction::StreamEnded),
                };
                let mut batch = Vec::new();
                let mut failed = None;
                match first {
                    Ok(l) => batch.push(l),
                    Err(e) => failed = Some(e),
                }
                while failed.is_none() && batch.len() < BATCH {
                    match rx.try_recv() {
                        Ok(Ok(l)) => batch.push(l),
                        Ok(Err(e)) => failed = Some(e),
                        Err(_) => break,
                    }
                }
                if !batch.is_empty() {
                    send.send(LogsAction::Lines(batch));
                }
                if let Some(e) = failed {
                    return send.send(LogsAction::StreamFailed(e));
                }
            }
        })
        .cancellable(CancelID::Stream, true)
    }
}

// =================================================================================================================================
// Terminal
// =================================================================================================================================

pub mod terminal {
    use super::*;
    use desk_model::{Container, TerminalSession, TerminalSize};
    use std::sync::Arc;

    #[derive(Hash, PartialEq, Eq, Debug)]
    enum CancelID {
        Open,
        Reload,
    }

    /// The shell the tab opens (there is no shell picker).
    pub const SHELL: &str = "/bin/sh";

    /// A session as an action carries it: equal when it is the same session.
    #[derive(Clone)]
    pub struct Session(pub Arc<dyn TerminalSession>);

    impl PartialEq for Session {
        fn eq(&self, other: &Self) -> bool {
            std::ptr::addr_eq(Arc::as_ptr(&self.0), Arc::as_ptr(&other.0))
        }
    }
    impl std::fmt::Debug for Session {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Session")
        }
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Phase {
        Idle,
        Connecting,
        /// A session is attached; the terminal view shows what happens in it, and its own Reconnect asks for a new one.
        Open,
        /// "Start the container first".
        NotRunning,
        Failed(String),
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct TerminalState {
        pub target: TargetId,
        pub id: String,
        pub name: String,
        pub running: bool,
        pub phase: Phase,
        /// The folder the shell starts in (Files > Open in Terminal); none: the shell's own start.
        pub dir: Option<String>,
    }

    impl TerminalState {
        pub fn new(
            target: TargetId,
            id: impl Into<String>,
            name: impl Into<String>,
            running: bool,
        ) -> Self {
            Self {
                target,
                id: id.into(),
                name: name.into(),
                running,
                phase: Phase::Idle,
                dir: None,
            }
        }

        /// The command that opens the shell: `/bin/sh`, or `/bin/sh` after a `cd` when a folder was asked for.
        pub fn command(&self) -> Vec<String> {
            match &self.dir {
                None => vec![SHELL.to_string()],
                Some(dir) => vec![
                    SHELL.to_string(),
                    "-c".into(),
                    format!("cd \"$1\" 2>/dev/null; exec {SHELL}"),
                    "sh".into(),
                    dir.clone(),
                ],
            }
        }

        /// The title above the screen ("web-1 · sh").
        pub fn title(&self) -> String {
            format!("{} · sh", self.name)
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    pub enum TerminalAction {
        /// The screen is laid out: open a shell at this size.
        OnAppear(TerminalSize),
        OnDisappear,
        Opened(Result<Session, DeskError>),
        /// The terminal's Reconnect button.
        Reconnect(TerminalSize),
        /// Try Again of "Start the container first": the list is read again.
        TryAgain(TerminalSize),
        Reloaded(TerminalSize, Result<Vec<Container>, DeskError>),
    }

    pub fn reduce(state: &mut TerminalState, action: TerminalAction) -> Effect<TerminalAction> {
        use TerminalAction as A;
        match action {
            A::OnAppear(size) => {
                if !matches!(state.phase, Phase::Idle) {
                    return Effect::none();
                }
                open(state, size)
            }
            A::OnDisappear => {
                if matches!(state.phase, Phase::Connecting) {
                    state.phase = Phase::Idle;
                }
                Effect::merge([
                    Effect::cancel(CancelID::Open),
                    Effect::cancel(CancelID::Reload),
                ])
            }
            A::Opened(Ok(_)) => {
                state.phase = Phase::Open;
                Effect::none()
            }
            A::Opened(Err(e)) => {
                state.phase = Phase::Failed(failure_words(&e));
                Effect::none()
            }
            A::Reconnect(size) => open(state, size),
            A::TryAgain(size) => {
                let (target, id) = (state.target.clone(), state.id.clone());
                Effect::run_with("reload containers", move |deps, send| async move {
                    send.send(A::Reloaded(
                        size,
                        deps.clients.containers.list(&target).await,
                    ));
                    let _ = id;
                })
                .cancellable(CancelID::Reload, true)
            }
            A::Reloaded(size, Ok(list)) => {
                state.running = list
                    .iter()
                    .find(|c| c.id == state.id)
                    .is_some_and(|c| c.state.is_running());
                if state.running {
                    open(state, size)
                } else {
                    state.phase = Phase::NotRunning;
                    Effect::none()
                }
            }
            A::Reloaded(_, Err(e)) => {
                state.phase = Phase::Failed(failure_words(&e));
                Effect::none()
            }
        }
    }

    fn open(state: &mut TerminalState, size: TerminalSize) -> Effect<TerminalAction> {
        if !state.running {
            state.phase = Phase::NotRunning;
            return Effect::cancel(CancelID::Open);
        }
        state.phase = Phase::Connecting;
        let (target, id, command) = (state.target.clone(), state.id.clone(), state.command());
        Effect::run_with("open shell", move |deps, send| async move {
            let r = deps
                .clients
                .exec
                .container(&target, &id, &command, size)
                .await
                .map(Session);
            send.send(TerminalAction::Opened(r));
        })
        .cancellable(CancelID::Open, true)
    }
}

// =================================================================================================================================
// Stats
// =================================================================================================================================

pub mod stats {
    use super::*;
    use desk_model::ContainerStats;
    use std::collections::BTreeSet;

    #[derive(Hash, PartialEq, Eq, Debug)]
    enum CancelID {
        Stream,
    }

    /// The charts show this many seconds.
    pub const WINDOW_SECONDS: f64 = 120.0;

    /// What the tab charts: one container, or a group (a Compose project) whose running members are summed.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum StatsTarget {
        Container { id: String, name: String },
        Group { name: String, ids: BTreeSet<String> },
    }

    impl StatsTarget {
        pub fn title(&self) -> &str {
            match self {
                StatsTarget::Container { name, .. } | StatsTarget::Group { name, .. } => name,
            }
        }
        pub fn is_group(&self) -> bool {
            matches!(self, StatsTarget::Group { .. })
        }
        pub fn contains(&self, id: &str) -> bool {
            match self {
                StatsTarget::Container { id: mine, .. } => mine == id,
                StatsTarget::Group { ids, .. } => ids.contains(id),
            }
        }
    }

    /// One point of the charts: the figures at one reading, speeds worked out from the growing totals.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct StatsPoint {
        /// Seconds since 1970.
        pub time: f64,
        pub cpu_percent: f64,
        pub memory_bytes: i64,
        pub memory_limit_bytes: i64,
        pub receive_rate: f64,
        pub send_rate: f64,
        pub read_rate: f64,
        pub write_rate: f64,
    }

    /// The growing totals of one reading, kept to work out the speed at the next one.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct StatsTotals {
        pub time: f64,
        pub received: i64,
        pub sent: i64,
        pub read: i64,
        pub written: i64,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Phase {
        Idle,
        Loading,
        Live,
        Paused,
        NotRunning,
        Failed(String),
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct StatsState {
        pub target_id: TargetId,
        pub target: StatsTarget,
        pub phase: Phase,
        pub points: Vec<StatsPoint>,
        pub totals: Option<StatsTotals>,
        /// How many members the last reading summed (a group).
        pub members: usize,
        /// A container that is not running gets no readings asked for (containers-stats-files-S45).
        pub running: bool,
    }

    impl StatsState {
        pub fn new(target_id: TargetId, target: StatsTarget, running: bool) -> Self {
            Self {
                target_id,
                target,
                phase: Phase::Idle,
                points: vec![],
                totals: None,
                members: 0,
                running,
            }
        }
        pub fn latest(&self) -> Option<&StatsPoint> {
            self.points.last()
        }
        pub fn is_streaming(&self) -> bool {
            matches!(self.phase, Phase::Loading | Phase::Live)
        }
    }

    /// Bytes per second between two totals; a total that went down (restart, a member left the group) is 0.
    pub fn rate(old: i64, new: i64, seconds: f64) -> f64 {
        if seconds <= 0.0 {
            0.0
        } else {
            (new - old).max(0) as f64 / seconds
        }
    }

    fn seconds_of(t: desk_model::Timestamp) -> f64 {
        t.timestamp_millis() as f64 / 1000.0
    }

    /// Adds one tick of readings (one per member) to the series and drops what is older than the window.
    pub fn append(
        readings: &[ContainerStats],
        points: &mut Vec<StatsPoint>,
        previous: &mut Option<StatsTotals>,
    ) {
        let Some(time) = readings.iter().map(|r| seconds_of(r.time)).reduce(f64::max) else {
            return;
        };
        let sum = |f: fn(&ContainerStats) -> i64| readings.iter().map(f).sum::<i64>();
        let totals = StatsTotals {
            time,
            received: sum(|r| r.network_rx_bytes),
            sent: sum(|r| r.network_tx_bytes),
            read: sum(|r| r.block_read_bytes),
            written: sum(|r| r.block_write_bytes),
        };
        let mut point = StatsPoint {
            time,
            cpu_percent: readings.iter().map(|r| r.cpu_percent).sum(),
            memory_bytes: sum(|r| r.memory_bytes),
            memory_limit_bytes: sum(|r| r.memory_limit_bytes),
            receive_rate: 0.0,
            send_rate: 0.0,
            read_rate: 0.0,
            write_rate: 0.0,
        };
        if let Some(old) = *previous {
            let seconds = totals.time - old.time;
            if seconds <= 0.0 {
                return;
            }
            point.receive_rate = rate(old.received, totals.received, seconds);
            point.send_rate = rate(old.sent, totals.sent, seconds);
            point.read_rate = rate(old.read, totals.read, seconds);
            point.write_rate = rate(old.written, totals.written, seconds);
        }
        points.push(point);
        *previous = Some(totals);
        let oldest = time - WINDOW_SECONDS;
        points.retain(|p| p.time >= oldest);
    }

    #[derive(Clone, Debug, PartialEq)]
    pub enum StatsAction {
        OnAppear,
        OnDisappear,
        Readings(Vec<ContainerStats>),
        StreamEnded,
        Failed(DeskError),
        TogglePause,
        Retry,
        /// The container started or stopped.
        RunningChanged(bool),
    }

    pub fn reduce(state: &mut StatsState, action: StatsAction) -> Effect<StatsAction> {
        use StatsAction as A;
        match action {
            A::OnAppear => {
                if matches!(state.phase, Phase::Idle | Phase::NotRunning) {
                    start(state, false)
                } else {
                    Effect::none()
                }
            }
            A::OnDisappear => {
                if state.is_streaming() {
                    state.phase = Phase::Idle;
                }
                Effect::cancel(CancelID::Stream)
            }
            A::Readings(readings) => {
                if !state.is_streaming() {
                    return Effect::none();
                }
                let mine: Vec<ContainerStats> = readings
                    .into_iter()
                    .filter(|r| state.target.contains(&r.container_id))
                    .collect();
                if mine.is_empty() {
                    state.phase = Phase::Loading;
                    state.members = 0;
                    return Effect::none();
                }
                append(&mine, &mut state.points, &mut state.totals);
                state.members = mine.len();
                state.phase = Phase::Live;
                Effect::none()
            }
            A::StreamEnded => {
                if state.is_streaming() {
                    state.phase = Phase::NotRunning;
                    state.members = 0;
                }
                Effect::none()
            }
            A::Failed(e) => {
                if state.is_streaming() {
                    state.phase = Phase::Failed(failure_words(&e));
                }
                Effect::none()
            }
            A::TogglePause => match state.phase {
                Phase::Live | Phase::Loading => {
                    state.phase = Phase::Paused;
                    Effect::cancel(CancelID::Stream)
                }
                Phase::Paused => start(state, true),
                _ => Effect::none(),
            },
            A::Retry => start(state, false),
            A::RunningChanged(running) => {
                state.running = running;
                if !running && (state.is_streaming() || state.phase == Phase::Paused) {
                    state.phase = Phase::NotRunning;
                    state.members = 0;
                    return Effect::cancel(CancelID::Stream);
                }
                Effect::none()
            }
        }
    }

    fn start(state: &mut StatsState, keep_points: bool) -> Effect<StatsAction> {
        if !keep_points {
            state.points.clear();
            state.totals = None;
        }
        state.members = 0;
        if !state.running {
            state.phase = Phase::NotRunning;
            return Effect::cancel(CancelID::Stream);
        }
        state.phase = Phase::Loading;
        let (target_id, target) = (state.target_id.clone(), state.target.clone());
        Effect::run_with("stats stream", move |deps, send| async move {
            match target {
                StatsTarget::Container { id, .. } => {
                    match deps.clients.stats.container(&target_id, &id).await {
                        Err(e) => send.send(StatsAction::Failed(e)),
                        Ok(rx) => {
                            while let Ok(r) = rx.recv().await {
                                match r {
                                    Ok(one) => send.send(StatsAction::Readings(vec![one])),
                                    Err(e) => return send.send(StatsAction::Failed(e)),
                                }
                            }
                            send.send(StatsAction::StreamEnded);
                        }
                    }
                }
                StatsTarget::Group { .. } => match deps.clients.stats.all(&target_id).await {
                    Err(e) => send.send(StatsAction::Failed(e)),
                    Ok(rx) => {
                        while let Ok(r) = rx.recv().await {
                            match r {
                                Ok(many) => send.send(StatsAction::Readings(many)),
                                Err(e) => return send.send(StatsAction::Failed(e)),
                            }
                        }
                        send.send(StatsAction::StreamEnded);
                    }
                },
            }
        })
        .cancellable(CancelID::Stream, true)
    }
}

// =================================================================================================================================
// Files
// =================================================================================================================================

pub mod files {
    use super::*;
    use desk_model::{FileEntry, FileKind};
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::PathBuf;

    #[derive(Hash, PartialEq, Eq, Debug)]
    enum CancelID {
        List,
        Preview,
        Toast,
        Children,
    }

    /// Text files up to this size show a preview.
    pub const PREVIEW_LIMIT: usize = 256 * 1024;
    /// A download reads at most this much.
    pub const DOWNLOAD_LIMIT: usize = 64 * 1024 * 1024;

    pub const EMPTY_FOLDER: &str = "This folder is empty";
    pub const LISTING_TRUNCATED: &str =
        "This folder holds too much to list in full: some entries are not shown.";
    pub const NO_PREVIEW_BINARY: &str = "No preview for this kind of file";
    pub const COPIED: &str = "Copied";

    /// "Saved name to Downloads".
    pub fn saved(name: &str) -> String {
        format!("Saved {name} to Downloads")
    }

    #[derive(Clone, Debug, PartialEq)]
    pub enum Listing {
        Idle,
        Loading,
        Loaded(Vec<FileEntry>),
        Failed(String),
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Preview {
        None,
        Loading,
        Text { text: String, truncated: bool },
        Unavailable(String),
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
    pub enum Column {
        #[default]
        Name,
        Modified,
        Size,
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct FilesState {
        pub target: TargetId,
        pub container_id: String,
        pub name: String,
        pub path: String,
        /// The top the browser can reach: "/" for a container, "/volume" for a volume's helper.
        pub root: String,
        pub listing: Listing,
        /// The backend stopped the scan early: the list may miss entries.
        pub truncated: bool,
        pub sort: Column,
        pub ascending: bool,
        pub selection: Option<String>,
        /// Folders open in place, by path, and what each holds once read.
        pub expanded: BTreeSet<String>,
        pub children: BTreeMap<String, Listing>,
        pub preview: Preview,
        pub toast: Option<String>,
        /// For the "Open in Terminal" jumps: the host page reads and clears it.
        pub terminal_request: Option<String>,
    }

    /// Whether `path` is `root` or under it.
    pub fn is_inside(path: &str, root: &str) -> bool {
        if root == "/" || path == root {
            return true;
        }
        let root = if root.ends_with('/') {
            root.to_string()
        } else {
            format!("{root}/")
        };
        path.starts_with(&root)
    }

    pub fn parent_of(path: &str) -> String {
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        if parts.len() <= 1 {
            "/".into()
        } else {
            format!("/{}", parts[..parts.len() - 1].join("/"))
        }
    }

    /// A link's target as a full path (a relative target counts from the link's folder), `.` and `..` resolved.
    pub fn resolve_link(link: &FileEntry) -> Option<String> {
        let target = link.link_target.as_deref().filter(|t| !t.is_empty())?;
        let mut parts: Vec<String> = if target.starts_with('/') {
            vec![]
        } else {
            parent_of(&link.path)
                .split('/')
                .filter(|p| !p.is_empty())
                .map(String::from)
                .collect()
        };
        for part in target.split('/').filter(|p| !p.is_empty()) {
            match part {
                "." => {}
                ".." => {
                    parts.pop();
                }
                p => parts.push(p.into()),
            }
        }
        Some(format!("/{}", parts.join("/")))
    }

    impl FilesState {
        pub fn new(
            target: TargetId,
            container_id: impl Into<String>,
            name: impl Into<String>,
            path: &str,
            root: &str,
        ) -> Self {
            Self {
                target,
                container_id: container_id.into(),
                name: name.into(),
                path: if is_inside(path, root) {
                    path.into()
                } else {
                    root.into()
                },
                root: root.into(),
                listing: Listing::Idle,
                truncated: false,
                sort: Column::Name,
                ascending: true,
                selection: None,
                expanded: BTreeSet::new(),
                children: BTreeMap::new(),
                preview: Preview::None,
                toast: None,
                terminal_request: None,
            }
        }

        pub fn can_go_up(&self) -> bool {
            self.path != "/" && self.path != self.root
        }

        /// Every entry read so far: the folder's own and those of the folders open in it.
        pub fn loaded_entries(&self) -> Vec<&FileEntry> {
            let mut all: Vec<&FileEntry> = vec![];
            if let Listing::Loaded(e) = &self.listing {
                all.extend(e.iter());
            }
            for l in self.children.values() {
                if let Listing::Loaded(e) = l {
                    all.extend(e.iter());
                }
            }
            all
        }

        pub fn entry(&self, path: &str) -> Option<&FileEntry> {
            self.loaded_entries().into_iter().find(|e| e.path == path)
        }

        pub fn selected_entry(&self) -> Option<&FileEntry> {
            self.selection.as_deref().and_then(|p| self.entry(p))
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum RowCommand {
        CopyPath,
        Download,
        OpenInTerminal,
    }

    #[derive(Clone, Debug, PartialEq)]
    pub enum FilesAction {
        OnAppear,
        OnDisappear,
        Navigate(String),
        Up,
        Refresh,
        Listed {
            path: String,
            entries: Vec<FileEntry>,
            truncated: bool,
        },
        ListFailed {
            path: String,
            error: DeskError,
        },
        Select(Option<String>),
        Open(String),
        PreviewLoaded {
            path: String,
            bytes: Vec<u8>,
        },
        PreviewFailed {
            path: String,
            error: DeskError,
        },
        Sort(Column),
        Toggle(String),
        ChildrenListed {
            folder: String,
            entries: Vec<FileEntry>,
        },
        ChildrenFailed {
            folder: String,
            error: DeskError,
        },
        /// Download the selection to a folder (the Downloads folder of the person).
        Download,
        Downloaded(String),
        DownloadFailed(String),
        CopyPath,
        OpenInTerminal,
        RowMenu(String, RowCommand),
        DismissToast,
    }

    /// The text of the bytes, or `None` when they are not text.
    pub fn text_of(bytes: &[u8]) -> Option<String> {
        if bytes.contains(&0) {
            return None;
        }
        String::from_utf8(bytes.to_vec()).ok()
    }

    /// Disk and files the way Finder prints them: 10^9 bytes to the GB.
    pub fn size_text(bytes: i64) -> String {
        fn number(value: f64, digits: usize) -> String {
            let scale = 10f64.powi(digits as i32);
            let rounded = (value * scale + 0.5).floor() / scale;
            let s = format!("{rounded:.digits$}");
            if s.contains('.') {
                s.trim_end_matches('0').trim_end_matches('.').to_string()
            } else {
                s
            }
        }
        if bytes <= 0 {
            return "0 KB".into();
        }
        let v = bytes as f64;
        if v < 1_000_000.0 {
            format!("{} KB", number(v / 1_000.0, 0))
        } else if v < 1_000_000_000.0 {
            format!("{} MB", number(v / 1_000_000.0, 1))
        } else if v < 1_000_000_000_000.0 {
            format!("{} GB", number(v / 1_000_000_000.0, 1))
        } else {
            format!("{} TB", number(v / 1_000_000_000_000.0, 2))
        }
    }

    /// Why a file has no preview, or `None` when it is read for one.
    pub fn no_preview_reason(e: &FileEntry) -> Option<String> {
        match e.kind {
            FileKind::Directory => Some("This is a folder".into()),
            FileKind::Symlink => Some(format!(
                "This is a link to {}",
                e.link_target.as_deref().unwrap_or("another path")
            )),
            FileKind::Other => Some("This kind of file has no preview".into()),
            FileKind::File if e.size > PREVIEW_LIMIT as i64 => {
                Some(format!("Too big to preview ({})", size_text(e.size)))
            }
            FileKind::File => None,
        }
    }

    /// Where Downloads is: `~/Downloads`. A name that is taken gets a number.
    pub fn downloads_dir() -> Option<PathBuf> {
        std::env::home_dir().map(|h| h.join("Downloads"))
    }

    fn free_name(dir: &std::path::Path, name: &str) -> PathBuf {
        let first = dir.join(name);
        if !first.exists() {
            return first;
        }
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
            _ => (name.to_string(), String::new()),
        };
        (2..)
            .map(|n| dir.join(format!("{stem} {n}{ext}")))
            .find(|p| !p.exists())
            .unwrap_or(first)
    }

    /// Writes `bytes` into `dir` under `name` (a taken name gets a number) and returns the name used.
    pub fn save_into(dir: &std::path::Path, name: &str, bytes: &[u8]) -> Result<String, String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let path = free_name(dir, name);
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        Ok(path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| name.to_string()))
    }

    pub fn reduce(state: &mut FilesState, action: FilesAction) -> Effect<FilesAction> {
        use FilesAction as A;
        match action {
            A::OnAppear => {
                if state.listing == Listing::Idle {
                    load(state)
                } else {
                    Effect::none()
                }
            }
            A::OnDisappear => {
                if state.listing == Listing::Loading {
                    state.listing = Listing::Idle;
                }
                Effect::merge([
                    Effect::cancel(CancelID::List),
                    Effect::cancel(CancelID::Preview),
                    Effect::cancel(CancelID::Toast),
                    Effect::cancel(CancelID::Children),
                ])
            }
            A::Navigate(path) => {
                let wanted = if path.is_empty() {
                    "/".to_string()
                } else {
                    path
                };
                state.path = if is_inside(&wanted, &state.root) {
                    wanted
                } else {
                    state.root.clone()
                };
                state.selection = None;
                state.preview = Preview::None;
                state.expanded.clear();
                state.children.clear();
                Effect::merge([Effect::cancel(CancelID::Children), load(state)])
            }
            A::Up => {
                if !state.can_go_up() {
                    return Effect::none();
                }
                Effect::send(A::Navigate(parent_of(&state.path)))
            }
            A::Refresh => {
                state.children.clear();
                state.expanded.clear();
                Effect::merge([Effect::cancel(CancelID::Children), load(state)])
            }
            A::Toggle(folder) => {
                if state.expanded.remove(&folder) {
                    if state
                        .selection
                        .as_deref()
                        .is_some_and(|s| s.starts_with(&format!("{folder}/")))
                    {
                        state.selection = None;
                        state.preview = Preview::None;
                    }
                    return Effect::none();
                }
                if !is_inside(&folder, &state.root) {
                    return Effect::none();
                }
                state.expanded.insert(folder.clone());
                if matches!(state.children.get(&folder), Some(Listing::Loaded(_))) {
                    return Effect::none();
                }
                state.children.insert(folder.clone(), Listing::Loading);
                let (target, id) = (state.target.clone(), state.container_id.clone());
                Effect::run_with("list folder", move |deps, send| async move {
                    match deps.clients.archive.listing(&target, &id, &folder).await {
                        Ok(l) => send.send(A::ChildrenListed {
                            folder,
                            entries: l.entries,
                        }),
                        Err(error) => send.send(A::ChildrenFailed { folder, error }),
                    }
                })
                .cancellable(CancelID::Children, false)
            }
            A::ChildrenListed { folder, entries } => {
                if state.expanded.contains(&folder) {
                    state.children.insert(folder, Listing::Loaded(entries));
                }
                Effect::none()
            }
            A::ChildrenFailed { folder, error } => {
                if state.expanded.contains(&folder) {
                    state
                        .children
                        .insert(folder, Listing::Failed(failure_words(&error)));
                }
                Effect::none()
            }
            A::OpenInTerminal => {
                let folder = match state.selected_entry() {
                    Some(e) if e.kind == FileKind::Directory => e.path.clone(),
                    Some(e) => parent_of(&e.path),
                    None => state.path.clone(),
                };
                state.terminal_request = Some(folder);
                Effect::none()
            }
            A::RowMenu(path, command) => {
                let Some(entry) = state.entry(&path).cloned() else {
                    return Effect::none();
                };
                match command {
                    RowCommand::CopyPath => {
                        Effect::merge(vec![Effect::copy(path), say(state, COPIED.into())])
                    }
                    RowCommand::Download => download(state, &entry),
                    RowCommand::OpenInTerminal => {
                        state.terminal_request = Some(if entry.kind == FileKind::Directory {
                            entry.path
                        } else {
                            parent_of(&entry.path)
                        });
                        Effect::none()
                    }
                }
            }
            A::Listed {
                path,
                entries,
                truncated,
            } => {
                if path != state.path {
                    return Effect::none();
                }
                if let Some(sel) = &state.selection {
                    if !entries.iter().any(|e| &e.path == sel) {
                        state.selection = None;
                        state.preview = Preview::None;
                    }
                }
                state.listing = Listing::Loaded(entries);
                state.truncated = truncated;
                Effect::none()
            }
            A::ListFailed { path, error } => {
                if path == state.path {
                    state.listing = Listing::Failed(failure_words(&error));
                }
                Effect::none()
            }
            A::Select(path) => {
                state.selection = path;
                let Some(entry) = state.selected_entry().cloned() else {
                    state.preview = Preview::None;
                    return Effect::cancel(CancelID::Preview);
                };
                if let Some(why) = no_preview_reason(&entry) {
                    state.preview = Preview::Unavailable(why);
                    return Effect::cancel(CancelID::Preview);
                }
                state.preview = Preview::Loading;
                let (target, id, file) =
                    (state.target.clone(), state.container_id.clone(), entry.path);
                Effect::run_with("read preview", move |deps, send| async move {
                    match deps
                        .clients
                        .archive
                        .read(&target, &id, &file, PREVIEW_LIMIT)
                        .await
                    {
                        Ok(bytes) => send.send(A::PreviewLoaded { path: file, bytes }),
                        Err(error) => send.send(A::PreviewFailed { path: file, error }),
                    }
                })
                .cancellable(CancelID::Preview, true)
            }
            A::Open(path) => {
                let Some(entry) = state.entry(&path).cloned() else {
                    return Effect::none();
                };
                match entry.kind {
                    FileKind::Directory => Effect::send(A::Toggle(entry.path)),
                    FileKind::Symlink => match resolve_link(&entry) {
                        Some(target) => Effect::send(A::Navigate(target)),
                        None => Effect::send(A::Select(Some(path))),
                    },
                    _ => Effect::send(A::Select(Some(path))),
                }
            }
            A::PreviewLoaded { path, bytes } => {
                if state.selection.as_deref() != Some(path.as_str()) {
                    return Effect::none();
                }
                state.preview = match text_of(&bytes) {
                    Some(text) => {
                        let size = state
                            .selected_entry()
                            .map(|e| e.size)
                            .unwrap_or(bytes.len() as i64);
                        Preview::Text {
                            text,
                            truncated: size > bytes.len() as i64,
                        }
                    }
                    None => Preview::Unavailable(NO_PREVIEW_BINARY.into()),
                };
                Effect::none()
            }
            A::PreviewFailed { path, error } => {
                if state.selection.as_deref() == Some(path.as_str()) {
                    state.preview = Preview::Unavailable(error.message);
                }
                Effect::none()
            }
            A::Sort(column) => {
                if state.sort == column {
                    state.ascending = !state.ascending;
                } else {
                    state.sort = column;
                    state.ascending = true;
                }
                Effect::none()
            }
            A::Download => match state.selected_entry().cloned() {
                Some(entry) => download(state, &entry),
                None => Effect::none(),
            },
            A::Downloaded(name) => say(state, saved(&name)),
            A::DownloadFailed(message) => say(state, message),
            A::CopyPath => {
                let text = state
                    .selection
                    .clone()
                    .unwrap_or_else(|| state.path.clone());
                Effect::merge(vec![Effect::copy(text), say(state, COPIED.into())])
            }
            A::DismissToast => {
                state.toast = None;
                Effect::none()
            }
        }
    }

    /// Downloads one file to Downloads (a folder or a link is not downloaded; a file over the limit says so).
    fn download(state: &mut FilesState, entry: &FileEntry) -> Effect<FilesAction> {
        if entry.kind != FileKind::File {
            return Effect::none();
        }
        if entry.size > DOWNLOAD_LIMIT as i64 {
            return say(
                state,
                format!(
                    "{} is too big to download here ({})",
                    entry.name,
                    size_text(entry.size)
                ),
            );
        }
        let (target, id, entry) = (
            state.target.clone(),
            state.container_id.clone(),
            entry.clone(),
        );
        Effect::run_with("download file", move |deps, send| async move {
            let result = async {
                let bytes = deps
                    .clients
                    .archive
                    .read(&target, &id, &entry.path, DOWNLOAD_LIMIT)
                    .await
                    .map_err(|e| e.message)?;
                let dir =
                    downloads_dir().ok_or_else(|| "There is no Downloads folder".to_string())?;
                save_into(&dir, &entry.name, &bytes)
            }
            .await;
            send.send(match result {
                Ok(name) => FilesAction::Downloaded(name),
                Err(why) => {
                    FilesAction::DownloadFailed(format!("Could not save {}: {why}", entry.name))
                }
            });
        })
    }

    fn load(state: &mut FilesState) -> Effect<FilesAction> {
        state.listing = Listing::Loading;
        let (target, id, path) = (
            state.target.clone(),
            state.container_id.clone(),
            state.path.clone(),
        );
        Effect::run_with("list files", move |deps, send| async move {
            match deps.clients.archive.listing(&target, &id, &path).await {
                Ok(l) => send.send(FilesAction::Listed {
                    path,
                    entries: l.entries,
                    truncated: l.truncated,
                }),
                Err(error) => send.send(FilesAction::ListFailed { path, error }),
            }
        })
        .cancellable(CancelID::List, true)
    }

    fn say(state: &mut FilesState, text: String) -> Effect<FilesAction> {
        state.toast = Some(text);
        Effect::run_with("toast timeout", |deps, send| async move {
            deps.clock.sleep(TOAST_FOR).await;
            send.send(FilesAction::DismissToast);
        })
        .cancellable(CancelID::Toast, true)
    }
}

// =================================================================================================================================
// The detail child
// =================================================================================================================================

/// What a tab child is for: the container, whether it runs (a shell or a stream of a container that stopped or started is over), the
/// tab, and the folder the Terminal starts in. The page keeps the child while the key stays the same; a new key means a new child.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabsKey {
    pub target: TargetId,
    pub id: String,
    pub name: String,
    pub running: bool,
    pub tab: crate::containers::Tab,
}

/// The state of the open tab of the selected container (Swift `DetailFeature`'s `logs`, `stats`, `files` and DeskTerminal's pane): a
/// child of the Containers page under `if_let`, so its streams stop when the state goes away (another container, another tab, no
/// selection) and no view has to remember to cancel them.
#[derive(Clone, Debug, PartialEq)]
pub struct TabsState {
    pub key: TabsKey,
    pub tab: ActiveTab,
}

/// The state of the tab that shows.
#[derive(Clone, Debug, PartialEq)]
pub enum ActiveTab {
    Logs(logs::LogsState),
    Terminal(terminal::TerminalState),
    Stats(stats::StatsState),
    Files(files::FilesState),
}

impl TabsState {
    /// The child for `key`, with the folder the Terminal starts in when there is one; `None` for the Info tab, which has none.
    pub fn new(key: TabsKey, dir: Option<String>) -> Option<Self> {
        use crate::containers::Tab;
        let tab = match key.tab {
            Tab::Info => return None,
            Tab::Logs => ActiveTab::Logs(logs::LogsState::new(
                key.target.clone(),
                key.id.clone(),
                key.name.clone(),
            )),
            Tab::Terminal => {
                let mut t = terminal::TerminalState::new(
                    key.target.clone(),
                    key.id.clone(),
                    key.name.clone(),
                    key.running,
                );
                t.dir = dir;
                ActiveTab::Terminal(t)
            }
            Tab::Stats => ActiveTab::Stats(stats::StatsState::new(
                key.target.clone(),
                stats::StatsTarget::Container {
                    id: key.id.clone(),
                    name: key.name.clone(),
                },
                key.running,
            )),
            Tab::Files => ActiveTab::Files(files::FilesState::new(
                key.target.clone(),
                key.id.clone(),
                key.name.clone(),
                "/",
                "/",
            )),
        };
        Some(Self { key, tab })
    }

    pub fn logs(&self) -> Option<&logs::LogsState> {
        match &self.tab {
            ActiveTab::Logs(s) => Some(s),
            _ => None,
        }
    }
    pub fn terminal(&self) -> Option<&terminal::TerminalState> {
        match &self.tab {
            ActiveTab::Terminal(s) => Some(s),
            _ => None,
        }
    }
    pub fn stats(&self) -> Option<&stats::StatsState> {
        match &self.tab {
            ActiveTab::Stats(s) => Some(s),
            _ => None,
        }
    }
    pub fn files(&self) -> Option<&files::FilesState> {
        match &self.tab {
            ActiveTab::Files(s) => Some(s),
            _ => None,
        }
    }
}

/// The actions of the open tab, each the tab's own.
#[derive(Clone, Debug, PartialEq)]
pub enum TabsAction {
    /// Picture only (`castle_render --state ...`): the open tab's state as the named state made it. The live app never sends it.
    Stage(Box<TabsState>),
    Logs(logs::LogsAction),
    Terminal(terminal::TerminalAction),
    Stats(stats::StatsAction),
    Files(files::FilesAction),
}

/// What the child's reducer does for an action of the tab that shows. An action of another tab (a late answer of a tab that is gone)
/// is dropped: its effects were cancelled with its state.
pub fn tabs_reducer() -> impl crate::Reducer<State = TabsState, Action = TabsAction> {
    crate::Reduce::new(
        |state: &mut TabsState, action: TabsAction| -> Effect<TabsAction> {
            match (&mut state.tab, action) {
                (_, TabsAction::Stage(made)) => {
                    *state = *made;
                    Effect::none()
                }
                (ActiveTab::Logs(s), TabsAction::Logs(a)) => {
                    logs::reduce(s, a).map(TabsAction::Logs)
                }
                (ActiveTab::Terminal(s), TabsAction::Terminal(a)) => {
                    terminal::reduce(s, a).map(TabsAction::Terminal)
                }
                (ActiveTab::Stats(s), TabsAction::Stats(a)) => {
                    stats::reduce(s, a).map(TabsAction::Stats)
                }
                (ActiveTab::Files(s), TabsAction::Files(a)) => {
                    files::reduce(s, a).map(TabsAction::Files)
                }
                _ => Effect::none(),
            }
        },
    )
}

// =================================================================================================================================
// Tests: named by the case id of the spec (`containers-logs-terminal-S20`, `containers-stats-files-S40`, ...). Exhaustive where the
// scene ends; the scenes with a stream that never ends turn exhaustivity off and cancel what is left.
// =================================================================================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Deps, Exhaustivity, RecordingHost, TcaStore};
    use desk_fakes::World;
    use desk_model::{
        ContainerStats, DeskClients, ErrorCode, FileEntry, FileKind, LogLine, LogStream, Timestamp,
    };
    use futures_lite::future::block_on;

    fn target() -> TargetId {
        TargetId::colima("default")
    }

    fn clients() -> DeskClients {
        World::load("busy-20")
            .unwrap()
            .with_delay(Duration::ZERO)
            .clients()
    }

    fn deps(c: &DeskClients) -> Deps {
        Deps::test().with_clients(c.clone()).with_test_clock()
    }

    /// The id of a container by name.
    fn id_of(c: &DeskClients, name: &str) -> String {
        block_on(c.containers.list(&target()))
            .unwrap()
            .into_iter()
            .find(|x| x.name == name)
            .unwrap_or_else(|| panic!("no container {name}"))
            .id
    }

    fn line(n: i64, text: &str) -> LogLine {
        LogLine {
            stream: LogStream::Stdout,
            time: Timestamp::from_timestamp(1_700_000_000 + n, 0),
            text: text.into(),
        }
    }

    // ----- Logs ----------------------------------------------------------------------------------------------------------------

    mod logs_tests {
        use super::*;
        use crate::containers_tabs::logs::*;

        fn store(c: &DeskClients, name: &str) -> TcaStore<LogsState, LogsAction> {
            let id = id_of(c, name);
            TcaStore::new(LogsState::new(target(), id, name), reduce, deps(c))
        }

        #[test]
        fn s20_opens_and_streams_the_tail() {
            let c = clients();
            let mut s = store(&c, "shop-web-1");
            s.exhaustivity(Exhaustivity::Off);
            s.send(LogsAction::OnAppear, |_| {});
            s.receive_where(
                |a| matches!(a, LogsAction::Lines(_)),
                |st| {
                    st.phase = Phase::Streaming;
                    st.lines = 120;
                },
            );
            assert!(s.state().lines >= 1);
            assert!(s.state().last_time.is_some());
            s.skip_in_flight();
        }

        #[test]
        fn s20_asks_for_the_last_500_the_first_time_and_for_what_came_after_on_a_reconnect() {
            let mut st = LogsState::new(target(), "x", "x");
            assert_eq!(st.options().tail, Some(TAIL));
            assert_eq!(st.options().since, None);
            let _ = reduce(
                &mut st,
                LogsAction::Lines(vec![line(1, "a"), line(5, "b"), line(3, "c")]),
            );
            let o = st.options();
            assert_eq!(o.tail, None);
            assert!(o.follow);
            assert_eq!(
                o.since,
                Timestamp::from_timestamp_millis(1_700_000_005_000 + 1)
            );
        }

        #[test]
        fn s21_new_lines_are_counted_while_following() {
            let mut st = LogsState::new(target(), "x", "x");
            let _ = reduce(&mut st, LogsAction::Lines(vec![line(1, "a"), line(2, "b")]));
            let _ = reduce(&mut st, LogsAction::Lines(vec![line(3, "c")]));
            assert_eq!((st.lines, &st.phase), (3, &Phase::Streaming));
        }

        #[test]
        fn s31_clear_forgets_the_lines_and_the_resume_point() {
            let mut st = LogsState::new(target(), "x", "x");
            let _ = reduce(&mut st, LogsAction::Lines(vec![line(1, "a")]));
            let _ = reduce(&mut st, LogsAction::Cleared);
            assert_eq!((st.lines, st.last_time), (0, None));
            assert_eq!(st.phase, Phase::Streaming);
        }

        #[test]
        fn s30_save_writes_the_text_and_a_toast_says_where() {
            let c = clients();
            let mut s = store(&c, "shop-web-1");
            let dir = std::env::temp_dir().join(format!("desk-logs-s30-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("shop-web-1.log");
            let want = path.clone();
            s.send(
                LogsAction::SaveTo {
                    path,
                    text: "one\ntwo".into(),
                },
                |_| {},
            );
            s.receive(LogsAction::Saved(Ok("shop-web-1.log".into())), |st| {
                st.toast = Some("Saved shop-web-1.log".into())
            });
            assert_eq!(std::fs::read_to_string(&want).unwrap(), "one\ntwo\n");
            s.advance(TOAST_FOR);
            s.receive(LogsAction::DismissToast, |st| st.toast = None);
            s.finish();
            let _ = std::fs::remove_dir_all(&dir);
        }

        /// Second review TQ2: Save asks the desktop where, through `deps.host`; the answer comes back as an action, not from the view.
        #[test]
        fn case_fr3_05_save_asks_the_host_where_and_the_answer_comes_back_as_an_action() {
            let c = clients();
            let host = RecordingHost::new();
            let dir = std::env::temp_dir().join(format!("desk-logs-fr3-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("chosen.log");
            host.will_save_to(Some(path.clone()));
            let mut s = TcaStore::new(
                LogsState::new(target(), "x", "shop-web-1"),
                reduce,
                deps(&c).with_host(std::sync::Arc::new(host.clone())),
            );
            s.send(LogsAction::SaveRequested("one\ntwo".into()), |_| {});
            s.receive(
                LogsAction::SaveTo {
                    path: path.clone(),
                    text: "one\ntwo".into(),
                },
                |_| {},
            );
            s.receive(LogsAction::Saved(Ok("chosen.log".into())), |st| {
                st.toast = Some("Saved chosen.log".into())
            });
            assert!(matches!(
                host.requests().as_slice(),
                [crate::HostRequest::PickSavePath { suggested_name, .. }] if suggested_name == "shop-web-1.log"
            ));
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\ntwo\n");
            s.advance(TOAST_FOR);
            s.receive(LogsAction::DismissToast, |st| st.toast = None);
            s.finish();
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn case_fr3_06_a_cancelled_save_prompt_writes_nothing_and_says_nothing() {
            let c = clients();
            let host = RecordingHost::new();
            host.will_save_to(None);
            let mut s = TcaStore::new(
                LogsState::new(target(), "x", "shop-web-1"),
                reduce,
                deps(&c).with_host(std::sync::Arc::new(host.clone())),
            );
            s.send(LogsAction::SaveRequested("one".into()), |_| {});
            s.finish();
            assert_eq!(host.requests().len(), 1);
            assert_eq!(s.state().toast, None);
        }

        #[test]
        fn s30_a_file_that_cannot_be_written_says_why() {
            let c = clients();
            let mut s = store(&c, "shop-web-1");
            let path = std::path::PathBuf::from("/nonexistent-folder-for-the-test/x.log");
            s.send(
                LogsAction::SaveTo {
                    path,
                    text: "one".into(),
                },
                |_| {},
            );
            s.receive_where(
                |a| matches!(a, LogsAction::Saved(Err(_))),
                |st| {
                    st.toast = Some("Could not save: No such file or directory (os error 2)".into())
                },
            );
            s.exhaustivity(Exhaustivity::Off);
            s.skip_in_flight();
        }

        #[test]
        fn s33_a_stopped_container_ends_the_stream_and_reconnect_starts_again() {
            let c = clients();
            // A stopped container streams its tail and ends.
            let stopped = block_on(c.containers.list(&target()))
                .unwrap()
                .into_iter()
                .find(|x| !x.state.is_running())
                .expect("a stopped container in busy-20");
            let mut s = TcaStore::new(
                LogsState::new(target(), stopped.id.clone(), stopped.name.clone()),
                reduce,
                deps(&c),
            );
            s.exhaustivity(Exhaustivity::Off);
            s.send(LogsAction::OnAppear, |_| {});
            s.receive(LogsAction::StreamEnded, |st| st.phase = Phase::Ended);
            s.send(LogsAction::Reconnect, |st| st.phase = Phase::Connecting);
            s.skip_in_flight();
        }

        #[test]
        fn s33_a_broken_stream_shows_the_problem() {
            let c = clients();
            let mut s = TcaStore::new(
                LogsState::new(target(), "no-such-container", "ghost"),
                reduce,
                deps(&c),
            );
            s.send(LogsAction::OnAppear, |_| {});
            s.receive_where(
                |a| matches!(a, LogsAction::StreamFailed(_)),
                |st| {
                    st.phase = Phase::Failed(DeskError::new(
                        ErrorCode::ContainerNotFound,
                        "No container no-such-container on default",
                    ))
                },
            );
        }

        #[test]
        fn s38_leaving_the_tab_stops_the_stream_and_coming_back_starts_it_again() {
            let c = clients();
            let mut s = store(&c, "shop-web-1");
            s.exhaustivity(Exhaustivity::Off);
            s.send(LogsAction::OnAppear, |_| {});
            s.receive_where(
                |a| matches!(a, LogsAction::Lines(_)),
                |st| st.phase = Phase::Streaming,
            );
            s.send(LogsAction::OnDisappear, |st| st.phase = Phase::Connecting);
            s.skip_in_flight();
            assert_eq!(s.state().phase, Phase::Connecting);
        }
    }

    // ----- Terminal ------------------------------------------------------------------------------------------------------------

    mod terminal_tests {
        use super::*;
        use crate::containers_tabs::terminal::*;
        use desk_model::TerminalSize;

        fn store(
            c: &DeskClients,
            name: &str,
            running: bool,
        ) -> TcaStore<TerminalState, TerminalAction> {
            let id = id_of(c, name);
            TcaStore::new(
                TerminalState::new(target(), id, name, running),
                reduce,
                deps(c),
            )
        }

        #[test]
        fn s36_opening_starts_a_shell() {
            let c = clients();
            let mut s = store(&c, "shop-web-1", true);
            let size = TerminalSize::default();
            s.send(TerminalAction::OnAppear(size), |st| {
                st.phase = Phase::Connecting
            });
            s.receive_where(
                |a| matches!(a, TerminalAction::Opened(Ok(_))),
                |st| st.phase = Phase::Open,
            );
            s.finish();
        }

        #[test]
        fn s63_open_in_terminal_starts_the_shell_in_the_folder() {
            let mut st = TerminalState::new(target(), "id", "web", true);
            assert_eq!(st.command(), ["/bin/sh"]);
            st.dir = Some("/etc".into());
            assert_eq!(st.command()[4], "/etc");
            assert_eq!(st.command()[0], "/bin/sh");
        }

        #[test]
        fn s38_the_title_names_the_container_and_the_shell() {
            let st = TerminalState::new(target(), "id", "shop-web-1", true);
            assert_eq!(st.title(), "shop-web-1 · sh");
        }

        #[test]
        fn s39_a_container_that_is_not_running_says_so_and_try_again_reads_the_list() {
            let c = clients();
            let stopped = block_on(c.containers.list(&target()))
                .unwrap()
                .into_iter()
                .find(|x| !x.state.is_running())
                .expect("a stopped container");
            let mut s = TcaStore::new(
                TerminalState::new(target(), stopped.id.clone(), stopped.name.clone(), false),
                reduce,
                deps(&c),
            );
            let size = TerminalSize::default();
            s.send(TerminalAction::OnAppear(size), |st| {
                st.phase = Phase::NotRunning
            });
            s.send(TerminalAction::TryAgain(size), |_| {});
            s.receive_where(
                |a| matches!(a, TerminalAction::Reloaded(_, Ok(_))),
                |st| st.phase = Phase::NotRunning,
            );
            // It runs again: the shell opens by itself.
            block_on(
                c.containers
                    .act(&target(), &stopped.id, desk_model::ContainerAction::Start),
            )
            .unwrap();
            s.send(TerminalAction::TryAgain(size), |_| {});
            s.receive_where(
                |a| matches!(a, TerminalAction::Reloaded(_, Ok(_))),
                |st| {
                    st.running = true;
                    st.phase = Phase::Connecting
                },
            );
            s.receive_where(
                |a| matches!(a, TerminalAction::Opened(Ok(_))),
                |st| st.phase = Phase::Open,
            );
            s.finish();
        }

        #[test]
        fn s39_a_refused_shell_says_why_and_reconnect_tries_again() {
            let c = clients();
            let mut s = TcaStore::new(
                TerminalState::new(target(), "no-such", "ghost", true),
                reduce,
                deps(&c),
            );
            let size = TerminalSize::default();
            s.send(TerminalAction::OnAppear(size), |st| {
                st.phase = Phase::Connecting
            });
            s.receive_where(
                |a| matches!(a, TerminalAction::Opened(Err(_))),
                |st| st.phase = Phase::Failed("No container no-such on default".into()),
            );
            s.send(TerminalAction::Reconnect(size), |st| {
                st.phase = Phase::Connecting
            });
            s.receive_where(
                |a| matches!(a, TerminalAction::Opened(Err(_))),
                |st| st.phase = Phase::Failed("No container no-such on default".into()),
            );
        }
    }

    // ----- Stats ---------------------------------------------------------------------------------------------------------------

    mod stats_tests {
        use super::*;
        use crate::containers_tabs::stats::*;

        fn reading(id: &str, t: i64, rx: i64, cpu: f64, mem: i64) -> ContainerStats {
            ContainerStats {
                container_id: id.into(),
                time: Timestamp::from_timestamp(1_700_000_000 + t, 0).unwrap(),
                cpu_percent: cpu,
                memory_bytes: mem,
                memory_limit_bytes: 1 << 30,
                network_rx_bytes: rx,
                network_tx_bytes: rx / 2,
                block_read_bytes: 0,
                block_write_bytes: rx,
                pids: 1,
            }
        }

        fn state(running: bool) -> StatsState {
            StatsState::new(
                target(),
                StatsTarget::Container {
                    id: "web".into(),
                    name: "web".into(),
                },
                running,
            )
        }

        #[test]
        fn s40_waits_for_the_first_reading_then_goes_live() {
            let mut st = state(true);
            let _ = reduce(&mut st, StatsAction::OnAppear);
            assert_eq!(st.phase, Phase::Loading);
            assert!(st.latest().is_none());
            let _ = reduce(
                &mut st,
                StatsAction::Readings(vec![reading("web", 0, 1000, 3.0, 100)]),
            );
            assert_eq!(st.phase, Phase::Live);
            assert_eq!(st.latest().unwrap().cpu_percent, 3.0);
        }

        #[test]
        fn s41_the_figures_come_from_the_newest_reading() {
            let mut st = state(true);
            let _ = reduce(&mut st, StatsAction::OnAppear);
            let _ = reduce(
                &mut st,
                StatsAction::Readings(vec![reading("web", 0, 1000, 3.0, 100)]),
            );
            let _ = reduce(
                &mut st,
                StatsAction::Readings(vec![reading("web", 2, 5000, 7.5, 200)]),
            );
            let p = st.latest().unwrap();
            assert_eq!((p.cpu_percent, p.memory_bytes), (7.5, 200));
            assert_eq!(p.receive_rate, 2000.0);
            assert_eq!(p.send_rate, 1000.0);
        }

        #[test]
        fn s42_readings_older_than_two_minutes_are_dropped() {
            let mut st = state(true);
            let _ = reduce(&mut st, StatsAction::OnAppear);
            for t in 0..200 {
                let _ = reduce(
                    &mut st,
                    StatsAction::Readings(vec![reading("web", t, t * 10, 1.0, 1)]),
                );
            }
            let first = st.points.first().unwrap().time;
            let last = st.points.last().unwrap().time;
            assert!(last - first <= WINDOW_SECONDS, "{}", last - first);
            assert!(st.points.len() <= 121);
        }

        #[test]
        fn s43_a_total_that_goes_down_shows_zero_never_a_negative_speed() {
            assert_eq!(rate(5000, 1000, 2.0), 0.0);
            assert_eq!(rate(1000, 5000, 2.0), 2000.0);
            assert_eq!(rate(1000, 5000, 0.0), 0.0);
            let mut st = state(true);
            let _ = reduce(&mut st, StatsAction::OnAppear);
            let _ = reduce(
                &mut st,
                StatsAction::Readings(vec![reading("web", 0, 9000, 1.0, 1)]),
            );
            let _ = reduce(
                &mut st,
                StatsAction::Readings(vec![reading("web", 1, 100, 1.0, 1)]),
            );
            assert_eq!(st.latest().unwrap().receive_rate, 0.0);
        }

        #[test]
        fn s44_a_group_sums_its_members() {
            let ids = ["a", "b"].map(String::from).into_iter().collect();
            let mut st = StatsState::new(
                target(),
                StatsTarget::Group {
                    name: "shop".into(),
                    ids,
                },
                true,
            );
            let _ = reduce(&mut st, StatsAction::OnAppear);
            let tick = vec![
                reading("a", 0, 1000, 2.0, 100),
                reading("b", 0, 2000, 3.0, 50),
                reading("other", 0, 9999, 90.0, 9999),
            ];
            let _ = reduce(&mut st, StatsAction::Readings(tick));
            let p = st.latest().unwrap();
            assert_eq!((p.cpu_percent, p.memory_bytes, st.members), (5.0, 150, 2));
        }

        #[test]
        fn s45_a_container_that_is_not_running_asks_for_no_readings() {
            let c = clients();
            let mut s = TcaStore::new(state(false), reduce, deps(&c));
            s.send(StatsAction::OnAppear, |st| st.phase = Phase::NotRunning);
            s.finish();
        }

        #[test]
        fn s46_a_failed_reading_shows_the_problem_and_try_again_starts_over() {
            let c = clients();
            let mut s = TcaStore::new(
                StatsState::new(
                    target(),
                    StatsTarget::Container {
                        id: "no-such".into(),
                        name: "ghost".into(),
                    },
                    true,
                ),
                reduce,
                deps(&c),
            );
            s.send(StatsAction::OnAppear, |st| st.phase = Phase::Loading);
            s.receive_where(
                |a| matches!(a, StatsAction::Failed(_)),
                |st| st.phase = Phase::Failed("No container no-such on default".into()),
            );
            s.send(StatsAction::Retry, |st| st.phase = Phase::Loading);
            s.receive_where(
                |a| matches!(a, StatsAction::Failed(_)),
                |st| st.phase = Phase::Failed("No container no-such on default".into()),
            );
        }

        #[test]
        fn s47_pause_freezes_the_charts_and_resume_goes_on() {
            let c = clients();
            let id = id_of(&c, "shop-web-1");
            let mut s = TcaStore::new(
                StatsState::new(
                    target(),
                    StatsTarget::Container {
                        id: id.clone(),
                        name: "shop-web-1".into(),
                    },
                    true,
                ),
                reduce,
                deps(&c),
            );
            s.exhaustivity(Exhaustivity::Off);
            s.send(StatsAction::OnAppear, |_| {});
            s.receive_where(
                |a| matches!(a, StatsAction::Readings(_)),
                |st| st.phase = Phase::Live,
            );
            s.send(StatsAction::TogglePause, |st| st.phase = Phase::Paused);
            let kept = s.state().points.len();
            s.skip_in_flight();
            assert_eq!(s.state().points.len(), kept);
            s.send(StatsAction::TogglePause, |st| st.phase = Phase::Loading);
            assert_eq!(
                s.state().points.len(),
                kept,
                "the old points stay when resuming"
            );
            s.skip_in_flight();
        }

        #[test]
        fn s48_leaving_the_tab_stops_the_readings() {
            let c = clients();
            let id = id_of(&c, "shop-web-1");
            let mut s = TcaStore::new(
                StatsState::new(
                    target(),
                    StatsTarget::Container {
                        id,
                        name: "shop-web-1".into(),
                    },
                    true,
                ),
                reduce,
                deps(&c),
            );
            s.exhaustivity(Exhaustivity::Off);
            s.send(StatsAction::OnAppear, |_| {});
            s.send(StatsAction::OnDisappear, |st| st.phase = Phase::Idle);
            s.skip_in_flight();
        }

        #[test]
        fn s45_a_container_that_stops_while_charted_says_it_is_not_running() {
            let mut st = state(true);
            let _ = reduce(&mut st, StatsAction::OnAppear);
            let _ = reduce(
                &mut st,
                StatsAction::Readings(vec![reading("web", 0, 1, 1.0, 1)]),
            );
            let _ = reduce(&mut st, StatsAction::RunningChanged(false));
            assert_eq!(st.phase, Phase::NotRunning);
        }
    }

    // ----- Files ---------------------------------------------------------------------------------------------------------------

    /// Second review TQ4: a picture's made-up tab state goes in as an action of the tab child (`Stage`), like any change.
    #[test]
    fn case_fr3_08_a_made_up_tab_state_goes_in_as_an_action() {
        use crate::containers::Tab;
        let key = TabsKey {
            target: target(),
            id: "x".into(),
            name: "shop-web-1".into(),
            running: true,
            tab: Tab::Files,
        };
        let mut made = TabsState::new(key.clone(), None).unwrap();
        if let ActiveTab::Files(f) = &mut made.tab {
            f.selection = Some("/etc/hostname".into());
        }
        let c = clients();
        let staged = made.clone();
        let mut s =
            TcaStore::with_reducer(TabsState::new(key, None).unwrap(), tabs_reducer(), deps(&c));
        s.send(TabsAction::Stage(Box::new(made)), move |st| {
            *st = staged.clone()
        });
        assert_eq!(
            s.state().files().and_then(|f| f.selection.clone()),
            Some("/etc/hostname".to_string())
        );
        s.finish();
    }

    mod files_tests {
        use super::*;
        use crate::containers_tabs::files::*;

        fn store(c: &DeskClients) -> TcaStore<FilesState, FilesAction> {
            let id = id_of(c, "shop-web-1");
            TcaStore::new(
                FilesState::new(target(), id, "shop-web-1", "/", "/"),
                reduce,
                deps(c),
            )
        }

        /// The state after the top folder is listed.
        fn opened(c: &DeskClients) -> TcaStore<FilesState, FilesAction> {
            let mut s = store(c);
            s.exhaustivity(Exhaustivity::Off);
            s.send(FilesAction::OnAppear, |_| {});
            s.skip_received();
            assert!(
                matches!(s.state().listing, Listing::Loaded(_)),
                "{:?}",
                s.state().listing
            );
            s.exhaustivity(Exhaustivity::On);
            s
        }

        #[test]
        fn s50_opens_at_the_top_folder() {
            let c = clients();
            let mut s = store(&c);
            s.exhaustivity(Exhaustivity::Off);
            s.send(FilesAction::OnAppear, |st| st.listing = Listing::Loading);
            s.receive_where(|a| matches!(a, FilesAction::Listed { .. }), |_| {});
            let Listing::Loaded(entries) = &s.state().listing else {
                panic!("not loaded")
            };
            assert_eq!(
                entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
                ["app", "bin", "etc", "var"]
            );
        }

        #[test]
        fn s51_a_folder_opens_in_place_and_closes_again() {
            let c = clients();
            let mut s = opened(&c);
            s.exhaustivity(Exhaustivity::Off);
            s.send(FilesAction::Toggle("/etc".into()), |_| {});
            assert_eq!(s.state().children.get("/etc"), Some(&Listing::Loading));
            s.skip_received();
            let Some(Listing::Loaded(inner)) = s.state().children.get("/etc") else {
                panic!("not read")
            };
            assert_eq!(inner.len(), 2);
            s.send(FilesAction::Select(Some("/etc/hostname".into())), |_| {});
            // Closing the folder takes a selection inside it away.
            s.send(FilesAction::Toggle("/etc".into()), |_| {});
            assert_eq!(s.state().selection, None);
            assert_eq!(s.state().preview, Preview::None);
        }

        #[test]
        fn s51_a_link_to_a_folder_takes_the_table_into_it_and_up_leads_back() {
            let c = clients();
            let mut s = opened(&c);
            s.exhaustivity(Exhaustivity::Off);
            // `/bin` links to `usr/bin`, which this fake world does not hold: the read fails and says so.
            s.send(FilesAction::Open("/bin".into()), |_| {});
            s.skip_received();
            assert_eq!(s.state().path, "/usr/bin");
            assert!(matches!(s.state().listing, Listing::Failed(_)));
            assert!(s.state().can_go_up());
            s.send(FilesAction::Up, |_| {});
            s.skip_received();
            assert_eq!(s.state().path, "/usr");
        }

        #[test]
        fn s52_sorting_flips_on_the_second_press_and_a_new_column_starts_ascending() {
            let mut st = FilesState::new(target(), "x", "x", "/", "/");
            let _ = reduce(&mut st, FilesAction::Sort(Column::Size));
            assert_eq!((st.sort, st.ascending), (Column::Size, true));
            let _ = reduce(&mut st, FilesAction::Sort(Column::Size));
            assert_eq!((st.sort, st.ascending), (Column::Size, false));
            let _ = reduce(&mut st, FilesAction::Sort(Column::Name));
            assert_eq!((st.sort, st.ascending), (Column::Name, true));
        }

        #[test]
        fn s53_an_empty_folder_lists_nothing() {
            let c = clients();
            let mut s = opened(&c);
            s.exhaustivity(Exhaustivity::Off);
            s.send(FilesAction::Toggle("/var".into()), |_| {});
            s.skip_received();
            s.send(FilesAction::Toggle("/var/log".into()), |_| {});
            s.skip_received();
            assert_eq!(
                s.state().children.get("/var/log"),
                Some(&Listing::Loaded(vec![]))
            );
        }

        #[test]
        fn s54_a_small_text_file_shows_a_preview() {
            let c = clients();
            let mut s = opened(&c);
            s.exhaustivity(Exhaustivity::Off);
            s.send(FilesAction::Toggle("/etc".into()), |_| {});
            s.skip_received();
            s.send(FilesAction::Select(Some("/etc/hostname".into())), |st| {
                st.selection = Some("/etc/hostname".into());
                st.preview = Preview::Loading;
            });
            s.skip_received();
            assert_eq!(
                s.state().preview,
                Preview::Text {
                    text: "fake-container\n".into(),
                    truncated: false
                }
            );
        }

        #[test]
        fn s55_a_binary_or_big_file_has_no_preview() {
            let entry = |kind, size, link: Option<&str>| FileEntry {
                path: "/x".into(),
                name: "x".into(),
                kind,
                size,
                modified: None,
                mode: String::new(),
                link_target: link.map(String::from),
            };
            assert_eq!(
                no_preview_reason(&entry(FileKind::File, 300_000, None)).unwrap(),
                "Too big to preview (300 KB)"
            );
            assert_eq!(no_preview_reason(&entry(FileKind::File, 10, None)), None);
            assert_eq!(
                no_preview_reason(&entry(FileKind::Directory, 0, None)).unwrap(),
                "This is a folder"
            );
            assert_eq!(
                no_preview_reason(&entry(FileKind::Symlink, 0, Some("usr/bin"))).unwrap(),
                "This is a link to usr/bin"
            );
            let mut st = FilesState::new(target(), "x", "x", "/", "/");
            st.listing = Listing::Loaded(vec![entry(FileKind::File, 4, None)]);
            st.selection = Some("/x".into());
            let _ = reduce(
                &mut st,
                FilesAction::PreviewLoaded {
                    path: "/x".into(),
                    bytes: vec![0, 1, 2, 3],
                },
            );
            assert_eq!(st.preview, Preview::Unavailable(NO_PREVIEW_BINARY.into()));
        }

        #[test]
        fn s56_download_puts_the_file_in_a_folder_and_a_taken_name_gets_a_number() {
            let dir = std::env::temp_dir().join(format!("desk-files-s56-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(save_into(&dir, "hostname", b"a").unwrap(), "hostname");
            assert_eq!(save_into(&dir, "hostname", b"b").unwrap(), "hostname 2");
            assert_eq!(save_into(&dir, "a.txt", b"a").unwrap(), "a.txt");
            assert_eq!(save_into(&dir, "a.txt", b"b").unwrap(), "a 2.txt");
            assert_eq!(std::fs::read(dir.join("hostname 2")).unwrap(), b"b");
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(saved("hostname"), "Saved hostname to Downloads");
        }

        #[test]
        fn s56_a_file_over_the_limit_says_it_is_too_big() {
            let mut st = FilesState::new(target(), "x", "x", "/", "/");
            let big = FileEntry {
                path: "/big".into(),
                name: "big".into(),
                kind: FileKind::File,
                size: 70_000_000,
                modified: None,
                mode: String::new(),
                link_target: None,
            };
            st.listing = Listing::Loaded(vec![big]);
            st.selection = Some("/big".into());
            let _ = reduce(&mut st, FilesAction::Download);
            assert_eq!(
                st.toast.as_deref(),
                Some("big is too big to download here (70 MB)")
            );
        }

        #[test]
        fn s57_copy_path_copies_the_selection_or_the_open_folder_and_says_so() {
            let c = clients();
            let host = RecordingHost::new();
            let with_host = || deps(&c).with_host(std::sync::Arc::new(host.clone()));
            // Nothing selected: the open folder.
            let mut s = TcaStore::new(
                FilesState::new(target(), "x", "x", "/etc", "/"),
                reduce,
                with_host(),
            );
            s.send(FilesAction::CopyPath, |st| st.toast = Some("Copied".into()));
            s.advance(TOAST_FOR);
            s.receive(FilesAction::DismissToast, |st| st.toast = None);
            s.finish();
            assert_eq!(host.copied(), ["/etc"]);
            // A row selected: its path.
            let mut chosen = FilesState::new(target(), "x", "x", "/etc", "/");
            chosen.selection = Some("/etc/hostname".into());
            let mut s = TcaStore::new(chosen, reduce, with_host());
            s.send(FilesAction::CopyPath, |st| st.toast = Some("Copied".into()));
            s.advance(TOAST_FOR);
            s.receive(FilesAction::DismissToast, |st| st.toast = None);
            s.finish();
            assert_eq!(host.copied(), ["/etc", "/etc/hostname"]);
        }

        #[test]
        fn s58_a_folder_that_cannot_be_read_shows_the_problem() {
            let c = clients();
            let id = id_of(&c, "shop-web-1");
            let mut s = TcaStore::new(
                FilesState::new(target(), id, "shop-web-1", "/nowhere", "/"),
                reduce,
                deps(&c),
            );
            s.send(FilesAction::OnAppear, |st| st.listing = Listing::Loading);
            s.receive_where(
                |a| matches!(a, FilesAction::ListFailed { .. }),
                |st| st.listing = Listing::Failed("No folder /nowhere in the container".into()),
            );
            s.finish();
        }

        #[test]
        fn s61_the_root_stops_up_and_a_path_above_it_opens_the_root() {
            let mut st = FilesState::new(target(), "x", "x", "/volume/data", "/volume");
            assert!(st.can_go_up());
            let _ = reduce(&mut st, FilesAction::Navigate("/etc".into()));
            assert_eq!(st.path, "/volume");
            assert!(!st.can_go_up());
            let none = FilesState::new(target(), "x", "x", "/", "/");
            assert!(!none.can_go_up());
        }

        #[test]
        fn s63_open_in_terminal_names_the_folder() {
            let mut st = FilesState::new(target(), "x", "x", "/etc", "/");
            let _ = reduce(&mut st, FilesAction::OpenInTerminal);
            assert_eq!(st.terminal_request.as_deref(), Some("/etc"));
        }

        #[test]
        fn s51_resolve_link_handles_relative_and_absolute_targets() {
            let link = |path: &str, target: &str| FileEntry {
                path: path.into(),
                name: "l".into(),
                kind: FileKind::Symlink,
                size: 0,
                modified: None,
                mode: String::new(),
                link_target: Some(target.into()),
            };
            assert_eq!(
                resolve_link(&link("/bin", "usr/bin")).as_deref(),
                Some("/usr/bin")
            );
            assert_eq!(
                resolve_link(&link("/a/b/l", "../c")).as_deref(),
                Some("/a/c")
            );
            assert_eq!(resolve_link(&link("/a/l", "/etc")).as_deref(), Some("/etc"));
        }
    }
}
