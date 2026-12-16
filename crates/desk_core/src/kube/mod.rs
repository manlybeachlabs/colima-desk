//! kube: the kubectl adapter for any kubeconfig file and context (ENG-005).
//!
//! `KubeAdapter` implements `desk_model::clients::Kube`; `KubeAdapter::logs()` and `::exec()` give the pod parts of `Logs` and `Exec`.
//! Every call runs `kubectl [--kubeconfig <file>] --context <context> ...` with the PATH of a login shell, so the auth plugins of a
//! kubeconfig (`gke-gcloud-auth-plugin`, `aws`, `kubelogin`) are found when a desktop launcher started the app.
//! Spec: `docs/spec-kubernetes.md` (Targets and auth); cases: `docs/test-cases-engine-kube.md`.

mod adapter;
mod errors;
mod parse;
mod parse_more;
pub mod proc;
mod pty;
mod target;

#[cfg(test)]
mod tests;

pub use adapter::{KubeAdapter, KubeConfig, KubeExec, KubeLogs, SHELL_COMMAND};
pub use errors::classify as classify_kubectl_error;
pub use parse_more::base64_text;
pub use target::KubeTarget;
