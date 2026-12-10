//! A small argument parser: each command says which flags and options it takes, and gets help text for free.
//! The words (`--json` anywhere, `--machine`, `--force`) are those of the Swift tool; an unknown option is a usage error (exit 64).

use std::collections::{HashMap, HashSet};

/// What a command takes. `--json`, `--help` and `--world` are always accepted.
pub struct Spec {
    /// `cdesk containers logs`
    pub name: &'static str,
    /// ` [options] <container>`
    pub usage: &'static str,
    pub about: &'static str,
    /// (long, short, help)
    pub flags: &'static [(&'static str, Option<char>, &'static str)],
    /// (long, short, value name, help)
    pub options: &'static [(&'static str, Option<char>, &'static str, &'static str)],
}

/// The target options of every command that acts on an engine.
pub const TARGET_OPTIONS: [(&str, Option<char>, &str, &str); 2] = [
    (
        "target",
        None,
        "id",
        "The target: colima/<name>, docker/<endpoint>, kube/<context>, or a Colima machine name (see cdesk targets).",
    ),
    (
        "machine",
        Some('m'),
        "name",
        "A Colima machine name; same as --target colima/<name> (default: the machine docker commands use; see cdesk context show).",
    ),
];

#[derive(Debug, Default, Clone)]
pub struct Parsed {
    pub json: bool,
    pub help: bool,
    flags: HashSet<String>,
    options: HashMap<String, Vec<String>>,
    pub positional: Vec<String>,
    /// Everything after `--`.
    pub rest: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum UsageError {
    Message(String),
}

impl Parsed {
    pub fn flag(&self, name: &str) -> bool {
        self.flags.contains(name)
    }

    pub fn option(&self, name: &str) -> Option<&str> {
        self.options
            .get(name)
            .and_then(|v| v.last())
            .map(String::as_str)
    }

    pub fn all(&self, name: &str) -> Vec<String> {
        self.options.get(name).cloned().unwrap_or_default()
    }

    /// The nth positional argument.
    pub fn arg(&self, index: usize) -> Option<&str> {
        self.positional.get(index).map(String::as_str)
    }
}

/// Parses `args` (the words after the command name) by `spec`.
pub fn parse(args: &[String], spec: &Spec) -> Result<Parsed, UsageError> {
    let mut parsed = Parsed::default();
    let mut i = 0;
    let usage = |m: String| UsageError::Message(m);
    while i < args.len() {
        let arg = &args[i];
        i += 1;
        if arg == "--" {
            parsed.rest = args[i..].to_vec();
            break;
        }
        let (name, inline): (String, Option<String>) = if let Some(long) = arg.strip_prefix("--") {
            match long.split_once('=') {
                Some((n, v)) => (n.to_string(), Some(v.to_string())),
                None => (long.to_string(), None),
            }
        } else if arg.len() > 1 && arg.starts_with('-') && !is_number(arg) {
            let c = arg.chars().nth(1).unwrap();
            let long = spec
                .flags
                .iter()
                .find(|f| f.1 == Some(c))
                .map(|f| f.0)
                .or_else(|| spec.options.iter().find(|o| o.1 == Some(c)).map(|o| o.0))
                .or(match c {
                    'h' => Some("help"),
                    _ => None,
                });
            match long {
                // `-m work` and `-mwork`
                Some(l) => (l.to_string(), (arg.len() > 2).then(|| arg[2..].to_string())),
                None => return Err(usage(format!("Unknown option '{arg}'"))),
            }
        } else {
            parsed.positional.push(arg.clone());
            continue;
        };
        match name.as_str() {
            "json" => parsed.json = true,
            "help" => parsed.help = true,
            "world" => {
                parsed
                    .options
                    .entry(name)
                    .or_default()
                    .push(value(args, &mut i, inline, "--world")?);
            }
            _ if spec.flags.iter().any(|f| f.0 == name) => {
                parsed.flags.insert(name);
            }
            _ if spec.options.iter().any(|o| o.0 == name) => {
                let shown = format!("--{name}");
                parsed
                    .options
                    .entry(name)
                    .or_default()
                    .push(value(args, &mut i, inline, &shown)?);
            }
            _ => return Err(usage(format!("Unknown option '{arg}'"))),
        }
    }
    Ok(parsed)
}

fn value(
    args: &[String],
    i: &mut usize,
    inline: Option<String>,
    shown: &str,
) -> Result<String, UsageError> {
    if let Some(v) = inline {
        return Ok(v);
    }
    match args.get(*i) {
        Some(v) => {
            *i += 1;
            Ok(v.clone())
        }
        None => Err(UsageError::Message(format!(
            "Missing value for option '{shown}'"
        ))),
    }
}

fn is_number(text: &str) -> bool {
    text.len() > 1 && text[1..].chars().all(|c| c.is_ascii_digit())
}

/// `OPTIONS` text of a command.
pub fn help(spec: &Spec) -> String {
    let mut out = format!(
        "OVERVIEW: {}\n\nUSAGE: {}{}\n",
        spec.about, spec.name, spec.usage
    );
    let mut rows: Vec<(String, &str)> = vec![];
    for (long, short, text) in spec.flags {
        rows.push((flag_name(long, *short, None), text));
    }
    for (long, short, value, text) in spec.options {
        rows.push((flag_name(long, *short, Some(value)), text));
    }
    rows.push(("--json".into(), "Print JSON instead of text."));
    rows.push(("-h, --help".into(), "Show help information."));
    out.push_str("\nOPTIONS:\n");
    let width = rows.iter().map(|r| r.0.len()).max().unwrap_or(0);
    for (name, text) in rows {
        out.push_str(&format!("  {name:<width$}  {text}\n"));
    }
    out
}

fn flag_name(long: &str, short: Option<char>, value: Option<&str>) -> String {
    let mut s = match short {
        Some(c) => format!("-{c}, --{long}"),
        None => format!("--{long}"),
    };
    if let Some(v) = value {
        s.push_str(&format!(" <{v}>"));
    }
    s
}
