// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! A ustar writer and reader, and the fake file tree every container shows.

use super::model::{Cont, Time};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub struct Entry {
    pub path: String,
    pub is_dir: bool,
    pub content: Vec<u8>,
    pub mode: u32,
    pub mtime: Time,
    /// Set for a symbolic link (typeflag 2).
    pub link_name: Option<String>,
}

impl Entry {
    pub fn file(path: &str, content: Vec<u8>, mtime: Time) -> Entry {
        Entry {
            path: path.into(),
            is_dir: false,
            content,
            mode: 0o644,
            mtime,
            link_name: None,
        }
    }
}

fn octal(value: u64, width: usize) -> Vec<u8> {
    let text = format!("{value:o}");
    let mut out = "0"
        .repeat(width.saturating_sub(1 + text.len()))
        .into_bytes();
    out.extend(text.bytes());
    out.push(0);
    out
}

fn header(e: &Entry) -> Vec<u8> {
    let mut h = vec![0u8; 512];
    let mut put = |bytes: &[u8], at: usize| h[at..at + bytes.len()].copy_from_slice(bytes);
    let mut name = e.path.clone();
    if e.is_dir && !name.ends_with('/') {
        name.push('/');
    }
    let name = name.as_bytes();
    put(&name[..name.len().min(100)], 0);
    put(&octal(e.mode as u64, 8), 100);
    put(&octal(0, 8), 108);
    put(&octal(0, 8), 116);
    let size = if e.is_dir || e.link_name.is_some() {
        0
    } else {
        e.content.len() as u64
    };
    put(&octal(size, 12), 124);
    put(&octal(e.mtime.timestamp().max(0) as u64, 12), 136);
    put(&[0x20; 8], 148);
    let flag = if e.link_name.is_some() {
        b'2'
    } else if e.is_dir {
        b'5'
    } else {
        b'0'
    };
    put(&[flag], 156);
    if let Some(link) = &e.link_name {
        let l = link.as_bytes();
        put(&l[..l.len().min(100)], 157);
    }
    put(b"ustar\0", 257);
    put(b"00", 263);
    let sum: u32 = h.iter().map(|b| *b as u32).sum();
    let text = format!("{sum:06o}");
    h[148..154].copy_from_slice(text.as_bytes());
    h[154] = 0;
    h[155] = 0x20;
    h
}

pub fn archive(entries: &[Entry]) -> Vec<u8> {
    let mut out = Vec::new();
    for e in entries {
        out.extend(header(e));
        if !e.is_dir && e.link_name.is_none() {
            out.extend(&e.content);
            let pad = (512 - e.content.len() % 512) % 512;
            out.extend(std::iter::repeat_n(0u8, pad));
        }
    }
    out.extend(std::iter::repeat_n(0u8, 1024));
    out
}

/// Whether the bytes start like a tar archive (a ustar header).
pub fn is_archive(bytes: &[u8]) -> bool {
    bytes.len() >= 512 && &bytes[257..262] == b"ustar"
}

/// The files of a tar archive by name (enough for `docker save` archives: plain files, no long names).
pub fn read(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut offset = 0;
    while offset + 512 <= bytes.len() {
        let header = &bytes[offset..offset + 512];
        if header.iter().all(|b| *b == 0) {
            break;
        }
        let name_end = header[..100].iter().position(|b| *b == 0).unwrap_or(100);
        let name = String::from_utf8_lossy(&header[..name_end]).to_string();
        let size_text: String = header[124..136]
            .iter()
            .take_while(|b| **b != 0 && **b != 32)
            .map(|b| *b as char)
            .collect();
        let size = usize::from_str_radix(&size_text, 8).unwrap_or(0);
        let start = offset + 512;
        if start + size > bytes.len() {
            break;
        }
        let name = name.strip_prefix("./").unwrap_or(&name).to_string();
        files.insert(name, bytes[start..start + size].to_vec());
        offset = start + size.div_ceil(512) * 512;
    }
    files
}

