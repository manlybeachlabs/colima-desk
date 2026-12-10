// Adapted from Colima Desk's `ExecutableLocator.swift` and `ColimaPathLocator.swift`.
//! Finds the `colima` executable, and builds the environment its child processes get.

use super::config_file::Env;
use super::runner::is_executable;
use std::path::PathBuf;

/// Folders searched after PATH (a desktop session starts with a short PATH): Homebrew on both systems, local installs, Nix.
pub const FALLBACK_FOLDERS: [&str; 7] = [
    "/home/linuxbrew/.linuxbrew/bin",
    "/opt/homebrew/bin",
    "/usr/local/bin",
    "/opt/local/bin",
    "/run/current-system/sw/bin",
    "/usr/bin",
    "/bin",
];

/// True when the environment pins Colima: `COLIMA_PATH` is set (even to a missing file) or `DESK_NO_DEFAULT_COLIMA=1`. Then the fallback
/// folders are never tried, so tests and fakes never reach a real colima.
pub fn pinned(env: &Env) -> bool {
    env.contains_key("COLIMA_PATH") || env.get("DESK_NO_DEFAULT_COLIMA").is_some_and(|v| v == "1")
}

fn expand_tilde(path: &str, env: &Env) -> PathBuf {
    let home = env
        .get("HOME")
        .cloned()
        .or_else(|| std::env::home_dir().map(|h| h.to_string_lossy().to_string()));
    match (path, home) {
        ("~", Some(home)) => PathBuf::from(home),
        (p, Some(home)) if p.starts_with("~/") => PathBuf::from(home).join(&p[2..]),
        (p, _) => PathBuf::from(p),
    }
}

/// Order: `COLIMA_PATH` (the only candidate when set), the path chosen in Settings, the folders of PATH, `~/.local/bin`, the fallback folders.
pub fn find_colima(env: &Env, chosen: Option<&str>) -> Option<PathBuf> {
    if let Some(path) = env.get("COLIMA_PATH").filter(|p| !p.is_empty()) {
        let path = expand_tilde(path, env);
        return is_executable(&path).then_some(path);
    }
    if let Some(chosen) = chosen.map(str::trim).filter(|c| !c.is_empty()) {
        let path = expand_tilde(chosen, env);
        return is_executable(&path).then_some(path);
    }
    let mut folders: Vec<PathBuf> = env
        .get("PATH")
        .map(|p| {
            p.split(':')
                .filter(|f| !f.is_empty())
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default();
    if !pinned(env) {
        folders.push(expand_tilde("~/.local/bin", env));
        folders.push(expand_tilde("~/.nix-profile/bin", env));
        folders.extend(FALLBACK_FOLDERS.iter().map(PathBuf::from));
    }
    folders
        .into_iter()
        .map(|f| f.join("colima"))
        .find(|c| is_executable(c))
}

/// The environment of a child process: `base`, with the executable's folder and the fallback folders in front of PATH.
pub fn child_environment(base: &Env, executable: Option<&PathBuf>) -> Env {
    let mut env = base.clone();
    let mut prefix: Vec<String> = vec![];
    if let Some(folder) = executable.and_then(|e| e.parent()) {
        prefix.push(folder.to_string_lossy().to_string());
    }
    prefix.extend(FALLBACK_FOLDERS.iter().map(|f| f.to_string()));
    let existing = base.get("PATH").cloned().unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    let path: Vec<String> = prefix
        .into_iter()
        .chain(existing.split(':').map(str::to_string))
        .map(|f| {
            if f.len() > 1 {
                f.trim_end_matches('/').to_string()
            } else {
                f
            }
        })
        .filter(|f| !f.is_empty() && seen.insert(f.clone()))
        .collect();
    env.insert("PATH".into(), path.join(":"));
    env
}
