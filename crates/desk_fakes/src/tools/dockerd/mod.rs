// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `fake-dockerd`: a Docker Engine API (v1.47) on a unix socket, over a desk_fakes world. The same command line, socket protocol and
//! behaviour as the Swift `fake-dockerd`, so the live backend can be driven on Linux.
//!
//! ```text
//! fake-dockerd --socket <path> [--world <name|path> | --scenario <name>] [--profile <name>] [--remote <connection name>]
//!              [--cpus N] [--memory BYTES] [--state <file>] [--fail <name>]
//! ```
//!
//! Environment: `FAKE_DOCKER_SOCKET`, `FAKE_DOCKER_SCENARIO` (the world), `FAKE_DOCKER_TICK` (seconds between log lines and stats, default 1),
//! `FAKE_DOCKER_WARMUP` (seconds the engine refuses connections after it starts), `FAKE_DOCKER_BULK` (n extra volumes, 3n/8 extra networks),
//! `FAKE_DOCKER_FAIL` (reading this image, volume or container fails), `FAKE_DOCKER_IDLE_MINUTES` (leave after this long without a client, default 30).
//!
//! The content of the engine comes from the world file (`World::file`): the machine named by `--profile` (default `default`), or the
//! remote host named by `--remote`; a profile the world does not have is an empty engine. `--state` keeps the objects on disk after every
//! change; when it is read at the start, nothing is running (the machine was stopped meanwhile).

mod handler;
mod http;
mod json;
mod model;
mod shell;
mod state;
mod tar;
mod util;

use crate::{EngineContent, World, WorldFile};
use http::Activity;
use model::{Machine, Saved};
use state::{Engine, State};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

struct Args {
    list: Vec<String>,
}

