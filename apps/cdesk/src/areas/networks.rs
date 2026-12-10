//! `cdesk networks`: list, inspect, create, remove, prune.

use super::block_on;
use super::images::forced;
use crate::args::{Spec, TARGET_OPTIONS};
use crate::out::table;
use crate::{area_help, subcommand, Cx, Fail, Res};
use desk_model::*;
use serde::Serialize;

const SUBS: [(&str, &str); 5] = [
    (
        "ls",
        "List networks with their subnet and the containers attached.",
    ),
    ("inspect", "Show every detail of one network."),
    ("create", "Create a network."),
    ("rm", "Remove a network."),
    (
        "prune",
        "Remove networks no container uses (asks first unless --force).",
    ),
];

/// The Swift model calls the field `internal`.
const KEYS: [(&str, &str); 1] = [("isInternal", "internal")];

pub fn run(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let Some((sub, rest)) = subcommand(args) else {
        let h = area_help("networks", "Networks of a target.", &SUBS);
        cx.out(&h);
        return Ok(());
    };
    match sub {
        "ls" | "list" => list(rest, cx),
        "inspect" => inspect(rest, cx),
        "create" => create(rest, cx),
        "rm" => remove(rest, cx),
        "prune" => prune(rest, cx),
        other => Err(Fail::Usage(format!(
            "Unexpected argument '{other}': not a networks command"
        ))),
    }
}

fn short(id: &str) -> String {
    id.chars().take(12).collect()
}

fn list(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk networks ls",
        usage: " [options]",
        about: SUBS[0].1,
        flags: &[],
        options: &TARGET_OPTIONS,
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let networks = block_on(clients.networks.list(&target))?;
    cx.print_with(&networks, &KEYS, || {
        table(
            &["ID", "NAME", "DRIVER", "SCOPE", "SUBNET", "CONTAINERS"],
            &networks
                .iter()
                .map(|n| {
                    vec![
                        short(&n.id),
                        n.name.clone(),
                        n.driver.clone(),
                        n.scope.clone(),
                        n.subnet.clone().unwrap_or("-".into()),
                        n.containers.len().to_string(),
                    ]
                })
                .collect::<Vec<_>>(),
        )
    });
    Ok(())
}

fn inspect(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk networks inspect",
        usage: " [options] <name>",
        about: SUBS[1].1,
        flags: &[],
        options: &TARGET_OPTIONS,
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let name = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<name>'".into()))?
        .to_string();
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let networks = block_on(clients.networks.list(&target))?;
    let network = if let Some(exact) = networks.iter().find(|n| n.name == name || n.id == name) {
        exact.clone()
    } else {
        let matches: Vec<&Network> = networks
            .iter()
            .filter(|n| !name.is_empty() && n.id.starts_with(&name))
            .collect();
        match matches.len() {
            0 => {
                return Err(DeskError::new(
                    ErrorCode::NetworkNotFound,
                    format!("Network {name} not found"),
                )
                .with_recovery("Run cdesk networks ls to see the networks")
                .into())
            }
            1 => matches[0].clone(),
            n => {
                return Err(
                    DeskError::invalid_input(format!("{name} matches {n} networks"))
                        .with_recovery("Use more characters of the id, or the name")
                        .into(),
                )
            }
        }
    };
    cx.print_with(&network, &KEYS, || {
        [
            format!("Name:       {}", network.name),
            format!("Id:         {}", network.id),
            format!("Driver:     {}", network.driver),
            format!("Scope:      {}", network.scope),
            format!(
                "Subnet:     {}",
                network.subnet.clone().unwrap_or("-".into())
            ),
            format!(
                "Gateway:    {}",
                network.gateway.clone().unwrap_or("-".into())
            ),
            format!(
                "Internal:   {}",
                if network.is_internal { "yes" } else { "no" }
            ),
            format!(
                "Created:    {}",
                network.created.format("%Y-%m-%dT%H:%M:%SZ")
            ),
            format!(
                "Containers: {}",
                if network.containers.is_empty() {
                    "-".into()
                } else {
                    network.containers.join(", ")
                }
            ),
        ]
        .join("\n")
    });
    Ok(())
}

fn create(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk networks create",
        usage: " [options] <name>",
        about: SUBS[2].1,
        flags: &[],
        options: &[
            TARGET_OPTIONS[0],
            TARGET_OPTIONS[1],
            ("driver", None, "driver", "Network driver."),
        ],
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let name = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<name>'".into()))?
        .to_string();
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let spec = NetworkCreateSpec {
        name,
        driver: p.option("driver").unwrap_or("bridge").to_string(),
        ipv6: false,
        subnet: None,
    };
    let network = block_on(clients.networks.create(&target, spec))?;
    cx.print_with(&network, &KEYS, || {
        format!("Created network {} ({})", network.name, short(&network.id))
    });
    Ok(())
}

fn remove(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk networks rm",
        usage: " [options] <name>",
        about: SUBS[3].1,
        flags: &[],
        options: &TARGET_OPTIONS,
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let name = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<name>'".into()))?
        .to_string();
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    block_on(clients.networks.remove(&target, &name))?;
    #[derive(Serialize)]
    struct Removed<'a> {
        name: &'a str,
    }
    cx.print(&Removed { name: &name }, || {
        format!("Removed network {name}")
    });
    Ok(())
}

fn prune(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk networks prune",
        usage: " [options]",
        about: SUBS[4].1,
        flags: &[
            ("force", Some('f'), "Do not ask for confirmation."),
            ("yes", Some('y'), "Same as --force."),
        ],
        options: &TARGET_OPTIONS,
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let target = cx.target(&p)?;
    cx.confirm("Remove every network no container uses?", forced(&p))?;
    let clients = cx.clients()?;
    let result = block_on(clients.networks.prune(&target))?;
    cx.print(&result, || {
        format!(
            "Removed {} network(s){}",
            result.deleted.len(),
            result
                .deleted
                .iter()
                .map(|d| format!("\n  {d}"))
                .collect::<String>()
        )
    });
    Ok(())
}
