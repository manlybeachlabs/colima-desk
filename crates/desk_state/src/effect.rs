//! Effects: what a reducer asks the app to do. Rust twin of TCA's `Effect` (`.run`, `.send`, `.merge`, `.cancel`, `.cancellable`,
//! `.debounce`, `.throttle`, `.map`). A reducer returns one and never runs it; the store runs it (see [`crate::store`]).
//!
//! An effect is made of closures, as in TCA (`Effect.run { send in ... }`): the closure takes the [`Deps`] (clients, clock, date, uuid,
//! navigator) and a [`Sender`] to send actions back. Nothing in a closure may touch the world except through `Deps`.
//!
//! ```ignore
//! Effect::run_with("load containers", move |deps, send| async move {
//!     send.send(Action::Loaded(deps.clients.containers.list(&target).await));
//! })
//! .cancellable(CancelID::Load, true)
//! ```
//!
//! The older constructors ([`Effect::run`] over `DeskClients`, [`Effect::run_one`], [`Effect::stream`], [`Effect::cancel`]) keep working.

use crate::deps::Deps;
use async_channel::Receiver;
use desk_model::DeskClients;
use std::any::Any;
use std::fmt;
use std::future::Future;
use std::hash::{Hash, Hasher};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// A boxed future that can run on any executor.
pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

// ---------------------------------------------------------------------------------------------------------------------------------
// Cancellation ids
// ---------------------------------------------------------------------------------------------------------------------------------

trait DynId: Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn eq_dyn(&self, other: &dyn DynId) -> bool;
    fn hash_dyn(&self, state: &mut dyn Hasher);
    fn debug_dyn(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result;
}

impl<T: Hash + Eq + fmt::Debug + Send + Sync + 'static> DynId for T {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn eq_dyn(&self, other: &dyn DynId) -> bool {
        other
            .as_any()
            .downcast_ref::<T>()
            .is_some_and(|o| o == self)
    }
    fn hash_dyn(&self, mut state: &mut dyn Hasher) {
        std::any::TypeId::of::<T>().hash(&mut state);
        self.hash(&mut state);
    }
    fn debug_dyn(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// A typed cancellation id (TCA `CancelID`): any `Hash + Eq + Debug` value; two ids are equal when they have the same type and value.
/// Usually a small private enum per feature: `enum CancelID { Load, Events }`.
#[derive(Clone)]
pub struct CancelId(Arc<dyn DynId>);

impl CancelId {
    pub fn new<T: Hash + Eq + fmt::Debug + Send + Sync + 'static>(id: T) -> Self {
        CancelId(Arc::new(id))
    }
}
impl PartialEq for CancelId {
    fn eq(&self, other: &Self) -> bool {
        self.0.eq_dyn(&*other.0)
    }
}
impl Eq for CancelId {}
impl Hash for CancelId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash_dyn(state)
    }
}
impl fmt::Debug for CancelId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.debug_dyn(f)
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Sender and the pending count
// ---------------------------------------------------------------------------------------------------------------------------------

/// How a running effect sends actions back to the store (TCA's `send` in `.run { send in }`). Cheap to clone; callable from any thread.
pub struct Sender<A>(Arc<dyn Fn(A) + Send + Sync>);

impl<A> Clone for Sender<A> {
    fn clone(&self) -> Self {
        Sender(self.0.clone())
    }
}

impl<A> Sender<A> {
    pub fn new(f: impl Fn(A) + Send + Sync + 'static) -> Self {
        Sender(Arc::new(f))
    }
    pub fn send(&self, action: A) {
        (self.0)(action)
    }
}

static PENDING: AtomicUsize = AtomicUsize::new(0);

/// How many effects are running or have an action not yet delivered (the picture tool waits for zero before it draws). A followed
/// stream counts only until it is open.
pub fn pending() -> usize {
    PENDING.load(Ordering::SeqCst)
}

