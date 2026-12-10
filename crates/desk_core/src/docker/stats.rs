//! docker::stats: the `Stats` client trait for a Docker target, and the small helpers the other resource modules share
//! ([`support`]: threads that feed a stream, a join of futures, raw requests, dates, natural ordering).
//!
//! Counterpart of `Sources/DeskEngine/Docker/Stats/*.swift`. The engine streams one JSON object per second per container
//! (`GET /containers/{id}/stats`). CPU is a percentage of one CPU worked out from two readings:
//! `(Δ container CPU time / Δ machine CPU time) × online CPUs × 100`. The engine puts the earlier reading in `precpu_stats`; when that
//! is empty (the first sample) the last sample of this stream is the baseline, and without either CPU is 0.

use super::containers::{EngineSource, StaticEngines};
use super::http::{escape, DockerEngine};
use async_channel::Receiver;
use async_trait::async_trait;
use chrono::Utc;
use desk_model::clients::{EventStream, Stats};
use desk_model::*;
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

// ---------------------------------------------------------------------------------------------------------------------------------
// Helpers shared by the resource modules

pub(super) mod support {
    use super::super::errors;
    use super::super::http::{DockerEngine, HttpRequest, HttpResponse};
    use async_channel::{Receiver, Sender};
    use chrono::{DateTime, TimeZone, Utc};
    use desk_model::{DeskResult, Timestamp};
    use std::cmp::Ordering;
    use std::future::Future;
    use std::pin::Pin;
    use std::task::Poll;
    use std::time::Duration;

    /// A request of the Engine API whose status the caller maps itself (the answer is not checked).
    pub async fn raw(
        engine: &DockerEngine,
        method: &str,
        suffix: &str,
        body: Option<Vec<u8>>,
        timeout: Option<Duration>,
    ) -> DeskResult<HttpResponse> {
        let mut request = HttpRequest::new(method, engine.path(suffix).await?);
        if let Some(body) = body {
            request = request
                .with_header("Content-Type", "application/json")
                .with_body(body);
        }
        engine.http.send(&request, timeout).await
    }

    /// The message of an error answer (Docker's `{"message": ...}`), or `HTTP <status>`.
    pub fn error_message(response: &HttpResponse) -> String {
        let text = errors::message_from_body(&response.body);
        if text.is_empty() {
            format!("HTTP {}", response.head.status)
        } else {
            text
        }
    }

    /// Runs `work` on its own thread feeding `tx`: the executor-neutral way to feed an [`desk_model::clients::EventStream`]. The work
    /// ends, and drops whatever it holds (a connection), as soon as the receiver is dropped. An error is the last item.
    pub fn spawn_into<T, Fut>(tx: Sender<DeskResult<T>>, work: Fut)
    where
        T: Send + 'static,
        Fut: Future<Output = DeskResult<()>> + Send + 'static,
    {
        std::thread::spawn(move || {
            async_io::block_on(async move {
                let closed = tx.clone();
                let run = async {
                    if let Err(error) = work.await {
                        let _ = tx.send(Err(error)).await;
                    }
                };
                futures_lite::future::or(run, async {
                    closed.closed().await;
                })
                .await;
            });
        });
    }

    /// [`spawn_into`] with a new bounded channel.
    pub fn spawn_stream<T, Fut>(
        make: impl FnOnce(Sender<DeskResult<T>>) -> Fut,
    ) -> Receiver<DeskResult<T>>
    where
        T: Send + 'static,
        Fut: Future<Output = DeskResult<()>> + Send + 'static,
    {
        let (tx, rx) = async_channel::bounded(1024);
        let work = make(tx.clone());
        spawn_into(tx, work);
        rx
    }

    type Boxed<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

