// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! File > Migrate from Docker Desktop… (D-042, parity C17): what Docker Desktop has, what the Colima machine has already, and the plan
//! between them. Counterpart of `Sources/DeskKit/Domain/Migration.swift`. Nothing in Docker Desktop is changed or deleted: it is only
//! read (its volumes through a short-lived helper container that is removed after).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The Docker context Docker Desktop writes on a Mac.
pub const DOCKER_DESKTOP_CONTEXT: &str = "desktop-linux";
/// The Docker context OrbStack writes.
pub const ORBSTACK_CONTEXT: &str = "orbstack";
pub const DOCKER_DESKTOP: &str = "Docker Desktop";
pub const ORBSTACK: &str = "OrbStack";

/// One engine the Migrate sheet can copy from (docs/spec-connections-ia.md ia-S55, ia-S68): Docker Desktop (offered whenever its context
/// exists, so the sheet can say it is not running) or OrbStack (offered only when its context exists and answers).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationOrigin {
    /// "Docker Desktop", "OrbStack": the name in the sheet's words.
    pub name: String,
    /// Its Docker context (`desktop-linux`, `orbstack`): how to go back.
    pub context: String,
    pub status: DockerDesktopStatus,
}

impl MigrationOrigin {
    pub fn docker_desktop(status: DockerDesktopStatus) -> Self {
        Self {
            name: DOCKER_DESKTOP.into(),
            context: DOCKER_DESKTOP_CONTEXT.into(),
            status,
        }
    }

    pub fn orbstack(socket: impl Into<String>) -> Self {
        Self {
            name: ORBSTACK.into(),
            context: ORBSTACK_CONTEXT.into(),
            status: DockerDesktopStatus::Running {
                socket: socket.into(),
            },
        }
    }

    /// The socket, when it answers.
    pub fn running_socket(&self) -> Option<&str> {
        match &self.status {
            DockerDesktopStatus::Running { socket } => Some(socket),
            _ => None,
        }
    }
}

/// Where Docker Desktop stands, from its Docker context and its socket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DockerDesktopStatus {
    /// No `desktop-linux` context: Docker Desktop was never installed (or its context was removed).
    NotInstalled,
    /// The context exists but its socket does not answer: Docker Desktop is not running.
    NotRunning { socket: String },
    /// The context's socket answers.
    Running { socket: String },
}

impl DockerDesktopStatus {
    pub fn socket(&self) -> Option<&str> {
        match self {
            Self::NotInstalled => None,
            Self::NotRunning { socket } | Self::Running { socket } => Some(socket),
        }
    }
}

/// The socket path of a context endpoint (`unix:///Users/me/.docker/run/docker.sock`); none for anything that is not a unix socket.
pub fn socket_path_of_endpoint(endpoint: &str) -> Option<String> {
    let path = endpoint.strip_prefix("unix://")?;
    (!path.is_empty()).then(|| path.to_string())
}

/// One image of Docker Desktop: all its tags travel together (one `docker save` of the image).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MigrationImage {
    pub id: String,
    pub tags: Vec<String>,
    pub size: i64,
    /// The part of `size` in layers other images share (`SharedSize` of `system df`); 0 when unknown (ia-S59).
    #[serde(default)]
    pub shared: i64,
}

impl MigrationImage {
    /// The name shown and used for the copy: the first tag, else the short id.
    pub fn name(&self) -> String {
        match self.tags.first() {
            Some(tag) => tag.clone(),
            None => {
                let bare = self.id.strip_prefix("sha256:").unwrap_or(&self.id);
                bare.chars().take(12).collect()
            }
        }
    }
}

/// One volume of Docker Desktop with its labels (Compose's stay, so the volume belongs to its project on Colima too).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationVolume {
    pub name: String,
    pub size: i64,
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
}

/// One container of Docker Desktop: re-created (stopped) on Colima from its settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationContainer {
    pub id: String,
    pub name: String,
    pub image: String,
    /// Its Compose project (`com.docker.compose.project`), so the group shows on Colima too.
    #[serde(default)]
    pub project: Option<String>,
    /// Host folders it mounts (kept as paths; a warning says they must exist on the Mac and be shared with the machine).
    #[serde(default)]
    pub bind_paths: Vec<String>,
    /// Volumes it mounts by name.
    #[serde(default)]
    pub volumes: Vec<String>,
    /// Its user networks (not bridge, host or none): made on Colima first when missing.
    #[serde(default)]
    pub networks: Vec<String>,
}

