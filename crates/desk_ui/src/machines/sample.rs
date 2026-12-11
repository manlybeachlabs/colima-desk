// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The named states of the page (`--state`): each one is the page in a state a person can reach, made up once the world's list has
//! loaded. A picture shows the same surface as the Swift `machines.<name>` or `machines-sheet.<name>` (same machines as
//! `MachinesSamples` in `Sources/FeatureMachines/Surfaces.swift`). A made-up state is frozen: nothing a client says changes it.

use super::page::MachinesView;
use desk_model::*;
use desk_state::machines::*;
use desk_state::{Deps, JobKind, Jobs, JobsAction, PresentationAction, Presents};
use gpui::Context;

pub const STATES: &[&str] = &[
    // The page.
    "list",
    "list-selected-stopped",
    "loading",
    "error",
    "empty",
    "not-installed",
    "progress",
    "restarting-kubernetes",
    "row-error",
    "placeholder-row",
    "creating-download",
    "creating-vm",
    "creating-failed",
    "creating-done-edge",
    "delete-dialog",
    "kubernetes-notice",
    "info-no-address",
    "logs",
    "stats",
    "stats-small-memory",
    "stats-stopped",
    "terminal",
    "terminal-ended",
    "terminal-stopped",
    "use-for-docker",
    "use-for-docker-orbstack",
    "many-rows-long-name",
    // The sheet.
    "new-empty",
    "new-filled",
    "new-advanced",
    "new-name-bad",
    "new-name-taken",
    "new-qemu",
    "new-rosetta",
    "new-long-names",
    "new-first-machine",
    "new-loading",
    "new-host-error",
    // The sheet is gone and the work shows in the list: running (the machine's own row and steps), failed (a row of its own with
    // Retry and Edit…), done, and the questions about a create over the list.
    "create-job-running",
    "create-job-download",
    "create-job-failed",
    "create-job-done",
    "create-cancel-confirm",
    "create-retry-confirm",
    "new-engine-krunkit",
    "new-engine-vz",
    "edit-unchanged",
    "edit-changed",
    "edit-kubernetes-notice",
    "edit-engine",
    // The install page (spec install-colima): over a world without Colima.
    "install-plan",
    "install-run",
    "install-fail",
    "install-done",
];

const G: i64 = 1 << 30;

fn machine(name: &str, status: MachineStatus, cpus: u32, mem: i64, disk: i64) -> Machine {
    let mut m = Machine::new(name, status);
    m.cpus = cpus;
    m.memory_bytes = mem * G;
    m.disk_bytes = disk * G;
    m
}

/// `MachinesSamples.mixed`: default running (Krunkit), work stopped (containerd), cluster running (Kubernetes), staging starting, legacy in error.
fn mixed() -> Vec<Machine> {
    let mut default = machine("default", MachineStatus::Running, 4, 8, 100);
    default.vm_type = VmType::Krunkit;
    default.docker_socket = Some("~/.colima/default/docker.sock".into());
    default.address = Some("192.168.106.2".into());
    let mut work = machine("work", MachineStatus::Stopped, 2, 4, 60);
    work.runtime = ContainerRuntime::Containerd;
    let mut cluster = machine("cluster", MachineStatus::Running, 6, 12, 120);
    cluster.kubernetes = true;
    cluster.docker_socket = Some("~/.colima/cluster/docker.sock".into());
    let staging = machine("staging", MachineStatus::Starting, 2, 4, 60);
    let mut legacy = machine("legacy", MachineStatus::Error, 2, 2, 40);
    legacy.arch = "x86_64".into();
    legacy.vm_type = VmType::Qemu;
    legacy.mount_type = MountType::Sshfs;
    vec![default, work, cluster, staging, legacy]
}

fn op(kind: OperationKind, name: &str) -> DeskOperation {
    DeskOperation {
        id: format!("op-{name}"),
        kind,
        target: TargetId::colima(name),
        subject: None,
        progress: vec![],
        fraction: None,
        state: OperationState::Running,
        error: None,
        started: Timestamp::default(),
        steps: vec![],
        downloaded_bytes: None,
        purpose: None,
    }
}

