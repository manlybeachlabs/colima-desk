//! The live clients of `cdesk`: the adapters of `desk_core` over the process environment, wrapped by `DeskClients::live` so long actions
//! run as operations. What `desk_core` has no adapter for yet (the connection list, Settings, System) is answered here over the same files.

use crate::contexts;
use async_channel::Receiver;
use async_trait::async_trait;
use desk_core::backend::{thread_spawner, Backend, BackendConfig, DeskClientsLive};
use desk_core::colima::ColimaMachines;
use desk_core::discover::{discover, DiscoverEnv};
use desk_core::docker::archive::DockerArchive;
use desk_core::docker::containers::{DockerContainers, EngineSource};
use desk_core::docker::http::DockerEngine;
use desk_core::docker::images::{CurlHub, DockerImages, HubClient, HubResponse, OfflineHub};
use desk_core::docker::networks::DockerNetworks;
use desk_core::docker::stats::DockerStats;
use desk_core::docker::transport::UnixTransport;
use desk_core::docker::volumes::DockerVolumes;
use desk_core::kube::{KubeAdapter, KubeConfig};
use desk_model::clients::{EventStream, Exec, Kube as _, Logs, TerminalSession};
use desk_model::*;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// The clients over the process environment.
pub fn make(_world: Option<&str>) -> DeskResult<DeskClients> {
    live(std::env::vars().collect())
}

pub fn live(env: BTreeMap<String, String>) -> DeskResult<DeskClients> {
    let engines: Arc<dyn EngineSource> = Arc::new(LocalEngines::new(&env));
    let hub: Arc<dyn HubClient> = match env
        .get("DESK_FAKE_HUB")
        .map(|v| v.to_lowercase())
        .as_deref()
    {
        Some("canned") => Arc::new(CannedHub),
        Some("offline") => Arc::new(OfflineHub),
        _ => Arc::new(CurlHub),
    };
    let containers = Arc::new(DockerContainers::new(engines.clone()));
    let colima = ColimaMachines::new(env.clone());
    let kube = kube_client(&env, &colima);
    let system = Arc::new(LocalSystem {
        env: env.clone(),
        colima: colima.clone(),
    });
    let engine = DeskClients {
        machines: Arc::new(colima),
        containers: containers.clone(),
        exec: Arc::new(ExecMux {
            docker: containers.clone(),
            kube: kube.exec.clone(),
        }),
        logs: Arc::new(LogsMux {
            docker: containers,
            kube: kube.logs.clone(),
        }),
        stats: Arc::new(DockerStats::new(engines.clone())),
        archive: Arc::new(DockerArchive::new(engines.clone())),
        images: Arc::new(DockerImages::new(engines.clone(), hub)),
        volumes: Arc::new(DockerVolumes::new(engines.clone())),
        networks: Arc::new(DockerNetworks::new(engines)),
        kube: kube.kube.clone(),
        connections: system.clone(),
        operations: Arc::new(NoOperations),
        settings: system.clone(),
        system,
    };
    let backend = Backend::new(engine, thread_spawner(), BackendConfig::default());
    Ok(DeskClients::live(&backend))
}

struct KubeClients {
    kube: Arc<dyn desk_model::Kube>,
    exec: Arc<dyn Exec>,
    logs: Arc<dyn Logs>,
}

/// kubectl from the PATH; without it, reads and deletes go through `colima ssh -- sudo k3s kubectl` (kube-engine S14, S15) and a port forward
/// says kubectl is missing.
fn kube_client(env: &BTreeMap<String, String>, colima: &ColimaMachines) -> KubeClients {
    let plain = KubeAdapter::new(kube_config(env));
    if find_in_path(env, "kubectl").is_some() {
        return KubeClients {
            kube: Arc::new(plain.clone()),
            exec: Arc::new(plain.exec()),
            logs: Arc::new(plain.logs()),
        };
    }
    let Some(colima_path) = colima.colima_path() else {
        return KubeClients {
            kube: Arc::new(plain.clone()),
            exec: Arc::new(plain.exec()),
            logs: Arc::new(plain.logs()),
        };
    };
    let dir = std::env::temp_dir().join(format!("cdesk-kubectl-{}", std::process::id()));
    let shim = dir.join("kubectl");
    let script = format!(
        "#!/bin/sh\nn=$#; i=0; c=colima\nwhile [ $i -lt $n ]; do a=\"$1\"; shift; i=$((i+1))\n  case \"$a\" in\n    --context) c=\"$1\"; shift; i=$((i+1));;\n    --context=*) c=\"${{a#--context=}}\";;\n    --kubeconfig) shift; i=$((i+1));;\n    *) set -- \"$@\" \"$a\";;\n  esac\ndone\ncase \"$c\" in colima) p=default;; colima-*) p=\"${{c#colima-}}\";; *) p=default;; esac\nexec '{}' ssh -p \"$p\" -- sudo k3s kubectl \"$@\"\n",
        colima_path.display()
    );
    let written = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&shim, script));
    if written.is_err() {
        return KubeClients {
            kube: Arc::new(plain.clone()),
            exec: Arc::new(plain.exec()),
            logs: Arc::new(plain.logs()),
        };
    }
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755));
    }
    let mut config = kube_config(env);
    config.kubectl = Some(shim);
    let inner = KubeAdapter::new(config);
    KubeClients {
        kube: Arc::new(NoKubectl {
            inner: inner.clone(),
        }),
        exec: Arc::new(inner.exec()),
        logs: Arc::new(inner.logs()),
    }
}

