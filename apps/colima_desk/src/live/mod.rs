// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The live clients: what the app runs on by default (`--backend live`). [`build`] makes every client of [`DeskClients`] over this
//! computer's engines, wraps them with the backend (poller, reachability, the operation queue) and puts the agents of SSH hosts in front.
//!
//! Everything that touches the person's machine comes in through [`AppEnv`], so a test points it at a temporary home and fake tools.

pub mod connections;
pub mod contexts;
pub mod engines;
pub mod facts;
pub mod mux;
pub mod settings;
pub mod system;

use crate::env::AppEnv;
use connections::{AppConnections, EngineTester};
use desk_core::agent::{AgentTargets, SshDialer};
use desk_core::backend::{Backend, BackendConfig, DeskClientsLive, Spawner};
use desk_core::colima::ColimaMachines;
use desk_core::docker::archive::DockerArchive;
use desk_core::docker::containers::{DockerContainers, EngineSource};
use desk_core::docker::images::{CurlHub, DockerImages, HubClient, OfflineHub};
use desk_core::docker::networks::DockerNetworks;
use desk_core::docker::stats::DockerStats;
use desk_core::docker::volumes::DockerVolumes;
use desk_core::kube::{KubeAdapter, KubeConfig};
use desk_core::ssh::SshEndpoint;
use desk_model::*;
use desk_platform::host::Desktop;
use desk_update::Updates;
use engines::LiveEngines;
use mux::{ExecMux, LogsMux, NoOperations};
use settings::AppSettings;
use std::path::PathBuf;
use std::sync::Arc;
use system::AppSystem;

/// The live clients and the pieces the app keeps a hand on.
#[derive(Clone)]
pub struct Live {
    pub clients: DeskClients,
    pub backend: Backend,
}

pub fn build(
    env: &AppEnv,
    desktop: &Desktop,
    updates: Option<Arc<dyn Updates>>,
    spawner: Spawner,
) -> Live {
    let engines = Arc::new(LiveEngines::new(env));
    let source: Arc<dyn EngineSource> = engines.clone();
    let hub: Arc<dyn HubClient> = match env.var("DESK_FAKE_HUB") {
        Some("offline") => Arc::new(OfflineHub),
        _ => Arc::new(CurlHub),
    };
    let containers = Arc::new(DockerContainers::new(source.clone()));
    let colima = ColimaMachines::new(env.vars.clone());
    let kube = KubeAdapter::new(kube_config(env));
    let system = Arc::new(AppSystem::new(env, colima.clone(), engines.clone()));
    let machines: Arc<dyn Machines> = Arc::new(colima);
    let migration = desk_core::docker::migration::LiveMigration::new(
        match env.var("DOCKER_CONFIG") {
            Some(dir) if !dir.is_empty() => PathBuf::from(dir),
            _ => env.home.join(".docker"),
        },
        desk_core::colima::state_folder(&env.vars),
    )
    .with_machines(machines.clone());
    let tester = Arc::new(EngineTester::new(engines.clone(), Arc::new(kube.clone())));
    let agents = AgentTargets::new();
    let connections = Arc::new(AppConnections::new(
        env,
        machines.clone(),
        tester,
        agents.clone(),
        engines.ssh_options(),
        desktop.secrets.clone(),
    ));
    let engine = DeskClients {
        machines,
        containers: containers.clone(),
        exec: Arc::new(ExecMux {
            docker: containers.clone(),
            kube: Arc::new(kube.exec()),
        }),
        logs: Arc::new(LogsMux {
            docker: containers,
            kube: Arc::new(kube.logs()),
        }),
        stats: Arc::new(DockerStats::new(source.clone())),
        archive: Arc::new(DockerArchive::new(source.clone())),
        images: Arc::new(DockerImages::new(source.clone(), hub)),
        volumes: Arc::new(DockerVolumes::new(source.clone())),
        networks: Arc::new(DockerNetworks::new(source)),
        kube: Arc::new(kube),
        connections,
        operations: Arc::new(NoOperations),
        settings: Arc::new(AppSettings::new(
            &env.config_dir,
            desktop.autostart.clone(),
            updates,
        )),
        system,
        install: Arc::new(desk_core::install::LiveInstall),
        migration: Arc::new(migration),
    };
    let backend = Backend::new(engine, spawner, BackendConfig::default());
    let clients = agents.wrap(DeskClients::live(&backend));
    Live { clients, backend }
}

fn kube_config(env: &AppEnv) -> KubeConfig {
    let mut config = KubeConfig::from_process();
    config.env = env.vars.clone();
    // An app opened from the Finder or a desktop launcher starts with a short PATH (`/usr/bin:/bin`): kubectl in /opt/homebrew/bin and the
    // sign-in plugins a kubeconfig calls (`kubectl oidc-login` from ~/.krew/bin, gke-gcloud-auth-plugin, aws) were not found, and the
    // owner's cluster said "kubectl is not installed" (2026-12-14). kubectl and its plugins now get the login shell's PATH and the usual
    // folders after the PATH the app was started with, which still wins (a test's fake kubectl is found first).
    config.login_shell_path = true;
    config.kubectl = find_in_path(env, "kubectl");
    config
}

fn find_in_path(env: &AppEnv, program: &str) -> Option<PathBuf> {
    env.var("PATH")?
        .split(':')
        .filter(|d| !d.is_empty())
        .map(|d| PathBuf::from(d).join(program))
        .find(|p| p.is_file())
}

/// The ssh endpoint of a saved Docker-over-ssh connection (the agent is dialled over the same one).
pub(crate) fn ssh_endpoint(connection: &Connection) -> Option<SshEndpoint> {
    let TargetKind::Docker {
        endpoint: DockerEndpoint::Ssh {
            destination,
            socket,
        },
    } = &connection.kind
    else {
        return None;
    };
    let endpoint = SshEndpoint::parse(&destination.to_string()).ok()?;
    Some(match socket {
        Some(socket) => endpoint.with_socket(socket),
        None => endpoint,
    })
}

pub(crate) fn dialer(endpoint: SshEndpoint, options: desk_core::ssh::SshOptions) -> SshDialer {
    SshDialer::new(endpoint, options)
}

#[cfg(test)]
mod kube_path_tests {
    use super::*;

    #[test]
    fn case_wire_94_kubectl_and_its_sign_in_plugins_get_the_login_shell_path() {
        let env = AppEnv::from_vars(
            [("HOME", "/h"), ("PATH", "/usr/bin:/bin")]
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
        .unwrap();
        let config = kube_config(&env);
        assert!(
            config.login_shell_path,
            "a Finder launch has a short PATH: kubectl must look further"
        );
    }
}