fn steps(list: &[(MachineStep, StepStatus)]) -> Vec<OperationStep> {
    list.iter()
        .map(|(s, st)| OperationStep {
            step: *s,
            status: *st,
            started: None,
            finished: None,
        })
        .collect()
}

pub fn host() -> HostResources {
    HostResources {
        cpu_count: 10,
        memory_bytes: 32 * G,
        disk_free_bytes: 412 * G,
    }
}

fn config_of(m: &Machine) -> MachineConfig {
    let mut c = MachineConfig::new(m.name.clone());
    c.cpus = m.cpus;
    c.memory_gib = (m.memory_bytes / G) as f64;
    c.disk_gib = (m.disk_bytes / G) as u32;
    c.vm_type = m.vm_type;
    c.runtime = m.runtime;
    c.kubernetes = m.kubernetes;
    c.mount_type = m.mount_type;
    c.network_address = m.address.is_some();
    c
}

fn usage(i: usize, mem_total: i64, small: bool) -> VmUsage {
    let t = i as f64 / 6.0;
    let cpu = 11.0 + 8.0 * (t).sin() * (t * 0.5).cos().abs();
    let mem = if small {
        48 * (1 << 20) + ((t.sin() * 6.0) as i64) * (1 << 20)
    } else {
        (1.7 * G as f64 + t.sin() * 0.04 * G as f64) as i64
    };
    VmUsage {
        cpu_percent: cpu,
        memory_used_bytes: mem,
        memory_total_bytes: mem_total,
        disk_used_bytes: 21 * G,
        disk_total_bytes: 100 * G,
        uptime_seconds: 3 * 3600 + 120,
    }
}

