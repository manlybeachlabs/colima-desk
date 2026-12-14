//! Connections (new in v0.3), the operation queue, settings and the system client.

use crate::docker::{disk_usage_of, engine_info_of};
use crate::state::*;
use crate::World;
use async_channel::Receiver;
use async_trait::async_trait;
use desk_model::*;

fn status_of(i: &Inner, n: &Node) -> ConnectionStatus {
    let reach = i.reach_of(n);
    let up = reach.is_reachable();
    let kube = matches!(n.conn.kind, TargetKind::Kube { .. });
    ConnectionStatus {
        connection: n.conn.clone(),
        engine_version: if up && !kube {
            Some(
                n.engine_info
                    .as_ref()
                    .map(|e| e.version.clone())
                    .unwrap_or_else(|| "28.4.0".into()),
            )
        } else {
            None
        },
        // A Colima machine with Kubernetes on says so with a version: the window shows Pods and Services for it (ia-S19).
        kube_version: match &n.machine {
            _ if kube => n.kube_version.clone(),
            Some((m, _)) if m.kubernetes => Some(
                n.kube_version
                    .clone()
                    .unwrap_or_else(|| "v1.31.4+k3s1".into()),
            ),
            _ => None,
        },
        containers: (up && !kube).then_some(n.content.containers.len() as u32),
        pods: (up && kube).then_some(n.content.pods.len() as u32),
        last_seen: if up { Some(i.now) } else { n.last_seen },
        reachability: reach,
    }
}

/// What a Test says about a connection that is not stored yet: hosts whose name says they are down time out, the rest answer.
fn scripted_test(i: &Inner, c: &Connection) -> DeskResult<TestReport> {
    let down = |text: &str| {
        ["down", "unreachable", "offline"]
            .iter()
            .any(|w| text.contains(w))
    };
    match &c.kind {
        TargetKind::Docker { endpoint } => {
            let host = match endpoint {
                DockerEndpoint::Unix { path } => path.clone(),
                DockerEndpoint::Ssh { destination, .. } => destination.host.clone(),
                DockerEndpoint::Tcp { url, .. } => url.clone(),
            };
            if down(&host) {
                return Ok(TestReport {
                    reachability: Reachability::Unreachable {
                        error: DeskError::new(
                            ErrorCode::Timeout,
                            "Connection timed out after 10 s",
                        )
                        .with_recovery("Check that the host is on and reachable, then press Test"),
                        since: i.now,
                    },
                    engine: None,
                    kube_version: None,
                    namespaces: vec![],
                });
            }
            Ok(TestReport {
                reachability: Reachability::Reachable { latency_ms: 25 },
                engine: Some(EngineInfo {
                    version: "28.4.0".into(),
                    api_version: "1.51".into(),
                    os: "Ubuntu 24.04.3 LTS".into(),
                    kernel: "6.8.0-79-generic".into(),
                    containers: 0,
                    running: 0,
                    images: 0,
                }),
                kube_version: None,
                namespaces: vec![],
            })
        }
        TargetKind::Kube { context, .. } => {
            let ctx = i
                .kubeconfig
                .contexts
                .iter()
                .find(|k| &k.name == context)
                .ok_or_else(|| {
                    DeskError::invalid_input(format!(
                        "No context {context} in {}",
                        i.kubeconfig.path
                    ))
                })?;
            if ctx.auth_expired {
                return Ok(TestReport {
                    reachability: Reachability::Unreachable {
                        error: DeskError::kube_auth_expired(context),
                        since: i.now,
                    },
                    engine: None,
                    kube_version: None,
                    namespaces: vec![],
                });
            }
            Ok(TestReport {
                reachability: Reachability::Reachable { latency_ms: 50 },
                engine: None,
                kube_version: Some("v1.32.0".into()),
                namespaces: vec!["default".into(), "kube-system".into()],
            })
        }
        TargetKind::Colima { profile } => Err(DeskError::machine_not_found(profile)),
    }
}

