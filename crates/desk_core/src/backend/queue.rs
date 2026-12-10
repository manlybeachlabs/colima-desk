//! The operation queue (`Sources/DeskBackend/Core/DeskOperationQueue.swift`): long actions with progress and cancel.
//!
//! One operation at a time per target (the others of that target wait, queued); operations on different targets run side by side.
//! The work runs inside the future of the caller of [`OperationQueue::run`], so no executor is needed. Dropping that future cancels
//! the operation and frees the target.

use super::error::cancelled;
use super::hub::Hub;
use async_channel::{bounded, Receiver, Sender};
use async_trait::async_trait;
use desk_model::*;
use futures_lite::future::or;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Gate {
    busy: bool,
    waiters: VecDeque<(String, Sender<()>)>,
}

#[derive(Default)]
struct State {
    ops: Vec<DeskOperation>,
    cancel: HashMap<String, Sender<()>>,
    gates: HashMap<TargetId, Gate>,
}

struct Inner {
    keep_finished: usize,
    state: Mutex<State>,
    hub: Hub<Vec<DeskOperation>>,
    counter: AtomicU64,
}

#[derive(Clone)]
pub struct OperationQueue {
    inner: Arc<Inner>,
}

/// What the work of an operation tells the queue: progress lines, a fraction, steps.
#[derive(Clone)]
pub struct Reporter {
    inner: Arc<Inner>,
    id: String,
}

impl Reporter {
    /// A progress line as the command prints it (blank lines are ignored).
    pub fn line(&self, text: &str) {
        let text = text.trim();
        if !text.is_empty() {
            self.change(|op| op.progress.push(text.to_string()));
        }
    }

    pub fn fraction(&self, value: f64) {
        self.change(|op| op.fraction = Some(value.clamp(0.0, 1.0)));
    }

    /// The steps the operation expects (`plan_steps`).
    pub fn plan(&self, steps: Vec<OperationStep>) {
        self.change(|op| op.steps = steps);
    }

    /// A step began: the ones before it are done.
    pub fn begin_step(&self, step: MachineStep) {
        self.change(|op| begin_step(&mut op.steps, step, chrono::Utc::now()));
    }

    pub fn purpose(&self, purpose: OperationPurpose) {
        self.change(|op| op.purpose = Some(purpose));
    }

    pub fn downloaded(&self, bytes: i64) {
        self.change(|op| op.downloaded_bytes = Some(bytes));
    }

    fn change(&self, f: impl FnOnce(&mut DeskOperation)) {
        let mut s = self.inner.state.lock().unwrap();
        if let Some(op) = s.ops.iter_mut().find(|o| o.id == self.id) {
            f(op);
            self.inner.hub.publish(&s.ops);
        }
    }
}

impl Inner {
    fn update(&self, id: &str, f: impl FnOnce(&mut DeskOperation)) {
        let mut s = self.state.lock().unwrap();
        if let Some(op) = s.ops.iter_mut().find(|o| o.id == id) {
            f(op);
        }
        self.hub.publish(&s.ops);
    }

    fn finish(&self, id: &str, state: OperationState, error: Option<DeskError>) {
        let mut s = self.state.lock().unwrap();
        s.cancel.remove(id);
        if let Some(op) = s.ops.iter_mut().find(|o| o.id == id) {
            if op.state.is_finished() {
                return;
            }
            let now = chrono::Utc::now();
            op.state = state;
            op.error = error;
            match state {
                OperationState::Succeeded => {
                    op.fraction = Some(1.0);
                    finish_all_steps(&mut op.steps, now);
                }
                OperationState::Failed => fail_step(&mut op.steps, now),
                _ => {}
            }
        }
        // Keep the newest `keep_finished` finished operations.
        let mut finished = s.ops.iter().filter(|o| o.state.is_finished()).count();
        let keep = self.keep_finished;
        s.ops.retain(|o| {
            if o.state.is_finished() && finished > keep {
                finished -= 1;
                false
            } else {
                true
            }
        });
        self.hub.publish(&s.ops);
    }

    /// Gives the target to the next waiter, or frees it.
    fn release(&self, target: &TargetId) {
        let mut s = self.state.lock().unwrap();
        let Some(gate) = s.gates.get_mut(target) else {
            return;
        };
        while let Some((_, grant)) = gate.waiters.pop_front() {
            if grant.try_send(()).is_ok() {
                return; // still busy: it is the waiter's now
            }
        }
        s.gates.remove(target);
    }
}

/// Cleans up when the caller drops the run future before it ends.
struct Guard {
    inner: Arc<Inner>,
    id: String,
    target: TargetId,
    holding: bool,
    ended: bool,
}

impl Drop for Guard {
    fn drop(&mut self) {
        if self.ended {
            return;
        }
        {
            let mut s = self.inner.state.lock().unwrap();
            if let Some(gate) = s.gates.get_mut(&self.target) {
                gate.waiters.retain(|(id, _)| id != &self.id);
            }
        }
        self.inner
            .finish(&self.id, OperationState::Cancelled, Some(cancelled()));
        if self.holding {
            self.inner.release(&self.target);
        }
    }
}

enum Waited {
    Granted,
    Cancelled,
}