fn logs() -> Vec<MachineLog> {
    let colima: Vec<String> = [
        "time=\"2026-12-01T08:58:01Z\" level=info msg=\"starting colima\"",
        "time=\"2026-12-01T08:58:01Z\" level=info msg=\"runtime: docker\"",
        "time=\"2026-12-01T08:58:09Z\" level=info msg=\"starting ...\" context=vm",
        "time=\"2026-12-01T08:58:33Z\" level=info msg=\"provisioning ...\" context=docker",
        "time=\"2026-12-01T08:58:41Z\" level=info msg=\"done\"",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let lima: Vec<String> = [
        "{\"level\":\"info\",\"msg\":\"Waiting for the essential requirement 1 of 3: ssh\"}",
        "{\"level\":\"info\",\"msg\":\"The essential requirement 3 is satisfied\"}",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    vec![
        MachineLog {
            title: "Colima".into(),
            path: "~/.colima/default/colima.log".into(),
            lines: colima,
            exists: true,
        },
        MachineLog {
            title: "Lima".into(),
            path: "~/.colima/_lima/colima/ha.stderr.log".into(),
            lines: lima,
            exists: true,
        },
        MachineLog {
            title: "Boot console".into(),
            path: "~/.colima/_lima/colima/serial.log".into(),
            lines: vec![],
            exists: false,
        },
    ]
}

fn sheet(state: &MachinesState, mode: SheetMode, names: &[&str]) -> SheetState {
    let mut s = SheetState::new(mode, state.mac_engines);
    s.host = Some(host());
    s.existing_names = names.iter().map(|n| n.to_string()).collect();
    s.load = SheetLoad::Ready;
    s.docker_target = Some("default".into());
    if s.is_new() {
        s.config.activate = s.existing_names.is_empty();
    }
    s
}

fn edit_sheet(state: &MachinesState, name: &str, running: bool) -> SheetState {
    let m = mixed().into_iter().find(|m| m.name == name).unwrap();
    let mut s = sheet(
        state,
        SheetMode::Edit(name.into()),
        &["default", "work", "cluster", "staging", "legacy"],
    );
    let c = config_of(&m);
    s.original = Some(c.clone());
    s.config = c;
    s.machine_running = running;
    s
}

/// A create the sheet started, as the list shows it: the job lives in a store that runs nothing, the machine's own row and its steps
/// come from the operation list as in life.
fn create_job_state(state: &mut MachinesState, name: &str) {
    let n = "work-2";
    let mut config = MachineConfig::new(n);
    config.memory_gib = 4.0;
    let jobs = Jobs::manual(Deps::test()).0;
    jobs.send(JobsAction::Start {
        kind: JobKind::CreateMachine {
            config: Box::new(config),
            delete_first: false,
        },
        target: TargetId::colima(n),
        host_name: n.into(),
    });
    let id = jobs.state().jobs[0].id;
    let failed = matches!(name, "create-job-failed" | "create-retry-confirm");
    let mut o = op(OperationKind::Create, n);
    let download = name == "create-job-download";
    o.steps = steps(&[
        (
            MachineStep::Download,
            if download {
                StepStatus::Running
            } else {
                StepStatus::Done
            },
        ),
        (
            MachineStep::Vm,
            if failed {
                StepStatus::Failed
            } else if download {
                StepStatus::Waiting
            } else {
                StepStatus::Running
            },
        ),
        (MachineStep::Docker, StepStatus::Waiting),
    ]);
    if download {
        o.downloaded_bytes = Some(120 << 20);
        o.fraction = Some(0.36);
        o.progress = vec!["Downloading disk image…".into()];
    } else {
        o.progress = vec!["waiting for ssh to be ready".into()];
    }
    let seconds = if download { 38 } else { 50 };
    match name {
        "create-job-done" => {
            jobs.send(JobsAction::Succeeded(id, format!("{n} is ready")));
            state
                .machines
                .push(machine(n, MachineStatus::Running, 2, 4, 100));
        }
        "create-job-failed" | "create-retry-confirm" => {
            if name == "create-retry-confirm" {
                jobs.send(JobsAction::Leftover(id));
                state
                    .machines
                    .push(machine(n, MachineStatus::Error, 2, 4, 100));
            }
            jobs.send(JobsAction::Failed(
                id,
                DeskError::new(
                    ErrorCode::CommandFailed,
                    "Colima could not start the machine: no space left on device",
                )
                .with_recovery("Check free disk space and try again"),
            ));
        }
        _ => {
            for _ in 0..seconds {
                jobs.send(JobsAction::Elapsed(id));
            }
            state
                .machines
                .push(machine(n, MachineStatus::Starting, 2, 4, 100));
            state.selection = Some(n.into());
            state.ops = vec![o];
        }
    }
    state.jobs = jobs;
    state.sync_jobs();
    match name {
        "create-cancel-confirm" => state.question = Some(CreateQuestion::Stop(id)),
        "create-retry-confirm" => state.question = Some(CreateQuestion::DeleteAndTryAgain(id)),
        _ => {}
    }
}

/// The page's state in the named state, made from the state it has once the list has loaded.
pub fn staged(loaded: &MachinesState, name: &str) -> MachinesState {
    let mut made = loaded.clone();
    let state = &mut made;
    // The states that are the world's own (`--world error`, `empty`, `no-colima`): made up here as well, so `--state error` on any
    // world draws the error page, not the list.
    let name = if name.starts_with("install-") {
        "not-installed"
    } else {
        name
    };
    if matches!(name, "error" | "empty" | "not-installed" | "loading") {
        let s = &mut *state;
        s.machines.clear();
        s.selection = None;
        s.creating = None;
        s.error = None;
        s.colima_missing = false;
        s.is_loading = false;
        s.has_loaded = true;
        match name {
            "error" => {
                s.error = Some(DeskError::new(
                    ErrorCode::CommandFailed,
                    "Colima did not answer: colima list exited with status 1.",
                ))
            }
            "not-installed" => {
                s.colima_missing = true;
                s.error = Some(DeskError::new(
                    ErrorCode::ColimaNotInstalled,
                    "Colima is not installed.",
                ))
            }
            "loading" => {
                s.is_loading = true;
                s.has_loaded = false;
            }
            _ => {}
        }
        return made;
    }
    let sheet_state = name.starts_with("new-") || name.starts_with("edit-");
    let create_job = name.starts_with("create-");
    let many = name == "many-rows-long-name";
    let creating_page = name.starts_with("creating-");
    {
        let s = &mut *state;
        s.error = None;
        s.colima_missing = false;
        s.is_loading = false;
        s.has_loaded = true;
        s.docker_target = Some("colima".into());
        s.machines = if creating_page {
            vec![]
        } else if many {
            let mut v = mixed();
            for i in 0..35 {
                v.push(machine(
                    &format!("project-{i:02}"),
                    if i % 3 == 0 {
                        MachineStatus::Running
                    } else {
                        MachineStatus::Stopped
                    },
                    2,
                    4,
                    60,
                ));
            }
            v.insert(
                2,
                machine(
                    "team-platform-integration-environment-with-a-very-long-profile-name-01",
                    MachineStatus::Running,
                    8,
                    16,
                    200,
                ),
            );
            v
        } else {
            mixed()
        };
        s.selection = Some("default".into());
        s.tab = DetailTab::Info;
    }
    let sel = |state: &mut MachinesState, n: &str| {
        state.selection = Some(n.into());
        let cfg = state.machine(n).map(config_of);
        state.detail.config = cfg;
        let running = state
            .machine(n)
            .is_some_and(|m| m.status == MachineStatus::Running);
        if running {
            state.detail.usage = Some(usage(10, 8 * G, false));
        }
    };
    sel(state, "default");
    match name {
        "list" | "many-rows-long-name" => {}
        "list-selected-stopped" => sel(state, "work"),
        "progress" => {
            sel(state, "staging");
            let mut o = op(OperationKind::Start, "staging");
            o.progress = vec![
                "INFO[0000] starting colima [profile=staging]".into(),
                "INFO[0002] provisioning ...".into(),
            ];
            o.fraction = Some(0.5);
            o.steps = steps(&[
                (MachineStep::Vm, StepStatus::Running),
                (MachineStep::Docker, StepStatus::Waiting),
            ]);
            state.ops = vec![o];
        }
        "row-error" => {
            state.row_errors.insert(
                "default".into(),
                "Colima could not stop default: the machine did not answer. Check the machine’s Logs tab, then try again.".into(),
            );
        }
        "placeholder-row" => {
            state
                .machines
                .push(machine("fresh", MachineStatus::Starting, 2, 2, 100));
            state.creating = Some("fresh".into());
            let mut o = op(OperationKind::Create, "fresh");
            o.steps = steps(&[
                (MachineStep::Download, StepStatus::Running),
                (MachineStep::Vm, StepStatus::Waiting),
                (MachineStep::Docker, StepStatus::Waiting),
            ]);
            o.downloaded_bytes = Some(120 << 20);
            o.fraction = Some(0.4);
            state.ops = vec![o];
            state.create_elapsed = 119;
        }
        "restarting-kubernetes" => {
            sel(state, "default");
            state.machines[0].status = MachineStatus::Starting;
            let mut o = op(OperationKind::Edit, "default");
            o.purpose = Some(OperationPurpose::KubernetesOn);
            o.progress = vec!["INFO[0021] downloading kubernetes".into()];
            o.steps = steps(&[
                (MachineStep::Vm, StepStatus::Done),
                (MachineStep::Docker, StepStatus::Done),
                (MachineStep::KubernetesDownload, StepStatus::Running),
                (MachineStep::Kubernetes, StepStatus::Waiting),
            ]);
            o.downloaded_bytes = Some(42 << 20);
            o.fraction = Some(0.6);
            state.ops = vec![o];
            state.create_elapsed = 38;
        }
        "creating-download" | "creating-vm" | "creating-failed" | "creating-done-edge" => {
            let n = "default";
            state.machines = vec![machine(n, MachineStatus::Starting, 2, 4, 100)];
            state.creating = Some(n.into());
            let mut c = MachineConfig::new(n);
            c.memory_gib = 4.0;
            state.creating_config = Some(c);
            state.selection = Some(n.into());
            let mut o = op(OperationKind::Create, n);
            let (a, b, c3, d) = match name {
                "creating-download" => (
                    StepStatus::Running,
                    StepStatus::Waiting,
                    StepStatus::Waiting,
                    StepStatus::Waiting,
                ),
                "creating-vm" => (
                    StepStatus::Done,
                    StepStatus::Running,
                    StepStatus::Waiting,
                    StepStatus::Waiting,
                ),
                "creating-done-edge" => (
                    StepStatus::Done,
                    StepStatus::Done,
                    StepStatus::Done,
                    StepStatus::Running,
                ),
                _ => (
                    StepStatus::Done,
                    StepStatus::Failed,
                    StepStatus::Waiting,
                    StepStatus::Waiting,
                ),
            };
            o.steps = steps(&[
                (MachineStep::Download, a),
                (MachineStep::Vm, b),
                (MachineStep::Docker, c3),
                (MachineStep::DockerCommands, d),
            ]);
            if name == "creating-download" {
                o.downloaded_bytes = Some(120 << 20);
                o.fraction = Some(0.36);
                o.progress = vec!["Downloading disk image…".into()];
            } else if name == "creating-vm" {
                o.progress = vec!["Creating and starting the machine…".into()];
            } else if name == "creating-done-edge" {
                o.progress = vec!["Successfully created context \"colima\"".into()];
            }
            state.create_elapsed = if name == "creating-download" { 119 } else { 47 };
            if name == "creating-failed" {
                state.creating = None;
                state.machines[0].status = MachineStatus::Error;
                state.row_errors.insert(
                    n.into(),
                    "Colima could not start the machine: no space left on device. Check free disk space and try again.".into(),
                );
                o.state = OperationState::Failed;
            }
            state.ops = vec![o];
        }
        n if create_job => create_job_state(state, n),
        "delete-dialog" => {
            sel(state, "work");
            state.delete.present(DeleteState {
                name: "work".into(),
                with_data: false,
            });
        }
        "kubernetes-notice" => state.kube_notice.present(KubeNotice {
            name: "default".into(),
            on: true,
        }),
        "info-no-address" => {
            state.machines[0].address = None;
            sel(state, "default");
            if let Some(c) = state.detail.config.as_mut() {
                c.network_address = false;
            }
        }
        "logs" => {
            state.tab = DetailTab::Logs;
            state.detail.logs = logs();
            state.detail.logs_loaded = true;
        }
        "stats" | "stats-small-memory" => {
            state.tab = DetailTab::Stats;
            let small = name == "stats-small-memory";
            let total = if small { 512 * (1 << 20) } else { 8 * G };
            state.detail.history = (0..150).map(|i| usage(i, total, small)).collect();
            state.detail.usage = state.detail.history.last().copied();
        }
        "stats-stopped" => {
            sel(state, "work");
            state.tab = DetailTab::Stats;
        }
        "terminal" | "terminal-ended" => {
            state.tab = DetailTab::Terminal;
            state.detail.terminal_lines = vec![
                "Welcome to Ubuntu 24.04.1 LTS (GNU/Linux 6.8.0-45-generic aarch64)".into(),
                "".into(),
                "Last login: Tue Dec  1 08:59:12 2026 from 192.168.5.2".into(),
                "colima@colima:~$ uname -a".into(),
                "Linux colima 6.8.0-45-generic #45-Ubuntu SMP aarch64 GNU/Linux".into(),
                if name == "terminal" {
                    "colima@colima:~$ ".into()
                } else {
                    "colima@colima:~$ exit".into()
                },
            ];
            if name == "terminal-ended" {
                state.detail.terminal_exit = Some(0);
            }
        }
        "terminal-stopped" => {
            sel(state, "work");
            state.tab = DetailTab::Terminal;
        }
        "use-for-docker" => state.docker_target = Some("desktop-linux".into()),
        "use-for-docker-orbstack" => state.docker_target = Some("orbstack".into()),
        _ => {}
    }
    if sheet_state {
        let names = ["default", "work", "cluster", "staging", "legacy"];
        let s = match name {
            "new-empty" => sheet(state, SheetMode::Create, &names),
            "new-filled" => {
                let mut s = sheet(state, SheetMode::Create, &names);
                s.config.name = "work-2".into();
                s.config.cpus = 4;
                s.config.memory_gib = 8.0;
                s.config.disk_gib = 120;
                s
            }
            "new-advanced" => {
                let mut s = sheet(state, SheetMode::Create, &names);
                s.config.name = "work-2".into();
                s.advanced_open = true;
                s.config.kubernetes = true;
                s.config.kubernetes_version = Some("v1.33.4+k3s1".into());
                s.config.mounts = vec![
                    MachineMount {
                        location: "/Users/me/src".into(),
                        writable: true,
                    },
                    MachineMount {
                        location: "/Users/me/data".into(),
                        writable: false,
                    },
                ];
                s
            }
            "new-name-bad" => {
                let mut s = sheet(state, SheetMode::Create, &names);
                s.config.name = "Work_Machine".into();
                s
            }
            "new-name-taken" => {
                let mut s = sheet(state, SheetMode::Create, &names);
                s.config.name = "default".into();
                s
            }
            "new-qemu" => {
                let mut s = sheet(state, SheetMode::Create, &names);
                s.config.name = "legacy-2".into();
                s.config.vm_type = VmType::Qemu;
                s.config.mount_type = MountType::Sshfs;
                s
            }
            "new-rosetta" => {
                let mut s = sheet(state, SheetMode::Create, &names);
                s.config.name = "intel".into();
                s.config.vm_type = VmType::Vz;
                s.config.vz_rosetta = true;
                s
            }
            "new-engine-krunkit" => {
                let mut s = sheet(state, SheetMode::Create, &names);
                s.config.name = "light".into();
                s.config.vm_type = VmType::Krunkit;
                s.config.mount_type = MountType::Sshfs;
                s
            }
            "new-engine-vz" => {
                let mut s = sheet(state, SheetMode::Create, &names);
                s.config.name = "work-2".into();
                s
            }
            "new-long-names" => {
                let mut s = sheet(state, SheetMode::Create, &names);
                s.config.name =
                    "team-platform-integration-environment-with-a-very-long-profile-name-01".into();
                s.advanced_open = true;
                s.config.mounts = vec![MachineMount {
                    location: "/Users/<name>-with-a-long-name/Projects/a-deeply/nested/folder/with/many/parts/and/a/very/long/final-folder-name".into(),
                    writable: false,
                }];
                s
            }
            "new-first-machine" => {
                let mut s = sheet(state, SheetMode::Create, &[]);
                s.config.name = "default".into();
                s
            }
            "new-loading" => {
                let mut s = SheetState::new(SheetMode::Create, state.mac_engines);
                s.load = SheetLoad::Loading;
                s
            }
            "new-host-error" => {
                let mut s = SheetState::new(SheetMode::Create, state.mac_engines);
                s.load = SheetLoad::Failed("The fake world fails every call".into());
                s
            }
            "edit-unchanged" => edit_sheet(state, "default", true),
            "edit-changed" => {
                let mut s = edit_sheet(state, "default", true);
                s.config.cpus = 6;
                s.config.memory_gib = 12.0;
                s
            }
            "edit-kubernetes-notice" => {
                let mut s = edit_sheet(state, "default", true);
                s.config.kubernetes = true;
                s.confirm = Some(Confirm::Kubernetes { turning_on: true });
                s
            }
            "edit-engine" => {
                let mut s = edit_sheet(state, "default", true);
                s.advanced_open = true;
                s
            }
            _ => sheet(state, SheetMode::Create, &names),
        };
        state.sheet = Presents::some(s);
    }
    let _ = PresentationAction::<()>::Dismiss;
    made
}

/// Puts the page in the named state: the made-up state goes in as an action like any change (`Action::Stage`), and the page is frozen
/// so that nothing a client says changes it.
pub fn apply(view: &mut MachinesView, name: &str, cx: &mut Context<MachinesView>) {
    let made = staged(&view.state, name);
    view.dispatch(Action::Stage(Box::new(made)), cx);
    view.frozen = true;
    view.after(cx);
}
