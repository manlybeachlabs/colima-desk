//! Shared by the tests of durable operations: a fast manager over a temp folder, a session over a pipe, waiting for a condition.
#![allow(dead_code)]

use desk_model::*;
use desk_proto::pipe::pipe;
use desk_proto::*;
use deskd::agent::HostAgent;
use deskd::ops::{DurableOperations, OpManager, OpStore, OpsConfig};
use deskd::services::Services;
use futures_lite::future::block_on;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Short times, so a test does not wait seconds.
pub fn fast() -> OpsConfig {
    OpsConfig {
        tick: Duration::from_millis(10),
        heartbeat: Duration::from_millis(40),
        stale_after: Duration::from_millis(600),
        poll: Duration::from_millis(15),
        keep: chrono::Duration::hours(24),
        max_lines: 200,
        min_write_gap: Duration::ZERO,
    }
}

/// A manager over `dir`; two of them on one folder stand for two `deskd` processes of one host.
pub fn manager(dir: &Path) -> Arc<OpManager> {
    OpManager::new(OpStore::new(dir), fast())
}

pub fn peer() -> PeerInfo {
    PeerInfo {
        name: "test".into(),
        version: "0".into(),
    }
}

/// One session over a pipe: the agent serves `services`; dropping the client ends the stream.
pub fn session(services: Services) -> Client {
    let (server_in, app_out) = pipe();
    let (app_in, server_out) = pipe();
    let agent = Arc::new(HostAgent::new(services));
    std::thread::spawn(move || {
        let _ = serve(
            agent,
            ServerInfo {
                name: "deskd".into(),
                version: deskd::VERSION.into(),
            },
            server_in,
            server_out,
        );
    });
    let client = Client::start(app_in, app_out);
    block_on(client.hello(peer())).expect("hello");
    client
}

pub fn services_with(manager: &Arc<OpManager>) -> Services {
    Services {
        operations: Some(Arc::new(DurableOperations::new(manager.clone()))),
        ..Services::default()
    }
}

/// Polls `check` until it gives a value; panics with `what` after five seconds.
pub fn wait_for<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn op_state(manager: &OpManager, id: &str) -> Option<OperationState> {
    manager.get(id).map(|op| op.state)
}
