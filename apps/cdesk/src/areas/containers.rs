//! `cdesk containers`: list, inspect, start, stop, restart, kill, pause, unpause, remove, logs and exec on the containers of a target.

use super::{block_on, word};
use crate::args::{Parsed, Spec, TARGET_OPTIONS};
use crate::out::{compact, table};
use crate::{area_help, subcommand, Cx, Fail, Res};
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use desk_model::clients::TerminalSession;
use desk_model::*;
use serde::Serialize;
use std::io::Read;
use std::sync::Arc;

const SUBS: [(&str, &str); 11] = [
    ("ls", "List containers."),
    ("inspect", "Show the details of a container."),
    ("start", "Start containers."),
    ("stop", "Stop containers."),
    ("restart", "Restart containers."),
    (
        "kill",
        "Kill running containers (SIGKILL, or the signal of --signal).",
    ),
    ("pause", "Pause containers."),
    ("unpause", "Unpause containers."),
    ("rm", "Remove containers."),
    ("logs", "Print the logs of a container."),
    (
        "exec",
        "Run a command in a container (with a terminal) and exit with its code.",
    ),
];

pub fn run(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    // `ls` is the default subcommand: `cdesk containers -a`.
    let (sub, rest): (&str, &[String]) = match args.first().map(String::as_str) {
        None => ("ls", args),
        Some("--help") | Some("-h") | Some("help") => {
            let h = area_help("containers", "Containers of a target.", &SUBS);
            cx.out(&h);
            return Ok(());
        }
        Some(s) if s.starts_with('-') => ("ls", args),
        Some(s) => (s, &args[1..]),
    };
    let _ = subcommand;
    match sub {
        "ls" | "list" | "ps" => list(rest, cx),
        "inspect" => inspect(rest, cx),
        "start" => act(
            rest,
            cx,
            Some(ContainerAction::Start),
            "cdesk containers start",
            "Start containers.",
        ),
        "stop" => act(
            rest,
            cx,
            Some(ContainerAction::Stop),
            "cdesk containers stop",
            "Stop containers.",
        ),
        "restart" => act(
            rest,
            cx,
            Some(ContainerAction::Restart),
            "cdesk containers restart",
            "Restart containers.",
        ),
        "kill" => act(
            rest,
            cx,
            Some(ContainerAction::Kill),
            "cdesk containers kill",
            "Kill running containers (SIGKILL, or the signal of --signal).",
        ),
        "pause" => act(
            rest,
            cx,
            Some(ContainerAction::Pause),
            "cdesk containers pause",
            "Pause containers.",
        ),
        "unpause" => act(
            rest,
            cx,
            Some(ContainerAction::Unpause),
            "cdesk containers unpause",
            "Unpause containers.",
        ),
        "rm" | "remove" => act(rest, cx, None, "cdesk containers rm", "Remove containers."),
        "logs" => logs(rest, cx),
        "exec" => exec(rest, cx),
        other => Err(Fail::Usage(format!(
            "Unexpected argument '{other}': not a containers command"
        ))),
    }
}

fn short_id(id: &str) -> String {
    id.chars().take(12).collect()
}

pub fn ports_text(ports: &[PortBinding]) -> String {
    let text = ports
        .iter()
        .map(|p| match p.host_port {
            Some(h) => format!("{h}->{}/{}", p.container_port, p.proto),
            None => format!("{}/{}", p.container_port, p.proto),
        })
        .collect::<Vec<_>>()
        .join(", ");
    if text.is_empty() {
        "-".into()
    } else {
        text
    }
}

fn listed_by_default(state: ContainerState) -> bool {
    matches!(
        state,
        ContainerState::Running
            | ContainerState::Restarting
            | ContainerState::Paused
            | ContainerState::Removing
    )
}

