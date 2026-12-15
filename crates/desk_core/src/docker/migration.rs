// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! docker::migration: Migrate from Docker Desktop (D-042, parity C17). Counterpart of `Sources/DeskEngine/Docker/Migration/DockerMigration.swift`
//! and `Sources/DeskBackend/Live/MigrationClient+Live.swift`. Docker Desktop's engine is only read; everything is made on the Colima
//! machine's engine:
//!
//! * images: `GET /images/{name}/get` on Docker Desktop streamed into `POST /images/load` on Colima (chunked, nothing on disk; every
//!   platform the image has comes along, arm64 and amd64 alike);
//! * volumes: a new volume with the same labels on Colima, then a helper container on each side (label `cx.castle.colima-desk.helper`,
//!   removed after) and the volume's tar streamed from one archive API into the other;
//! * containers: `inspect` → `create` with the same image, command, environment, ports, mounts, restart policy, labels (Compose's too, so
//!   the group shows) and networks (user networks made first when missing). Never started.
//!
//! The live client [`LiveMigration`] finds Docker Desktop through its Docker context (`desktop-linux`, read from the context store of the
//! Docker config, no docker program) and the machines through Colima's own sockets. A test points both at fake engines in a private
//! folder; nothing here reads or changes a real Docker Desktop unless the person's own Docker config says it is there.

use super::errors;
use super::http::{decode, escape, query_value, DockerEngine, HttpRequest};
use super::images::loaded_references;
use super::transport::UnixTransport;
use super::volumes::{create_helper, remove_helper};
use crate::docker::stats::support::spawn_stream;
use async_channel::Sender;
use async_trait::async_trait;
use desk_model::clients::{EventStream, Machines, Migration};
use desk_model::*;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// A copy of one item may take many minutes; the answer of a load comes when the engine has unpacked everything.
const LONG: Duration = Duration::from_secs(3600);

/// The networks every engine has: never copied.
const BUILT_IN_NETWORKS: [&str; 4] = ["bridge", "host", "none", "default"];

