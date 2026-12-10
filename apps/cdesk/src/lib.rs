//! `cdesk`: Colima Desk on the command line, with `--target`. Internal, for development and tests (docs/cdesk.md, docs/spec-cdesk.md).
//!
//! The command line is a library so the tests drive [`run`] with in-memory output over a fake world; `main.rs` wires the process.

pub mod areas;
pub mod args;
pub mod contexts;
pub mod out;
pub mod wiring;

use args::{Parsed, Spec, UsageError};
use desk_core::backend::{thread_spawner, Backend, BackendConfig, DeskClientsLive};
use desk_model::{DeskClients, DeskError, DeskResult, ErrorCode, TargetId};
use serde::Serialize;
use std::io::{BufRead, Write};

/// Why a command stopped.
#[derive(Debug)]
pub enum Fail {
    Desk(DeskError),
    /// A usage error: exit 64, plain text.
    Usage(String),
    /// Exit with this status, nothing more to print (a container command's own exit code).
    Exit(i32),
}

impl From<DeskError> for Fail {
    fn from(e: DeskError) -> Self {
        Fail::Desk(e)
    }
}

impl From<UsageError> for Fail {
    fn from(e: UsageError) -> Self {
        let UsageError::Message(m) = e;
        Fail::Usage(m)
    }
}

pub type Res<T = ()> = Result<T, Fail>;

/// Where a command reads and writes.
pub struct Io<'a> {
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
    pub input: &'a mut dyn BufRead,
    /// Standard input is a terminal: questions can be asked.
    pub interactive: bool,
    /// Forward the process's standard input to terminal sessions (`containers exec`); the tests leave it off.
    pub forward_stdin: bool,
}

/// Makes the engine clients on first use (`--world` names a fake world); `Cx::clients` puts the backend's wrapper on them.
pub type Make<'a> = &'a dyn Fn(Option<&str>) -> DeskResult<DeskClients>;

/// What a command works with.
pub struct Cx<'a, 'b> {
    pub io: &'b mut Io<'a>,
    pub json: bool,
    world: Option<String>,
    make: Make<'b>,
    clients: Option<DeskClients>,
}

impl<'a, 'b> Cx<'a, 'b> {
    pub fn clients(&mut self) -> Res<DeskClients> {
        if self.clients.is_none() {
            // Whatever the engine clients are (the adapters, a fake world), the backend's wrapper is on top: long actions are operations and
            // a machine action that makes no sense (already running, a name that exists) is refused in the app's words.
            let engine = (self.make)(self.world.as_deref())?;
            let backend = Backend::new(engine, thread_spawner(), BackendConfig::default());
            self.clients = Some(DeskClients::live(&backend));
        }
        Ok(self.clients.clone().expect("set above"))
    }

    pub fn out(&mut self, text: &str) {
        let _ = writeln!(self.io.out, "{text}");
    }

    pub fn err(&mut self, text: &str) {
        let _ = writeln!(self.io.err, "{text}");
    }

    /// Prints a result: JSON with `--json`, else the text.
    pub fn print<T: Serialize>(&mut self, value: &T, text: impl FnOnce() -> String) {
        self.print_with(value, &[], text)
    }

    /// Like [`Cx::print`], with the JSON key names the Swift model spells differently.
    pub fn print_with<T: Serialize>(
        &mut self,
        value: &T,
        renames: &[(&str, &str)],
        text: impl FnOnce() -> String,
    ) {
        if self.json {
            let doc = out::envelope_ok(out::data_value(value, renames));
            self.out(&doc);
        } else {
            let text = text();
            self.out(&text);
        }
    }

