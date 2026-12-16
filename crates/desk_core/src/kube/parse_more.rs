//! `kubectl get <kind> -o json` of the kinds of R07 (workloads, nodes, events, config maps, secrets, ingresses, one whole pod) to the
//! `desk_model` types. A secret's values are dropped as the list is read: only its keys are kept.

use super::parse::{date, pods};
use desk_model::{
    ContainerDetail, ContainerPort, DeskError, DeskResult, EnvValue, EnvVar, ErrorCode,
    IngressRule, KubeCondition, KubeConfigMap, KubeEvent, KubeIngress, KubeNode, KubeSecret,
    NodeMetrics, PodDetail, Timestamp, Workload, WorkloadKind,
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

fn s<'a>(value: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut at = value;
    for key in path {
        at = at.get(*key)?;
    }
    at.as_str()
}

fn n(value: &Value, path: &[&str]) -> u32 {
    let mut at = value;
    for key in path {
        match at.get(*key) {
            Some(v) => at = v,
            None => return 0,
        }
    }
    at.as_u64().unwrap_or(0) as u32
}

fn when(value: &Value, path: &[&str]) -> Option<Timestamp> {
    s(value, path).and_then(date)
}

fn created(item: &Value) -> Timestamp {
    when(item, &["metadata", "creationTimestamp"]).unwrap_or(chrono::DateTime::UNIX_EPOCH)
}

fn ns(item: &Value) -> String {
    s(item, &["metadata", "namespace"])
        .unwrap_or("default")
        .to_string()
}

fn name(item: &Value) -> String {
    s(item, &["metadata", "name"]).unwrap_or("").to_string()
}

