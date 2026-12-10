//! Machines: lifecycle with Colima-like progress lines and steps (`World+Machines.swift`, `World+MachineUX.swift`).

use crate::state::*;
use crate::World;
use async_trait::async_trait;
use desk_model::*;

fn mach(i: &Inner, idx: usize) -> &(Machine, MachineConfig) {
    i.nodes[idx]
        .machine
        .as_ref()
        .expect("a Colima node has a machine")
}

impl World {
    async fn start_machine(&self, target: &TargetId, kind: OperationKind) -> DeskResult<()> {
        let (idx, name, op, lines) = self.with(|i| -> DeskResult<_> {
            let idx = i.colima(target)?;
            let (m, cfg) = mach(i, idx).clone();
            if m.status == MachineStatus::Running {
                return Ok((idx, m.name, None, vec![]));
            }
            if m.status.is_busy() {
                return Err(
                    DeskError::invalid_input(format!("Machine {} is busy", m.name))
                        .with_recovery("Wait for it to finish"),
                );
            }
            let op = i.begin_op(kind, target, None);
            i.set_machine_status(idx, MachineStatus::Starting);
            let activate = kind == OperationKind::Create && cfg.activate;
            let steps = plan_steps(kind, m.kubernetes, activate, false);
            i.op_mut(&op).unwrap().steps = steps;
            let runtime = format!("{:?}", m.runtime).to_lowercase();
            let mut lines: Vec<(String, Option<MachineStep>, Option<f64>)> = vec![
                (format!("Starting colima [profile={}]", m.name), None, None),
                (format!("Runtime: {runtime}"), None, None),
            ];
            if kind == OperationKind::Create {
                lines.push((
                    "Downloading disk image…".into(),
                    Some(MachineStep::Download),
                    None,
                ));
                lines.extend(
                    [0.25, 0.5, 0.75, 0.99]
                        .map(|f| (String::new(), Some(MachineStep::Download), Some(f))),
                );
                lines.push((
                    "Creating and starting the machine…".into(),
                    Some(MachineStep::Vm),
                    None,
                ));
            } else {
                lines.push(("Starting the machine…".into(), Some(MachineStep::Vm), None));
            }
            lines.push((
                format!("Provisioning {runtime}…"),
                Some(MachineStep::Docker),
                None,
            ));
            lines.push((
                format!("Starting {runtime}…"),
                Some(MachineStep::Docker),
                None,
            ));
            if m.kubernetes {
                lines.push((
                    "Provisioning kubernetes…".into(),
                    Some(MachineStep::Kubernetes),
                    None,
                ));
                lines.push((
                    "Starting kubernetes…".into(),
                    Some(MachineStep::Kubernetes),
                    None,
                ));
            }
            lines.push(("Done".into(), None, None));
            Ok((idx, m.name, Some(op), lines))
        })?;
        let Some(op) = op else { return Ok(()) };
        const IMAGE_BYTES: i64 = 300 << 20;
        for (text, step, fraction) in lines {
            self.pause().await;
            let cancelled = self.with(|i| {
                if i.op_cancelled(&op) {
                    i.set_machine_status(idx, MachineStatus::Stopped);
                    return true;
                }
                let now = i.now;
                let o = i.op_mut(&op).unwrap();
                if let Some(f) = fraction {
                    o.downloaded_bytes = Some((IMAGE_BYTES as f64 * f) as i64);
                    o.fraction = Some(f);
                } else {
                    o.progress.push(text.clone());
                }
                if let Some(s) = step {
                    begin_step(&mut o.steps, s, now);
                }
                if step.is_none() && text == "Done" {
                    finish_all_steps(&mut o.steps, now);
                }
                i.publish();
                false
            });
            if cancelled {
                return Err(DeskError::cancelled(format!(
                    "Start of {name} was cancelled"
                )));
            }
        }
        self.with(|i| {
            i.set_machine_status(idx, MachineStatus::Running);
            let ctx = colima_docker_context(&name);
            if !i.docker_contexts.iter().any(|d| d.name == ctx.name) {
                i.docker_contexts.push(ctx.clone());
                i.docker_contexts.sort_by(|a, b| a.name.cmp(&b.name));
            }
            if kind == OperationKind::Create && mach(i, idx).1.activate {
                for d in i.docker_contexts.iter_mut() {
                    d.is_current = d.name == ctx.name;
                }
            }
            let now = i.now;
            if let Some(o) = i.op_mut(&op) {
                finish_all_steps(&mut o.steps, now);
            }
            i.op_finish(&op, None);
        });
        Ok(())
    }

