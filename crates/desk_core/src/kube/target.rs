//! Which kubeconfig file and which context a [`TargetId`] means.
//!
//! * `kube/<context>`: a context of the default kubeconfig (no `--kubeconfig`: kubectl reads `KUBECONFIG` or `~/.kube/config` itself).
//! * `kube/<file>#<context>`: a context of another file (`--kubeconfig <file>`).
//! * `colima/<profile>`: the machine's own cluster, context `colima` (profile `default`) or `colima-<profile>`, default kubeconfig.

use desk_model::{DeskError, DeskResult, ErrorCode, TargetId, DEFAULT_KUBECONFIG};

/// What `kubectl` is told: `--kubeconfig <file>` (when not the default) and `--context <context>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KubeTarget {
    /// The file as stored in the target id (may start with `~/`); none for the default kubeconfig.
    pub kubeconfig: Option<String>,
    pub context: String,
    /// The Colima profile when this is a machine's own cluster.
    pub colima_profile: Option<String>,
}

impl KubeTarget {
    pub fn from_id(id: &TargetId) -> DeskResult<Self> {
        let text = id.as_str();
        if let Some(profile) = text.strip_prefix("colima/") {
            if profile.is_empty() {
                return Err(DeskError::target_not_found(id));
            }
            let context = if profile == "default" {
                "colima".to_string()
            } else {
                format!("colima-{profile}")
            };
            return Ok(Self {
                kubeconfig: None,
                context,
                colima_profile: Some(profile.to_string()),
            });
        }
        if let Some(rest) = text.strip_prefix("kube/") {
            let (file, context) = match rest.rsplit_once('#') {
                Some((file, context)) if !file.is_empty() => (Some(file), context),
                _ => (None, rest),
            };
            if context.is_empty() {
                return Err(DeskError::target_not_found(id));
            }
            let kubeconfig = file
                .filter(|file| *file != DEFAULT_KUBECONFIG)
                .map(str::to_string);
            return Ok(Self {
                kubeconfig,
                context: context.to_string(),
                colima_profile: None,
            });
        }
        Err(DeskError::new(
            ErrorCode::Unsupported,
            format!("{id} is not a Kubernetes connection"),
        )
        .with_recovery("Choose a Kubernetes context or a Colima machine with Kubernetes on"))
    }

    /// The arguments in front of every kubectl command. `home` expands a leading `~/`.
    pub fn base_args(&self, home: Option<&str>) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(file) = &self.kubeconfig {
            args.push("--kubeconfig".to_string());
            args.push(expand_home(file, home));
        }
        args.push("--context".to_string());
        args.push(self.context.clone());
        args
    }
}

fn expand_home(path: &str, home: Option<&str>) -> String {
    match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => format!("{}/{rest}", home.trim_end_matches('/')),
        _ => path.to_string(),
    }
}