/// Counts one unit of pending work while it lives, also when its task is dropped.
pub struct PendingGuard(());
impl PendingGuard {
    pub fn new() -> Self {
        PENDING.fetch_add(1, Ordering::SeqCst);
        PendingGuard(())
    }
}
impl Default for PendingGuard {
    fn default() -> Self {
        Self::new()
    }
}
impl Drop for PendingGuard {
    fn drop(&mut self) {
        PENDING.fetch_sub(1, Ordering::SeqCst);
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Effect
// ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TaskKind {
    Run,
    /// A followed stream: not counted as pending once open.
    Stream,
}

type RunFn<A> = Box<dyn FnOnce(Deps, Sender<A>) -> BoxFuture<()> + Send>;

/// One unit of async work inside an [`Effect`].
pub struct Task<A> {
    pub(crate) label: &'static str,
    pub(crate) run: RunFn<A>,
    pub(crate) kind: TaskKind,
    /// The id of `.cancellable`: a new task with `cancel_in_flight` cancels the running ones that carry it.
    pub(crate) cancel_id: Option<CancelId>,
    pub(crate) cancel_in_flight: bool,
    /// Every id that `Effect::cancel` may name for this task (the user's own and the hidden ones of presentations).
    pub(crate) tags: Vec<CancelId>,
    pub(crate) throttle: Option<(Duration, bool)>,
}

/// What a reducer returns: nothing, several effects, one piece of async work, or a cancellation.
pub enum Effect<A> {
    None,
    Merge(Vec<Effect<A>>),
    /// Calls client traits once; the returned actions go back to the reducer (made by [`Effect::run`]; kept in this shape so code
    /// that matches on it still compiles).
    Run {
        label: &'static str,
        run: Box<dyn FnOnce(DeskClients) -> BoxFuture<Vec<A>> + Send>,
    },
    /// Opens a stream; every item goes back as an action (made by [`Effect::stream`]).
    Stream {
        key: &'static str,
        open: Box<dyn FnOnce(DeskClients) -> BoxFuture<Receiver<A>> + Send>,
    },
    /// Stops the stream opened with this key (the old form of [`Effect::cancel`]).
    Cancel {
        key: &'static str,
    },
    /// The general form (made by [`Effect::run_with`]).
    Do(Task<A>),
    /// Stops what was made cancellable with this id (made by [`Effect::cancel`]).
    CancelId(CancelId),
}

/// An effect with its structure taken apart, in start order.
pub(crate) enum Step<A> {
    Start(Task<A>),
    Cancel(CancelId),
}

#[allow(clippy::derivable_impls)] // a derive would ask `A: Default`
impl<A> Default for Effect<A> {
    fn default() -> Self {
        Effect::None
    }
}

impl<A> From<Vec<Effect<A>>> for Effect<A> {
    fn from(effects: Vec<Effect<A>>) -> Self {
        Effect::Merge(effects)
    }
}

impl<A: Send + 'static> Effect<A> {
    /// No effect (TCA `.none`).
    pub fn none() -> Self {
        Effect::None
    }

    /// Several effects that run at once (TCA `.merge`).
    pub fn merge(effects: impl IntoIterator<Item = Effect<A>>) -> Self {
        Effect::Merge(effects.into_iter().collect())
    }

    /// Sends an action back to the store (TCA `.send`). In a test the action is queued: `store.receive` it.
    pub fn send(action: A) -> Self {
        Self::run_with("send", move |_deps, send| async move { send.send(action) })
    }

    /// The general form (TCA `.run { send in ... }`): any number of actions, any time, through `send`.
    pub fn run_with<F, Fut>(label: &'static str, f: F) -> Self
    where
        F: FnOnce(Deps, Sender<A>) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        Effect::Do(Task {
            label,
            run: Box::new(move |deps, send| Box::pin(f(deps, send))),
            kind: TaskKind::Run,
            cancel_id: None,
            cancel_in_flight: false,
            tags: vec![],
            throttle: None,
        })
    }

    /// An effect that sends nothing back (TCA's `.run` without a `send`).
    pub fn fire_and_forget<F, Fut>(label: &'static str, f: F) -> Self
    where
        F: FnOnce(Deps) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        Self::run_with(label, move |deps, _send| f(deps))
    }