fn list(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk containers ls",
        usage: " [options]",
        about: "List containers.",
        flags: &[("all", Some('a'), "Include stopped containers.")],
        options: &[
            TARGET_OPTIONS[0],
            TARGET_OPTIONS[1],
            (
                "project",
                None,
                "name",
                "Only containers of this Compose project.",
            ),
        ],
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let mut rows = block_on(clients.containers.list(&target))?;
    if let Some(project) = p.option("project") {
        rows.retain(|c| c.compose_project.as_deref() == Some(project));
    }
    if !p.flag("all") {
        rows.retain(|c| listed_by_default(c.state));
    }
    cx.print(&rows, || {
        table(
            &["ID", "NAME", "IMAGE", "STATE", "PROJECT", "PORTS"],
            &rows
                .iter()
                .map(|c| {
                    vec![
                        short_id(&c.id),
                        c.name.clone(),
                        c.image.clone(),
                        word(&c.state),
                        c.compose_project.clone().unwrap_or("-".into()),
                        ports_text(&c.ports),
                    ]
                })
                .collect::<Vec<_>>(),
        )
    });
    Ok(())
}

fn inspect(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk containers inspect",
        usage: " [options] <container>",
        about: "Show the details of a container.",
        flags: &[],
        options: &TARGET_OPTIONS,
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let id = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<container>'".into()))?
        .to_string();
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let d = block_on(clients.containers.inspect(&target, &id))?;
    cx.print(&d, || {
        let c = &d.container;
        let mut lines: Vec<(String, String)> = vec![
            ("Name".into(), c.name.clone()),
            ("Id".into(), c.id.clone()),
            ("Image".into(), c.image.clone()),
            ("State".into(), word(&c.state)),
            ("Status".into(), c.status.clone()),
            (
                "Project".into(),
                c.compose_project.clone().unwrap_or("-".into()),
            ),
            (
                "Command".into(),
                d.entrypoint
                    .iter()
                    .chain(d.command.iter())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            ("Ports".into(), ports_text(&c.ports)),
            ("Networks".into(), c.networks.join(", ")),
            ("Address".into(), d.ip_address.clone().unwrap_or("-".into())),
            ("Restarts".into(), c.restarts.to_string()),
            ("Restart policy".into(), d.restart_policy.clone()),
        ];
        for m in &c.mounts {
            lines.push((
                "Mount".into(),
                format!(
                    "{} -> {}{}",
                    m.source,
                    m.destination,
                    if m.read_only { " (read only)" } else { "" }
                ),
            ));
        }
        lines
            .iter()
            .map(|(k, v)| format!("{k:<15}{v}"))
            .collect::<Vec<_>>()
            .join("\n")
    });
    Ok(())
}

/// `--signal`: SIGTERM, TERM, term or a number 1...64, as the engine takes it.
pub fn normalized_signal(text: &str) -> Res<String> {
    let t = text.trim().to_uppercase();
    if let Ok(n) = t.parse::<i32>() {
        if (1..=64).contains(&n) {
            return Ok(n.to_string());
        }
    }
    let name = t.strip_prefix("SIG").unwrap_or(&t);
    if name.is_empty()
        || name.parse::<i64>().is_ok()
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '+' || c == '-')
    {
        return Err(
            DeskError::invalid_input(format!("--signal does not understand {text}"))
                .with_recovery("Use a name like SIGTERM or HUP, or a number like 15")
                .into(),
        );
    }
    Ok(format!("SIG{name}"))
}

fn sent_performed(signal: &str) -> Option<String> {
    if signal == "SIGKILL" || signal == "9" {
        None
    } else {
        let num = signal.chars().all(|c| c.is_ascii_digit());
        Some(format!("sent {}{signal}", if num { "signal " } else { "" }))
    }
}

fn member(
    id: &str,
    name: &str,
    action: &str,
    outcome: MemberOutcome,
    performed: Option<String>,
    error: Option<DeskError>,
) -> ProjectMemberResult {
    ProjectMemberResult {
        id: id.into(),
        name: name.into(),
        action: action.into(),
        outcome,
        performed,
        error,
    }
}

