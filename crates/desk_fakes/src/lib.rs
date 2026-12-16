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
mod install;
mod kube;
/// The rest of a fake cluster, made from its pods (R07), and the kubectl JSON of each kind.
pub mod kube_synth;
mod machines;
mod migration;
mod state;
mod streams;
mod terminal;
mod world_file;

/// The fake command-line tools (`fake-colima`, `fake-dockerd`, `fake-kubectl`): the same worlds as the in-process fakes, behind the real
/// command lines and sockets, so the live backend can be driven where no Swift exists (Linux). The binaries are in `src/bin/`.
pub mod tools;

pub use state::fake_id;
pub use world_file::{
    DesktopFile, DesktopStatus, EngineContent, GeneratePods, MachineEntry, RemoteEntry, WorldFile,
};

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

/// The same worlds on a Linux host (`<name>-linux`): QEMU machines on x86_64, no Apple Virtualization, `/home` paths. Made from the Mac
/// worlds by `fixtures/worlds/gen_linux_worlds.py`.
pub const LINUX_WORLD_NAMES: [&str; 10] = [
    "busy-20-linux",
    "two-running-linux",
    "compose-3-linux",
    "k8s-on-linux",
    "all-stopped-linux",
    "empty-linux",
    "no-colima-linux",
    "error-linux",
    "busy-200-linux",
    "remote-linux",
];

/// The worlds of the install page (design O2, job J2), one per case of its table: a computer without Colima, or with part of it, in the
/// state the case describes. The Linux ones are `-linux` worlds already; the two Mac ones have no Linux variant (so they are not in
/// [`WORLD_NAMES`]).
pub const INSTALL_WORLD_NAMES: [&str; 14] = [
    "no-colima-apt-linux",
    "no-colima-dnf-linux",
    "no-colima-pacman-linux",
    "no-colima-zypper-linux",
    "no-colima-nix-linux",
    "no-colima-brew-linux",
    "no-colima-none-linux",
    "no-colima-nosudo-linux",
    "no-colima-remote-sudo-linux",
    "no-colima-old-linux",
    "no-colima-no-lima-linux",
    "no-colima-offline-linux",
    "no-colima-brew",
    "no-colima-nobrew",
];

/// The worlds of the connections page that are not a Mac world's Linux twin (design O3, job J3): `busy-54-linux`, 54 connections with
/// 3 unreachable and 9 tags.
pub const CONNECTIONS_WORLD_NAMES: [&str; 1] = ["busy-54-linux"];

/// The worlds of Migrate from Docker Desktop (job mac3): `busy-20` with a fake Docker Desktop that is running, installed but not running, or
/// running with a volume it cannot give the first time; and the Linux ones of the Overview's migration card (ia-S55..S60): `busy-20-linux`
/// with a Docker Desktop to copy, one with items already on `default` (skipped), one whose machine has too little disk room. Made by
/// `fixtures/worlds/gen_migrate_worlds.py`.
pub const MIGRATE_WORLD_NAMES: [&str; 8] = [
    "migrate",
    "migrate-not-running",
    "migrate-fail-one",
    "migrate-linux",
    "migrate-skipped-linux",
    "migrate-low-disk-linux",
    "migrate-orbstack-linux",
    "migrate-both-linux",
];

/// The worlds of the first run with several Docker engines (job fr1, owner round 4): the owner's computer, kiri running or nothing running,
/// on a Mac and on a Linux host. Made by `fixtures/worlds/gen_engine_worlds.py`.
pub const ENGINE_WORLD_NAMES: [&str; 6] = [
    "engines-kiri",
    "engines-stopped",
    "engines-picker",
    "engines-kiri-linux",
    "engines-stopped-linux",
    "engines-picker-linux",
];

/// The worlds of the connection-centric redesign (docs/spec-connections-ia.md ia-S40): Docker Desktop alone, and OrbStack beside two
/// Colima machines, on a Mac and on a Linux host. Made by `fixtures/worlds/gen_ia_worlds.py`.
pub const IA_WORLD_NAMES: [&str; 4] = [
    "desktop-only",
    "orbstack-colima",
    "desktop-only-linux",
    "orbstack-colima-linux",
];

/// The world an app starts with when none is asked for: `busy-20` on a Mac, `busy-20-linux` on Linux.
pub fn default_world_name() -> &'static str {
    if std::env::consts::OS == "linux" {
        "busy-20-linux"
    } else {
        "busy-20"
    }
}

/// The world of this host for a world name: on Linux a Mac world (`busy-20`) is its Linux variant (`busy-20-linux`); every other name
/// (a Linux world, a path) is itself, as is every name on a Mac.
pub fn world_for_host(name: &str) -> String {
    if std::env::consts::OS == "linux" && WORLD_NAMES.contains(&name) {
        format!("{name}-linux")
    } else {
        name.to_string()
    }
}

