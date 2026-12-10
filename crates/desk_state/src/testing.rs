//! Test stores.
//!
//! * [`TcaStore`]: the Rust twin of TCA's `TestStore`, **exhaustive by default**. Use it for every new test (see
//!   `docs/state-conventions.md`).
//!
//!   ```ignore
//!   let mut store = TcaStore::new(State::default(), reduce, Deps::test().with_clients(world.clients()));
//!   store.send(Action::StartTapped(id), |s| { s.busy.insert(id, Start); });   // asserts the whole state change
//!   store.receive(Action::Started(Ok(())), |s| { s.busy.clear(); });         // asserts an action an effect sent
//!   store.finish();                                                           // nothing left over
//!   ```
//!
//!   Effects are started when you `send` or `receive`, and run on a manual executor that only this store drives: their actions queue
//!   until you `receive` them. A test fails (with a diff) when a state change differs from the closure's, when an action arrives that
//!   no `receive` handled, or when an effect is still running at the end (`finish`, or drop). `exhaustivity(Exhaustivity::Off)` turns
//!   these off for page-flow tests: unasserted state changes and actions are allowed and `receive` skips actions that are not the one
//!   asked for; read the state with `store.state()`.
//! * [`TestStore`]: the first test helper (run every effect at once, feed the answers back, not exhaustive). Kept so existing tests
//!   compile; `send` is also available as `send_and_run`. Do not use it in new tests.

use crate::compose::{take_issues, Reducer};
use crate::deps::{lock, Deps, TestClock};
use crate::effect::{BoxFuture, CancelId, Sender, Step, TaskKind};
use crate::shared::with_detached_clones;
use crate::store::Engine;
use crate::Effect;
use async_channel::Receiver;
use desk_model::DeskClients;
use futures_lite::future::block_on;
use std::collections::VecDeque;
use std::fmt::Debug;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------------------------------------------------------------
// Manual executor
// ---------------------------------------------------------------------------------------------------------------------------------

struct Flag(AtomicBool);
impl Wake for Flag {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::SeqCst);
    }
    fn wake_by_ref(self: &Arc<Self>) {
        self.0.store(true, Ordering::SeqCst);
    }
}

struct Slot {
    id: u64,
    future: Option<BoxFuture<()>>,
    woken: Arc<Flag>,
    waker: Waker,
}

#[derive(Default)]
struct ExecState {
    next: u64,
    slots: Vec<Slot>,
}

/// Runs futures only when asked, on the calling thread; a future is polled again only after it was woken. Deterministic: no thread
/// decides when an effect runs.
#[derive(Clone, Default)]
pub struct ManualExecutor {
    state: Arc<Mutex<ExecState>>,
}