/// The `RepoTags` of a `docker save` archive's manifest.json (an untagged image gives its config's id); none when it is not one.
pub fn manifest_tags(bytes: &[u8]) -> Option<Vec<String>> {
    if !is_archive(bytes) {
        return None;
    }
    let manifest = read(bytes).remove("manifest.json")?;
    let items: Value = serde_json::from_slice(&manifest).ok()?;
    let items = items.as_array().filter(|a| !a.is_empty())?;
    let mut out = Vec::new();
    for item in items {
        let tags: Vec<String> = item["RepoTags"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|t| t.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if !tags.is_empty() {
            out.extend(tags);
            continue;
        }
        let config = item["Config"].as_str().unwrap_or("").replace(".json", "");
        let config = config.rsplit('/').next().unwrap_or("");
        out.push(format!("sha256:{config}"));
    }
    Some(out)
}

/// The size and platform the fake's `docker save` wrote into manifest.json (`FakeSize`, `FakeArch`), so a load keeps them.
pub fn manifest_facts(bytes: &[u8]) -> (Option<i64>, Option<String>) {
    let Some(manifest) = read(bytes).remove("manifest.json") else {
        return (None, None);
    };
    let Ok(items) = serde_json::from_slice::<Value>(&manifest) else {
        return (None, None);
    };
    let first = &items[0];
    (
        first["FakeSize"].as_i64(),
        first["FakeArch"].as_str().map(str::to_string),
    )
}

// ---- the file tree ----

/// Symbolic links of the tree, as in Debian and Alpine images (`/bin` is `usr/bin`) plus a link to a file.
pub const LINKS: [(&str, &str); 2] = [
    ("/bin", "usr/bin"),
    ("/etc/localtime", "../usr/share/doc/README"),
];

pub fn link_of(path: &str) -> Option<&'static str> {
    LINKS.iter().find(|(p, _)| *p == path).map(|(_, t)| *t)
}

const DIRECTORIES: [&str; 10] = [
    "/",
    "/etc",
    "/app",
    "/var",
    "/var/log",
    "/usr",
    "/usr/bin",
    "/usr/share",
    "/usr/share/doc",
    "/tmp",
];

