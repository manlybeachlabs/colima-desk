//! The store: runs a reducer and its effects, with no GPUI (TCA `Store`).
//!
//! * [`Engine`] starts and cancels the tasks of effects (cancellation ids, `cancel_in_flight`, throttle). It does not own an executor:
//!   whoever uses it passes the futures to an executor of their own. The GPUI bridge (`desk_ui::runtime::EffectRunner`), the
//!   [`Store`] and the test store (`testing::TcaStore`) are three users of the same engine.
//! * [`Store`] owns the state behind a lock, queues actions so the reducer never re-enters, starts effects through a [`Spawn`], and
//!   tells subscribers after every action. `desk_ui` wraps it in a view.

use crate::compose::Reducer;
use crate::deps::{lock, Deps};
use crate::effect::{BoxFuture, CancelId, Effect, PendingGuard, Sender, Step, Task, TaskKind};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::task::{Context, Poll, Waker};

/// Runs a future to its end somewhere (a thread pool, GPUI's background executor, a test's manual executor).
pub trait Spawn: Send + Sync {
    fn spawn(&self, future: BoxFuture<()>);
}

/// A spawner with one thread per future, over `futures_lite::future::block_on`. For headless tools and tests of the `Store`; the app
/// uses its UI executor.
pub struct ThreadSpawn;
impl Spawn for ThreadSpawn {
    fn spawn(&self, future: BoxFuture<()>) {
        std::thread::spawn(move || futures_lite::future::block_on(future));
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Default)]
struct CancelHandle {
    cancelled: Arc<AtomicBool>,
    waker: Arc<Mutex<Option<Waker>>>,
}
impl CancelHandle {
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Some(w) = lock(&self.waker).take() {
            w.wake();
        }
    }
}

struct Running {
    id: u64,
    label: &'static str,
    tags: Vec<CancelId>,
    handle: CancelHandle,
}

#[derive(Default)]
struct ThrottleSlot {
    window_end: Option<std::time::Duration>,
    token: u64,
}

#[derive(Default)]
struct EngineInner {
    running: Mutex<Vec<Running>>,
    throttles: Mutex<HashMap<CancelId, ThrottleSlot>>,
    next: AtomicU64,
}

/// Starts the tasks of effects and keeps the list of those running.
pub struct Engine<A> {
    deps: Deps,
    sender: Sender<A>,
    inner: Arc<EngineInner>,
}

impl<A> Clone for Engine<A> {
    fn clone(&self) -> Self {
        Engine {
            deps: self.deps.clone(),
            sender: self.sender.clone(),
            inner: self.inner.clone(),
        }
    }
}

/// A future that ends when cancelled, and takes its entry out of the running list when dropped.
struct Guarded {
    inner: BoxFuture<()>,
    handle: CancelHandle,
    engine: Arc<EngineInner>,
    id: u64,
    _pending: Option<PendingGuard>,
}
impl Future for Guarded {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        *lock(&self.handle.waker) = Some(cx.waker().clone());
        if self.handle.cancelled.load(Ordering::SeqCst) {
            return Poll::Ready(());
        }
        self.inner.as_mut().poll(cx)
    }
}
impl Drop for Guarded {
    fn drop(&mut self) {
        lock(&self.engine.running).retain(|r| r.id != self.id);
    }
}

