//! The backend (BKD-001..003): the live side of [`desk_model::DeskClients`].
//!
//! It owns, over a set of engine clients (the live Docker, Kubernetes, Colima and connection adapters, or fakes):
//!
//! * a [`Store`] of the last known lists, one entry per target (`store`);
//! * a poller per target at its own pace, with Docker event intake that refreshes a burst once (`poller`);
//! * reachability per target with back-off (`reach`): one target that stops answering never blocks the others;
//! * the [`OperationQueue`] of long actions with progress and cancel, one at a time per target (`queue`);
//! * one error model (`error`), and [`DeskClientsLive::live`] which wraps the engine clients so the app swaps from fake to live in
//!   one place (`live`).
//!
//! Nothing here names an executor: waiting uses `async-io` timers and `async-channel`, background work goes through a [`Spawner`]
//! the app provides (tests use [`thread_spawner`]). Counterpart of `Sources/DeskBackend/Core`; the behaviour is specified in
//! `docs/spec-backend.md` and `docs/spec-targets.md`.

mod error;
mod flight;
mod hub;
pub mod lifecycle;
mod live;
mod poller;
mod queue;
mod reach;
mod spawn;
mod store;
#[cfg(test)]
mod testkit;
#[cfg(test)]
mod tests;

pub use error::{cancelled, is_connectivity, is_stopped, plain, wrap};
pub use flight::SingleFlight;
pub use live::DeskClientsLive;
pub use poller::poll_interval;
pub use queue::{OperationQueue, Reporter};
pub use reach::{Backoff, ReachTracker};
pub use spawn::{thread_spawner, BoxFuture, Spawner};
pub use store::{Part, Store, TargetSnapshot};

use async_channel::{Receiver, Sender};
use desk_model::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How often the backend asks, per kind of target (`docs/spec-backend.md` S05..S07, `docs/spec-targets.md`).
#[derive(Debug, Clone)]
pub struct BackendConfig {
    /// Local targets (Colima machines, a local socket) while a window is open: 3 s.
    pub local_window: Duration,
    /// Local targets with no window: 30 s.
    pub local_idle: Duration,
    /// A local target with an operation running: 1 s.
    pub operation: Duration,
    /// Remote targets (ssh, tcp, Kubernetes) while a window is open: 10 s.
    pub remote_window: Duration,
    /// Remote targets with no window: 60 s.
    pub remote_idle: Duration,
    /// A burst of Docker events is collected for this long, then refreshed once.
    pub event_debounce: Duration,
    /// Back-off while a target is down.
    pub backoff: Backoff,
    /// Finished operations kept in the queue.
    pub keep_finished: usize,
}

impl Default for BackendConfig {
    fn default() -> Self {
        Self {
            local_window: Duration::from_secs(3),
            local_idle: Duration::from_secs(30),
            operation: Duration::from_secs(1),
            remote_window: Duration::from_secs(10),
            remote_idle: Duration::from_secs(60),
            event_debounce: Duration::from_millis(300),
            backoff: Backoff::default(),
            keep_finished: 20,
        }
    }
}

/// A running loop of one target.
pub(crate) struct Run {
    pub kick: Sender<()>,
    pub halt: Sender<()>,
}

pub(crate) struct Inner {
    pub engine: DeskClients,
    pub config: BackendConfig,
    pub spawner: Spawner,
    pub store: Store,
    pub queue: OperationQueue,
    pub flight: SingleFlight,
    pub window_open: AtomicBool,
    pub stopped: AtomicBool,
    pub targets: Mutex<HashMap<TargetId, Target>>,
    pub runs: Mutex<HashMap<TargetId, Run>>,
    /// What the next refresh of a target must fetch (events add to it, polls add everything).
    pub pending: Mutex<HashMap<TargetId, HashSet<Part>>>,
    pub following: Mutex<HashSet<TargetId>>,
    pub stop_tx: Sender<()>,
    pub stop_rx: Receiver<()>,
    pub sync_tx: Sender<()>,
    pub sync_rx: Receiver<()>,
}

