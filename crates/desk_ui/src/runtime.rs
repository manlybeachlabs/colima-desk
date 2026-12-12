// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Carries out the effects of `desk_state` for a GPUI view. Any page uses it from its own view:
//!
//! ```ignore
//! struct ContainersView { state: State, runner: EffectRunner<Action>, .. }
//! fn dispatch(&mut self, action: Action, cx: &mut Context<Self>) {
//!     let effects = reduce(&mut self.state, action);          // Vec<Effect<Action>> or Effect<Action>
//!     self.runner.run(effects, cx, |this, action, cx| this.dispatch(action, cx));
//!     cx.notify();
//! }
//! ```
//!
//! The runner is a thin bridge over `desk_state::Engine` (cancellation ids, `cancel_in_flight`, debounce and throttle live there, the
//! same as in `Store` and the test store): tasks run on GPUI's background executor, and every action they send comes back to the view
//! on the view's own thread, in order. A view that goes away drops its pump, so late answers are lost, never delivered to a dead view.
//! A runner stops every effect it runs when it is dropped (`Drop`), so a page that goes away takes its streams, polls and timers with it.
//! It also gives its effects the window's host (`deps.host`): a copy or an open-link request goes to the view's own thread, where the
//! clipboard and the browser are.
//! For a state that the whole app shares, use `desk_state::Store` and subscribe a view to it with [`GpuiSpawn`].

use async_channel::Receiver;
use desk_model::DeskClients;
use desk_state::effect::{pending as state_pending, PendingGuard};
use desk_state::store::Spawn;
use desk_state::{Dep, Deps, Effect, Engine, FnHost, HostRequest, Sender};
use gpui::{AppContext as _, BackgroundExecutor, Context, Task};
use std::marker::PhantomData;
use std::sync::Arc;

/// How many effects are running right now, plus actions sent and not yet delivered (the picture tool waits for zero before it draws).
pub fn pending() -> usize {
    state_pending()
}

/// Runs the futures of a `desk_state::Store` on GPUI's background executor: `Store::new(state, reducer, deps, Arc::new(GpuiSpawn::new(cx)))`.
pub struct GpuiSpawn(BackgroundExecutor);

impl GpuiSpawn {
    pub fn new(cx: &gpui::App) -> Self {
        GpuiSpawn(cx.background_executor().clone())
    }
}

impl Spawn for GpuiSpawn {
    fn spawn(&self, future: desk_state::effect::BoxFuture<()>) {
        self.0.spawn(future).detach();
    }
}

pub struct EffectRunner<A: Send + 'static> {
    engine: Engine<A>,
    incoming: Receiver<(A, PendingGuard)>,
    /// The task that hands actions to the view; dropped with the runner.
    pump: Option<Task<()>>,
    /// What effects asked of the desktop (`deps.host`), waiting for the view's thread.
    host_incoming: Receiver<HostRequest>,
    host_pump: Option<Task<()>>,
    _action: PhantomData<fn() -> A>,
}

impl<A: Send + 'static> EffectRunner<A> {
    pub fn new(clients: DeskClients) -> Self {
        Self::with_deps(Deps::live(clients))
    }

    /// For a page: the live dependencies over the page's clients, with the shell's navigator, so that a jump to another page asked by one
    /// of its effects (`deps.navigator.open(..)`) reaches the shell. A page whose effects never navigate may use [`EffectRunner::new`].
    pub fn for_page(env: &crate::PageEnv) -> Self {
        Self::with_deps(Deps::live(env.clients.clone()).with_navigator(env.toolbar.navigator()))
    }

    /// With explicit dependencies (a clock, a navigator shared with the shell, a date).
    pub fn with_deps(mut deps: Deps) -> Self {
        let (host_tx, host_incoming) = async_channel::unbounded::<HostRequest>();
        deps.host = Dep::set(
            "host",
            Arc::new(FnHost::new(move |request| {
                let _ = host_tx.try_send(request);
            })),
        );
        let (tx, incoming) = async_channel::unbounded::<(A, PendingGuard)>();
        let sender = Sender::new(move |action: A| {
            let _ = tx.try_send((action, PendingGuard::new()));
        });
        Self {
            engine: Engine::new(deps, sender),
            incoming,
            pump: None,
            host_incoming,
            host_pump: None,
            _action: PhantomData,
        }
    }

    /// The dependencies effects get (the shell shares its navigator through them).
    pub fn deps(&self) -> &Deps {
        self.engine.deps()
    }

    /// Carries out `effects`; every action that comes back goes to `deliver` on the view's thread.
    pub fn run<V: 'static>(
        &mut self,
        effects: Vec<Effect<A>>,
        cx: &mut Context<V>,
        deliver: impl Fn(&mut V, A, &mut Context<V>) + Clone + 'static,
    ) {
        self.run_effect(Effect::merge(effects), cx, deliver)
    }

    /// Like [`EffectRunner::run`] for a reducer that returns one `Effect`.
    pub fn run_effect<V: 'static>(
        &mut self,
        effect: Effect<A>,
        cx: &mut Context<V>,
        deliver: impl Fn(&mut V, A, &mut Context<V>) + Clone + 'static,
    ) {
        if self.pump.is_none() {
            let incoming = self.incoming.clone();
            self.pump = Some(cx.spawn(async move |this, cx| {
                while let Ok((action, guard)) = incoming.recv().await {
                    let alive = this.update(cx, |v, cx| deliver(v, action, cx)).is_ok();
                    drop(guard);
                    if !alive {
                        break;
                    }
                }
            }));
        }
        if self.host_pump.is_none() {
            let incoming = self.host_incoming.clone();
            self.host_pump = Some(cx.spawn(async move |this, cx| {
                while let Ok(request) = incoming.recv().await {
                    let alive = this
                        .update(cx, |_, cx| match request {
                            HostRequest::Copy(text) => {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text))
                            }
                            HostRequest::OpenUrl(url) => crate::launch::open_link(cx, &url),
                            // Help > Show Logs: the app's log folder in the file manager.
                            HostRequest::ShowLogs => crate::applog::reveal(cx),
                            // What an install step asks of the desktop (a terminal for a password).
                            HostRequest::Install(request) => {
                                crate::install::run_effect(request, cx);
                            }
                            // The desktop's save prompt, in Downloads; the answer goes back to the effect that asked.
                            HostRequest::PickSavePath {
                                suggested_name,
                                reply,
                            } => {
                                let dir =
                                    std::env::home_dir().unwrap_or_default().join("Downloads");
                                let wait = cx.prompt_for_new_path(&dir, Some(&suggested_name));
                                cx.spawn(async move |_this, _cx| {
                                    reply.send(wait.await.ok().and_then(|r| r.ok()).flatten());
                                })
                                .detach();
                            }
                        })
                        .is_ok();
                    if !alive {
                        break;
                    }
                }
            }));
        }
        self.engine.start(effect, &mut |future| {
            cx.background_spawn(future).detach();
        });
    }

    /// Stops every running effect (the page went away).
    pub fn cancel_all(&self) {
        self.engine.cancel_all();
    }
}

impl<A: Send + 'static> Drop for EffectRunner<A> {
    /// The owner (a page's view) is gone: nothing it started may go on (an engine stream, a poll, a timer).
    fn drop(&mut self) {
        self.engine.cancel_all();
    }
}