/// The Kubernetes client over the machine's own kubectl: everything but a port forward, which needs the real one.
struct NoKubectl {
    inner: KubeAdapter,
}

#[async_trait]
impl desk_model::Kube for NoKubectl {
    async fn namespaces(&self, t: &TargetId) -> DeskResult<Vec<String>> {
        self.inner.namespaces(t).await
    }
    async fn pods(&self, t: &TargetId, ns: Option<&str>) -> DeskResult<Vec<Pod>> {
        self.inner.pods(t, ns).await
    }
    async fn services(&self, t: &TargetId, ns: Option<&str>) -> DeskResult<Vec<KubeService>> {
        self.inner.services(t, ns).await
    }
    async fn delete(
        &self,
        t: &TargetId,
        kind: KubeObjectKind,
        ns: &str,
        name: &str,
    ) -> DeskResult<()> {
        self.inner.delete(t, kind, ns, name).await
    }
    async fn port_forward(
        &self,
        _t: &TargetId,
        _ns: &str,
        _service: &str,
        _remote: u16,
        _local: Option<u16>,
    ) -> DeskResult<PortForward> {
        Err(
            DeskError::new(ErrorCode::KubectlMissing, "kubectl is not installed")
                .with_recovery("Install kubectl (on a Mac: brew install kubectl), then try again"),
        )
    }
    async fn stop_port_forward(&self, id: &str) -> DeskResult<()> {
        self.inner.stop_port_forward(id).await
    }
    async fn port_forwards(&self) -> DeskResult<Vec<PortForward>> {
        self.inner.port_forwards().await
    }
    async fn top(&self, t: &TargetId, ns: &str, pod: &str) -> DeskResult<PodMetrics> {
        self.inner.top(t, ns, pod).await
    }
}

fn kube_config(env: &BTreeMap<String, String>) -> KubeConfig {
    let mut config = KubeConfig::from_process();
    config.env = env.clone();
    config.login_shell_path = false;
    config.kubectl = find_in_path(env, "kubectl");
    config
}

