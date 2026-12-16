//! `kubectl -o json` and friends to the `desk_model` types.

use chrono::{DateTime, Utc};
use desk_model::{
    DeskError, DeskResult, ErrorCode, KubeService, KubeServicePort, LogLine, LogStream, Pod,
    PodMetrics, Timestamp,
};
use serde_json::Value;
use std::collections::BTreeMap;

fn bad_json() -> DeskError {
    DeskError::new(
        ErrorCode::CommandFailed,
        "kubectl printed something that is not JSON",
    )
}

fn items(text: &str) -> DeskResult<Vec<Value>> {
    let mut root: Value = serde_json::from_str(text).map_err(|_| bad_json())?;
    if let Some(list) = root.get_mut("items").and_then(Value::as_array_mut) {
        return Ok(std::mem::take(list));
    }
    Ok(if root.get("metadata").is_some() {
        vec![root]
    } else {
        Vec::new()
    })
}

fn epoch() -> Timestamp {
    DateTime::<Utc>::UNIX_EPOCH
}

pub fn date(text: &str) -> Option<Timestamp> {
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

fn str_of<'a>(value: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut at = value;
    for key in path {
        at = at.get(*key)?;
    }
    at.as_str()
}

fn string_map(value: Option<&Value>) -> BTreeMap<String, String> {
    value
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

pub fn namespaces(text: &str) -> DeskResult<Vec<String>> {
    Ok(items(text)?
        .iter()
        .filter_map(|item| str_of(item, &["metadata", "name"]).map(str::to_string))
        .collect())
}

pub fn pods(text: &str) -> DeskResult<Vec<Pod>> {
    Ok(items(text)?
        .iter()
        .map(|item| {
            let spec_containers: Vec<String> = item["spec"]["containers"]
                .as_array()
                .map(|list| {
                    list.iter()
                        .filter_map(|c| c["name"].as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let statuses = item["status"]["containerStatuses"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let mut phase = item["status"]["phase"]
                .as_str()
                .unwrap_or("Unknown")
                .to_string();
            for entry in &statuses {
                if let Some(reason) = str_of(entry, &["state", "waiting", "reason"]) {
                    phase = reason.to_string();
                    break;
                }
                if let Some(reason) = str_of(entry, &["state", "terminated", "reason"]) {
                    if reason != "Completed" && (phase == "Running" || phase == "Failed") {
                        phase = reason.to_string();
                        break;
                    }
                }
            }
            if item["metadata"].get("deletionTimestamp").is_some() {
                phase = "Terminating".to_string();
            }
            Pod {
                namespace: str_of(item, &["metadata", "namespace"])
                    .unwrap_or("default")
                    .to_string(),
                name: str_of(item, &["metadata", "name"])
                    .unwrap_or("")
                    .to_string(),
                phase,
                ready: statuses
                    .iter()
                    .filter(|s| s["ready"] == Value::Bool(true))
                    .count() as u32,
                total: spec_containers.len() as u32,
                restarts: statuses
                    .iter()
                    .map(|s| s["restartCount"].as_u64().unwrap_or(0) as u32)
                    .sum(),
                created: str_of(item, &["metadata", "creationTimestamp"])
                    .and_then(date)
                    .unwrap_or_else(epoch),
                node: str_of(item, &["spec", "nodeName"]).map(str::to_string),
                ip: str_of(item, &["status", "podIP"]).map(str::to_string),
                containers: spec_containers,
                labels: string_map(item["metadata"].get("labels")),
            }
        })
        .collect())
}

pub fn services(text: &str) -> DeskResult<Vec<KubeService>> {
    Ok(items(text)?
        .iter()
        .map(|item| {
            let ingress = item["status"]["loadBalancer"]["ingress"]
                .as_array()
                .and_then(|list| list.first());
            let external = ingress
                .and_then(|i| i["ip"].as_str().or_else(|| i["hostname"].as_str()))
                .or_else(|| {
                    item["spec"]["externalIPs"]
                        .as_array()
                        .and_then(|l| l.first())
                        .and_then(Value::as_str)
                })
                .map(str::to_string);
            let ports = item["spec"]["ports"]
                .as_array()
                .map(|list| {
                    list.iter()
                        .map(|p| KubeServicePort {
                            name: p["name"].as_str().map(str::to_string),
                            port: p["port"].as_u64().unwrap_or(0) as u16,
                            target_port: match &p["targetPort"] {
                                Value::String(s) => s.clone(),
                                Value::Number(n) => n.to_string(),
                                _ => String::new(),
                            },
                            node_port: p["nodePort"].as_u64().map(|n| n as u16),
                            proto: p["protocol"].as_str().unwrap_or("TCP").to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            KubeService {
                namespace: str_of(item, &["metadata", "namespace"])
                    .unwrap_or("default")
                    .to_string(),
                name: str_of(item, &["metadata", "name"])
                    .unwrap_or("")
                    .to_string(),
                kind: str_of(item, &["spec", "type"])
                    .unwrap_or("ClusterIP")
                    .to_string(),
                cluster_ip: str_of(item, &["spec", "clusterIP"]).map(str::to_string),
                external_ip: external,
                ports,
                created: str_of(item, &["metadata", "creationTimestamp"])
                    .and_then(date)
                    .unwrap_or_else(epoch),
                selector: string_map(item["spec"].get("selector")),
            }
        })
        .collect())
}

/// `2026-12-05T08:00:01.123456789Z text` to time and text; a line without a time stays whole.
pub fn log_line(line: &str, stream: LogStream) -> LogLine {
    if let Some((first, rest)) = line.split_once(' ') {
        if first.starts_with(|c: char| c.is_ascii_digit()) {
            if let Some(time) = date(first) {
                return LogLine {
                    stream,
                    time: Some(time),
                    text: rest.to_string(),
                };
            }
        }
    }
    LogLine {
        stream,
        time: None,
        text: line.to_string(),
    }
}

/// The first row of `kubectl top pod --no-headers` ("web-1   3m   12Mi"); none when there is no row.
pub fn top(text: &str) -> Option<PodMetrics> {
    let row = text.lines().find(|l| !l.trim().is_empty())?;
    let cells: Vec<&str> = row.split_whitespace().collect();
    if cells.len() < 3 {
        return None;
    }
    Some(PodMetrics::Usage {
        cpu_millicores: millicores(cells[1])?,
        memory_bytes: bytes(cells[2])?,
    })
}

/// kubectl's words when there are no figures: no metrics API at all, or none for this pod yet; none for any other failure.
pub fn top_failure(message: &str) -> Option<PodMetrics> {
    let lower = message.to_lowercase();
    if lower.contains("podmetrics")
        || lower.contains("metrics not available yet")
        || lower.contains("metrics not available for pod")
    {
        return Some(PodMetrics::NotYet);
    }
    if lower.contains("metrics api not available") || lower.contains("metrics.k8s.io") {
        return Some(PodMetrics::NoMetricsServer);
    }
    None
}

/// "3m" is 3, "1" is 1000, "250000000n" is 250, "1500u" is 1.
fn millicores(text: &str) -> Option<u32> {
    if let Some(n) = text.strip_suffix('m') {
        return n.parse().ok();
    }
    if let Some(n) = text.strip_suffix('n') {
        return n.parse::<u64>().ok().map(|n| (n / 1_000_000) as u32);
    }
    if let Some(n) = text.strip_suffix('u') {
        return n.parse::<u64>().ok().map(|n| (n / 1_000) as u32);
    }
    text.parse::<f64>()
        .ok()
        .map(|n| (n * 1000.0).round() as u32)
}

/// "12Mi" is 12 MiB; also Ki, Gi, Ti, k, M, G and plain bytes.
fn bytes(text: &str) -> Option<i64> {
    const UNITS: [(&str, i64); 7] = [
        ("Ki", 1 << 10),
        ("Mi", 1 << 20),
        ("Gi", 1 << 30),
        ("Ti", 1 << 40),
        ("k", 1_000),
        ("M", 1_000_000),
        ("G", 1_000_000_000),
    ];
    for (suffix, factor) in UNITS {
        if let Some(n) = text.strip_suffix(suffix) {
            return n.parse::<i64>().ok().map(|n| n * factor);
        }
    }
    text.parse().ok()
}
