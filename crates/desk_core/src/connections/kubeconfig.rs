//! kubeconfig files read for the Kubernetes tab of the Add connection sheet: contexts, the cluster server, the namespace, the current
//! context. Several files merge as `kubectl` does (`KUBECONFIG` lists them with `:`): the first file that names a context or a
//! current context wins. The app never writes a kubeconfig and never reads a token out of it.

use desk_model::{
    Connection, DeskError, DeskResult, ErrorCode, Kubeconfig, KubeconfigContext, TargetKind,
    DEFAULT_KUBECONFIG,
};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Default)]
struct File {
    #[serde(rename = "current-context", default)]
    current_context: Option<String>,
    #[serde(default)]
    clusters: Vec<Named<ClusterBody>>,
    #[serde(default)]
    contexts: Vec<Named<ContextBody>>,
}

#[derive(Deserialize)]
struct Named<T> {
    name: String,
    #[serde(alias = "cluster", alias = "context", default)]
    body: Option<T>,
}

#[derive(Deserialize, Default)]
struct ClusterBody {
    #[serde(default)]
    server: String,
}

#[derive(Deserialize, Default)]
struct ContextBody {
    #[serde(default)]
    cluster: String,
    #[serde(default)]
    namespace: Option<String>,
}

/// The files `kubectl` would read: `path` when given, else the `KUBECONFIG` list, else `<home>/.kube/config`.
pub fn kubeconfig_paths(
    path: Option<&str>,
    env_kubeconfig: Option<&str>,
    home: &Path,
) -> Vec<PathBuf> {
    let list = match (path, env_kubeconfig) {
        (Some(p), _) if !p.is_empty() => p.to_string(),
        (_, Some(e)) if !e.is_empty() => e.to_string(),
        _ => DEFAULT_KUBECONFIG.to_string(),
    };
    list.split(':')
        .filter(|p| !p.is_empty())
        .map(|p| match p.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None if p == "~" => home.to_path_buf(),
            None => PathBuf::from(p),
        })
        .collect()
}

/// Reads and merges the kubeconfig files. A file that is named on purpose and cannot be read is an error; with the default locations
/// a missing file is simply no contexts.
pub fn read_kubeconfig(
    path: Option<&str>,
    env_kubeconfig: Option<&str>,
    home: &Path,
) -> DeskResult<Kubeconfig> {
    let explicit = path.is_some_and(|p| !p.is_empty());
    let files = kubeconfig_paths(path, env_kubeconfig, home);
    let mut contexts: Vec<KubeconfigContext> = vec![];
    let mut current: Option<String> = None;
    for file in &files {
        let text = match std::fs::read_to_string(file) {
            Ok(t) => t,
            Err(e) if !explicit && e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                return Err(DeskError::new(
                    ErrorCode::InvalidInput,
                    format!("Cannot read the kubeconfig {} ({e})", file.display()),
                )
                .with_recovery("Choose another file, or check that it exists"))
            }
        };
        let parsed: File = if text.trim().is_empty() {
            File::default()
        } else {
            serde_yaml_ng::from_str(&text).map_err(|e| {
                DeskError::new(
                    ErrorCode::InvalidInput,
                    format!("{} is not a kubeconfig ({e})", file.display()),
                )
                .with_recovery("Choose a kubeconfig file, usually ~/.kube/config")
            })?
        };
        if current.is_none() {
            current = parsed.current_context.clone().filter(|c| !c.is_empty());
        }
        for ctx in parsed.contexts {
            if contexts.iter().any(|c| c.name == ctx.name) {
                continue;
            }
            let body = ctx.body.unwrap_or_default();
            // The cluster's server comes from the first file (in order) that defines the cluster.
            let server = files_cluster_server(&files, &parsed.clusters, &body.cluster);
            contexts.push(KubeconfigContext {
                name: ctx.name,
                cluster: body.cluster,
                server,
                namespace: body.namespace.filter(|n| !n.is_empty()),
                is_current: false,
                auth_expired: false,
            });
        }
    }
    for c in &mut contexts {
        c.is_current = current.as_deref() == Some(c.name.as_str());
    }
    Ok(Kubeconfig {
        path: files
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(":"),
        contexts,
    })
}

/// The server of `cluster`: from this file's clusters, else from the other files.
fn files_cluster_server(files: &[PathBuf], own: &[Named<ClusterBody>], cluster: &str) -> String {
    if let Some(s) = own
        .iter()
        .find(|c| c.name == cluster)
        .and_then(|c| c.body.as_ref())
        .map(|b| b.server.clone())
    {
        return s;
    }
    for f in files {
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        if let Ok(parsed) = serde_yaml_ng::from_str::<File>(&text) {
            if let Some(b) = parsed
                .clusters
                .into_iter()
                .find(|c| c.name == cluster)
                .and_then(|c| c.body)
            {
                return b.server;
            }
        }
    }
    String::new()
}

/// The connection to store when the person ticks `context` of the file at `path` (`None`: the default kubeconfig).
pub fn connection_for_context(path: Option<&str>, context: &KubeconfigContext) -> Connection {
    let kubeconfig = match path {
        Some(p) if !p.is_empty() && p != DEFAULT_KUBECONFIG => p.to_string(),
        _ => DEFAULT_KUBECONFIG.to_string(),
    };
    Connection::new(
        context.name.clone(),
        TargetKind::Kube {
            kubeconfig,
            context: context.name.clone(),
            namespace: context.namespace.clone(),
        },
    )
}
