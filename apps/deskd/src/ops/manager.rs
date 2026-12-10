//! [`OpManager`]: runs operations on workers that belong to the process, not to the SSH session, and keeps one state file per operation
//! (see [`crate::ops::store`]). Any process on the host that opens the same folder sees the same queue: that is how a new session
//! reattaches to an operation the old session started.

use super::store::{valid_id, OpRecord, OpStore, FORMAT};
use async_channel::{Receiver, Sender};
use chrono::Utc;
use desk_model::*;
use futures_lite::future::{block_on, or};
use std::collections::HashMap;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

/// Times of the manager. The defaults are for a host; tests shorten them.
#[derive(Debug, Clone, Copy)]
pub struct OpsConfig {
    /// How often a worker's keeper looks for a cancel request and for lines not written yet.
    pub tick: Duration,
    /// How often a running operation's file is written when nothing changes (so others know the owner is alive).
    pub heartbeat: Duration,
    /// A running file not written for this long has lost its owner.
    pub stale_after: Duration,
    /// How often a stream of updates looks at the folder.
    pub poll: Duration,
    /// How long a finished operation stays in the folder.
    pub keep: chrono::Duration,
    /// Progress lines kept per operation (the oldest go).
    pub max_lines: usize,
    /// The least time between two writes caused by progress (the last line and the end are always written).
    pub min_write_gap: Duration,
}

impl Default for OpsConfig {
    fn default() -> Self {
        Self {
            tick: Duration::from_millis(100),
            heartbeat: Duration::from_secs(1),
            stale_after: Duration::from_secs(10),
            poll: Duration::from_millis(250),
            keep: chrono::Duration::hours(24),
            max_lines: 200,
            min_write_gap: Duration::from_millis(100),
        }
    }
}

/// What a new operation is.
#[derive(Debug, Clone)]
pub struct OpSpec {
    pub kind: OperationKind,
    pub target: TargetId,
    pub subject: Option<String>,
    pub steps: Vec<OperationStep>,
    pub purpose: Option<OperationPurpose>,
}

impl OpSpec {
    pub fn new(kind: OperationKind, target: TargetId) -> Self {
        Self {
            kind,
            target,
            subject: None,
            steps: Vec::new(),
            purpose: None,
        }
    }
}

struct Inner {
    op: DeskOperation,
    dirty: bool,
    finished: bool,
    last_write: Instant,
}

struct Shared {
    store: OpStore,
    owner: String,
    cfg: OpsConfig,
    inner: Mutex<Inner>,
    cancelled: AtomicBool,
    /// Closed when the operation is cancelled: the worker stops waiting on its work.
    cancel_tx: Sender<()>,
    warned: AtomicBool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self, inner: &mut Inner) {
        inner.dirty = false;
        inner.last_write = Instant::now();
        let record = OpRecord {
            format: FORMAT,
            op: inner.op.clone(),
            updated: Utc::now(),
            owner: self.owner.clone(),
        };
        if let Err(error) = self.store.write(&record) {
            // the operation goes on in memory; say it once, on stderr (stdout carries frames only)
            if !self.warned.swap(true, Ordering::Relaxed) {
                eprintln!(
                    "deskd: cannot write the state of operation {}: {error}",
                    record.op.id
                );
            }
        }
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.cancel_tx.close();
    }

    /// Called by the keeper on each tick, and by changes: writes when due.
    fn touch(&self, changed: bool) {
        let mut inner = self.lock();
        if inner.finished {
            return;
        }
        if changed {
            inner.dirty = true;
        }
        let since = inner.last_write.elapsed();
        if (inner.dirty && since >= self.cfg.min_write_gap) || since >= self.cfg.heartbeat {
            self.write(&mut inner);
        }
    }
}

/// What the work of an operation uses to report: lines, a fraction, steps. Cheap to clone.
#[derive(Clone)]
pub struct OpHandle {
    shared: Arc<Shared>,
}

impl OpHandle {
    pub fn id(&self) -> String {
        self.shared.lock().op.id.clone()
    }

    /// The operation now (a copy).
    pub fn op(&self) -> DeskOperation {
        self.shared.lock().op.clone()
    }