/// What Docker Desktop has.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationInventory {
    #[serde(default)]
    pub images: Vec<MigrationImage>,
    #[serde(default)]
    pub volumes: Vec<MigrationVolume>,
    #[serde(default)]
    pub containers: Vec<MigrationContainer>,
}

impl MigrationInventory {
    pub fn is_empty(&self) -> bool {
        self.images.is_empty() && self.volumes.is_empty() && self.containers.is_empty()
    }
}

/// The names the Colima machine has already: an item whose name is taken is skipped and listed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationTargetNames {
    #[serde(default)]
    pub image_tags: BTreeSet<String>,
    #[serde(default)]
    pub volumes: BTreeSet<String>,
    #[serde(default)]
    pub containers: BTreeSet<String>,
    /// The machine's free disk room in bytes, when it is known (the sheet stops a copy that does not fit: docs/spec-connections-ia.md
    /// ia-S59). The fakes fill it here; the live adapter leaves it out and answers `Migration::free_bytes` from the machine's usage
    /// (`df` of `/var/lib/docker` over `colima ssh`, read only).
    #[serde(default)]
    pub free_bytes: Option<i64>,
}

/// The three kinds the sheet offers, in the order they are copied (a container needs its image and its volumes first).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MigrationKind {
    Images,
    Volumes,
    Containers,
}

impl MigrationKind {
    pub const ALL: [MigrationKind; 3] = [
        MigrationKind::Images,
        MigrationKind::Volumes,
        MigrationKind::Containers,
    ];

    /// The id part of the kind (`migrate-kind-images`).
    pub fn id(self) -> &'static str {
        match self {
            Self::Images => "images",
            Self::Volumes => "volumes",
            Self::Containers => "containers",
        }
    }
}

/// What one item is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MigrationSource {
    Image(MigrationImage),
    Volume(MigrationVolume),
    Container(MigrationContainer),
}

/// One thing to copy (or skipped, with the reason).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationItem {
    pub source: MigrationSource,
}

impl MigrationItem {
    pub fn new(source: MigrationSource) -> Self {
        Self { source }
    }

    pub fn kind(&self) -> MigrationKind {
        match self.source {
            MigrationSource::Image(_) => MigrationKind::Images,
            MigrationSource::Volume(_) => MigrationKind::Volumes,
            MigrationSource::Container(_) => MigrationKind::Containers,
        }
    }

    pub fn name(&self) -> String {
        match &self.source {
            MigrationSource::Image(image) => image.name(),
            MigrationSource::Volume(volume) => volume.name.clone(),
            MigrationSource::Container(container) => container.name.clone(),
        }
    }

    /// Bytes to move (a container has none: it is made from its settings).
    pub fn size(&self) -> i64 {
        match &self.source {
            MigrationSource::Image(image) => image.size,
            MigrationSource::Volume(volume) => volume.size,
            MigrationSource::Container(_) => 0,
        }
    }

    /// `images/nginx:1.27`, `volumes/uploads`, `containers/web`: one per item.
    pub fn id(&self) -> String {
        format!("{}/{}", self.kind().id(), self.name())
    }
}

/// What a press of Copy does: the items in copy order, the ones skipped because the name is taken, and the warnings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationPlan {
    pub items: Vec<MigrationItem>,
    pub skipped: Vec<MigrationItem>,
    /// Plain sentences ("web uses the folder /Users/me/site of your Mac. …").
    pub warnings: Vec<String>,
}