#[async_trait]
impl Connections for World {
    async fn list(&self) -> DeskResult<Vec<ConnectionStatus>> {
        self.with(|i| {
            i.check()?;
            let mut out = Vec::new();
            for n in &i.nodes {
                out.push(status_of(i, n));
                // A Colima machine with Kubernetes on is a Kubernetes target too.
                if let (TargetKind::Colima { profile }, Some((m, _))) = (&n.conn.kind, &n.machine) {
                    if m.kubernetes {
                        let ctx = colima_kube_context(profile);
                        let mut st = status_of(i, n);
                        st.connection = Connection::new(
                            format!("{ctx} (Kubernetes)"),
                            TargetKind::Kube {
                                kubeconfig: DEFAULT_KUBECONFIG.into(),
                                context: ctx,
                                namespace: None,
                            },
                        );
                        st.engine_version = None;
                        st.containers = None;
                        st.pods = Some(n.content.pods.len() as u32);
                        st.kube_version = n.kube_version.clone();
                        out.push(st);
                    }
                }
            }
            Ok(out)
        })
    }

    async fn add(&self, connection: Connection) -> DeskResult<TargetId> {
        self.with(|i| {
            i.check()?;
            let id = connection.id();
            if matches!(connection.kind, TargetKind::Colima { .. }) {
                return Err(DeskError::unsupported(
                    "Adding a Colima machine here",
                    &connection.name,
                ));
            }
            if i.find(&id).is_ok() {
                return Err(DeskError::invalid_input(format!(
                    "{} is already in the list",
                    connection.name
                )));
            }
            if connection.name.trim().is_empty() {
                return Err(DeskError::invalid_input("A connection needs a name"));
            }
            let report = scripted_test(i, &connection)?;
            let kube = matches!(connection.kind, TargetKind::Kube { .. });
            i.nodes.push(Node {
                conn: connection.clone(),
                reach: report.reachability,
                last_seen: Some(i.now),
                engine_info: report.engine,
                kube_version: report.kube_version,
                namespaces: report.namespaces,
                content: Default::default(),
                machine: None,
            });
            let idx = i.nodes.len() - 1;
            i.record(
                idx,
                format!(
                    "Added {} {}",
                    if kube { "cluster" } else { "host" },
                    connection.name
                ),
                ActivityResult::Ok,
            );
            Ok(id)
        })
    }

    async fn update(&self, connection: Connection) -> DeskResult<()> {
        self.with(|i| {
            i.check()?;
            let idx = i.find(&connection.id())?;
            if i.nodes[idx].is_colima() {
                return Err(DeskError::unsupported("Editing", i.nodes[idx].name()));
            }
            i.nodes[idx].conn = connection;
            Ok(())
        })
    }

    async fn test(&self, connection: &Connection) -> DeskResult<TestReport> {
        self.with(|i| {
            i.check()?;
            if let Ok(idx) = i.find(&connection.id()) {
                let n = &i.nodes[idx];
                let st = status_of(i, n);
                return Ok(TestReport {
                    reachability: st.reachability,
                    engine: if st.engine_version.is_some() {
                        engine_info_of(i, &n.id()).ok()
                    } else {
                        None
                    },
                    kube_version: n.kube_version.clone(),
                    namespaces: n.namespaces.clone(),
                });
            }
            scripted_test(i, connection)
        })
    }

    async fn remove(&self, target: &TargetId) -> DeskResult<()> {
        self.with(|i| {
            i.check()?;
            let idx = i.find(target)?;
            if i.nodes[idx].is_colima() {
                return Err(DeskError::unsupported("Removing", i.nodes[idx].name())
                    .with_recovery("Delete the machine on the Machines page"));
            }
            i.record(
                idx,
                format!("Removed connection {}", i.nodes[idx].name()),
                ActivityResult::Ok,
            );
            i.nodes.remove(idx);
            Ok(())
        })
    }

    async fn ssh_hosts(&self) -> DeskResult<Vec<SshHostEntry>> {
        self.with(|i| i.check().map(|_| i.ssh_hosts.clone()))
    }

    async fn kubeconfig(&self, path: Option<&str>) -> DeskResult<Kubeconfig> {
        self.with(|i| {
            i.check()?;
            match path {
                Some(p) if p != i.kubeconfig.path => {
                    Err(DeskError::invalid_input(format!("No kubeconfig at {p}")))
                }
                _ => Ok(i.kubeconfig.clone()),
            }
        })
    }