/// The two engines of one copy.
pub struct DockerMigration {
    pub source: Arc<DockerEngine>,
    pub target: Arc<DockerEngine>,
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Read

/// Whether Docker Desktop's engine answers (`/_ping`).
pub async fn answers(engine: &DockerEngine) -> bool {
    let request = HttpRequest::new("GET", "/_ping");
    matches!(
        engine.http.send(&request, Some(Duration::from_secs(3))).await,
        Ok(response) if response.head.status == 200
    )
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ImageRow {
    #[serde(rename = "Id")]
    id: String,
    #[serde(rename = "RepoTags")]
    repo_tags: Option<Vec<String>>,
    #[serde(rename = "Size")]
    size: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct VolumeRow {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Labels")]
    labels: Option<BTreeMap<String, String>>,
    #[serde(rename = "UsageData")]
    usage: Option<Usage>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Usage {
    #[serde(rename = "Size")]
    size: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct VolumeList {
    #[serde(rename = "Volumes")]
    volumes: Option<Vec<VolumeRow>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ContainerRow {
    #[serde(rename = "Id")]
    id: String,
    #[serde(rename = "Names")]
    names: Option<Vec<String>>,
    #[serde(rename = "Image")]
    image: Option<String>,
    #[serde(rename = "Labels")]
    labels: Option<BTreeMap<String, String>>,
    #[serde(rename = "Mounts")]
    mounts: Option<Vec<MountRow>>,
    #[serde(rename = "NetworkSettings")]
    network_settings: Option<NetworkSettings>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct MountRow {
    #[serde(rename = "Type")]
    kind: Option<String>,
    #[serde(rename = "Name")]
    name: Option<String>,
    #[serde(rename = "Source")]
    source: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct NetworkSettings {
    #[serde(rename = "Networks")]
    networks: Option<BTreeMap<String, Value>>,
}

/// A container name without the leading slash.
fn container_name(row: &ContainerRow) -> Option<String> {
    row.names
        .as_ref()?
        .first()
        .map(|n| n.trim_start_matches('/').to_string())
}

/// The tagged images of an engine (an image with no tag is left out: it cannot be named).
async fn images(engine: &DockerEngine) -> DeskResult<Vec<MigrationImage>> {
    let rows: Vec<ImageRow> = engine.get_json("/images/json").await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let mut tags: Vec<String> = row
                .repo_tags
                .unwrap_or_default()
                .into_iter()
                .filter(|t| t != "<none>:<none>")
                .collect();
            tags.sort();
            (!tags.is_empty()).then(|| MigrationImage {
                id: row.id,
                tags,
                size: row.size.unwrap_or(0),
                shared: 0,
            })
        })
        .collect())
}

/// The volumes with their sizes (`system df` has them; when it fails, the plain list without sizes).
async fn volumes(engine: &DockerEngine) -> DeskResult<Vec<MigrationVolume>> {
    let rows = match engine.get_json::<VolumeList>("/system/df").await {
        Ok(list) if list.volumes.is_some() => list.volumes,
        _ => engine.get_json::<VolumeList>("/volumes").await?.volumes,
    };
    Ok(rows
        .unwrap_or_default()
        .into_iter()
        .map(|row| MigrationVolume {
            name: row.name,
            size: row.usage.and_then(|u| u.size).unwrap_or(0).max(0),
            labels: row.labels.unwrap_or_default(),
        })
        .collect())
}

/// The containers (the helpers of this app left out).
async fn containers(engine: &DockerEngine) -> DeskResult<Vec<MigrationContainer>> {
    let rows: Vec<ContainerRow> = engine.get_json("/containers/json?all=1").await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let labels = row.labels.clone().unwrap_or_default();
            if labels.contains_key(super::volumes::HELPER_LABEL) {
                return None;
            }
            let name = container_name(&row)?;
            let mounts = row.mounts.unwrap_or_default();
            let mut networks: Vec<String> = row
                .network_settings
                .and_then(|n| n.networks)
                .map(|n| n.into_keys().collect())
                .unwrap_or_default();
            networks.retain(|n| !BUILT_IN_NETWORKS.contains(&n.as_str()));
            networks.sort();
            Some(MigrationContainer {
                id: row.id,
                name,
                image: row.image.unwrap_or_default(),
                project: labels.get(COMPOSE_PROJECT_LABEL).cloned(),
                bind_paths: mounts
                    .iter()
                    .filter(|m| m.kind.as_deref() == Some("bind"))
                    .filter_map(|m| m.source.clone())
                    .collect(),
                volumes: mounts
                    .iter()
                    .filter(|m| m.kind.as_deref() == Some("volume"))
                    .filter_map(|m| m.name.clone())
                    .collect(),
                networks,
            })
        })
        .collect())
}

/// What Docker Desktop has: tagged images, volumes with their sizes, containers.
pub async fn inventory(source: &DockerEngine) -> DeskResult<MigrationInventory> {
    let mut images = images(source).await?;
    // The shared part of each image, so the disk check counts shared layers once (ia-S59); unknown stays 0.
    if let Ok(df) = source.get_json::<Value>("/system/df").await {
        let shared = shared_sizes(&df);
        for image in &mut images {
            image.shared = shared.get(&image.id).copied().unwrap_or(0);
        }
    }
    Ok(MigrationInventory {
        images,
        volumes: volumes(source).await?,
        containers: containers(source).await?,
    })
}

/// `SharedSize` of each image in a `system df` answer, by id (a missing or negative size is left out).
pub fn shared_sizes(df: &Value) -> BTreeMap<String, i64> {
    df.get("Images")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row.get("Id")?.as_str()?.to_string();
            let shared = row.get("SharedSize")?.as_i64()?;
            (shared > 0).then_some((id, shared))
        })
        .collect()
}

/// The names already on the Colima machine.
pub async fn target_names(target: &DockerEngine) -> DeskResult<MigrationTargetNames> {
    let images = images(target).await?;
    let volumes = volumes_named(target).await?;
    let rows: Vec<ContainerRow> = target.get_json("/containers/json?all=1").await?;
    Ok(MigrationTargetNames {
        free_bytes: None,
        image_tags: images.into_iter().flat_map(|i| i.tags).collect(),
        volumes,
        containers: rows.iter().filter_map(container_name).collect(),
    })
}