    async fn stop_machine(&self, target: &TargetId) -> DeskResult<()> {
        let (idx, name, op) = self.with(|i| -> DeskResult<_> {
            let idx = i.colima(target)?;
            let m = &mach(i, idx).0;
            if m.status == MachineStatus::Stopped {
                return Ok((idx, m.name.clone(), None));
            }
            let name = m.name.clone();
            let op = i.begin_op(OperationKind::Stop, target, None);
            i.set_machine_status(idx, MachineStatus::Stopping);
            Ok((idx, name, Some(op)))
        })?;
        let Some(op) = op else { return Ok(()) };
        for line in [
            format!("stopping colima [profile={name}]"),
            "stopping ...".into(),
            "done".into(),
        ] {
            self.pause().await;
            self.with(|i| i.op_progress(&op, format!("INFO[0000] {line}")));
        }
        self.with(|i| {
            i.set_machine_status(idx, MachineStatus::Stopped);
            // As real Colima: the Docker context goes with the stop; Docker uses `default` when it was current.
            let ctx = colima_docker_context(&name);
            let was_current = i
                .docker_contexts
                .iter()
                .any(|d| d.name == ctx.name && d.is_current);
            i.docker_contexts.retain(|d| d.name != ctx.name);
            if was_current {
                for d in i.docker_contexts.iter_mut() {
                    d.is_current = d.name == "default";
                }
            }
            for c in i.nodes[idx]
                .content
                .containers
                .iter_mut()
                .filter(|c| c.state.is_running())
            {
                c.state = ContainerState::Exited;
                c.status = "Exited (0) Less than a second ago".into();
            }
            i.op_finish(&op, None);
        });
        Ok(())
    }
}

#[async_trait]
impl Machines for World {
    async fn list(&self) -> DeskResult<Vec<Machine>> {
        self.with(|i| {
            i.check()?;
            if !i.colima_installed {
                return Err(DeskError::colima_not_installed());
            }
            Ok(i.nodes
                .iter()
                .filter_map(|n| n.machine.as_ref().map(|(m, _)| m.clone()))
                .collect())
        })
    }

    async fn details(&self, target: &TargetId) -> DeskResult<Machine> {
        self.with(|i| Ok(mach(i, i.colima(target)?).0.clone()))
    }

    async fn config(&self, target: &TargetId) -> DeskResult<MachineConfig> {
        self.with(|i| Ok(mach(i, i.colima(target)?).1.clone()))
    }

    async fn start(&self, target: &TargetId) -> DeskResult<()> {
        self.start_machine(target, OperationKind::Start).await
    }

    async fn stop(&self, target: &TargetId) -> DeskResult<()> {
        self.stop_machine(target).await
    }

    async fn force_stop(&self, target: &TargetId) -> DeskResult<()> {
        self.stop_machine(target).await
    }

    async fn restart(&self, target: &TargetId) -> DeskResult<()> {
        self.stop_machine(target).await?;
        self.start_machine(target, OperationKind::Restart).await
    }

