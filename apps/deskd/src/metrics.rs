//! Host CPU, memory and disk. Read at run time from `/proc` (Linux hosts) and `df`; a host that has neither leaves the numbers out
//! instead of failing. The CPU share needs two readings: the first answer has none.

use desk_proto::HostInfo;
use std::process::Command;
use std::sync::Mutex;

#[derive(Default)]
pub struct HostReader {
    previous_cpu: Mutex<Option<(u64, u64)>>,
}

impl HostReader {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn read(&self) -> HostInfo {
        let (memory_total, memory_available) = std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|t| parse_meminfo(&t))
            .unzip();
        let cpu_percent = std::fs::read_to_string("/proc/stat")
            .ok()
            .and_then(|t| parse_cpu_total(&t))
            .and_then(|now| {
                let mut previous = self.previous_cpu.lock().unwrap();
                let percent = previous.and_then(|before| cpu_percent(before, now));
                *previous = Some(now);
                percent
            });
        let (disk_total, disk_free) = disk_of("/").unzip();
        HostInfo {
            name: hostname(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            cpu_count: std::thread::available_parallelism()
                .ok()
                .map(|n| n.get() as u32),
            cpu_percent,
            load_average: std::fs::read_to_string("/proc/loadavg")
                .ok()
                .and_then(|t| parse_loadavg(&t)),
            memory_total_bytes: memory_total,
            memory_available_bytes: memory_available,
            disk_total_bytes: disk_total,
            disk_free_bytes: disk_free,
        }
    }
}

fn hostname() -> String {
    for path in ["/proc/sys/kernel/hostname", "/etc/hostname"] {
        if let Ok(text) = std::fs::read_to_string(path) {
            if !text.trim().is_empty() {
                return text.trim().to_string();
            }
        }
    }
    if let Ok(output) = Command::new("hostname").output() {
        let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !name.is_empty() {
            return name;
        }
    }
    std::env::var("HOSTNAME").unwrap_or_else(|_| "unknown".into())
}

fn disk_of(path: &str) -> Option<(i64, i64)> {
    let output = Command::new("df").args(["-Pk", path]).output().ok()?;
    parse_df(&String::from_utf8_lossy(&output.stdout))
}

/// `(total, available)` bytes from `/proc/meminfo`.
pub fn parse_meminfo(text: &str) -> Option<(i64, i64)> {
    let kib = |name: &str| -> Option<i64> {
        let line = text.lines().find(|l| l.starts_with(name))?;
        line.split_whitespace()
            .nth(1)?
            .parse::<i64>()
            .ok()
            .map(|k| k * 1024)
    };
    Some((
        kib("MemTotal:")?,
        kib("MemAvailable:").or_else(|| kib("MemFree:"))?,
    ))
}

/// `(busy, total)` jiffies of the first `cpu` line of `/proc/stat`.
pub fn parse_cpu_total(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let fields: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|f| f.parse().ok())
        .collect();
    if fields.len() < 4 {
        return None;
    }
    let total: u64 = fields.iter().take(8).sum();
    let idle = fields[3] + fields.get(4).copied().unwrap_or(0); // idle + iowait
    Some((total.saturating_sub(idle), total))
}

/// The share busy between two readings, 0 to 100.
pub fn cpu_percent(before: (u64, u64), now: (u64, u64)) -> Option<f64> {
    let total = now.1.checked_sub(before.1).filter(|t| *t > 0)?;
    let busy = now.0.saturating_sub(before.0).min(total);
    Some((busy as f64 / total as f64 * 1000.0).round() / 10.0)
}

pub fn parse_loadavg(text: &str) -> Option<f64> {
    text.split_whitespace().next()?.parse().ok()
}

/// `(total, free)` bytes from `df -Pk` (POSIX format: one line of numbers in 1024-byte blocks).
pub fn parse_df(text: &str) -> Option<(i64, i64)> {
    let line = text.lines().nth(1)?;
    let fields: Vec<&str> = line.split_whitespace().collect();
    let total: i64 = fields.get(1)?.parse().ok()?;
    let free: i64 = fields.get(3)?.parse().ok()?;
    Some((total * 1024, free * 1024))
}