async fn volumes_named(engine: &DockerEngine) -> DeskResult<BTreeSet<String>> {
    let list: VolumeList = engine.get_json("/volumes").await?;
    Ok(list
        .volumes
        .unwrap_or_default()
        .into_iter()
        .map(|v| v.name)
        .collect())
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Copy

/// An image reference as a path part: the slashes and the colon stay (Docker's router takes `/images/{name:.*}/get`).
fn image_path(reference: &str) -> String {
    reference
        .split('/')
        .map(escape)
        .collect::<Vec<_>>()
        .join("/")
}

/// `acme/store:1.4` → (`acme/store`, `1.4`); a reference with no tag is `latest`.
fn split_reference(reference: &str) -> (String, String) {
    let name_start = reference.rfind('/').map_or(0, |i| i + 1);
    match reference[name_start..].rfind(':') {
        Some(i) if !reference.contains('@') => (
            reference[..name_start + i].to_string(),
            reference[name_start + i + 1..].to_string(),
        ),
        _ => (reference.to_string(), "latest".to_string()),
    }
}

/// Removes what a volume copy made if it ends early (an error, or the caller dropping the stream): the helpers and the half-made volume.
struct Cleanup {
    target: Arc<DockerEngine>,
    source: Arc<DockerEngine>,
    volume: Option<String>,
    helpers: Vec<(Arc<DockerEngine>, String)>,
    armed: bool,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        let helpers = std::mem::take(&mut self.helpers);
        let volume = if self.armed { self.volume.take() } else { None };
        if helpers.is_empty() && volume.is_none() {
            return;
        }
        let target = self.target.clone();
        let _keep = self.source.clone();
        std::thread::spawn(move || {
            async_io::block_on(async move {
                for (engine, id) in helpers {
                    remove_helper(&engine, &id).await;
                }
                if let Some(volume) = volume {
                    let _ = target
                        .send(
                            "DELETE",
                            &format!("/volumes/{}?force=1", escape(&volume)),
                            None,
                            &[204, 404],
                            None,
                        )
                        .await;
                }
            });
        });
    }
}

impl DockerMigration {
    pub fn new(source: Arc<DockerEngine>, target: Arc<DockerEngine>) -> Self {
        Self { source, target }
    }

    /// Copies one item; `progress` gets the bytes moved so far.
    pub async fn copy(
        &self,
        item: &MigrationItem,
        progress: &mut (dyn FnMut(i64) + Send),
    ) -> DeskResult<()> {
        match &item.source {
            MigrationSource::Image(image) => self.copy_image(image, progress).await,
            MigrationSource::Volume(volume) => self.copy_volume(volume, progress).await,
            MigrationSource::Container(container) => self.create_container(container).await,
        }
    }

    /// `docker save` on Docker Desktop piped into `docker load` on Colima, piece by piece.
    pub async fn copy_image(
        &self,
        image: &MigrationImage,
        progress: &mut (dyn FnMut(i64) + Send),
    ) -> DeskResult<()> {
        let first = image
            .tags
            .first()
            .cloned()
            .unwrap_or_else(|| image.id.clone());
        let mut saved = self
            .source
            .stream("GET", &format!("/images/{}/get", image_path(&first)))
            .await?;
        let answer = self
            .target
            .upload_stream(
                "POST",
                "/images/load?quiet=1",
                "application/x-tar",
                &mut saved.body,
                LONG,
                progress,
            )
            .await?;
        self.target.check(&answer, &[200])?;
        loaded_references(&answer.body).map_err(|e| {
            DeskError::new(
                ErrorCode::CommandFailed,
                format!("Colima could not load {}: {}", image.name(), e.message),
            )
        })?;
        // The archive names every tag; an image saved by its id (no tag) comes back untagged: tag it again.
        for tag in image.tags.iter().skip(1) {
            if !self.has_image(tag).await? {
                self.tag(&image.tags[0], tag).await?;
            }
        }
        Ok(())
    }

    async fn has_image(&self, reference: &str) -> DeskResult<bool> {
        let response = self
            .target
            .send(
                "GET",
                &format!("/images/{}/json", image_path(reference)),
                None,
                &[200, 404],
                None,
            )
            .await?;
        Ok(response.head.status == 200)
    }