    /// Reads one answer line.
    pub fn read_line(&mut self) -> Option<String> {
        let mut line = String::new();
        match self.io.input.read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(line.trim_end_matches(['\n', '\r']).to_string()),
        }
    }

    /// The yes/no question before a destructive command (images, volumes, networks prune): asks unless `force`; with `--json` nothing can be asked.
    pub fn confirm(&mut self, question: &str, force: bool) -> Res {
        if force {
            return Ok(());
        }
        if self.json {
            return Err(
                DeskError::invalid_input(format!("Confirmation needed: {question}"))
                    .with_recovery("Pass --force to run it without asking")
                    .into(),
            );
        }
        let _ = write!(self.io.err, "{question} [y/N] ");
        let _ = self.io.err.flush();
        let answer = self.read_line().map(|a| a.trim().to_lowercase());
        if matches!(answer.as_deref(), Some("y") | Some("yes")) {
            Ok(())
        } else {
            Err(DeskError::cancelled("Cancelled: nothing was removed")
                .with_recovery("Pass --force to run it without asking")
                .into())
        }
    }

    /// The question before deleting one named thing (machine, service): needs a terminal.
    pub fn confirm_tty(&mut self, question: &str, needs: &str, force: bool) -> Res {
        if force {
            return Ok(());
        }
        if !self.io.interactive {
            return Err(
                DeskError::invalid_input(format!("{needs} needs confirmation"))
                    .with_recovery("Add --force to delete without asking")
                    .into(),
            );
        }
        let _ = write!(self.io.err, "{question} [y/N] ");
        let _ = self.io.err.flush();
        match self.read_line().map(|a| a.to_lowercase()) {
            Some(a) if a == "y" || a == "yes" => Ok(()),
            _ => Err(DeskError::cancelled("Cancelled").into()),
        }
    }

    /// Parses a subcommand's arguments; prints its help and returns `None` on `--help`.
    pub fn parse(&mut self, args: &[String], spec: &Spec) -> Res<Option<Parsed>> {
        let parsed = args::parse(args, spec)?;
        if parsed.json {
            self.json = true;
        }
        if let Some(w) = parsed.option("world") {
            self.world = Some(w.to_string());
        }
        if parsed.help {
            let text = args::help(spec);
            self.out(text.trim_end());
            return Ok(None);
        }
        Ok(Some(parsed))
    }

    /// The target of a command: `--target`, `--machine`, else the machine docker commands use, else the first running machine.
    pub fn target(&mut self, parsed: &Parsed) -> Res<TargetId> {
        match (parsed.option("target"), parsed.option("machine")) {
            (Some(_), Some(_)) => Err(DeskError::invalid_input(
                "Use --target or --machine, not both",
            )
            .with_recovery("Name the target once")
            .into()),
            (Some(t), None) => Ok(target_id(t)),
            (None, Some(m)) => Ok(TargetId::colima(m.trim_start_matches("colima/"))),
            (None, None) => self.default_target(),
        }
    }

    fn default_target(&mut self) -> Res<TargetId> {
        let clients = self.clients()?;
        let machines = futures_lite::future::block_on(clients.machines.list())?;
        let contexts = futures_lite::future::block_on(clients.system.docker_contexts())
            .ok()
            .unwrap_or_default();
        if let Some(current) = contexts.iter().find(|c| c.is_current) {
            if let Some(name) = areas::context::machine_of_context(&current.name) {
                if machines
                    .iter()
                    .any(|m| m.name == name && m.status == desk_model::MachineStatus::Running)
                {
                    return Ok(TargetId::colima(&name));
                }
            }
        }
        if let Some(m) = machines
            .iter()
            .find(|m| m.status == desk_model::MachineStatus::Running)
        {
            return Ok(TargetId::colima(&m.name));
        }
        Err(
            DeskError::new(ErrorCode::MachineNotFound, "No machine is running")
                .with_recovery(
                    "Start a machine (cdesk machines start <name>) or pass --machine or --target",
                )
                .into(),
        )
    }
}

/// A target id as typed: a full id, or a bare Colima machine name.
pub fn target_id(text: &str) -> TargetId {
    if text.contains('/') {
        TargetId::new(text)
    } else {
        TargetId::colima(text)
    }
}

/// Runs a command line (the words after `cdesk`) and returns the exit status.
pub fn run(args: &[String], io: &mut Io<'_>, make: Make<'_>) -> i32 {
    // `--json` and `--world <name>` are accepted anywhere before `--`.
    let mut words = Vec::new();
    let mut json = false;
    let mut world = None;
    let mut iter = args.iter().peekable();
    while let Some(a) = iter.next() {
        if a == "--" {
            words.push(a.clone());
            words.extend(iter.by_ref().cloned());
            break;
        }
        if a == "--json" {
            json = true;
        } else if a == "--world" {
            world = iter.next().cloned();
        } else if let Some(w) = a.strip_prefix("--world=") {
            world = Some(w.to_string());
        } else {
            words.push(a.clone());
        }
    }
    let mut cx = Cx {
        io,
        json,
        world,
        make,
        clients: None,
    };
    let result = dispatch(&words, &mut cx);
    match result {
        Ok(()) => 0,
        Err(Fail::Exit(code)) => code,
        Err(Fail::Usage(message)) => {
            cx.err(&format!("Error: {message}"));
            cx.err("Usage: cdesk <area> <command> [options]   (cdesk --help lists the areas)");
            64
        }
        Err(Fail::Desk(error)) => {
            if cx.json {
                let doc = out::envelope_error(&error);
                cx.out(&doc);
            } else {
                let mut lines = format!("cdesk: {}", error.message);
                if let Some(hint) = &error.recovery {
                    lines.push_str(&format!("\nhint: {hint}"));
                }
                cx.err(&lines);
            }
            out::exit_code(&error)
        }
    }
}

