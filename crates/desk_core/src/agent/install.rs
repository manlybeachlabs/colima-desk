//! Install, upgrade and remove `deskd` on a host over SSH (AGT-005). Spec: `docs/spec-agent-install.md`.
//!
//! No root, no service, no port: the binary goes to `~/.local/share/colima-desk/deskd-<version>` and `~/.local/bin/deskd` links to it.

use super::binaries::{sha256_hex, AgentBinary, BinarySource, Platform};
use super::remote::Remote;
use desk_model::{DeskError, DeskResult, ErrorCode};
use std::sync::Arc;
use std::time::Duration;

/// Where the binaries live on the host, relative to its home (`$HOME` is expanded by the remote shell).
pub const DIR: &str = "$HOME/.local/share/colima-desk";
/// What `ssh host ~/.local/bin/deskd serve --stdio` runs.
pub const LINK: &str = "$HOME/.local/bin/deskd";
/// Room kept free on top of the binary itself.
const SLACK_BYTES: u64 = 8 * 1024 * 1024;

const SHORT: Duration = Duration::from_secs(60);
const UPLOAD: Duration = Duration::from_secs(600);

/// What is on a host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledAgent {
    pub version: String,
    pub protocol: Option<u32>,
    /// The file name in the folder (`deskd-0.3.0`).
    pub file: String,
    /// Whether `~/.local/bin/deskd` points at it.
    pub linked: bool,
}

/// The state of the agent on a host, for the host's page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentStatus {
    /// `None` when the system has no agent (the raw `uname` text is in `system`).
    pub platform: Option<Platform>,
    pub system: String,
    pub installed: Option<InstalledAgent>,
    /// Files of the agent that cannot run (a part copied from another system, a damaged file).
    pub broken: Vec<String>,
    /// The version this app goes with.
    pub app_version: String,
}

impl AgentStatus {
    /// An agent is there and is not the app's version.
    pub fn upgrade_due(&self) -> bool {
        self.installed
            .as_ref()
            .is_some_and(|a| a.version != self.app_version)
    }

    /// An agent of the app's version is there and linked.
    pub fn up_to_date(&self) -> bool {
        self.installed
            .as_ref()
            .is_some_and(|a| a.version == self.app_version && a.linked)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallOutcome {
    Installed { version: String },
    Upgraded { from: String, to: String },
    UpToDate { version: String },
}

/// The steps the host's page shows while it works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallStep {
    Detecting,
    Checking,
    Copying,
    Verifying,
    Finishing,
}

impl InstallStep {
    pub fn label(&self) -> &'static str {
        match self {
            InstallStep::Detecting => "Looking at the host",
            InstallStep::Checking => "Checking there is room",
            InstallStep::Copying => "Copying the agent",
            InstallStep::Verifying => "Checking the copy",
            InstallStep::Finishing => "Finishing",
        }
    }
}

pub struct Installer {
    remote: Arc<dyn Remote>,
    binaries: Arc<dyn BinarySource>,
}

impl Installer {
    pub fn new(remote: Arc<dyn Remote>, binaries: Arc<dyn BinarySource>) -> Self {
        Self { remote, binaries }
    }

    fn host(&self) -> String {
        self.remote.describe()
    }

    async fn script(&self, script: &str) -> DeskResult<super::remote::Output> {
        self.remote
            .run("sh -s", script.as_bytes().to_vec(), SHORT)
            .await
    }

    /// What the host has: its system and the agent installed, if any.
    pub async fn status(&self) -> DeskResult<AgentStatus> {
        let out = self.script(STATUS_SCRIPT).await?;
        if !out.success() {
            return Err(command_failed(&self.host(), &out.stderr));
        }
        Ok(parse_status(&out.text(), self.binaries.version()))
    }

