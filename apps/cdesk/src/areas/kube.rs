//! `cdesk kube`: Kubernetes of a target: pods, services, namespaces, logs, delete, port-forward.

use super::block_on;
use crate::args::{Spec, TARGET_OPTIONS};
use crate::out::{compact, table};
use crate::{area_help, subcommand, Cx, Fail, Res};
use async_io::Timer;
use chrono::Utc;
use desk_model::*;
use futures_lite::future;
use serde::Serialize;
use std::time::Duration;

const SUBS: [(&str, &str); 6] = [
    ("pods", "List the pods."),
    ("services", "List the services."),
    ("namespaces", "List the namespaces."),
    ("logs", "Print the latest lines of a pod's log."),
    ("delete", "Delete a pod or a service."),
    (
        "forward",
        "Forward a local port to a service (or pod/NAME).",
    ),
];

const NS: (&str, Option<char>, &str, &str) = ("namespace", Some('n'), "namespace", "A namespace.");

pub fn run(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let Some((sub, rest)) = subcommand(args) else {
        let h = area_help("kube", "Kubernetes of a target.", &SUBS);
        cx.out(&h);
        return Ok(());
    };
    match sub {
        "pods" => pods(rest, cx),
        "services" => services(rest, cx),
        "namespaces" => namespaces(rest, cx),
        "logs" => logs(rest, cx),
        "delete" => delete(rest, cx),
        "forward" => forward(rest, cx),
        other => Err(Fail::Usage(format!(
            "Unexpected argument '{other}': not a kube command"
        ))),
    }
}

pub fn age(created: &Timestamp, now: Timestamp) -> String {
    let s = (now - *created).num_seconds().max(0);
    match s {
        0..=59 => format!("{s}s"),
        60..=3599 => format!("{}m", s / 60),
        3600..=86399 => format!("{}h", s / 3600),
        _ => format!("{}d", s / 86400),
    }
}

fn pods(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk kube pods",
        usage: " [options]",
        about: SUBS[0].1,
        flags: &[],
        options: &[TARGET_OPTIONS[0], TARGET_OPTIONS[1], NS],
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let ns = p.option("namespace").map(str::to_string);
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let pods = block_on(clients.kube.pods(&target, ns.as_deref()))?;
    cx.print(&pods, || {
        if pods.is_empty() {
            return ns
                .as_ref()
                .map(|n| format!("No pods in {n}"))
                .unwrap_or("No pods".into());
        }
        let now = Utc::now();
        table(
            &[
                "NAMESPACE",
                "NAME",
                "READY",
                "STATUS",
                "RESTARTS",
                "AGE",
                "IP",
                "NODE",
            ],
            &pods
                .iter()
                .map(|p| {
                    vec![
                        p.namespace.clone(),
                        p.name.clone(),
                        format!("{}/{}", p.ready, p.total),
                        p.phase.clone(),
                        p.restarts.to_string(),
                        age(&p.created, now),
                        p.ip.clone().unwrap_or("-".into()),
                        p.node.clone().unwrap_or("-".into()),
                    ]
                })
                .collect::<Vec<_>>(),
        )
    });
    Ok(())
}

