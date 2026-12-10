// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! What one fleet action does on one target.

use super::run::{FleetTarget, TargetState};
use desk_model::{
    Container, ContainerAction, DeskClients, DeskError, ErrorCode, Reachability, TestReport,
};

/// Which containers a restart means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainerSelector {
    /// Containers with exactly these names.
    Names(Vec<String>),
    /// Containers with this label, and this value when one is given.
    Label { key: String, value: Option<String> },
}

impl ContainerSelector {
    pub fn matches(&self, c: &Container) -> bool {
        match self {
            Self::Names(names) => names.iter().any(|n| n.trim_start_matches('/') == c.name),
            Self::Label { key, value } => match (c.labels.get(key), value) {
                (Some(_), None) => true,
                (Some(have), Some(want)) => have == want,
                (None, _) => false,
            },
        }
    }

    /// "web, db" or "label tier=front".
    pub fn words(&self) -> String {
        match self {
            Self::Names(names) => names.join(", "),
            Self::Label { key, value: None } => format!("label {key}"),
            Self::Label {
                key,
                value: Some(v),
            } => format!("label {key}={v}"),
        }
    }

    /// Reads what a person typed: names separated by commas or spaces, or `key=value` (or just `key`) as a label.
    pub fn parse_names(text: &str) -> Self {
        Self::Names(
            text.split(|c: char| c == ',' || c.is_whitespace())
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_string)
                .collect(),
        )
    }

    pub fn parse_label(text: &str) -> Self {
        match text.trim().split_once('=') {
            Some((k, v)) => Self::Label {
                key: k.trim().to_string(),
                value: Some(v.trim().to_string()).filter(|v| !v.is_empty()),
            },
            None => Self::Label {
                key: text.trim().to_string(),
                value: None,
            },
        }
    }

    /// Whether it names nothing yet (a restart with no name or label cannot run).
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Names(n) => n.is_empty(),
            Self::Label { key, .. } => key.is_empty(),
        }
    }
}

/// An action that can run on many targets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FleetOp {
    /// Remove unused images; `all` also removes images no container uses, not only the untagged ones.
    PruneImages {
        all: bool,
    },
    PullImage {
        reference: String,
    },
    RestartContainers {
        selector: ContainerSelector,
    },
    /// Try each connection again (the Test button of the page, on many).
    CheckConnections,
}

impl FleetOp {
    /// The title of the action: "Prune images", "Pull nginx:1.27".
    pub fn title(&self) -> String {
        match self {
            Self::PruneImages { all: false } => "Prune images".into(),
            Self::PruneImages { all: true } => "Prune all unused images".into(),
            Self::PullImage { reference } => format!("Pull {reference}"),
            Self::RestartContainers { selector } => {
                format!("Restart containers ({})", selector.words())
            }
            Self::CheckConnections => "Check connections".into(),
        }
    }

    /// The question for a prod target: "Prune images on prod-1?".
    pub fn question(&self, target: &str) -> String {
        match self {
            Self::PruneImages { .. } => format!("Prune images on {target}?"),
            Self::PullImage { reference } => format!("Pull {reference} on {target}?"),
            Self::RestartContainers { .. } => format!("Restart containers on {target}?"),
            Self::CheckConnections => format!("Check {target}?"),
        }
    }

    /// Whether it changes something on the target (checking does not).
    pub fn changes_target(&self) -> bool {
        !matches!(self, Self::CheckConnections)
    }

    /// Kubernetes clusters have no images and no Docker containers.
    fn needs_docker(&self) -> bool {
        !matches!(self, Self::CheckConnections)
    }

    /// Runs the op on one target; `report` gets the progress lines.
    pub(super) async fn run_on(
        &self,
        clients: &DeskClients,
        target: &FleetTarget,
        report: &(dyn Fn(String) + Send + Sync),
    ) -> TargetState {
        if self.needs_docker() && target.kubernetes {
            return TargetState::Skipped(
                "A Kubernetes cluster has no Docker images or containers".into(),
            );
        }
        match self.act(clients, target, report).await {
            Ok(detail) => TargetState::Done(detail),
            Err(e) => TargetState::Failed(e),
        }
    }