const AREAS: [(&str, &str); 10] = [
    ("machines", "Colima machines: list, status, start, stop, restart, create, edit, delete, usage, ssh."),
    ("containers", "Containers of a target: list, inspect, start, stop, restart, kill, pause, unpause, remove, logs, exec."),
    ("images", "Images of a target: list, pull, remove, prune; Docker Hub search and tags."),
    ("volumes", "Volumes of a target: list, create, remove, prune."),
    ("networks", "Networks of a target: list, inspect, create, remove, prune."),
    ("stats", "Live resource use of containers and machines."),
    ("files", "Files inside a container: list a folder, read a file."),
    ("kube", "Kubernetes of a target: pods, services, logs, delete, port-forward."),
    ("context", "Docker and Kubernetes contexts: show and switch."),
    ("targets", "The targets this computer knows (Colima machines and local engines) and whether they answer."),
];

fn root_help() -> String {
    let mut s = String::from(
        "OVERVIEW: Colima Desk's backend without a window: an internal tool for development and tests, not shipped in the app.\n\nUSAGE: cdesk [--json] <area> ...\n\nOPTIONS:\n  --json         Print JSON instead of text.\n  --version      Show the version.\n  -h, --help     Show help information.\n\nSUBCOMMANDS:\n",
    );
    for (name, about) in AREAS {
        s.push_str(&format!("  {name:<12} {about}\n"));
    }
    s.push_str("\nEvery command that acts on an engine takes --target <id> (or --machine <name>); see cdesk targets.\n  See 'cdesk <subcommand> --help' for detailed help.");
    s
}

fn dispatch(words: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let Some(first) = words.first() else {
        let h = root_help();
        cx.out(&h);
        return Ok(());
    };
    let rest = &words[1..];
    match first.as_str() {
        "--help" | "-h" | "help" => {
            let h = root_help();
            cx.out(&h);
            Ok(())
        }
        "--version" => {
            cx.out("dev");
            Ok(())
        }
        "machines" => areas::machines::run(rest, cx),
        "containers" => areas::containers::run(rest, cx),
        "images" => areas::images::run(rest, cx),
        "volumes" => areas::volumes::run(rest, cx),
        "networks" => areas::networks::run(rest, cx),
        "stats" => areas::stats::run(rest, cx),
        "files" => areas::files::run(rest, cx),
        "kube" => areas::kube::run(rest, cx),
        "context" => areas::context::run(rest, cx),
        "targets" => areas::targets::run(rest, cx),
        other if other.starts_with('-') => Err(Fail::Usage(format!("Unknown option '{other}'"))),
        other => Err(Fail::Usage(format!(
            "Unexpected argument '{other}': not a cdesk area"
        ))),
    }
}

/// The shared shape of an area: its subcommand list, and the help when none is given.
pub fn area_help(name: &str, about: &str, subs: &[(&str, &str)]) -> String {
    let mut s = format!("OVERVIEW: {about}\n\nUSAGE: cdesk {name} <subcommand>\n\nSUBCOMMANDS:\n");
    for (n, a) in subs {
        s.push_str(&format!("  {n:<12} {a}\n"));
    }
    s.push_str(&format!(
        "\n  See 'cdesk {name} <subcommand> --help' for detailed help."
    ));
    s
}

/// Splits `args` into the subcommand and its arguments; the help words and an empty line show the area help.
pub fn subcommand(args: &[String]) -> Option<(&str, &[String])> {
    match args.first().map(String::as_str) {
        None | Some("--help") | Some("-h") | Some("help") => None,
        Some(s) => Some((s, &args[1..])),
    }
}