    /// Calls client traits once; the returned actions go back to the reducer (usually one: the result or the error).
    /// `Effect::run("stop container", |c| async move { ... vec![Action::Stopped(..)] })`
    pub fn run<F, Fut>(label: &'static str, f: F) -> Self
    where
        F: FnOnce(DeskClients) -> Fut + Send + 'static,
        Fut: Future<Output = Vec<A>> + Send + 'static,
    {
        Effect::Run {
            label,
            run: Box::new(move |clients| Box::pin(f(clients))),
        }
    }

    /// Like [`Effect::run`] for the common case of one action back.
    pub fn run_one<F, Fut>(label: &'static str, f: F) -> Self
    where
        F: FnOnce(DeskClients) -> Fut + Send + 'static,
        Fut: Future<Output = A> + Send + 'static,
    {
        Self::run(label, move |clients| async move { vec![f(clients).await] })
    }

    /// Opens a stream (logs, stats, pull progress); every item goes back to the reducer as an action until the stream closes.
    /// It is cancellable by `key` (a second stream with the same key replaces the first; [`Effect::cancel`]`(key)` stops it).
    /// For new code prefer `run_with` with `.cancellable(id, true)`.
    pub fn stream<F, Fut>(key: &'static str, f: F) -> Self
    where
        F: FnOnce(DeskClients) -> Fut + Send + 'static,
        Fut: Future<Output = Receiver<A>> + Send + 'static,
    {
        Effect::Stream {
            key,
            open: Box::new(move |clients| Box::pin(f(clients))),
        }
    }

    /// Follows a `Receiver` until it closes, sending each item as an action (the Rust `for await` in `.run`).
    pub fn forward(label: &'static str, rx: Receiver<A>) -> Self {
        Self::run_with(label, move |_deps, send| async move {
            while let Ok(action) = rx.recv().await {
                send.send(action);
            }
        })
    }

    /// Marks a task that waits for ever (a listener) as background work: it does not count in [`pending`], so tests and pictures
    /// that wait for the effects to settle are not held by it.
    pub fn background(self) -> Self {
        match self {
            Effect::Do(mut t) => {
                t.kind = TaskKind::Stream;
                Effect::Do(t)
            }
            other => other,
        }
    }

    /// Stops the running effects that were made `.cancellable` with this id (TCA `.cancel(id:)`). Also takes the `&'static str` key of
    /// [`Effect::stream`].
    pub fn cancel<T: Hash + Eq + fmt::Debug + Send + Sync + 'static>(id: T) -> Self {
        Effect::CancelId(CancelId::new(id))
    }

    /// Makes the effect cancellable by `id` (TCA `.cancellable(id:cancelInFlight:)`). With `cancel_in_flight` a new run cancels the one
    /// still running with the same id (the usual way to say "latest wins").
    pub fn cancellable<T: Hash + Eq + fmt::Debug + Send + Sync + 'static>(
        self,
        id: T,
        cancel_in_flight: bool,
    ) -> Self {
        let id = CancelId::new(id);
        self.edit_tasks(&mut |t| {
            t.cancel_id = Some(id.clone());
            t.cancel_in_flight = cancel_in_flight;
            if !t.tags.contains(&id) {
                t.tags.insert(0, id.clone());
            }
        })
    }

    /// Waits `delay` on the clock before running; a newer effect with the same `id` cancels this one while it waits (TCA `.debounce`).
    pub fn debounce<T: Hash + Eq + fmt::Debug + Send + Sync + 'static>(
        self,
        id: T,
        delay: Duration,
    ) -> Self {
        self.edit_tasks(&mut |t| {
            let inner = std::mem::replace(&mut t.run, Box::new(|_, _| Box::pin(async {})));
            t.run = Box::new(move |deps, send| {
                Box::pin(async move {
                    deps.clock.sleep(delay).await;
                    inner(deps, send).await
                })
            });
        })
        .cancellable(id, true)
    }

