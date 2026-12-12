//! docker::volumes: the `Volumes` client trait for a Docker target: list (sizes from `/system/df`, users from the containers), create,
//! remove, prune, the helper container of the Files tab, and Import from File.
//!
//! Counterpart of `Sources/DeskEngine/Docker/Volumes/*.swift` (words, limits and error handling are the Swift engine's).

use super::containers::{EngineSource, StaticEngines};
use super::http::{decode, escape, query_value, DockerEngine};
use super::stats::support::{date, error_message, raw, spawn_stream};
use async_trait::async_trait;
use desk_model::clients::{EventStream, Volumes};
use desk_model::*;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Marks the helper and scratch containers (a list can leave them out; a crash leaves one that Remove Unused cleans).
pub const HELPER_LABEL: &str = "cx.castle.colima-desk.helper";
/// Where a helper container mounts the volume.
pub const MOUNT_PATH: &str = "/volume";
/// Removing or pruning big volumes may take minutes; past the default 30 s the app would call it a timeout while the engine keeps
/// deleting.
const LONG_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiVolume {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Driver")]
    driver: Option<String>,
    #[serde(rename = "Mountpoint")]
    mountpoint: Option<String>,
    #[serde(rename = "CreatedAt")]
    created_at: Option<String>,
    #[serde(rename = "Labels")]
    labels: Option<BTreeMap<String, String>>,
}

