//! Durable operations (AGT-004). A long action (an image pull, a machine start, a prune) runs on the host in a worker that belongs to the
//! `deskd` process, not to the SSH session. Its progress and result are one small state file under the agent's data folder, so when the
//! link drops and returns, a new `deskd serve` reads the files and the app sees the progress again. Spec: `docs/spec-agent.md`, "Durable
//! operations". Cases: `docs/test-cases-agent-ops.md` (`CASE-OPS-*`).
//!
//! * [`store`]: the state files;
//! * [`manager`]: [`OpManager`], the workers;
//! * [`host`]: [`OpsHost`] and [`OpRequest`], what the app can start (pull, prune, machine actions);
//! * [`DurableOperations`]: the `desk_model::Operations` client over the folder.

pub mod host;
pub mod manager;
pub mod store;

pub use host::{OpRequest, OpsHost};
pub use manager::{OpHandle, OpManager, OpSpec, OpsConfig};
pub use store::{OpRecord, OpStore};

use async_channel::Receiver;
use async_trait::async_trait;
use desk_model::*;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// The folder of state files: `$DESKD_DATA_DIR/ops`, else `$XDG_DATA_HOME/deskd/ops`, else `$HOME/.local/share/deskd/ops`.
pub fn data_dir(var: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |name: &str| var(name).filter(|v| !v.is_empty());
    let base = if let Some(dir) = set("DESKD_DATA_DIR") {
        PathBuf::from(dir)
    } else if let Some(dir) = set("XDG_DATA_HOME") {
        PathBuf::from(dir).join("deskd")
    } else {
        PathBuf::from(set("HOME")?).join(".local/share/deskd")
    };
    Some(base.join("ops"))
}

static PROCESS: OnceLock<Option<Arc<OpManager>>> = OnceLock::new();

/// The manager of this process, over [`data_dir`] of the environment (none when the host has no home to write to). `deskd serve` uses
/// it, and `main` waits on it after the stream ends.
pub fn process_manager(var: &dyn Fn(&str) -> Option<String>) -> Option<Arc<OpManager>> {
    PROCESS
        .get_or_init(|| {
            data_dir(var).map(|dir| OpManager::new(OpStore::new(dir), OpsConfig::default()))
        })
        .clone()
}

/// After the stream ended: lets the operations of this process finish (they were started for the app, which may be back later), up to
/// `grace`. True when none runs now.
pub fn finish_running(grace: Duration) -> bool {
    match PROCESS.get().and_then(Option::as_ref) {
        Some(manager) => manager.wait_idle(grace),
        None => true,
    }
}

/// The queue of long operations of this host, read from the folder, so it shows the operations of every `deskd` process of the host.
#[derive(Clone)]
pub struct DurableOperations {
    manager: Arc<OpManager>,
}

impl DurableOperations {
    pub fn new(manager: Arc<OpManager>) -> Self {
        Self { manager }
    }

    pub fn manager(&self) -> &Arc<OpManager> {
        &self.manager
    }
}

#[async_trait]
impl Operations for DurableOperations {
    async fn current(&self) -> Vec<DeskOperation> {
        self.manager.current()
    }

    fn updates(&self) -> Receiver<Vec<DeskOperation>> {
        self.manager.updates()
    }

    async fn cancel(&self, id: &str) -> DeskResult<()> {
        self.manager.cancel(id)
    }
}
