//! Dependencies: what an effect may touch besides its own data (TCA `@Dependency`). A [`Deps`] value goes to effects, never to the
//! reducer: the reducer stays pure.
//!
//! * `clients`: the backend ([`DeskClients`]: live engine or a fake world).
//! * `clock`: `now` and `sleep` ([`SystemClock`] live, [`TestClock`] in tests: you `advance` it).
//! * `date`: the wall-clock date ([`SystemDate`], [`ConstantDate`]).
//! * `uuid`: ids ([`RandomUuid`], [`IncrementingUuid`]).
//! * `navigator`: cross-page jumps ([`Navigator`], the twin of `Navigator.swift`).
//! * `notifier`: desktop notifications ([`Notifier`]: nothing until the app hands over the real one; a test passes a `RecordingNotifier`).
//! * `host`: the clipboard and the browser ([`HostClient`](crate::host::HostClient), the twin of `HostClient.swift`).
//!
//! In tests start from [`Deps::test`]: every dependency is *unset* and panics with its name when an effect touches it (TCA
//! `testValue`), so a test says which ones it needs: `Deps::test().with_clients(world.clients()).with_test_clock()`.

use crate::app::Page;
use crate::effect::BoxFuture;
use crate::host::{DetachedHost, HostClient};
use async_channel::Receiver;
use desk_model::{DeskClients, Notifier, NullNotifier, TargetId};
use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::ops::Deref;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Poll, Waker};
use std::time::{Duration, SystemTime};

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// One dependency: set, or unset in a test (touching an unset one panics naming it).
#[derive(Clone)]
pub struct Dep<T> {
    value: Option<T>,
    name: &'static str,
}

impl<T> Dep<T> {
    pub fn set(name: &'static str, value: T) -> Self {
        Dep {
            value: Some(value),
            name,
        }
    }
    pub fn unset(name: &'static str) -> Self {
        Dep { value: None, name }
    }
    pub fn is_set(&self) -> bool {
        self.value.is_some()
    }
}

impl<T> Deref for Dep<T> {
    type Target = T;
    fn deref(&self) -> &T {
        match &self.value {
            Some(v) => v,
            None => panic!(
                "dependency `{0}` was used in a test but never set: override it, e.g. `Deps::test().with_{0}(..)`",
                self.name
            ),
        }
    }
}

/// All dependencies of effects. Cheap to clone.
#[derive(Clone)]
pub struct Deps {
    pub clients: Dep<DeskClients>,
    pub clock: Dep<Arc<dyn Clock>>,
    pub date: Dep<Arc<dyn DateClient>>,
    pub uuid: Dep<Arc<dyn UuidClient>>,
    pub navigator: Dep<Navigator>,
    pub notifier: Dep<Arc<dyn Notifier>>,
    pub host: Dep<Arc<dyn HostClient>>,
    test_clock: Option<TestClock>,
}

impl Deps {
    /// The live values: the given clients, the system clock and date, random ids, a fresh navigator.
    pub fn live(clients: DeskClients) -> Self {
        Deps {
            clients: Dep::set("clients", clients),
            clock: Dep::set("clock", Arc::new(SystemClock::new())),
            date: Dep::set("date", Arc::new(SystemDate)),
            uuid: Dep::set("uuid", Arc::new(RandomUuid)),
            navigator: Dep::set("navigator", Navigator::new()),
            notifier: Dep::set("notifier", Arc::new(NullNotifier)),
            host: Dep::set("host", Arc::new(DetachedHost)),
            test_clock: None,
        }
    }

    /// The test values: everything unset (touching one panics, naming it). Override what the test needs with the `with_` methods.
    pub fn test() -> Self {
        Deps {
            clients: Dep::unset("clients"),
            clock: Dep::unset("clock"),
            date: Dep::unset("date"),
            uuid: Dep::unset("uuid"),
            navigator: Dep::unset("navigator"),
            notifier: Dep::unset("notifier"),
            host: Dep::unset("host"),
            test_clock: None,
        }
    }

