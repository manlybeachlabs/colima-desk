// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! linux::autostart: start at login.
//!
//! * Outside a sandbox: an XDG autostart entry, `$XDG_CONFIG_HOME/autostart/colima-desk.desktop` (the freedesktop Desktop Entry and
//!   Autostart specifications; GNOME, KDE, Xfce and the rest read it). Turning it off deletes the file.
//! * Inside Flatpak: the `org.freedesktop.portal.Background` portal (`RequestBackground` with `autostart`), because the sandbox may not
//!   write outside its own folders. [`Autostart::detect`] picks the way; [`Autostart::set_enabled`] does it.
//!
//! Nothing here reads or writes any other folder, and a test points `config_home` at a temporary one.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The file name (and the application id) of the entry.
pub const DESKTOP_FILE: &str = "colima-desk.desktop";

#[derive(Debug, thiserror::Error)]
pub enum AutostartError {
    #[error("Could not change Start at login: {0}")]
    Io(String),
    #[error("Could not change Start at login through the desktop portal: {0}")]
    Portal(String),
    #[error("Could not find where to keep the autostart entry: set XDG_CONFIG_HOME or HOME")]
    NoConfigHome,
}

/// How the entry is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Way {
    /// A `.desktop` file in this folder (`<config home>/autostart`).
    File { config_home: PathBuf },
    /// The Background portal on the session bus at `address` (`None`: the person's own session bus).
    Portal { address: Option<String> },
}

/// Start at login for this app.
#[derive(Clone, Debug)]
pub struct Autostart {
    way: Way,
    /// The command line, program first. Quoted for the `Exec` key when written.
    command: Vec<String>,
}

/// Whether the process runs in a Flatpak sandbox (`/.flatpak-info` exists), the one case the portal is used.
pub fn sandboxed() -> bool {
    Path::new("/.flatpak-info").exists()
}

/// `$XDG_CONFIG_HOME`, else `$HOME/.config` (the Base Directory specification; a relative value is ignored).
pub fn config_home() -> Result<PathBuf, AutostartError> {
    let var = |n: &str| {
        std::env::var_os(n)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    var("XDG_CONFIG_HOME")
        .or_else(|| var("HOME").map(|h| h.join(".config")))
        .ok_or(AutostartError::NoConfigHome)
}

impl Autostart {
    /// The way this session needs (portal when sandboxed, a file otherwise), starting `command` at login.
    pub fn detect(command: Vec<String>) -> Result<Self, AutostartError> {
        let way = if sandboxed() {
            Way::Portal { address: None }
        } else {
            Way::File {
                config_home: config_home()?,
            }
        };
        Ok(Self { way, command })
    }

    pub fn with_way(way: Way, command: Vec<String>) -> Self {
        Self { way, command }
    }

    /// The `.desktop` file this would write; `None` for the portal.
    pub fn path(&self) -> Option<PathBuf> {
        match &self.way {
            Way::File { config_home } => Some(config_home.join("autostart").join(DESKTOP_FILE)),
            Way::Portal { .. } => None,
        }
    }

    /// Whether the app starts at login now. A file that says `Hidden=true` or `X-GNOME-Autostart-enabled=false` (how a desktop's own
    /// settings turn an entry off without deleting it) counts as off. The portal has no way to ask, so the answer is `None` there.
    pub fn is_enabled(&self) -> Option<bool> {
        let path = self.path()?;
        let Ok(text) = std::fs::read_to_string(path) else {
            return Some(false);
        };
        let entry = parse_entry(&text);
        let off = |k: &str| entry.get(k).is_some_and(|v| v.eq_ignore_ascii_case("true"));
        let disabled = entry
            .get("X-GNOME-Autostart-enabled")
            .is_some_and(|v| v.eq_ignore_ascii_case("false"));
        Some(!(off("Hidden") || disabled))
    }

    /// Turns start at login on or off. On a file: writes it whole and renames it into place, or removes it (removing what is not
    /// there is not an error). Changing to what already is leaves the file as it is.
    pub fn set_enabled(&self, enabled: bool) -> Result<(), AutostartError> {
        match &self.way {
            Way::File { .. } => self.set_file(enabled),
            Way::Portal { address } => portal_request(address.as_deref(), enabled, &self.command),
        }
    }

    fn set_file(&self, enabled: bool) -> Result<(), AutostartError> {
        let path = self.path().expect("a file way has a path");
        let io = |e: std::io::Error| AutostartError::Io(format!("{}: {e}", path.display()));
        if !enabled {
            return match std::fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(io(e)),
            };
        }
        let text = desktop_entry(&self.command);
        if std::fs::read_to_string(&path).is_ok_and(|old| old == text) {
            return Ok(());
        }
        let dir = path.parent().expect("the file has a folder");
        std::fs::create_dir_all(dir).map_err(io)?;
        let tmp = dir.join(format!(".{DESKTOP_FILE}.tmp"));
        std::fs::write(&tmp, text).map_err(io)?;
        std::fs::rename(&tmp, &path).map_err(io)
    }
}

