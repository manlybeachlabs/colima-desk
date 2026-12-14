//! [`LiveConnections`]: the [`desk_model::Connections`] client over the files of this computer.
//!
//! * the stored list: [`ConnectionStore`] (`connections.json`);
//! * the pick lists of the Add connection sheet: `~/.ssh/config`, kubeconfig files, Docker contexts;
//! * Test: behind the [`ConnectionTester`] trait. The SSH and Kubernetes transports implement it when they land; until then the
//!   default tester says "Not built yet" plainly;
//! * what is known of each target (reachability, versions, counts) comes from whoever polls them, through [`LiveConnections::record_status`];
//! * the activity log: [`ActivityLog`].
//!
//! Everything that depends on the person's home is a parameter ([`Environment`]), so tests run on a temporary home and never touch
//! `~/.ssh`, `~/.kube` or `~/.docker`.

use super::activity::ActivityLog;
use super::docker_contexts::{docker_config_dir, read_docker_contexts};
use super::kubeconfig::read_kubeconfig;
use super::ssh_config::read_ssh_hosts;
use super::store::ConnectionStore;
use async_trait::async_trait;
use chrono::Utc;
use desk_model::{
    ActivityEntry, ActivityResult, Connection, ConnectionStatus, DeskContext, DeskError,
    DeskResult, Kubeconfig, Machines, Reachability, SshHostEntry, TargetId, TargetKind, TestReport,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Where things are on this computer. Built by the app from the real environment, by tests from a temporary folder.
#[derive(Debug, Clone)]
pub struct Environment {
    /// The app's config folder (`connections.json` and `activity.jsonl` live here).
    pub config_dir: PathBuf,
    /// The person's home (`.ssh`, `.kube`, `.docker` are read from here).
    pub home: PathBuf,
    /// `KUBECONFIG`, when set.
    pub kubeconfig_env: Option<String>,
    /// `DOCKER_CONFIG`, when set.
    pub docker_config_env: Option<String>,
}

impl Environment {
    /// From the process environment. The config folder is `COLIMA_DESK_CONFIG_DIR`, else `$XDG_CONFIG_HOME/colima-desk`, else
    /// `~/.config/colima-desk`; the same on Linux and the Mac, so the app and `cdesk` always agree.
    pub fn from_process() -> Option<Self> {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let home = PathBuf::from(var("HOME")?);
        let config_dir = if let Some(d) = var("COLIMA_DESK_CONFIG_DIR") {
            PathBuf::from(d)
        } else if let Some(x) = var("XDG_CONFIG_HOME") {
            PathBuf::from(x).join("colima-desk")
        } else {
            home.join(".config").join("colima-desk")
        };
        Some(Self {
            config_dir,
            home,
            kubeconfig_env: var("KUBECONFIG"),
            docker_config_env: var("DOCKER_CONFIG"),
        })
    }
}

/// Tries a connection (the Test button). The transports implement this.
#[async_trait]
pub trait ConnectionTester: Send + Sync {
    async fn test(&self, connection: &Connection) -> DeskResult<TestReport>;
}

/// The tester until the transports land.
pub struct NoTester;

#[async_trait]
impl ConnectionTester for NoTester {
    async fn test(&self, _connection: &Connection) -> DeskResult<TestReport> {
        Err(DeskError::not_built_yet())
    }
}

pub struct LiveConnections {
    env: Environment,
    store: ConnectionStore,
    activity: ActivityLog,
    tester: Arc<dyn ConnectionTester>,
    machines: Option<Arc<dyn Machines>>,
    status: Mutex<HashMap<TargetId, Known>>,
}

/// What a poller found out about a target.
#[derive(Debug, Clone)]
pub struct Known {
    pub reachability: Reachability,
    pub engine_version: Option<String>,
    pub kube_version: Option<String>,
    pub containers: Option<u32>,
    pub pods: Option<u32>,
}

impl LiveConnections {
    pub fn new(env: Environment) -> Self {
        Self {
            store: ConnectionStore::new(&env.config_dir),
            activity: ActivityLog::new(&env.config_dir),
            env,
            tester: Arc::new(NoTester),
            machines: None,
            status: Mutex::new(HashMap::new()),
        }
    }

    pub fn with_tester(mut self, tester: Arc<dyn ConnectionTester>) -> Self {
        self.tester = tester;
        self
    }

    /// The Colima machines listed first in [`list`](desk_model::Connections::list).
    pub fn with_machines(mut self, machines: Arc<dyn Machines>) -> Self {
        self.machines = Some(machines);
        self
    }

    pub fn store(&self) -> &ConnectionStore {
        &self.store
    }

    pub fn activity_log(&self) -> &ActivityLog {
        &self.activity
    }

    /// The poller reports what it found; `list` shows it (`last_seen` is kept from the last time the target answered).
    pub fn record_status(&self, id: TargetId, known: Known) {
        self.status.lock().unwrap().insert(id, known);
    }

    /// Adds one line to the activity log. A log that cannot be written never fails the action it describes.
    pub fn log_action(
        &self,
        target: &Connection,
        action: impl Into<String>,
        result: ActivityResult,
    ) {
        let _ = self.activity.record(&ActivityEntry {
            time: Utc::now(),
            target: target.id(),
            target_name: target.name.clone(),
            action: action.into(),
            result,
        });
    }
}

#[async_trait]
impl desk_model::Connections for LiveConnections {
    async fn list(&self) -> DeskResult<Vec<ConnectionStatus>> {
        let mut out = vec![];
        if let Some(machines) = &self.machines {
            // A Colima machine is a target even when the store has no entry for it.
            for m in machines.list().await.unwrap_or_default() {
                let running = m.status == desk_model::MachineStatus::Running;
                let connection = Connection::new(
                    m.name.clone(),
                    TargetKind::Colima {
                        profile: m.name.clone(),
                    },
                );
                out.push(ConnectionStatus {
                    reachability: if running {
                        Reachability::Reachable { latency_ms: 1 }
                    } else {
                        Reachability::Unreachable {
                            error: DeskError::machine_not_running(&m.name),
                            since: Utc::now(),
                        }
                    },
                    connection,
                    engine_version: None,
                    // A machine with Kubernetes on: the window shows Pods and Services for it (ia-S19).
                    kube_version: m.kubernetes.then(|| "k3s".to_string()),
                    containers: None,
                    pods: None,
                    last_seen: running.then(Utc::now),
                });
            }
        }
        let known = self.status.lock().unwrap().clone();
        for connection in self.store.list()? {
            let k = known.get(&connection.id());
            out.push(ConnectionStatus {
                reachability: k
                    .map(|k| k.reachability.clone())
                    .unwrap_or(Reachability::Connecting),
                engine_version: k.and_then(|k| k.engine_version.clone()),
                kube_version: k.and_then(|k| k.kube_version.clone()),
                containers: k.and_then(|k| k.containers),
                pods: k.and_then(|k| k.pods),
                last_seen: k
                    .filter(|k| k.reachability.is_reachable())
                    .map(|_| Utc::now()),
                connection,
            });
        }
        Ok(out)
    }

    async fn add(&self, connection: Connection) -> DeskResult<TargetId> {
        let id = self.store.add(connection.clone())?;
        self.log_action(
            &connection,
            format!("Added connection {}", connection.name),
            ActivityResult::Ok,
        );
        Ok(id)
    }

    async fn update(&self, connection: Connection) -> DeskResult<()> {
        self.store.update(connection)
    }

    async fn test(&self, connection: &Connection) -> DeskResult<TestReport> {
        let result = self.tester.test(connection).await;
        let outcome = match &result {
            Ok(report) if report.reachability.is_reachable() => ActivityResult::Ok,
            Ok(report) => ActivityResult::Failed {
                message: match &report.reachability {
                    Reachability::Unreachable { error, .. } => error.plain_text(),
                    _ => "No answer yet".into(),
                },
            },
            Err(e) => ActivityResult::Failed {
                message: e.plain_text(),
            },
        };
        self.log_action(
            connection,
            format!("Tested connection {}", connection.name),
            outcome,
        );
        result
    }

    async fn remove(&self, target: &TargetId) -> DeskResult<()> {
        let existing = self.store.get(target)?;
        self.store.remove(target)?;
        self.status.lock().unwrap().remove(target);
        if let Some(c) = existing {
            self.log_action(
                &c,
                format!("Removed connection {}", c.name),
                ActivityResult::Ok,
            );
        }
        Ok(())
    }

    async fn ssh_hosts(&self) -> DeskResult<Vec<SshHostEntry>> {
        Ok(read_ssh_hosts(&self.env.home))
    }

    async fn kubeconfig(&self, path: Option<&str>) -> DeskResult<Kubeconfig> {
        read_kubeconfig(path, self.env.kubeconfig_env.as_deref(), &self.env.home)
    }

    async fn importable_docker_contexts(&self) -> DeskResult<Vec<DeskContext>> {
        let dir = docker_config_dir(self.env.docker_config_env.as_deref(), &self.env.home);
        Ok(read_docker_contexts(&dir)
            .iter()
            .map(|c| c.to_context())
            .collect())
    }

    async fn activity(&self, limit: usize) -> DeskResult<Vec<ActivityEntry>> {
        Ok(self.activity.read(limit))
    }
}