    /// At most one run per `interval` for effects with this id (TCA `.throttle`). The first runs at once; one that comes inside the
    /// interval is dropped, or with `latest` the newest of them runs when the interval ends.
    pub fn throttle<T: Hash + Eq + fmt::Debug + Send + Sync + 'static>(
        self,
        id: T,
        interval: Duration,
        latest: bool,
    ) -> Self {
        self.edit_tasks(&mut |t| t.throttle = Some((interval, latest)))
            .cancellable(id, false)
    }

    /// Wraps the actions that come back into a parent page's action (a page that embeds another).
    pub fn map<B: Send + 'static>(self, f: impl Fn(A) -> B + Send + Sync + 'static) -> Effect<B> {
        self.map_arc(Arc::new(f))
    }

    pub(crate) fn map_arc<B: Send + 'static>(
        self,
        f: Arc<dyn Fn(A) -> B + Send + Sync>,
    ) -> Effect<B> {
        match self {
            Effect::None => Effect::None,
            Effect::Cancel { key } => Effect::Cancel { key },
            Effect::CancelId(id) => Effect::CancelId(id),
            Effect::Merge(list) => {
                Effect::Merge(list.into_iter().map(|e| e.map_arc(f.clone())).collect())
            }
            Effect::Run { label, run } => Effect::Run {
                label,
                run: Box::new(move |c| {
                    Box::pin(async move { run(c).await.into_iter().map(|a| f(a)).collect() })
                }),
            },
            Effect::Stream { key, open } => Effect::Stream {
                key,
                open: Box::new(move |c| {
                    Box::pin(async move {
                        let inner = open(c).await;
                        let (tx, rx) = async_channel::unbounded();
                        std::thread::spawn(move || {
                            while let Ok(item) = inner.recv_blocking() {
                                if tx.send_blocking(f(item)).is_err() {
                                    break;
                                }
                            }
                        });
                        rx
                    })
                }),
            },
            Effect::Do(t) => {
                let run = t.run;
                Effect::Do(Task {
                    label: t.label,
                    kind: t.kind,
                    cancel_id: t.cancel_id,
                    cancel_in_flight: t.cancel_in_flight,
                    tags: t.tags,
                    throttle: t.throttle,
                    run: Box::new(move |deps, send: Sender<B>| {
                        run(deps, Sender::new(move |a| send.send(f(a))))
                    }),
                })
            }
        }
    }

    /// Adds a hidden cancellation tag to every task (used by presentation and child scopes to cancel child effects).
    pub(crate) fn tagged(self, tag: &CancelId) -> Self {
        self.edit_tasks(&mut |t| t.tags.push(tag.clone()))
    }

    fn edit_tasks(self, f: &mut dyn FnMut(&mut Task<A>)) -> Self {
        match self {
            Effect::Merge(list) => {
                Effect::Merge(list.into_iter().map(|e| e.edit_tasks(f)).collect())
            }
            Effect::None | Effect::Cancel { .. } | Effect::CancelId(_) => self,
            other => {
                let mut t = other.into_task();
                f(&mut t);
                Effect::Do(t)
            }
        }
    }

    /// The task of a `Run`, `Stream` or `Do` effect (a legacy `Run` or `Stream` becomes a task over `deps.clients`).
    fn into_task(self) -> Task<A> {
        match self {
            Effect::Do(t) => t,
            Effect::Run { label, run } => {
                let Effect::Do(t) = Effect::run_with(label, move |deps, send| async move {
                    let clients: DeskClients = (*deps.clients).clone();
                    for action in run(clients).await {
                        send.send(action);
                    }
                }) else {
                    unreachable!()
                };
                t
            }
            Effect::Stream { key, open } => {
                let Effect::Do(mut t) = Effect::run_with(key, move |deps, send| async move {
                    let guard = PendingGuard::new();
                    let clients: DeskClients = (*deps.clients).clone();
                    let rx = open(clients).await;
                    drop(guard);
                    while let Ok(action) = rx.recv().await {
                        send.send(action);
                    }
                }) else {
                    unreachable!()
                };
                t.kind = TaskKind::Stream;
                // A second stream with the same key replaces the first.
                let id = CancelId::new(key);
                t.cancel_id = Some(id.clone());
                t.cancel_in_flight = true;
                t.tags.push(id);
                t
            }
            _ => unreachable!("only Run, Stream and Do have a task"),
        }
    }

    /// A name for logs and test failures.
    pub fn name(&self) -> &'static str {
        match self {
            Effect::None => "none",
            Effect::Merge(_) => "merge",
            Effect::Run { label, .. } => label,
            Effect::Stream { key, .. } => key,
            Effect::Cancel { key } => key,
            Effect::Do(t) => t.label,
            Effect::CancelId(_) => "cancel",
        }
    }

    /// The labels of the tasks inside, in start order.
    pub fn labels(&self) -> Vec<&'static str> {
        match self {
            Effect::None => vec![],
            Effect::Merge(l) => l.iter().flat_map(|e| e.labels()).collect(),
            other => vec![other.name()],
        }
    }

    pub fn is_none(&self) -> bool {
        match self {
            Effect::None => true,
            Effect::Merge(l) => l.iter().all(Effect::is_none),
            _ => false,
        }
    }

    pub(crate) fn flatten(self, out: &mut Vec<Step<A>>) {
        match self {
            Effect::None => {}
            Effect::Merge(l) => l.into_iter().for_each(|e| e.flatten(out)),
            Effect::Cancel { key } => out.push(Step::Cancel(CancelId::new(key))),
            Effect::CancelId(id) => out.push(Step::Cancel(id)),
            other => out.push(Step::Start(other.into_task())),
        }
    }
}