fn find_in_path(env: &BTreeMap<String, String>, program: &str) -> Option<PathBuf> {
    env.get("PATH")?
        .split(':')
        .filter(|d| !d.is_empty())
        .map(|d| PathBuf::from(d).join(program))
        .find(|p| p.is_file())
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Docker engines of local targets

/// `colima/<profile>` is `$COLIMA_HOME/<profile>/docker.sock`; `docker/unix://<path>` is that path.
pub struct LocalEngines {
    colima_home: PathBuf,
    cache: Mutex<HashMap<TargetId, Arc<DockerEngine>>>,
}

impl LocalEngines {
    pub fn new(env: &BTreeMap<String, String>) -> Self {
        Self {
            colima_home: desk_core::colima::state_folder(env),
            cache: Mutex::default(),
        }
    }
}

impl EngineSource for LocalEngines {
    fn engine(&self, target: &TargetId) -> DeskResult<Arc<DockerEngine>> {
        if let Some(found) = self.cache.lock().unwrap().get(target) {
            return Ok(found.clone());
        }
        let id = target.as_str();
        let socket = if let Some(profile) = id.strip_prefix("colima/") {
            let folder = self.colima_home.join(profile);
            let socket = folder.join("docker.sock");
            if !socket.exists() {
                // A machine that never existed has no folder at all; a stopped one keeps its folder.
                return Err(
                    if folder.exists()
                        || self
                            .colima_home
                            .join("_lima")
                            .join(format!("colima-{profile}"))
                            .exists()
                        || (profile == "default" && self.colima_home.join("_lima/colima").exists())
                    {
                        DeskError::machine_not_running(profile)
                    } else {
                        DeskError::machine_not_found(profile)
                    },
                );
            }
            socket
        } else if let Some(path) = id.strip_prefix("docker/unix://") {
            PathBuf::from(path)
        } else if id.starts_with("docker/") {
            return Err(DeskError::new(
                ErrorCode::Unsupported,
                format!("{id} needs the ssh or tls transport, which cdesk does not have yet"),
            )
            .with_recovery("Use a Colima machine or a unix socket target"));
        } else {
            return Err(DeskError::target_not_found(target));
        };
        let engine = Arc::new(DockerEngine::new(Arc::new(UnixTransport::new(socket))));
        self.cache
            .lock()
            .unwrap()
            .insert(target.clone(), engine.clone());
        Ok(engine)
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Docker Hub, canned (DESK_FAKE_HUB=canned): the catalogue of the Swift FakeHubFetcher

pub struct CannedHub;

const CATALOGUE: [(&str, &str, u32, bool); 7] = [
    (
        "postgres",
        "The PostgreSQL object-relational database system",
        15_000,
        true,
    ),
    (
        "bitnami/postgresql",
        "Bitnami container image for PostgreSQL",
        700,
        false,
    ),
    (
        "redis",
        "Redis is the world's fastest data platform",
        13_000,
        true,
    ),
    ("nginx", "Official build of Nginx", 21_000, true),
    (
        "alpine",
        "A minimal Docker image based on Alpine Linux",
        11_000,
        true,
    ),
    (
        "mysql",
        "MySQL is a widely used, open-source relational database",
        15_000,
        true,
    ),
    (
        "node",
        "Node.js is a JavaScript-based platform",
        13_000,
        true,
    ),
];

#[async_trait]
impl HubClient for CannedHub {
    async fn get(&self, url: &str) -> DeskResult<HubResponse> {
        let ok = |v: serde_json::Value| HubResponse {
            status: 200,
            body: v.to_string().into_bytes(),
        };
        let none = HubResponse {
            status: 404,
            body: vec![],
        };
        if url.contains("/v2/search/repositories") {
            let query = url
                .split("query=")
                .nth(1)
                .and_then(|q| q.split('&').next())
                .unwrap_or("")
                .to_lowercase();
            let results: Vec<_> = CATALOGUE
                .iter()
                .filter(|e| e.0.to_lowercase().contains(&query))
                .map(|e| serde_json::json!({"repo_name": e.0, "short_description": e.1, "star_count": e.2, "is_official": e.3}))
                .collect();
            return Ok(ok(serde_json::json!({ "results": results })));
        }
        if let Some(rest) = url.split("/v2/namespaces/").nth(1) {
            let parts: Vec<&str> = rest.split('/').collect();
            if parts.len() >= 3 {
                let full = if parts[0] == "library" {
                    parts[2].to_string()
                } else {
                    format!("{}/{}", parts[0], parts[2])
                };
                if CATALOGUE.iter().any(|e| e.0 == full) {
                    let platforms = serde_json::json!([{"os":"linux","architecture":"arm64","variant":"v8"},{"os":"linux","architecture":"amd64"}]);
                    let tags: Vec<_> = [("latest", "2026-11-20T10:00:00Z"), ("17", "2026-11-18T10:00:00Z"), ("16", "2026-10-02T10:00:00Z")]
                        .iter()
                        .map(|t| serde_json::json!({"name": t.0, "last_updated": t.1, "images": platforms}))
                        .collect();
                    return Ok(ok(serde_json::json!({ "results": tags })));
                }
            }
        }
        Ok(none)
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Pieces desk_core has no adapter for yet

struct NoOperations;

#[async_trait]
impl desk_model::Operations for NoOperations {
    async fn current(&self) -> Vec<DeskOperation> {
        vec![]
    }
    fn updates(&self) -> Receiver<Vec<DeskOperation>> {
        async_channel::bounded(1).1
    }
    async fn cancel(&self, _id: &str) -> DeskResult<()> {
        Err(DeskError::not_built_yet())
    }
}

/// Container terminals and logs go to Docker, pods to kubectl.
struct ExecMux {
    docker: Arc<DockerContainers>,
    kube: Arc<dyn Exec>,
}

#[async_trait]
impl Exec for ExecMux {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
        command: &[String],
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        Exec::container(&*self.docker, target, id, command, size).await
    }
    async fn machine(
        &self,
        target: &TargetId,
        _size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        Err(DeskError::not_built_yet().with_recovery(format!(
            "Use colima ssh -p {} for now",
            target.as_str().trim_start_matches("colima/")
        )))
    }
    async fn pod(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        self.kube.pod(target, namespace, pod, container, size).await
    }
}

struct LogsMux {
    docker: Arc<DockerContainers>,
    kube: Arc<dyn Logs>,
}

#[async_trait]
impl Logs for LogsMux {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
        options: LogOptions,
    ) -> DeskResult<EventStream<LogLine>> {
        Logs::container(&*self.docker, target, id, options).await
    }
    async fn pod(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
        tail: Option<u32>,
        previous: bool,
    ) -> DeskResult<EventStream<LogLine>> {
        self.kube
            .pod(target, namespace, pod, container, tail, previous)
            .await
    }
}

/// Connections, Settings and System over the files and tools of the environment.
pub struct LocalSystem {
    env: BTreeMap<String, String>,
    colima: ColimaMachines,
}

#[async_trait]
impl desk_model::Connections for LocalSystem {
    async fn list(&self) -> DeskResult<Vec<ConnectionStatus>> {
        let found = discover(DiscoverEnv::from_env(&self.env)).await;
        Ok(found
            .into_iter()
            .map(|e| ConnectionStatus {
                connection: Connection::new(e.target.name, e.target.kind),
                reachability: e.reachability,
                engine_version: None,
                kube_version: None,
                containers: None,
                pods: None,
                last_seen: None,
            })
            .collect())
    }
    async fn add(&self, _c: Connection) -> DeskResult<TargetId> {
        Err(DeskError::not_built_yet())
    }
    async fn update(&self, _c: Connection) -> DeskResult<()> {
        Err(DeskError::not_built_yet())
    }
    async fn test(&self, _c: &Connection) -> DeskResult<TestReport> {
        Err(DeskError::not_built_yet())
    }
    async fn remove(&self, _t: &TargetId) -> DeskResult<()> {
        Err(DeskError::not_built_yet())
    }
    async fn ssh_hosts(&self) -> DeskResult<Vec<SshHostEntry>> {
        Ok(vec![])
    }
    async fn kubeconfig(&self, _path: Option<&str>) -> DeskResult<Kubeconfig> {
        let Some(kubectl) = find_in_path(&self.env, "kubectl") else {
            return Ok(Kubeconfig {
                path: String::new(),
                contexts: vec![],
            });
        };
        let env = self.env.clone();
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let out = std::process::Command::new(kubectl)
                .args(["config", "view", "-o", "json"])
                .env_clear()
                .envs(env)
                .output();
            let _ = tx.send_blocking(out);
        });
        let parsed = rx
            .recv()
            .await
            .ok()
            .and_then(|r| r.ok())
            .filter(|o| o.status.success())
            .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok());
        let mut contexts = vec![];
        if let Some(doc) = parsed {
            let current = doc["current-context"].as_str().unwrap_or("").to_string();
            for c in doc["contexts"].as_array().cloned().unwrap_or_default() {
                let name = c["name"].as_str().unwrap_or("").to_string();
                let cluster = c["context"]["cluster"].as_str().unwrap_or("").to_string();
                let server = doc["clusters"]
                    .as_array()
                    .and_then(|l| l.iter().find(|x| x["name"] == cluster.as_str()))
                    .and_then(|x| x["cluster"]["server"].as_str())
                    .unwrap_or("")
                    .to_string();
                contexts.push(KubeconfigContext {
                    is_current: name == current,
                    namespace: c["context"]["namespace"].as_str().map(str::to_string),
                    name,
                    cluster,
                    server,
                    auth_expired: false,
                });
            }
        }
        Ok(Kubeconfig {
            path: self.env.get("KUBECONFIG").cloned().unwrap_or_default(),
            contexts,
        })
    }
    async fn importable_docker_contexts(&self) -> DeskResult<Vec<DeskContext>> {
        Ok(vec![])
    }
    async fn activity(&self, _limit: usize) -> DeskResult<Vec<ActivityEntry>> {
        Ok(vec![])
    }
}

