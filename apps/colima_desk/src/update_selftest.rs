// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `colima_desk --update-selftest <status|check|install>`: the update path of the real program, driven from a shell, for the end-to-end
//! proofs (`packaging/test/update-*.sh`). It does what Settings' Check for Updates… and the window's Install Update do, through the same
//! [`desk_update::Updates`], and prints one JSON line per step. It exists only for a feed on this computer (updates-S08): without
//! `COLIMA_DESK_UPDATE_FEED` set to a folder or a 127.0.0.1 address it refuses to run, so it never reaches the public feed.
//!
//! - `status`: the installed version and the state
//! - `check`: check the feed and (automatic downloads are on) download what it finds
//! - `install`: Install Update: check, download and hand over to the applier, then return; the caller exits and the applier relaunches the
//!   new version. Exit code 0 = handed over; 3 = no update; 1 = an error (printed in words, with the hint).

use crate::env::AppEnv;
use crate::updates;
use desk_update::{FeedLocation, UpdateState, UpdateStatus};
use serde_json::json;

pub const FLAG: &str = "--update-selftest";

/// The step asked for (`status`, `check`, `install`), when the command line is `--update-selftest <step>`.
pub fn requested(args: &[String]) -> Option<String> {
    let at = args.iter().position(|a| a == FLAG)?;
    Some(args.get(at + 1).cloned().unwrap_or_default())
}

fn state_word(state: &UpdateState) -> &'static str {
    match state {
        UpdateState::Idle => "idle",
        UpdateState::Checking => "checking",
        UpdateState::UpToDate => "up-to-date",
        UpdateState::Available(_) => "available",
        UpdateState::Downloading { .. } => "downloading",
        UpdateState::Ready(_) => "ready",
        UpdateState::Applying(_) => "applying",
        UpdateState::Failed(_) => "failed",
    }
}

/// One JSON line on stdout, and appended to the file `COLIMA_DESK_UPDATE_SELFTEST_OUT` names when it is set. The Mac applier starts the
/// new version through `open`, which does not hand over stdout: a proof that must read what the relaunched process says reads that file.
fn line(step: &str, status: &UpdateStatus, error: Option<&desk_update::UpdateError>) {
    let text = json!({
        "step": step,
        "version": status.current_version,
        "state": state_word(&status.state),
        "available": status.state.release().map(|r| r.version.clone()),
        "notes": status.state.release().map(|r| r.notes_markdown.clone()),
        "can_update": status.can_update,
        "reason": status.reason,
        "error": error.map(|e| json!({"message": e.message, "hint": e.recovery})),
    })
    .to_string();
    println!("{text}");
    if let Some(path) = std::env::var_os("COLIMA_DESK_UPDATE_SELFTEST_OUT") {
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(file, "{text}");
        }
    }
}

/// Run one step; the process exit code.
pub fn run(step: &str) -> i32 {
    if !matches!(step, "status" | "check" | "install") {
        eprintln!("colima_desk: {FLAG} needs status, check or install");
        return 2;
    }
    let env = match AppEnv::from_process() {
        Ok(env) => env,
        Err(e) => {
            eprintln!("colima_desk: {e}");
            return 2;
        }
    };
    let local = env
        .var("COLIMA_DESK_UPDATE_FEED")
        .and_then(|f| FeedLocation::parse(f).ok())
        .is_some_and(|f| f.is_local());
    if !local {
        eprintln!(
            "colima_desk: {FLAG} runs only against a feed on this computer: set COLIMA_DESK_UPDATE_FEED to a folder or http://127.0.0.1:<port>"
        );
        return 2;
    }
    let updates = updates::real(&env);
    futures_lite::future::block_on(async {
        let status = updates.status().await;
        if step == "status" {
            line("status", &status, None);
            return 0;
        }
        let checked = updates.check().await;
        match &checked {
            Ok(status) => line("check", status, None),
            Err(error) => {
                line("check", &status, Some(error));
                return 1;
            }
        }
        let status = checked.expect("checked above");
        if step == "check" {
            return 0;
        }
        if status.state.release().is_none() {
            return 3;
        }
        match updates.install_and_restart().await {
            Ok(()) => {
                line("install", &updates.status().await, None);
                0
            }
            Err(error) => {
                line("install", &updates.status().await, Some(&error));
                1
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_names_the_step() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(requested(&args(&[])), None);
        assert_eq!(requested(&args(&["--backend", "fake"])), None);
        assert_eq!(
            requested(&args(&["--update-selftest", "check"])).as_deref(),
            Some("check")
        );
        assert_eq!(
            requested(&args(&["--update-selftest"])).as_deref(),
            Some("")
        );
    }
}