    /// One progress line, as the tool printed it.
    pub fn line(&self, text: impl Into<String>) {
        let max = self.shared.cfg.max_lines;
        {
            let mut inner = self.shared.lock();
            inner.op.progress.push(text.into());
            let extra = inner.op.progress.len().saturating_sub(max);
            if extra > 0 {
                inner.op.progress.drain(..extra);
            }
        }
        self.shared.touch(true);
    }

    pub fn fraction(&self, fraction: f64) {
        self.shared.lock().op.fraction = Some(fraction.clamp(0.0, 1.0));
        self.shared.touch(true);
    }

    pub fn downloaded_bytes(&self, bytes: i64) {
        self.shared.lock().op.downloaded_bytes = Some(bytes);
        self.shared.touch(true);
    }

    /// A step starts: the ones before it are done.
    pub fn begin_step(&self, step: MachineStep) {
        {
            let mut inner = self.shared.lock();
            begin_step(&mut inner.op.steps, step, Utc::now());
        }
        self.shared.touch(true);
    }

    pub fn is_cancelled(&self) -> bool {
        self.shared.cancelled.load(Ordering::SeqCst)
    }
}

struct Registry {
    live: HashMap<String, Arc<Shared>>,
}

pub struct OpManager {
    store: OpStore,
    owner: String,
    cfg: OpsConfig,
    counter: AtomicU64,
    registry: Mutex<Registry>,
    idle: Condvar,
}

fn owner_name() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}x{:x}", std::process::id(), nanos & 0xffff_ffff)
}

fn phrase(kind: OperationKind) -> &'static str {
    match kind {
        OperationKind::Start => "starting",
        OperationKind::Stop => "stopping",
        OperationKind::Restart => "restarting",
        OperationKind::Create => "being created",
        OperationKind::Edit => "being changed",
        OperationKind::Delete => "being deleted",
        OperationKind::Pull => "being pulled",
        OperationKind::Prune => "being pruned",
    }
}

fn busy(op: &DeskOperation) -> DeskError {
    let what = match (&op.subject, op.kind) {
        (Some(subject), _) => subject.clone(),
        (None, OperationKind::Prune) => "A prune".to_string(),
        (None, _) => op
            .target
            .as_str()
            .strip_prefix("colima/")
            .unwrap_or(op.target.as_str())
            .to_string(),
    };
    DeskError::new(
        ErrorCode::InUse,
        format!("{what} is already {}", phrase(op.kind)),
    )
    .with_recovery("Wait for it to finish")
}

impl OpManager {
    /// Opens the folder: removes what is a day old and marks what lost its owner as failed.
    pub fn new(store: OpStore, cfg: OpsConfig) -> Arc<Self> {
        let manager = Arc::new(Self {
            store,
            owner: owner_name(),
            cfg,
            counter: AtomicU64::new(0),
            registry: Mutex::new(Registry {
                live: HashMap::new(),
            }),
            idle: Condvar::new(),
        });
        manager.store.cleanup(Utc::now(), cfg.keep);
        manager.settle_lost();
        manager
    }

    pub fn store(&self) -> &OpStore {
        &self.store
    }

    fn registry(&self) -> MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn is_live(&self, id: &str) -> bool {
        self.registry().live.contains_key(id)
    }

    fn lost(&self, record: &OpRecord, now: Timestamp) -> bool {
        !record.op.state.is_finished()
            && !self.is_live(&record.op.id)
            && (now - record.updated)
                .to_std()
                .map(|age| age > self.cfg.stale_after)
                .unwrap_or(false)
    }

    /// The record as the app sees it: a running one whose owner stopped is failed.
    fn view(&self, record: OpRecord, now: Timestamp) -> DeskOperation {
        if !self.lost(&record, now) {
            return record.op;
        }
        let mut op = record.op;
        lose(&mut op, record.updated);
        op
    }

    /// Writes the lost ones as failed, once, so they age out like the others.
    fn settle_lost(&self) {
        let now = Utc::now();
        for record in self.store.read_all() {
            if self.lost(&record, now) {
                let mut op = record.op.clone();
                lose(&mut op, record.updated);
                let _ = self.store.write(&OpRecord {
                    op,
                    updated: now,
                    ..record
                });
            }
        }
    }