#[async_trait]
impl desk_model::Settings for LocalSystem {
    async fn load(&self) -> DeskResult<DeskSettings> {
        Err(DeskError::not_built_yet())
    }
    async fn save(&self, _s: DeskSettings) -> DeskResult<()> {
        Err(DeskError::not_built_yet())
    }
    async fn launch_at_login(&self) -> DeskResult<bool> {
        Ok(false)
    }
    async fn set_launch_at_login(&self, _on: bool) -> DeskResult<()> {
        Err(DeskError::not_built_yet())
    }
}

#[async_trait]
impl desk_model::System for LocalSystem {
    async fn colima_path(&self) -> DeskResult<Option<String>> {
        Ok(self
            .colima
            .colima_path()
            .map(|p| p.to_string_lossy().to_string()))
    }
    async fn host_resources(&self) -> DeskResult<HostResources> {
        Err(DeskError::not_built_yet())
    }
    async fn engine_info(&self, _t: &TargetId) -> DeskResult<EngineInfo> {
        Err(DeskError::not_built_yet())
    }
    async fn disk_usage(&self, _t: &TargetId) -> DeskResult<DiskUsage> {
        Err(DeskError::not_built_yet())
    }
    async fn docker_contexts(&self) -> DeskResult<Vec<DeskContext>> {
        Ok(contexts::list(&contexts::config_dir(&self.env)))
    }
    async fn use_docker_context(&self, name: &str) -> DeskResult<()> {
        contexts::use_context(&contexts::config_dir(&self.env), name)
    }
}
