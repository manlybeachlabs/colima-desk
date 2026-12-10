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
use std::sync::Arc;
use std::time::Instant;

pub struct AppConnections {
    env: AppEnv,
    inner: LiveConnections,
    agents: Arc<AgentTargets>,
    ssh: SshOptions,
}

impl AppConnections {
    pub fn new(
        env: &AppEnv,
        machines: Arc<dyn Machines>,
        tester: Arc<dyn ConnectionTester>,
        agents: Arc<AgentTargets>,
        ssh: SshOptions,
    ) -> Self {
        Self {
            inner: LiveConnections::new(env.connections_environment())
                .with_machines(machines)
                .with_tester(tester),
            env: env.clone(),
            agents,
            ssh,
        }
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
        self.inner.remove(target).await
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
