//! Images, volumes, networks and what goes with them. Counterpart of `Sources/DeskKit/Domain/Resources.swift`, `Hub.swift` and
//! `Clients/UploadProgress.swift`.

use crate::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A Docker image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerImage {
    /// `sha256:...`
    pub id: String,
    /// `repo:tag` references; empty for a dangling image.
    pub tags: Vec<String>,
    pub size_bytes: i64,
    pub created: Timestamp,
    /// Containers that use the image.
    #[serde(default)]
    pub containers: u32,
    #[serde(default)]
    pub architecture: String,
}

impl ContainerImage {
    pub fn is_dangling(&self) -> bool {
        self.tags.is_empty()
    }

    pub fn short_id(&self) -> &str {
        let bare = self.id.strip_prefix("sha256:").unwrap_or(&self.id);
        &bare[..bare.len().min(12)]
    }
}

/// One progress message of an image pull.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullProgress {
    /// Layer id, none for overall messages.
    #[serde(default)]
    pub layer: Option<String>,
    /// e.g. `Downloading`, `Pull complete`, `Status: Downloaded newer image for nginx:latest`.
    pub status: String,
    #[serde(default)]
    pub current_bytes: Option<i64>,
    #[serde(default)]
    pub total_bytes: Option<i64>,
}

impl PullProgress {
    pub fn status(status: impl Into<String>) -> Self {
        Self {
            layer: None,
            status: status.into(),
            current_bytes: None,
            total_bytes: None,
        }
    }
}

/// What a prune gave back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PruneResult {
    pub deleted: Vec<String>,
    pub reclaimed_bytes: i64,
}

/// A Docker volume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Volume {
    pub name: String,
    pub driver: String,
    pub mountpoint: String,
    pub created: Timestamp,
    /// Bytes used; none when unknown.
    #[serde(default)]
    pub size_bytes: Option<i64>,
    /// Containers that mount it.
    #[serde(default)]
    pub used_by: Vec<String>,
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
}

impl Volume {
    pub fn compose_project(&self) -> Option<&str> {
        self.labels
            .get(crate::container::COMPOSE_PROJECT_LABEL)
            .map(String::as_str)
    }
}

/// A Docker network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Network {
    pub id: String,
    pub name: String,
    /// `bridge`, `host`, `null`, `overlay`, ...
    pub driver: String,
    /// `local` or `swarm`.
    pub scope: String,
    #[serde(default)]
    pub subnet: Option<String>,
    #[serde(default)]
    pub gateway: Option<String>,
    #[serde(default, rename = "internal")]
    pub is_internal: bool,
    /// Names of the attached containers.
    #[serde(default)]
    pub containers: Vec<String>,
    pub created: Timestamp,
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
}

impl Network {
    /// `bridge`, `host` and `none` come with Docker and cannot be removed.
    pub fn is_built_in(&self) -> bool {
        matches!(self.name.as_str(), "bridge" | "host" | "none")
    }
}

/// The New Network sheet's fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkCreateSpec {
    pub name: String,
    pub driver: String,
    #[serde(default)]
    pub ipv6: bool,
    #[serde(default)]
    pub subnet: Option<String>,
}

impl NetworkCreateSpec {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            driver: "bridge".into(),
            ipv6: false,
            subnet: None,
        }
    }

    /// `a.b.c.d/n` with each part in range.
    pub fn is_ipv4_cidr(text: &str) -> bool {
        let Some((addr, prefix)) = text.split_once('/') else {
            return false;
        };
        let prefix_ok = !prefix.is_empty()
            && prefix.chars().all(|c| c.is_ascii_digit())
            && prefix.parse::<u8>().is_ok_and(|n| n <= 32);
        let parts: Vec<&str> = addr.split('.').collect();
        prefix_ok
            && parts.len() == 4
            && parts.iter().all(|p| {
                !p.is_empty()
                    && p.len() <= 3
                    && p.chars().all(|c| c.is_ascii_digit())
                    && p.parse::<u16>().is_ok_and(|n| n <= 255)
            })
    }
}

/// Docker's rule for a volume name: a letter or digit first, then letters, digits, dot, dash or underscore; at least two characters.
/// Returns the problem in plain words, or none when the name is fine (an empty name is fine: Docker picks one).
pub fn volume_name_problem(name: &str, existing: &[String]) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    if existing.iter().any(|e| e == name) {
        return Some(format!("A volume named {name} already exists"));
    }
    if name.chars().count() < 2 {
        return Some("Use at least two characters".into());
    }
    if !name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
    {
        return Some("Start with a letter or a digit".into());
    }
    if name
        .chars()
        .any(|c| !c.is_ascii_alphanumeric() && !"._-".contains(c))
    {
        return Some("Use letters, digits, dot, dash and underscore only".into());
    }
    None
}

/// An image of Docker Hub's search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubImage {
    pub name: String,
    pub description: String,
    pub stars: u32,
    pub official: bool,
}

/// A tag of a Docker Hub repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubTag {
    pub name: String,
    pub last_updated: Option<Timestamp>,
    pub platforms: Vec<String>,
}

/// Progress of a load or import from a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadProgress {
    pub sent_bytes: i64,
    pub total_bytes: i64,
    /// The images or volumes made, set on the last message.
    #[serde(default)]
    pub made: Option<Vec<String>>,
}

impl UploadProgress {
    pub fn fraction(&self) -> f64 {
        if self.total_bytes > 0 {
            (self.sent_bytes as f64 / self.total_bytes as f64).min(1.0)
        } else {
            0.0
        }
    }

    pub fn is_done(&self) -> bool {
        self.made.is_some()
    }
}

/// A Docker or Kubernetes context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeskContext {
    pub name: String,
    /// Docker endpoint (`unix:///...`, `ssh://...`, `tcp://...`) or Kubernetes cluster server.
    pub endpoint: String,
    #[serde(default)]
    pub is_current: bool,
}