    async fn importable_docker_contexts(&self) -> DeskResult<Vec<DeskContext>> {
        self.with(|i| {
            i.check()?;
            Ok(i.docker_contexts
                .iter()
                .filter(|c| {
                    DockerEndpoint::parse(&c.endpoint)
                        .filter(|e| !matches!(e, DockerEndpoint::Unix { .. }))
                        .is_some_and(|e| i.find(&TargetId::docker(&e)).is_err())
                })
                .cloned()
                .collect())
        })
    }

    async fn activity(&self, limit: usize) -> DeskResult<Vec<ActivityEntry>> {
        self.with(|i| {
            i.check()?;
            Ok(i.activity.iter().rev().take(limit).cloned().collect())
        })
    }
}

#[async_trait]
impl Operations for World {
    async fn current(&self) -> Vec<DeskOperation> {
        self.with(|i| i.operations.clone())
    }

    fn updates(&self) -> Receiver<Vec<DeskOperation>> {
        let (tx, rx) = async_channel::unbounded();
        self.with(|i| {
            let _ = tx.try_send(i.operations.clone());
            i.listeners.push(tx);
        });
        rx
    }

    async fn cancel(&self, id: &str) -> DeskResult<()> {
        self.with(|i| {
            i.check()?;
            let o = i
                .op_mut(id)
                .ok_or_else(|| DeskError::invalid_input(format!("No operation {id}")))?;
            if o.state.is_finished() {
                return Ok(());
            }
            o.state = OperationState::Cancelled;
            o.error = Some(DeskError::cancelled("Cancelled"));
            i.publish();
            Ok(())
        })
    }
}

#[async_trait]
impl Settings for World {
    async fn load(&self) -> DeskResult<DeskSettings> {
        self.with(|i| i.check().map(|_| i.settings.clone()))
    }

    async fn save(&self, settings: DeskSettings) -> DeskResult<()> {
        self.with(|i| {
            i.check()?;
            i.settings = settings;
            Ok(())
        })
    }

    async fn launch_at_login(&self) -> DeskResult<bool> {
        self.with(|i| i.check().map(|_| i.login_item))
    }

    async fn set_launch_at_login(&self, on: bool) -> DeskResult<()> {
        self.with(|i| {
            i.check()?;
            i.login_item = on;
            Ok(())
        })
    }
}

#[async_trait]
impl System for World {
    async fn colima_path(&self) -> DeskResult<Option<String>> {
        self.with(|i| {
            i.check().map(|_| {
                i.colima_installed
                    .then(|| "/opt/homebrew/bin/colima".to_string())
            })
        })
    }

    async fn host_resources(&self) -> DeskResult<HostResources> {
        self.with(|i| i.check().map(|_| i.host))
    }

    async fn engine_info(&self, target: &TargetId) -> DeskResult<EngineInfo> {
        self.with(|i| engine_info_of(i, target))
    }

    async fn disk_usage(&self, target: &TargetId) -> DeskResult<DiskUsage> {
        self.with(|i| disk_usage_of(i, target))
    }

    async fn docker_contexts(&self) -> DeskResult<Vec<DeskContext>> {
        self.with(|i| {
            i.check().map(|_| {
                i.docker_contexts
                    .iter()
                    .filter(|c| c.endpoint.starts_with("unix://"))
                    .cloned()
                    .collect()
            })
        })
    }

    async fn socket_exists(&self, path: &str) -> bool {
        self.with(|i| path != "/var/run/docker.sock" || i.system_socket_there)
    }

    async fn use_docker_context(&self, name: &str) -> DeskResult<()> {
        self.with(|i| {
            i.check()?;
            if !i.docker_contexts.iter().any(|c| c.name == name) {
                return Err(DeskError::invalid_input(format!(
                    "No Docker context {name}"
                )));
            }
            for c in i.docker_contexts.iter_mut() {
                c.is_current = c.name == name;
            }
            Ok(())
        })
    }
}
