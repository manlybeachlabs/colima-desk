// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Fixed states for the named pictures (`--state`): the Swift `MonitorFixtures`.

use desk_model::{MachineStatus, TargetId};
use desk_state::monitor::{
    container_row_id, machine_row_id, Column, ContainerRow, Figures, Frequency, HistoryPoint,
    MonitorState, Phase, Sort, StopTarget, TargetRow,
};
use desk_state::Shared;

pub const STATES: &[&str] = &[
    "list",
    "selected",
    "folded",
    "sorted",
    "paused",
    "many-rows",
    "long-names",
    "stop-dialog",
    "stopped-toast",
    "frequency-menu",
    "loading",
    "error",
    "empty",
    "all-stopped",
    "engine-off.stopped",
    "engine-off.stopped-other",
    "engine-off.starting",
    "engine-off.none",
    "engine-off.no-colima",
    "engine-off.failed",
];

const MB: i64 = 1 << 20;

fn fig(cpu: f64, mem_mb: i64, limit_mb: i64, net: f64, disk: f64) -> Figures {
    Figures {
        cpu,
        memory_bytes: mem_mb * MB,
        memory_limit_bytes: limit_mb * MB,
        network_bytes_per_second: net,
        disk_bytes_per_second: disk,
    }
}

fn container(machine: &str, i: usize, name: &str) -> ContainerRow {
    let k = (i + 1) as f64;
    let _ = machine;
    ContainerRow {
        id: format!("{:012x}", 0xa1b2c3d4e5f0u64 + i as u64 * 977),
        name: name.into(),
        figures: fig(
            (k * 3.7) % 41.0,
            40 + (i as i64 * 83) % 600,
            2048,
            (k * 41_000.0) % 900_000.0,
            (k * 13_000.0) % 300_000.0,
        ),
    }
}

fn target(name: &str, status: MachineStatus, containers: Vec<ContainerRow>) -> TargetRow {
    let running = status == MachineStatus::Running;
    TargetRow {
        id: TargetId::colima(name),
        name: name.into(),
        is_colima: true,
        status,
        cpus: 4,
        figures: running.then(|| {
            let net: f64 = containers
                .iter()
                .map(|c| c.figures.network_bytes_per_second)
                .sum();
            let disk: f64 = containers
                .iter()
                .map(|c| c.figures.disk_bytes_per_second)
                .sum();
            fig(23.4, 1830, 4096, net, disk)
        }),
        containers: if running { containers } else { vec![] },
    }
}

const NAMES: [&str; 8] = [
    "web", "db", "cache", "queue", "worker", "proxy", "mailhog", "search",
];

fn busy() -> Vec<TargetRow> {
    let default: Vec<ContainerRow> = NAMES
        .iter()
        .enumerate()
        .map(|(i, n)| container("default", i, n))
        .collect();
    let work: Vec<ContainerRow> = ["api", "frontend", "postgres"]
        .iter()
        .enumerate()
        .map(|(i, n)| container("work", i + 10, n))
        .collect();
    vec![
        target("default", MachineStatus::Running, default),
        target("work", MachineStatus::Running, work),
        target("staging", MachineStatus::Stopped, vec![]),
    ]
}

fn history() -> Vec<HistoryPoint> {
    (0..120)
        .map(|i| {
            let t = i as f64;
            HistoryPoint {
                at: t,
                cpu: (28.0 + 14.0 * (t / 17.0).sin() + 6.0 * (t / 3.1).sin()).clamp(0.0, 100.0),
                memory_bytes: ((1500.0 + 120.0 * (t / 40.0).sin() + t * 0.8) * 1_048_576.0) as i64,
                network: (0.4 + 0.3 * (t / 9.0).sin().abs() + if (i % 23) < 4 { 1.5 } else { 0.0 })
                    * 1e6,
                disk: (0.2 + 0.15 * (t / 7.0).cos().abs()) * 1e6,
            }
        })
        .collect()
}

pub fn named(name: &str) -> Option<MonitorState> {
    let mut s = MonitorState::new(Shared::new(None));
    s.phase = Phase::Loaded;
    s.targets = busy();
    s.history = history();
    let default = TargetId::colima("default");
    match name {
        "list" => {}
        "selected" => {
            s.selection = Some(container_row_id(
                &default,
                &s.targets[0].containers[1].id.clone(),
            ))
        }
        "folded" => {
            s.folded.insert(default);
        }
        "sorted" => {
            s.sort = Some(Sort {
                column: Column::Cpu,
                ascending: false,
            })
        }
        "paused" => s.paused = true,
        "many-rows" => {
            s.targets[0].containers = (0..200)
                .map(|i| container("default", i, &format!("service-{i:03}")))
                .collect();
        }
        "long-names" => {
            s.targets[0].name = "client-project-with-a-very-long-machine-name-in-the-list".into();
            s.targets[0].containers = (0..6)
                .map(|i| container("default", i, &format!("registry.example.com/team/a-very-long-container-name-for-the-monitor-{i}")))
                .collect();
        }
        "stop-dialog" => {
            s.selection = Some(machine_row_id(&default));
            s.pending_stop = Some(StopTarget::Machine {
                target: default,
                name: "default".into(),
            });
        }
        "stopped-toast" => s.toast = Some("Stopped web".into()),
        "frequency-menu" => s.frequency = Frequency::EveryTwoSeconds,
        "loading" => {
            s.phase = Phase::Loading;
            s.targets = vec![];
        }
        "error" => {
            s.phase = Phase::Failed(
                desk_model::DeskError::new(
                    desk_model::ErrorCode::CommandFailed,
                    "Colima did not answer",
                )
                .with_recovery("Run colima list in Terminal"),
            );
            s.targets = vec![];
        }
        "empty" => s.targets = vec![],
        "all-stopped" => {
            s.targets = vec![
                target("default", MachineStatus::Stopped, vec![]),
                target("work", MachineStatus::Stopped, vec![]),
            ];
            s.history = vec![];
        }
        "engine-off.stopped" | "engine-off.stopped-other" => {
            s.targets = vec![target("default", MachineStatus::Stopped, vec![])];
            s.history = vec![];
        }
        "engine-off.starting" => {
            s.targets = vec![target("default", MachineStatus::Starting, vec![])];
            s.history = vec![];
        }
        "engine-off.failed" => {
            s.targets = vec![target("default", MachineStatus::Error, vec![])];
            s.history = vec![];
        }
        "engine-off.none" => {
            s.targets = vec![];
            s.history = vec![];
        }
        "engine-off.no-colima" => {
            s.targets = vec![];
            s.colima_installed = false;
            s.history = vec![];
        }
        _ => return None,
    }
    Some(s)
}

/// The "other running" machine of the stopped-other picture.
pub fn other_running(name: &str) -> Option<&'static str> {
    (name == "engine-off.stopped-other").then_some("work")
}
