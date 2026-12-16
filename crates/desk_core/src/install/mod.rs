// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The live installer: probes a host (this computer or an SSH host), reads the latest releases and runs the steps of a plan. The plan
//! itself is `desk_model::install::plan` (pure). The probe only reads. A step runs only when the page's button asks for it; tests never
//! run one (they check the command line each step would get).

pub mod exec;
pub mod probe;
#[cfg(test)]
mod tests;

use async_trait::async_trait;
use desk_model::{
    DeskError, DeskResult, ErrorCode, EventStream, Install, InstallEvent, InstallPlanStep,
    ProbeFacts, ReleaseVersions, TargetId,
};
pub use exec::open_in_terminal;
use exec::{endpoint_of, launch_for, run_blocking, ssh_args, ExecSpec, Running};
use std::sync::Arc;

/// The live `Install` client (a unit struct, as the apps wire it; the running step is one per process).
#[derive(Debug, Clone, Copy, Default)]
pub struct LiveInstall;

fn running_step() -> Arc<Running> {
    static RUNNING: std::sync::OnceLock<Arc<Running>> = std::sync::OnceLock::new();
    RUNNING.get_or_init(Default::default).clone()
}

/// `v0.10.3` from the URL a `releases/latest` request ends at (`…/releases/tag/v0.10.3`).
pub fn parse_release_tag(url: &str) -> Option<String> {
    let tag = url.trim().rsplit_once("/tag/")?.1;
    let tag = tag.trim_start_matches('v');
    (!tag.is_empty() && tag.chars().all(|c| c.is_ascii_digit() || c == '.'))
        .then(|| tag.to_string())
}

fn run_capture(spec: ExecSpec, wait: std::time::Duration) -> DeskResult<String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut c = Command::new(&spec.program);
    c.args(&spec.args)
        .stdin(if spec.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = crate::spawn::SpawnRetrying::spawn_retrying(&mut c).map_err(|e| {
        DeskError::new(
            ErrorCode::CommandFailed,
            format!("{} could not be started: {e}", spec.program),
        )
    })?;
    if let (Some(text), Some(mut stdin)) = (spec.stdin, child.stdin.take()) {
        std::thread::spawn(move || {
            let _ = stdin.write_all(text.as_bytes());
        });
    }
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() > wait => {
                let _ = child.kill();
                return Err(
                    DeskError::new(ErrorCode::Timeout, "The host did not answer in time.")
                        .with_recovery("Check the connection, then try again."),
                );
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(40)),
            Err(e) => {
                return Err(DeskError::new(ErrorCode::CommandFailed, e.to_string()));
            }
        }
    }
    let out = child
        .wait_with_output()
        .map_err(|e| DeskError::new(ErrorCode::CommandFailed, e.to_string()))?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    if !out.status.success() && text.trim().is_empty() {
        let err = String::from_utf8_lossy(&out.stderr).to_string();
        let lines: Vec<String> = err.lines().map(String::from).collect();
        return Err(exec::failure(
            out.status.code(),
            &lines,
            spec.program == "ssh",
        ));
    }
    Ok(text)
}

#[async_trait]
impl Install for LiveInstall {
    async fn probe(&self, target: Option<&TargetId>) -> DeskResult<ProbeFacts> {
        let endpoint = endpoint_of(target)?;
        let spec = match &endpoint {
            Some(e) => ExecSpec {
                program: "ssh".into(),
                args: ssh_args(e, false, "sh -s"),
                stdin: Some(probe::PROBE_SCRIPT.into()),
            },
            None => ExecSpec {
                program: "sh".into(),
                args: vec!["-s".into()],
                stdin: Some(probe::PROBE_SCRIPT.into()),
            },
        };
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let _ = tx.send_blocking(run_capture(spec, std::time::Duration::from_secs(40)));
        });
        let out = rx
            .recv()
            .await
            .map_err(|_| DeskError::new(ErrorCode::CommandFailed, "The probe stopped"))??;
        let mut facts = probe::parse(&out);
        if endpoint.is_some() {
            // The desktop's own polkit agent says nothing about another computer.
            facts.pkexec = false;
        }
        Ok(facts)
    }

    async fn latest_versions(&self) -> DeskResult<ReleaseVersions> {
        let latest = |repo: &'static str| {
            let spec = ExecSpec {
                program: "curl".into(),
                args: vec![
                    "-fsSIL".into(),
                    "-m".into(),
                    "8".into(),
                    "-o".into(),
                    "/dev/null".into(),
                    "-w".into(),
                    "%{url_effective}".into(),
                    format!("https://github.com/{repo}/releases/latest"),
                ],
                stdin: None,
            };
            let (tx, rx) = async_channel::bounded(1);
            std::thread::spawn(move || {
                let _ = tx.send_blocking(
                    run_capture(spec, std::time::Duration::from_secs(12))
                        .ok()
                        .and_then(|u| parse_release_tag(&u)),
                );
            });
            rx
        };
        let (c, l) = (latest("abiosoft/colima"), latest("lima-vm/lima"));
        let defaults = ReleaseVersions::default();
        Ok(ReleaseVersions {
            colima: c.recv().await.ok().flatten().unwrap_or(defaults.colima),
            lima: l.recv().await.ok().flatten().unwrap_or(defaults.lima),
        })
    }

    async fn run_step(
        &self,
        target: Option<&TargetId>,
        step: &InstallPlanStep,
    ) -> DeskResult<EventStream<InstallEvent>> {
        let endpoint = endpoint_of(target)?;
        let user = std::env::var("USER").unwrap_or_default();
        let launch = launch_for(endpoint.as_ref(), step, &user)?;
        let (tx, rx) = async_channel::unbounded::<DeskResult<InstallEvent>>();
        let running = running_step();
        let via_ssh = endpoint.is_some();
        std::thread::spawn(move || {
            let sender = tx.clone();
            let result = run_blocking(launch, via_ssh, &running, &move |e| {
                sender.send_blocking(Ok(e)).is_ok()
            });
            if let Err(e) = result {
                let _ = tx.send_blocking(Err(e));
            }
        });
        Ok(rx)
    }

    async fn cancel(&self, _target: Option<&TargetId>) -> DeskResult<()> {
        running_step().stop();
        Ok(())
    }
}
