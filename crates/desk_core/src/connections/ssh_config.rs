//! `~/.ssh/config` read for the host list of the Add connection sheet. The app reads no keys and runs no `ssh` here.
//!
//! What it understands: `Host` lines with several names, `Include` (relative to `~/.ssh`, `~` paths, `*` in the file name, nested up
//! to 8 deep), `key value` and `key=value`, quotes, comments. A host is listed once for every plain name (no `*`, `?` or `!`) on a
//! `Host` line; its options come from the first value ssh would pick, so `Host *` and `Host *.example.com` blocks give defaults
//! (`User`, `Port`, `ProxyJump`) to the hosts they match. `Match` blocks are skipped. `HostName` may use `%h`.

use desk_model::SshHostEntry;
use std::path::{Path, PathBuf};

const MAX_DEPTH: u8 = 8;

#[derive(Debug, Default)]
struct Block {
    patterns: Vec<String>,
    hostname: Option<String>,
    user: Option<String>,
    port: Option<u16>,
    proxy_jump: Option<String>,
}

/// The hosts of `<home>/.ssh/config` (empty when there is no file).
pub fn read_ssh_hosts(home: &Path) -> Vec<SshHostEntry> {
    let dir = home.join(".ssh");
    parse_hosts(&dir.join("config"), &dir, home)
}

/// The hosts of one config file; relative `Include`s resolve against `base`, `~` against `home`.
pub fn parse_hosts(file: &Path, base: &Path, home: &Path) -> Vec<SshHostEntry> {
    let mut blocks = vec![];
    load(file, base, home, 0, &mut blocks);
    let mut aliases: Vec<String> = vec![];
    for b in &blocks {
        for p in &b.patterns {
            if !is_pattern(p) && !aliases.contains(p) {
                aliases.push(p.clone());
            }
        }
    }
    aliases
        .into_iter()
        .map(|alias| {
            let mut entry = SshHostEntry {
                alias: alias.clone(),
                hostname: None,
                user: None,
                port: None,
                proxy_jump: None,
            };
            for b in blocks.iter().filter(|b| matches_host(&b.patterns, &alias)) {
                entry.hostname = entry.hostname.take().or_else(|| b.hostname.clone());
                entry.user = entry.user.take().or_else(|| b.user.clone());
                entry.port = entry.port.or(b.port);
                entry.proxy_jump = entry.proxy_jump.take().or_else(|| b.proxy_jump.clone());
            }
            entry.hostname = entry.hostname.map(|h| h.replace("%h", &alias));
            entry
        })
        .collect()
}

fn load(file: &Path, base: &Path, home: &Path, depth: u8, blocks: &mut Vec<Block>) {
    let Ok(text) = std::fs::read_to_string(file) else {
        return;
    };
    // Options before the first `Host` line apply to every host (ssh treats them as a global block).
    let mut current: Option<usize> = Some(blocks.len());
    blocks.push(Block {
        patterns: vec!["*".into()],
        ..Block::default()
    });
    for raw in text.lines() {
        let Some((key, value)) = split_line(raw) else {
            continue;
        };
        match key.to_ascii_lowercase().as_str() {
            "host" => {
                blocks.push(Block {
                    patterns: words(&value),
                    ..Block::default()
                });
                current = Some(blocks.len() - 1);
            }
            "match" => current = None,
            "include" => {
                if depth >= MAX_DEPTH {
                    continue;
                }
                for part in words(&value) {
                    for path in expand_include(&part, base, home) {
                        let resume = current;
                        load(&path, base, home, depth + 1, blocks);
                        // An include never changes which block the lines after it belong to.
                        current = resume.filter(|i| *i < blocks.len());
                    }
                }
            }
            other => {
                let Some(i) = current else { continue };
                let b = &mut blocks[i];
                let v = words(&value).into_iter().next();
                match other {
                    "hostname" => b.hostname = b.hostname.take().or(v),
                    "user" => b.user = b.user.take().or(v),
                    "port" => b.port = b.port.or(v.and_then(|p| p.parse().ok())),
                    "proxyjump" => b.proxy_jump = b.proxy_jump.take().or(v),
                    _ => {}
                }
            }
        }
    }
}

/// `key value`, `key=value`, `key = value`; comments and blank lines give `None`.
fn split_line(raw: &str) -> Option<(String, String)> {
    let line = raw.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let end = line.find(|c: char| c.is_whitespace() || c == '=')?;
    let key = &line[..end];
    let rest = line[end..].trim_start().trim_start_matches('=').trim();
    if rest.is_empty() {
        return None;
    }
    Some((key.to_string(), rest.to_string()))
}

/// Splits on spaces, keeping quoted parts together; stops at a `#` that starts a word.
fn words(value: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quoted = false;
    let mut started = false;
    for c in value.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            '#' if !quoted && !started => break,
            c if c.is_whitespace() && !quoted => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            c => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(cur);
    }
    out
}

fn is_pattern(p: &str) -> bool {
    p.contains(['*', '?', '!'])
}

/// A `Host` line matches a name when one non-negated pattern matches and no negated pattern does.
fn matches_host(patterns: &[String], host: &str) -> bool {
    let mut hit = false;
    for p in patterns {
        if let Some(neg) = p.strip_prefix('!') {
            if glob(neg, host) {
                return false;
            }
        } else if glob(p, host) {
            hit = true;
        }
    }
    hit
}

/// `*` and `?` wildcards.
pub(crate) fn glob(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn expand_include(part: &str, base: &Path, home: &Path) -> Vec<PathBuf> {
    let full = if let Some(rest) = part.strip_prefix("~/") {
        home.join(rest)
    } else if Path::new(part).is_absolute() {
        PathBuf::from(part)
    } else {
        base.join(part)
    };
    let Some(name) = full.file_name().and_then(|n| n.to_str()) else {
        return vec![];
    };
    if !name.contains(['*', '?']) {
        return vec![full];
    }
    let dir = full.parent().unwrap_or(base);
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| glob(name, n) && e.path().is_file())
        })
        .map(|e| e.path())
        .collect();
    found.sort();
    found
}
