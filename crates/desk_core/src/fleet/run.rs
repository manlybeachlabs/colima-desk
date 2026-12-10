// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The runner: many targets, a limit on how many run together, a state for each, a way to stop.

use super::ops::FleetOp;
use desk_model::{Connection, DeskClients, DeskError, TargetId, TargetKind};
use std::future::{poll_fn, Future};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

/// How many targets run together unless the person says otherwise.
pub const DEFAULT_LIMIT: usize = 3;

/// One target of a run: its id and the name the person sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetTarget {
    pub id: TargetId,
    pub name: String,
    pub kubernetes: bool,
}

impl FleetTarget {
    pub fn of(connection: &Connection) -> Self {
        Self {
            id: connection.id(),
            name: connection.name.clone(),
            kubernetes: matches!(connection.kind, TargetKind::Kube { .. }),
        }
    }
}

/// Where one target stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetState {
    /// Not started: the limit is full.
    Waiting,
    /// Running; the last progress line, if there is one.
    Running(Option<String>),
    /// Finished well; what it did ("Removed 4 images, freed 1.2 GB").
    Done(String),
    Failed(DeskError),
    /// The action does not apply to this kind of target.
    Skipped(String),
    Cancelled,
}

impl TargetState {
    pub fn is_finished(&self) -> bool {
        !matches!(self, Self::Waiting | Self::Running(_))
    }
}

/// What a run tells while it goes: a target changed state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FleetEvent {
    State(TargetId, TargetState),
}

/// What to run, where, and how many at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetRequest {
    pub op: FleetOp,
    pub targets: Vec<FleetTarget>,
    /// At most this many targets run together (at least one).
    pub limit: usize,
}

impl FleetRequest {
    pub fn new(op: FleetOp, targets: Vec<FleetTarget>) -> Self {
        Self {
            op,
            targets,
            limit: DEFAULT_LIMIT,
        }
    }

    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit.max(1);
        self
    }
}

/// Stops a run from outside: what is running is dropped, what is waiting never starts, both end as [`TargetState::Cancelled`].
#[derive(Clone, Default)]
pub struct CancelToken {
    flag: Arc<AtomicBool>,
    waker: Arc<Mutex<Option<Waker>>>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
        let waker = self.waker.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(w) = waker {
            w.wake();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }

    fn watch(&self, waker: &Waker) {
        *self.waker.lock().unwrap_or_else(|e| e.into_inner()) = Some(waker.clone());
    }
}

type Job<'a> = Pin<Box<dyn Future<Output = TargetState> + Send + 'a>>;

/// Runs the op on every target, at most `request.limit` together. `on_event` hears each change as it happens. Returns the final state
/// of every target, in the order of `request.targets`.
pub async fn run(
    clients: &DeskClients,
    request: &FleetRequest,
    cancel: &CancelToken,
    on_event: &(dyn Fn(FleetEvent) + Send + Sync),
) -> Vec<(TargetId, TargetState)> {
    let limit = request.limit.max(1);
    let total = request.targets.len();
    let mut results: Vec<TargetState> = vec![TargetState::Waiting; total];
    for t in &request.targets {
        on_event(FleetEvent::State(t.id.clone(), TargetState::Waiting));
    }
    let mut active: Vec<(usize, Job<'_>)> = Vec::new();
    let mut next = 0;
    poll_fn(|cx| {
        cancel.watch(cx.waker());
        loop {
            if cancel.is_cancelled() {
                break;
            }
            while active.len() < limit && next < total {
                let i = next;
                next += 1;
                let target = &request.targets[i];
                on_event(FleetEvent::State(
                    target.id.clone(),
                    TargetState::Running(None),
                ));
                let op = &request.op;
                let report = move |line: String| {
                    on_event(FleetEvent::State(
                        target.id.clone(),
                        TargetState::Running(Some(line)),
                    ))
                };
                let job: Job<'_> =
                    Box::pin(async move { op.run_on(clients, target, &report).await });
                active.push((i, job));
            }
            let mut finished_one = false;
            let mut k = 0;
            while k < active.len() {
                match active[k].1.as_mut().poll(cx) {
                    Poll::Ready(state) => {
                        let (i, _) = active.remove(k);
                        on_event(FleetEvent::State(
                            request.targets[i].id.clone(),
                            state.clone(),
                        ));
                        results[i] = state;
                        finished_one = true;
                    }
                    Poll::Pending => k += 1,
                }
            }
            if !finished_one {
                break;
            }
        }
        if cancel.is_cancelled() || (active.is_empty() && next >= total) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    // Anything that had not finished was stopped (a dropped job is a stopped call).
    drop(active);
    for (i, state) in results.iter_mut().enumerate() {
        if !state.is_finished() {
            *state = TargetState::Cancelled;
            on_event(FleetEvent::State(
                request.targets[i].id.clone(),
                TargetState::Cancelled,
            ));
        }
    }
    request
        .targets
        .iter()
        .map(|t| t.id.clone())
        .zip(results)
        .collect()
}