    async fn create(&self, config: MachineConfig) -> DeskResult<TargetId> {
        let id = self.with(|i| -> DeskResult<_> {
            i.check()?;
            if !i.colima_installed {
                return Err(DeskError::colima_not_installed());
            }
            if config.name.is_empty()
                || !config
                    .name
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
            {
                return Err(DeskError::invalid_input(
                    "A machine name has letters, digits, - and _ only",
                ));
            }
            let id = TargetId::colima(&config.name);
            if i.find(&id).is_ok() {
                return Err(DeskError::new(
                    ErrorCode::MachineExists,
                    format!("A machine named {} exists", config.name),
                )
                .with_recovery("Choose another name"));
            }
            let mut m = Machine::new(config.name.clone(), MachineStatus::Stopped);
            m.arch = if config.arch == MachineArch::X86_64 {
                "x86_64"
            } else {
                i.machine_arch()
            }
            .into();
            m.cpus = config.cpus;
            m.memory_bytes = (config.memory_gib * (1u64 << 30) as f64) as i64;
            m.disk_bytes = (config.disk_gib as i64) << 30;
            m.runtime = config.runtime;
            m.vm_type = config.vm_type;
            m.mount_type = config.mount_type;
            m.kubernetes = config.kubernetes;
            let count = i.nodes.iter().filter(|n| n.machine.is_some()).count();
            m.address = config
                .network_address
                .then(|| format!("192.168.106.{}", count + 2));
            let networks = ["bridge", "host", "none"]
                .iter()
                .map(|n| Network {
                    id: fake_id(n),
                    name: (*n).into(),
                    driver: if *n == "none" { "null" } else { n }.to_string(),
                    scope: "local".into(),
                    subnet: (*n == "bridge").then(|| "172.17.0.0/16".to_string()),
                    gateway: (*n == "bridge").then(|| "172.17.0.1".to_string()),
                    is_internal: false,
                    containers: vec![],
                    created: i.ago(86_400 * 60),
                    labels: Default::default(),
                })
                .collect();
            i.nodes.push(Node {
                conn: Connection::new(
                    config.name.clone(),
                    TargetKind::Colima {
                        profile: config.name.clone(),
                    },
                ),
                reach: Reachability::Connecting,
                last_seen: None,
                engine_info: None,
                kube_version: config.kubernetes.then(|| {
                    config
                        .kubernetes_version
                        .clone()
                        .unwrap_or_else(|| "v1.33.4+k3s1".into())
                }),
                namespaces: vec![],
                content: crate::EngineContent {
                    networks,
                    ..Default::default()
                },
                machine: Some((m, config.clone())),
            });
            Ok(id)
        })?;
        self.start_machine(&id, OperationKind::Create).await?;
        Ok(id)
    }

    async fn edit(&self, config: MachineConfig) -> DeskResult<()> {
        let id = TargetId::colima(&config.name);
        let was_running = self.with(|i| -> DeskResult<_> {
            let idx = i.colima(&id)?;
            let (m, c) = i.nodes[idx].machine.as_mut().unwrap();
            let was_running = m.status == MachineStatus::Running;
            m.cpus = config.cpus;
            m.memory_bytes = (config.memory_gib * (1u64 << 30) as f64) as i64;
            m.disk_bytes = (config.disk_gib as i64) << 30;
            m.kubernetes = config.kubernetes;
            m.mount_type = config.mount_type;
            *c = config.clone();
            Ok(was_running)
        })?;
        if was_running {
            self.stop_machine(&id).await?;
        }
        self.start_machine(&id, OperationKind::Edit).await
    }

    async fn delete(&self, target: &TargetId, with_data: bool) -> DeskResult<()> {
        let (name, op) = self.with(|i| -> DeskResult<_> {
            let idx = i.colima(target)?;
            let name = mach(i, idx).0.name.clone();
            let op = i.begin_op(
                OperationKind::Delete,
                target,
                with_data.then(|| "with data".to_string()),
            );
            Ok((name, op))
        })?;
        for line in [
            format!("deleting colima [profile={name}]"),
            if with_data {
                "deleting container data ..."
            } else {
                "keeping container data"
            }
            .to_string(),
            "done".into(),
        ] {
            self.pause().await;
            self.with(|i| i.op_progress(&op, format!("INFO[0000] {line}")));
        }
        self.with(|i| {
            i.nodes.retain(|n| &n.id() != target);
            i.op_finish(&op, None);
        });
        Ok(())
    }