impl<A: Send + 'static> Engine<A> {
    /// `sender` is where actions of effects go (the store's `send`).
    pub fn new(deps: Deps, sender: Sender<A>) -> Self {
        Engine {
            deps,
            sender,
            inner: Arc::new(EngineInner::default()),
        }
    }

    pub fn deps(&self) -> &Deps {
        &self.deps
    }

    /// Starts the effect: tasks are handed to `spawn`, cancellations take effect at once.
    pub fn start(&self, effect: Effect<A>, spawn: &mut dyn FnMut(BoxFuture<()>)) {
        let mut steps = Vec::new();
        effect.flatten(&mut steps);
        for step in steps {
            match step {
                Step::Cancel(id) => self.cancel(&id),
                Step::Start(task) => self.start_task(task, spawn),
            }
        }
    }

    fn start_task(&self, task: Task<A>, spawn: &mut dyn FnMut(BoxFuture<()>)) {
        let Task {
            label,
            run,
            kind,
            cancel_id,
            cancel_in_flight,
            tags,
            throttle,
        } = task;
        if cancel_in_flight {
            if let Some(id) = &cancel_id {
                self.cancel(id);
            }
        }
        let mut run = run;
        if let (Some((interval, latest)), Some(id)) = (throttle, cancel_id.clone()) {
            run = self.throttled(run, id, interval, latest);
        }
        let handle = CancelHandle::default();
        let id = self.inner.next.fetch_add(1, Ordering::SeqCst);
        lock(&self.inner.running).push(Running {
            id,
            label,
            tags,
            handle: handle.clone(),
        });
        let future = run(self.deps.clone(), self.sender.clone());
        let pending = (kind == TaskKind::Run).then(PendingGuard::new);
        spawn(Box::pin(Guarded {
            inner: future,
            handle,
            engine: self.inner.clone(),
            id,
            _pending: pending,
        }));
    }

    #[allow(clippy::type_complexity)]
    fn throttled(
        &self,
        run: Box<dyn FnOnce(Deps, Sender<A>) -> BoxFuture<()> + Send>,
        id: CancelId,
        interval: std::time::Duration,
        latest: bool,
    ) -> Box<dyn FnOnce(Deps, Sender<A>) -> BoxFuture<()> + Send> {
        let inner = self.inner.clone();
        Box::new(move |deps, send| {
            Box::pin(async move {
                let now = deps.clock.now();
                let (token, wait) = {
                    let mut g = lock(&inner.throttles);
                    let slot = g.entry(id.clone()).or_default();
                    slot.token += 1;
                    match slot.window_end {
                        Some(end) if now < end => {
                            if !latest {
                                return;
                            }
                            (slot.token, Some(end - now))
                        }
                        _ => {
                            slot.window_end = Some(now + interval);
                            (slot.token, None)
                        }
                    }
                };
                if let Some(wait) = wait {
                    deps.clock.sleep(wait).await;
                    let mut g = lock(&inner.throttles);
                    let slot = g.entry(id.clone()).or_default();
                    if slot.token != token {
                        return;
                    }
                    slot.window_end = Some(deps.clock.now() + interval);
                }
                run(deps, send).await
            })
        })
    }

    /// Cancels the running tasks that carry `id`.
    pub fn cancel(&self, id: &CancelId) {
        let handles: Vec<CancelHandle> = lock(&self.inner.running)
            .iter()
            .filter(|r| r.tags.contains(id))
            .map(|r| r.handle.clone())
            .collect();
        for h in handles {
            h.cancel();
        }
    }

    /// Cancels everything running.
    pub fn cancel_all(&self) {
        let handles: Vec<CancelHandle> = lock(&self.inner.running)
            .iter()
            .map(|r| r.handle.clone())
            .collect();
        for h in handles {
            h.cancel();
        }
    }

    /// The labels of the tasks running now.
    pub fn in_flight(&self) -> Vec<&'static str> {
        lock(&self.inner.running).iter().map(|r| r.label).collect()
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Store
// ---------------------------------------------------------------------------------------------------------------------------------

type StoreObserver = Arc<dyn Fn() + Send + Sync>;
type DynReduce<S, A> = Box<dyn Fn(&mut S, A) -> Effect<A> + Send + Sync>;

struct Queue<A> {
    items: VecDeque<A>,
    draining: bool,
}

struct StoreCore<S, A> {
    state: Mutex<S>,
    reduce: DynReduce<S, A>,
    queue: Mutex<Queue<A>>,
    engine: Engine<A>,
    spawner: Arc<dyn Spawn>,
    observers: Mutex<Vec<(u64, StoreObserver)>>,
    next_observer: AtomicU64,
}

/// The state, the reducer and the running effects of one feature (or of the whole app). Cheap to clone; every clone is the same store.
pub struct Store<S, A> {
    core: Arc<StoreCore<S, A>>,
}

impl<S, A> Clone for Store<S, A> {
    fn clone(&self) -> Self {
        Store {
            core: self.core.clone(),
        }
    }
}