    /// The queue now, from the folder (so it includes what other processes run), oldest start first.
    pub fn current(&self) -> Vec<DeskOperation> {
        let now = Utc::now();
        self.store
            .read_all()
            .into_iter()
            .map(|record| {
                // an operation of this process is read from memory: the file may be a moment behind
                if let Some(shared) = self.registry().live.get(&record.op.id).cloned() {
                    return shared.lock().op.clone();
                }
                self.view(record, now)
            })
            .collect()
    }

    pub fn get(&self, id: &str) -> Option<DeskOperation> {
        self.current().into_iter().find(|op| op.id == id)
    }

    /// How many operations this process is running.
    pub fn running(&self) -> usize {
        self.registry().live.len()
    }

    /// Waits until this process runs no operation. False when `timeout` passed first. `deskd` calls it when its stream ends, so the work
    /// goes on after the SSH session is gone.
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut registry = self.registry();
        while !registry.live.is_empty() {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            registry = self
                .idle
                .wait_timeout(registry, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        true
    }

    /// Starts an operation on a worker and returns its id at once. `work` runs there with a handle; when it returns, the operation ends
    /// (every step done on success, the running step failed on an error). The worker lives until the work ends, whatever happens to
    /// the session that asked.
    pub fn start<F, Fut>(self: &Arc<Self>, spec: OpSpec, work: F) -> DeskResult<String>
    where
        F: FnOnce(OpHandle) -> Fut + Send + 'static,
        Fut: Future<Output = DeskResult<()>> + Send + 'static,
    {
        let now = Utc::now();
        if let Some(other) = self.current().into_iter().find(|op| {
            !op.state.is_finished()
                && op.target == spec.target
                && op.subject == spec.subject
                && machine_like(op.kind) == machine_like(spec.kind)
        }) {
            return Err(busy(&other));
        }
        let n = self.counter.fetch_add(1, Ordering::SeqCst) + 1;
        let id = format!("op-{}-{n}", self.owner);
        debug_assert!(valid_id(&id));
        let (cancel_tx, cancel_rx) = async_channel::bounded::<()>(1);
        let shared = Arc::new(Shared {
            store: self.store.clone(),
            owner: self.owner.clone(),
            cfg: self.cfg,
            inner: Mutex::new(Inner {
                op: DeskOperation {
                    id: id.clone(),
                    kind: spec.kind,
                    target: spec.target,
                    subject: spec.subject,
                    progress: Vec::new(),
                    fraction: None,
                    state: OperationState::Running,
                    error: None,
                    started: now,
                    steps: spec.steps,
                    downloaded_bytes: None,
                    purpose: spec.purpose,
                },
                dirty: false,
                finished: false,
                last_write: Instant::now(),
            }),
            cancelled: AtomicBool::new(false),
            cancel_tx,
            warned: AtomicBool::new(false),
        });
        // the file exists before the id is returned, so another session sees the operation at once
        {
            let mut inner = shared.lock();
            shared.write(&mut inner);
        }
        self.registry().live.insert(id.clone(), shared.clone());

        let handle = OpHandle {
            shared: shared.clone(),
        };
        let manager = self.clone();
        let worker_shared = shared.clone();
        let spawned = thread::Builder::new()
            .name("deskd-op".into())
            .spawn(move || {
                let keeper = spawn_keeper(worker_shared.clone());
                let outcome = catch_unwind(AssertUnwindSafe(|| {
                    block_on(or(async { Some(work(handle).await) }, async {
                        let _ = cancel_rx.recv().await;
                        None
                    }))
                }));
                manager.finish(&worker_shared, outcome);
                if let Some(keeper) = keeper {
                    let _ = keeper.join();
                }
            });
        if let Err(error) = spawned {
            self.registry().live.remove(&id);
            self.store.remove(&id);
            return Err(DeskError::new(
                ErrorCode::CommandFailed,
                format!("The agent could not start a worker: {error}"),
            )
            .with_recovery("Try again"));
        }
        Ok(id)
    }

    fn finish(
        &self,
        shared: &Arc<Shared>,
        outcome: Result<Option<DeskResult<()>>, Box<dyn std::any::Any + Send>>,
    ) {
        let id = shared.lock().op.id.clone();
        {
            let mut inner = shared.lock();
            let at = Utc::now();
            let cancelled = shared.cancelled.load(Ordering::SeqCst);
            match outcome {
                Ok(Some(Ok(()))) => {
                    inner.op.state = OperationState::Succeeded;
                    finish_all_steps(&mut inner.op.steps, at);
                }
                Ok(None) | Ok(Some(Err(_))) if cancelled => {
                    inner.op.state = OperationState::Cancelled;
                }
                Ok(Some(Err(error))) => {
                    inner.op.state = OperationState::Failed;
                    inner.op.error = Some(error);
                    fail_step(&mut inner.op.steps, at);
                }
                _ => {
                    inner.op.state = OperationState::Failed;
                    inner.op.error = Some(
                        DeskError::new(
                            ErrorCode::Unknown,
                            "The agent hit an error in this operation",
                        )
                        .with_recovery("Try again"),
                    );
                    fail_step(&mut inner.op.steps, at);
                }
            }
            inner.finished = true;
            shared.write(&mut inner);
        }
        self.store.remove_cancel_mark(&id);
        self.registry().live.remove(&id);
        self.idle.notify_all();
    }

    /// Cancels an operation of this host: the process that runs it stops the work (this one directly, another through a mark in the
    /// folder). One that ended is fine; one nobody runs any more is marked cancelled; an unknown id is an error.
    pub fn cancel(&self, id: &str) -> DeskResult<()> {
        let Some(record) = self.store.read(id) else {
            return Err(DeskError::new(
                ErrorCode::InvalidInput,
                format!("No operation {id} on this host"),
            )
            .with_recovery("Look at the list of operations"));
        };
        if record.op.state.is_finished() {
            return Ok(());
        }
        if let Some(shared) = self.registry().live.get(id).cloned() {
            shared.cancel();
            return Ok(());
        }
        let now = Utc::now();
        if self.lost(&record, now) {
            let mut op = record.op.clone();
            op.state = OperationState::Cancelled;
            let _ = self.store.write(&OpRecord {
                op,
                updated: now,
                ..record
            });
            return Ok(());
        }
        self.store.request_cancel(id).map_err(|error| {
            DeskError::new(
                ErrorCode::CommandFailed,
                format!("The agent could not ask to cancel: {error}"),
            )
        })
    }

    /// The whole queue again at every change. A thread looks at the folder; it ends when the receiver is dropped.
    pub fn updates(self: &Arc<Self>) -> Receiver<Vec<DeskOperation>> {
        let (tx, rx) = async_channel::unbounded();
        let manager = self.clone();
        let mut last = manager.current();
        let _ = thread::Builder::new()
            .name("deskd-ops-updates".into())
            .spawn(move || loop {
                thread::sleep(manager.cfg.poll);
                if tx.is_closed() {
                    return;
                }
                let now = manager.current();
                if now != last {
                    last = now.clone();
                    if tx.try_send(now).is_err() {
                        return;
                    }
                }
            });
        rx
    }
}

/// Machine operations and image operations never block each other; two of one family on one target and subject do.
fn machine_like(kind: OperationKind) -> bool {
    !matches!(kind, OperationKind::Pull | OperationKind::Prune)
}

fn lose(op: &mut DeskOperation, at: Timestamp) {
    op.state = OperationState::Failed;
    op.error = Some(
        DeskError::new(
            ErrorCode::CommandFailed,
            "The agent that ran this stopped before it finished",
        )
        .with_recovery("Start it again"),
    );
    fail_step(&mut op.steps, at);
}

/// Looks at the cancel mark and writes what is due, while the operation runs.
fn spawn_keeper(shared: Arc<Shared>) -> Option<thread::JoinHandle<()>> {
    thread::Builder::new()
        .name("deskd-op-keeper".into())
        .spawn(move || loop {
            thread::sleep(shared.cfg.tick);
            let id = {
                let inner = shared.lock();
                if inner.finished {
                    return;
                }
                inner.op.id.clone()
            };
            if shared.store.cancel_requested(&id) {
                shared.cancel();
            }
            shared.touch(false);
        })
        .ok()
}