/// One argument as the Desktop Entry `Exec` key wants it: quoted with double quotes when it has a space or a reserved character,
/// with `"`, `` ` ``, `$` and `\` escaped, and `%` doubled so it is not a field code.
pub fn exec_arg(arg: &str) -> String {
    let arg = arg.replace('%', "%%");
    let reserved = " \t\n\"'\\><~|&;$*?#()`";
    if arg.is_empty() || arg.contains(|c| reserved.contains(c)) {
        let mut out = String::from("\"");
        for c in arg.chars() {
            if "\"`$\\".contains(c) {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('"');
        out
    } else {
        arg
    }
}

/// The text of the autostart entry for `command` (program first).
pub fn desktop_entry(command: &[String]) -> String {
    let exec = command
        .iter()
        .map(|a| exec_arg(a))
        .collect::<Vec<_>>()
        .join(" ");
    let mut s = String::new();
    let _ = write!(
        s,
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName=Colima Desk\nComment=Docker and Kubernetes on Colima\n\
         Exec={exec}\nIcon=colima-desk\nTerminal=false\nCategories=Development;System;\nX-GNOME-Autostart-enabled=true\n"
    );
    s
}

/// The `key=value` lines of the `[Desktop Entry]` group.
fn parse_entry(text: &str) -> HashMap<String, String> {
    let mut in_entry = false;
    let mut out = HashMap::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
        } else if in_entry {
            if let Some((k, v)) = line.split_once('=') {
                out.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    out
}

#[zbus::proxy(
    interface = "org.freedesktop.portal.Background",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop"
)]
trait Background {
    fn request_background(
        &self,
        parent_window: &str,
        options: HashMap<&str, zbus::zvariant::Value<'_>>,
    ) -> zbus::Result<zbus::zvariant::OwnedObjectPath>;
}

/// `RequestBackground(autostart)`. The portal answers on a Request object a moment later; the call is accepted when the portal takes
/// it, and a refusal by the person shows as the portal's own dialog, not as an error here.
fn portal_request(
    address: Option<&str>,
    enabled: bool,
    command: &[String],
) -> Result<(), AutostartError> {
    use zbus::zvariant::Value;
    let err = |e: zbus::Error| AutostartError::Portal(e.to_string());
    futures_lite::future::block_on(async {
        let connection = match address {
            Some(a) => zbus::connection::Builder::address(a)
                .map_err(err)?
                .build()
                .await
                .map_err(err)?,
            None => zbus::Connection::session().await.map_err(err)?,
        };
        let proxy = BackgroundProxy::new(&connection).await.map_err(err)?;
        let mut options: HashMap<&str, Value<'_>> = HashMap::new();
        options.insert("autostart", Value::from(enabled));
        options.insert("background", Value::from(true));
        options.insert(
            "commandline",
            Value::from(command.iter().map(String::as_str).collect::<Vec<_>>()),
        );
        options.insert("reason", Value::from("Start Colima Desk when you log in"));
        proxy.request_background("", options).await.map_err(err)?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_quotes_what_the_spec_says() {
        assert_eq!(exec_arg("/usr/bin/colima-desk"), "/usr/bin/colima-desk");
        assert_eq!(exec_arg("/opt/My App/desk"), "\"/opt/My App/desk\"");
        assert_eq!(exec_arg("50%"), "50%%");
        assert_eq!(exec_arg("a$b"), "\"a\\$b\"");
        assert_eq!(exec_arg(""), "\"\"");
    }

    #[test]
    fn the_entry_is_a_valid_desktop_file() {
        let t = desktop_entry(&["/usr/bin/colima-desk".into(), "--background".into()]);
        let e = parse_entry(&t);
        assert_eq!(e["Type"], "Application");
        assert_eq!(e["Exec"], "/usr/bin/colima-desk --background");
        assert_eq!(e["Name"], "Colima Desk");
    }
}
