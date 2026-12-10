//! The `deskd` binaries the app carries: one per system, and a list of their SHA-256 checksums.
//!
//! The folder holds `deskd-<target>` files (`deskd-x86_64-unknown-linux-musl`, `deskd-aarch64-unknown-linux-musl`, `deskd-aarch64-apple-darwin`,
//! `deskd-x86_64-apple-darwin`) and `SHA256SUMS` (`<hex>  <file name>` per line, as `sha256sum` prints). A file that does not match its line
//! is refused before anything is sent to a host.

use desk_model::{DeskError, DeskResult, ErrorCode};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Os {
    Linux,
    MacOs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Arch {
    X86_64,
    Aarch64,
}

/// A system an agent can run on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Platform {
    pub os: Os,
    pub arch: Arch,
}

impl Platform {
    /// Reads the output of `uname -sm` (`Linux x86_64`, `Darwin arm64`, `Linux aarch64`). `None` for a system with no agent.
    pub fn from_uname(text: &str) -> Option<Platform> {
        let mut words = text.split_whitespace();
        let os = match words.next()? {
            "Linux" => Os::Linux,
            "Darwin" => Os::MacOs,
            _ => return None,
        };
        let arch = match words.next()? {
            "x86_64" | "amd64" => Arch::X86_64,
            "aarch64" | "arm64" => Arch::Aarch64,
            _ => return None,
        };
        Some(Platform { os, arch })
    }

    /// The Rust target the binary is built for (static musl on Linux).
    pub fn target(&self) -> &'static str {
        match (self.os, self.arch) {
            (Os::Linux, Arch::X86_64) => "x86_64-unknown-linux-musl",
            (Os::Linux, Arch::Aarch64) => "aarch64-unknown-linux-musl",
            (Os::MacOs, Arch::X86_64) => "x86_64-apple-darwin",
            (Os::MacOs, Arch::Aarch64) => "aarch64-apple-darwin",
        }
    }

    /// For messages: `Linux aarch64`.
    pub fn describe(&self) -> String {
        let os = match self.os {
            Os::Linux => "Linux",
            Os::MacOs => "macOS",
        };
        let arch = match self.arch {
            Arch::X86_64 => "x86_64",
            Arch::Aarch64 => "aarch64",
        };
        format!("{os} {arch}")
    }
}

/// One binary, ready to send.
#[derive(Debug, Clone)]
pub struct AgentBinary {
    pub version: String,
    pub platform: Platform,
    pub path: PathBuf,
    /// Lower-case hex SHA-256 of the file.
    pub sha256: String,
}

/// Where the app gets its binaries.
pub trait BinarySource: Send + Sync {
    /// The agent version this app goes with (what an upgrade aims at).
    fn version(&self) -> String;
    fn find(&self, platform: Platform) -> DeskResult<AgentBinary>;
}

/// Binaries in a folder (the app bundle's resources, or `target/` in a dev run).
#[derive(Debug, Clone)]
pub struct DirBinaries {
    dir: PathBuf,
    version: String,
}

impl DirBinaries {
    pub fn new(dir: impl Into<PathBuf>, version: impl Into<String>) -> Self {
        Self {
            dir: dir.into(),
            version: version.into(),
        }
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

impl BinarySource for DirBinaries {
    fn version(&self) -> String {
        self.version.clone()
    }

    fn find(&self, platform: Platform) -> DeskResult<AgentBinary> {
        let name = format!("deskd-{}", platform.target());
        let path = self.dir.join(&name);
        let missing = || {
            DeskError::new(
                ErrorCode::Unsupported,
                format!(
                    "This copy of Colima Desk has no agent for {}",
                    platform.describe()
                ),
            )
            .with_recovery("Use the host without the agent; every page still works")
        };
        let sums = std::fs::read_to_string(self.dir.join("SHA256SUMS")).map_err(|_| {
            DeskError::new(
                ErrorCode::Unsupported,
                "This copy of Colima Desk has no list of agent checksums",
            )
            .with_recovery("Install Colima Desk again")
        })?;
        let listed = sums
            .lines()
            .filter_map(|line| {
                let (hash, file) = line.split_once(char::is_whitespace)?;
                let file = file.trim().trim_start_matches('*');
                (file == name).then(|| hash.to_ascii_lowercase())
            })
            .next()
            .ok_or_else(missing)?;
        let bytes = read_binary(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                missing()
            } else {
                DeskError::new(
                    ErrorCode::CommandFailed,
                    format!("Cannot read {}: {e}", path.display()),
                )
            }
        })?;
        if sha256_hex(&bytes) != listed {
            return Err(DeskError::new(
                ErrorCode::CommandFailed,
                format!(
                    "The agent for {} in this copy of Colima Desk is damaged",
                    platform.describe()
                ),
            )
            .with_recovery("Install Colima Desk again"));
        }
        Ok(AgentBinary {
            version: self.version.clone(),
            platform,
            path,
            sha256: listed,
        })
    }
}

pub(crate) fn read_binary(path: &Path) -> std::io::Result<Vec<u8>> {
    std::fs::read(path)
}
