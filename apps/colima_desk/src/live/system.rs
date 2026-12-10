// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The System client over this computer: where Colima is, the host's cores, memory and free disk, an engine's facts and disk use,
//! and the Docker contexts.

use super::engines::LiveEngines;
use super::facts;
use crate::env::AppEnv;
use async_trait::async_trait;
use desk_core::colima::ColimaMachines;
use desk_core::docker::containers::EngineSource;
use desk_model::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct AppSystem {
    env: AppEnv,
    colima: ColimaMachines,
    engines: Arc<LiveEngines>,
}

impl AppSystem {
    pub fn new(env: &AppEnv, colima: ColimaMachines, engines: Arc<LiveEngines>) -> Self {
        Self {
            env: env.clone(),
            colima,
            engines,
        }
    }

    fn docker_config(&self) -> PathBuf {
        match self.env.var("DOCKER_CONFIG") {
            Some(dir) => PathBuf::from(dir),
            None => self.env.home.join(".docker"),
        }
    }
}

#[async_trait]
impl System for AppSystem {
    async fn colima_path(&self) -> DeskResult<Option<String>> {
        Ok(self
            .colima
            .colima_path()
            .map(|p| p.to_string_lossy().to_string()))
    }

    async fn host_resources(&self) -> DeskResult<HostResources> {
        let home = self.env.home.clone();
        blocking(move || {
            Ok(HostResources {
                cpu_count: std::thread::available_parallelism()
                    .map(|n| n.get() as u32)
                    .unwrap_or(1),
                memory_bytes: total_memory().unwrap_or(0),
                disk_free_bytes: free_disk(&home).unwrap_or(0),
            })
        })
        .await
    }

    async fn engine_info(&self, target: &TargetId) -> DeskResult<EngineInfo> {
        facts::engine_info(&*self.engines.engine(target)?).await
    }

    async fn disk_usage(&self, target: &TargetId) -> DeskResult<DiskUsage> {
        facts::disk_usage(&*self.engines.engine(target)?).await
    }

    async fn docker_contexts(&self) -> DeskResult<Vec<DeskContext>> {
        let dir = self.docker_config();
        blocking(move || Ok(crate::live::contexts::list(&dir))).await
    }

    async fn use_docker_context(&self, name: &str) -> DeskResult<()> {
        let dir = self.docker_config();
        let name = name.to_string();
        blocking(move || crate::live::contexts::use_context(&dir, &name)).await
    }
}

/// Runs a blocking read on its own thread and waits for it without blocking the caller's executor.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> DeskResult<T> + Send + 'static,
) -> DeskResult<T> {
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = tx.send_blocking(work());
    });
    rx.recv().await.unwrap_or_else(|_| {
        Err(DeskError::new(
            ErrorCode::Unknown,
            "A background read stopped unexpectedly",
        ))
    })
}

/// `MemTotal` of `/proc/meminfo` (Linux); the sysctl of the Mac is read through `sysctl -n hw.memsize`.
fn total_memory() -> Option<i64> {
    if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
        let kb: i64 = text
            .lines()
            .find_map(|l| l.strip_prefix("MemTotal:"))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()?;
        return Some(kb * 1024);
    }
    let out = std::process::Command::new("sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

/// Free space where `path` lives, from `df -Pk` (the same tool on Linux and the Mac).
fn free_disk(path: &Path) -> Option<i64> {
    let out = std::process::Command::new("df")
        .args(["-Pk"])
        .arg(path)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let kb: i64 = text
        .lines()
        .nth(1)?
        .split_whitespace()
        .nth(3)?
        .parse()
        .ok()?;
    Some(kb * 1024)
}