    pub fn with_clients(mut self, clients: DeskClients) -> Self {
        self.clients = Dep::set("clients", clients);
        self
    }
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = Dep::set("clock", clock);
        self.test_clock = None;
        self
    }
    /// A fresh [`TestClock`] as the clock; get it back with [`Deps::test_clock`] (or `store.advance(..)`).
    pub fn with_test_clock(mut self) -> Self {
        let clock = TestClock::new();
        self.clock = Dep::set("clock", Arc::new(clock.clone()));
        self.test_clock = Some(clock);
        self
    }
    pub fn with_date(mut self, date: Arc<dyn DateClient>) -> Self {
        self.date = Dep::set("date", date);
        self
    }
    pub fn with_uuid(mut self, uuid: Arc<dyn UuidClient>) -> Self {
        self.uuid = Dep::set("uuid", uuid);
        self
    }
    pub fn with_navigator(mut self, navigator: Navigator) -> Self {
        self.navigator = Dep::set("navigator", navigator);
        self
    }

    pub fn with_notifier(mut self, notifier: Arc<dyn Notifier>) -> Self {
        self.notifier = Dep::set("notifier", notifier);
        self
    }
    pub fn with_host(mut self, host: Arc<dyn HostClient>) -> Self {
        self.host = Dep::set("host", host);
        self
    }

    /// The [`TestClock`] set with [`Deps::with_test_clock`]. Panics when the clock is not one.
    pub fn test_clock(&self) -> TestClock {
        self.test_clock
            .clone()
            .expect("Deps has no TestClock: call `.with_test_clock()`")
    }
    pub(crate) fn try_test_clock(&self) -> Option<TestClock> {
        self.test_clock.clone()
    }
}

impl From<DeskClients> for Deps {
    /// Live clock, date, ids and navigator over these clients (what an effect got before `Deps` existed).
    fn from(clients: DeskClients) -> Self {
        Deps::live(clients)
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Clock
// ---------------------------------------------------------------------------------------------------------------------------------

/// Time for effects (TCA `continuousClock`).
pub trait Clock: Send + Sync {
    /// Time since the clock started (monotonic). Only differences mean something.
    fn now(&self) -> Duration;
    fn sleep(&self, duration: Duration) -> BoxFuture<()>;
}

/// The real clock; sleeps on `async-io`'s timer, which works on any executor.
pub struct SystemClock {
    start: std::time::Instant,
}
impl SystemClock {
    pub fn new() -> Self {
        SystemClock {
            start: std::time::Instant::now(),
        }
    }
}
impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}
impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }
    fn sleep(&self, duration: Duration) -> BoxFuture<()> {
        Box::pin(async move {
            async_io::Timer::after(duration).await;
        })
    }
}

struct Sleeper {
    id: u64,
    deadline: Duration,
    fired: bool,
    waker: Option<Waker>,
}
#[derive(Default)]
struct TestClockState {
    now: Duration,
    next: u64,
    sleepers: Vec<Sleeper>,
}

/// A clock that only moves when the test says so (TCA `TestClock`). `sleep` waits until `advance` passes its deadline.
#[derive(Clone, Default)]
pub struct TestClock(Arc<Mutex<TestClockState>>);

impl TestClock {
    pub fn new() -> Self {
        Self::default()
    }

    /// Moves time forward by `by`, waking every sleeper whose deadline is passed, earliest first.
    /// Prefer `store.advance(by)`: it also lets each woken effect run before the next deadline, so a repeating timer ticks once per
    /// interval.
    pub fn advance(&self, by: Duration) {
        self.advance_with(by, || {});
    }

