//! The poller per target, the refresh, and the Docker event intake (`docs/spec-backend.md` S01..S09, `docs/spec-targets.md`).
//!
//! Every target has its own loop, so one that does not answer (and sleeps longer and longer) never holds up another. A refresh of
//! one target never overlaps itself (single flight). A burst of Docker events is collected for a moment and refreshed once.

use super::error::{is_connectivity, is_stopped};
use super::{Backend, BackendConfig, Part, Run};
use async_channel::{bounded, Receiver};
use async_io::Timer;
use desk_model::*;
use futures_lite::future::or;
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// Whether a target is on this computer (a Colima machine or a local socket) as far as polling goes.
fn is_local(kind: &TargetKind) -> bool {
    matches!(
        kind,
        TargetKind::Colima { .. }
            | TargetKind::Docker {
                endpoint: DockerEndpoint::Unix { .. }
            }
    )
}

/// How long the loop of a target waits before it asks again.
///
/// A target that failed `failures` times in a row waits by the back-off; otherwise local targets poll every 3 s with a window open
/// and every 30 s without, 1 s while one of their operations runs; remote ones every 10 s and 60 s.
pub fn poll_interval(
    config: &BackendConfig,
    kind: &TargetKind,
    window_open: bool,
    operation_running: bool,
    failures: u32,
) -> Duration {
    if failures > 0 {
        return config.backoff.delay(failures);
    }
    match (is_local(kind), window_open) {
        (true, _) if operation_running => config.operation,
        (true, true) => config.local_window,
        (true, false) => config.local_idle,
        (false, true) => config.remote_window,
        (false, false) => config.remote_idle,
    }
}

const ALL_PARTS: [Part; 5] = [
    Part::Containers,
    Part::Images,
    Part::Volumes,
    Part::Networks,
    Part::Pods,
];

fn part_of_event(kind: &str) -> Option<Part> {
    match kind {
        "container" => Some(Part::Containers),
        "image" => Some(Part::Images),
        "volume" => Some(Part::Volumes),
        "network" => Some(Part::Networks),
        _ => None,
    }
}

enum Wake {
    Timer,
    Kick,
    Stop,
}

enum Next {
    Event(DeskResult<ContainerEvent>),
    Closed,
    Timeout,
}

async fn sleep_or(delay: Duration, kick: &Receiver<()>, halt: &Receiver<()>) -> Wake {
    or(
        async {
            Timer::after(delay).await;
            Wake::Timer
        },
        or(
            async {
                match kick.recv().await {
                    Ok(()) => Wake::Kick,
                    Err(_) => Wake::Stop,
                }
            },
            async {
                let _ = halt.recv().await; // closes only when the loop must end
                Wake::Stop
            },
        ),
    )
    .await
}

impl Backend {
    /// Starts the loops: one that follows the list of targets, and one per target (a new one when a target appears).
    pub fn start(&self) {
        let me = self.clone();
        (self.inner.spawner)(Box::pin(async move { me.sync_loop().await }));
    }

    async fn sync_loop(self) {
        while !self.is_stopped() {
            self.sync_targets().await;
            let cfg = &self.inner.config;
            let delay = if self
                .inner
                .window_open
                .load(std::sync::atomic::Ordering::SeqCst)
            {
                cfg.local_window
            } else {
                cfg.local_idle
            };
            let stop = self.inner.stop_rx.clone();
            let sync = self.inner.sync_rx.clone();
            if let Wake::Stop = sleep_or(delay, &sync, &stop).await {
                break;
            }
        }
    }