    async fn tag(&self, reference: &str, new_tag: &str) -> DeskResult<()> {
        let (repo, version) = split_reference(new_tag);
        self.target
            .send(
                "POST",
                &format!(
                    "/images/{}/tag?repo={}&tag={}",
                    image_path(reference),
                    query_value(&repo),
                    query_value(&version)
                ),
                None,
                &[200, 201],
                None,
            )
            .await?;
        Ok(())
    }

    /// A new volume of the same name and labels on Colima, filled through a helper container on each side. A failed copy removes the new
    /// volume (and so does a stream dropped half way).
    pub async fn copy_volume(
        &self,
        volume: &MigrationVolume,
        progress: &mut (dyn FnMut(i64) + Send),
    ) -> DeskResult<()> {
        self.target
            .post_json(
                "/volumes/create",
                &json!({ "Name": volume.name, "Labels": volume.labels }),
                &[200, 201],
            )
            .await?;
        let mut cleanup = Cleanup {
            target: self.target.clone(),
            source: self.source.clone(),
            volume: Some(volume.name.clone()),
            helpers: vec![],
            armed: true,
        };
        let from = create_helper(&self.source, &volume.name).await?;
        cleanup.helpers.push((self.source.clone(), from.clone()));
        let into = create_helper(&self.target, &volume.name).await?;
        cleanup.helpers.push((self.target.clone(), into.clone()));
        // The tar of /volume holds `volume/<files>`; unpacked at / of the target helper it lands in its /volume mount.
        let mut tar = self
            .source
            .stream(
                "GET",
                &format!(
                    "/containers/{}/archive?path={}",
                    escape(&from),
                    query_value(super::volumes::MOUNT_PATH)
                ),
            )
            .await?;
        let answer = self
            .target
            .upload_stream(
                "PUT",
                &format!("/containers/{}/archive?path=%2F", escape(&into)),
                "application/x-tar",
                &mut tar.body,
                LONG,
                progress,
            )
            .await?;
        self.target.check(&answer, &[200])?;
        // Done: the helpers go, the volume stays.
        cleanup.armed = false;
        Ok(())
    }

    /// Re-creates the container on Colima from Docker Desktop's `inspect`, stopped. Its user networks are made first when missing.
    pub async fn create_container(&self, container: &MigrationContainer) -> DeskResult<()> {
        let inspect = self
            .source
            .send(
                "GET",
                &format!("/containers/{}/json", escape(&container.id)),
                None,
                &[200],
                None,
            )
            .await?;
        let json: Value = decode(&inspect.body, "container inspect")?;
        let networks = networks_of(&json);
        for name in &networks {
            self.ensure_network(name).await?;
        }
        let body = create_body(&json);
        self.target
            .send(
                "POST",
                &format!("/containers/create?name={}", query_value(&container.name)),
                Some(
                    serde_json::to_vec(&body)
                        .map_err(|e| errors::invalid_response(&e.to_string()))?,
                ),
                &[201],
                None,
            )
            .await?;
        // `create` takes one network; the others are joined after.
        for name in networks.iter().skip(1) {
            let connect =
                json!({ "Container": container.name, "EndpointConfig": endpoint_of(&json, name) });
            self.target
                .send(
                    "POST",
                    &format!("/networks/{}/connect", escape(name)),
                    Some(
                        serde_json::to_vec(&connect)
                            .map_err(|e| errors::invalid_response(&e.to_string()))?,
                    ),
                    &[200],
                    None,
                )
                .await?;
        }
        Ok(())
    }

