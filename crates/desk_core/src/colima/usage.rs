// Adapted from colima-desktop's VMUsageProbe (MIT, Miro Hudak) through Colima Desk's `VMUsageProbe.swift`.
//! Reads resource use inside the VM over `colima ssh`.

use desk_model::{DeskError, DeskResult, ErrorCode, VmUsage};
use std::collections::HashMap;

const SEPARATOR: &str = "@@";

/// The shell script run in the VM (`/proc` and POSIX `df` print stable formats). Disk: the data disk under `/var/lib/docker`; the root disk
/// is the fallback.
pub fn script() -> String {
    [
        "cat /proc/loadavg",
        &format!("echo {SEPARATOR}"),
        "nproc",
        &format!("echo {SEPARATOR}"),
        "cat /proc/meminfo",
        &format!("echo {SEPARATOR}"),
        "df -P -B1 /var/lib/docker 2>/dev/null || df -P -B1 /",
        &format!("echo {SEPARATOR}"),
        "cat /proc/uptime",
    ]
    .join("; ")
}

fn invalid() -> DeskError {
    DeskError::new(
        ErrorCode::CommandFailed,
        "The machine's usage could not be read",
    )
    .with_recovery("Try again in a moment")
}

pub fn parse(output: &str) -> DeskResult<VmUsage> {
    let mut sections: Vec<Vec<&str>> = vec![];
    let mut current: Vec<&str> = vec![];
    for line in output.split('\n') {
        if line.trim() == SEPARATOR {
            if !current.is_empty() {
                sections.push(std::mem::take(&mut current));
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        sections.push(current);
    }
    if sections.len() < 4 {
        return Err(invalid());
    }
    let first = |s: &Vec<&str>| s.first().copied().unwrap_or("").to_string();
    let one: f64 = first(&sections[0])
        .split(' ')
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or_else(invalid)?;
    let cpus: i64 = first(&sections[1])
        .trim()
        .parse()
        .ok()
        .filter(|c| *c > 0)
        .ok_or_else(invalid)?;
    let mem = parse_meminfo(&sections[2]);
    let (Some(total), Some(available)) = (mem.get("MemTotal"), mem.get("MemAvailable")) else {
        return Err(invalid());
    };
    let disk = parse_df(&sections[3]);
    let uptime: f64 = sections
        .get(4)
        .and_then(|s| s.first())
        .and_then(|l| l.split(' ').next())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    Ok(VmUsage {
        cpu_percent: (one / cpus as f64 * 100.0).clamp(0.0, 100.0),
        memory_used_bytes: total - available,
        memory_total_bytes: *total,
        disk_used_bytes: disk.map_or(0, |d| d.1),
        disk_total_bytes: disk.map_or(0, |d| d.0),
        uptime_seconds: uptime as u64,
    })
}

fn parse_meminfo(lines: &[&str]) -> HashMap<String, i64> {
    let mut result = HashMap::new();
    for line in lines {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let mut values = rest.split(' ').filter(|v| !v.is_empty());
        let Some(value) = values.next().and_then(|v| v.parse::<i64>().ok()) else {
            continue;
        };
        let scale = if values.next() == Some("kB") { 1024 } else { 1 };
        result.insert(key.to_string(), value * scale);
    }
    result
}

/// The first data row of POSIX `df -P -B1` (the header is skipped): (total, used).
fn parse_df(lines: &[&str]) -> Option<(i64, i64)> {
    for line in lines {
        let fields: Vec<&str> = line.split(' ').filter(|f| !f.is_empty()).collect();
        if fields.len() >= 6 {
            if let (Ok(total), Ok(used)) = (fields[1].parse(), fields[2].parse()) {
                return Some((total, used));
            }
        }
    }
    None
}