    /// Reads the connection list: adds the store entry and the loop of each new target, drops those that went away.
    pub async fn sync_targets(&self) -> Vec<Target> {
        let Ok(list) = self.inner.engine.connections.list().await else {
            return self
                .inner
                .targets
                .lock()
                .unwrap()
                .values()
                .cloned()
                .collect();
        };
        let targets: Vec<Target> = list.iter().map(|s| s.connection.target()).collect();
        let ids: HashSet<TargetId> = targets.iter().map(|t| t.id.clone()).collect();
        let gone: Vec<TargetId> = {
            let mut known = self.inner.targets.lock().unwrap();
            let gone = known
                .keys()
                .filter(|k| !ids.contains(*k))
                .cloned()
                .collect();
            for t in &targets {
                known.insert(t.id.clone(), t.clone());
            }
            gone
        };
        for id in gone {
            self.inner.targets.lock().unwrap().remove(&id);
            if let Some(run) = self.inner.runs.lock().unwrap().remove(&id) {
                run.halt.close();
                run.kick.close();
            }
            self.inner.pending.lock().unwrap().remove(&id);
            self.inner.store.forget(&id);
        }
        for target in &targets {
            self.inner.store.ensure(&target.id);
            self.ensure_loop(target);
        }
        targets
    }

    fn ensure_loop(&self, target: &Target) {
        if self.is_stopped() {
            return;
        }
        let mut runs = self.inner.runs.lock().unwrap();
        if runs.contains_key(&target.id) {
            return;
        }
        let (kick_tx, kick_rx) = bounded(1);
        let (halt_tx, halt_rx) = bounded(1);
        runs.insert(
            target.id.clone(),
            Run {
                kick: kick_tx,
                halt: halt_tx,
            },
        );
        let me = self.clone();
        let target = target.clone();
        (self.inner.spawner)(Box::pin(async move {
            me.target_loop(target, kick_rx, halt_rx).await
        }));
    }

    async fn target_loop(self, target: Target, kick: Receiver<()>, halt: Receiver<()>) {
        while !self.is_stopped() && !halt.is_closed() {
            self.refresh(&target).await;
            self.ensure_events(&target);
            let tracker = self.inner.store.tracker(&target.id);
            let delay = poll_interval(
                &self.inner.config,
                &target.kind,
                self.inner
                    .window_open
                    .load(std::sync::atomic::Ordering::SeqCst),
                self.inner.queue.is_active(Some(&target.id)),
                tracker.failures(),
            );
            if let Wake::Stop = sleep_or(delay, &kick, &halt).await {
                break;
            }
        }
    }

    /// Refreshes every list of a target now (waits for a refresh that is already going on).
    pub async fn refresh(&self, target: &Target) {
        self.refresh_parts(target, &ALL_PARTS).await;
    }

    async fn refresh_parts(&self, target: &Target, parts: &[Part]) {
        {
            let mut pending = self.inner.pending.lock().unwrap();
            pending
                .entry(target.id.clone())
                .or_default()
                .extend(parts.iter().copied());
        }
        self.inner
            .flight
            .run(target.id.as_str(), || self.refresh_pass(target))
            .await;
    }

    /// One pass: fetches what is pending. The first list is the probe: if it fails because the host does not answer, the others are
    /// not tried.
    async fn refresh_pass(&self, target: &Target) {
        let wanted = self
            .inner
            .pending
            .lock()
            .unwrap()
            .remove(&target.id)
            .unwrap_or_default();
        let caps = target.capabilities();
        let engine = &self.inner.engine;
        let id = &target.id;
        let mut first = true;
        for part in ALL_PARTS.iter().filter(|p| wanted.contains(p)) {
            let started = Instant::now();
            let failure = match part {
                Part::Containers if caps.containers => engine.containers.list(id).await.map(|v| {
                    self.record_ok(id, started.elapsed(), first, |s| s.containers = v);
                }),
                Part::Images if caps.images => engine.images.list(id).await.map(|v| {
                    self.record_ok(id, started.elapsed(), first, |s| s.images = v);
                }),
                Part::Volumes if caps.volumes => engine.volumes.list(id).await.map(|v| {
                    self.record_ok(id, started.elapsed(), first, |s| s.volumes = v);
                }),
                Part::Networks if caps.networks => engine.networks.list(id).await.map(|v| {
                    self.record_ok(id, started.elapsed(), first, |s| s.networks = v);
                }),
                Part::Pods if caps.kubernetes => engine.kube.pods(id, None).await.map(|v| {
                    self.record_ok(id, started.elapsed(), first, |s| s.pods = v);
                }),
                _ => continue,
            };
            first = false;
            if let Err(error) = failure {
                let stop = is_connectivity(error.code) || is_stopped(error.code);
                self.record_err(id, &error);
                if stop {
                    break;
                }
            }
        }
    }

