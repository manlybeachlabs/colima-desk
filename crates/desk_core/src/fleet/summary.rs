// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The words under the list of a fleet run.

use super::run::TargetState;

/// How many failures the line names before "and N more".
const NAMED: usize = 3;

/// The result line of a finished run: "3 done, 1 failed: staging-2: Connection timed out after 10 s". Only the kinds that happened are
/// named; the failures come last, each with its target and plain cause.
pub fn summarize<'a>(rows: impl IntoIterator<Item = (&'a str, &'a TargetState)>) -> String {
    let (mut done, mut skipped, mut cancelled, mut open) = (0, 0, 0, 0);
    let mut failed: Vec<String> = vec![];
    for (name, state) in rows {
        match state {
            TargetState::Done(_) => done += 1,
            TargetState::Skipped(_) => skipped += 1,
            TargetState::Cancelled => cancelled += 1,
            TargetState::Failed(e) => failed.push(format!("{name}: {}", e.message)),
            TargetState::Waiting | TargetState::Running(_) => open += 1,
        }
    }
    let mut parts: Vec<String> = vec![];
    if done > 0 {
        parts.push(format!("{done} done"));
    }
    if skipped > 0 {
        parts.push(format!("{skipped} skipped"));
    }
    if cancelled > 0 {
        parts.push(format!("{cancelled} cancelled"));
    }
    if open > 0 {
        parts.push(format!("{open} not finished"));
    }
    if !failed.is_empty() {
        let n = failed.len();
        let mut listed = failed
            .iter()
            .take(NAMED)
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        if n > NAMED {
            listed.push_str(&format!("; and {} more", n - NAMED));
        }
        parts.push(format!("{n} failed: {listed}"));
    }
    if parts.is_empty() {
        "Nothing to run".to_string()
    } else {
        parts.join(", ")
    }
}

/// The line while it runs: "2 of 4 finished".
pub fn progress_line<'a>(rows: impl IntoIterator<Item = &'a TargetState>) -> String {
    let (mut total, mut finished) = (0, 0);
    for s in rows {
        total += 1;
        if s.is_finished() {
            finished += 1;
        }
    }
    format!("{finished} of {total} finished")
}
