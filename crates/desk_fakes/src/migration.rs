// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The fake world's Docker Desktop: what the world file's `docker_desktop` block says it has, copied into a machine of the world one item
//! at a time with progress (a step takes the world's `delay`). Nothing is read from this computer: a test or a picture never reaches a
//! real Docker Desktop. Docker Desktop itself is never changed. Counterpart of `FakeWorld`'s `FAKE_DOCKER_DESKTOP*` of the Swift fake.
//!
//! A name in the file's `fail` list cannot be given the first time (Docker Desktop's own words, "archive/tar: write too long"); the
//! failure is spent, so Try Again copies it.

use crate::state::fake_id;
use crate::world_file::{DesktopFile, DesktopStatus};
use crate::World;
use async_trait::async_trait;
use chrono::Duration as ChronoDuration;
use desk_model::*;

/// The socket the fake Docker Desktop "listens" on (a path the live backend never opens).
pub const FAKE_SOCKET: &str = "/tmp/colima-desk-fake/docker-desktop/docker.sock";

/// The socket the fake OrbStack "listens" on.
pub const FAKE_ORBSTACK_SOCKET: &str = "/tmp/colima-desk-fake/orbstack/docker.sock";

/// The fake source behind a socket, when it runs.
fn source_at<'a>(i: &'a mut crate::state::Inner, socket: &str) -> Option<&'a mut DesktopFile> {
    let source = match socket {
        FAKE_SOCKET => &mut i.desktop,
        FAKE_ORBSTACK_SOCKET => &mut i.orbstack,
        _ => return None,
    };
    (source.status == DesktopStatus::Running).then_some(source)
}

/// What Docker Desktop says when it cannot give an item (the fake dockerd's own words for a volume that changes during the copy).
const FAILURE: &str = "archive/tar: write too long";

#[async_trait]
impl Migration for World {
    async fn find(&self) -> DockerDesktopStatus {
        self.pause().await;
        self.with(|i| match i.desktop.status {
            DesktopStatus::NotInstalled => DockerDesktopStatus::NotInstalled,
            DesktopStatus::NotRunning => DockerDesktopStatus::NotRunning {
                socket: FAKE_SOCKET.into(),
            },
            DesktopStatus::Running => DockerDesktopStatus::Running {
                socket: FAKE_SOCKET.into(),
            },
        })
    }

    async fn sources(&self) -> Vec<MigrationOrigin> {
        let mut list = match self.find().await {
            DockerDesktopStatus::NotInstalled => vec![],
            status => vec![MigrationOrigin::docker_desktop(status)],
        };
        if self.with(|i| i.orbstack.status == DesktopStatus::Running) {
            list.push(MigrationOrigin::orbstack(FAKE_ORBSTACK_SOCKET));
        }
        list
    }

    async fn inventory(&self, socket: &str) -> DeskResult<MigrationInventory> {
        self.pause().await;
        self.with(|i| {
            i.check()?;
            match source_at(i, socket) {
                Some(source) => Ok(source.inventory.clone()),
                None => Err(DeskError::new(
                    ErrorCode::DockerUnreachable,
                    format!("Cannot reach Docker at {socket}: connection refused"),
                )),
            }
        })
    }

    async fn target_names(&self, machine: &str) -> DeskResult<MigrationTargetNames> {
        self.pause().await;
        let target = TargetId::colima(machine);
        self.with(|i| {
            let n = i.docker(&target)?;
            let content = &i.nodes[n].content;
            Ok(MigrationTargetNames {
                image_tags: content
                    .images
                    .iter()
                    .flat_map(|im| im.tags.iter().cloned())
                    .collect(),
                volumes: content.volumes.iter().map(|v| v.name.clone()).collect(),
                containers: content.containers.iter().map(|c| c.name.clone()).collect(),
                free_bytes: i.desktop.free_bytes,
            })
        })
    }

