//! `cdesk stats [container]`: one measurement of a container, or of every running container of a target with a total row.
//! The first sample of a stream has no earlier reading, so the second one is printed (like `docker stats --no-stream`).

use super::block_on;
use crate::args::{Spec, TARGET_OPTIONS};
use crate::out::table;
use crate::{Cx, Fail, Res};
use chrono::Utc;
use desk_model::*;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Serialize)]
struct StatsReport {
    samples: Vec<ContainerStats>,
    total: Option<ContainerStats>,
}

pub fn bytes(value: i64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut n = value as f64;
    let mut u = 0;
    while n >= 1000.0 && u < units.len() - 1 {
        n /= 1000.0;
        u += 1;
    }
    if u == 0 {
        format!("{value} B")
    } else {
        format!("{n:.1} {}", units[u])
    }
}

/// `MemoryText.figure`: MB below 1 GiB, else GB; one decimal at most, none when whole.
pub fn memory_figure(bytes: i64) -> String {
    let v = bytes.max(0) as f64;
    let num = |x: f64| {
        let r = (x * 10.0).round() / 10.0;
        if r == r.round() {
            format!("{}", r as i64)
        } else {
            format!("{r:.1}")
        }
    };
    if v < (1u64 << 30) as f64 {
        format!("{} MB", num(v / (1u64 << 20) as f64))
    } else {
        format!("{} GB", num(v / (1u64 << 30) as f64))
    }
}

fn row(s: &ContainerStats, label: String) -> Vec<String> {
    let memory = if s.memory_limit_bytes > 0 {
        format!(
            "{} / {}",
            memory_figure(s.memory_bytes),
            memory_figure(s.memory_limit_bytes)
        )
    } else {
        memory_figure(s.memory_bytes)
    };
    vec![
        label,
        format!("{:.1}%", s.cpu_percent),
        memory,
        format!(
            "{} / {}",
            bytes(s.network_rx_bytes),
            bytes(s.network_tx_bytes)
        ),
        format!(
            "{} / {}",
            bytes(s.block_read_bytes),
            bytes(s.block_write_bytes)
        ),
        s.pids.to_string(),
    ]
}

pub fn run(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk stats",
        usage: " [options] [<container>]",
        about: "Live resource use of containers and machines. With a container name or id: CPU, memory, network and block I/O of that container. Without: every running container and a total.",
        flags: &[],
        options: &TARGET_OPTIONS,
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let container = p.arg(0).map(str::to_string);
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let mut report = StatsReport {
        samples: vec![],
        total: None,
    };
    if let Some(c) = &container {
        let stream = block_on(clients.stats.container(&target, c))?;
        let mut seen = 0;
        while let Ok(item) = block_on(stream.recv()) {
            let sample = item?;
            seen += 1;
            if seen == 2 {
                report.samples = vec![sample];
                break;
            }
        }
    } else {
        let stream = block_on(clients.stats.all(&target))?;
        let mut seen = 0;
        while let Ok(item) = block_on(stream.recv()) {
            let tick = item?;
            seen += 1;
            if seen == 2 {
                report.total = Some(ContainerStats::total(&tick, Utc::now()));
                report.samples = tick;
                break;
            }
        }
    }
    if report.samples.is_empty() && container.is_some() {
        return Err(DeskError::new(
            ErrorCode::ContainerNotFound,
            format!("No stats for {}", container.unwrap_or_default()),
        )
        .with_recovery("Is the container running?")
        .into());
    }
    // The memory limit of the total is the machine's memory (the sum of the containers' limits means nothing).
    if let Some(total) = report.total.as_mut() {
        if let Ok(m) = block_on(clients.machines.details(&target)) {
            if m.memory_bytes > 0 {
                total.memory_limit_bytes = m.memory_bytes;
            }
        }
    }
    let names: HashMap<String, String> = block_on(clients.containers.list(&target))
        .unwrap_or_default()
        .into_iter()
        .map(|c| (c.id, c.name))
        .collect();
    cx.print(&report, || {
        let mut rows: Vec<Vec<String>> = report
            .samples
            .iter()
            .map(|s| {
                row(
                    s,
                    names
                        .get(&s.container_id)
                        .cloned()
                        .unwrap_or_else(|| s.container_id.chars().take(12).collect()),
                )
            })
            .collect();
        if let Some(t) = &report.total {
            rows.push(row(t, "all containers".into()));
        }
        table(
            &[
                "NAME",
                "CPU",
                "MEMORY",
                "NET RX / TX",
                "BLOCK R / W",
                "PIDS",
            ],
            &rows,
        )
    });
    let _ = Fail::Exit(0);
    Ok(())
}
