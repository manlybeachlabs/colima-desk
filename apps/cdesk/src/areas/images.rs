//! `cdesk images`: list, pull, remove, prune; Docker Hub search and tags.

use super::block_on;
use crate::args::{Parsed, Spec, TARGET_OPTIONS};
use crate::out::{file_bytes, table};
use crate::{area_help, subcommand, Cx, Fail, Res};
use desk_model::*;
use serde::Serialize;

const SUBS: [(&str, &str); 6] = [
    ("ls", "List images with the containers that use them."),
    ("pull", "Pull an image and show the progress per layer."),
    ("rm", "Delete an image."),
    (
        "prune",
        "Delete dangling images (--all: every unused image).",
    ),
    ("search", "Search Docker Hub."),
    ("tags", "Recent tags of a Docker Hub repository."),
];

pub fn forced(p: &Parsed) -> bool {
    p.flag("force") || p.flag("yes")
}

pub fn date(t: &Timestamp) -> String {
    t.format("%Y-%m-%d").to_string()
}

pub fn run(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let Some((sub, rest)) = subcommand(args) else {
        let h = area_help("images", "Images of a target.", &SUBS);
        cx.out(&h);
        return Ok(());
    };
    match sub {
        "ls" | "list" => list(rest, cx),
        "pull" => pull(rest, cx),
        "rm" => remove(rest, cx),
        "prune" => prune(rest, cx),
        "search" => search(rest, cx),
        "tags" => tags(rest, cx),
        other => Err(Fail::Usage(format!(
            "Unexpected argument '{other}': not an images command"
        ))),
    }
}

fn list(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk images ls",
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
    let images = block_on(clients.images.list(&target))?;
    cx.print(&images, || {
        table(
            &["ID", "TAGS", "SIZE", "USED BY", "CREATED"],
            &images
                .iter()
                .map(|i| {
                    vec![
                        short(&i.id),
                        if i.tags.is_empty() {
                            "<dangling>".into()
                        } else {
                            i.tags.join(",")
                        },
                        file_bytes(i.size_bytes),
                        i.containers.to_string(),
                        date(&i.created),
                    ]
                })
                .collect::<Vec<_>>(),
        )
    });
    Ok(())
}

/// `sha256:abcdef…` as the first 12 characters after the prefix.
fn short(id: &str) -> String {
    id.strip_prefix("sha256:")
        .unwrap_or(id)
        .chars()
        .take(12)
        .collect()
}

fn pull_line(p: &PullProgress) -> String {
    let mut line = p
        .layer
        .as_ref()
        .map(|l| format!("{l}: "))
        .unwrap_or_default();
    line.push_str(&p.status);
    if let (Some(c), Some(t)) = (p.current_bytes, p.total_bytes) {
        line.push_str(&format!(" {}/{}", file_bytes(c), file_bytes(t)));
    }
    line
}

fn pull(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk images pull",
        usage: " [options] <reference>",
        about: SUBS[1].1,
        flags: &[],
        options: &TARGET_OPTIONS,
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let reference = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<reference>'".into()))?
        .to_string();
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let stream = block_on(clients.images.pull(&target, &reference))?;
    let mut events = vec![];
    while let Ok(item) = block_on(stream.recv()) {
        let progress = item?;
        if !cx.json {
            let l = pull_line(&progress);
            cx.out(&l);
        }
        events.push(progress);
    }
    if cx.json {
        cx.print(&events, String::new);
    }
    Ok(())
}

fn remove(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk images rm",
        usage: " [options] <image>",
        about: SUBS[2].1,
        flags: &[(
            "force",
            Some('f'),
            "Delete even when a container uses the image.",
        )],
        options: &TARGET_OPTIONS,
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let image = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<image>'".into()))?
        .to_string();
    let target = cx.target(&p)?;
    let force = p.flag("force");
    let clients = cx.clients()?;
    block_on(clients.images.remove(&target, &image, force))?;
    #[derive(Serialize)]
    struct Removed<'a> {
        image: &'a str,
        force: bool,
    }
    cx.print(
        &Removed {
            image: &image,
            force,
        },
        || format!("Deleted {image}"),
    );
    Ok(())
}

fn prune(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk images prune",
        usage: " [options]",
        about: SUBS[3].1,
        flags: &[
            (
                "all",
                Some('a'),
                "Every unused image, not only dangling ones.",
            ),
            ("force", Some('f'), "Do not ask for confirmation."),
            ("yes", Some('y'), "Same as --force."),
        ],
        options: &TARGET_OPTIONS,
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let target = cx.target(&p)?;
    let all = p.flag("all");
    cx.confirm(
        if all {
            "Delete every image no container uses?"
        } else {
            "Delete dangling images?"
        },
        forced(&p),
    )?;
    let clients = cx.clients()?;
    let result = block_on(clients.images.prune(&target, all))?;
    cx.print(&result, || {
        let images = result
            .deleted
            .iter()
            .filter(|d| d.starts_with("sha256:"))
            .count();
        let untagged = result.deleted.len() - images;
        format!(
            "Deleted {images} image(s){}, freed {}",
            if untagged > 0 {
                format!(", untagged {untagged} name(s)")
            } else {
                String::new()
            },
            file_bytes(result.reclaimed_bytes)
        )
    });
    Ok(())
}

fn search(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk images search",
        usage: " [options] <term>",
        about: SUBS[4].1,
        flags: &[],
        options: &[("limit", None, "n", "Most results to show.")],
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let term = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<term>'".into()))?
        .to_string();
    let limit = match p.option("limit") {
        Some(v) => v
            .parse::<usize>()
            .map_err(|_| super::bad_value(v, "limit"))?,
        None => 25,
    };
    let clients = cx.clients()?;
    let results = block_on(clients.images.search(&term, limit))?;
    cx.print(&results, || {
        table(
            &["NAME", "STARS", "OFFICIAL", "DESCRIPTION"],
            &results
                .iter()
                .map(|r| {
                    vec![
                        r.name.clone(),
                        r.stars.to_string(),
                        if r.official {
                            "yes".into()
                        } else {
                            String::new()
                        },
                        r.description.clone(),
                    ]
                })
                .collect::<Vec<_>>(),
        )
    });
    Ok(())
}

fn tags(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk images tags",
        usage: " <repository>",
        about: SUBS[5].1,
        flags: &[],
        options: &[],
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let repository = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<repository>'".into()))?
        .to_string();
    let clients = cx.clients()?;
    let tags = block_on(clients.images.tags(&repository))?;
    cx.print(&tags, || {
        table(
            &["TAG", "UPDATED", "PLATFORMS"],
            &tags
                .iter()
                .map(|t| {
                    vec![
                        t.name.clone(),
                        t.last_updated.as_ref().map(date).unwrap_or_default(),
                        t.platforms.join(", "),
                    ]
                })
                .collect::<Vec<_>>(),
        )
    });
    Ok(())
}