impl Args {
    fn value(&self, name: &str) -> Option<String> {
        let i = self.list.iter().position(|a| a == name)?;
        self.list.get(i + 1).cloned()
    }
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// Builds the engine of a world: its content for one machine or remote host.
pub fn engine_for(
    world: &str,
    profile: &str,
    remote: Option<&str>,
    cpus: Option<i64>,
    memory: Option<i64>,
) -> Result<(State, bool), String> {
    let file: WorldFile = World::file(world)?;
    let empty = EngineContent::default();
    let (content, mut machine) = match remote {
        Some(name) => {
            let entry = file
                .remote
                .iter()
                .find(|r| r.connection.name == name)
                .ok_or_else(|| format!("the world {world} has no connection named {name}"))?;
            (
                &entry.content,
                Machine {
                    profile: name.to_string(),
                    cpus: 4,
                    memory: 6_442_450_944,
                    arch: if file.linux_host { "x86_64" } else { "aarch64" }.into(),
                },
            )
        }
        None => match file.machines.iter().find(|m| m.machine.name == profile) {
            Some(m) => (
                &m.content,
                Machine {
                    profile: profile.to_string(),
                    cpus: m.machine.cpus as i64,
                    memory: m.machine.memory_bytes,
                    arch: m.machine.arch.clone(),
                },
            ),
            None => (
                &empty,
                Machine {
                    profile: profile.to_string(),
                    cpus: 4,
                    memory: 6_442_450_944,
                    arch: if file.linux_host { "x86_64" } else { "aarch64" }.into(),
                },
            ),
        },
    };
    if let Some(c) = cpus {
        machine.cpus = c;
    }
    if let Some(m) = memory {
        machine.memory = m;
    }
    Ok((State::seeded(machine, content, &file), file.failing))
}

/// A fake engine served on a unix socket inside this process (what `fake-dockerd` serves, with no process of its own): for the tests of
/// the live clients, which then speak real HTTP to it. Dropping it stops its streams and removes the socket.
pub struct Served {
    socket: PathBuf,
    engine: Arc<Engine>,
}

impl Served {
    pub fn socket(&self) -> &std::path::Path {
        &self.socket
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        self.engine.stop_streams();
        let _ = std::fs::remove_file(&self.socket);
    }
}

/// Serves the engine of `profile` of a world (`engine_for`) on `socket`.
pub fn serve_in_process(
    world: &str,
    profile: &str,
    socket: &std::path::Path,
) -> Result<Served, String> {
    let (st, failing) = engine_for(world, profile, None, None, None)?;
    let engine = Arc::new(Engine {
        state: Mutex::new(st),
        cv: Condvar::new(),
        failing,
        fail_name: None,
        state_path: None,
        tick: Duration::from_millis(500),
    });
    let e = engine.clone();
    http::serve(
        socket,
        vec![
            ("Api-Version".to_string(), json::API_VERSION.to_string()),
            ("Ostype".to_string(), "linux".to_string()),
        ],
        None,
        Arc::new(Activity::new()),
        move |req, conn| handler::handle(&e, req, conn),
    )
    .map_err(|e| e.to_string())?;
    Ok(Served {
        socket: socket.to_path_buf(),
        engine,
    })
}

pub fn main() -> i32 {
    let args = Args {
        list: std::env::args().skip(1).collect(),
    };
    let Some(socket) = args.value("--socket").or_else(|| env("FAKE_DOCKER_SOCKET")) else {
        eprintln!("usage: fake-dockerd --socket <path> [--world name] [--profile name]");
        return 2;
    };
    let scenario = args
        .value("--world")
        .or_else(|| args.value("--scenario"))
        .or_else(|| env("FAKE_DOCKER_SCENARIO"))
        .unwrap_or_else(|| "empty".into());
    let profile = args.value("--profile").unwrap_or_else(|| "default".into());
    let cpus = args.value("--cpus").and_then(|v| v.parse().ok());
    let memory = args.value("--memory").and_then(|v| v.parse().ok());
    let (mut st, failing) = match engine_for(
        &scenario,
        &profile,
        args.value("--remote").as_deref(),
        cpus,
        memory,
    ) {
        Ok(x) => x,
        Err(e) => {
            eprintln!(
                "unknown scenario {scenario}: {e}; known: {}",
                crate::WORLD_NAMES.join(", ")
            );
            return 2;
        }
    };
    let fail_name = args.value("--fail").or_else(|| env("FAKE_DOCKER_FAIL"));
    if let Some(n) = env("FAKE_DOCKER_BULK")
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|n| *n > 0)
    {
        st.add_bulk(n, n * 3 / 8);
    }
    let state_path = args.value("--state").map(PathBuf::from);
    if let Some(path) = &state_path {
        if let Some(saved) = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Saved>(&b).ok())
        {
            st.restore(saved);
        }
    }
    let tick = env("FAKE_DOCKER_TICK")
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(1.0)
        .max(0.001);
    let engine = Arc::new(Engine {
        state: Mutex::new(st),
        cv: Condvar::new(),
        failing,
        fail_name: fail_name.filter(|n| !n.is_empty()),
        state_path,
        tick: Duration::from_secs_f64(tick),
    });
    engine.persist();
    let activity = Arc::new(Activity::new());
    let warm = env("FAKE_DOCKER_WARMUP")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|w| *w > 0.0)
        .map(|w| Instant::now() + Duration::from_secs_f64(w));
    let headers = vec![
        ("Api-Version".to_string(), json::API_VERSION.to_string()),
        ("Docker-Experimental".to_string(), "false".to_string()),
        ("Ostype".to_string(), "linux".to_string()),
        (
            "Server".to_string(),
            format!("Docker/{} (linux)", json::SERVER_VERSION),
        ),
    ];
    let socket_path = PathBuf::from(&socket);
    let served = {
        let engine = engine.clone();
        http::serve(
            &socket_path,
            headers,
            warm,
            activity.clone(),
            move |req, conn| handler::handle(&engine, req, conn),
        )
    };
    if let Err(e) = served {
        eprintln!("fake-dockerd: {e}");
        return 1;
    }
    // The ticker: one log line per running container every tick.
    {
        let engine = engine.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(engine.tick);
            engine.with(State::tick_logs);
        });
    }
    println!("fake-dockerd ready on {socket} scenario={scenario}");
    // Orphan guard: leave when the socket file is gone (machine stopped, folder removed) or after FAKE_DOCKER_IDLE_MINUTES
    // (default 30) without any client.
    let idle = Duration::from_secs_f64(
        env("FAKE_DOCKER_IDLE_MINUTES")
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(30.0)
            * 60.0,
    );
    loop {
        std::thread::sleep(Duration::from_secs(1));
        if !socket_path.exists() || !activity.is_active(idle) {
            engine.stop_streams();
            engine.persist();
            return 0;
        }
    }
}

#[cfg(test)]
mod tests;