    /// Installs the agent, or replaces one of another version. Nothing is copied when the version on the host is the app's.
    pub async fn install(&self, progress: &dyn Fn(InstallStep)) -> DeskResult<InstallOutcome> {
        let host = self.host();
        progress(InstallStep::Detecting);
        let status = self.status().await?;
        let platform = status
            .platform
            .ok_or_else(|| unknown_system(&status.system))?;
        if status.up_to_date() {
            return Ok(InstallOutcome::UpToDate {
                version: status.app_version,
            });
        }
        let binary = self.binaries.find(platform)?;
        let bytes = super::binaries::read_binary(&binary.path).map_err(|e| {
            DeskError::new(
                ErrorCode::CommandFailed,
                format!("Cannot read {}: {e}", binary.path.display()),
            )
        })?;
        // The file was checked when it was found; check what is about to be sent, so a file that changed in between is not copied.
        if sha256_hex(&bytes) != binary.sha256 {
            return Err(DeskError::new(
                ErrorCode::CommandFailed,
                "The agent in this copy of Colima Desk changed while it was being read",
            )
            .with_recovery("Try again"));
        }
        let version = check_version(&binary.version)?;

        progress(InstallStep::Checking);
        self.preflight(&host, bytes.len() as u64).await?;

        progress(InstallStep::Copying);
        let part = format!("{DIR}/.deskd-{version}.part");
        let copied = self
            .remote
            .run(&format!("cat > \"{part}\""), bytes, UPLOAD)
            .await?;
        if !copied.success() {
            self.discard(&part).await;
            return Err(if is_no_space(&copied.stderr) {
                no_space(&host, None, None)
            } else {
                command_failed(&host, &copied.stderr)
            });
        }

        progress(InstallStep::Verifying);
        self.verify(&host, &part, &binary).await?;

        progress(InstallStep::Finishing);
        self.finish(&host, &version, &part).await?;
        Ok(match status.installed {
            Some(old) => InstallOutcome::Upgraded {
                from: old.version,
                to: version,
            },
            None => InstallOutcome::Installed { version },
        })
    }

    /// Removes the agent: the binaries, the link, the folder when empty. Removing what is not there is fine.
    pub async fn remove(&self) -> DeskResult<()> {
        let out = self.script(REMOVE_SCRIPT).await?;
        if out.success() {
            Ok(())
        } else {
            Err(command_failed(&self.host(), &out.stderr))
        }
    }

    async fn preflight(&self, host: &str, size: u64) -> DeskResult<()> {
        let out = self.script(PREFLIGHT_SCRIPT).await?;
        let text = out.text();
        let line = |key: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(key).map(str::to_string))
        };
        if line("E:mkdir").is_some() || line("E:write:").is_some() {
            return Err(DeskError::new(
                ErrorCode::PermissionDenied,
                format!("Colima Desk cannot write in the home folder of {host}"),
            )
            .with_recovery(
                "Check that the user can write in ~/.local, then try again; or use the host without the agent",
            ));
        }
        let needed = size + SLACK_BYTES;
        if let Some(free_kb) = line("free:").and_then(|f| f.trim().parse::<u64>().ok()) {
            if free_kb * 1024 < needed {
                let _ = self.script(CLEANUP_DIR_SCRIPT).await;
                return Err(no_space(host, Some(needed), Some(free_kb * 1024)));
            }
        }
        if line("exec:no").is_some() {
            let _ = self.script(CLEANUP_DIR_SCRIPT).await;
            return Err(DeskError::new(
                ErrorCode::PermissionDenied,
                format!("Programs cannot run from the home folder of {host}"),
            )
            .with_recovery(
                "The folder is mounted without permission to run programs. Ask the host's administrator, or use the host without the agent",
            ));
        }
        Ok(())
    }

    async fn verify(&self, host: &str, part: &str, binary: &AgentBinary) -> DeskResult<()> {
        // A script on standard input, so the user's login shell (fish, csh) never parses it.
        let script = format!(
            "(sha256sum \"{part}\" 2>/dev/null || shasum -a 256 \"{part}\" 2>/dev/null) | awk '{{print $1}}'\n"
        );
        let out = self.script(&script).await?;
        let got = out.text().trim().to_ascii_lowercase();
        if got.is_empty() {
            self.discard(part).await;
            return Err(DeskError::new(
                ErrorCode::CommandFailed,
                format!("{host} cannot check the agent (it has no sha256sum or shasum)"),
            )
            .with_recovery("Install coreutils on the host, or use the host without the agent"));
        }
        if got != binary.sha256 {
            self.discard(part).await;
            return Err(DeskError::new(
                ErrorCode::CommandFailed,
                format!("The agent arrived damaged on {host}"),
            )
            .with_recovery("Try again; if it happens twice, check the connection"));
        }
        Ok(())
    }

    async fn finish(&self, host: &str, version: &str, part: &str) -> DeskResult<()> {
        let out = self.script(&finish_script(version)).await?;
        let text = out.text();
        if let Some(why) = text.lines().find_map(|l| l.strip_prefix("E:run:")) {
            return Err(DeskError::new(
                ErrorCode::CommandFailed,
                format!("The agent does not run on {host}: {}", why.trim()),
            )
            .with_recovery("Use the host without the agent; every page still works"));
        }
        if text.lines().any(|l| l.starts_with("E:link")) {
            self.discard(part).await;
            return Err(DeskError::new(
                ErrorCode::CommandFailed,
                format!("~/.local/bin/deskd on {host} is a file Colima Desk did not put there"),
            )
            .with_recovery("Move or delete that file on the host, then try again"));
        }
        let reported = text
            .lines()
            .find_map(|l| l.strip_prefix("version:"))
            .and_then(parse_version_line);
        match reported {
            Some((v, _)) if v == version => Ok(()),
            _ if !out.success() => Err(command_failed(host, &out.stderr)),
            other => Err(DeskError::new(
                ErrorCode::CommandFailed,
                format!(
                    "The agent on {host} says it is version {}, not {version}",
                    other.map_or("unknown".into(), |(v, _)| v)
                ),
            )),
        }
    }

    async fn discard(&self, part: &str) {
        let _ = self
            .remote
            .run(&format!("rm -f \"{part}\""), Vec::new(), SHORT)
            .await;
    }
}