    /// Makes a user network on Colima like Docker Desktop's (driver, labels, internal, attachable; Docker picks the subnet) when it is
    /// missing.
    async fn ensure_network(&self, name: &str) -> DeskResult<()> {
        let there = self
            .target
            .send(
                "GET",
                &format!("/networks/{}", escape(name)),
                None,
                &[200, 404],
                None,
            )
            .await?;
        if there.head.status != 404 {
            return Ok(());
        }
        let original = self
            .source
            .send(
                "GET",
                &format!("/networks/{}", escape(name)),
                None,
                &[200],
                None,
            )
            .await?;
        let json: Value = serde_json::from_slice(&original.body).unwrap_or(Value::Null);
        let mut body = Map::new();
        body.insert("Name".into(), json!(name));
        body.insert(
            "Driver".into(),
            json.get("Driver")
                .cloned()
                .unwrap_or_else(|| json!("bridge")),
        );
        for key in ["Labels", "Internal", "Attachable", "EnableIPv6", "Options"] {
            if let Some(value) = json.get(key).filter(|v| !v.is_null()) {
                body.insert(key.into(), value.clone());
            }
        }
        self.target
            .send(
                "POST",
                "/networks/create",
                Some(
                    serde_json::to_vec(&Value::Object(body))
                        .map_err(|e| errors::invalid_response(&e.to_string()))?,
                ),
                &[201],
                None,
            )
            .await?;
        Ok(())
    }
}

/// The user networks of an inspected container, the one of `NetworkMode` first.
pub fn networks_of(json: &Value) -> Vec<String> {
    let mut ordered: Vec<String> = json
        .pointer("/NetworkSettings/Networks")
        .and_then(Value::as_object)
        .map(|n| n.keys().cloned().collect())
        .unwrap_or_default();
    ordered.retain(|n| !BUILT_IN_NETWORKS.contains(&n.as_str()));
    ordered.sort();
    if let Some(mode) = json
        .pointer("/HostConfig/NetworkMode")
        .and_then(Value::as_str)
    {
        if let Some(at) = ordered.iter().position(|n| n == mode) {
            let first = ordered.remove(at);
            ordered.insert(0, first);
        }
    }
    ordered
}

/// What a network connection of an inspected container keeps: its aliases (the container's own short id is not one).
pub fn endpoint_of(json: &Value, network: &str) -> Value {
    let id: String = json
        .get("Id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .chars()
        .take(12)
        .collect();
    let aliases: Vec<Value> = json
        .pointer(&format!("/NetworkSettings/Networks/{network}/Aliases"))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|x| x.as_str() != Some(id.as_str()))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    if aliases.is_empty() {
        json!({})
    } else {
        json!({ "Aliases": aliases })
    }
}