/// Dropping it stops the notifications of one [`Store::subscribe`].
pub struct Subscription(Box<dyn FnOnce() + Send>);
impl Drop for Subscription {
    fn drop(&mut self) {
        let f = std::mem::replace(&mut self.0, Box::new(|| {}));
        f();
    }
}

impl<S: Send + 'static, A: Send + 'static> Store<S, A> {
    /// A store over a composed reducer. Effects run on `spawner`.
    pub fn new<R>(state: S, reducer: R, deps: Deps, spawner: Arc<dyn Spawn>) -> Self
    where
        R: Reducer<State = S, Action = A>,
    {
        Self::from_fn(state, move |s, a| reducer.reduce(s, a), deps, spawner)
    }

    /// A store over a plain function `fn(&mut State, Action) -> Vec<Effect>` (or `-> Effect`), the shape page reducers have.
    pub fn from_fn<R>(
        state: S,
        reduce: impl Fn(&mut S, A) -> R + Send + Sync + 'static,
        deps: Deps,
        spawner: Arc<dyn Spawn>,
    ) -> Self
    where
        R: Into<Effect<A>>,
    {
        let core = Arc::new_cyclic(|weak: &Weak<StoreCore<S, A>>| {
            let weak = weak.clone();
            let sender = Sender::new(move |action: A| {
                if let Some(core) = weak.upgrade() {
                    Store { core }.send(action);
                }
            });
            StoreCore {
                state: Mutex::new(state),
                reduce: Box::new(move |s, a| reduce(s, a).into()),
                queue: Mutex::new(Queue {
                    items: VecDeque::new(),
                    draining: false,
                }),
                engine: Engine::new(deps, sender),
                spawner,
                observers: Mutex::new(Vec::new()),
                next_observer: AtomicU64::new(0),
            }
        });
        Store { core }
    }

    /// Sends an action: the reducer runs now (or right after the action being reduced, when called from an observer or an effect on
    /// the same thread), then its effects start.
    pub fn send(&self, action: A) {
        {
            let mut q = lock(&self.core.queue);
            q.items.push_back(action);
            if q.draining {
                return;
            }
            q.draining = true;
        }
        loop {
            let next = {
                let mut q = lock(&self.core.queue);
                match q.items.pop_front() {
                    Some(a) => a,
                    None => {
                        q.draining = false;
                        break;
                    }
                }
            };
            let effect = {
                let mut state = lock(&self.core.state);
                (self.core.reduce)(&mut state, next)
            };
            let spawner = self.core.spawner.clone();
            self.core.engine.start(effect, &mut |f| spawner.spawn(f));
            self.notify();
        }
    }

    fn notify(&self) {
        let observers: Vec<_> = lock(&self.core.observers)
            .iter()
            .map(|(_, f)| f.clone())
            .collect();
        for f in observers {
            f();
        }
    }

    /// Reads the state.
    pub fn with_state<R>(&self, f: impl FnOnce(&S) -> R) -> R {
        f(&lock(&self.core.state))
    }

    /// A copy of the state.
    pub fn state(&self) -> S
    where
        S: Clone,
    {
        self.with_state(S::clone)
    }

    /// Calls `f` (on whichever thread reduced the action) after every action; a view uses it to redraw.
    pub fn subscribe(&self, f: impl Fn() + Send + Sync + 'static) -> Subscription {
        let id = self.core.next_observer.fetch_add(1, Ordering::SeqCst);
        lock(&self.core.observers).push((id, Arc::new(f)));
        let weak = Arc::downgrade(&self.core);
        Subscription(Box::new(move || {
            if let Some(core) = weak.upgrade() {
                lock(&core.observers).retain(|(i, _)| *i != id);
            }
        }))
    }

    /// The labels of the effects running now.
    pub fn in_flight(&self) -> Vec<&'static str> {
        self.core.engine.in_flight()
    }

    /// Stops every running effect (the page went away).
    pub fn cancel_all(&self) {
        self.core.engine.cancel_all();
    }

    pub fn deps(&self) -> &Deps {
        self.core.engine.deps()
    }
}
