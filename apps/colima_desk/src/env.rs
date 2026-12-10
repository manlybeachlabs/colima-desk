// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Where things are on this computer, read once at the start. Every folder the app writes to comes from here, so a test points all of
//! them at a temporary one and the person's own home, config, runtime folder and engines are never reached.

use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppEnv {
    /// The whole environment, the way the engine tools (colima, kubectl, ssh) get it.
    pub vars: BTreeMap<String, String>,
    pub home: PathBuf,
    /// `connections.json`, `settings.json`, `state.json`, `updates.json` and the activity log live here.
    pub config_dir: PathBuf,
    /// `$XDG_RUNTIME_DIR`: the one-process socket and the SSH control sockets live under it.
    pub runtime_dir: PathBuf,
}

impl AppEnv {
    pub fn from_process() -> Result<Self, String> {
        Self::from_vars(std::env::vars().collect())
    }

    /// The config folder is `COLIMA_DESK_CONFIG_DIR`, else `$XDG_CONFIG_HOME/colima-desk`, else `~/.config/colima-desk` (the rule of
    /// `desk_core::connections::Environment`, so the app and `cdesk` agree).
    pub fn from_vars(vars: BTreeMap<String, String>) -> Result<Self, String> {
        let var = |k: &str| vars.get(k).filter(|v| !v.is_empty()).cloned();
        let home = var("HOME")
            .map(PathBuf::from)
            .ok_or("HOME is not set, so the app does not know where to keep its settings")?;
        let config_dir = if let Some(d) = var("COLIMA_DESK_CONFIG_DIR") {
            PathBuf::from(d)
        } else if let Some(x) = var("XDG_CONFIG_HOME") {
            PathBuf::from(x).join("colima-desk")
        } else {
            home.join(".config").join("colima-desk")
        };
        let runtime_dir = var("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("colima-desk-run"));
        Ok(Self {
            vars,
            home,
            config_dir,
            runtime_dir,
        })
    }

    pub fn var(&self, key: &str) -> Option<&str> {
        self.vars
            .get(key)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    /// What `desk_core::connections` reads the files of the person's home from.
    pub fn connections_environment(&self) -> desk_core::connections::Environment {
        desk_core::connections::Environment {
            config_dir: self.config_dir.clone(),
            home: self.home.clone(),
            kubeconfig_env: self.var("KUBECONFIG").map(str::to_string),
            docker_config_env: self.var("DOCKER_CONFIG").map(str::to_string),
        }
    }

    /// What local discovery reads. The system Docker socket is `DESK_SYSTEM_DOCKER_SOCKET` when set (tests and fake runs point it away
    /// from the real one), else `/var/run/docker.sock`.
    pub fn discover_env(&self) -> desk_core::discover::DiscoverEnv {
        let mut env = desk_core::discover::DiscoverEnv::from_env(&self.vars);
        if let Some(socket) = self.var("DESK_SYSTEM_DOCKER_SOCKET") {
            env.system_socket = PathBuf::from(socket);
        }
        env
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn case_wire_01_config_dir_follows_the_rule_of_the_command_line_tool() {
        let a = AppEnv::from_vars(vars(&[("HOME", "/h")])).unwrap();
        assert_eq!(a.config_dir, PathBuf::from("/h/.config/colima-desk"));
        let b = AppEnv::from_vars(vars(&[("HOME", "/h"), ("XDG_CONFIG_HOME", "/x")])).unwrap();
        assert_eq!(b.config_dir, PathBuf::from("/x/colima-desk"));
        let c = AppEnv::from_vars(vars(&[
            ("HOME", "/h"),
            ("XDG_CONFIG_HOME", "/x"),
            ("COLIMA_DESK_CONFIG_DIR", "/own"),
        ]))
        .unwrap();
        assert_eq!(c.config_dir, PathBuf::from("/own"));
    }

    #[test]
    fn case_wire_02_no_home_is_said_in_words() {
        let e = AppEnv::from_vars(vars(&[])).unwrap_err();
        assert!(e.contains("HOME is not set"));
    }

    #[test]
    fn case_wire_03_the_system_docker_socket_can_be_pointed_away() {
        let a = AppEnv::from_vars(vars(&[
            ("HOME", "/h"),
            ("DESK_SYSTEM_DOCKER_SOCKET", "/nowhere/docker.sock"),
        ]))
        .unwrap();
        assert_eq!(
            a.discover_env().system_socket,
            PathBuf::from("/nowhere/docker.sock")
        );
    }
}
