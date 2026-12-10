// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The flags of the fake `colima`: the ones of Colima 0.10.3 (cmd/start.go), nothing more: the real tool refuses an unknown flag, so the fake does.

use super::state::err_raw;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Bool,
    Value,
    List,
}
use Kind::*;

type Spec = &'static [(&'static str, Kind, Option<&'static str>)];

const GLOBAL: Spec = &[
    ("profile", Value, Some("p")),
    ("verbose", Bool, Some("v")),
    ("very-verbose", Bool, None),
    ("help", Bool, Some("h")),
];

pub const START: Spec = &[
    ("cpus", Value, Some("c")),
    ("cpu", Value, None),
    ("memory", Value, Some("m")),
    ("disk", Value, Some("d")),
    ("root-disk", Value, None),
    ("vm-type", Value, Some("t")),
    ("runtime", Value, Some("r")),
    ("kubernetes", Bool, Some("k")),
    ("with-kubernetes", Bool, None),
    ("kubernetes-version", Value, None),
    ("kubernetes-disable", List, None),
    ("k3s-arg", List, None),
    ("k3s-listen-port", Value, None),
    ("vz-rosetta", Bool, None),
    ("mount", List, Some("V")),
    ("mount-type", Value, None),
    ("mount-inotify", Bool, None),
    ("network-address", Bool, None),
    ("network-host-addresses", Bool, None),
    ("network-mode", Value, None),
    ("network-interface", Value, None),
    ("network-preferred-route", Bool, None),
    ("gateway-address", Value, None),
    ("arch", Value, Some("a")),
    ("dns", List, Some("n")),
    ("dns-host", List, None),
    ("env", List, None),
    ("hostname", Value, None),
    ("ssh-agent", Bool, Some("s")),
    ("ssh-config", Bool, None),
    ("ssh-port", Value, None),
    ("port-forwarder", Value, None),
    ("model-runner", Value, None),
    ("activate", Bool, None),
    ("foreground", Bool, Some("f")),
    ("edit", Bool, Some("e")),
    ("editor", Value, None),
    ("save-config", Bool, None),
    ("template", Bool, None),
    ("binfmt", Bool, None),
    ("cpu-type", Value, None),
    ("disk-image", Value, Some("i")),
    ("force-disk-image", Bool, None),
    ("downloader", Value, None),
    ("nested-virtualization", Bool, Some("z")),
];

pub const LIST: Spec = &[("json", Bool, Some("j"))];
pub const STATUS: Spec = &[("json", Bool, Some("j")), ("extended", Bool, Some("e"))];
pub const STOP: Spec = &[("force", Bool, Some("f"))];
pub const DELETE: Spec = &[("force", Bool, Some("f")), ("data", Bool, None)];
pub const NONE: Spec = &[];

#[derive(Default, Clone)]
pub struct Flags {
    pub values: HashMap<String, Vec<String>>,
    pub positional: Vec<String>,
    pub after_dashes: Vec<String>,
}

impl Flags {
    pub fn has(&self, n: &str) -> bool {
        self.values.contains_key(n)
    }
    pub fn string(&self, n: &str) -> Option<String> {
        self.values.get(n).and_then(|v| v.last().cloned())
    }
    pub fn list(&self, n: &str) -> Vec<String> {
        self.values.get(n).cloned().unwrap_or_default()
    }
    pub fn bool(&self, n: &str) -> Option<bool> {
        self.values
            .get(n)
            .and_then(|v| v.last())
            .map(|v| v != "false")
    }
}

pub fn parse_flags(args: &[String], extra: Spec, command: &str) -> Flags {
    let fail = |m: &str| -> ! {
        err_raw(&format!(
            "Error: {m}\nRun 'colima {command} --help' for usage.\n"
        ));
        std::process::exit(1)
    };
    let find = |name: &str| {
        GLOBAL
            .iter()
            .chain(extra.iter())
            .find(|(n, _, _)| *n == name)
            .map(|(_, k, _)| *k)
    };
    let long_of = |short: &str| {
        GLOBAL
            .iter()
            .chain(extra.iter())
            .find(|(_, _, s)| *s == Some(short))
            .map(|(n, _, _)| n.to_string())
    };
    let mut f = Flags::default();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if a == "--" {
            f.after_dashes = args[i..].to_vec();
            break;
        }
        if a.starts_with("--") || (a.starts_with('-') && a.len() > 1) {
            let long_form = a.starts_with("--");
            let mut name = a.trim_start_matches('-').to_string();
            let mut inline = None;
            if let Some((n, v)) = name.clone().split_once('=') {
                inline = Some(v.to_string());
                name = n.to_string();
            }
            if !long_form {
                name = long_of(&name).unwrap_or_else(|| {
                    fail(&format!("unknown shorthand flag: '{name}' in -{name}"))
                });
            }
            let Some(kind) = find(&name) else {
                fail(&format!("unknown flag: --{name}"))
            };
            let entry = f.values.entry(name.clone()).or_default();
            match kind {
                Bool => entry.push(inline.unwrap_or_else(|| "true".into())),
                Value | List => {
                    if let Some(v) = inline {
                        entry.push(v);
                    } else if i < args.len() {
                        entry.push(args[i].clone());
                        i += 1;
                    } else {
                        fail(&format!("flag needs an argument: --{name}"));
                    }
                }
            }
        } else {
            f.positional.push(a.clone());
        }
    }
    f
}
