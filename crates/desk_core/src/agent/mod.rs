//! The agent client side (AGT-005, AGT-006): installing `deskd` on a host over SSH, and targets that talk to it.
//!
//! * [`remote`]: running one command on a host through `ssh` ([`Remote`], [`SshRemote`]);
//! * [`binaries`]: the `deskd` binaries the app carries, one per system, with their checksums ([`BinarySource`], [`DirBinaries`]);
//! * [`install`]: detect, install, upgrade, remove ([`Installer`]);
//! * [`session`]: the long `ssh host deskd serve --stdio` session ([`SshDialer`], [`AgentRoute`]);
//! * [`targets`]: the Docker, Kube, Logs, Exec and Archive clients that prefer the agent and fall back ([`AgentTargets`]).
//!
//! Spec: `docs/spec-agent-install.md`. Executor-neutral, like the rest of the crate: threads for the processes, `async-channel` for the waiting.

pub mod binaries;
pub mod install;
pub mod remote;
pub mod session;
pub mod targets;

#[cfg(test)]
mod tests;

pub use binaries::{AgentBinary, BinarySource, DirBinaries, Platform};
pub use install::{AgentStatus, InstallOutcome, InstallStep, InstalledAgent, Installer};
pub use remote::{Output, Remote, SshRemote};
pub use session::{AgentDialer, AgentRoute, AgentSession, SshDialer};
pub use targets::AgentTargets;