fn embedded(name: &str) -> Option<&'static str> {
    Some(match name {
        "busy-20" => include_str!("../../../fixtures/worlds/busy-20.json"),
        "busy-20-linux" => include_str!("../../../fixtures/worlds/busy-20-linux.json"),
        "two-running" => include_str!("../../../fixtures/worlds/two-running.json"),
        "two-running-linux" => include_str!("../../../fixtures/worlds/two-running-linux.json"),
        "compose-3" => include_str!("../../../fixtures/worlds/compose-3.json"),
        "compose-3-linux" => include_str!("../../../fixtures/worlds/compose-3-linux.json"),
        "k8s-on" => include_str!("../../../fixtures/worlds/k8s-on.json"),
        "k8s-on-linux" => include_str!("../../../fixtures/worlds/k8s-on-linux.json"),
        "all-stopped" => include_str!("../../../fixtures/worlds/all-stopped.json"),
        "all-stopped-linux" => include_str!("../../../fixtures/worlds/all-stopped-linux.json"),
        "empty" => include_str!("../../../fixtures/worlds/empty.json"),
        "empty-linux" => include_str!("../../../fixtures/worlds/empty-linux.json"),
        "no-colima" => include_str!("../../../fixtures/worlds/no-colima.json"),
        "no-colima-linux" => include_str!("../../../fixtures/worlds/no-colima-linux.json"),
        "error" => include_str!("../../../fixtures/worlds/error.json"),
        "error-linux" => include_str!("../../../fixtures/worlds/error-linux.json"),
        "busy-200" => include_str!("../../../fixtures/worlds/busy-200.json"),
        "busy-200-linux" => include_str!("../../../fixtures/worlds/busy-200-linux.json"),
        "remote" => include_str!("../../../fixtures/worlds/remote.json"),
        "remote-linux" => include_str!("../../../fixtures/worlds/remote-linux.json"),
        "k8s-big" => include_str!("../../../fixtures/worlds/k8s-big.json"),
        "k8s-big-linux" => include_str!("../../../fixtures/worlds/k8s-big-linux.json"),
        "no-colima-apt-linux" => include_str!("../../../fixtures/worlds/no-colima-apt-linux.json"),
        "no-colima-dnf-linux" => include_str!("../../../fixtures/worlds/no-colima-dnf-linux.json"),
        "no-colima-pacman-linux" => {
            include_str!("../../../fixtures/worlds/no-colima-pacman-linux.json")
        }
        "no-colima-zypper-linux" => {
            include_str!("../../../fixtures/worlds/no-colima-zypper-linux.json")
        }
        "no-colima-nix-linux" => include_str!("../../../fixtures/worlds/no-colima-nix-linux.json"),
        "no-colima-brew-linux" => {
            include_str!("../../../fixtures/worlds/no-colima-brew-linux.json")
        }
        "no-colima-none-linux" => {
            include_str!("../../../fixtures/worlds/no-colima-none-linux.json")
        }
        "no-colima-nosudo-linux" => {
            include_str!("../../../fixtures/worlds/no-colima-nosudo-linux.json")
        }
        "no-colima-remote-sudo-linux" => {
            include_str!("../../../fixtures/worlds/no-colima-remote-sudo-linux.json")
        }
        "no-colima-old-linux" => include_str!("../../../fixtures/worlds/no-colima-old-linux.json"),
        "no-colima-no-lima-linux" => {
            include_str!("../../../fixtures/worlds/no-colima-no-lima-linux.json")
        }
        "no-colima-offline-linux" => {
            include_str!("../../../fixtures/worlds/no-colima-offline-linux.json")
        }
        "no-colima-brew" => include_str!("../../../fixtures/worlds/no-colima-brew.json"),
        "no-colima-nobrew" => include_str!("../../../fixtures/worlds/no-colima-nobrew.json"),
        // Not in the lists of names (the install table loads it by path), but the demo app offers it, and a packaged app has no fixtures.
        "no-colima-old-macos" => include_str!("../../../fixtures/worlds/no-colima-old-macos.json"),
        "busy-54-linux" => include_str!("../../../fixtures/worlds/busy-54-linux.json"),
        "engines-kiri" => include_str!("../../../fixtures/worlds/engines-kiri.json"),
        "engines-stopped" => include_str!("../../../fixtures/worlds/engines-stopped.json"),
        "engines-picker" => include_str!("../../../fixtures/worlds/engines-picker.json"),
        "desktop-only" => include_str!("../../../fixtures/worlds/desktop-only.json"),
        "desktop-only-linux" => include_str!("../../../fixtures/worlds/desktop-only-linux.json"),
        "orbstack-colima" => include_str!("../../../fixtures/worlds/orbstack-colima.json"),
        "orbstack-colima-linux" => {
            include_str!("../../../fixtures/worlds/orbstack-colima-linux.json")
        }
        "engines-picker-linux" => {
            include_str!("../../../fixtures/worlds/engines-picker-linux.json")
        }
        "engines-kiri-linux" => include_str!("../../../fixtures/worlds/engines-kiri-linux.json"),
        "engines-stopped-linux" => {
            include_str!("../../../fixtures/worlds/engines-stopped-linux.json")
        }
        "migrate" => include_str!("../../../fixtures/worlds/migrate.json"),
        "migrate-not-running" => include_str!("../../../fixtures/worlds/migrate-not-running.json"),
        "migrate-fail-one" => include_str!("../../../fixtures/worlds/migrate-fail-one.json"),
        "migrate-linux" => include_str!("../../../fixtures/worlds/migrate-linux.json"),
        "migrate-skipped-linux" => {
            include_str!("../../../fixtures/worlds/migrate-skipped-linux.json")
        }
        "migrate-low-disk-linux" => {
            include_str!("../../../fixtures/worlds/migrate-low-disk-linux.json")
        }
        "migrate-orbstack-linux" => {
            include_str!("../../../fixtures/worlds/migrate-orbstack-linux.json")
        }
        "migrate-both-linux" => include_str!("../../../fixtures/worlds/migrate-both-linux.json"),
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
    /// Loads a world by name (`busy-20`, `busy-20-linux`, …) or by path (a name with a `/` or ending in `.json`).
    pub fn load(name_or_path: &str) -> Result<World, String> {
        if name_or_path.contains('/') || name_or_path.ends_with(".json") {
            let text = std::fs::read_to_string(name_or_path)
                .map_err(|e| format!("Cannot read the world file {name_or_path}: {e}"))?;
            return Self::from_json(&text);
        }
        match embedded(name_or_path) {
            Some(text) => Self::from_json(text),
            None => Err(format!(
                "No world named {name_or_path}; the worlds are {}, and on a Linux host the same with -linux ({}); also {}, {}, {} and {}",
                WORLD_NAMES.join(", "),
                LINUX_WORLD_NAMES.join(", "),
                INSTALL_WORLD_NAMES.join(", "),
                CONNECTIONS_WORLD_NAMES.join(", "),
                MIGRATE_WORLD_NAMES.join(", "),
                ENGINE_WORLD_NAMES.join(", ")
            )),
        }
    }

    /// The world file itself (not a running world): by name (the Mac and `-linux` names; a Mac name on a Linux host gives the Linux
    /// variant, see [`world_for_host`]) or by path. The fake tools seed their engines from it.
    pub fn file(name_or_path: &str) -> Result<WorldFile, String> {
        let text = if name_or_path.contains('/') || name_or_path.ends_with(".json") {
            std::fs::read_to_string(name_or_path)
                .map_err(|e| format!("Cannot read the world file {name_or_path}: {e}"))?
        } else {
            embedded(&world_for_host(name_or_path))
                .ok_or_else(|| format!("No world named {name_or_path}"))?
                .to_string()
        };
        serde_json::from_str::<WorldFile>(&text)
            .map(WorldFile::expanded)
            .map_err(|e| format!("The world file is not valid: {e}"))
    }

    pub fn from_json(text: &str) -> Result<World, String> {
        let file: WorldFile =
            serde_json::from_str(text).map_err(|e| format!("The world file is not valid: {e}"))?;
        Ok(Self::from_file(file.expanded()))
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
            system: w.clone(),
            install: w.clone(),
            migration: w,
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
        OPEN_STREAMS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        std::thread::spawn(move || {
            let _open = OpenStream;
            if let Err(e) = body(&tx) {
                let _ = tx.send_blocking(Err(e));
            }
        });
        rx
    }

    /// Waits `d` inside a stream's thread, but wakes as soon as the receiver is dropped: a real engine ends a stream when its socket
    /// closes, not at the next tick, so a page that goes away must not leave a stream thread asleep for a whole interval.
    pub(crate) fn sleep_open<T>(&self, tx: &Sender<DeskResult<T>>, d: Duration) {
        let end = std::time::Instant::now() + d;
        while !tx.is_closed() {
            let left = end.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                break;
            }
            std::thread::sleep(left.min(Duration::from_millis(10)));
        }
    }
}

/// How many fake streams are open right now (logs, stats, events and the rest): one starts with the call that returns its receiver
/// and ends when its receiver is dropped or its body returns. A test that a page stops its streams when it goes reads this
/// before and after (the count is process-wide, so such a test runs alone).
pub fn open_streams() -> usize {
    OPEN_STREAMS.load(std::sync::atomic::Ordering::SeqCst)
}

static OPEN_STREAMS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

struct OpenStream;
impl Drop for OpenStream {
    fn drop(&mut self) {
        OPEN_STREAMS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}