impl MigrationPlan {
    /// The plan for the kinds chosen. Images: skipped when every tag is on the machine already; volumes and containers: when the name is.
    /// Images by size (largest last, so the counts move early), volumes and containers by name; Compose containers stay together.
    pub fn make(
        inventory: &MigrationInventory,
        target: &MigrationTargetNames,
        kinds: &BTreeSet<MigrationKind>,
    ) -> MigrationPlan {
        let mut plan = MigrationPlan::default();
        if kinds.contains(&MigrationKind::Images) {
            let mut images: Vec<&MigrationImage> = inventory.images.iter().collect();
            images.sort_by_key(|i| (i.size, i.name()));
            for image in images {
                let item = MigrationItem::new(MigrationSource::Image(image.clone()));
                if !image.tags.is_empty()
                    && image.tags.iter().all(|t| target.image_tags.contains(t))
                {
                    plan.skipped.push(item);
                } else {
                    plan.items.push(item);
                }
            }
        }
        if kinds.contains(&MigrationKind::Volumes) {
            let mut volumes: Vec<&MigrationVolume> = inventory.volumes.iter().collect();
            volumes.sort_by(|a, b| a.name.cmp(&b.name));
            for volume in volumes {
                let item = MigrationItem::new(MigrationSource::Volume(volume.clone()));
                if target.volumes.contains(&volume.name) {
                    plan.skipped.push(item);
                } else {
                    plan.items.push(item);
                }
            }
        }
        if kinds.contains(&MigrationKind::Containers) {
            let mut containers: Vec<&MigrationContainer> = inventory.containers.iter().collect();
            // Containers with no Compose project sort last ("~" is after every letter), as the Swift plan does.
            containers.sort_by(|a, b| {
                (a.project.as_deref().unwrap_or("~"), &a.name)
                    .cmp(&(b.project.as_deref().unwrap_or("~"), &b.name))
            });
            for container in containers {
                let item = MigrationItem::new(MigrationSource::Container(container.clone()));
                if target.containers.contains(&container.name) {
                    plan.skipped.push(item);
                    continue;
                }
                plan.items.push(item);
                for path in &container.bind_paths {
                    plan.warnings.push(format!(
                        "{} uses the folder {path} of your Mac. It works on Colima only when that folder is shared with the machine.",
                        container.name
                    ));
                }
            }
        }
        plan
    }

    pub fn count(&self, kind: MigrationKind) -> usize {
        self.items.iter().filter(|i| i.kind() == kind).count()
    }

    pub fn bytes(&self, kind: MigrationKind) -> i64 {
        self.items
            .iter()
            .filter(|i| i.kind() == kind)
            .map(|i| i.size())
            .sum()
    }

    pub fn total_bytes(&self) -> i64 {
        self.items.iter().map(|i| i.size()).sum()
    }

    /// The least room the copy takes (ia-S59): every image's own layers, the largest shared part once, the volumes. Equal to
    /// [`MigrationPlan::total_bytes`] when no image shares layers.
    pub fn least_bytes(&self) -> i64 {
        let mut own = 0;
        let mut shared = 0;
        for item in &self.items {
            match &item.source {
                MigrationSource::Image(image) => {
                    let part = image.shared.clamp(0, image.size.max(0));
                    own += image.size - part;
                    shared = shared.max(part);
                }
                _ => own += item.size(),
            }
        }
        own + shared
    }
}

/// The progress of one item's copy: bytes moved so far (images and volumes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MigrationProgress {
    Bytes(i64),
}

#[cfg(test)]
mod tests {

    /// Ten images on one shared 1 GB base layer, 100 MB of their own each.
    pub(crate) fn shared_base() -> MigrationInventory {
        MigrationInventory {
            images: (0..10)
                .map(|n| MigrationImage {
                    id: format!("sha256:{n}"),
                    tags: vec![format!("app{n}:1")],
                    size: 1100 << 20,
                    shared: 1000 << 20,
                })
                .collect(),
            ..Default::default()
        }
    }

    /// CASE-IA-50 (ia-S59): the least room counts the shared layers once; with nothing shared it is the plain sum.
    #[test]
    fn case_ia_50_shared_layers_are_counted_once() {
        let all = MigrationKind::ALL.into_iter().collect();
        let plan = MigrationPlan::make(&shared_base(), &MigrationTargetNames::default(), &all);
        assert_eq!(plan.total_bytes(), 11_000 << 20);
        assert_eq!(plan.least_bytes(), 2000 << 20);
        let mut plain = shared_base();
        for image in &mut plain.images {
            image.shared = 0;
        }
        let plan = MigrationPlan::make(&plain, &MigrationTargetNames::default(), &all);
        assert_eq!(plan.least_bytes(), plan.total_bytes());
    }
    use super::*;

