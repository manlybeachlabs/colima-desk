// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Finds the Docker engine of a target: a Colima machine's socket, a unix socket, an SSH host (`docker system dial-stdio` through the
//! system's `ssh`, which holds the keys), or a TCP endpoint with or without TLS files. Each engine is made once and kept.
//!
//! Saved connections are read from `connections.json` when a target is first asked for, so a host added in the Add connection sheet
//! works at once, and one added by `cdesk` works too.

use crate::env::AppEnv;
use desk_core::connections::ConnectionStore;
use desk_core::docker::containers::EngineSource;
use desk_core::docker::http::DockerEngine;
use desk_core::docker::transport::{TlsConfig, TlsTransport, Transport, UnixTransport};
use desk_core::ssh::{SshEndpoint, SshOptions, SshTransport};
use desk_model::{
    Connection, DeskError, DeskResult, DockerEndpoint, ErrorCode, TargetId, TargetKind,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub struct LiveEngines {
    colima_home: PathBuf,
    store: ConnectionStore,
    ssh: SshOptions,
    cache: Mutex<HashMap<TargetId, Arc<DockerEngine>>>,
}

impl LiveEngines {
    pub fn new(env: &AppEnv) -> Self {
        // The control sockets are the app's own, in the runtime folder (never `~/.ssh`); a unix socket path is short, so the folder is too.
        let ssh = SshOptions {
            control_dir: Some(env.runtime_dir.join("colima-desk-cm")),
            ..SshOptions::default()
        };
        Self {
            colima_home: desk_core::colima::state_folder(&env.vars),
            store: ConnectionStore::new(&env.config_dir),
            ssh,
            cache: Mutex::default(),
        }
    }

    /// The ssh options the engines use (the agent dialer and the installer use the same ones).
    pub fn ssh_options(&self) -> SshOptions {
        self.ssh.clone()
    }

    fn colima_socket(&self, profile: &str) -> DeskResult<PathBuf> {
        let folder = self.colima_home.join(profile);
        let socket = folder.join("docker.sock");
        if socket.exists() {
            return Ok(socket);
        }
        // A machine that never existed has no folder at all; a stopped one keeps its folder.
        let lima = self.colima_home.join("_lima");
        let known = folder.exists()
            || lima.join(format!("colima-{profile}")).exists()
            || (profile == "default" && lima.join("colima").exists());
        Err(if known {
            DeskError::machine_not_running(profile)
        } else {
            DeskError::machine_not_found(profile)
        })
    }

    fn saved(&self, target: &TargetId) -> DeskResult<Connection> {
        self.store
            .get(target)?
            .ok_or_else(|| DeskError::target_not_found(target))
    }

    fn transport(&self, target: &TargetId) -> DeskResult<Arc<dyn Transport>> {
        let id = target.as_str();
        if let Some(profile) = id.strip_prefix("colima/") {
            return Ok(Arc::new(UnixTransport::new(self.colima_socket(profile)?)));
        }
        if let Some(path) = id.strip_prefix("docker/unix://") {
            return Ok(Arc::new(UnixTransport::new(path)));
        }
        if id.starts_with("docker/") {
            let TargetKind::Docker { endpoint } = self.saved(target)?.kind else {
                return Err(DeskError::target_not_found(target));
            };
            return self.remote_transport(&endpoint);
        }
        Err(DeskError::target_not_found(target))
    }

    /// The transport of an SSH or TCP endpoint. Also used by the connection test, which has no saved connection yet.
    pub fn remote_transport(&self, endpoint: &DockerEndpoint) -> DeskResult<Arc<dyn Transport>> {
        match endpoint {
            DockerEndpoint::Unix { path } => Ok(Arc::new(UnixTransport::new(path))),
            DockerEndpoint::Ssh {
                destination,
                socket,
            } => {
                let mut ssh = SshEndpoint::parse(&destination.to_string())?;
                if let Some(socket) = socket {
                    ssh = ssh.with_socket(socket);
                }
                Ok(Arc::new(
                    SshTransport::new(ssh).with_options(self.ssh.clone()),
                ))
            }
            DockerEndpoint::Tcp { url, tls } => {
                let config = tls.as_ref().map(read_tls).transpose()?;
                Ok(Arc::new(TlsTransport::from_endpoint(url, config.as_ref())?))
            }
        }
    }
}

/// The certificate files a TCP connection names (paths on this computer); a file that cannot be read is said in words.
fn read_tls(tls: &desk_model::TlsConfig) -> DeskResult<TlsConfig> {
    let read = |path: &str| -> DeskResult<Vec<u8>> {
        std::fs::read(Path::new(path)).map_err(|e| {
            DeskError::new(
                ErrorCode::InvalidInput,
                format!("The certificate file {path} could not be read: {e}"),
            )
            .with_recovery("Check the path in the connection, then try again")
        })
    };
    let mut config = TlsConfig::new();
    if let Some(ca) = &tls.ca {
        config = config.with_ca_pem(read(ca)?);
    }
    if let (Some(cert), Some(key)) = (&tls.cert, &tls.key) {
        config = config.with_client_pem(read(cert)?, read(key)?);
    }
    if !tls.verify {
        config = config.skip_verification();
    }
    Ok(config)
}

impl EngineSource for LiveEngines {
    fn engine(&self, target: &TargetId) -> DeskResult<Arc<DockerEngine>> {
        if let Some(found) = self.cache.lock().unwrap().get(target) {
            return Ok(found.clone());
        }
        let engine = Arc::new(DockerEngine::new(self.transport(target)?));
        self.cache
            .lock()
            .unwrap()
            .insert(target.clone(), engine.clone());
        Ok(engine)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn env(dir: &Path) -> AppEnv {
        let vars: BTreeMap<String, String> = [
            ("HOME", dir.join("home")),
            ("COLIMA_HOME", dir.join("colima")),
            ("XDG_RUNTIME_DIR", dir.join("run")),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string_lossy().to_string()))
        .collect();
        AppEnv::from_vars(vars).unwrap()
    }

    #[test]
    fn case_wire_10_a_stopped_machine_and_a_missing_one_are_told_apart() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("colima/work")).unwrap();
        let engines = LiveEngines::new(&env(dir.path()));
        let stopped = engines.engine(&TargetId::colima("work")).err().unwrap();
        assert_eq!(stopped.code, ErrorCode::MachineNotRunning);
        let missing = engines.engine(&TargetId::colima("nope")).err().unwrap();
        assert_eq!(missing.code, ErrorCode::MachineNotFound);
    }

    #[test]
    fn case_wire_11_a_saved_ssh_host_gets_an_engine_and_an_unsaved_one_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let app = env(dir.path());
        let store = ConnectionStore::new(&app.config_dir);
        let conn = Connection::new(
            "prod-1",
            TargetKind::Docker {
                endpoint: DockerEndpoint::parse("ssh://deploy@prod-1").unwrap(),
            },
        );
        let id = store.add(conn).unwrap();
        let engines = LiveEngines::new(&app);
        assert!(engines.engine(&id).is_ok());
        let other = TargetId::new("docker/ssh://other");
        assert_eq!(
            engines.engine(&other).err().unwrap().code,
            ErrorCode::TargetNotFound
        );
    }

    #[test]
    fn case_wire_12_a_certificate_that_cannot_be_read_is_said_in_words() {
        let tls = desk_model::TlsConfig {
            ca: Some("/nowhere/ca.pem".into()),
            cert: None,
            key: None,
            verify: true,
        };
        let e = read_tls(&tls).err().unwrap();
        assert!(e.message.contains("/nowhere/ca.pem"));
    }
}
