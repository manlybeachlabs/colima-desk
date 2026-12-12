// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The fake world's installer: the probe answers from the world file's `probe` facts, the runner pretends to run steps (scripted output
//! and a download bar), and a finished step changes what the next probe finds, so a flow can install and then see Colima. Nothing is
//! ever run: the real install is never done by a test or a flow.

use crate::World;
use async_trait::async_trait;
use desk_model::*;
use std::collections::HashSet;
use std::sync::Mutex;

/// The worlds whose running step was asked to stop (keyed by the world's state address).
static CANCELLED: Mutex<Option<HashSet<usize>>> = Mutex::new(None);

impl World {
    /// What the install probe finds on this world's host (the file's `probe` facts; every fact left out has its default).
    pub fn probe_facts(&self) -> ProbeFacts {
        self.with(|i| i.probe.clone())
    }

    fn cancel_key(&self) -> usize {
        std::sync::Arc::as_ptr(&self.inner) as usize
    }

    fn cancel_requested(&self) -> bool {
        CANCELLED
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|s| s.contains(&self.cancel_key()))
    }

    fn set_cancel(&self, on: bool) {
        let mut guard = CANCELLED.lock().unwrap();
        let set = guard.get_or_insert_with(HashSet::new);
        if on {
            set.insert(self.cancel_key());
        } else {
            set.remove(&self.cancel_key());
        }
    }
}

/// The lines a step "prints", by step id: the package manager's chatter, curl's meter, the checksum lines.
fn script(step: &InstallPlanStep) -> (Vec<String>, bool) {
    let lines: Vec<&str> = match step.id.as_str() {
        "qemu" => vec![
            "Reading package lists...",
            "Unpacking qemu-system-x86 (1:8.2.2+ds-0ubuntu1.4) ...",
            "Setting up qemu-utils (1:8.2.2+ds-0ubuntu1.4) ...",
            "Setting up qemu-system-x86 (1:8.2.2+ds-0ubuntu1.4) ...",
        ],
        "lima-colima" | "lima" | "colima" | "docker" => vec![
            "  % Total    % Received  Time    Speed",
            "100 41.2M  100 41.2M  0:00:06  6.8M",
            "lima-2.3.1-Linux-x86_64.tar.gz: OK",
            "colima-Linux-x86_64: OK",
        ],
        "kvm" => vec!["Added the account to the kvm group."],
        "update" => vec!["Updating colima..."],
        _ => vec!["Installing...", "Done."],
    };
    (
        lines.into_iter().map(String::from).collect(),
        matches!(
            step.id.as_str(),
            "lima-colima" | "lima" | "colima" | "docker"
        ),
    )
}

#[async_trait]
impl Install for World {
    async fn probe(&self, target: Option<&TargetId>) -> DeskResult<ProbeFacts> {
        self.with(|i| i.check())?;
        self.pause().await;
        // This computer of a Mac world is a Mac; a host reached over SSH answers with the file's facts.
        if target.is_none() {
            if let Some(mac) = self.with(|i| i.local_probe.clone()) {
                return Ok(mac);
            }
        }
        Ok(self.probe_facts())
    }

    async fn run_step(
        &self,
        _target: Option<&TargetId>,
        step: &InstallPlanStep,
    ) -> DeskResult<EventStream<InstallEvent>> {
        self.with(|i| i.check())?;
        self.set_cancel(false);
        let w = self.clone();
        let step = step.clone();
        Ok(self.spawn_stream(move |tx| {
            let (lines, downloads) = script(&step);
            let fail = w.with(|i| match &i.probe.fake_fail_once {
                Some(id) if *id == step.id => i.probe.fake_fail_once.take().is_some(),
                _ => false,
            });
            let total = lines.len();
            for (n, line) in lines.into_iter().enumerate() {
                if w.cancel_requested() {
                    w.set_cancel(false);
                    return Err(DeskError::cancelled("The install was stopped"));
                }
                w.sleep_open(tx, w.delay);
                // A stop that comes while the step waits ends it before the line is printed.
                if w.cancel_requested() {
                    w.set_cancel(false);
                    return Err(DeskError::cancelled("The install was stopped"));
                }
                if tx.send_blocking(Ok(InstallEvent::Output(line))).is_err() {
                    return Ok(());
                }
                if downloads {
                    let p = (n + 1) as f32 / total as f32;
                    let _ = tx.send_blocking(Ok(InstallEvent::Progress(p * 0.9)));
                }
                if fail && n == 0 {
                    let _ = tx.send_blocking(Ok(InstallEvent::Output(
                        "curl: (6) Could not resolve host: github.com".into(),
                    )));
                    return Err(DeskError::new(
                        ErrorCode::HostUnreachable,
                        "github.com could not be reached.",
                    )
                    .with_recovery("Check the network, then press Retry."));
                }
            }
            // The step worked: the next probe finds what it installed.
            w.with(|i| {
                let versions = ReleaseVersions::default();
                match step.id.as_str() {
                    "qemu" => i.probe.qemu = true,
                    "lima" => i.probe.lima = true,
                    "docker" => {
                        i.probe.docker_cli = true;
                        i.probe.docker_version = Some("28.4".into());
                    }
                    "kvm" => i.probe.kvm = KvmFact::Usable,
                    "lima-colima" | "colima" | "brew" | "nix" | "update" => {
                        i.probe.lima = true;
                        i.probe.qemu = true;
                        i.probe.docker_cli = true;
                        i.probe.colima_version = Some(versions.colima);
                        i.colima_installed = true;
                        if step.id != "brew" && step.id != "nix" {}
                    }
                    _ => {}
                }
                if i.probe.colima_version.is_some() && i.probe.lima && i.probe.qemu {
                    i.colima_installed = true;
                }
            });
            Ok(())
        }))
    }

    async fn cancel(&self, _target: Option<&TargetId>) -> DeskResult<()> {
        self.set_cancel(true);
        Ok(())
    }
}
