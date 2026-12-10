// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The engine's own objects: what a Docker daemon keeps (not the app's `desk_model` types; those only seed it).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Time = DateTime<Utc>;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LogLine {
    pub date: Time,
    /// 1 stdout, 2 stderr.
    pub stream: u8,
    pub text: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Port {
    pub private_port: u32,
    pub public_port: Option<u32>,
    pub kind: String,
    pub host_ip: String,
}

impl Port {
    pub fn tcp(private_port: u32, public_port: Option<u32>) -> Port {
        Port {
            private_port,
            public_port,
            kind: "tcp".into(),
            host_ip: "0.0.0.0".into(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Mount {
    /// `volume` or `bind`.
    pub kind: String,
    pub name: Option<String>,
    pub source: String,
    pub destination: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Cont {
    pub id: String,
    pub name: String,
    pub image: String,
    pub image_id: String,
    pub cmd: Vec<String>,
    pub created: Time,
    /// created running paused exited
    pub state: String,
    pub exit_code: i64,
    pub started_at: Option<Time>,
    pub finished_at: Option<Time>,
    pub labels: BTreeMap<String, String>,
    pub env: Vec<String>,
    pub tty: bool,
    pub ports: Vec<Port>,
    pub networks: Vec<String>,
    pub mounts: Vec<Mount>,
    pub logs: Vec<LogLine>,
    pub restart_count: u32,
    /// healthy | unhealthy | starting; none when the image has no health check.
    pub health: Option<String>,
    pub ip: String,
    pub cpu_seed: i64,
    pub mem_limit: i64,
    pub size_rw: i64,
    pub entrypoint: Option<Vec<String>>,
    pub working_dir: Option<String>,
    /// no | always | unless-stopped | on-failure
    pub restart_policy: Option<String>,
    pub auto_remove: bool,
    pub privileged: bool,
    pub platform: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Image {
    pub id: String,
    pub tags: Vec<String>,
    pub digests: Vec<String>,
    pub created: Time,
    pub size: i64,
    pub labels: BTreeMap<String, String>,
    /// `amd64` or `arm64`; none: the machine's own.
    pub arch: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Volume {
    pub name: String,
    pub created: Time,
    pub labels: BTreeMap<String, String>,
    pub size: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Network {
    pub id: String,
    pub name: String,
    pub driver: String,
    pub created: Time,
    pub subnet: String,
    pub gateway: String,
    pub labels: BTreeMap<String, String>,
    pub predefined: bool,
    pub ipv6: bool,
}

#[derive(Clone, Debug)]
pub struct Event {
    pub kind: String,
    pub action: String,
    pub id: String,
    pub from: Option<String>,
    pub attributes: BTreeMap<String, String>,
    pub time: Time,
}

#[derive(Clone, Debug)]
pub struct Exec {
    pub id: String,
    pub container_id: String,
    pub cmd: Vec<String>,
    pub tty: bool,
    pub running: bool,
    pub exit_code: Option<i64>,
    pub width: u32,
    pub height: u32,
}

/// What the engine keeps on disk (`--state`): its objects and the files of its volumes.
#[derive(Default, Serialize, Deserialize)]
pub struct Saved {
    pub containers: Vec<Cont>,
    pub images: Vec<Image>,
    pub volumes: Vec<Volume>,
    pub networks: Vec<Network>,
    #[serde(default)]
    pub volume_files: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
}

/// The machine this engine runs in.
#[derive(Clone, Debug)]
pub struct Machine {
    pub profile: String,
    pub cpus: i64,
    pub memory: i64,
    /// `aarch64` or `x86_64`.
    pub arch: String,
}

impl Machine {
    /// The architecture in Docker's words.
    pub fn docker_arch(&self) -> &'static str {
        if self.arch == "x86_64" {
            "amd64"
        } else {
            "arm64"
        }
    }
}
