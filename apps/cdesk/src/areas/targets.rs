//! `cdesk targets`: the targets this computer knows and whether they answer.

use super::block_on;
use crate::args::Spec;
use crate::out::table;
use crate::{Cx, Res};
use desk_model::*;
use serde::Serialize;

#[derive(Serialize)]
struct Row {
    id: String,
    name: String,
    kind: String,
    reachable: bool,
    detail: String,
}

pub fn run(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec { name: "cdesk targets", usage: "", about: "The targets this computer knows (Colima machines and local engines) and whether they answer.", flags: &[], options: &[] };
    let Some(_) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let clients = cx.clients()?;
    let list = block_on(clients.connections.list())?;
    let rows: Vec<Row> = list
        .iter()
        .map(|c| Row {
            id: c.connection.id().to_string(),
            name: c.connection.name.clone(),
            kind: match &c.connection.kind {
                TargetKind::Colima { .. } => "colima",
                TargetKind::Docker { .. } => "docker",
                TargetKind::Kube { .. } => "kube",
            }
            .into(),
            reachable: c.reachability.is_reachable(),
            detail: match &c.reachability {
                Reachability::Reachable { .. } => "reachable".into(),
                Reachability::Connecting => "connecting".into(),
                Reachability::Unreachable { error, .. } => error.message.clone(),
            },
        })
        .collect();
    cx.print(&rows, || {
        if rows.is_empty() {
            return "No targets. Start a Colima machine or pass --target.".into();
        }
        table(
            &["ID", "NAME", "KIND", "STATE"],
            &rows
                .iter()
                .map(|r| {
                    vec![
                        r.id.clone(),
                        r.name.clone(),
                        r.kind.clone(),
                        if r.reachable {
                            "reachable".into()
                        } else {
                            r.detail.clone()
                        },
                    ]
                })
                .collect::<Vec<_>>(),
        )
    });
    Ok(())
}
