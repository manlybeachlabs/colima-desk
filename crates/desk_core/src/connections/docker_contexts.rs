//! Docker contexts read for Import: `<docker config>/config.json` names the current context, `contexts/meta/<hash>/meta.json` holds
//! each one (name and endpoint) and `contexts/tls/<hash>/docker/` its client certificate files. Only `ssh://` and `tcp://` endpoints are
//! offered: a local `unix://` socket is not a remote connection. Nothing is written, `docker` is not run.

use desk_model::{Connection, DeskContext, DockerEndpoint, TargetKind, TlsConfig};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockerContextFile {
    pub name: String,
    pub endpoint: DockerEndpoint,
    pub is_current: bool,
}

impl DockerContextFile {
    pub fn to_context(&self) -> DeskContext {
        DeskContext {
            name: self.name.clone(),
            endpoint: self.endpoint.url(),
            is_current: self.is_current,
        }
    }

    pub fn to_connection(&self) -> Connection {
        Connection::new(
            self.name.clone(),
            TargetKind::Docker {
                endpoint: self.endpoint.clone(),
            },
        )
    }
}

#[derive(Deserialize)]
struct Meta {
    #[serde(rename = "Name", default)]
    name: String,
    #[serde(rename = "Endpoints", default)]
    endpoints: std::collections::HashMap<String, Endpoint>,
}

#[derive(Deserialize)]
struct Endpoint {
    #[serde(rename = "Host", default)]
    host: String,
    #[serde(rename = "SkipTLSVerify", default)]
    skip_tls_verify: bool,
}

/// The Docker config folder: `DOCKER_CONFIG` when set, else `<home>/.docker`.
pub fn docker_config_dir(env_docker_config: Option<&str>, home: &Path) -> PathBuf {
    match env_docker_config {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => home.join(".docker"),
    }
}

/// The remote contexts (`ssh://`, `tcp://`), sorted by name.
pub fn read_docker_contexts(config_dir: &Path) -> Vec<DockerContextFile> {
    let current = std::fs::read_to_string(config_dir.join("config.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| {
            v.get("currentContext")
                .and_then(|c| c.as_str().map(String::from))
        })
        .unwrap_or_default();
    let meta_dir = config_dir.join("contexts").join("meta");
    let mut out: Vec<DockerContextFile> = std::fs::read_dir(meta_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let text = std::fs::read_to_string(entry.path().join("meta.json")).ok()?;
            let meta: Meta = serde_json::from_str(&text).ok()?;
            let docker = meta.endpoints.get("docker")?;
            let mut endpoint = DockerEndpoint::parse(&docker.host)?;
            if let DockerEndpoint::Tcp { tls, .. } = &mut endpoint {
                *tls = tls_files(config_dir, &entry.file_name().to_string_lossy(), docker);
            }
            Some(DockerContextFile {
                is_current: meta.name == current,
                name: meta.name,
                endpoint,
            })
        })
        .filter(|c| !matches!(c.endpoint, DockerEndpoint::Unix { .. }))
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The client certificate files of a context, when it has any (the paths are stored, never the key's passphrase).
fn tls_files(config_dir: &Path, hash: &str, endpoint: &Endpoint) -> Option<TlsConfig> {
    let dir = config_dir
        .join("contexts")
        .join("tls")
        .join(hash)
        .join("docker");
    let file = |n: &str| {
        let p = dir.join(n);
        p.is_file().then(|| p.display().to_string())
    };
    let (ca, cert, key) = (file("ca.pem"), file("cert.pem"), file("key.pem"));
    if ca.is_none() && cert.is_none() && key.is_none() && !endpoint.skip_tls_verify {
        return None;
    }
    Some(TlsConfig {
        ca,
        cert,
        key,
        verify: !endpoint.skip_tls_verify,
    })
}