    async fn copy(
        &self,
        socket: &str,
        machine: &str,
        item: &MigrationItem,
    ) -> DeskResult<EventStream<MigrationProgress>> {
        let target = TargetId::colima(machine);
        self.with(|i| {
            i.docker(&target)?;
            if source_at(i, socket).is_none() {
                return Err(DeskError::new(
                    ErrorCode::DockerUnreachable,
                    "Docker Desktop is not running",
                ));
            }
            Ok(())
        })?;
        let socket = socket.to_string();
        let w = self.clone();
        let item = item.clone();
        Ok(self.spawn_stream(move |tx| {
            let name = item.name();
            let size = item.size();
            // The bytes move in four steps: the stream ends when the item is on the machine, or stops when the receiver is dropped.
            if size > 0 {
                for step in 1..=4i64 {
                    w.sleep_open(tx, w.delay);
                    if tx.is_closed() {
                        return Err(DeskError::cancelled(format!(
                            "The copy of {name} was stopped"
                        )));
                    }
                    let failing = step == 3 && w.with(|i| fails(i, &socket, &name));
                    if failing {
                        return Err(DeskError::new(ErrorCode::CommandFailed, FAILURE));
                    }
                    let _ = tx.send_blocking(Ok(MigrationProgress::Bytes(size * step / 4)));
                }
            } else {
                w.sleep_open(tx, w.delay);
                if w.with(|i| fails(i, &socket, &name)) {
                    return Err(DeskError::new(ErrorCode::CommandFailed, FAILURE));
                }
            }
            w.with(|i| arrive(i, &target, &item))
        }))
    }
}

/// The name is in the source's `fail` list: the failure is spent (Try Again copies it).
fn fails(i: &mut crate::state::Inner, socket: &str, name: &str) -> bool {
    match source_at(i, socket) {
        Some(source) if source.fail.iter().any(|f| f == name) => {
            source.fail.retain(|f| f != name);
            true
        }
        _ => false,
    }
}

/// The item is on the machine: it shows in the machine's lists.
fn arrive(i: &mut crate::state::Inner, target: &TargetId, item: &MigrationItem) -> DeskResult<()> {
    let n = i.docker(target)?;
    let created = i.now;
    let arch = i.image_arch();
    let name = item.name();
    let taken = || {
        DeskError::new(
            ErrorCode::InUse,
            format!("{name} is already in use on this machine"),
        )
    };
    match &item.source {
        MigrationSource::Image(image) => {
            let content = &mut i.nodes[n].content;
            for tag in &image.tags {
                // An image already there under one of the tags keeps it; the others are tagged on it.
                if let Some(have) = content.images.iter_mut().find(|im| im.tags.contains(tag)) {
                    for other in &image.tags {
                        if !have.tags.contains(other) {
                            have.tags.push(other.clone());
                        }
                    }
                    return Ok(());
                }
            }
            content.images.push(ContainerImage {
                id: image.id.clone(),
                tags: image.tags.clone(),
                size_bytes: image.size,
                created,
                containers: 0,
                architecture: arch.into(),
            });
        }
        MigrationSource::Volume(volume) => {
            let content = &mut i.nodes[n].content;
            if content.volumes.iter().any(|v| v.name == volume.name) {
                return Err(taken());
            }
            content.volumes.push(Volume {
                name: volume.name.clone(),
                driver: "local".into(),
                mountpoint: format!("/var/lib/docker/volumes/{}/_data", volume.name),
                created,
                size_bytes: Some(volume.size),
                used_by: vec![],
                labels: volume.labels.clone(),
            });
        }
        MigrationSource::Container(container) => {
            let content = &mut i.nodes[n].content;
            if content.containers.iter().any(|c| c.name == container.name) {
                return Err(taken());
            }
            let mut labels = std::collections::BTreeMap::new();
            if let Some(project) = &container.project {
                labels.insert(COMPOSE_PROJECT_LABEL.to_string(), project.clone());
            }
            let mut mounts: Vec<ContainerMount> = container
                .volumes
                .iter()
                .map(|v| ContainerMount {
                    kind: "volume".into(),
                    source: v.clone(),
                    destination: format!("/data/{v}"),
                    read_only: false,
                })
                .collect();
            mounts.extend(container.bind_paths.iter().map(|p| ContainerMount {
                kind: "bind".into(),
                source: p.clone(),
                destination: p.clone(),
                read_only: false,
            }));
            for volume in &container.volumes {
                if let Some(v) = content.volumes.iter_mut().find(|v| &v.name == volume) {
                    v.used_by.push(container.name.clone());
                }
            }
            content.containers.push(Container {
                id: fake_id(&format!("migrated-{}", container.name)),
                name: container.name.clone(),
                image: container.image.clone(),
                state: ContainerState::Created,
                status: "Created".into(),
                created: created - ChronoDuration::seconds(0),
                ports: vec![],
                labels,
                compose_project: container.project.clone(),
                compose_service: None,
                health: ContainerHealth::default(),
                restarts: 0,
                networks: container.networks.clone(),
                mounts,
            });
        }
    }
    i.record(
        n,
        format!("Copied {name} from Docker Desktop"),
        ActivityResult::Ok,
    );
    Ok(())
}