pub fn normalize(p: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for s in p.split('/') {
        match s {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    format!("/{}", parts.join("/"))
}

/// Where a link points, as an absolute path.
pub fn resolve_link(path: &str) -> Option<String> {
    let target = link_of(path)?;
    Some(if target.starts_with('/') {
        normalize(target)
    } else {
        let parent = path.rsplit_once('/').map_or("", |(p, _)| p);
        normalize(&format!("{parent}/{target}"))
    })
}

/// One container's view: the image's files and folders, plus what its volume mounts hold.
pub struct Tree {
    pub dirs: Vec<String>,
    pub files: BTreeMap<String, Vec<u8>>,
    pub mtime: Time,
}

impl Tree {
    /// `volume_files`: the files of a volume by volume name; a volume without any shows a README.
    pub fn of(c: &Cont, volume_files: &BTreeMap<String, BTreeMap<String, Vec<u8>>>) -> Tree {
        let mut dirs: BTreeSet<String> = DIRECTORIES.iter().map(|d| d.to_string()).collect();
        let mut files = image_files(c);
        for m in c.mounts.iter().filter(|m| m.kind == "volume") {
            let root = normalize(&m.destination);
            dirs.insert(root.clone());
            let name = m.name.clone().unwrap_or_default();
            let content = volume_files.get(&name).cloned().unwrap_or_else(|| {
                BTreeMap::from([(
                    "README.txt".to_string(),
                    format!("The data of the volume {name}.\n").into_bytes(),
                )])
            });
            for (path, bytes) in content {
                let mut parts: Vec<&str> = path.split('/').collect();
                parts.pop();
                while !parts.is_empty() {
                    dirs.insert(format!("{root}/{}", parts.join("/")));
                    parts.pop();
                }
                if !path.ends_with('/') {
                    files.insert(format!("{root}/{path}"), bytes);
                }
            }
        }
        Tree {
            dirs: dirs.into_iter().collect(),
            files,
            mtime: c.created,
        }
    }

    pub fn is_dir(&self, p: &str) -> bool {
        self.dirs.iter().any(|d| d == p)
    }

    /// The names inside a folder, sorted.
    pub fn children(&self, dir: &str) -> Vec<String> {
        let prefix = if dir == "/" {
            "/".to_string()
        } else {
            format!("{dir}/")
        };
        let mut out = BTreeSet::new();
        let direct = |rest: &str| !rest.contains('/');
        for d in self.dirs.iter().filter(|d| *d != dir) {
            if let Some(rest) = d.strip_prefix(&prefix) {
                if direct(rest) {
                    out.insert(rest.to_string());
                }
            }
        }
        for f in self.files.keys() {
            if let Some(rest) = f.strip_prefix(&prefix) {
                if direct(rest) {
                    out.insert(rest.to_string());
                }
            }
        }
        for (l, _) in LINKS {
            if let Some(rest) = l.strip_prefix(&prefix) {
                if direct(rest) {
                    out.insert(rest.to_string());
                }
            }
        }
        out.into_iter().collect()
    }

    pub fn entries(&self, path: &str) -> Option<Vec<Entry>> {
        let p = normalize(path);
        let mtime = self.mtime;
        let base = if p == "/" {
            String::new()
        } else {
            p.rsplit('/').next().unwrap_or("").to_string()
        };
        if let Some(target) = link_of(&p) {
            return Some(vec![Entry {
                path: base,
                is_dir: false,
                content: vec![],
                mode: 0o777,
                mtime,
                link_name: Some(target.into()),
            }]);
        }
        if let Some(f) = self.files.get(&p) {
            return Some(vec![Entry::file(&base, f.clone(), mtime)]);
        }
        if !self.is_dir(&p) {
            return None;
        }
        let prefix = if p == "/" {
            "/".to_string()
        } else {
            format!("{p}/")
        };
        let join = |rest: &str| {
            if base.is_empty() {
                rest.to_string()
            } else {
                format!("{base}/{rest}")
            }
        };
        let dir = |path: String| Entry {
            path,
            is_dir: true,
            content: vec![],
            mode: 0o755,
            mtime,
            link_name: None,
        };
        let mut out = vec![dir(if base.is_empty() {
            "./".into()
        } else {
            base.clone()
        })];
        for d in self.dirs.iter().filter(|d| **d != p) {
            if let Some(rest) = d.strip_prefix(&prefix) {
                out.push(dir(join(rest)));
            }
        }
        for (f, content) in &self.files {
            if let Some(rest) = f.strip_prefix(&prefix) {
                out.push(Entry::file(&join(rest), content.clone(), mtime));
            }
        }
        for (l, target) in LINKS {
            if let Some(rest) = l.strip_prefix(&prefix) {
                out.push(Entry {
                    path: join(rest),
                    is_dir: false,
                    content: vec![],
                    mode: 0o777,
                    mtime,
                    link_name: Some(target.into()),
                });
            }
        }
        Some(out)
    }
}

fn image_files(c: &Cont) -> BTreeMap<String, Vec<u8>> {
    let short = &c.id[..c.id.len().min(12)];
    let mut m = BTreeMap::new();
    let mut put = |p: &str, t: String| {
        m.insert(p.to_string(), t.into_bytes());
    };
    put("/etc/hostname", format!("{short}\n"));
    put(
        "/etc/hosts",
        format!("127.0.0.1\tlocalhost\n{}\t{short}\n", c.ip),
    );
    put(
        "/etc/os-release",
        "NAME=\"Alpine Linux\"\nID=alpine\nVERSION_ID=3.20.3\nPRETTY_NAME=\"Alpine Linux v3.20\"\n"
            .into(),
    );
    put(
        "/app/index.html",
        format!(
            "<!doctype html><title>{0}</title><h1>Hello from {0}</h1>\n",
            c.name
        ),
    );
    put(
        "/app/config.json",
        format!("{{\"name\":\"{}\",\"debug\":false}}\n", c.name),
    );
    put("/var/log/app.log", "started\nlistening\n".into());
    put("/usr/share/doc/README", "A fake file tree.\n".into());
    put("/usr/bin/env", "#!/bin/sh\n".into());
    m
}
