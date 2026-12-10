//! Shared state (TCA `@Shared`): one value read and written by several features and by the shell, observed by the store.
//!
//! ```ignore
//! pub struct ContainersState { pub target: Shared<Option<TargetId>>, .. }   // the shell's own `Shared` is cloned in
//! state.target.get();                          // read
//! state.target.set(Some(id));                  // write: every holder sees it at once
//! Effect::observe_shared("target changed", &state.target, Action::TargetChanged)   // react to a change made elsewhere
//! ```
//!
//! A clone of a `Shared` is another handle to the same value. `PartialEq` compares the values, so a state with shared fields works
//! in `TcaStore`: the store snapshots shared fields by value, `store.send(a, |s| s.target.set(x))` asserts them like any field.

use crate::deps::lock;
use crate::effect::Effect;
use async_channel::Receiver;
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

type DetachMap = HashMap<usize, Box<dyn Any>>;

thread_local! {
    /// While a snapshot is taken: the copies made so far, by the address of the original (handles to one value stay one value).
    static DETACH: RefCell<Option<DetachMap>> = const { RefCell::new(None) };
}

/// Runs `f` with `Shared::clone` making an independent copy (the test store's snapshot of the expected state).
pub(crate) fn with_detached_clones<R>(f: impl FnOnce() -> R) -> R {
    let old = DETACH.with(|d| d.replace(Some(HashMap::new())));
    let r = f();
    DETACH.with(|d| *d.borrow_mut() = old);
    r
}

/// Returns false to be dropped from the list.
type Observer<T> = Arc<dyn Fn(&T) -> bool + Send + Sync>;

struct Inner<T> {
    value: Mutex<T>,
    observers: Mutex<Vec<(u64, Observer<T>)>>,
    next: AtomicU64,
}

/// A value several features share. See the module docs.
pub struct Shared<T>(Arc<Inner<T>>);

impl<T> Shared<T> {
    pub fn new(value: T) -> Self {
        Shared(Arc::new(Inner {
            value: Mutex::new(value),
            observers: Mutex::new(Vec::new()),
            next: AtomicU64::new(0),
        }))
    }

    /// A copy of the value.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        lock(&self.0.value).clone()
    }

    /// Reads the value without copying it. Do not call `set` inside `f`.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&lock(&self.0.value))
    }

    /// Replaces the value and tells the observers.
    pub fn set(&self, value: T) {
        *lock(&self.0.value) = value;
        self.notify();
    }

    /// Changes the value in place and tells the observers.
    pub fn update<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        let r = f(&mut lock(&self.0.value));
        self.notify();
        r
    }

    fn notify(&self) {
        let observers: Vec<Observer<T>> = lock(&self.0.observers)
            .iter()
            .map(|(_, o)| o.clone())
            .collect();
        if observers.is_empty() {
            return;
        }
        let guard = lock(&self.0.value);
        let gone: Vec<usize> = observers
            .iter()
            .enumerate()
            .filter(|(_, o)| !o(&guard))
            .map(|(i, _)| i)
            .collect();
        drop(guard);
        if !gone.is_empty() {
            let mut list = lock(&self.0.observers);
            let mut i = 0;
            list.retain(|_| {
                let drop_it = gone.contains(&i);
                i += 1;
                !drop_it
            });
        }
    }

    /// Calls `f` with the new value after every write, until the subscription is dropped.
    pub fn subscribe(&self, f: impl Fn(&T) + Send + Sync + 'static) -> SharedSubscription<T>
    where
        T: 'static,
    {
        let id = self.add_observer(Arc::new(move |v| {
            f(v);
            true
        }));
        SharedSubscription {
            shared: self.0.clone(),
            id,
        }
    }

    fn add_observer(&self, o: Observer<T>) -> u64 {
        let id = self.0.next.fetch_add(1, Ordering::SeqCst);
        lock(&self.0.observers).push((id, o));
        id
    }

    /// The new value after every write from now on; dropping the receiver unsubscribes. For `Effect::observe_shared`.
    pub fn changes(&self) -> Receiver<T>
    where
        T: Clone + Send + Sync + 'static,
    {
        let (tx, rx) = async_channel::unbounded();
        // Dropped from the list on the first write after the receiver is gone.
        self.add_observer(Arc::new(move |v| tx.try_send(v.clone()).is_ok()));
        rx
    }

    /// Whether both are handles to the same value.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Dropping it stops the calls of one [`Shared::subscribe`].
pub struct SharedSubscription<T> {
    shared: Arc<Inner<T>>,
    id: u64,
}
impl<T> Drop for SharedSubscription<T> {
    fn drop(&mut self) {
        lock(&self.shared.observers).retain(|(i, _)| *i != self.id);
    }
}

impl<T: Clone + 'static> Clone for Shared<T> {
    fn clone(&self) -> Self {
        let key = Arc::as_ptr(&self.0) as usize;
        let detached = DETACH.with(|d| {
            let mut d = d.borrow_mut();
            let map = d.as_mut()?;
            let copy = map
                .entry(key)
                .or_insert_with(|| Box::new(Shared::new(self.get())))
                .downcast_ref::<Shared<T>>()
                .map(|c| Shared(c.0.clone()));
            Some(copy.expect("a Shared copy of another type"))
        });
        detached.unwrap_or_else(|| Shared(self.0.clone()))
    }
}
impl<T: Default> Default for Shared<T> {
    fn default() -> Self {
        Shared::new(T::default())
    }
}
impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        if self.ptr_eq(other) {
            return true;
        }
        let a = lock(&self.0.value);
        let b = lock(&other.0.value);
        *a == *b
    }
}
impl<T: fmt::Debug> fmt::Debug for Shared<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Shared({:?})", *lock(&self.0.value))
    }
}

impl<A: Send + 'static> Effect<A> {
    /// Sends `f(value)` every time `shared` is written, until cancelled (the `for await value in $shared.publisher` of a TCA effect).
    /// Make it `.cancellable(id, true)` and cancel it when the page goes away.
    pub fn observe_shared<T: Clone + Send + Sync + 'static>(
        label: &'static str,
        shared: &Shared<T>,
        f: impl Fn(T) -> A + Send + Sync + 'static,
    ) -> Self {
        Effect::forward_map(label, shared.changes(), f)
    }

    /// Follows a `Receiver<T>`, sending `f(item)` for each.
    pub fn forward_map<T: Send + 'static>(
        label: &'static str,
        rx: Receiver<T>,
        f: impl Fn(T) -> A + Send + Sync + 'static,
    ) -> Self {
        Effect::run_with(label, move |_deps, send| async move {
            while let Ok(item) = rx.recv().await {
                send.send(f(item));
            }
        })
    }
}
