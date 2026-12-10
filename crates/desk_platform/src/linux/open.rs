// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! linux::open: open a link or a file with the desktop's own program.
//!
//! * Outside a sandbox: `xdg-open <target>` (the xdg-utils way: GNOME, KDE and the rest choose the program).
//! * Inside Flatpak: the `org.freedesktop.portal.OpenURI` portal.
//!
//! A link must be `http` or `https` (the only kinds the app shows); a file must be an absolute path that exists. The target is one
//! argument to a program, never a shell line, and a target that starts with `-` is refused so it cannot be read as an option.

use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum OpenError {
    #[error("Only http and https links can be opened, not \"{0}\"")]
    NotALink(String),
    #[error("\"{0}\" is not a file or folder that exists")]
    NoSuchPath(String),
    #[error("Could not open it: xdg-open is not installed (install xdg-utils)")]
    NoXdgOpen,
    #[error("Could not open it: {0}")]
    Failed(String),
}

/// How a target is opened.
#[derive(Clone, Debug)]
pub enum Opener {
    /// Run this program (`xdg-open`, or a stand-in in a test).
    Program(String),
    /// The OpenURI portal on the session bus at `address` (`None`: the person's own).
    Portal { address: Option<String> },
}

impl Opener {
    /// The portal in a Flatpak sandbox, `xdg-open` otherwise.
    pub fn detect() -> Self {
        if super::autostart::sandboxed() {
            Opener::Portal { address: None }
        } else {
            Opener::Program("xdg-open".into())
        }
    }

    /// Opens an `http` or `https` link.
    pub fn open_url(&self, url: &str) -> Result<(), OpenError> {
        let lower = url.to_ascii_lowercase();
        let ok = (lower.starts_with("http://") || lower.starts_with("https://"))
            && !url.contains(|c: char| c.is_control() || c == ' ');
        if !ok {
            return Err(OpenError::NotALink(truncate(url)));
        }
        self.open_target(url)
    }

    /// Opens a file or folder with the program the desktop chooses for it.
    pub fn open_path(&self, path: &Path) -> Result<(), OpenError> {
        if !path.is_absolute() || !path.exists() {
            return Err(OpenError::NoSuchPath(path.display().to_string()));
        }
        match self {
            Opener::Program(_) => self.open_target(&path.to_string_lossy()),
            Opener::Portal { .. } => self.open_target(&format!("file://{}", encode_path(path))),
        }
    }

    fn open_target(&self, target: &str) -> Result<(), OpenError> {
        if target.starts_with('-') {
            return Err(OpenError::NotALink(truncate(target)));
        }
        match self {
            Opener::Program(program) => {
                let status = Command::new(program)
                    .arg(target)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map_err(|e| match e.kind() {
                        std::io::ErrorKind::NotFound => OpenError::NoXdgOpen,
                        _ => OpenError::Failed(e.to_string()),
                    })?;
                if status.success() {
                    Ok(())
                } else {
                    Err(OpenError::Failed(format!(
                        "{program} could not find a program for it ({status})"
                    )))
                }
            }
            Opener::Portal { address } => portal_open(address.as_deref(), target),
        }
    }
}

fn truncate(s: &str) -> String {
    s.chars().take(60).collect()
}

/// A path as the path part of a `file://` URI: percent-encoded except the unreserved characters and `/`.
fn encode_path(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::new();
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[zbus::proxy(
    interface = "org.freedesktop.portal.OpenURI",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop"
)]
trait OpenUri {
    #[zbus(name = "OpenURI")]
    fn open_uri(
        &self,
        parent_window: &str,
        uri: &str,
        options: HashMap<&str, zbus::zvariant::Value<'_>>,
    ) -> zbus::Result<zbus::zvariant::OwnedObjectPath>;
}

fn portal_open(address: Option<&str>, uri: &str) -> Result<(), OpenError> {
    let err = |e: zbus::Error| OpenError::Failed(e.to_string());
    futures_lite::future::block_on(async {
        let connection = match address {
            Some(a) => zbus::connection::Builder::address(a)
                .map_err(err)?
                .build()
                .await
                .map_err(err)?,
            None => zbus::Connection::session().await.map_err(err)?,
        };
        OpenUriProxy::new(&connection)
            .await
            .map_err(err)?
            .open_uri("", uri, HashMap::new())
            .await
            .map_err(err)?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_links_are_opened() {
        let o = Opener::Program("/nonexistent".into());
        assert!(matches!(
            o.open_url("file:///etc/passwd"),
            Err(OpenError::NotALink(_))
        ));
        assert!(matches!(o.open_url("--help"), Err(OpenError::NotALink(_))));
        assert!(matches!(
            o.open_url("https://a b"),
            Err(OpenError::NotALink(_))
        ));
        // A good link reaches the program (which here does not exist).
        assert_eq!(
            o.open_url("https://github.com/abiosoft/colima"),
            Err(OpenError::NoXdgOpen)
        );
    }

    #[test]
    fn a_path_is_encoded_for_a_file_uri() {
        assert_eq!(encode_path(Path::new("/tmp/a b/é")), "/tmp/a%20b/%C3%A9");
    }
}
