// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Carries out the effects of `desk_state` against the client traits. Any page uses it from its own view:
//!
//! ```ignore
//! struct ContainersView { state: State, runner: EffectRunner<Action>, .. }
//! fn dispatch(&mut self, action: Action, cx: &mut Context<Self>) {
//!     let effects = reduce(&mut self.state, action);
//!     self.runner.run(effects, cx, |this, action, cx| this.dispatch(action, cx));
//!     cx.notify();
//! }
//! ```
//!
//! `Effect::Run` runs once on the background executor and its actions come back to the view; `Effect::Stream` keeps a task per key
//! that forwards every item until the stream closes or a `Cancel` with the same key (or the view) drops it.

use async_channel::Receiver;
use desk_model::DeskClients;
use desk_state::Effect;
use gpui::{AppContext as _, Context, Task};
use std::{
    collections::HashMap,
    marker::PhantomData,
    sync::atomic::{AtomicUsize, Ordering},
};

static PENDING: AtomicUsize = AtomicUsize::new(0);

/// How many effects are running right now (the picture tool waits for zero before it draws).
pub fn pending() -> usize {
    PENDING.load(Ordering::SeqCst)
}

/// Counts one effect while it lives, also when its task is dropped.
struct Busy;
impl Busy {
    fn new() -> Self {
        PENDING.fetch_add(1, Ordering::SeqCst);
        Busy
    }
}
impl Drop for Busy {
    fn drop(&mut self) {
        PENDING.fetch_sub(1, Ordering::SeqCst);
    }
}

pub struct EffectRunner<A> {
    clients: DeskClients,
    streams: HashMap<&'static str, Task<()>>,
    // Tasks of `Effect::Run` are detached; a view that goes away simply drops the weak handle and the answer is lost.
    _action: PhantomData<fn() -> A>,
}

impl<A: Send + 'static> EffectRunner<A> {
    pub fn new(clients: DeskClients) -> Self {
        Self {
            clients,
            streams: HashMap::new(),
            _action: PhantomData,
        }
    }

    /// Carries out `effects`; every action that comes back goes to `deliver` on the view's thread.
    pub fn run<V: 'static>(
        &mut self,
        effects: Vec<Effect<A>>,
        cx: &mut Context<V>,
        deliver: impl Fn(&mut V, A, &mut Context<V>) + Clone + 'static,
    ) {
        for effect in effects {
            let clients = self.clients.clone();
            let deliver = deliver.clone();
            match effect {
                Effect::Run { run, .. } => {
                    let busy = Busy::new();
                    cx.spawn(async move |this, cx| {
                        let actions = cx.background_spawn(run(clients)).await;
                        for action in actions {
                            if this.update(cx, |v, cx| deliver(v, action, cx)).is_err() {
                                break;
                            }
                        }
                        drop(busy);
                    })
                    .detach();
                }
                Effect::Stream { key, open } => {
                    let task = cx.spawn(async move |this, cx| {
                        // Only the opening counts as pending: a followed stream goes on for ever.
                        let busy = Busy::new();
                        let rx: Receiver<A> = cx.background_spawn(open(clients)).await;
                        drop(busy);
                        while let Ok(action) = rx.recv().await {
                            if this.update(cx, |v, cx| deliver(v, action, cx)).is_err() {
                                break;
                            }
                        }
                    });
                    // A second stream with the same key replaces (and so stops) the first.
                    self.streams.insert(key, task);
                }
                Effect::Cancel { key } => {
                    self.streams.remove(key);
                }
            }
        }
    }
}
