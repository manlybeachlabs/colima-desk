//! `cdesk files ls|cat <container> <path>`: files inside a container, read through the Docker archive API.

use super::block_on;
use crate::args::{Spec, TARGET_OPTIONS};
use crate::out::{base64, table};
use crate::{area_help, subcommand, Cx, Fail, Res};
use desk_model::*;
use serde::Serialize;

const SUBS: [(&str, &str); 2] = [
    ("ls", "List a folder inside a container."),
    ("cat", "Print a file inside a container."),
];
const TRUNCATED_NOTE: &str = "(the list may be incomplete: the folder holds too much to scan)";

pub fn run(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let Some((sub, rest)) = subcommand(args) else {
        let h = area_help(
            "files",
            "Files inside a container: list a folder, read a file.",
            &SUBS,
        );
        cx.out(&h);
        return Ok(());
    };
    match sub {
        "ls" | "list" => list(rest, cx),
        "cat" => cat(rest, cx),
        other => Err(Fail::Usage(format!(
            "Unexpected argument '{other}': not a files command"
        ))),
    }
}

fn entries_table(entries: &[FileEntry]) -> String {
    let rows: Vec<Vec<String>> = entries
        .iter()
        .map(|e| {
            let name = if e.kind == FileKind::Directory {
                format!("{}/", e.name)
            } else {
                match &e.link_target {
                    Some(t) => format!("{} -> {t}", e.name),
                    None => e.name.clone(),
                }
            };
            vec![
                e.mode.clone(),
                if e.kind == FileKind::Directory {
                    "-".into()
                } else {
                    e.size.to_string()
                },
                e.modified
                    .map(|m| m.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or("-".into()),
                name,
            ]
        })
        .collect();
    table(&["MODE", "SIZE", "MODIFIED (UTC)", "NAME"], &rows)
}

fn list(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk files ls",
        usage: " [options] <container> [<path>]",
        about: SUBS[0].1,
        flags: &[],
        options: &TARGET_OPTIONS,
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let container = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<container>'".into()))?
        .to_string();
    let path = p.arg(1).unwrap_or("/").to_string();
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let listing = block_on(clients.archive.listing(&target, &container, &path))?;
    cx.print(&listing, || {
        let mut t = entries_table(&listing.entries);
        if listing.truncated {
            t.push('\n');
            t.push_str(TRUNCATED_NOTE);
        }
        t
    });
    if listing.truncated && !cx.json {
        cx.err(TRUNCATED_NOTE);
    }
    Ok(())
}

#[derive(Serialize)]
struct FileContent {
    path: String,
    bytes: usize,
    truncated: bool,
    text: Option<String>,
    base64: Option<String>,
}

fn cat(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk files cat",
        usage: " [options] <container> <path>",
        about: SUBS[1].1,
        flags: &[],
        options: &[
            TARGET_OPTIONS[0],
            TARGET_OPTIONS[1],
            ("max-bytes", None, "n", "Read at most this many bytes."),
        ],
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let container = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<container>'".into()))?
        .to_string();
    let path = p
        .arg(1)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<path>'".into()))?
        .to_string();
    let limit = match p.option("max-bytes") {
        Some(v) => v
            .parse::<usize>()
            .map_err(|_| super::bad_value(v, "max-bytes"))?,
        None => 1_048_576,
    };
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    // One byte more than asked tells a file of exactly the limit from a longer one.
    let read = block_on(clients.archive.read(&target, &container, &path, limit + 1))?;
    let truncated = read.len() > limit;
    let data = if truncated { &read[..limit] } else { &read[..] };
    if cx.json {
        let text = String::from_utf8(data.to_vec()).ok();
        let content = FileContent {
            path,
            bytes: data.len(),
            truncated,
            base64: text.is_none().then(|| base64(data)),
            text,
        };
        cx.print(&content, String::new);
    } else {
        let _ = cx.io.out.write_all(data);
        if truncated {
            cx.err(&format!(
                "(truncated at {limit} bytes; use --max-bytes for more)"
            ));
        }
    }
    Ok(())
}