fn past(action: &str) -> String {
    match action {
        "remove" => "removed".into(),
        "stop" => "stopped".into(),
        "unpause" => "unpaused".into(),
        "pause" => "paused".into(),
        other => format!("{other}ed"),
    }
}

fn state_of(action: &str) -> &'static str {
    match action {
        "start" => "running",
        "stop" | "kill" => "stopped",
        "pause" => "paused",
        "unpause" => "not paused",
        _ => "done",
    }
}

fn results_text(results: &[ProjectMemberResult]) -> String {
    results
        .iter()
        .map(|r| match r.outcome {
            MemberOutcome::Done => match &r.performed {
                Some(p) if p.starts_with("sent ") => format!("{p} to {}", r.name),
                p => format!("{} {}", past(p.as_deref().unwrap_or(&r.action)), r.name),
            },
            MemberOutcome::Skipped => {
                format!("skipped {} (already {})", r.name, state_of(&r.action))
            }
            MemberOutcome::Failed => format!(
                "failed {}: {}{}",
                r.name,
                r.error
                    .as_ref()
                    .map(|e| e.message.clone())
                    .unwrap_or("unknown error".into()),
                r.error
                    .as_ref()
                    .and_then(|e| e.recovery.as_ref())
                    .map(|h| format!(" ({h})"))
                    .unwrap_or_default()
            ),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn act(
    args: &[String],
    cx: &mut Cx<'_, '_>,
    action: Option<ContainerAction>,
    name: &'static str,
    about: &'static str,
) -> Res {
    let kill = action == Some(ContainerAction::Kill);
    let remove = action.is_none();
    let s = Spec {
        name,
        usage: " [options] [<container> ...]",
        about,
        flags: if remove {
            &[
                ("force", Some('f'), "Remove running containers too."),
                (
                    "yes",
                    Some('y'),
                    "Do not ask before removing a whole project.",
                ),
            ]
        } else {
            &[]
        },
        options: if kill {
            &[TARGET_OPTIONS[0], TARGET_OPTIONS[1], ("project", None, "name", "Act on every container of this Compose project."), ("signal", Some('s'), "signal", "The signal to send: a name like SIGTERM or HUP, or a number (default SIGKILL).")]
        } else {
            &[
                TARGET_OPTIONS[0],
                TARGET_OPTIONS[1],
                (
                    "project",
                    None,
                    "name",
                    "Act on every container of this Compose project.",
                ),
            ]
        },
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let signal = p.option("signal").map(normalized_signal).transpose()?;
    let target = cx.target(&p)?;
    let force = p.flag("force");
    let project = p.option("project").map(str::to_string);
    if remove
        && project.is_some()
        && !force
        && !p.flag("yes")
        && !confirms_project_removal(cx, project.as_deref().unwrap_or(""))
    {
        return Err(DeskError::invalid_input("Removing a whole project needs a yes")
            .with_recovery("Add --yes to remove every container of the project (and --force for running ones)")
            .into());
    }
    let clients = cx.clients()?;
    let results = run_ops(
        &clients,
        &target,
        action,
        project.as_deref(),
        &p.positional,
        force,
        signal.as_deref(),
    )?;
    cx.print(&results, || results_text(&results));
    if results.iter().any(|r| r.outcome == MemberOutcome::Failed) {
        return Err(Fail::Exit(1));
    }
    Ok(())
}

fn confirms_project_removal(cx: &mut Cx<'_, '_>, project: &str) -> bool {
    if !cx.io.interactive {
        return false;
    }
    let _ = write!(
        cx.io.err,
        "Remove every container of project {project}? [y/N] "
    );
    let _ = cx.io.err.flush();
    cx.read_line()
        .map(|a| a.to_lowercase().starts_with('y'))
        .unwrap_or(false)
}

fn run_ops(
    clients: &DeskClients,
    target: &TargetId,
    action: Option<ContainerAction>,
    project: Option<&str>,
    ids: &[String],
    force: bool,
    signal: Option<&str>,
) -> Res<Vec<ProjectMemberResult>> {
    if project.is_none() && ids.is_empty() {
        return Err(DeskError::invalid_input("Name a container or use --project").into());
    }
    let mut results = vec![];
    if let Some(project) = project {
        if let (Some(sig), Some(ContainerAction::Kill)) = (signal, action) {
            let members: Vec<Container> = block_on(clients.containers.list(target))?
                .into_iter()
                .filter(|c| {
                    c.compose_project.as_deref() == Some(project)
                        && c.state == ContainerState::Running
                })
                .collect();
            for m in members {
                match block_on(clients.containers.kill_signal(target, &m.id, sig)) {
                    Ok(()) => results.push(member(
                        &m.id,
                        &m.name,
                        "kill",
                        MemberOutcome::Done,
                        sent_performed(sig),
                        None,
                    )),
                    Err(e) => results.push(member(
                        &m.id,
                        &m.name,
                        "kill",
                        MemberOutcome::Failed,
                        None,
                        Some(e),
                    )),
                }
            }
        } else if let Some(a) = action {
            results.extend(block_on(
                clients.containers.project_action(target, project, a),
            )?);
        } else {
            results.extend(block_on(
                clients.containers.remove_project(target, project, force),
            )?);
        }
    }
    for id in ids {
        let name = action.map(|a| a.as_str()).unwrap_or("remove");
        let mut performed = None;
        let outcome = match action {
            Some(ContainerAction::Kill) if signal.is_some() => {
                let sig = signal.unwrap();
                performed = sent_performed(sig);
                block_on(clients.containers.kill_signal(target, id, sig))
            }
            Some(a) => block_on(clients.containers.act(target, id, a)),
            None => block_on(clients.containers.remove(target, id, force)),
        };
        match outcome {
            Ok(()) => results.push(member(id, id, name, MemberOutcome::Done, performed, None)),
            Err(e) => results.push(member(id, id, name, MemberOutcome::Failed, None, Some(e))),
        }
    }
    // A single container that fails is the command's error (message and hint); several are reported one by one.
    if project.is_none() && results.len() == 1 {
        if let Some(e) = &results[0].error {
            return Err(e.clone().into());
        }
    }
    Ok(results)
}

/// `--since`: a duration back from now (`90s`, `10m`, `2h`, `1d`) or an RFC 3339 date.
pub fn parse_since(text: &str, now: DateTime<Utc>) -> Res<DateTime<Utc>> {
    let t = text.trim();
    if let Some(unit) = t.chars().last() {
        if let Ok(amount) = t[..t.len() - unit.len_utf8()].parse::<f64>() {
            let per = match unit {
                's' => Some(1.0),
                'm' => Some(60.0),
                'h' => Some(3600.0),
                'd' => Some(86400.0),
                _ => None,
            };
            if let (Some(per), true) = (per, amount >= 0.0) {
                return Ok(now - Duration::milliseconds((amount * per * 1000.0) as i64));
            }
        }
    }
    DateTime::parse_from_rfc3339(t)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|_| {
            DeskError::invalid_input(format!("--since does not understand {text}"))
                .with_recovery("Use a duration like 10m or 2h, or a date like 2026-12-05T10:00:00Z")
                .into()
        })
}

fn logs(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk containers logs",
        usage: " [options] <container>",
        about: "Print the logs of a container.",
        flags: &[("follow", Some('f'), "Keep streaming new lines."), ("timestamps", Some('t'), "Show the time of each line.")],
        options: &[TARGET_OPTIONS[0], TARGET_OPTIONS[1], ("tail", None, "n|all", "Lines from the end (a number, or all)."), ("since", None, "time", "Only lines since this time: a duration (90s, 10m, 2h, 1d) or a date (2026-12-05T10:00:00Z).")],
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let id = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<container>'".into()))?
        .to_string();
    let tail = p.option("tail").unwrap_or("all");
    if tail != "all" && tail.parse::<u32>().is_err() {
        return Err(DeskError::invalid_input("--tail takes a number or all").into());
    }
    let since = p
        .option("since")
        .map(|t| parse_since(t, Utc::now()))
        .transpose()?;
    let follow = p.flag("follow");
    let options = LogOptions {
        tail: tail.parse().ok(),
        follow,
        since,
        timestamps: true,
    };
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let stream = block_on(clients.logs.container(&target, &id, options))?;
    let mut collected: Vec<LogLine> = vec![];
    while let Ok(item) = block_on(stream.recv()) {
        let line = item?;
        if cx.json && !follow {
            collected.push(line);
            continue;
        }
        if cx.json {
            let c = compact(&line);
            cx.out(&c);
        } else {
            let prefix = if p.flag("timestamps") {
                line.time
                    .map(|t| format!("{} ", t.to_rfc3339_opts(SecondsFormat::Millis, true)))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            if line.stream == LogStream::Stderr {
                cx.err(&format!("{prefix}{}", line.text));
            } else {
                cx.out(&format!("{prefix}{}", line.text));
            }
        }
    }
    if cx.json && !follow {
        cx.print(&collected, String::new);
    }
    Ok(())
}

#[derive(Serialize)]
struct ExecResult {
    output: String,
    #[serde(rename = "exitCode")]
    exit_code: Option<i32>,
}

fn exec(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        name: "cdesk containers exec",
        usage: " [options] <container> [-- <command> ...]",
        about: "Run a command in a container (with a terminal) and exit with its code. Example: cdesk containers exec shop-web-1 -- ls /etc",
        flags: &[],
        options: &TARGET_OPTIONS,
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let id = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<container>'".into()))?
        .to_string();
    let command: Vec<String> = if p.rest.is_empty() {
        vec!["/bin/sh".into()]
    } else {
        p.rest.clone()
    };
    let target = cx.target(&p)?;
    let clients = cx.clients()?;
    let session = block_on(clients.exec.container(
        &target,
        &id,
        &command,
        TerminalSize::default(),
    ))?;
    let (output, code) = pump_session(cx, session, cx.json)?;
    if cx.json {
        let r = ExecResult {
            output: String::from_utf8_lossy(&output).to_string(),
            exit_code: code,
        };
        cx.print(&r, String::new);
    }
    match code {
        None => Err(DeskError::new(
            ErrorCode::CommandFailed,
            "The command ended but Docker did not report its exit code",
        )
        .with_recovery("Run it again, or check the container with cdesk containers inspect")
        .into()),
        Some(0) => Ok(()),
        Some(c) => Err(Fail::Exit(c)),
    }
}

/// Copies the terminal's output to stdout (or collects it) and forwards a piped stdin; returns the output and the exit code.
pub fn pump_session(
    cx: &mut Cx<'_, '_>,
    session: Arc<dyn TerminalSession>,
    collect: bool,
) -> Res<(Vec<u8>, Option<i32>)> {
    if cx.io.forward_stdin {
        let s = session.clone();
        let tty = cx.io.interactive;
        std::thread::spawn(move || {
            let mut stdin = std::io::stdin();
            let mut buf = [0u8; 4096];
            loop {
                match stdin.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let _ = block_on(s.write(&buf[..n]));
                    }
                }
            }
            if !tty {
                let _ = block_on(s.write(&[4]));
            }
        });
    }
    let rx = session.output();
    let mut output = vec![];
    while let Ok(chunk) = block_on(rx.recv()) {
        if collect {
            output.extend(chunk);
        } else {
            let _ = cx.io.out.write_all(&chunk);
            let _ = cx.io.out.flush();
        }
    }
    let mut code = None;
    for _ in 0..50 {
        code = block_on(session.exit_code());
        if code.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    block_on(session.close());
    Ok((output, code))
}

#[allow(dead_code)]
fn _unused(_: &Parsed) {}