/// The create body: the container's settings, never its identity (id, hostname, state) or runtime facts.
pub fn create_body(json: &Value) -> Value {
    let config = json.get("Config").cloned().unwrap_or(Value::Null);
    let host = json.get("HostConfig").cloned().unwrap_or(Value::Null);
    let mut body = Map::new();
    for key in [
        "Image",
        "Env",
        "Cmd",
        "Entrypoint",
        "WorkingDir",
        "Labels",
        "ExposedPorts",
        "Tty",
        "OpenStdin",
        "StdinOnce",
        "User",
        "StopSignal",
        "Healthcheck",
    ] {
        if let Some(value) = config.get(key).filter(|v| !v.is_null()) {
            body.insert(key.into(), value.clone());
        }
    }
    let mut host_config = Map::new();
    for key in [
        "PortBindings",
        "RestartPolicy",
        "Privileged",
        "CapAdd",
        "CapDrop",
        "ExtraHosts",
        "Init",
        "ShmSize",
        "Memory",
        "NanoCpus",
        "LogConfig",
    ] {
        if let Some(value) = host.get(key).filter(|v| !v.is_null()) {
            host_config.insert(key.into(), value.clone());
        }
    }
    // Mounts by kind: a volume by its name, a host folder by its path (it must be shared with the machine to work).
    let mut binds: Vec<Value> = vec![];
    for mount in json
        .get("Mounts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        let destination = mount
            .get("Destination")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let read_only = if mount.get("RW").and_then(Value::as_bool) == Some(false) {
            ":ro"
        } else {
            ""
        };
        let source = match mount.get("Type").and_then(Value::as_str) {
            Some("volume") => mount.get("Name").and_then(Value::as_str),
            Some("bind") => mount.get("Source").and_then(Value::as_str),
            _ => None,
        };
        if let Some(source) = source {
            binds.push(json!(format!("{source}:{destination}{read_only}")));
        }
    }
    if !binds.is_empty() {
        host_config.insert("Binds".into(), Value::Array(binds));
    }
    let networks = networks_of(json);
    if let Some(first) = networks.first() {
        host_config.insert("NetworkMode".into(), json!(first));
        body.insert(
            "NetworkingConfig".into(),
            json!({ "EndpointsConfig": { first: endpoint_of(json, first) } }),
        );
    } else if let Some(mode) = host
        .get("NetworkMode")
        .and_then(Value::as_str)
        .filter(|m| ["host", "none"].contains(m))
    {
        host_config.insert("NetworkMode".into(), json!(mode));
    }
    body.insert("HostConfig".into(), Value::Object(host_config));
    Value::Object(body)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The client

/// Free bytes from a usage read: none when the disk size is unknown (zero) or the numbers do not add up.
pub fn free_of(usage: &VmUsage) -> Option<i64> {
    (usage.disk_total_bytes > 0 && usage.disk_used_bytes >= 0)
        .then(|| (usage.disk_total_bytes - usage.disk_used_bytes).max(0))
}

/// The live Migrate client: Docker Desktop through the Docker context `desktop-linux` of the Docker config, the machines through Colima's
/// own sockets (`<colima home>/<machine>/docker.sock`).
pub struct LiveMigration {
    docker_config: PathBuf,
    colima_home: PathBuf,
    /// Where the machine's free disk comes from (Colima's `usage`: a read-only `df` over `colima ssh`); none: it is not read.
    machines: Option<Arc<dyn Machines>>,
}

impl LiveMigration {
    pub fn new(docker_config: impl Into<PathBuf>, colima_home: impl Into<PathBuf>) -> Self {
        Self {
            docker_config: docker_config.into(),
            colima_home: colima_home.into(),
            machines: None,
        }
    }

    /// Reads the machine's free disk through `machines.usage` (ia-S59): the disk under `/var/lib/docker` less what is used.
    pub fn with_machines(mut self, machines: Arc<dyn Machines>) -> Self {
        self.machines = Some(machines);
        self
    }

    /// The machine's free disk in bytes; none when it cannot be read (the sheet then says nothing about room, ia-S59).
    async fn free_bytes_of(&self, machine: &str) -> Option<i64> {
        let usage = self
            .machines
            .as_ref()?
            .usage(&TargetId::colima(machine))
            .await
            .ok()?;
        free_of(&usage)
    }

    /// The socket of the `desktop-linux` context, read from the context store (no docker program).
    pub fn desktop_socket(&self) -> Option<String> {
        self.context_socket(DOCKER_DESKTOP_CONTEXT)
    }

    /// The unix socket of a Docker context, read from the context store of the Docker config (no docker program; nothing is changed).
    pub fn context_socket(&self, context: &str) -> Option<String> {
        let entries = std::fs::read_dir(self.docker_config.join("contexts/meta")).ok()?;
        for entry in entries.flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path().join("meta.json")) else {
                continue;
            };
            let Ok(meta) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if meta.get("Name").and_then(Value::as_str) != Some(context) {
                continue;
            }
            let host = meta
                .pointer("/Endpoints/docker/Host")
                .and_then(Value::as_str)
                .unwrap_or_default();
            return socket_path_of_endpoint(host);
        }
        None
    }

    fn engine(path: impl Into<PathBuf>) -> Arc<DockerEngine> {
        Arc::new(DockerEngine::new(Arc::new(UnixTransport::new(path))))
    }

    fn machine_engine(&self, machine: &str) -> DeskResult<Arc<DockerEngine>> {
        let socket = self.colima_home.join(machine).join("docker.sock");
        if !socket.exists() {
            return Err(DeskError::machine_not_running(machine));
        }
        Ok(Self::engine(socket))
    }
}

#[async_trait]
impl Migration for LiveMigration {
    async fn find(&self) -> DockerDesktopStatus {
        let Some(socket) = self.desktop_socket() else {
            return DockerDesktopStatus::NotInstalled;
        };
        if answers(&Self::engine(&socket)).await {
            DockerDesktopStatus::Running { socket }
        } else {
            DockerDesktopStatus::NotRunning { socket }
        }
    }