fn string_map(value: Option<&Value>) -> BTreeMap<String, String> {
    value
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .map(|(k, v)| {
                    let v = match v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    };
                    (k.clone(), v)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn conditions(value: Option<&Value>) -> Vec<KubeCondition> {
    value
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|c| KubeCondition {
                    kind: s(c, &["type"]).unwrap_or("").to_string(),
                    status: s(c, &["status"]).unwrap_or("Unknown").to_string(),
                    reason: s(c, &["reason"]).map(str::to_string),
                    message: s(c, &["message"]).map(str::to_string),
                    last_transition: when(c, &["lastTransitionTime"]),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn images(template: &Value) -> Vec<String> {
    template["spec"]["containers"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|c| c["image"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// One kind of workload.
pub fn workloads(text: &str, kind: WorkloadKind) -> DeskResult<Vec<Workload>> {
    Ok(items(text)?
        .iter()
        .map(|item| {
            let spec = &item["spec"];
            let status = &item["status"];
            let mut w = Workload {
                kind,
                namespace: ns(item),
                name: name(item),
                desired: 0,
                ready: 0,
                up_to_date: 0,
                available: 0,
                created: created(item),
                selector: string_map(spec["selector"].get("matchLabels")),
                images: images(&spec["template"]),
                schedule: None,
                suspended: spec["suspend"].as_bool().unwrap_or(false),
                last_schedule: None,
                active: 0,
                failed: 0,
                complete: false,
            };
            match kind {
                WorkloadKind::Deployment | WorkloadKind::StatefulSet => {
                    w.desired = spec["replicas"].as_u64().unwrap_or(1) as u32;
                    w.ready = n(status, &["readyReplicas"]);
                    w.up_to_date = n(status, &["updatedReplicas"]);
                    w.available = n(status, &["availableReplicas"]);
                }
                WorkloadKind::DaemonSet => {
                    w.desired = n(status, &["desiredNumberScheduled"]);
                    w.ready = n(status, &["numberReady"]);
                    w.up_to_date = n(status, &["updatedNumberScheduled"]);
                    w.available = n(status, &["numberAvailable"]);
                }
                WorkloadKind::Job => {
                    w.desired = spec["completions"].as_u64().unwrap_or(1) as u32;
                    w.ready = n(status, &["succeeded"]);
                    w.active = n(status, &["active"]);
                    w.failed = n(status, &["failed"]);
                    w.complete = status["conditions"].as_array().is_some_and(|l| {
                        l.iter()
                            .any(|c| c["type"] == "Complete" && c["status"] == "True")
                    });
                    if w.selector.is_empty() {
                        w.selector = string_map(spec["template"]["metadata"].get("labels"))
                            .into_iter()
                            .filter(|(k, _)| k == "job-name" || k == "batch.kubernetes.io/job-name")
                            .collect();
                    }
                }
                WorkloadKind::CronJob => {
                    w.schedule = s(spec, &["schedule"]).map(str::to_string);
                    w.last_schedule = when(status, &["lastScheduleTime"]);
                    w.active = status["active"].as_array().map(|a| a.len()).unwrap_or(0) as u32;
                    w.images = images(&spec["jobTemplate"]["spec"]["template"]);
                }
            }
            w
        })
        .collect())
}

/// "4" is 4000 millicores, "3500m" is 3500.
fn cpu(text: &str) -> u64 {
    if let Some(m) = text.strip_suffix('m') {
        return m.parse().unwrap_or(0);
    }
    text.parse::<f64>()
        .map(|c| (c * 1000.0).round() as u64)
        .unwrap_or(0)
}

/// "16318384Ki" in bytes; also Mi, Gi, plain bytes.
fn memory(text: &str) -> i64 {
    const UNITS: [(&str, i64); 6] = [
        ("Ki", 1 << 10),
        ("Mi", 1 << 20),
        ("Gi", 1 << 30),
        ("Ti", 1 << 40),
        ("k", 1_000),
        ("M", 1_000_000),
    ];
    for (suffix, factor) in UNITS {
        if let Some(v) = text.strip_suffix(suffix) {
            return v.parse::<i64>().unwrap_or(0) * factor;
        }
    }
    text.parse().unwrap_or(0)
}

pub fn nodes(text: &str) -> DeskResult<Vec<KubeNode>> {
    Ok(items(text)?
        .iter()
        .map(|item| {
            let status = &item["status"];
            let labels = string_map(item["metadata"].get("labels"));
            let mut roles: Vec<String> = labels
                .keys()
                .filter_map(|k| k.strip_prefix("node-role.kubernetes.io/"))
                .filter(|r| !r.is_empty())
                .map(str::to_string)
                .collect();
            roles.sort();
            let conds = conditions(status.get("conditions"));
            let internal_ip = status["addresses"].as_array().and_then(|l| {
                l.iter()
                    .find(|a| a["type"] == "InternalIP")
                    .and_then(|a| a["address"].as_str())
                    .map(str::to_string)
            });
            let alloc = &status["allocatable"];
            KubeNode {
                name: name(item),
                ready: conds
                    .iter()
                    .any(|c| c.kind == "Ready" && c.status == "True"),
                unschedulable: item["spec"]["unschedulable"].as_bool().unwrap_or(false),
                roles,
                version: s(status, &["nodeInfo", "kubeletVersion"])
                    .unwrap_or("")
                    .to_string(),
                internal_ip,
                os_image: s(status, &["nodeInfo", "osImage"])
                    .unwrap_or("")
                    .to_string(),
                kernel: s(status, &["nodeInfo", "kernelVersion"])
                    .unwrap_or("")
                    .to_string(),
                runtime: s(status, &["nodeInfo", "containerRuntimeVersion"])
                    .unwrap_or("")
                    .to_string(),
                arch: s(status, &["nodeInfo", "architecture"])
                    .unwrap_or("")
                    .to_string(),
                cpu_millicores: s(alloc, &["cpu"]).map(cpu).unwrap_or(0),
                memory_bytes: s(alloc, &["memory"]).map(memory).unwrap_or(0),
                pods_capacity: s(alloc, &["pods"])
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(0),
                created: created(item),
                conditions: conds,
            }
        })
        .collect())
}

/// `kubectl top nodes --no-headers`: `node-1   250m   6%   1200Mi   15%`.
pub fn top_nodes(text: &str) -> Vec<NodeMetrics> {
    text.lines()
        .filter_map(|row| {
            let cells: Vec<&str> = row.split_whitespace().collect();
            if cells.len() < 4 {
                return None;
            }
            Some(NodeMetrics {
                name: cells[0].to_string(),
                cpu_millicores: cpu(cells[1]),
                memory_bytes: memory(cells[3]),
            })
        })
        .collect()
}

/// Events, newest first.
pub fn events(text: &str) -> DeskResult<Vec<KubeEvent>> {
    let mut list: Vec<KubeEvent> = items(text)?
        .iter()
        .map(|item| {
            let last = when(item, &["lastTimestamp"])
                .or_else(|| when(item, &["eventTime"]))
                .or_else(|| when(item, &["firstTimestamp"]))
                .unwrap_or_else(|| created(item));
            KubeEvent {
                namespace: ns(item),
                level: s(item, &["type"]).unwrap_or("Normal").to_string(),
                reason: s(item, &["reason"]).unwrap_or("").to_string(),
                message: s(item, &["message"]).unwrap_or("").trim().to_string(),
                object_kind: s(item, &["involvedObject", "kind"])
                    .unwrap_or("")
                    .to_string(),
                object_name: s(item, &["involvedObject", "name"])
                    .unwrap_or("")
                    .to_string(),
                count: item["count"].as_u64().unwrap_or(1) as u32,
                last_seen: last,
            }
        })
        .collect();
    list.sort_by_key(|e| std::cmp::Reverse(e.last_seen));
    Ok(list)
}

pub fn config_maps(text: &str) -> DeskResult<Vec<KubeConfigMap>> {
    Ok(items(text)?
        .iter()
        .map(|item| {
            let mut data = string_map(item.get("data"));
            if let Some(binary) = item.get("binaryData").and_then(Value::as_object) {
                for key in binary.keys() {
                    data.insert(key.clone(), "(binary data)".into());
                }
            }
            KubeConfigMap {
                namespace: ns(item),
                name: name(item),
                data,
                created: created(item),
            }
        })
        .collect())
}

/// Secrets: the keys only; the values in the JSON are dropped here and never kept.
pub fn secrets(text: &str) -> DeskResult<Vec<KubeSecret>> {
    Ok(items(text)?
        .iter()
        .map(|item| {
            let mut keys: Vec<String> = item
                .get("data")
                .and_then(Value::as_object)
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();
            keys.sort();
            KubeSecret {
                namespace: ns(item),
                name: name(item),
                kind: s(item, &["type"]).unwrap_or("Opaque").to_string(),
                keys,
                created: created(item),
            }
        })
        .collect())
}

/// Base64 (standard alphabet, padding optional) to text; none when it is not base64.
pub fn base64_text(text: &str) -> Option<String> {
    fn val(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        })
    }
    let clean: Vec<u8> = text
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
        .collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        let mut acc = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            acc |= val(*c)? << (18 - 6 * i);
        }
        let bytes = [(acc >> 16) as u8, (acc >> 8) as u8, acc as u8];
        let take = match chunk.len() {
            4 => 3,
            3 => 2,
            2 => 1,
            _ => return None,
        };
        out.extend_from_slice(&bytes[..take]);
    }
    Some(String::from_utf8_lossy(&out).into_owned())
}

pub fn ingresses(text: &str) -> DeskResult<Vec<KubeIngress>> {
    Ok(items(text)?
        .iter()
        .map(|item| {
            let spec = &item["spec"];
            let mut rules = vec![];
            for rule in spec["rules"].as_array().into_iter().flatten() {
                let host = s(rule, &["host"]).map(str::to_string);
                for path in rule["http"]["paths"].as_array().into_iter().flatten() {
                    let backend = &path["backend"]["service"];
                    let port = match (&backend["port"]["number"], &backend["port"]["name"]) {
                        (Value::Number(n), _) => n.to_string(),
                        (_, Value::String(s)) => s.clone(),
                        _ => String::new(),
                    };
                    rules.push(IngressRule {
                        host: host.clone(),
                        path: s(path, &["path"]).unwrap_or("/").to_string(),
                        service: s(backend, &["name"]).unwrap_or("").to_string(),
                        port,
                    });
                }
            }
            let address = item["status"]["loadBalancer"]["ingress"]
                .as_array()
                .and_then(|l| l.first())
                .and_then(|i| i["ip"].as_str().or_else(|| i["hostname"].as_str()))
                .map(str::to_string);
            let tls_hosts = spec["tls"]
                .as_array()
                .map(|l| {
                    l.iter()
                        .flat_map(|t| t["hosts"].as_array().cloned().unwrap_or_default())
                        .filter_map(|h| h.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            KubeIngress {
                namespace: ns(item),
                name: name(item),
                class: s(spec, &["ingressClassName"]).map(str::to_string),
                rules,
                address,
                tls_hosts,
                created: created(item),
            }
        })
        .collect())
}

fn state_words(state: &Value) -> String {
    if state.get("running").is_some() {
        return "Running".into();
    }
    if let Some(w) = state.get("waiting") {
        return format!(
            "Waiting: {}",
            s(w, &["reason"]).unwrap_or("ContainerCreating")
        );
    }
    if let Some(t) = state.get("terminated") {
        return format!("Terminated: {}", s(t, &["reason"]).unwrap_or("Completed"));
    }
    "Waiting".into()
}

fn container(spec: &Value, statuses: &[Value], init: bool) -> ContainerDetail {
    let cname = s(spec, &["name"]).unwrap_or("").to_string();
    let status = statuses.iter().find(|st| st["name"] == cname.as_str());
    let env = spec["env"]
        .as_array()
        .map(|l| {
            l.iter()
                .map(|e| {
                    let from = &e["valueFrom"];
                    let value = if let Some(r) = from.get("secretKeyRef") {
                        EnvValue::Secret {
                            name: s(r, &["name"]).unwrap_or("").into(),
                            key: s(r, &["key"]).unwrap_or("").into(),
                        }
                    } else if let Some(r) = from.get("configMapKeyRef") {
                        EnvValue::ConfigMap {
                            name: s(r, &["name"]).unwrap_or("").into(),
                            key: s(r, &["key"]).unwrap_or("").into(),
                        }
                    } else if let Some(r) = from.get("fieldRef") {
                        EnvValue::Field {
                            path: s(r, &["fieldPath"]).unwrap_or("").into(),
                        }
                    } else if let Some(r) = from.get("resourceFieldRef") {
                        EnvValue::Resource {
                            resource: s(r, &["resource"]).unwrap_or("").into(),
                        }
                    } else {
                        EnvValue::Plain {
                            value: s(e, &["value"]).unwrap_or("").into(),
                        }
                    };
                    EnvVar {
                        name: s(e, &["name"]).unwrap_or("").into(),
                        value,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let env_from = spec["envFrom"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|e| {
                    if let Some(name) = s(e, &["secretRef", "name"]) {
                        Some(format!("Secret {name}"))
                    } else {
                        s(e, &["configMapRef", "name"]).map(|name| format!("ConfigMap {name}"))
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let ports = spec["ports"]
        .as_array()
        .map(|l| {
            l.iter()
                .map(|p| ContainerPort {
                    name: s(p, &["name"]).map(str::to_string),
                    port: p["containerPort"].as_u64().unwrap_or(0) as u16,
                    proto: s(p, &["protocol"]).unwrap_or("TCP").to_string(),
                })
                .collect()
        })
        .unwrap_or_default();
    let last_terminated = status.and_then(|st| {
        let t = st["lastState"].get("terminated")?;
        Some(format!(
            "{}, exit {}",
            s(t, &["reason"]).unwrap_or("Terminated"),
            t["exitCode"].as_i64().unwrap_or(0)
        ))
    });
    ContainerDetail {
        name: cname,
        image: s(spec, &["image"]).unwrap_or("").to_string(),
        state: status
            .map(|st| state_words(&st["state"]))
            .unwrap_or_else(|| "Waiting".into()),
        ready: status.is_some_and(|st| st["ready"] == true),
        restarts: status.map(|st| n(st, &["restartCount"])).unwrap_or(0),
        started_at: status.and_then(|st| when(st, &["state", "running", "startedAt"])),
        last_terminated,
        ports,
        env,
        env_from,
        requests: string_map(spec["resources"].get("requests")),
        limits: string_map(spec["resources"].get("limits")),
        init,
    }
}

/// One pod, whole (`kubectl get pod NAME -n NS -o json`).
pub fn pod_detail(text: &str) -> DeskResult<PodDetail> {
    let item: Value = serde_json::from_str(text).map_err(|_| bad_json())?;
    let pod = pods(text)?.into_iter().next().ok_or_else(bad_json)?;
    let status = &item["status"];
    let statuses: Vec<Value> = status["containerStatuses"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let init_statuses: Vec<Value> = status["initContainerStatuses"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut containers: Vec<ContainerDetail> = item["spec"]["initContainers"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| container(c, &init_statuses, true))
        .collect();
    containers.extend(
        item["spec"]["containers"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| container(c, &statuses, false)),
    );
    let owner = item["metadata"]["ownerReferences"]
        .as_array()
        .and_then(|l| l.first())
        .map(|o| {
            (
                s(o, &["kind"]).unwrap_or("").to_string(),
                s(o, &["name"]).unwrap_or("").to_string(),
            )
        });
    Ok(PodDetail {
        pod,
        owner,
        service_account: s(&item, &["spec", "serviceAccountName"]).map(str::to_string),
        qos: s(status, &["qosClass"]).map(str::to_string),
        started: when(status, &["startTime"]),
        host_ip: s(status, &["hostIP"]).map(str::to_string),
        conditions: conditions(status.get("conditions")),
        containers,
        annotations: string_map(item["metadata"].get("annotations"))
            .into_iter()
            .filter(|(k, _)| k != "kubectl.kubernetes.io/last-applied-configuration")
            .collect(),
    })
}

/// `kubectl version -o json`: the server's `gitVersion`.
pub fn server_version(text: &str) -> Option<String> {
    let root: Value = serde_json::from_str(text).ok()?;
    s(&root, &["serverVersion", "gitVersion"]).map(str::to_string)
}
