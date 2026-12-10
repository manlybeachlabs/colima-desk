//! Docker contexts read and switched in `$DOCKER_CONFIG` (`config.json`, `contexts/meta/*/meta.json`), without the docker program.
//! Counterpart of the Swift `DockerContexts`. The `default` context is implicit and is the current one when `currentContext` is not set.

use desk_model::{DeskContext, DeskError, DeskResult, ErrorCode};
use serde_json::Value;
use std::path::{Path, PathBuf};

const DEFAULT_ENDPOINT: &str = "unix:///var/run/docker.sock";

pub fn config_dir(env: &std::collections::BTreeMap<String, String>) -> PathBuf {
    match env.get("DOCKER_CONFIG").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env.get("HOME").cloned().unwrap_or_default()).join(".docker"),
    }
}

fn current_name(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("config.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("currentContext")?.as_str().map(str::to_string))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "default".into())
}

pub fn list(dir: &Path) -> Vec<DeskContext> {
    let current = current_name(dir);
    let mut found: Vec<DeskContext> = vec![];
    if let Ok(entries) = std::fs::read_dir(dir.join("contexts/meta")) {
        for entry in entries.flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path().join("meta.json")) else {
                continue;
            };
            let Ok(meta) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            let Some(name) = meta.get("Name").and_then(Value::as_str) else {
                continue;
            };
            let endpoint = meta
                .pointer("/Endpoints/docker/Host")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            found.push(DeskContext {
                name: name.to_string(),
                endpoint,
                is_current: name == current,
            });
        }
    }
    found.retain(|c| c.name != "default");
    found.sort_by(|a, b| a.name.cmp(&b.name));
    let mut all = vec![DeskContext {
        name: "default".into(),
        endpoint: DEFAULT_ENDPOINT.into(),
        is_current: current == "default",
    }];
    all.extend(found);
    all
}

pub fn use_context(dir: &Path, name: &str) -> DeskResult<()> {
    if !list(dir).iter().any(|c| c.name == name) {
        return Err(DeskError::new(
            ErrorCode::CommandFailed,
            format!("No Docker context named {name}"),
        ));
    }
    let path = dir.join("config.json");
    let mut doc: Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| Value::Object(Default::default()));
    if let Some(map) = doc.as_object_mut() {
        if name == "default" {
            map.remove("currentContext");
        } else {
            map.insert("currentContext".into(), Value::String(name.into()));
        }
    }
    std::fs::create_dir_all(dir)
        .and_then(|_| {
            std::fs::write(
                &path,
                serde_json::to_string_pretty(&doc).unwrap_or_default(),
            )
        })
        .map_err(|e| {
            DeskError::new(
                ErrorCode::PermissionDenied,
                format!("Cannot write the Docker configuration: {e}"),
            )
        })
}