    /// Docker Desktop when its context exists (running or not), then OrbStack when its `orbstack` context exists and answers (ia-S68).
    async fn sources(&self) -> Vec<MigrationOrigin> {
        let mut list = vec![];
        match self.find().await {
            DockerDesktopStatus::NotInstalled => {}
            status => list.push(MigrationOrigin::docker_desktop(status)),
        }
        if let Some(socket) = self.context_socket(ORBSTACK_CONTEXT) {
            if answers(&Self::engine(&socket)).await {
                list.push(MigrationOrigin::orbstack(socket));
            }
        }
        list
    }

    async fn inventory(&self, socket: &str) -> DeskResult<MigrationInventory> {
        inventory(&Self::engine(socket)).await
    }

    async fn target_names(&self, machine: &str) -> DeskResult<MigrationTargetNames> {
        target_names(&*self.machine_engine(machine)?).await
    }

    async fn free_bytes(&self, machine: &str) -> Option<i64> {
        self.free_bytes_of(machine).await
    }

    async fn copy(
        &self,
        socket: &str,
        machine: &str,
        item: &MigrationItem,
    ) -> DeskResult<EventStream<MigrationProgress>> {
        let migration = DockerMigration::new(Self::engine(socket), self.machine_engine(machine)?);
        let item = item.clone();
        Ok(spawn_stream(
            move |tx: Sender<DeskResult<MigrationProgress>>| async move {
                let progress_tx = tx.clone();
                let mut progress = move |sent: i64| {
                    let _ = progress_tx.try_send(Ok(MigrationProgress::Bytes(sent)));
                };
                migration.copy(&item, &mut progress).await
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_mig_04_a_reference_is_split_into_repository_and_tag() {
        assert_eq!(
            split_reference("nginx:1.27"),
            ("nginx".into(), "1.27".into())
        );
        assert_eq!(
            split_reference("acme/store-api:1.4"),
            ("acme/store-api".into(), "1.4".into())
        );
        // A registry port is not a tag.
        assert_eq!(
            split_reference("localhost:5000/app"),
            ("localhost:5000/app".into(), "latest".into())
        );
        assert_eq!(
            split_reference("localhost:5000/app:2"),
            ("localhost:5000/app".into(), "2".into())
        );
        assert_eq!(split_reference("redis"), ("redis".into(), "latest".into()));
    }

    /// CASE-IA-50 (ia-S59): the shared part of each image comes from `system df`.
    #[test]
    fn case_ia_50_shared_sizes_come_from_system_df() {
        let df = json!({"Images": [
            {"Id": "sha256:a", "Size": 1100, "SharedSize": 1000},
            {"Id": "sha256:b", "Size": 50, "SharedSize": -1},
            {"Id": "sha256:c", "Size": 70}
        ]});
        let shared = shared_sizes(&df);
        assert_eq!(shared.get("sha256:a"), Some(&1000));
        assert_eq!(shared.len(), 1);
        assert!(shared_sizes(&json!({})).is_empty());
    }

    #[test]
    fn case_mig_04_an_image_path_keeps_its_slashes() {
        assert_eq!(image_path("acme/store-api:1.4"), "acme/store-api:1.4");
        assert_eq!(image_path("a b/c"), "a%20b/c");
    }

    fn inspect() -> Value {
        json!({
            "Id": "0123456789abcdef0123",
            "Config": {
                "Image": "nginx:1.27", "Env": ["A=1"], "Cmd": ["nginx"], "Entrypoint": null,
                "WorkingDir": "/app", "Labels": {"com.docker.compose.project": "store"},
                "ExposedPorts": {"80/tcp": {}}, "Hostname": "0123456789ab", "Tty": false
            },
            "HostConfig": {
                "NetworkMode": "store_default", "RestartPolicy": {"Name": "always"},
                "PortBindings": {"80/tcp": [{"HostPort": "8080"}]}, "Binds": ["ignored"], "AutoRemove": true
            },
            "Mounts": [
                {"Type": "volume", "Name": "store_db-data", "Destination": "/var/lib/data", "RW": true},
                {"Type": "bind", "Source": "/Users/me/site", "Destination": "/site", "RW": false},
                {"Type": "tmpfs", "Destination": "/tmp"}
            ],
            "NetworkSettings": {"Networks": {
                "bridge": {}, "store_default": {"Aliases": ["web", "0123456789ab"]}, "store_extra": {}
            }},
            "State": {"Running": true}
        })
    }

    #[test]
    fn case_mig_04_the_create_body_keeps_the_settings_and_drops_the_identity() {
        let body = create_body(&inspect());
        assert_eq!(body["Image"], "nginx:1.27");
        assert_eq!(body["Env"], json!(["A=1"]));
        assert_eq!(body["WorkingDir"], "/app");
        assert_eq!(body["Labels"]["com.docker.compose.project"], "store");
        // The identity and the runtime facts are not copied.
        assert!(body.get("Hostname").is_none());
        assert!(body.get("State").is_none());
        // Null settings are left out.
        assert!(body.get("Entrypoint").is_none());
        let host = &body["HostConfig"];
        assert_eq!(host["RestartPolicy"]["Name"], "always");
        assert_eq!(host["PortBindings"]["80/tcp"][0]["HostPort"], "8080");
        assert!(host.get("AutoRemove").is_none());
        // Mounts: a volume by its name, a folder by its path (read only kept), tmpfs not at all; the old Binds are not copied.
        assert_eq!(
            host["Binds"],
            json!(["store_db-data:/var/lib/data", "/Users/me/site:/site:ro"])
        );
        // The first user network is the one of the create; the container's own short id is not an alias.
        assert_eq!(host["NetworkMode"], "store_default");
        assert_eq!(
            body["NetworkingConfig"]["EndpointsConfig"]["store_default"]["Aliases"],
            json!(["web"])
        );
    }

    #[test]
    fn case_mig_04_the_user_networks_come_with_the_mode_first() {
        let json = inspect();
        assert_eq!(networks_of(&json), ["store_default", "store_extra"]);
        // `store_extra` is the mode: it goes first.
        let mut other = json.clone();
        other["HostConfig"]["NetworkMode"] = json!("store_extra");
        assert_eq!(networks_of(&other), ["store_extra", "store_default"]);
        assert_eq!(endpoint_of(&json, "store_extra"), json!({}));
        // Host or none networking is kept as the mode when there is no user network.
        let host_mode = json!({"HostConfig": {"NetworkMode": "host"}, "NetworkSettings": {"Networks": {"host": {}}}});
        let body = create_body(&host_mode);
        assert_eq!(body["HostConfig"]["NetworkMode"], "host");
        assert!(body.get("NetworkingConfig").is_none());
    }

    #[test]
    fn case_mig_01_docker_desktop_is_found_through_its_context_and_only_then() {
        let dir = tempfile::tempdir().unwrap();
        let meta = dir.path().join("contexts/meta");
        let write = |hash: &str, name: &str, host: &str| {
            std::fs::create_dir_all(meta.join(hash)).unwrap();
            std::fs::write(
                meta.join(hash).join("meta.json"),
                json!({"Name": name, "Endpoints": {"docker": {"Host": host}}}).to_string(),
            )
            .unwrap();
        };
        let live = LiveMigration::new(dir.path(), dir.path().join("colima"));
        // No contexts at all: not installed.
        assert_eq!(live.desktop_socket(), None);
        assert_eq!(
            futures_lite::future::block_on(live.find()),
            DockerDesktopStatus::NotInstalled
        );
        // Another context is not Docker Desktop.
        write("a", "colima", "unix:///tmp/colima.sock");
        assert_eq!(live.desktop_socket(), None);
        // Its context, but a socket that is not there: not running (nothing listens on a path in a private folder).
        let socket = dir.path().join("docker.sock");
        write(
            "b",
            "desktop-linux",
            &format!("unix://{}", socket.display()),
        );
        assert_eq!(
            live.desktop_socket().as_deref(),
            Some(socket.to_str().unwrap())
        );
        assert_eq!(
            futures_lite::future::block_on(live.find()),
            DockerDesktopStatus::NotRunning {
                socket: socket.to_string_lossy().to_string()
            }
        );
        // A machine that is not running has no socket: said in words.
        let error = futures_lite::future::block_on(live.target_names("default")).unwrap_err();
        assert_eq!(error.code, ErrorCode::MachineNotRunning);
    }
}
