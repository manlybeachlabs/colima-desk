// Adapted from Colima Desk's `ColimaLogFiles.swift`.
//! The log files of one Colima profile, read only (never written, never truncated): Colima's daemon log, Lima's host agent log and the VM's
//! boot console.

use super::config_file::{lima_instance, state_folder, Env};
use desk_model::MachineLog;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// How much of the end of each file is read.
pub const TAIL_BYTES: u64 = 96 * 1024;
pub const TAIL_LINES: usize = 400;

/// The files of `profile`, in the order the tab shows them.
pub fn files(profile: &str, env: &Env) -> Vec<(&'static str, PathBuf)> {
    let instance = lima_instance(profile, env);
    vec![
        (
            "Colima",
            state_folder(env)
                .join(profile)
                .join("daemon")
                .join("daemon.log"),
        ),
        ("Lima", instance.join("ha.stderr.log")),
        ("Boot console", instance.join("serial.log")),
    ]
}

/// The last lines of every file of `profile`.
pub fn read(profile: &str, env: &Env) -> Vec<MachineLog> {
    files(profile, env)
        .into_iter()
        .map(|(title, path)| {
            let shown = path.to_string_lossy().to_string();
            match tail(&path) {
                Some(lines) => MachineLog {
                    title: title.into(),
                    path: shown,
                    lines,
                    exists: true,
                },
                None => MachineLog {
                    title: title.into(),
                    path: shown,
                    lines: vec![],
                    exists: false,
                },
            }
        })
        .collect()
}

/// The last [`TAIL_LINES`] lines of the last [`TAIL_BYTES`] bytes (a cut first line is dropped); none when the file cannot be opened.
pub fn tail(path: &Path) -> Option<Vec<String>> {
    let mut file = std::fs::File::open(path).ok()?;
    let size = file.seek(SeekFrom::End(0)).ok()?;
    let start = size.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut data = vec![];
    file.read_to_end(&mut data).ok()?;
    let text = String::from_utf8_lossy(&data);
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect();
    if start > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    let skip = lines.len().saturating_sub(TAIL_LINES);
    Some(lines.split_off(skip))
}