    async fn act(
        &self,
        clients: &DeskClients,
        target: &FleetTarget,
        report: &(dyn Fn(String) + Send + Sync),
    ) -> Result<String, DeskError> {
        let id = &target.id;
        match self {
            Self::PruneImages { all } => {
                let r = clients.images.prune(id, *all).await?;
                Ok(if r.deleted.is_empty() {
                    "Nothing to remove".to_string()
                } else {
                    format!(
                        "Removed {} image{}, freed {}",
                        r.deleted.len(),
                        plural(r.deleted.len()),
                        bytes_text(r.reclaimed_bytes)
                    )
                })
            }
            Self::PullImage { reference } => {
                let stream = clients.images.pull(id, reference).await?;
                while let Ok(item) = stream.recv().await {
                    let p = item?;
                    // One line per step, not one per layer tick.
                    if p.current_bytes.is_none() {
                        report(p.status);
                    }
                }
                Ok(format!("Pulled {reference}"))
            }
            Self::RestartContainers { selector } => {
                let all = clients.containers.list(id).await?;
                let hit: Vec<&Container> = all.iter().filter(|c| selector.matches(c)).collect();
                if hit.is_empty() {
                    return Ok("No container matches".into());
                }
                let mut failed: Vec<String> = vec![];
                let mut done = 0;
                for (i, c) in hit.iter().enumerate() {
                    report(format!(
                        "Restarting {} ({} of {})",
                        c.name,
                        i + 1,
                        hit.len()
                    ));
                    match clients
                        .containers
                        .act(id, &c.id, ContainerAction::Restart)
                        .await
                    {
                        Ok(()) => done += 1,
                        Err(e) => failed.push(format!("{}: {}", c.name, e.message)),
                    }
                }
                if failed.is_empty() {
                    Ok(format!("Restarted {done} container{}", plural(done)))
                } else {
                    Err(DeskError::new(
                        ErrorCode::CommandFailed,
                        format!(
                            "Restarted {done} of {}, then {}",
                            hit.len(),
                            failed.join("; ")
                        ),
                    ))
                }
            }
            Self::CheckConnections => {
                let rows = clients.connections.list().await?;
                let row = rows
                    .into_iter()
                    .find(|r| &r.connection.id() == id)
                    .ok_or_else(|| DeskError::target_not_found(id))?;
                let report = clients.connections.test(&row.connection).await?;
                check_text(&report)
            }
        }
    }
}

fn check_text(report: &TestReport) -> Result<String, DeskError> {
    match &report.reachability {
        Reachability::Reachable { latency_ms } => {
            let mut parts = vec!["Reachable".to_string(), format!("{latency_ms} ms")];
            if let Some(e) = &report.engine {
                parts.push(format!("Docker {}", e.version));
            }
            if let Some(v) = &report.kube_version {
                parts.push(format!("Kubernetes {v}"));
            }
            Ok(parts.join(" · "))
        }
        Reachability::Unreachable { error, .. } => Err(error.clone()),
        Reachability::Connecting => Err(DeskError::new(
            ErrorCode::HostUnreachable,
            "Still connecting",
        )),
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

/// "1.2 GB", "340 MB", "12 KB": decimal units, as the Mac shows file sizes.
pub(super) fn bytes_text(bytes: i64) -> String {
    let b = bytes.max(0) as f64;
    let (value, unit) = if b >= 1e9 {
        (b / 1e9, "GB")
    } else if b >= 1e6 {
        (b / 1e6, "MB")
    } else if b >= 1e3 {
        (b / 1e3, "KB")
    } else {
        return format!("{} bytes", bytes.max(0));
    };
    if value >= 100.0 {
        format!("{value:.0} {unit}")
    } else {
        format!("{value:.1} {unit}")
    }
}
