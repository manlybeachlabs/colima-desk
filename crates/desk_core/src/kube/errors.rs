//! kubectl's complaints as plain [`DeskError`]s: no kubectl, unreachable cluster, expired sign-in, forbidden, missing context.

use super::target::KubeTarget;
use desk_model::{DeskError, ErrorCode};

pub fn kubectl_missing() -> DeskError {
    DeskError::new(ErrorCode::KubectlMissing, "kubectl is not installed")
        .with_recovery("Install kubectl (on a Mac: brew install kubectl), then try again")
}

/// The first line of kubectl's stderr that says something, without kubectl's own `error: ` prefix.
fn clean(stderr: &str) -> String {
    let text = stderr.trim();
    let text = text
        .strip_prefix("error: ")
        .or_else(|| text.strip_prefix("Error: "))
        .unwrap_or(text);
    text.to_string()
}

/// The word after `executable ` in `exec: executable gke-gcloud-auth-plugin not found`.
fn missing_plugin(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let at = lower.find("executable ")? + "executable ".len();
    let name = text[at..].split_whitespace().next()?;
    lower.contains("not found").then(|| name.to_string())
}

/// Turns what a failed kubectl printed into the error a page shows.
pub fn classify(stderr: &str, target: &KubeTarget) -> DeskError {
    let text = clean(stderr);
    let lower = text.to_lowercase();
    let context = target.context.as_str();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));

    // The sign-in tool of the kubeconfig (an exec plugin) is not on the PATH: say which one.
    if let Some(name) = missing_plugin(&text) {
        return DeskError::new(
            ErrorCode::CommandFailed,
            format!("The sign-in tool {name} for {context} is not installed"),
        )
        .with_recovery(format!(
            "Install {name} (the cloud's CLI plugin), then try again"
        ));
    }
    if has(&[
        "unauthorized",
        "you must be logged in",
        "token has expired",
        "token expired",
        "token is expired",
        "has expired",
        "reauthenticat",
        "invalid_grant",
        "sso session",
        "gcloud auth login",
        "aws sso login",
        "az login",
        "getting credentials",
        "refresh token",
    ]) {
        return DeskError::kube_auth_expired(context);
    }
    if lower.contains("forbidden") {
        let sentence = text
            .split_once("(Forbidden): ")
            .map(|(_, rest)| rest)
            .unwrap_or(&text);
        return DeskError::new(
            ErrorCode::PermissionDenied,
            format!(
                "The cluster {context} refused this: {}",
                first_line(sentence)
            ),
        )
        .with_recovery("Ask the owner of the cluster for access");
    }
    if (lower.contains("context") && has(&["does not exist", "not found", "was not found"]))
        || lower.contains("no context exists")
    {
        if target.colima_profile.is_some() {
            let machine = target.colima_profile.as_deref().unwrap_or("default");
            return DeskError::new(
                ErrorCode::KubernetesOff,
                format!("Kubernetes is off on {machine}"),
            )
            .with_recovery(format!("Turn Kubernetes on for {machine}, then try again"));
        }
        return DeskError::new(
            ErrorCode::TargetNotFound,
            format!("The kubeconfig has no context named {context}"),
        )
        .with_recovery("Choose another connection or check the kubeconfig file");
    }
    if has(&[
        "no configuration has been provided",
        "unable to read",
        "no such file or directory",
    ]) && has(&["config", "kubeconfig"])
    {
        let file = target.kubeconfig.as_deref().unwrap_or("~/.kube/config");
        return DeskError::new(
            ErrorCode::TargetNotFound,
            format!("The kubeconfig file {file} cannot be read"),
        )
        .with_recovery("Check that the file exists, then press Test");
    }
    if lower.contains("is not running") {
        if let Some(profile) = &target.colima_profile {
            return DeskError::machine_not_running(profile);
        }
    }
    if has(&[
        "unable to connect",
        "connection refused",
        "was refused",
        "no such host",
        "i/o timeout",
        "dial tcp",
        "tls handshake timeout",
        "no route to host",
        "network is unreachable",
        "context deadline exceeded",
        "client.timeout",
    ]) {
        let hint = if target.colima_profile.is_some() {
            "Check that the machine is running and Kubernetes is on"
        } else {
            "Check the network or VPN and that the cluster is up, then try again"
        };
        return DeskError::new(
            ErrorCode::HostUnreachable,
            format!("The cluster {context} does not answer"),
        )
        .with_recovery(hint);
    }
    if lower.contains("does not have a service port") {
        return DeskError::new(ErrorCode::CommandFailed, first_line(&text))
            .with_recovery("Check the service's ports");
    }
    DeskError::new(
        ErrorCode::CommandFailed,
        if text.is_empty() {
            "kubectl failed".to_string()
        } else {
            first_line(&text)
        },
    )
}

fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .trim_end_matches('.')
        .to_string()
}

/// `No pod web-1 in default`, for kubectl's `(NotFound)`.
pub fn not_found(kind: &str, name: &str, namespace: &str) -> DeskError {
    DeskError::new(
        ErrorCode::CommandFailed,
        format!("No {kind} {name} in {namespace}"),
    )
    .with_recovery(format!("Check the {kind}s in {namespace}"))
}
