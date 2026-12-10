// Adapted from Colima Desk's `ColimaConfigFile.swift` (itself from colima-desktop, MIT, Miro Hudak).
//! Reads a profile's `colima.yaml` into a [`MachineConfig`]: a small reader for the subset Colima writes (maps, lists of scalars or maps,
//! inline `[]`, `{}`, `[a, b]`, comments).

use super::parse::word;
use desk_model::{MachineConfig, MachineMount};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The process environment as a map; the adapter takes it as a value so tests never touch the real one.
pub type Env = BTreeMap<String, String>;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Node {
    Scalar(String),
    Map(Vec<(String, Node)>),
    List(Vec<Node>),
}

impl Node {
    fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Map(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    fn text(&self) -> Option<&str> {
        match self {
            Node::Scalar(s) => Some(s),
            _ => None,
        }
    }
    fn items(&self) -> &[Node] {
        match self {
            Node::List(l) => l,
            _ => &[],
        }
    }
}

fn nonempty<'a>(env: &'a Env, key: &str) -> Option<&'a str> {
    env.get(key).map(String::as_str).filter(|v| !v.is_empty())
}

/// `<state folder>/<name>/colima.yaml`.
pub fn config_path(profile: &str, env: &Env) -> PathBuf {
    state_folder(env).join(profile).join("colima.yaml")
}