    /// Runs every future to the end together and returns the outputs in order.
    pub async fn join_all<'a, T: 'a>(futures: Vec<Boxed<'a, T>>) -> Vec<T> {
        let mut slots: Vec<(Option<Boxed<'a, T>>, Option<T>)> =
            futures.into_iter().map(|f| (Some(f), None)).collect();
        futures_lite::future::poll_fn(|cx| {
            let mut pending = false;
            for (future, output) in slots.iter_mut() {
                if let Some(f) = future {
                    match f.as_mut().poll(cx) {
                        Poll::Ready(value) => {
                            *output = Some(value);
                            *future = None;
                        }
                        Poll::Pending => pending = true,
                    }
                }
            }
            if pending {
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;
        slots.into_iter().filter_map(|(_, o)| o).collect()
    }

    /// An RFC 3339 date of the Engine API (nanoseconds are fine); the epoch when missing or unreadable.
    pub fn date(text: Option<&str>) -> Timestamp {
        text.and_then(|t| DateTime::parse_from_rfc3339(t).ok())
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|| epoch(0))
    }

    pub fn epoch(seconds: i64) -> Timestamp {
        Utc.timestamp_opt(seconds, 0).single().unwrap_or_default()
    }

    /// Names as a person sorts them: case-insensitive, and `img2` before `img10`.
    pub fn natural_cmp(a: &str, b: &str) -> Ordering {
        let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
        loop {
            match (x.peek().copied(), y.peek().copied()) {
                (None, None) => return a.cmp(b),
                (None, Some(_)) => return Ordering::Less,
                (Some(_), None) => return Ordering::Greater,
                (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                    let mut left = String::new();
                    while let Some(&c) = x.peek().filter(|c| c.is_ascii_digit()) {
                        left.push(c);
                        x.next();
                    }
                    let mut right = String::new();
                    while let Some(&d) = y.peek().filter(|d| d.is_ascii_digit()) {
                        right.push(d);
                        y.next();
                    }
                    let (l, r) = (left.trim_start_matches('0'), right.trim_start_matches('0'));
                    let order = l.len().cmp(&r.len()).then_with(|| l.cmp(r));
                    if order != Ordering::Equal {
                        return order;
                    }
                }
                (Some(c), Some(d)) => {
                    let order = c.to_lowercase().cmp(d.to_lowercase());
                    if order != Ordering::Equal {
                        return order;
                    }
                    x.next();
                    y.next();
                }
            }
        }
    }
}

use support::*;

// ---------------------------------------------------------------------------------------------------------------------------------
// Decoding

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawUsage {
    total_usage: Option<u64>,
    percpu_usage: Option<Vec<u64>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawCpu {
    cpu_usage: Option<RawUsage>,
    system_cpu_usage: Option<u64>,
    online_cpus: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawMemory {
    usage: Option<i64>,
    limit: Option<i64>,
    stats: Option<HashMap<String, i64>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawNet {
    rx_bytes: Option<i64>,
    tx_bytes: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawBlockOp {
    op: Option<String>,
    value: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawBlock {
    io_service_bytes_recursive: Option<Vec<RawBlockOp>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawPids {
    current: Option<u32>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawStats {
    read: Option<String>,
    id: Option<String>,
    cpu_stats: Option<RawCpu>,
    precpu_stats: Option<RawCpu>,
    memory_stats: Option<RawMemory>,
    networks: Option<HashMap<String, RawNet>>,
    blkio_stats: Option<RawBlock>,
    pids_stats: Option<RawPids>,
}

/// The CPU counters of one reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CpuReading {
    container: u64,
    system: u64,
}

fn reading(cpu: &Option<RawCpu>) -> Option<CpuReading> {
    let cpu = cpu.as_ref()?;
    Some(CpuReading {
        container: cpu.cpu_usage.as_ref()?.total_usage?,
        system: cpu.system_cpu_usage?,
    })
}

/// What one sample leaves behind for the next one.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Baseline {
    cpu: Option<CpuReading>,
}

/// One JSON object of the engine's stream as a [`ContainerStats`]. `baseline` carries the CPU reading to the next call.
pub fn sample(
    json: &[u8],
    fallback_id: &str,
    baseline: &mut Baseline,
) -> DeskResult<ContainerStats> {
    let raw: RawStats = serde_json::from_slice(json).map_err(|_| {
        DeskError::new(
            ErrorCode::Unknown,
            "The Docker Engine sent stats that cannot be read",
        )
    })?;
    let current = reading(&raw.cpu_stats);
    let mut previous = reading(&raw.precpu_stats);
    if previous.is_none_or(|p| p.container == 0 && p.system == 0) {
        previous = baseline.cpu;
    }
    baseline.cpu = current;

    let mut cpu = 0.0;
    if let (Some(current), Some(previous)) = (current, previous) {
        if current.system > previous.system && current.container >= previous.container {
            let online = raw
                .cpu_stats
                .as_ref()
                .and_then(|c| c.online_cpus)
                .or_else(|| {
                    raw.cpu_stats
                        .as_ref()?
                        .cpu_usage
                        .as_ref()?
                        .percpu_usage
                        .as_ref()
                        .map(|p| p.len() as i64)
                })
                .unwrap_or(1)
                .max(1);
            cpu = (current.container - previous.container) as f64
                / (current.system - previous.system) as f64
                * online as f64
                * 100.0;
        }
    }

    let memory = raw.memory_stats.unwrap_or_default();
    let cache = memory
        .stats
        .as_ref()
        .and_then(|s| {
            s.get("total_inactive_file")
                .or_else(|| s.get("inactive_file"))
        })
        .copied()
        .unwrap_or(0);
    let used = (memory.usage.unwrap_or(0) - cache).max(0);

    let networks = raw.networks.unwrap_or_default();
    let rx = networks.values().map(|n| n.rx_bytes.unwrap_or(0)).sum();
    let tx = networks.values().map(|n| n.tx_bytes.unwrap_or(0)).sum();
    let (mut block_read, mut block_write) = (0i64, 0i64);
    for op in raw
        .blkio_stats
        .and_then(|b| b.io_service_bytes_recursive)
        .unwrap_or_default()
    {
        match op.op.as_deref().map(str::to_lowercase).as_deref() {
            Some("read") => block_read += op.value.unwrap_or(0),
            Some("write") => block_write += op.value.unwrap_or(0),
            _ => {}
        }
    }
    Ok(ContainerStats {
        container_id: raw
            .id
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| fallback_id.to_string()),
        time: raw
            .read
            .as_deref()
            .map(|t| date(Some(t)))
            .filter(|t| t.timestamp() != 0)
            .unwrap_or_else(Utc::now),
        cpu_percent: (cpu * 100.0).round() / 100.0,
        memory_bytes: used,
        memory_limit_bytes: memory.limit.unwrap_or(0),
        network_rx_bytes: rx,
        network_tx_bytes: tx,
        block_read_bytes: block_read,
        block_write_bytes: block_write,
        pids: raw.pids_stats.and_then(|p| p.current).unwrap_or(0),
    })
}

/// A container the engine does not know, in the words of this feature.
fn container_error(error: DeskError, id: &str) -> DeskError {
    match error.code {
        ErrorCode::ContainerNotFound => DeskError::new(
            ErrorCode::ContainerNotFound,
            format!("No container named or numbered {id}"),
        )
        .with_recovery("List the containers to see their names"),
        ErrorCode::InUse => DeskError::new(
            ErrorCode::CommandFailed,
            format!("The container {id} is not running"),
        )
        .with_recovery("Start the container first"),
        _ => error,
    }
}

/// Splits a stream of bytes into lines (newline separated JSON objects), whatever the chunking.
#[derive(Default)]
struct LineSplitter(Vec<u8>);

impl LineSplitter {
    fn feed(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        self.0.extend_from_slice(bytes);
        let mut lines = Vec::new();
        while let Some(at) = self.0.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.0.drain(..=at).collect();
            let line = &line[..line.len() - 1];
            if !line.iter().all(|b| *b == b' ' || *b == b'\r') {
                lines.push(line.to_vec());
            }
        }
        lines
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The client

/// Resource use of the containers of Docker targets.
#[derive(Clone)]
pub struct DockerStats {
    engines: Arc<dyn EngineSource>,
}

impl DockerStats {
    pub fn new(engines: Arc<dyn EngineSource>) -> Self {
        Self { engines }
    }

    /// For tests and the app's fixed local targets.
    pub fn with_static(engines: StaticEngines) -> Self {
        Self::new(Arc::new(engines))
    }

    fn engine(&self, target: &TargetId) -> DeskResult<Arc<DockerEngine>> {
        self.engines.engine(target)
    }
}

/// Opens the stats stream of one container; an error answer is a plain error.
async fn open(engine: &DockerEngine, id: &str) -> DeskResult<super::http::StreamingResponse> {
    engine
        .stream(
            "GET",
            &format!("/containers/{}/stats?stream=true", escape(id)),
        )
        .await
        .map_err(|e| container_error(e, id))
}

/// Reads samples until the stream ends, handing each to `emit`.
async fn pump<F, Fut>(
    mut response: super::http::StreamingResponse,
    id: &str,
    mut emit: F,
) -> DeskResult<()>
where
    F: FnMut(ContainerStats) -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let mut baseline = Baseline::default();
    let mut lines = LineSplitter::default();
    while let Some(piece) = response.body.next().await? {
        for line in lines.feed(&piece) {
            let stats = sample(&line, id, &mut baseline)?;
            if !emit(stats).await {
                return Ok(());
            }
        }
    }
    Ok(())
}

enum Tick {
    Sample(String, ContainerStats),
    Done(String),
}

#[async_trait]
impl Stats for DockerStats {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
    ) -> DeskResult<EventStream<ContainerStats>> {
        let engine = self.engine(target)?;
        let response = open(&engine, id).await?;
        let id = id.to_string();
        Ok(spawn_stream(move |tx| async move {
            pump(response, &id, |stats| {
                let tx = tx.clone();
                async move { tx.send(Ok(stats)).await.is_ok() }
            })
            .await
        }))
    }

    async fn all(&self, target: &TargetId) -> DeskResult<EventStream<Vec<ContainerStats>>> {
        let engine = self.engine(target)?;
        let running: Vec<serde_json::Value> = engine.get_json("/containers/json").await?;
        let ids: Vec<String> = running
            .iter()
            .filter_map(|c| c.get("Id")?.as_str().map(str::to_string))
            .collect();
        let (out, stream) = async_channel::bounded(64);
        if ids.is_empty() {
            // Nothing runs: one empty sample, then the stream ends.
            let _ = out.try_send(Ok(Vec::new()));
            return Ok(stream);
        }
        let mut responses = Vec::new();
        for id in &ids {
            responses.push((id.clone(), open(&engine, id).await?));
        }
        // One thread per container reads its stream; this one lines the samples up into ticks.
        let (ticks_tx, ticks_rx): (_, Receiver<DeskResult<Tick>>) = async_channel::bounded(256);
        for (id, response) in responses {
            let tx = ticks_tx.clone();
            let done = tx.clone();
            let name = id.clone();
            spawn_into(tx.clone(), async move {
                let result = pump(response, &id, |stats| {
                    let tx = tx.clone();
                    let id = id.clone();
                    async move { tx.send(Ok(Tick::Sample(id, stats))).await.is_ok() }
                })
                .await;
                let _ = done.send(Ok(Tick::Done(name))).await;
                result
            });
        }
        drop(ticks_tx);
        spawn_into(out.clone(), async move {
            let mut latest: HashMap<String, ContainerStats> = HashMap::new();
            let mut fresh: BTreeSet<String> = BTreeSet::new();
            let mut waiting: BTreeSet<String> = ids.iter().cloned().collect();
            while let Ok(tick) = ticks_rx.recv().await {
                match tick? {
                    Tick::Sample(id, stats) => {
                        latest.insert(id.clone(), stats);
                        fresh.insert(id);
                    }
                    // A container that stopped no longer holds the others back.
                    Tick::Done(id) => {
                        waiting.remove(&id);
                    }
                }
                if !waiting.is_empty() && waiting.iter().all(|id| fresh.contains(id)) {
                    let sample: Vec<ContainerStats> = ids
                        .iter()
                        .filter_map(|id| latest.get(id).cloned())
                        .collect();
                    fresh.clear();
                    if out.send(Ok(sample)).await.is_err() {
                        return Ok(());
                    }
                }
            }
            Ok(())
        });
        Ok(stream)
    }

    async fn machine(&self, target: &TargetId) -> DeskResult<EventStream<VmUsage>> {
        self.engine(target)?;
        Err(DeskError::unsupported("Machine usage", &target.to_string()))
    }
}