impl ManualExecutor {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn spawn(&self, future: BoxFuture<()>) {
        let woken = Arc::new(Flag(AtomicBool::new(true)));
        let waker = Waker::from(woken.clone());
        let mut s = lock(&self.state);
        let id = s.next;
        s.next += 1;
        s.slots.push(Slot {
            id,
            future: Some(future),
            woken,
            waker,
        });
    }
    /// Polls every woken future, again and again, until none is woken.
    pub fn run_until_stalled(&self) {
        loop {
            let ready: Vec<u64> = lock(&self.state)
                .slots
                .iter()
                .filter(|s| s.future.is_some() && s.woken.0.load(Ordering::SeqCst))
                .map(|s| s.id)
                .collect();
            if ready.is_empty() {
                break;
            }
            for id in ready {
                let taken = {
                    let mut s = lock(&self.state);
                    s.slots.iter_mut().find(|x| x.id == id).and_then(|slot| {
                        slot.woken.0.store(false, Ordering::SeqCst);
                        slot.future.take().map(|f| (f, slot.waker.clone()))
                    })
                };
                let Some((mut future, waker)) = taken else {
                    continue;
                };
                let done = matches!(
                    future.as_mut().poll(&mut Context::from_waker(&waker)),
                    Poll::Ready(())
                );
                if done {
                    // Drop the future outside the lock (its drop may touch other locks), then the slot.
                    drop(future);
                    lock(&self.state).slots.retain(|x| x.id != id);
                } else if let Some(slot) = lock(&self.state).slots.iter_mut().find(|x| x.id == id) {
                    slot.future = Some(future);
                }
            }
        }
    }
    /// Whether no future is alive.
    pub fn is_idle(&self) -> bool {
        lock(&self.state).slots.is_empty()
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Diff
// ---------------------------------------------------------------------------------------------------------------------------------

/// A line diff of two pretty-printed values: `-` lines are only in `expected`, `+` lines only in `actual`; unchanged lines near a
/// change are shown, the rest folded.
pub fn diff_text(expected: &str, actual: &str) -> String {
    let a: Vec<&str> = expected.lines().collect();
    let b: Vec<&str> = actual.lines().collect();
    if a.len().saturating_mul(b.len()) > 6_000_000 {
        return format!("- expected:\n{expected}\n+ actual:\n{actual}");
    }
    let (n, m) = (a.len(), b.len());
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let mut ops: Vec<(char, &str)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            ops.push((' ', a[i]));
            i += 1;
            j += 1;
        } else if j < m && (i == n || lcs[i][j + 1] >= lcs[i + 1][j]) {
            ops.push(('+', b[j]));
            j += 1;
        } else {
            ops.push(('-', a[i]));
            i += 1;
        }
    }
    const CONTEXT: usize = 2;
    let keep: Vec<bool> = (0..ops.len())
        .map(|k| {
            let lo = k.saturating_sub(CONTEXT);
            let hi = (k + CONTEXT + 1).min(ops.len());
            ops[lo..hi].iter().any(|(c, _)| *c != ' ')
        })
        .collect();
    let mut out = String::new();
    let mut folded = false;
    for (k, (c, line)) in ops.iter().enumerate() {
        if keep[k] {
            folded = false;
            out.push_str(&format!("{c} {line}\n"));
        } else if !folded {
            folded = true;
            out.push_str("  ...\n");
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------------------------
// TcaStore
// ---------------------------------------------------------------------------------------------------------------------------------

/// Whether a [`TcaStore`] insists on asserting everything.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Exhaustivity {
    On,
    Off,
}

type DynReduce<S, A> = Box<dyn Fn(&mut S, A) -> Effect<A>>;

/// The exhaustive test store. See the module docs.
pub struct TcaStore<S, A: Send + 'static> {
    state: S,
    reduce: DynReduce<S, A>,
    engine: Engine<A>,
    exec: ManualExecutor,
    received: Arc<Mutex<VecDeque<A>>>,
    exhaustivity: Exhaustivity,
    timeout: Duration,
    clock: Option<TestClock>,
    finished: bool,
    show: fn(&A) -> String,
}

impl<S, A> TcaStore<S, A>
where
    S: Clone + PartialEq + Debug + 'static,
    A: PartialEq + Debug + Send + 'static,
{
    /// A store over a function `fn(&mut State, Action) -> Vec<Effect>` (or `-> Effect`). `deps` may be `Deps::test()` plus overrides,
    /// or a `DeskClients` (then the live clock, date and ids are used).
    pub fn new<R: Into<Effect<A>>>(
        state: S,
        reduce: impl Fn(&mut S, A) -> R + 'static,
        deps: impl Into<Deps>,
    ) -> Self {
        Self::build(
            state,
            Box::new(move |s, a| reduce(s, a).into()),
            deps.into(),
        )
    }

    /// A store over a composed [`Reducer`].
    pub fn with_reducer<R: Reducer<State = S, Action = A>>(
        state: S,
        reducer: R,
        deps: impl Into<Deps>,
    ) -> Self {
        Self::build(
            state,
            Box::new(move |s, a| reducer.reduce(s, a)),
            deps.into(),
        )
    }

    fn build(state: S, reduce: DynReduce<S, A>, deps: Deps) -> Self {
        let received: Arc<Mutex<VecDeque<A>>> = Arc::default();
        let queue = received.clone();
        let sender = Sender::new(move |a| lock(&queue).push_back(a));
        let clock = deps.try_test_clock();
        TcaStore {
            state,
            reduce,
            engine: Engine::new(deps, sender),
            exec: ManualExecutor::new(),
            received,
            exhaustivity: Exhaustivity::On,
            timeout: Duration::from_millis(1000),
            clock,
            finished: false,
            show: |a| format!("{a:?}"),
        }
    }

    /// Switches exhaustive checking on or off (TCA `store.exhaustivity = .off`).
    pub fn exhaustivity(&mut self, e: Exhaustivity) -> &mut Self {
        self.exhaustivity = e;
        self
    }

    /// How long `receive` and `finish` wait for effects that depend on real threads (default 1 s). Effects on a fake world answer at
    /// once; effects waiting on the test clock never need the wait.
    pub fn timeout(&mut self, d: Duration) -> &mut Self {
        self.timeout = d;
        self
    }

    /// The state now.
    pub fn state(&self) -> &S {
        &self.state
    }

    /// The dependencies the effects get.
    pub fn deps(&self) -> &Deps {
        self.engine.deps()
    }

    /// The labels of the effects running now (a page that went away must leave none of its own here).
    pub fn in_flight(&self) -> Vec<&'static str> {
        self.engine.in_flight()
    }

