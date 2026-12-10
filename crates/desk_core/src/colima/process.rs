// Adapted from Colima Desk's `LimaHostAgent.swift`.
//! The process that runs a Colima machine: Lima's host agent (QEMU runs under it). Its pid is in `<LIMA_HOME>/colima[-<profile>]/ha.pid`.
//! Read only; the process is never signalled.

use super::config_file::{lima_instance, Env};
use desk_model::{DeskError, DeskResult, ErrorCode, MachineProcessSample};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Instant;

fn unreadable() -> DeskError {
    DeskError::new(
        ErrorCode::CommandFailed,
        "The machine's process could not be read",
    )
    .with_recovery("Try again in a moment")
}

/// The pid in the file; none when there is no file or no number.
pub fn pid(profile: &str, env: &Env) -> Option<i32> {
    std::fs::read_to_string(lima_instance(profile, env).join("ha.pid"))
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// One reading of the host agent of `profile`.
pub fn sample_profile(profile: &str, env: &Env) -> DeskResult<MachineProcessSample> {
    let pid = pid(profile, env).ok_or_else(|| {
        DeskError::new(
            ErrorCode::CommandFailed,
            "The machine's process was not found",
        )
        .with_recovery("Start the machine, or try again in a moment")
    })?;
    sample(pid)
}

fn wall_nanos() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos() as u64 + 1
}

/// CPU time and memory of `pid`: from `/proc` where it exists, else from `ps`.
pub fn sample(pid: i32) -> DeskResult<MachineProcessSample> {
    let (cpu_time_nanos, memory_bytes) = from_proc(pid)
        .or_else(|| from_ps(pid))
        .ok_or_else(unreadable)?;
    Ok(MachineProcessSample {
        pid,
        cpu_time_nanos,
        memory_bytes,
        wall_nanos: wall_nanos(),
    })
}

/// `/proc/<pid>/stat` (utime and stime in clock ticks, 100 a second on Linux) and `statm` (resident pages of 4096 bytes).
fn from_proc(pid: i32) -> Option<(u64, i64)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after = &stat[stat.rfind(')')? + 1..];
    let fields: Vec<&str> = after.split_whitespace().collect();
    let utime: u64 = fields.get(11)?.parse().ok()?;
    let stime: u64 = fields.get(12)?.parse().ok()?;
    let statm = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
    let pages: i64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    Some(((utime + stime) * 10_000_000, pages * 4096))
}

fn from_ps(pid: i32) -> Option<(u64, i64)> {
    let out = Command::new("ps")
        .args(["-o", "cputime=,rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let mut parts = text.split_whitespace();
    let cpu = parse_cpu_time(parts.next()?)?;
    let rss_kb: i64 = parts.next()?.parse().ok()?;
    Some((cpu, rss_kb * 1024))
}

/// `[dd-][hh:]mm:ss[.ff]` as nanoseconds.
pub(crate) fn parse_cpu_time(text: &str) -> Option<u64> {
    let (days, rest) = match text.split_once('-') {
        Some((d, r)) => (d.parse::<u64>().ok()?, r),
        None => (0, text),
    };
    let mut seconds = 0f64;
    for part in rest.split(':') {
        seconds = seconds * 60.0 + part.parse::<f64>().ok()?;
    }
    Some(((days as f64 * 86_400.0 + seconds) * 1e9) as u64)
}
