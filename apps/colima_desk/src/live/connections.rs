// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The connection list the target chip reads: the engines this computer already has (system Docker, rootless Docker, Podman, Docker
//! contexts), the Colima machines, and every saved connection. The saved ones and the pick lists come from
//! `desk_core::connections::LiveConnections`; the local engines come from discovery and are never saved (so they cannot be removed).
//! `Test` really connects: it asks the engine for its version over the same transport the target would use.

use super::engines::LiveEngines;
use super::facts;
use crate::env::AppEnv;
use async_trait::async_trait;
use chrono::Utc;
use desk_core::agent::AgentTargets;
use desk_core::connections::{ConnectionTester, LiveConnections};
use desk_core::discover::{discover, Source};
use desk_core::docker::http::DockerEngine;
use desk_core::ssh::SshOptions;
use desk_model::*;
use desk_platform::secrets::{connection_secret_key, SecretStore};
use std::sync::Arc;
use std::time::Instant;

/// The secrets a connection can have in the system's store.
const SECRET_NAMES: [&str; 2] = ["tls-key-passphrase", "token"];

pub struct AppConnections {
    env: AppEnv,
    inner: LiveConnections,
    agents: Arc<AgentTargets>,
    ssh: SshOptions,
    secrets: Arc<dyn SecretStore>,
}

impl AppConnections {
    pub fn new(
        env: &AppEnv,
        machines: Arc<dyn Machines>,
        tester: Arc<dyn ConnectionTester>,
        agents: Arc<AgentTargets>,
        ssh: SshOptions,
        secrets: Arc<dyn SecretStore>,
    ) -> Self {
        Self {
            inner: LiveConnections::new(env.connections_environment())
                .with_machines(machines)
                .with_tester(tester),
            env: env.clone(),
            agents,
            ssh,
            secrets,
        }
    }

    /// Removing a connection deletes the secrets it used (`desk_platform::secrets::connection_secret_key`): the store of this system
    /// is blocking, so it is asked on its own thread.
    async fn forget_secrets(&self, target: &TargetId) {
        let secrets = self.secrets.clone();
        let id = target.as_str().to_string();
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            for name in SECRET_NAMES {
                let _ = secrets.delete(&connection_secret_key(&id, name));
            }
            let _ = tx.send_blocking(());
        });
        let _ = rx.recv().await;
    }

    /// Every saved SSH host gets a route to its agent: with no agent installed the route falls back to Docker over `ssh` by itself, so
    /// this is safe for every host and picks up a host added a moment ago.
    fn attach_agents(&self, list: &[ConnectionStatus]) {
        for status in list {
            let id = status.connection.id();
            if self.agents.route(&id).is_some() {
                continue;
            }
            if let Some(endpoint) = super::ssh_endpoint(&status.connection) {
                self.agents
                    .attach(id, Arc::new(super::dialer(endpoint, self.ssh.clone())));
            }
        }
    }

    /// The engines of this computer that are not Colima machines (those come from `colima list`).
    async fn local_engines(&self) -> Vec<ConnectionStatus> {
        discover(self.env.discover_env())
            .await
            .into_iter()
            .filter(|e| e.source != Source::Colima)
            .map(|e| ConnectionStatus {
                connection: Connection::new(e.target.name, e.target.kind),
                reachability: e.reachability,
                engine_version: None,
                kube_version: None,
                containers: None,
                pods: None,
                last_seen: None,
            })
            .collect()
    }

    fn is_local(target: &TargetId) -> bool {
        target.as_str().starts_with("docker/unix://") || target.as_str().starts_with("colima/")
    }
}

#[async_trait]
impl Connections for AppConnections {
    async fn list(&self) -> DeskResult<Vec<ConnectionStatus>> {
        let mut out = self.local_engines().await;
        let rest = self.inner.list().await?;
        self.attach_agents(&rest);
        // A socket the person also saved as a connection shows once.
        out.retain(|l| !rest.iter().any(|r| r.connection.id() == l.connection.id()));
        out.extend(rest);
        Ok(out)
    }
    async fn add(&self, connection: Connection) -> DeskResult<TargetId> {
        self.inner.add(connection).await
    }
    async fn update(&self, connection: Connection) -> DeskResult<()> {
        self.inner.update(connection).await
    }
    async fn test(&self, connection: &Connection) -> DeskResult<TestReport> {
        self.inner.test(connection).await
    }
    async fn remove(&self, target: &TargetId) -> DeskResult<()> {
        if Self::is_local(target) && self.inner.store().get(target)?.is_none() {
            return Err(DeskError::new(
                ErrorCode::InvalidInput,
                "This engine is found on this computer, so it cannot be removed here",
            )
            .with_recovery("Stop or uninstall the engine to make it go away"));
        }
        let removed = self.inner.remove(target).await;
        if removed.is_ok() {
            self.forget_secrets(target).await;
        }
        removed
    }
    async fn ssh_hosts(&self) -> DeskResult<Vec<SshHostEntry>> {
        self.inner.ssh_hosts().await
    }
    async fn kubeconfig(&self, path: Option<&str>) -> DeskResult<Kubeconfig> {
        self.inner.kubeconfig(path).await
    }
    async fn importable_docker_contexts(&self) -> DeskResult<Vec<DeskContext>> {
        self.inner.importable_docker_contexts().await
    }
    async fn activity(&self, limit: usize) -> DeskResult<Vec<ActivityEntry>> {
        self.inner.activity(limit).await
    }
}

/// The Test button: a Docker endpoint answers `/version`; a Kubernetes context lists its namespaces.
pub struct EngineTester {
    engines: Arc<LiveEngines>,
    kube: Arc<dyn Kube>,
}