    fn exhaustive(&self) -> bool {
        self.exhaustivity == Exhaustivity::On
    }

    /// Sends an action. `expected` changes a copy of the state to what it should be after the action; the store compares it with the
    /// real state and fails with a diff when they differ. Pass `|_| {}` when nothing should change.
    pub fn send(&mut self, action: A, expected: impl FnOnce(&mut S)) {
        if self.exhaustive() {
            let waiting = self.pending_received();
            if !waiting.is_empty() {
                self.fail(format!(
                    "TcaStore: sent {action:?} while {} received action(s) were not handled yet:\n{}\nCall `store.receive(..)` for each first, or `store.skip_received()`.",
                    waiting.len(),
                    waiting.join("\n")
                ));
            }
        }
        self.step(action, expected, "sent");
    }

    /// Takes the next action an effect sent and asserts it is `expected_action` and that it changed the state as `expected` says.
    /// Waits (see [`TcaStore::timeout`]) when no effect has sent anything yet.
    pub fn receive(&mut self, expected_action: A, expected: impl FnOnce(&mut S)) {
        let action = match self.exhaustivity {
            Exhaustivity::On => {
                self.wait_for_action();
                lock(&self.received).pop_front()
            }
            // Not exhaustive: other actions may come first (a stream's lines before its end), so wait for the matching one, not the first.
            Exhaustivity::Off => self.wait_for_matching(&expected_action),
        };
        let Some(action) = action else {
            self.fail(format!(
                "TcaStore: expected to receive {expected_action:?}, but no effect sent an action within {:?}. Effects running: {:?}",
                self.timeout,
                self.engine.in_flight()
            ));
        };
        if self.exhaustive() && action != expected_action {
            self.fail(format!(
                "TcaStore: received an action that is not the expected one (- expected, + received):\n{}",
                diff_text(&format!("{expected_action:#?}"), &format!("{action:#?}"))
            ));
        }
        self.step(action, expected, "received");
    }

    /// Like [`TcaStore::receive`] for an action that is not `PartialEq` or only partly known: any action `matches` accepts.
    pub fn receive_where(&mut self, matches: impl Fn(&A) -> bool, expected: impl FnOnce(&mut S)) {
        self.wait_for_action();
        let action = {
            let mut q = lock(&self.received);
            let position = if self.exhaustive() {
                q.front().filter(|a| matches(a)).map(|_| 0)
            } else {
                q.iter().position(&matches)
            };
            position.and_then(|i| {
                // Off: actions before the match are dropped, unprocessed (use `skip_received` to process them).
                q.drain(..i).for_each(drop);
                q.pop_front()
            })
        };
        let Some(action) = action else {
            let next = lock(&self.received).front().map(|a| format!("{a:?}"));
            self.fail(format!(
                "TcaStore: no received action matched the predicate. Next received: {next:?}; effects running: {:?}",
                self.engine.in_flight()
            ));
        };
        self.step(action, expected, "received");
    }

    /// Moves the test clock forward (it must be set with `Deps::with_test_clock`), letting each woken effect run before the next
    /// deadline. Actions the effects send are queued: `receive` them.
    pub fn advance(&mut self, by: Duration) {
        let clock = self
            .clock
            .clone()
            .expect("TcaStore::advance needs `Deps::with_test_clock()`");
        let exec = self.exec.clone();
        clock.advance_with(by, || exec.run_until_stalled());
    }