/// Only characters that are safe inside a shell word reach the host.
fn check_version(version: &str) -> DeskResult<String> {
    if !version.is_empty()
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
    {
        Ok(version.to_string())
    } else {
        Err(DeskError::new(
            ErrorCode::InvalidInput,
            format!("\"{version}\" is not an agent version"),
        ))
    }
}

fn unknown_system(system: &str) -> DeskError {
    let system = system.trim();
    DeskError::new(
        ErrorCode::Unsupported,
        format!(
            "Colima Desk has no agent for {} yet",
            if system.is_empty() {
                "this system"
            } else {
                system
            }
        ),
    )
    .with_recovery("Use the host without the agent; every page still works")
}

fn megabytes(bytes: u64) -> u64 {
    bytes.div_ceil(1024 * 1024)
}

fn no_space(host: &str, needed: Option<u64>, free: Option<u64>) -> DeskError {
    let message = match (needed, free) {
        (Some(n), Some(f)) => format!(
            "{host} has no room for the agent: it needs {} MB and {} MB are free",
            megabytes(n),
            f / (1024 * 1024)
        ),
        _ => format!("{host} ran out of room while the agent was copied"),
    };
    DeskError::new(ErrorCode::CommandFailed, message)
        .with_recovery("Free some space in the home folder of the user on the host, then try again")
}

fn is_no_space(stderr: &str) -> bool {
    let s = stderr.to_lowercase();
    s.contains("no space left") || s.contains("disk quota exceeded")
}

fn command_failed(host: &str, stderr: &str) -> DeskError {
    let detail = stderr
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("it gave no reason");
    DeskError::new(
        ErrorCode::CommandFailed,
        format!("The install on {host} failed: {detail}"),
    )
    .with_recovery("Try again, or use the host without the agent")
}

/// `deskd 0.3.0 protocol 1`.
pub(crate) fn parse_version_line(text: &str) -> Option<(String, Option<u32>)> {
    let mut words = text.split_whitespace();
    if words.next()? != "deskd" {
        return None;
    }
    let version = words.next()?.to_string();
    let protocol = match (words.next(), words.next()) {
        (Some("protocol"), Some(n)) => n.parse().ok(),
        _ => None,
    };
    Some((version, protocol))
}