    /// A list arrived (from the poller or from a client call): the store takes it and the target is reachable.
    pub(crate) fn record_ok(
        &self,
        target: &TargetId,
        latency: Duration,
        is_probe: bool,
        apply: impl FnOnce(&mut super::TargetSnapshot),
    ) {
        self.inner.store.update(target, |entry| {
            let now = chrono::Utc::now();
            apply(&mut entry.snapshot);
            entry.snapshot.refreshed = Some(now);
            if is_probe {
                entry.snapshot.problem = None;
            }
            entry.reach.ok(latency, now);
        });
    }

    /// A call failed: a host that does not answer is unreachable (back-off), a stopped machine has no lists and says why, anything else
    /// is a problem of that list.
    pub(crate) fn record_err(&self, target: &TargetId, error: &DeskError) {
        self.inner.store.update(target, |entry| {
            let now = chrono::Utc::now();
            if is_connectivity(error.code) {
                entry.reach.failed(error.clone(), now);
            } else if is_stopped(error.code) {
                let s = &mut entry.snapshot;
                s.containers.clear();
                s.images.clear();
                s.volumes.clear();
                s.networks.clear();
                s.pods.clear();
                s.refreshed = Some(now);
                s.problem = Some(error.clone());
            } else {
                entry.snapshot.problem = Some(error.clone());
                if !entry.reach.state().is_reachable() {
                    entry.reach.ok(Duration::ZERO, now);
                }
            }
        });
    }

    /// Follows the Docker events of a target if no task does yet (a broken stream is taken up again on the next poll).
    fn ensure_events(&self, target: &Target) {
        if !target.capabilities().containers || self.is_stopped() {
            return;
        }
        if !self.inner.store.tracker(&target.id).state().is_reachable() {
            return;
        }
        if !self
            .inner
            .following
            .lock()
            .unwrap()
            .insert(target.id.clone())
        {
            return;
        }
        let me = self.clone();
        let target = target.clone();
        (self.inner.spawner)(Box::pin(async move {
            me.follow_events(&target).await;
            me.inner.following.lock().unwrap().remove(&target.id);
        }));
    }

    async fn follow_events(&self, target: &Target) {
        let Ok(stream) = self.inner.engine.containers.events(&target.id).await else {
            return;
        };
        let stop = self.inner.stop_rx.clone();
        loop {
            // The first event opens a window; everything inside it is one refresh.
            let first = or(
                async {
                    match stream.recv().await {
                        Ok(item) => Next::Event(item),
                        Err(_) => Next::Closed,
                    }
                },
                async {
                    let _ = stop.recv().await;
                    Next::Closed
                },
            )
            .await;
            let mut parts = HashSet::new();
            let mut broken = false;
            match first {
                Next::Event(Ok(event)) => parts.extend(part_of_event(&event.kind)),
                _ => return,
            }
            let deadline = Instant::now() + self.inner.config.event_debounce;
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                let next = or(
                    async {
                        Timer::after(left).await;
                        Next::Timeout
                    },
                    async {
                        match stream.recv().await {
                            Ok(item) => Next::Event(item),
                            Err(_) => Next::Closed,
                        }
                    },
                )
                .await;
                match next {
                    Next::Event(Ok(event)) => parts.extend(part_of_event(&event.kind)),
                    Next::Event(Err(_)) | Next::Closed => {
                        broken = true;
                        break;
                    }
                    Next::Timeout => break,
                }
            }
            if !parts.is_empty() {
                let parts: Vec<Part> = parts.into_iter().collect();
                self.refresh_parts(target, &parts).await;
            }
            if broken || self.is_stopped() {
                return;
            }
        }
    }
}