/// The folder Colima uses: `$COLIMA_HOME`, else `~/.colima` when it exists, else `$XDG_CONFIG_HOME/colima` (default `~/.config/colima`)
/// when that exists, else `~/.colima`.
pub fn state_folder(env: &Env) -> PathBuf {
    if let Some(home) = nonempty(env, "COLIMA_HOME") {
        return PathBuf::from(home);
    }
    let user = nonempty(env, "HOME")
        .map(PathBuf::from)
        .or_else(std::env::home_dir)
        .unwrap_or_default();
    let dot = user.join(".colima");
    if dot.is_dir() {
        return dot;
    }
    let xdg = nonempty(env, "XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| user.join(".config"))
        .join("colima");
    if xdg.is_dir() {
        return xdg;
    }
    dot
}

/// Lima's home: `$LIMA_HOME`, else `<state folder>/_lima`.
pub fn lima_home(env: &Env) -> PathBuf {
    nonempty(env, "LIMA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| state_folder(env).join("_lima"))
}

/// The instance folder of `profile` in Lima's home (`colima` for `default`, else `colima-<profile>`).
pub fn lima_instance(profile: &str, env: &Env) -> PathBuf {
    lima_home(env).join(if profile == "default" {
        "colima".to_string()
    } else {
        format!("colima-{profile}")
    })
}

pub fn parse(yaml: &str, name: &str) -> MachineConfig {
    let root = parse_document(yaml);
    let mut config = MachineConfig::new(name);
    let scalar = |key: &str| root.get(key).and_then(Node::text);
    if let Some(v) = scalar("cpu").and_then(|t| t.parse().ok()) {
        config.cpus = v;
    }
    if let Some(v) = scalar("memory").and_then(|t| t.parse().ok()) {
        config.memory_gib = v;
    }
    if let Some(v) = scalar("disk").and_then(|t| t.parse().ok()) {
        config.disk_gib = v;
    }
    if let Some(v) = scalar("rootDisk").and_then(|t| t.parse().ok()) {
        config.root_disk_gib = v;
    }
    if let Some(v) = scalar("vmType").and_then(word) {
        config.vm_type = v;
    }
    if let Some(v) = scalar("runtime").and_then(word) {
        config.runtime = v;
    }
    if let Some(v) = scalar("arch").and_then(word) {
        config.arch = v;
    }
    if let Some(v) = scalar("mountType").and_then(word) {
        config.mount_type = v;
    }
    if let Some(v) = scalar("portForwarder").and_then(word) {
        config.port_forwarder = v;
    }
    if let Some(v) = scalar("rosetta") {
        config.vz_rosetta = v == "true";
    }
    if let Some(v) = scalar("forwardAgent") {
        config.ssh_agent = v == "true";
    }
    if let Some(v) = scalar("hostname").filter(|v| !v.is_empty()) {
        config.hostname = Some(v.to_string());
    }
    if let Some(k) = root.get("kubernetes") {
        config.kubernetes = k.get("enabled").and_then(Node::text) == Some("true");
        if let Some(v) = k
            .get("version")
            .and_then(Node::text)
            .filter(|v| !v.is_empty())
        {
            config.kubernetes_version = Some(v.to_string());
        }
    }
    let dns_of = |node: Option<&Node>| -> Vec<String> {
        node.map(|n| {
            n.items()
                .iter()
                .filter_map(|i| i.text().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
    };
    if let Some(n) = root.get("network") {
        config.network_address = n.get("address").and_then(Node::text) == Some("true");
        config.dns = dns_of(n.get("dns").or_else(|| root.get("dns")));
    } else {
        config.dns = dns_of(root.get("dns"));
    }
    if let Some(mounts) = root.get("mounts") {
        config.mounts = mounts
            .items()
            .iter()
            .filter_map(|item| {
                item.get("location")
                    .and_then(Node::text)
                    .map(|l| MachineMount {
                        location: l.to_string(),
                        writable: item.get("writable").and_then(Node::text) == Some("true"),
                    })
            })
            .collect();
    }
    if let Some(Node::Map(pairs)) = root.get("env") {
        for (key, value) in pairs {
            config
                .env
                .insert(key.clone(), value.text().unwrap_or("").to_string());
        }
    }
    config
}

// MARK: Parser

struct Line {
    indent: usize,
    text: String,
}

pub(crate) fn parse_document(yaml: &str) -> Node {
    let mut lines: Vec<Line> = yaml
        .split('\n')
        .filter_map(|raw| {
            let stripped = strip_comment(raw);
            let trimmed = stripped.trim();
            if trimmed.is_empty() || trimmed == "---" {
                return None;
            }
            Some(Line {
                indent: stripped.chars().take_while(|c| *c == ' ').count(),
                text: trimmed.to_string(),
            })
        })
        .collect();
    let mut index = 0;
    let indent = lines.first().map_or(0, |l| l.indent);
    parse_block(&mut lines, &mut index, indent)
}

fn parse_block(lines: &mut Vec<Line>, index: &mut usize, indent: usize) -> Node {
    if *index >= lines.len() {
        return Node::Map(vec![]);
    }
    if lines[*index].text.starts_with("- ") || lines[*index].text == "-" {
        return parse_list(lines, index, indent);
    }
    let mut pairs = vec![];
    while *index < lines.len()
        && lines[*index].indent == indent
        && !lines[*index].text.starts_with("- ")
    {
        let text = lines[*index].text.clone();
        *index += 1;
        let Some((key, rest)) = split_key(&text) else {
            continue;
        };
        let value = value_node(&rest, lines, index, indent);
        pairs.push((key, value));
    }
    Node::Map(pairs)
}

fn parse_list(lines: &mut Vec<Line>, index: &mut usize, indent: usize) -> Node {
    let mut items = vec![];
    while *index < lines.len()
        && lines[*index].indent == indent
        && lines[*index].text.starts_with('-')
    {
        let rest = lines[*index].text[1..].trim().to_string();
        if rest.is_empty() {
            *index += 1;
            items.push(next_block(lines, index, indent));
            continue;
        }
        if split_key(&rest).is_some() && !rest.starts_with('"') && !rest.starts_with('\'') {
            // "- key: value" opens a map whose further keys sit at indent + 2.
            lines[*index] = Line {
                indent: indent + 2,
                text: rest,
            };
            items.push(parse_block(lines, index, indent + 2));
        } else {
            *index += 1;
            items.push(inline(&rest));
        }
    }
    Node::List(items)
}

fn value_node(rest: &str, lines: &mut Vec<Line>, index: &mut usize, parent: usize) -> Node {
    if !rest.is_empty() {
        return inline(rest);
    }
    if *index < lines.len()
        && (lines[*index].indent > parent
            || (lines[*index].indent == parent && lines[*index].text.starts_with("- ")))
    {
        let indent = lines[*index].indent;
        return parse_block(lines, index, indent);
    }
    Node::Scalar(String::new())
}

fn next_block(lines: &mut Vec<Line>, index: &mut usize, parent: usize) -> Node {
    if *index >= lines.len() || lines[*index].indent <= parent {
        return Node::Scalar(String::new());
    }
    let indent = lines[*index].indent;
    parse_block(lines, index, indent)
}

fn inline(value: &str) -> Node {
    if value == "[]" {
        return Node::List(vec![]);
    }
    if value == "{}" {
        return Node::Map(vec![]);
    }
    if value.starts_with('[') && value.ends_with(']') {
        let inner = &value[1..value.len() - 1];
        return Node::List(
            inner
                .split(',')
                .map(|p| Node::Scalar(unquote(p.trim())))
                .collect(),
        );
    }
    Node::Scalar(unquote(value))
}

fn split_key(text: &str) -> Option<(String, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut quote: Option<char> = None;
    for (at, ch) in chars.iter().enumerate() {
        if let Some(q) = quote {
            if *ch == q {
                quote = None;
            }
            continue;
        }
        if *ch == '"' || *ch == '\'' {
            quote = Some(*ch);
            continue;
        }
        if *ch == ':' && (at + 1 == chars.len() || chars[at + 1] == ' ') {
            let key: String = chars[..at].iter().collect();
            let rest: String = chars[at + 1..].iter().collect();
            return Some((unquote(&key), rest.trim().to_string()));
        }
    }
    None
}

fn unquote(s: &str) -> String {
    let n = s.chars().count();
    if n >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn strip_comment(line: &str) -> String {
    let mut quote: Option<char> = None;
    let mut previous = ' ';
    for (at, ch) in line.char_indices() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                }
            }
            None => {
                if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                } else if ch == '#' && previous == ' ' {
                    return line[..at].to_string();
                }
            }
        }
        previous = ch;
    }
    line.to_string()
}
