//! `cdesk context`: Docker and Kubernetes contexts: show and switch.

use super::block_on;
use crate::args::Spec;
use crate::out::table;
use crate::{area_help, Cx, Fail, Res};
use desk_model::*;
use serde::Serialize;

const SUBS: [(&str, &str); 2] = [
    (
        "show",
        "Show the current Docker and Kubernetes context and every context.",
    ),
    (
        "use",
        "Switch Docker (and Kubernetes) to a machine's context.",
    ),
];

/// Colima's Docker context of a machine: `colima` for `default`, else `colima-<name>`.
pub fn context_of_machine(machine: &str) -> String {
    if machine == "default" {
        "colima".into()
    } else {
        format!("colima-{machine}")
    }
}

/// The machine a Docker context belongs to, when it is one of Colima's.
pub fn machine_of_context(context: &str) -> Option<String> {
    if context == "colima" {
        Some("default".into())
    } else {
        context
            .strip_prefix("colima-")
            .filter(|n| !n.is_empty())
            .map(str::to_string)
    }
}

pub fn run(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    match args.first().map(String::as_str) {
        None => show(&[], cx),
        Some("--help") | Some("-h") | Some("help") => {
            let h = area_help("context", "Docker and Kubernetes contexts.", &SUBS);
            cx.out(&h);
            Ok(())
        }
        Some("show") => show(&args[1..], cx),
        Some("use") => use_context(&args[1..], cx),
        Some(s) if s.starts_with('-') => show(args, cx),
        Some(other) => Err(Fail::Usage(format!(
            "Unexpected argument '{other}': not a context command"
        ))),
    }
}

#[derive(Serialize)]
struct Listing {
    docker: Vec<DeskContext>,
    kube: Vec<DeskContext>,
    #[serde(rename = "dockerCurrent")]
    docker_current: String,
    #[serde(rename = "kubeCurrent")]
    kube_current: Option<String>,
}

fn show(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk context show",
        usage: "",
        about: SUBS[0].1,
        flags: &[],
        options: &[],
    };
    let Some(_) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let clients = cx.clients()?;
    let docker = block_on(clients.system.docker_contexts())?;
    let kube = kube_contexts(&clients);
    let listing = Listing {
        docker_current: docker
            .iter()
            .find(|c| c.is_current)
            .map(|c| c.name.clone())
            .unwrap_or("default".into()),
        kube_current: kube.iter().find(|c| c.is_current).map(|c| c.name.clone()),
        docker: docker.clone(),
        kube: kube.clone(),
    };
    cx.print(&listing, || {
        let mut rows: Vec<Vec<String>> = docker
            .iter()
            .map(|c| {
                vec![
                    "docker".into(),
                    c.name.clone(),
                    if c.is_current {
                        "*".into()
                    } else {
                        String::new()
                    },
                    c.endpoint.clone(),
                ]
            })
            .collect();
        rows.extend(kube.iter().map(|c| {
            vec![
                "kubernetes".into(),
                c.name.clone(),
                if c.is_current {
                    "*".into()
                } else {
                    String::new()
                },
                c.endpoint.clone(),
            ]
        }));
        table(&["KIND", "NAME", "CURRENT", "ENDPOINT"], &rows)
    });
    Ok(())
}

fn kube_contexts(clients: &DeskClients) -> Vec<DeskContext> {
    block_on(clients.connections.kubeconfig(None))
        .map(|k| {
            k.contexts
                .into_iter()
                .map(|c| DeskContext {
                    name: c.name,
                    endpoint: c.server,
                    is_current: c.is_current,
                })
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Serialize)]
struct Switched {
    machine: String,
    docker: String,
    kube: Option<String>,
}

fn use_context(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk context use",
        usage: " <machine>",
        about: SUBS[1].1,
        flags: &[],
        options: &[],
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let machine = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<machine>'".into()))?
        .trim_start_matches("colima/")
        .to_string();
    let name = context_of_machine(&machine);
    let clients = cx.clients()?;
    if !block_on(clients.machines.list())?
        .iter()
        .any(|m| m.name == machine)
    {
        return Err(DeskError::machine_not_found(&machine).into());
    }
    if !block_on(clients.system.docker_contexts())?
        .iter()
        .any(|c| c.name == name)
    {
        return Err(DeskError::new(
            ErrorCode::CommandFailed,
            format!("Machine {machine} has no Docker context yet"),
        )
        .with_recovery("Start it once, then try again")
        .into());
    }
    block_on(clients.system.use_docker_context(&name))?;
    // kubectl's current context is not switched by cdesk (docs/spec-cdesk.md), so no Kubernetes context is reported.
    let kube: Option<String> = None;
    let switched = Switched {
        machine: machine.clone(),
        docker: name.clone(),
        kube: kube.clone(),
    };
    cx.print(&switched, || {
        let words = machine.clone();
        if kube.is_none() {
            format!("docker commands now go to {words}.")
        } else {
            format!("docker and kubectl commands now go to {words}.")
        }
    });
    Ok(())
}
