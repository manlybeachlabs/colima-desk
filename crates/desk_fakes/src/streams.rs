//! Scripted streams: log lines and stats (`World+Containers.swift`).

use crate::docker::find_container;
use crate::machines::usage_of;
use crate::World;
use async_trait::async_trait;
use chrono::Duration as D;
use desk_model::*;

/// The n-th scripted line of a container or pod.
pub(crate) fn log_line(name: &str, n: i64, now: Timestamp) -> LogLine {
    const MESSAGES: [&str; 6] = [
        "GET / 200 0.8ms",
        "GET /health 200 0.2ms",
        "worker heartbeat",
        "POST /api/orders 201 12ms",
        "cache miss for key session:",
        "WARN slow query 210ms",
    ];
    let m = MESSAGES[(n % 6) as usize];
    let text = if m.ends_with("session:") {
        format!("{name} | {m}{n}")
    } else {
        format!("{name} | {m}")
    };
    LogLine {
        stream: if n % 9 == 8 {
            LogStream::Stderr
        } else {
            LogStream::Stdout
        },
        time: Some(now - D::seconds(500 - n)),
        text,
    }
}

pub(crate) fn sample(c: &Container, tick: i64, now: Timestamp) -> ContainerStats {
    let seed = (c.name.bytes().map(|b| b as i64).sum::<i64>() % 40) as f64;
    let wave = (tick as f64 / 3.0).sin() * 4.0;
    let t = tick as f64;
    // A counter that only grows, with a smooth uneven rate.
    let cumulative = |base: f64, depth: f64, period: f64| {
        base * (t + depth * period * (1.0 - (t / period).cos()))
    };
    ContainerStats {
        container_id: c.id.clone(),
        time: now + D::seconds(tick),
        cpu_percent: (seed / 4.0 + wave).max(0.1),
        memory_bytes: ((40.0 + seed * 6.0) as i64) << 20,
        memory_limit_bytes: 8 << 30,
        network_rx_bytes: tick * 2_048 + 1_000_000,
        network_tx_bytes: tick * 1_024 + 400_000,
        block_read_bytes: (seed as i64 + 1) * 60_000 + cumulative(40_000.0, 0.7, 5.0) as i64,
        block_write_bytes: (seed as i64 + 1) * 20_000 + cumulative(160_000.0, 0.5, 7.0) as i64,
        pids: 4 + (seed as u32) % 8,
    }
}

#[async_trait]
impl Logs for World {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
        options: LogOptions,
    ) -> DeskResult<EventStream<LogLine>> {
        let (name, running, now) = self.with(|i| -> DeskResult<_> {
            let n = i.docker(target)?;
            let c = find_container(&i.nodes[n], id)?;
            let ct = &i.nodes[n].content.containers[c];
            Ok((ct.name.clone(), ct.state.is_running(), i.now))
        })?;
        let w = self.clone();
        Ok(self.spawn_stream(move |tx| {
            let total: i64 = 120;
            let first = (total - options.tail.map(|t| t as i64).unwrap_or(total)).max(0);
            for n in first..total {
                if tx.send_blocking(Ok(log_line(&name, n, now))).is_err() {
                    return Ok(());
                }
            }
            if !(options.follow && running) {
                return Ok(());
            }
            let mut n = total;
            loop {
                w.sleep_open(tx, w.tick);
                if tx.send_blocking(Ok(log_line(&name, n, now))).is_err() {
                    return Ok(());
                }
                n += 1;
            }
        }))
    }

    async fn pod(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        _container: Option<&str>,
        tail: Option<u32>,
        _previous: bool,
    ) -> DeskResult<EventStream<LogLine>> {
        let now = self.with(|i| -> DeskResult<_> {
            let n = &i.nodes[i.kube(target)?];
            n.content
                .pods
                .iter()
                .find(|p| p.namespace == namespace && p.name == pod)
                .ok_or_else(|| DeskError::invalid_input(format!("No pod {namespace}/{pod}")))?;
            Ok(i.now)
        })?;
        let pod = pod.to_string();
        Ok(self.spawn_stream(move |tx| {
            let tail = tail.map(|t| t as i64).unwrap_or(50);
            for n in 0..50 {
                if n >= 50 - tail && tx.send_blocking(Ok(log_line(&pod, n, now))).is_err() {
                    break;
                }
            }
            Ok(())
        }))
    }
}

#[async_trait]
impl Stats for World {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
    ) -> DeskResult<EventStream<ContainerStats>> {
        let (c, now) = self.with(|i| -> DeskResult<_> {
            let n = i.docker(target)?;
            let k = find_container(&i.nodes[n], id)?;
            Ok((i.nodes[n].content.containers[k].clone(), i.now))
        })?;
        let w = self.clone();
        Ok(self.spawn_stream(move |tx| {
            if !c.state.is_running() {
                return Ok(());
            }
            let mut tick = 0;
            while tx.send_blocking(Ok(sample(&c, tick, now))).is_ok() {
                tick += 1;
                w.sleep_open(tx, w.tick);
            }
            Ok(())
        }))
    }

    async fn all(&self, target: &TargetId) -> DeskResult<EventStream<Vec<ContainerStats>>> {
        self.with(|i| i.docker(target))?;
        let w = self.clone();
        let target = target.clone();
        Ok(self.spawn_stream(move |tx| {
            let mut tick = 0;
            loop {
                let (running, now) = w.with(|i| -> DeskResult<_> {
                    let n = i.docker(&target)?;
                    Ok((
                        i.nodes[n]
                            .content
                            .containers
                            .iter()
                            .filter(|c| c.state.is_running())
                            .cloned()
                            .collect::<Vec<_>>(),
                        i.now,
                    ))
                })?;
                if tx
                    .send_blocking(Ok(running.iter().map(|c| sample(c, tick, now)).collect()))
                    .is_err()
                {
                    return Ok(());
                }
                tick += 1;
                w.sleep_open(tx, w.tick);
            }
        }))
    }

    async fn machine(&self, target: &TargetId) -> DeskResult<EventStream<VmUsage>> {
        self.with(|i| usage_of(i, target))?;
        let w = self.clone();
        let target = target.clone();
        Ok(self.spawn_stream(move |tx| loop {
            let u = w.with(|i| usage_of(i, &target))?;
            if tx.send_blocking(Ok(u)).is_err() {
                return Ok(());
            }
            w.sleep_open(tx, w.tick);
        }))
    }
}