    pub fn advance_with(&self, by: Duration, mut after_each: impl FnMut()) {
        let target = lock(&self.0).now + by;
        loop {
            let waker = {
                let mut s = lock(&self.0);
                let next = s
                    .sleepers
                    .iter_mut()
                    .filter(|x| !x.fired && x.deadline <= target)
                    .min_by_key(|x| (x.deadline, x.id));
                match next {
                    None => break,
                    Some(x) => {
                        x.fired = true;
                        let deadline = x.deadline;
                        let w = x.waker.take();
                        if s.now < deadline {
                            s.now = deadline;
                        }
                        w
                    }
                }
            };
            if let Some(w) = waker {
                w.wake();
            }
            after_each();
        }
        let mut s = lock(&self.0);
        if s.now < target {
            s.now = target;
        }
        drop(s);
        after_each();
    }

    /// How many sleeps are waiting.
    pub fn sleepers(&self) -> usize {
        lock(&self.0).sleepers.iter().filter(|s| !s.fired).count()
    }
}

impl Clock for TestClock {
    fn now(&self) -> Duration {
        lock(&self.0).now
    }
    fn sleep(&self, duration: Duration) -> BoxFuture<()> {
        let inner = self.0.clone();
        let id = {
            let mut s = lock(&inner);
            let id = s.next;
            s.next += 1;
            let deadline = s.now + duration;
            s.sleepers.push(Sleeper {
                id,
                deadline,
                fired: false,
                waker: None,
            });
            id
        };
        struct Guard(Arc<Mutex<TestClockState>>, u64);
        impl Drop for Guard {
            fn drop(&mut self) {
                lock(&self.0).sleepers.retain(|s| s.id != self.1);
            }
        }
        let guard = Guard(inner.clone(), id);
        Box::pin(std::future::poll_fn(move |cx| {
            let _keep = &guard;
            let mut s = lock(&inner);
            let now = s.now;
            let sleeper = s.sleepers.iter_mut().find(|x| x.id == id).expect("sleeper");
            if sleeper.fired || sleeper.deadline <= now {
                sleeper.fired = true;
                Poll::Ready(())
            } else {
                sleeper.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }))
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Date and uuid
// ---------------------------------------------------------------------------------------------------------------------------------

/// The wall-clock date (TCA `\.date`).
pub trait DateClient: Send + Sync {
    fn now(&self) -> SystemTime;
}
pub struct SystemDate;
impl DateClient for SystemDate {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}
/// A date that never moves (TCA `.constant`).
pub struct ConstantDate(pub SystemTime);
impl DateClient for ConstantDate {
    fn now(&self) -> SystemTime {
        self.0
    }
}

/// A UUID, shown as 8-4-4-4-12 lowercase hex.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Uuid(pub u128);

impl fmt::Display for Uuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let h = format!("{:032x}", self.0);
        write!(
            f,
            "{}-{}-{}-{}-{}",
            &h[0..8],
            &h[8..12],
            &h[12..16],
            &h[16..20],
            &h[20..32]
        )
    }
}
impl fmt::Debug for Uuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

/// Makes ids (TCA `\.uuid`).
pub trait UuidClient: Send + Sync {
    fn make(&self) -> Uuid;
}
/// Random version-4 ids (not cryptographic: for ids of rows and requests).
pub struct RandomUuid;
impl UuidClient for RandomUuid {
    fn make(&self) -> Uuid {
        let state = RandomState::new();
        let mut hi = state.build_hasher();
        hi.write_u8(1);
        let mut lo = state.build_hasher();
        lo.write_u8(2);
        let v = ((hi.finish() as u128) << 64) | lo.finish() as u128;
        Uuid((v & !(0xf << 76) | (0x4 << 76)) & !(0x3 << 62) | (0x2 << 62))
    }
}
/// 00000000-0000-0000-0000-000000000000, then ...01, ... (TCA `.incrementing`).
#[derive(Default)]
pub struct IncrementingUuid(AtomicU64);
impl IncrementingUuid {
    pub fn new() -> Self {
        Self::default()
    }
}
impl UuidClient for IncrementingUuid {
    fn make(&self) -> Uuid {
        Uuid(self.0.fetch_add(1, Ordering::SeqCst) as u128)
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Navigator
// ---------------------------------------------------------------------------------------------------------------------------------

/// A request to show a page, optionally with an item selected (a container id, a machine name, an image id ...).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavigationRequest {
    pub page: Page,
    pub selection: Option<String>,
    /// Switch to this target first; none keeps the selected one.
    pub target: Option<TargetId>,
    /// Not a jump: the shell reads the list of targets again (Try Again on a page that has no target to load from).
    pub reload_targets: bool,
    /// Not a jump: the connections changed (added, removed, edited); the shell reads the list again at once, keeping what it shows, so
    /// the sidebar rows and the chip's menu follow.
    pub refresh_targets: bool,
    /// Not a jump: open the Migrate sheet over the window (Overview's "Review and copy…", ia-S56).
    pub open_migrate: bool,
    /// The source the sheet starts on ("OrbStack", ia-S68); none: the first found.
    pub migrate_source: Option<String>,
    /// Land on Overview (the first run's end, ia-S58): `page` is not used.
    pub overview: bool,
}

impl NavigationRequest {
    pub fn page(page: Page) -> Self {
        NavigationRequest {
            page,
            selection: None,
            target: None,
            reload_targets: false,
            refresh_targets: false,
            open_migrate: false,
            migrate_source: None,
            overview: false,
        }
    }
    /// "Land on Overview": the first run is done (ia-S45, ia-S58); with a target of another connection, that window opens on Overview.
    pub fn overview() -> Self {
        NavigationRequest {
            overview: true,
            ..Self::page(Page::Containers)
        }
    }
    /// "Open the Migrate sheet on this source" (the card's source, ia-S68). Docker Desktop is the sheet's own first choice, so it is
    /// asked for as the plain request.
    pub fn open_migrate_from(source: &str) -> Self {
        NavigationRequest {
            migrate_source: (source != desk_model::DOCKER_DESKTOP).then(|| source.to_string()),
            ..Self::open_migrate()
        }
    }
    /// "Open the Migrate sheet": the shell opens it over the window (ia-S56).
    pub fn open_migrate() -> Self {
        NavigationRequest {
            open_migrate: true,
            ..Self::page(Page::Containers)
        }
    }
    /// "The connections changed": the shell reads the list of targets again without a loading state in between.
    pub fn refresh_targets() -> Self {
        NavigationRequest {
            refresh_targets: true,
            ..Self::page(Page::Connections)
        }
    }
    /// "Read the targets again": a page with no target (the machines could not be read, Colima is missing) asks the shell for it.
    pub fn reload_targets() -> Self {
        NavigationRequest {
            reload_targets: true,
            ..Self::page(Page::Containers)
        }
    }
    pub fn with_selection(mut self, selection: impl Into<String>) -> Self {
        self.selection = Some(selection.into());
        self
    }
    pub fn with_target(mut self, target: TargetId) -> Self {
        self.target = Some(target);
        self
    }
}

/// Cross-page jumps (`Navigator.swift`): a feature opens a page with `navigator.open(..)`; the shell listens with
/// `navigator.requests()` (in an effect) and shows it. Every listener gets every request. A test reads what was opened with
/// [`Navigator::opened`].
#[derive(Clone, Default)]
pub struct Navigator {
    inner: Arc<Mutex<NavigatorInner>>,
}
#[derive(Default)]
struct NavigatorInner {
    listeners: Vec<async_channel::Sender<NavigationRequest>>,
    log: Vec<NavigationRequest>,
}

impl Navigator {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn open(&self, request: NavigationRequest) {
        let mut g = lock(&self.inner);
        g.log.push(request.clone());
        g.listeners.retain(|l| l.try_send(request.clone()).is_ok());
    }
    /// Every request from now on, until the receiver is dropped.
    pub fn requests(&self) -> Receiver<NavigationRequest> {
        let (tx, rx) = async_channel::unbounded();
        lock(&self.inner).listeners.push(tx);
        rx
    }
    /// Every request so far (for tests).
    pub fn opened(&self) -> Vec<NavigationRequest> {
        lock(&self.inner).log.clone()
    }
}