fn parse_status(text: &str, app_version: String) -> AgentStatus {
    let mut system = String::new();
    let mut working: Vec<InstalledAgent> = Vec::new();
    let mut broken = Vec::new();
    let mut link: Option<String> = None;
    for line in text.lines() {
        if let Some(s) = line.strip_prefix("system:") {
            system = s.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("version:") {
            if let Some((file, said)) = rest.split_once(':') {
                if let Some((version, protocol)) = parse_version_line(said) {
                    working.push(InstalledAgent {
                        version,
                        protocol,
                        file: file.to_string(),
                        linked: false,
                    });
                } else {
                    broken.push(file.to_string());
                }
            }
        } else if let Some(file) = line.strip_prefix("broken:") {
            broken.push(file.to_string());
        } else if let Some(target) = line.strip_prefix("link:") {
            link = target.rsplit('/').next().map(str::to_string);
        }
    }
    for agent in &mut working {
        agent.linked = link.as_deref() == Some(agent.file.as_str());
    }
    // The linked one is the installed one; else the one that is the app's version; else the first.
    let installed = working
        .iter()
        .find(|a| a.linked)
        .or_else(|| working.iter().find(|a| a.version == app_version))
        .or(working.first())
        .cloned();
    AgentStatus {
        platform: Platform::from_uname(&system),
        system,
        installed,
        broken,
        app_version,
    }
}

const STATUS_SCRIPT: &str = r#"d="$HOME/.local/share/colima-desk"
echo "system:$(uname -sm)"
for f in "$d"/deskd-*; do
  [ -f "$f" ] || continue
  n="${f##*/}"
  if v=$("$f" --version 2>&1); then echo "version:$n:$(echo "$v" | head -n 1)"; else echo "broken:$n"; fi
done
if [ -L "$HOME/.local/bin/deskd" ]; then echo "link:$(readlink "$HOME/.local/bin/deskd")"; fi
exit 0
"#;

const PREFLIGHT_SCRIPT: &str = r#"d="$HOME/.local/share/colima-desk"
mkdir -p "$d" 2>/dev/null || { echo "E:mkdir"; exit 0; }
echo "free:$(df -Pk "$d" 2>/dev/null | awk 'NR==2 {print $4}')"
t="$d/.probe-$$"
if printf '#!/bin/sh\nexit 0\n' > "$t" 2>/dev/null && chmod 755 "$t" 2>/dev/null; then
  if "$t" 2>/dev/null; then echo "exec:ok"; else echo "exec:no"; fi
else
  echo "E:write:"
fi
rm -f "$t"
exit 0
"#;

/// Removes the folder (and its parent, `~/.local/share`, only if it is empty too) after a check that left it empty.
const CLEANUP_DIR_SCRIPT: &str = r#"rmdir "$HOME/.local/share/colima-desk" 2>/dev/null
exit 0
"#;

const REMOVE_SCRIPT: &str = r#"d="$HOME/.local/share/colima-desk"
rm -f "$d"/deskd-* "$d"/.deskd-*.part "$d"/.probe-*
l="$HOME/.local/bin/deskd"
if [ -L "$l" ]; then
  case "$(readlink "$l")" in
    *colima-desk/deskd-*) rm -f "$l" ;;
  esac
fi
rmdir "$d" 2>/dev/null
exit 0
"#;

fn finish_script(version: &str) -> String {
    format!(
        r#"d="$HOME/.local/share/colima-desk"
part="$d/.deskd-{version}.part"
f="$d/deskd-{version}"
l="$HOME/.local/bin/deskd"
if [ -e "$l" ] && [ ! -L "$l" ]; then rm -f "$part"; echo "E:link"; exit 0; fi
chmod 755 "$part"
if ! out=$("$part" --version 2>&1); then
  rm -f "$part"
  echo "E:run:$(echo "$out" | head -n 1)"
  exit 0
fi
mv -f "$part" "$f" || exit 1
mkdir -p "$HOME/.local/bin" || exit 1
ln -sfn "../share/colima-desk/deskd-{version}" "$l" || exit 1
for o in "$d"/deskd-*; do [ "$o" = "$f" ] || rm -f "$o"; done
echo "version:$(echo "$out" | head -n 1)"
exit 0
"#
    )
}
