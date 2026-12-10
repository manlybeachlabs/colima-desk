//! `desk_fakes`: the fake world behind every client trait of `desk_model`, loaded from `fixtures/worlds/*.json`.
//!
//! ```
//! let world = desk_fakes::World::load("busy-20").unwrap();
//! let clients = world.clients();            // a `desk_model::DeskClients`; the app picks this or the live one
//! println!("{}", world.summary());
//! ```
//!
//! The world changes when it is acted on (stop a container and it shows stopped; pull an image and progress runs, then the image
//! appears; remove and it is gone), the way `Sources/DeskFakes/World*.swift` does. Content comes from the JSON files, which are
//! embedded, so `World::load("busy-20")` needs no files at run time; a path to a `.json` file loads that file instead.
//!
//! * `delay` ([`World::with_delay`]): how long a step of a long call takes (start, stop, pull). Zero by default, so tests run fast; the
//!   demo app sets 400 ms.
//! * `tick` ([`World::with_tick`]): the interval of streams that go on (followed logs, stats). One second by default.
//!
//! Executor-neutral: calls wait with `async-io` timers, streams run on plain threads that end when the receiver is dropped.

mod conn;
mod docker;
mod kube;
mod machines;
mod state;
mod streams;
mod terminal;
mod world_file;

pub use state::fake_id;
pub use world_file::{EngineContent, MachineEntry, RemoteEntry, WorldFile};

use async_channel::{Receiver, Sender};
use desk_model::*;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The names of the worlds that come with the crate.
pub const WORLD_NAMES: [&str; 10] = [
    "busy-20",
    "two-running",
    "compose-3",
    "k8s-on",
    "all-stopped",
    "empty",
    "no-colima",
    "error",
    "busy-200",
    "remote",
];

fn embedded(name: &str) -> Option<&'static str> {
    Some(match name {
        "busy-20" => include_str!("../../../fixtures/worlds/busy-20.json"),
        "two-running" => include_str!("../../../fixtures/worlds/two-running.json"),
        "compose-3" => include_str!("../../../fixtures/worlds/compose-3.json"),
        "k8s-on" => include_str!("../../../fixtures/worlds/k8s-on.json"),
        "all-stopped" => include_str!("../../../fixtures/worlds/all-stopped.json"),
        "empty" => include_str!("../../../fixtures/worlds/empty.json"),
        "no-colima" => include_str!("../../../fixtures/worlds/no-colima.json"),
        "error" => include_str!("../../../fixtures/worlds/error.json"),
        "busy-200" => include_str!("../../../fixtures/worlds/busy-200.json"),
        "remote" => include_str!("../../../fixtures/worlds/remote.json"),
        _ => return None,
    })
}

/// One fake world. Cheap to clone: clones share the same state.
#[derive(Clone)]
pub struct World {
    pub(crate) inner: Arc<Mutex<state::Inner>>,
    pub(crate) delay: Duration,
    pub(crate) tick: Duration,
    name: Arc<str>,
    description: Arc<str>,
}

impl std::fmt::Debug for World {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "World({})", self.name)
    }
}

impl World {
    /// Loads a world by name (`busy-20`, …) or by path (a name with a `/` or ending in `.json`).
    pub fn load(name_or_path: &str) -> Result<World, String> {
        if name_or_path.contains('/') || name_or_path.ends_with(".json") {
            let text = std::fs::read_to_string(name_or_path)
                .map_err(|e| format!("Cannot read the world file {name_or_path}: {e}"))?;
            return Self::from_json(&text);
        }
        match embedded(name_or_path) {
            Some(text) => Self::from_json(text),
            None => Err(format!(
                "No world named {name_or_path}; the worlds are {}",
                WORLD_NAMES.join(", ")
            )),
        }
    }

    pub fn from_json(text: &str) -> Result<World, String> {
        let file: WorldFile =
            serde_json::from_str(text).map_err(|e| format!("The world file is not valid: {e}"))?;
        Ok(Self::from_file(file))
    }

    pub fn from_file(file: WorldFile) -> World {
        let (name, description) = (file.name.clone(), file.description.clone());
        World {
            inner: Arc::new(Mutex::new(state::Inner::from_file(file))),
            delay: Duration::ZERO,
            tick: Duration::from_secs(1),
            name: name.into(),
            description: description.into(),
        }
    }

    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    pub fn with_tick(mut self, tick: Duration) -> Self {
        self.tick = tick;
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    /// Every client, answered by this world.
    pub fn clients(&self) -> DeskClients {
        let w = Arc::new(self.clone());
        DeskClients {
            machines: w.clone(),
            containers: w.clone(),
            exec: w.clone(),
            logs: w.clone(),
            stats: w.clone(),
            archive: w.clone(),
            images: w.clone(),
            volumes: w.clone(),
            networks: w.clone(),
            kube: w.clone(),
            connections: w.clone(),
            operations: w.clone(),
            settings: w.clone(),
            system: w,
        }
    }

    /// A one-line summary: counts over every target, for tests and `--world` listings.
    pub fn summary(&self) -> String {
        self.with(|i| {
            let machines = i.nodes.iter().filter(|n| n.machine.is_some()).count();
            let running = i.nodes.iter().filter(|n| n.machine.as_ref().is_some_and(|(m, _)| m.status == MachineStatus::Running)).count();
            let remote = i.nodes.len() - machines;
            let count = |f: fn(&state::Node) -> usize| i.nodes.iter().map(f).sum::<usize>();
            format!(
                "{}: {machines} machines ({running} running), {remote} connections, {} containers, {} images, {} volumes, {} networks, {} pods, {} services{}{}",
                self.name,
                count(|n| n.content.containers.len()),
                count(|n| n.content.images.len()),
                count(|n| n.content.volumes.len()),
                count(|n| n.content.networks.len()),
                count(|n| n.content.pods.len()),
                count(|n| n.content.services.len()),
                if i.colima_installed { "" } else { ", no Colima" },
                if i.failing { ", every call fails" } else { "" },
            )
        })
    }

    // ---- helpers for the client implementations ----

    pub(crate) fn with<R>(&self, f: impl FnOnce(&mut state::Inner) -> R) -> R {
        f(&mut self.inner.lock().unwrap())
    }

    /// Waits one step (`delay`); no wait when the delay is zero.
    pub(crate) async fn pause(&self) {
        if !self.delay.is_zero() {
            async_io::Timer::after(self.delay).await;
        }
    }

    /// Runs `body` on a thread that sends into a stream; it ends when the receiver is dropped (a send fails) or the body returns
    /// (the stream closes). An `Err` returned by the body is the last item.
    pub(crate) fn spawn_stream<T: Send + 'static>(
        &self,
        body: impl FnOnce(&Sender<DeskResult<T>>) -> DeskResult<()> + Send + 'static,
    ) -> Receiver<DeskResult<T>> {
        let (tx, rx) = async_channel::unbounded();
        std::thread::spawn(move || {
            if let Err(e) = body(&tx) {
                let _ = tx.send_blocking(Err(e));
            }
        });
        rx
    }

    pub(crate) fn sleep(&self, d: Duration) {
        if !d.is_zero() {
            std::thread::sleep(d);
        }
    }
}