    async fn usage(&self, target: &TargetId) -> DeskResult<VmUsage> {
        self.with(|i| usage_of(i, target))
    }

    async fn version(&self) -> DeskResult<String> {
        self.with(|i| {
            i.check()?;
            if !i.colima_installed {
                return Err(DeskError::colima_not_installed());
            }
            Ok("0.10.3".into())
        })
    }

    async fn logs(&self, target: &TargetId) -> DeskResult<Vec<MachineLog>> {
        self.with(|i| {
            let name = mach(i, i.colima(target)?).0.name.clone();
            let lima = if name == "default" { "colima".to_string() } else { format!("colima-{name}") };
            let l = |s: &str| s.to_string();
            // Lima's host agent names its driver: Apple Virtualization on a Mac, QEMU on Linux.
            let driver = if i.linux_host { l("{\"level\":\"info\",\"msg\":\"[hostagent] QEMU started, waiting for the guest\",\"time\":\"2026-12-06T10:00:03+07:00\"}") } else { l("{\"level\":\"info\",\"msg\":\"[VZ] - vm state change: running\",\"time\":\"2026-12-06T10:00:03+07:00\"}") };
            Ok(vec![
                MachineLog {
                    title: l("Colima"),
                    path: format!("~/.colima/{name}/daemon/daemon.log"),
                    lines: vec![
                        format!("time=\"2026-12-06T10:00:00+07:00\" level=info msg=\"starting colima [profile={name}]\""),
                        l("time=\"2026-12-06T10:00:01+07:00\" level=info msg=\"creating and starting ...\" context=vm"),
                        l("time=\"2026-12-06T10:00:20+07:00\" level=info msg=\"provisioning ...\" context=docker"),
                        l("time=\"2026-12-06T10:00:22+07:00\" level=info msg=done"),
                    ],
                    exists: true,
                },
                MachineLog {
                    title: l("Lima"),
                    path: format!("~/.colima/_lima/{lima}/ha.stderr.log"),
                    lines: vec![
                        l("{\"level\":\"info\",\"msg\":\"hostagent socket created\",\"time\":\"2026-12-06T10:00:02+07:00\"}"),
                        driver,
                    ],
                    exists: true,
                },
                MachineLog { title: l("Boot console"), path: format!("~/.colima/_lima/{lima}/serial.log"), lines: vec![], exists: false },
            ])
        })
    }

    async fn process(&self, target: &TargetId) -> DeskResult<MachineProcessSample> {
        self.with(|i| {
            let idx = i.colima(target)?;
            running(i, idx)?;
            i.process_ticks += 1;
            let load = i.nodes[idx].running_containers() as f64;
            let wall = i.process_ticks * 1_000_000_000;
            let share = (4.0 + load * 3.0) / 100.0;
            let m = &mach(i, idx).0;
            let memory = m.memory_bytes.min(((600.0 + load * 180.0) as i64) << 20) + (220 << 20);
            Ok(MachineProcessSample {
                pid: 4242 + idx as i32,
                cpu_time_nanos: (wall as f64 * share) as u64,
                memory_bytes: memory,
                wall_nanos: wall,
            })
        })
    }
}

fn running(i: &Inner, idx: usize) -> DeskResult<()> {
    let m = &mach(i, idx).0;
    if m.status == MachineStatus::Running {
        Ok(())
    } else {
        Err(DeskError::machine_not_running(&m.name))
    }
}

pub(crate) fn usage_of(i: &Inner, target: &TargetId) -> DeskResult<VmUsage> {
    let idx = i.colima(target)?;
    running(i, idx)?;
    let m = &mach(i, idx).0;
    let load = i.nodes[idx].running_containers() as f64;
    Ok(VmUsage {
        cpu_percent: (3.0 + load * 2.5).min(95.0),
        memory_used_bytes: m.memory_bytes.min(((600.0 + load * 180.0) as i64) << 20),
        memory_total_bytes: m.memory_bytes,
        disk_used_bytes: m.disk_bytes / 5,
        disk_total_bytes: m.disk_bytes,
        uptime_seconds: 7_380,
    })
}