fn services(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk kube services",
        usage: " [options]",
        about: SUBS[1].1,
        flags: &[],
        options: &[TARGET_OPTIONS[0], TARGET_OPTIONS[1], NS],
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let ns = p.option("namespace").map(str::to_string);
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let services = block_on(clients.kube.services(&target, ns.as_deref()))?;
    // The Swift model calls the service kind `type`.
    cx.print_with(&services, &[("kind", "type")], || {
        if services.is_empty() {
            return ns
                .as_ref()
                .map(|n| format!("No services in {n}"))
                .unwrap_or("No services".into());
        }
        let now = Utc::now();
        table(
            &[
                "NAMESPACE",
                "NAME",
                "TYPE",
                "CLUSTER-IP",
                "EXTERNAL-IP",
                "PORTS",
                "AGE",
            ],
            &services
                .iter()
                .map(|s| {
                    let ports = s
                        .ports
                        .iter()
                        .map(|p| {
                            format!(
                                "{}{}/{}",
                                p.port,
                                p.node_port.map(|n| format!(":{n}")).unwrap_or_default(),
                                p.proto
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(",");
                    vec![
                        s.namespace.clone(),
                        s.name.clone(),
                        s.kind.clone(),
                        s.cluster_ip.clone().unwrap_or("-".into()),
                        s.external_ip.clone().unwrap_or("-".into()),
                        if ports.is_empty() { "-".into() } else { ports },
                        age(&s.created, now),
                    ]
                })
                .collect::<Vec<_>>(),
        )
    });
    Ok(())
}

fn namespaces(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk kube namespaces",
        usage: " [options]",
        about: SUBS[2].1,
        flags: &[],
        options: &TARGET_OPTIONS,
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let names = block_on(clients.kube.namespaces(&target))?;
    cx.print(&names, || {
        table(
            &["NAMESPACE"],
            &names.iter().map(|n| vec![n.clone()]).collect::<Vec<_>>(),
        )
    });
    Ok(())
}

fn logs(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk kube logs",
        usage: " [options] <pod>",
        about: "Print the latest lines of a pod's log (--limit of them; stops when the log goes quiet; --follow keeps going; --previous reads the container that ran before the last restart).",
        flags: &[("previous", None, "The log of the previous container (why a pod crashed)."), ("follow", Some('f'), "Keep following until interrupted.")],
        options: &[TARGET_OPTIONS[0], TARGET_OPTIONS[1], ("namespace", Some('n'), "namespace", "The namespace (default: default)."), ("container", Some('c'), "name", "The container (default: the first)."), ("limit", None, "n", "The latest this many lines (kubectl's --tail).")],
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let pod = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<pod>'".into()))?
        .to_string();
    let namespace = p.option("namespace").unwrap_or("default").to_string();
    let limit = match p.option("limit") {
        Some(v) => v.parse::<u32>().map_err(|_| super::bad_value(v, "limit"))?,
        None => 200,
    };
    let follow = p.flag("follow");
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let stream = block_on(clients.logs.pod(
        &target,
        &namespace,
        &pod,
        p.option("container"),
        Some(limit),
        p.flag("previous"),
    ))?;
    let mut lines: Vec<LogLine> = vec![];
    // Not following: stop at the limit, or when nothing arrived for two seconds.
    while let Some(item) = next_line(&stream, (!follow).then_some(Duration::from_secs(2))) {
        let line = item?;
        if !cx.json {
            cx.out(&line.text);
        } else if follow {
            let c = compact(&line);
            cx.out(&c);
        }
        lines.push(line);
        if !follow && lines.len() >= limit as usize {
            break;
        }
    }
    if cx.json && !follow {
        cx.print(&lines, String::new);
    }
    Ok(())
}

fn next_line(stream: &EventStream<LogLine>, idle: Option<Duration>) -> Option<DeskResult<LogLine>> {
    match idle {
        None => block_on(stream.recv()).ok(),
        Some(wait) => block_on(future::or(async { stream.recv().await.ok() }, async {
            Timer::after(wait).await;
            None
        })),
    }
}

#[derive(Serialize)]
struct DeleteResult<'a> {
    kind: &'a str,
    namespace: &'a str,
    name: &'a str,
}

fn delete(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk kube delete",
        usage: " [options] <pod|service> <name>",
        about: SUBS[4].1,
        flags: &[
            (
                "force",
                Some('f'),
                "Delete a service without asking (nothing recreates it).",
            ),
            ("yes", None, "Same as --force."),
        ],
        options: &[
            TARGET_OPTIONS[0],
            TARGET_OPTIONS[1],
            (
                "namespace",
                Some('n'),
                "namespace",
                "The namespace (default: default).",
            ),
        ],
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let kind_word = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<kind>'".into()))?
        .to_string();
    let kind = match kind_word.as_str() {
        "pod" => KubeObjectKind::Pod,
        "service" => KubeObjectKind::Service,
        other => return Err(super::bad_value(other, "kind")),
    };
    let name = p
        .arg(1)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<name>'".into()))?
        .to_string();
    let namespace = p.option("namespace").unwrap_or("default").to_string();
    if kind == KubeObjectKind::Service {
        cx.confirm_tty(
            &format!("Delete service {namespace}/{name}?"),
            &format!("Deleting service {namespace}/{name}"),
            p.flag("force") || p.flag("yes"),
        )?;
    }
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    block_on(clients.kube.delete(&target, kind, &namespace, &name))?;
    cx.print(
        &DeleteResult {
            kind: &kind_word,
            namespace: &namespace,
            name: &name,
        },
        || format!("Deleted {kind_word} {namespace}/{name}"),
    );
    Ok(())
}

fn forward(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk kube forward",
        usage: " [options] <service> <port>",
        about: "Forward a local port to a service (or pod/NAME); prints the local address and keeps forwarding until interrupted. The forward lives as long as this command: Ctrl-C stops it.",
        flags: &[("no-wait", None, "Print the address and stop the forward again at once.")],
        options: &[TARGET_OPTIONS[0], TARGET_OPTIONS[1], ("namespace", Some('n'), "namespace", "The namespace (default: default)."), ("local-port", None, "port", "The local port (default: a free one).")],
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let service = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<service>'".into()))?
        .to_string();
    let port_text = p
        .arg(1)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<port>'".into()))?;
    let remote: u16 = port_text
        .parse()
        .map_err(|_| super::bad_value(port_text, "port"))?;
    let local = match p.option("local-port") {
        Some(v) => Some(
            v.parse::<u16>()
                .map_err(|_| super::bad_value(v, "local-port"))?,
        ),
        None => None,
    };
    let namespace = p.option("namespace").unwrap_or("default").to_string();
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let forward = block_on(
        clients
            .kube
            .port_forward(&target, &namespace, &service, remote, local),
    )?;
    let mut doc = serde_json::to_value(&forward).unwrap_or_default();
    doc["url"] = serde_json::Value::String(forward.url());
    cx.print(&doc, || {
        format!(
            "Forwarding {} -> {namespace}/{service}:{remote}",
            forward.url()
        )
    });
    {
        let _ = cx.io.out.flush();
    }
    if p.flag("no-wait") {
        block_on(clients.kube.stop_port_forward(&forward.id))?;
        return Ok(());
    }
    // Hold the forward until it ends (the process is stopped with Ctrl-C).
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let alive = block_on(clients.kube.port_forwards())
            .map(|l| l.iter().any(|f| f.id == forward.id))
            .unwrap_or(true);
        if !alive {
            return Err(DeskError::new(
                ErrorCode::CommandFailed,
                "The port forward ended: kubectl port-forward ended",
            )
            .with_recovery("Run the command again")
            .into());
        }
    }
}