impl OperationQueue {
    pub fn new(keep_finished: usize) -> Self {
        Self {
            inner: Arc::new(Inner {
                keep_finished,
                state: Mutex::default(),
                hub: Hub::latest(),
                counter: AtomicU64::new(0),
            }),
        }
    }

    pub fn snapshot(&self) -> Vec<DeskOperation> {
        self.inner.state.lock().unwrap().ops.clone()
    }

    /// Any operation not finished (on `target` when given).
    pub fn is_active(&self, target: Option<&TargetId>) -> bool {
        self.inner
            .state
            .lock()
            .unwrap()
            .ops
            .iter()
            .any(|o| !o.state.is_finished() && target.is_none_or(|t| &o.target == t))
    }

    /// Queues an operation, waits for the target, runs `work` and returns what it returns. Cancelling ends it with "Cancelled".
    pub async fn run<T, F, Fut>(
        &self,
        kind: OperationKind,
        target: &TargetId,
        subject: Option<String>,
        work: F,
    ) -> DeskResult<T>
    where
        T: Send,
        F: FnOnce(Reporter) -> Fut + Send,
        Fut: Future<Output = DeskResult<T>> + Send,
    {
        let inner = self.inner.clone();
        let id = format!("op-{}", inner.counter.fetch_add(1, Ordering::SeqCst) + 1);
        let (cancel_tx, cancel_rx) = bounded::<()>(1);
        let waiting: Option<Receiver<()>>;
        {
            let mut s = inner.state.lock().unwrap();
            s.ops.push(DeskOperation {
                id: id.clone(),
                kind,
                target: target.clone(),
                subject,
                progress: vec![],
                fraction: None,
                state: OperationState::Queued,
                error: None,
                started: chrono::Utc::now(),
                steps: vec![],
                downloaded_bytes: None,
                purpose: None,
            });
            s.cancel.insert(id.clone(), cancel_tx);
            let gate = s.gates.entry(target.clone()).or_default();
            waiting = if gate.busy {
                let (tx, rx) = bounded(1);
                gate.waiters.push_back((id.clone(), tx));
                Some(rx)
            } else {
                gate.busy = true;
                None
            };
            inner.hub.publish(&s.ops);
        }
        let mut guard = Guard {
            inner: inner.clone(),
            id: id.clone(),
            target: target.clone(),
            holding: waiting.is_none(),
            ended: false,
        };
        if let Some(grant) = waiting {
            let outcome = or(
                async {
                    let _ = grant.recv().await;
                    Waited::Granted
                },
                cancelled_by(&cancel_rx),
            )
            .await;
            match outcome {
                Waited::Granted => guard.holding = true,
                Waited::Cancelled => {
                    let removed = {
                        let mut s = inner.state.lock().unwrap();
                        s.gates.get_mut(target).is_some_and(|g| {
                            let before = g.waiters.len();
                            g.waiters.retain(|(w, _)| w != &id);
                            g.waiters.len() != before
                        })
                    };
                    // Granted at the same moment: the target is ours and must be passed on.
                    guard.holding = !removed;
                    return Err(end(guard, OperationState::Cancelled, cancelled()));
                }
            }
        }
        inner.update(&id, |op| op.state = OperationState::Running);
        let reporter = Reporter {
            inner: inner.clone(),
            id: id.clone(),
        };
        let result = or(async { Some(work(reporter).await) }, async {
            let _ = cancel_rx.recv().await;
            None
        })
        .await;
        match result {
            Some(Ok(value)) => {
                guard.ended = true;
                inner.finish(&id, OperationState::Succeeded, None);
                inner.release(target);
                Ok(value)
            }
            Some(Err(error)) if error.code != ErrorCode::Cancelled => {
                Err(end(guard, OperationState::Failed, error))
            }
            _ => Err(end(guard, OperationState::Cancelled, cancelled())),
        }
    }

    /// Cancels a queued or running operation. A finished one stays as it is.
    pub fn cancel_now(&self, id: &str) -> DeskResult<()> {
        let s = self.inner.state.lock().unwrap();
        let Some(op) = s.ops.iter().find(|o| o.id == id) else {
            return Err(DeskError::invalid_input(format!("No operation {id}")));
        };
        if !op.state.is_finished() {
            if let Some(tx) = s.cancel.get(id) {
                let _ = tx.try_send(());
            }
        }
        Ok(())
    }
}

async fn cancelled_by(rx: &Receiver<()>) -> Waited {
    match rx.recv().await {
        Ok(()) => Waited::Cancelled,
        Err(_) => std::future::pending().await,
    }
}

/// Ends the operation in `state` and gives the target on; the error is what the caller gets.
fn end(mut guard: Guard, state: OperationState, error: DeskError) -> DeskError {
    guard.ended = true;
    guard.inner.finish(&guard.id, state, Some(error.clone()));
    if guard.holding {
        guard.inner.release(&guard.target);
    }
    error
}

#[async_trait]
impl Operations for OperationQueue {
    async fn current(&self) -> Vec<DeskOperation> {
        self.snapshot()
    }

    fn updates(&self) -> Receiver<Vec<DeskOperation>> {
        let s = self.inner.state.lock().unwrap();
        self.inner.hub.subscribe(Some(s.ops.clone()))
    }

    async fn cancel(&self, id: &str) -> DeskResult<()> {
        self.cancel_now(id)
    }
}