    /// Waits for running effects to end and fails when there are some left, or actions nobody received.
    pub fn finish(&mut self) {
        let deadline = Instant::now() + self.timeout;
        loop {
            self.exec.run_until_stalled();
            if self.engine.in_flight().is_empty() || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        self.finished = true;
        self.check_nothing_left();
    }

    /// Processes the actions effects have sent so far without asserting them (TCA `skipReceivedActions`). Effects they start run on.
    pub fn skip_received(&mut self) {
        loop {
            self.exec.run_until_stalled();
            let next = lock(&self.received).pop_front();
            match next {
                Some(a) => {
                    let effect = (self.reduce)(&mut self.state, a);
                    self.start(effect);
                }
                None => break,
            }
        }
    }

    /// Cancels every running effect so the store does not complain about them (TCA `skipInFlightEffects`).
    pub fn skip_in_flight(&mut self) {
        self.engine.cancel_all();
        self.exec.run_until_stalled();
    }

    // -- internals ---------------------------------------------------------------------------------------------------------------

    fn step(&mut self, action: A, expected: impl FnOnce(&mut S), what: &str) {
        let name = format!("{action:?}");
        let mut want = with_detached_clones(|| self.state.clone());
        let effect = (self.reduce)(&mut self.state, action);
        expected(&mut want);
        let issues = take_issues();
        if !issues.is_empty() {
            self.fail(format!(
                "TcaStore: the reducer reported a problem while handling {name}:\n  {}",
                issues.join("\n  ")
            ));
        }
        if self.exhaustive() && want != self.state {
            self.fail(format!(
                "TcaStore: the state after the action {what} does not match the expectation.\nAction: {name}\n(- expected, + actual)\n{}",
                diff_text(&format!("{want:#?}"), &format!("{:#?}", self.state))
            ));
        }
        self.start(effect);
    }

    fn start(&mut self, effect: Effect<A>) {
        let exec = self.exec.clone();
        self.engine.start(effect, &mut |f| exec.spawn(f));
        self.exec.run_until_stalled();
    }

    fn wait_for_action(&mut self) {
        let deadline = Instant::now() + self.timeout;
        loop {
            self.exec.run_until_stalled();
            if !lock(&self.received).is_empty() || self.exec.is_idle() || Instant::now() >= deadline
            {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Waits (up to the timeout) until an effect sends `expected`, processing the actions that come before it.
    fn wait_for_matching(&mut self, expected: &A) -> Option<A> {
        let deadline = Instant::now() + self.timeout;
        loop {
            self.exec.run_until_stalled();
            if let Some(found) = self.pop_matching(expected) {
                return Some(found);
            }
            if self.exec.is_idle() || Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn pop_matching(&mut self, expected: &A) -> Option<A> {
        let mut q = lock(&self.received);
        let i = q.iter().position(|a| a == expected)?;
        let dropped: Vec<A> = q.drain(..i).collect();
        let found = q.pop_front();
        drop(q);
        // Actions before the match were skipped: process them (their state changes are real), without asserting.
        for a in dropped {
            let effect = (self.reduce)(&mut self.state, a);
            self.start(effect);
        }
        found
    }

    fn pending_received(&self) -> Vec<String> {
        lock(&self.received)
            .iter()
            .map(|a| format!("  {a:?}"))
            .collect()
    }

    fn check_nothing_left(&mut self) {
        if !self.exhaustive() {
            return;
        }
        let waiting = self.pending_received();
        if !waiting.is_empty() {
            self.fail(format!(
                "TcaStore: {} received action(s) were not handled:\n{}\nCall `store.receive(..)` for each, or `store.skip_received()`.",
                waiting.len(),
                waiting.join("\n")
            ));
        }
        let running = self.engine.in_flight();
        if !running.is_empty() {
            self.fail(format!(
                "TcaStore: {} effect(s) are still running: {running:?}\nLet them end (advance the test clock, `receive` their actions), or call `store.skip_in_flight()`.",
                running.len()
            ));
        }
    }

    fn fail(&mut self, message: String) -> ! {
        self.finished = true;
        panic!("{message}");
    }
}

impl<S, A: Send + 'static> Drop for TcaStore<S, A> {
    fn drop(&mut self) {
        if self.finished || std::thread::panicking() || self.exhaustivity == Exhaustivity::Off {
            return;
        }
        self.exec.run_until_stalled();
        let waiting: Vec<String> = lock(&self.received)
            .iter()
            .map(|a| format!("  {}", (self.show)(a)))
            .collect();
        let running = self.engine.in_flight();
        if !waiting.is_empty() {
            panic!(
                "TcaStore dropped with {} received action(s) not handled:\n{}\nCall `store.receive(..)` for each, or `store.skip_received()`.",
                waiting.len(),
                waiting.join("\n")
            );
        }
        if !running.is_empty() {
            panic!(
                "TcaStore dropped with {} effect(s) still running: {running:?}\nCall `store.finish()`, `store.advance(..)` or `store.skip_in_flight()`.",
                running.len()
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The first helper (kept)
// ---------------------------------------------------------------------------------------------------------------------------------

type Reduce1<S, A> = fn(&mut S, A) -> Vec<Effect<A>>;

/// The first test helper: runs a reducer against client traits (usually `desk_fakes`) and every effect at once; not exhaustive.
/// Kept so existing tests compile. New tests use [`TcaStore`].
///
/// ```ignore
/// let clients = desk_fakes::World::load("busy-20").unwrap().clients();
/// let mut store = TestStore::new(MyState::default(), my_page::reduce, clients);
/// store.send(MyAction::Load);                    // runs the effects, feeds their actions back
/// assert_eq!(store.state.rows.len(), 20);
/// ```
pub struct TestStore<S, A: Send + 'static> {
    pub state: S,
    reducer: Reduce1<S, A>,
    deps: Deps,
    /// Names of the effects that ran, in order (assert on them to check a page asked for the right thing).
    pub ran: Vec<&'static str>,
    streams: Vec<(&'static str, CancelId, Receiver<A>, ManualExecutor)>,
}

impl<S, A: Send + 'static> TestStore<S, A> {
    pub fn new(state: S, reducer: Reduce1<S, A>, clients: DeskClients) -> Self {
        Self {
            state,
            reducer,
            deps: Deps::live(clients),
            ran: vec![],
            streams: vec![],
        }
    }

    /// Sends an action, then runs every effect it asks for (and the effects of the actions they return) until none is left.
    /// Streams are opened but not read: use [`TestStore::pump`].
    pub fn send(&mut self, action: A) {
        self.send_and_run(action)
    }

    /// The same as `send` (the name the exhaustive store makes room for: there, `send` asserts and does not run effects).
    pub fn send_and_run(&mut self, action: A) {
        let mut queue = VecDeque::from([action]);
        while let Some(action) = queue.pop_front() {
            let mut steps = Vec::new();
            Effect::merge((self.reducer)(&mut self.state, action)).flatten(&mut steps);
            for step in steps {
                match step {
                    Step::Cancel(id) => self.streams.retain(|(_, sid, _, _)| *sid != id),
                    Step::Start(task) => {
                        self.ran.push(task.label);
                        let label = task.label;
                        let id = task.cancel_id.clone();
                        if task.kind == TaskKind::Stream {
                            let (tx, rx) = async_channel::unbounded();
                            let exec = ManualExecutor::new();
                            let fut = (task.run)(
                                self.deps.clone(),
                                Sender::new(move |a| {
                                    let _ = tx.try_send(a);
                                }),
                            );
                            exec.spawn(fut);
                            let id = id.unwrap_or_else(|| CancelId::new(label));
                            self.streams.retain(|(_, sid, _, _)| *sid != id);
                            self.streams.push((label, id, rx, exec));
                        } else {
                            let out: Arc<Mutex<Vec<A>>> = Arc::default();
                            let o = out.clone();
                            block_on((task.run)(
                                self.deps.clone(),
                                Sender::new(move |a| lock(&o).push(a)),
                            ));
                            queue.extend(std::mem::take(&mut *lock(&out)));
                        }
                    }
                }
            }
        }
    }

    /// Reduces an action without running its effects; returns them for inspection.
    pub fn send_no_run(&mut self, action: A) -> Vec<Effect<A>> {
        (self.reducer)(&mut self.state, action)
    }

    /// Reads up to `max` items from the open stream `key` (waiting for each) and sends them as actions. Returns how many it sent.
    pub fn pump(&mut self, key: &str, max: usize) -> usize {
        let Some(i) = self.streams.iter().position(|(k, ..)| *k == key) else {
            return 0;
        };
        let (rx, exec) = (self.streams[i].2.clone(), self.streams[i].3.clone());
        let mut n = 0;
        while n < max {
            let deadline = Instant::now() + Duration::from_secs(5);
            let item = loop {
                exec.run_until_stalled();
                match rx.try_recv() {
                    Ok(a) => break Some(a),
                    Err(async_channel::TryRecvError::Closed) => break None,
                    Err(async_channel::TryRecvError::Empty) => {
                        if (exec.is_idle() && rx.is_empty()) || Instant::now() >= deadline {
                            break None;
                        }
                        std::thread::sleep(Duration::from_millis(1));
                    }
                }
            };
            match item {
                Some(action) => {
                    self.send_and_run(action);
                    n += 1;
                }
                None => {
                    self.streams.retain(|(k, ..)| *k != key);
                    break;
                }
            }
        }
        n
    }

    pub fn open_streams(&self) -> Vec<&'static str> {
        self.streams.iter().map(|(k, ..)| *k).collect()
    }
}