impl EngineTester {
    pub fn new(engines: Arc<LiveEngines>, kube: Arc<dyn Kube>) -> Self {
        Self { engines, kube }
    }
}

fn unreachable(error: DeskError) -> TestReport {
    TestReport {
        reachability: Reachability::Unreachable {
            error,
            since: Utc::now(),
        },
        engine: None,
        kube_version: None,
        namespaces: vec![],
    }
}

#[async_trait]
impl ConnectionTester for EngineTester {
    async fn test(&self, connection: &Connection) -> DeskResult<TestReport> {
        let started = Instant::now();
        match &connection.kind {
            TargetKind::Docker { endpoint } => {
                let transport = match self.engines.remote_transport(endpoint) {
                    Ok(t) => t,
                    Err(error) => return Ok(unreachable(error)),
                };
                let engine = DockerEngine::new(transport);
                match facts::engine_info(&engine).await {
                    Ok(info) => Ok(TestReport {
                        reachability: Reachability::Reachable {
                            latency_ms: started.elapsed().as_millis().min(u32::MAX as u128) as u32,
                        },
                        engine: Some(info),
                        kube_version: None,
                        namespaces: vec![],
                    }),
                    Err(error) => Ok(unreachable(error)),
                }
            }
            TargetKind::Kube { .. } => match self.kube.namespaces(&connection.id()).await {
                Ok(namespaces) => Ok(TestReport {
                    reachability: Reachability::Reachable {
                        latency_ms: started.elapsed().as_millis().min(u32::MAX as u128) as u32,
                    },
                    engine: None,
                    kube_version: None,
                    namespaces,
                }),
                Err(error) => Ok(unreachable(error)),
            },
            TargetKind::Colima { .. } => Err(DeskError::new(
                ErrorCode::InvalidInput,
                "A Colima machine is found by Colima, so it needs no test",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_fakes::World;
    use desk_platform::secrets::MemorySecrets;
    use std::collections::BTreeMap;
    use std::os::unix::net::UnixListener;

    struct NoTest;
    #[async_trait]
    impl ConnectionTester for NoTest {
        async fn test(&self, _: &Connection) -> DeskResult<TestReport> {
            Err(DeskError::not_built_yet())
        }
    }

    struct Rig {
        dir: tempfile::TempDir,
        secrets: Arc<MemorySecrets>,
        connections: AppConnections,
        _engine: UnixListener,
    }

    fn rig() -> Rig {
        // A short folder: a unix socket path is limited to about 100 bytes.
        let dir = tempfile::Builder::new()
            .prefix("cd-")
            .tempdir_in("/tmp")
            .unwrap();
        let socket = dir.path().join("docker.sock");
        let engine = UnixListener::bind(&socket).unwrap();
        let vars: BTreeMap<String, String> = [
            ("HOME", dir.path().join("h")),
            ("COLIMA_HOME", dir.path().join("c")),
            ("XDG_RUNTIME_DIR", dir.path().join("r")),
            ("DESK_SYSTEM_DOCKER_SOCKET", socket),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string_lossy().to_string()))
        .collect();
        let env = AppEnv::from_vars(vars).unwrap();
        let secrets = Arc::new(MemorySecrets::new());
        let machines = World::load("busy-20").unwrap().clients().machines;
        let connections = AppConnections::new(
            &env,
            machines,
            Arc::new(NoTest),
            AgentTargets::new(),
            SshOptions::default(),
            secrets.clone(),
        );
        Rig {
            dir,
            secrets,
            connections,
            _engine: engine,
        }
    }

    fn ssh_connection() -> Connection {
        Connection::new(
            "prod-1",
            TargetKind::Docker {
                endpoint: DockerEndpoint::parse("ssh://deploy@prod-1").unwrap(),
            },
        )
    }

    #[test]
    fn case_wire_13_the_list_has_the_local_engine_the_machines_and_the_saved_connections() {
        let r = rig();
        futures_lite::future::block_on(async {
            r.connections.add(ssh_connection()).await.unwrap();
            let names: Vec<String> = r
                .connections
                .list()
                .await
                .unwrap()
                .into_iter()
                .map(|s| s.connection.name)
                .collect();
            // The local engine first, then the Colima machines of the fake world, then the saved host.
            assert_eq!(
                names.first().map(String::as_str),
                Some("Docker"),
                "{names:?}"
            );
            assert!(names.contains(&"default".to_string()), "{names:?}");
            assert_eq!(
                names.last().map(String::as_str),
                Some("prod-1"),
                "{names:?}"
            );
        });
        let _ = &r.dir;
    }

    #[test]
    fn case_wire_14_an_engine_found_on_this_computer_cannot_be_removed_here() {
        let r = rig();
        let error = futures_lite::future::block_on(r.connections.remove(&TargetId::new(format!(
            "docker/unix://{}",
            r.dir.path().join("docker.sock").display()
        ))))
        .unwrap_err();
        assert!(
            error.message.contains("cannot be removed here"),
            "{}",
            error.message
        );
    }

    #[test]
    fn case_wire_15_removing_a_connection_deletes_the_secrets_it_used() {
        let r = rig();
        futures_lite::future::block_on(async {
            let id = r.connections.add(ssh_connection()).await.unwrap();
            let key = connection_secret_key(id.as_str(), "tls-key-passphrase");
            r.secrets.set(&key, "hunter2").unwrap();
            let other = connection_secret_key("docker/ssh://other", "token");
            r.secrets.set(&other, "keep me").unwrap();
            r.connections.remove(&id).await.unwrap();
            assert_eq!(r.secrets.get(&key).unwrap(), None);
            assert_eq!(r.secrets.get(&other).unwrap().as_deref(), Some("keep me"));
        });
    }
}