/// The backend. Cheap to clone; clones share everything.
#[derive(Clone)]
pub struct Backend {
    pub(crate) inner: Arc<Inner>,
}

impl Backend {
    /// A backend over `engine`, the clients that talk to the engines (or fakes). It does nothing until [`Backend::start`], or until
    /// the live clients are used.
    pub fn new(engine: DeskClients, spawner: Spawner, config: BackendConfig) -> Self {
        let (stop_tx, stop_rx) = async_channel::bounded(1);
        let (sync_tx, sync_rx) = async_channel::bounded(1);
        Self {
            inner: Arc::new(Inner {
                queue: OperationQueue::new(config.keep_finished),
                engine,
                config,
                spawner,
                store: Store::default(),
                flight: SingleFlight::new(),
                window_open: AtomicBool::new(true),
                stopped: AtomicBool::new(false),
                targets: Mutex::default(),
                runs: Mutex::default(),
                pending: Mutex::default(),
                following: Mutex::default(),
                stop_tx,
                stop_rx,
                sync_tx,
                sync_rx,
            }),
        }
    }

    /// The engine clients under the backend.
    pub fn engine(&self) -> &DeskClients {
        &self.inner.engine
    }

    pub fn store(&self) -> &Store {
        &self.inner.store
    }

    pub fn queue(&self) -> &OperationQueue {
        &self.inner.queue
    }

    pub fn config(&self) -> &BackendConfig {
        &self.inner.config
    }

    pub fn operations(&self) -> Arc<dyn Operations> {
        Arc::new(self.inner.queue.clone())
    }

    /// A window opened or the last one closed: the poller speeds up or slows down at once.
    pub fn set_window_open(&self, open: bool) {
        if self.inner.window_open.swap(open, Ordering::SeqCst) != open {
            self.kick_all();
        }
    }

    /// Stops every loop of this backend (they end after their current call).
    pub fn stop(&self) {
        self.inner.stopped.store(true, Ordering::SeqCst);
        self.inner.stop_tx.close();
        self.inner.sync_tx.close();
        for run in self.inner.runs.lock().unwrap().values() {
            run.halt.close();
            run.kick.close();
        }
    }

    pub(crate) fn is_stopped(&self) -> bool {
        self.inner.stopped.load(Ordering::SeqCst)
    }

    /// Asks the loop of a target to refresh now.
    pub fn kick(&self, target: &TargetId) {
        if let Some(run) = self.inner.runs.lock().unwrap().get(target) {
            let _ = run.kick.try_send(());
        }
    }

    pub fn kick_all(&self) {
        for run in self.inner.runs.lock().unwrap().values() {
            let _ = run.kick.try_send(());
        }
        let _ = self.inner.sync_tx.try_send(());
    }

    /// A test of a saved target answered (the Test button, or the test after Sign in): its reachability now, not when the poller's
    /// back-off ends (backend-S20). Reachable: the back-off ends and the target's lists are read now. Unreachable for a reason of
    /// connectivity: the same as a failed poll. A target the backend does not follow (an unsaved connection) is left alone.
    pub fn record_test(&self, target: &TargetId, reachability: &Reachability) {
        if self.inner.store.snapshot(target).is_none() {
            return;
        }
        match reachability {
            Reachability::Reachable { latency_ms } => {
                let latency = Duration::from_millis(u64::from(*latency_ms));
                self.inner
                    .store
                    .update(target, |e| e.reach.ok(latency, chrono::Utc::now()));
                self.kick(target);
            }
            Reachability::Unreachable { error, .. } if error::is_connectivity(error.code) => {
                self.inner.store.update(target, |e| {
                    e.reach.failed(error.clone(), chrono::Utc::now())
                });
            }
            _ => {}
        }
    }

    /// Asks for the list of targets to be read again soon (after a connection or a machine changed).
    pub fn sync_soon(&self) {
        let _ = self.inner.sync_tx.try_send(());
    }
}
