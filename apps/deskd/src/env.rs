//! Finding this host's engines from its environment. Nothing here reads a file of the person's config: it looks for sockets and programs.

use crate::colima::RemoteMachines;
use crate::ops::OpsHost;
use crate::services::Services;
use desk_core::colima::ColimaMachines;
use desk_core::docker::containers::{DockerContainers, StaticEngines};
use desk_core::docker::http::DockerEngine;
use desk_core::docker::images::{CurlHub, DockerImages};
use desk_core::docker::transport::UnixTransport;
use desk_core::kube::{KubeAdapter, KubeConfig};
use desk_model::TargetId;
use desk_proto::LOCAL_DOCKER;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The Docker socket: `DOCKER_HOST=unix://<path>` when set (even when the file is missing, so the error names it), else the first of
/// `/var/run/docker.sock`, `$XDG_RUNTIME_DIR/docker.sock`, `$HOME/.colima/default/docker.sock` that exists.
pub fn docker_socket(
    var: &dyn Fn(&str) -> Option<String>,
    exists: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(host) = var("DOCKER_HOST").filter(|h| !h.is_empty()) {
        return host.strip_prefix("unix://").map(PathBuf::from);
    }
    let mut candidates = vec![PathBuf::from("/var/run/docker.sock")];
    if let Some(dir) = var("XDG_RUNTIME_DIR") {
        candidates.push(Path::new(&dir).join("docker.sock"));
    }
    if let Some(home) = var("HOME") {
        candidates.push(Path::new(&home).join(".colima/default/docker.sock"));
    }
    candidates.into_iter().find(|p| exists(p))
}

/// Whether a program is on the `PATH` (and in the usual tool folders a non-login ssh command misses).
pub fn on_path(
    program: &str,
    var: &dyn Fn(&str) -> Option<String>,
    exists: &dyn Fn(&Path) -> bool,
) -> bool {
    let mut folders: Vec<PathBuf> = var("PATH")
        .unwrap_or_default()
        .split(':')
        .filter(|f| !f.is_empty())
        .map(PathBuf::from)
        .collect();
    folders.extend(
        ["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin"]
            .iter()
            .map(PathBuf::from),
    );
    if let Some(home) = var("HOME") {
        folders.push(Path::new(&home).join(".local/bin"));
    }
    folders.iter().any(|f| exists(&f.join(program)))
}

/// The services of this host, from the process environment.
pub fn services_from_environment() -> Services {
    let var = |name: &str| std::env::var(name).ok();
    let exists = |path: &Path| path.exists();
    let mut services = Services::default();
    let mut docker_images: Option<(Arc<dyn desk_model::Images>, TargetId)> = None;
    if let Some(socket) = docker_socket(&var, &exists) {
        let target = TargetId::new(LOCAL_DOCKER);
        let engine = Arc::new(DockerEngine::new(Arc::new(UnixTransport::new(socket))));
        let engines = Arc::new(StaticEngines::new().with(target.clone(), engine));
        let docker = Arc::new(DockerContainers::new(engines.clone()));
        // Pulls and prunes the app starts (`operations.start`) run through this; the snapshot's image list joins when it is wired
        docker_images = Some((
            Arc::new(DockerImages::new(engines, Arc::new(CurlHub))) as Arc<dyn desk_model::Images>,
            target.clone(),
        ));
        services.docker_target = Some(target);
        services.containers = Some(docker.clone());
        services.logs = Some(docker.clone());
        services.exec = Some(docker);
        // images, volumes, networks and files join here when their adapters of desk_core land (docker::images, ::volumes, ::networks, ::archive)
    }
    if on_path("kubectl", &var, &exists) {
        let kube = KubeAdapter::new(KubeConfig::from_process());
        services.pod_logs = Some(Arc::new(kube.logs()));
        services.pod_exec = Some(Arc::new(kube.exec()));
        services.kube = Some(Arc::new(kube));
    }
    // The queue of long operations is the folder of state files: it shows what every deskd process of this host runs (AGT-004).
    if let Some(manager) = crate::ops::process_manager(&var) {
        services.operations = Some(Arc::new(crate::ops::DurableOperations::new(
            manager.clone(),
        )));
        let mut ops = OpsHost::new(manager.clone());
        if let Some((images, target)) = docker_images {
            ops = ops.with_images(images, target);
        }
        // Colima: reads from the adapter of desk_core; start, stop, create and the rest run as operations with Colima's progress (AGT-007)
        if on_path("colima", &var, &exists) {
            let colima = Arc::new(ColimaMachines::from_process_env());
            let machines =
                Arc::new(RemoteMachines::new(colima.clone(), manager).with_control(colima));
            ops = ops.with_machines(machines.clone());
            services.machines = Some(machines);
        }
        services.ops = Some(Arc::new(ops));
    }
    services
}
