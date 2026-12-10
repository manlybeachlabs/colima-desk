//! `cdesk volumes`: list, create, remove, prune.

use super::block_on;
use super::images::forced;
use crate::args::{Spec, TARGET_OPTIONS};
use crate::out::{file_bytes, table};
use crate::{area_help, subcommand, Cx, Fail, Res};
use desk_model::*;
use serde::Serialize;

const SUBS: [(&str, &str); 4] = [
    (
        "ls",
        "List volumes with their size and the containers that use them.",
    ),
    ("create", "Create a volume."),
    ("rm", "Remove a volume."),
    (
        "prune",
        "Remove volumes no container uses, named ones too (asks first unless --force).",
    ),
];

pub fn run(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let Some((sub, rest)) = subcommand(args) else {
        let h = area_help("volumes", "Volumes of a target.", &SUBS);
        cx.out(&h);
        return Ok(());
    };
    match sub {
        "ls" | "list" => list(rest, cx),
        "create" => create(rest, cx),
        "rm" => remove(rest, cx),
        "prune" => prune(rest, cx),
        other => Err(Fail::Usage(format!(
            "Unexpected argument '{other}': not a volumes command"
        ))),
    }
}

fn size(v: &Volume) -> String {
    v.size_bytes.map(file_bytes).unwrap_or("-".into())
}

fn list(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk volumes ls",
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
    let volumes = block_on(clients.volumes.list(&target))?;
    cx.print(&volumes, || {
        table(
            &["NAME", "DRIVER", "SIZE", "USED BY"],
            &volumes
                .iter()
                .map(|v| {
                    vec![
                        v.name.clone(),
                        v.driver.clone(),
                        size(v),
                        if v.used_by.is_empty() {
                            "-".into()
                        } else {
                            v.used_by.join(",")
                        },
                    ]
                })
                .collect::<Vec<_>>(),
        )
    });
    Ok(())
}

fn create(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk volumes create",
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
    // The same rule as the New Volume sheet: a bad name is refused before the engine is asked, a taken name changes nothing.
    if let Some(problem) = volume_name_problem(&name, &[]) {
        return Err(DeskError::invalid_input(format!(
            "\"{name}\" is not a valid volume name: {problem}"
        ))
        .with_recovery("Use a name like shop_data")
        .into());
    }
    let clients = cx.clients()?;
    let existing = block_on(clients.volumes.list(&target))?;
    if let Some(found) = existing.iter().find(|v| v.name == name) {
        cx.print(found, || {
            format!("Volume {name} already exists, nothing changed")
        });
        return Ok(());
    }
    let volume = block_on(clients.volumes.create(&target, &name))?;
    cx.print(&volume, || format!("Created volume {}", volume.name));
    Ok(())
}

fn remove(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk volumes rm",
        usage: " [options] <name>",
        about: SUBS[2].1,
        flags: &[(
            "force",
            Some('f'),
            "Remove even when a container uses the volume.",
        )],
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
    let force = p.flag("force");
    let clients = cx.clients()?;
    block_on(clients.volumes.remove(&target, &name, force))?;
    #[derive(Serialize)]
    struct Removed<'a> {
        name: &'a str,
        force: bool,
    }
    cx.print(&Removed { name: &name, force }, || {
        format!("Removed volume {name}")
    });
    Ok(())
}

fn prune(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk volumes prune",
        usage: " [options]",
        about: SUBS[3].1,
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
    cx.confirm(
        "Remove every volume no container uses, named ones too?",
        forced(&p),
    )?;
    let clients = cx.clients()?;
    let result = block_on(clients.volumes.prune(&target))?;
    cx.print(&result, || {
        format!(
            "Removed {} volume(s), {} given back{}",
            result.deleted.len(),
            file_bytes(result.reclaimed_bytes),
            result
                .deleted
                .iter()
                .map(|d| format!("\n  {d}"))
                .collect::<String>()
        )
    });
    Ok(())
}