    fn inventory() -> MigrationInventory {
        MigrationInventory {
            images: vec![
                MigrationImage {
                    id: "sha256:a2".into(),
                    tags: vec!["postgres:16".into()],
                    size: 438 << 20,
                    shared: 0,
                },
                MigrationImage {
                    id: "sha256:a1".into(),
                    tags: vec!["nginx:1.27".into(), "nginx:latest".into()],
                    size: 192 << 20,
                    shared: 0,
                },
                MigrationImage {
                    id: "sha256:a4".into(),
                    tags: vec!["alpine:3.20".into()],
                    size: 8 << 20,
                    shared: 0,
                },
            ],
            volumes: vec![
                MigrationVolume {
                    name: "uploads".into(),
                    size: 3 << 20,
                    labels: BTreeMap::new(),
                },
                MigrationVolume {
                    name: "store_db-data".into(),
                    size: 54 << 20,
                    labels: BTreeMap::new(),
                },
            ],
            containers: vec![
                MigrationContainer {
                    id: "c3".into(),
                    name: "scratchpad".into(),
                    image: "alpine:3.20".into(),
                    project: None,
                    bind_paths: vec!["/Users/Shared/scratch".into()],
                    volumes: vec![],
                    networks: vec![],
                },
                MigrationContainer {
                    id: "c2".into(),
                    name: "store-db-1".into(),
                    image: "postgres:16".into(),
                    project: Some("store".into()),
                    bind_paths: vec![],
                    volumes: vec!["store_db-data".into()],
                    networks: vec!["store_default".into()],
                },
            ],
        }
    }

    fn all() -> BTreeSet<MigrationKind> {
        MigrationKind::ALL.into_iter().collect()
    }

    #[test]
    fn case_mig_03_the_plan_is_images_by_size_then_volumes_then_containers_by_project() {
        let plan = MigrationPlan::make(&inventory(), &MigrationTargetNames::default(), &all());
        let names: Vec<String> = plan.items.iter().map(|i| i.name()).collect();
        assert_eq!(
            names,
            [
                "alpine:3.20",
                "nginx:1.27",
                "postgres:16",
                "store_db-data",
                "uploads",
                "store-db-1",
                "scratchpad"
            ]
        );
        assert_eq!(plan.count(MigrationKind::Images), 3);
        assert_eq!(plan.bytes(MigrationKind::Volumes), 57 << 20);
        assert_eq!(plan.skipped.len(), 0);
    }

    #[test]
    fn case_mig_03_a_name_the_machine_has_is_skipped_and_a_mac_folder_is_warned() {
        let target = MigrationTargetNames {
            // An image is skipped only when every one of its tags is there.
            image_tags: ["nginx:1.27", "alpine:3.20"].map(String::from).into(),
            volumes: ["uploads"].map(String::from).into(),
            containers: ["store-db-1"].map(String::from).into(),
            free_bytes: None,
        };
        let plan = MigrationPlan::make(&inventory(), &target, &all());
        let skipped: Vec<String> = plan.skipped.iter().map(|i| i.name()).collect();
        assert_eq!(skipped, ["alpine:3.20", "uploads", "store-db-1"]);
        assert!(plan.items.iter().any(|i| i.name() == "nginx:1.27"));
        assert_eq!(
            plan.warnings,
            ["scratchpad uses the folder /Users/Shared/scratch of your Mac. It works on Colima only when that folder is shared with the machine."]
        );
    }

    #[test]
    fn case_mig_03_a_kind_switched_off_is_left_out() {
        let kinds: BTreeSet<_> = [MigrationKind::Volumes].into();
        let plan = MigrationPlan::make(&inventory(), &MigrationTargetNames::default(), &kinds);
        assert_eq!(plan.items.len(), 2);
        assert!(plan.warnings.is_empty());
    }

    #[test]
    fn case_mig_01_a_context_endpoint_is_a_socket_only_when_it_is_unix() {
        assert_eq!(
            socket_path_of_endpoint("unix:///Users/me/.docker/run/docker.sock").as_deref(),
            Some("/Users/me/.docker/run/docker.sock")
        );
        assert_eq!(socket_path_of_endpoint("tcp://10.0.0.1:2375"), None);
        assert_eq!(socket_path_of_endpoint("unix://"), None);
    }

    #[test]
    fn case_mig_03_an_image_with_no_tag_is_named_by_its_short_id() {
        let image = MigrationImage {
            id: "sha256:0123456789abcdef".into(),
            tags: vec![],
            size: 1,
            shared: 0,
        };
        assert_eq!(image.name(), "0123456789ab");
    }
}