impl ApiVolume {
    fn into_domain(self, size: Option<i64>, used_by: Vec<String>) -> Volume {
        Volume {
            name: self.name,
            driver: self.driver.unwrap_or_else(|| "local".into()),
            mountpoint: self.mountpoint.unwrap_or_default(),
            created: date(self.created_at.as_deref()),
            size_bytes: size,
            used_by,
            labels: self.labels.unwrap_or_default(),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiVolumeList {
    #[serde(rename = "Volumes")]
    volumes: Option<Vec<ApiVolume>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiUsage {
    #[serde(rename = "Size")]
    size: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiDfVolume {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "UsageData")]
    usage_data: Option<ApiUsage>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiDf {
    #[serde(rename = "Volumes")]
    volumes: Option<Vec<ApiDfVolume>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiMount {
    #[serde(rename = "Type")]
    kind: Option<String>,
    #[serde(rename = "Name")]
    name: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiContainerMounts {
    #[serde(rename = "Id")]
    id: Option<String>,
    #[serde(rename = "Names")]
    names: Option<Vec<String>>,
    #[serde(rename = "Mounts")]
    mounts: Option<Vec<ApiMount>>,
}

impl ApiContainerMounts {
    fn name(&self) -> String {
        self.names
            .as_ref()
            .and_then(|n| n.first())
            .map(|n| n.trim_start_matches('/').to_string())
            .unwrap_or_else(|| {
                self.id
                    .clone()
                    .unwrap_or_default()
                    .chars()
                    .take(12)
                    .collect()
            })
    }

    fn mounts_volume(&self, volume: &str) -> bool {
        self.mounts.as_ref().is_some_and(|m| {
            m.iter()
                .any(|m| m.kind.as_deref() == Some("volume") && m.name.as_deref() == Some(volume))
        })
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiPrune {
    #[serde(rename = "VolumesDeleted")]
    volumes_deleted: Option<Vec<String>>,
    #[serde(rename = "SpaceReclaimed")]
    space_reclaimed: Option<i64>,
}

#[derive(Deserialize)]
struct Created {
    #[serde(rename = "Id")]
    id: String,
}

/// Volumes of the Docker targets.
#[derive(Clone)]
pub struct DockerVolumes {
    engines: Arc<dyn EngineSource>,
}

impl DockerVolumes {
    pub fn new(engines: Arc<dyn EngineSource>) -> Self {
        Self { engines }
    }

    pub fn with_static(engines: StaticEngines) -> Self {
        Self::new(Arc::new(engines))
    }

    fn engine(&self, target: &TargetId) -> DeskResult<Arc<DockerEngine>> {
        self.engines.engine(target)
    }
}

/// Names of the containers that mount a volume (for the in-use message); "a container" when none is found.
async fn users_of(engine: &DockerEngine, volume: &str) -> String {
    let all: DeskResult<Vec<ApiContainerMounts>> =
        engine.get_json("/containers/json?all=true").await;
    let mut names: Vec<String> = all
        .unwrap_or_default()
        .iter()
        .filter(|c| c.mounts_volume(volume))
        .map(|c| c.name())
        .collect();
    if names.is_empty() {
        return "a container".into();
    }
    names.sort();
    names.join(", ")
}

/// An image the machine has: busybox or alpine first, else any tagged image; pulls busybox when there is none.
async fn helper_image(engine: &DockerEngine) -> DeskResult<String> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Row {
        #[serde(rename = "RepoTags")]
        repo_tags: Option<Vec<String>>,
    }
    let rows: Vec<Row> = engine.get_json("/images/json").await.unwrap_or_default();
    let tags: Vec<String> = rows
        .into_iter()
        .flat_map(|r| r.repo_tags.unwrap_or_default())
        .filter(|t| t != "<none>:<none>")
        .collect();
    if let Some(small) = tags
        .iter()
        .find(|t| t.starts_with("busybox:") || t.starts_with("alpine:"))
        .or(tags.first())
    {
        return Ok(small.clone());
    }
    let mut response = engine
        .stream("POST", "/images/create?fromImage=busybox&tag=latest")
        .await?;
    while response.body.next().await?.is_some() {}
    Ok("busybox:latest".into())
}

/// A helper container for a volume: created (never started) with the volume at `/volume`, so the archive API reaches the volume's
/// files.
pub(super) async fn create_helper(engine: &DockerEngine, volume: &str) -> DeskResult<String> {
    let image = helper_image(engine).await?;
    let body = serde_json::json!({
        "Image": image,
        "Cmd": ["true"],
        "Labels": { HELPER_LABEL: "volume" },
        "HostConfig": { "Binds": [format!("{volume}:{MOUNT_PATH}")] },
    });
    let response = engine
        .post_json("/containers/create", &body, &[201])
        .await?;
    let created: Created = decode(&response.body, "/containers/create")?;
    Ok(created.id)
}

pub(super) async fn remove_helper(engine: &DockerEngine, id: &str) {
    let _ = raw(
        engine,
        "DELETE",
        &format!("/containers/{}?force=1&v=0", escape(id)),
        None,
        None,
    )
    .await;
}

pub(super) async fn create_volume(engine: &DockerEngine, name: &str) -> DeskResult<Volume> {
    let response = engine
        .post_json(
            "/volumes/create",
            &serde_json::json!({ "Name": name }),
            &[201],
        )
        .await?;
    let item: ApiVolume = decode(&response.body, "/volumes/create")?;
    Ok(item.into_domain(Some(0), Vec::new()))
}

async fn remove_volume(engine: &DockerEngine, name: &str, force: bool) -> DeskResult<()> {
    let suffix = format!(
        "/volumes/{}{}",
        escape(name),
        if force { "?force=true" } else { "" }
    );
    let response = raw(engine, "DELETE", &suffix, None, Some(LONG_TIMEOUT)).await?;
    match response.head.status {
        204 => Ok(()),
        404 => Err(DeskError::new(
            ErrorCode::VolumeNotFound,
            format!("Volume {name} not found"),
        )
        .with_recovery("Check the name in the list of volumes")),
        409 => Err(DeskError::new(
            ErrorCode::InUse,
            format!(
                "Volume {name} is in use by {}",
                users_of(engine, name).await
            ),
        )
        .with_recovery("Stop and remove those containers, or remove with --force")),
        status => Err(super::errors::docker_api(status, &error_message(&response))),
    }
}

/// Removes what an import made if the import ends early (an error, or the caller dropping the stream).
struct ImportCleanup {
    engine: Arc<DockerEngine>,
    volume: Option<String>,
    helper: Option<String>,
    armed: bool,
}

impl Drop for ImportCleanup {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let (engine, volume, helper) =
            (self.engine.clone(), self.volume.take(), self.helper.take());
        std::thread::spawn(move || {
            async_io::block_on(async move {
                if let Some(helper) = helper {
                    remove_helper(&engine, &helper).await;
                }
                if let Some(volume) = volume {
                    let _ = remove_volume(&engine, &volume, true).await;
                }
            });
        });
    }
}

#[async_trait]
impl Volumes for DockerVolumes {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Volume>> {
        let engine = self.engine(target)?;
        let (listing, rest) = futures_lite::future::zip(
            engine.get_json::<ApiVolumeList>("/volumes"),
            futures_lite::future::zip(
                engine.get_json::<ApiDf>("/system/df?type=volume"),
                engine.get_json::<Vec<ApiContainerMounts>>("/containers/json?all=true"),
            ),
        )
        .await;
        let (usage, containers) = rest;
        let (listing, usage, containers) = (listing?, usage?, containers?);
        let mut sizes: HashMap<String, i64> = HashMap::new();
        for item in usage.volumes.unwrap_or_default() {
            if let Some(size) = item.usage_data.and_then(|u| u.size).filter(|s| *s >= 0) {
                sizes.insert(item.name, size);
            }
        }
        let mut users: HashMap<String, Vec<String>> = HashMap::new();
        for container in &containers {
            let name = container.name();
            for mount in container.mounts.iter().flatten() {
                if mount.kind.as_deref() == Some("volume") {
                    if let Some(volume) = &mount.name {
                        let list = users.entry(volume.clone()).or_default();
                        if !list.contains(&name) {
                            list.push(name.clone());
                        }
                    }
                }
            }
        }
        let mut volumes: Vec<Volume> = listing
            .volumes
            .unwrap_or_default()
            .into_iter()
            .map(|item| {
                let size = sizes.get(&item.name).copied();
                let mut used = users.remove(&item.name).unwrap_or_default();
                used.sort();
                item.into_domain(size, used)
            })
            .collect();
        volumes.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(volumes)
    }

    async fn create(&self, target: &TargetId, name: &str) -> DeskResult<Volume> {
        create_volume(&*self.engine(target)?, name).await
    }

    async fn remove(&self, target: &TargetId, name: &str, force: bool) -> DeskResult<()> {
        remove_volume(&*self.engine(target)?, name, force).await
    }

    async fn prune(&self, target: &TargetId) -> DeskResult<PruneResult> {
        let engine = self.engine(target)?;
        // Since API 1.42 the engine prunes only anonymous volumes unless `all` is set; "unused volumes" means named ones too.
        let suffix = format!(
            "/volumes/prune?filters={}",
            query_value(r#"{"all":["true"]}"#)
        );
        let response = engine
            .send("POST", &suffix, None, &[200], Some(LONG_TIMEOUT))
            .await?;
        let result: ApiPrune = decode(&response.body, "/volumes/prune")?;
        Ok(PruneResult {
            deleted: result.volumes_deleted.unwrap_or_default(),
            reclaimed_bytes: result.space_reclaimed.unwrap_or(0),
        })
    }

    async fn open_helper(&self, target: &TargetId, volume: &str) -> DeskResult<String> {
        create_helper(&*self.engine(target)?, volume).await
    }

    async fn close_helper(&self, target: &TargetId, id: &str) {
        if let Ok(engine) = self.engine(target) {
            remove_helper(&engine, id).await;
        }
    }

    /// Import from File: a new volume with the archive's files, through a helper container. A failed import removes the volume it made.
    async fn import_archive(
        &self,
        target: &TargetId,
        name: &str,
        file: &Path,
    ) -> DeskResult<EventStream<UploadProgress>> {
        let engine = self.engine(target)?;
        let (name, file) = (name.to_string(), file.to_path_buf());
        Ok(spawn_stream(move |tx| async move {
            let mut cleanup = ImportCleanup {
                engine: engine.clone(),
                volume: None,
                helper: None,
                armed: true,
            };
            let outcome: DeskResult<i64> = async {
                let volume = create_volume(&engine, &name).await?;
                cleanup.volume = Some(volume.name.clone());
                let helper = create_helper(&engine, &volume.name).await?;
                cleanup.helper = Some(helper.clone());
                let total = std::sync::atomic::AtomicI64::new(0);
                let progress_tx = tx.clone();
                let mut progress = |sent: i64, all: i64| {
                    total.store(all, std::sync::atomic::Ordering::SeqCst);
                    let _ = progress_tx.try_send(Ok(UploadProgress {
                        sent_bytes: sent,
                        total_bytes: all,
                        made: None,
                    }));
                };
                let response = engine
                    .upload(
                        "PUT",
                        &format!(
                            "/containers/{}/archive?path={}",
                            escape(&helper),
                            query_value(MOUNT_PATH)
                        ),
                        &file,
                        LONG_TIMEOUT,
                        &mut progress,
                    )
                    .await?;
                if response.head.status != 200 {
                    return Err(super::errors::docker_api(
                        response.head.status,
                        &error_message(&response),
                    ));
                }
                Ok(total.load(std::sync::atomic::Ordering::SeqCst))
            }
            .await;
            match outcome {
                Ok(size) => {
                    // The helper goes; the volume stays.
                    if let Some(helper) = cleanup.helper.take() {
                        remove_helper(&engine, &helper).await;
                    }
                    cleanup.armed = false;
                    let _ = tx
                        .send(Ok(UploadProgress {
                            sent_bytes: size,
                            total_bytes: size,
                            made: Some(vec![name.clone()]),
                        }))
                        .await;
                    Ok(())
                }
                Err(error) => {
                    // The cleanup of the guard runs now: the helper and the volume this import made go.
                    drop(cleanup);
                    let unpack = matches!(
                        error.code,
                        ErrorCode::InvalidInput | ErrorCode::CommandFailed
                    ) && !error.message.starts_with("Docker could not")
                        && !error.message.starts_with("Cannot read");
                    Err(if unpack {
                        DeskError::new(
                            error.code,
                            format!("Docker could not unpack this file: {}", error.message),
                        )
                        .with_recovery("Choose a .tar archive")
                    } else {
                        error
                    })
                }
            }
        }))
    }
}
