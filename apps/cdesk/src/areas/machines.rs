//! `cdesk machines`: Colima machines: list, status, start, stop, restart, create, edit, delete, usage, ssh.

use super::{block_on, choice, with_progress, word};
use crate::args::{Parsed, Spec};
use crate::out::{gib, table};
use crate::{area_help, subcommand, Cx, Fail, Res};
use desk_model::*;
use serde::Serialize;

const SUBS: [(&str, &str); 10] = [
    ("list", "List the machines."),
    (
        "status",
        "Show one machine, with its configuration with --config.",
    ),
    ("start", "Start a stopped machine."),
    ("stop", "Stop a running machine."),
    ("restart", "Restart a machine."),
    ("create", "Create and start a machine."),
    ("edit", "Change a machine's configuration."),
    ("delete", "Delete a machine."),
    (
        "usage",
        "Show CPU, memory and disk use inside a running machine.",
    ),
    (
        "ssh",
        "Open a shell in a running machine (needs a terminal).",
    ),
];

const NAME: &str = " [options] <name>";

const fn spec(name: &'static str, usage: &'static str, about: &'static str) -> Spec {
    Spec {
        name,
        usage,
        about,
        flags: &[],
        options: &[],
    }
}

const CONFIG_FLAGS: &[(&str, Option<char>, &str)] = &[
    ("kubernetes", None, "Run Kubernetes (k3s)."),
    ("no-kubernetes", None, "Do not run Kubernetes."),
    ("rosetta", None, "Rosetta for amd64 containers (vz only)."),
    ("no-rosetta", None, "No Rosetta."),
    (
        "network-address",
        None,
        "Give the machine a reachable IP address.",
    ),
    ("no-network-address", None, "No reachable IP address."),
    ("ssh-agent", None, "Forward the host's SSH agent."),
    ("no-ssh-agent", None, "Do not forward the SSH agent."),
    ("activate", None, "Make docker commands use this machine."),
    (
        "no-activate",
        None,
        "Do not make docker commands use this machine.",
    ),
];
const CONFIG_OPTIONS: &[(&str, Option<char>, &str, &str)] = &[
    ("cpus", None, "n", "Number of CPUs."),
    ("memory", None, "gib", "Memory in GiB."),
    ("disk", None, "gib", "Disk in GiB."),
    ("root-disk", None, "gib", "Root disk in GiB."),
    ("vm-type", None, "type", "vz, qemu or krunkit."),
    ("runtime", None, "runtime", "docker, containerd or incus."),
    ("arch", None, "arch", "aarch64, x86_64 or host."),
    ("kubernetes-version", None, "version", "Kubernetes version, e.g. v1.33.4+k3s1."),
    ("mount", None, "path", "Share a host folder: <path> or <path>:w for writable. Repeat for more; replaces the current list."),
    ("mount-type", None, "type", "virtiofs, sshfs or 9p."),
    ("dns", None, "server", "A DNS server. Repeat for more; replaces the current list."),
    ("env", None, "KEY=VALUE", "An environment variable of the VM. Repeat for more; replaces the current list."),
    ("hostname", None, "name", "The machine's host name."),
    ("port-forwarder", None, "kind", "ssh, grpc or none."),
];

pub fn run(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let Some((sub, rest)) = subcommand(args) else {
        let h = area_help("machines", "Colima machines.", &SUBS);
        cx.out(&h);
        return Ok(());
    };
    match sub {
        "list" => list(rest, cx),
        "status" => status(rest, cx),
        "start" => lifecycle(
            rest,
            cx,
            "start",
            "started",
            "Started",
            "Start a stopped machine.",
        ),
        "stop" => lifecycle(
            rest,
            cx,
            "stop",
            "stopped",
            "Stopped",
            "Stop a running machine.",
        ),
        "restart" => lifecycle(
            rest,
            cx,
            "restart",
            "restarted",
            "Restarted",
            "Restart a machine.",
        ),
        "create" => create(rest, cx),
        "edit" => edit(rest, cx),
        "delete" => delete(rest, cx),
        "usage" => usage(rest, cx),
        "ssh" => ssh(rest, cx),
        other => Err(Fail::Usage(format!(
            "Unexpected argument '{other}': not a machines command"
        ))),
    }
}

#[derive(Serialize)]
struct MachineAction {
    name: String,
    action: String,
}

fn name_of(p: &Parsed) -> Res<String> {
    let name = p
        .arg(0)
        .ok_or_else(|| Fail::Usage("Missing expected argument '<name>'".into()))?;
    Ok(name.trim_start_matches("colima/").to_string())
}

fn status_word(s: MachineStatus) -> String {
    let w = word(&s);
    let mut c = w.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

fn machines_table(machines: &[Machine]) -> String {
    if machines.is_empty() {
        return "No machines. Create one with: cdesk machines create <name>".into();
    }
    let rows: Vec<Vec<String>> = machines
        .iter()
        .map(|m| {
            vec![
                m.name.clone(),
                status_word(m.status),
                m.arch.clone(),
                m.cpus.to_string(),
                gib(m.memory_bytes),
                gib(m.disk_bytes),
                word(&m.runtime),
                m.address.clone().unwrap_or("-".into()),
            ]
        })
        .collect();
    table(
        &[
            "NAME", "STATUS", "ARCH", "CPUS", "MEMORY", "DISK", "RUNTIME", "ADDRESS",
        ],
        &rows,
    )
}

fn detail(m: &Machine) -> String {
    [
        format!("Name:        {}", m.name),
        format!("Status:      {}", status_word(m.status)),
        format!("Arch:        {}", m.arch),
        format!("CPUs:        {}", m.cpus),
        format!("Memory:      {}", gib(m.memory_bytes)),
        format!("Disk:        {}", gib(m.disk_bytes)),
        format!("Runtime:     {}", word(&m.runtime)),
        format!("VM type:     {}", word(&m.vm_type)),
        format!("Mount type:  {}", word(&m.mount_type)),
        format!("Kubernetes:  {}", if m.kubernetes { "on" } else { "off" }),
        format!("Address:     {}", m.address.clone().unwrap_or("-".into())),
        format!(
            "Socket:      {}",
            m.docker_socket.clone().unwrap_or("-".into())
        ),
    ]
    .join("\n")
}

fn config_text(c: &MachineConfig) -> String {
    let g = |v: f64| {
        if v == v.round() {
            format!("{}", v as i64)
        } else {
            format!("{v}")
        }
    };
    [
        format!("Configuration of {}", c.name),
        format!("  CPUs:          {}", c.cpus),
        format!("  Memory:        {} GiB", g(c.memory_gib)),
        format!("  Disk:          {} GiB", c.disk_gib),
        format!("  Root disk:     {} GiB", c.root_disk_gib),
        format!("  VM type:       {}", word(&c.vm_type)),
        format!("  Runtime:       {}", word(&c.runtime)),
        format!("  Arch:          {}", word(&c.arch)),
        format!(
            "  Kubernetes:    {}",
            if c.kubernetes {
                format!("on {}", c.kubernetes_version.clone().unwrap_or_default())
            } else {
                "off".into()
            }
        ),
        format!("  Mount type:    {}", word(&c.mount_type)),
        format!(
            "  Mounts:        {}",
            c.mounts
                .iter()
                .map(|m| if m.writable {
                    format!("{}:w", m.location)
                } else {
                    m.location.clone()
                })
                .collect::<Vec<_>>()
                .join(", ")
        ),
        format!("  DNS:           {}", c.dns.join(", ")),
        format!(
            "  Network addr.: {}",
            if c.network_address { "on" } else { "off" }
        ),
        format!(
            "  Hostname:      {}",
            c.hostname.clone().unwrap_or("-".into())
        ),
    ]
    .join("\n")
}

/// Which operations make sense in which status (the Swift `MachineLifecycle.refusal`): the backend of desk_core has no such rule yet.
fn refusal(kind: &str, name: &str, status: Option<MachineStatus>) -> Option<DeskError> {
    use MachineStatus::*;
    let Some(status) = status else {
        return if kind == "create" {
            None
        } else {
            Some(DeskError::machine_not_found(name))
        };
    };
    let allowed = match kind {
        "create" => false,
        "start" => matches!(status, Stopped | Error),
        "stop" => matches!(status, Running | Error | Starting | Stopping),
        "restart" => status == Running,
        _ => true,
    };
    if allowed {
        return None;
    }
    Some(match kind {
        "create" => DeskError::new(
            ErrorCode::MachineExists,
            format!("A machine named {name} already exists"),
        )
        .with_recovery("Choose another name"),
        "start" => DeskError::invalid_input(format!("Machine {name} is already {}", word(&status))),
        "stop" => DeskError::invalid_input(format!("Machine {name} is already stopped")),
        _ => DeskError::machine_not_running(name),
    })
}

fn check(clients: &DeskClients, kind: &str, name: &str) -> Res {
    let status = block_on(clients.machines.list())?
        .into_iter()
        .find(|m| m.name == name)
        .map(|m| m.status);
    match refusal(kind, name, status) {
        Some(e) => Err(e.into()),
        None => Ok(()),
    }
}

fn list(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = spec("cdesk machines list", "", "List the machines.");
    let Some(_) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let clients = cx.clients()?;
    let machines = block_on(clients.machines.list())?;
    cx.print(&machines, || machines_table(&machines));
    Ok(())
}

fn status(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        flags: &[("config", None, "Also print the machine's configuration.")],
        ..spec(
            "cdesk machines status",
            NAME,
            "Show one machine, with its configuration with --config.",
        )
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let target = TargetId::colima(&name_of(&p)?);
    let clients = cx.clients()?;
    let machine = block_on(clients.machines.details(&target))?;
    if p.flag("config") {
        let config = block_on(clients.machines.config(&target))?;
        #[derive(Serialize)]
        struct Both<'a> {
            machine: &'a Machine,
            config: &'a MachineConfig,
        }
        cx.print(
            &Both {
                machine: &machine,
                config: &config,
            },
            || format!("{}\n\n{}", detail(&machine), config_text(&config)),
        );
    } else {
        cx.print(&machine, || detail(&machine));
    }
    Ok(())
}

fn lifecycle(
    args: &[String],
    cx: &mut Cx<'_, '_>,
    verb: &str,
    done: &str,
    past: &str,
    about: &'static str,
) -> Res {
    let stop = verb == "stop";
    let s = Spec {
        flags: if stop {
            &[(
                "force",
                None,
                "Force the machine to stop (colima stop --force), for a machine that hangs.",
            )]
        } else {
            &[]
        },
        ..spec(
            match verb {
                "start" => "cdesk machines start",
                "stop" => "cdesk machines stop",
                _ => "cdesk machines restart",
            },
            NAME,
            about,
        )
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let name = name_of(&p)?;
    let target = TargetId::colima(&name);
    let clients = cx.clients()?;
    if !(stop && p.flag("force")) {
        check(&clients, verb, &name)?;
    }
    let machines = clients.machines.clone();
    with_progress(cx, &clients, async {
        match verb {
            "start" => machines.start(&target).await,
            "stop" if p.flag("force") => machines.force_stop(&target).await,
            "stop" => machines.stop(&target).await,
            _ => machines.restart(&target).await,
        }
    })?;
    cx.print(
        &MachineAction {
            name: name.clone(),
            action: done.into(),
        },
        || format!("{past} {name}"),
    );
    Ok(())
}

fn apply(p: &Parsed, base: MachineConfig) -> Res<MachineConfig> {
    let mut c = base;
    let num = |name: &str| -> Res<Option<f64>> {
        p.option(name)
            .map(|v| v.parse::<f64>().map_err(|_| super::bad_value(v, name)))
            .transpose()
    };
    let int = |name: &str| -> Res<Option<u32>> {
        p.option(name)
            .map(|v| v.parse::<u32>().map_err(|_| super::bad_value(v, name)))
            .transpose()
    };
    let tri = |name: &str| -> Option<bool> {
        if p.flag(name) {
            Some(true)
        } else if p.flag(&format!("no-{name}")) {
            Some(false)
        } else {
            None
        }
    };
    if let Some(v) = int("cpus")? {
        c.cpus = v
    }
    if let Some(v) = num("memory")? {
        c.memory_gib = v
    }
    if let Some(v) = int("disk")? {
        c.disk_gib = v
    }
    if let Some(v) = int("root-disk")? {
        c.root_disk_gib = v
    }
    if let Some(v) = choice::<VmType>(p.option("vm-type"), "vm-type")? {
        c.vm_type = v
    }
    if let Some(v) = choice::<ContainerRuntime>(p.option("runtime"), "runtime")? {
        c.runtime = v
    }
    if let Some(v) = choice::<MachineArch>(p.option("arch"), "arch")? {
        c.arch = v
    }
    if let Some(v) = tri("kubernetes") {
        c.kubernetes = v
    }
    if let Some(v) = p.option("kubernetes-version") {
        c.kubernetes_version = Some(v.to_string())
    }
    if let Some(v) = tri("rosetta") {
        c.vz_rosetta = v
    }
    let mounts = p.all("mount");
    if !mounts.is_empty() {
        c.mounts = mounts
            .iter()
            .map(|m| match m.strip_suffix(":w") {
                Some(path) => MachineMount {
                    location: path.into(),
                    writable: true,
                },
                None => MachineMount {
                    location: m.clone(),
                    writable: false,
                },
            })
            .collect();
    }
    if let Some(v) = choice::<MountType>(p.option("mount-type"), "mount-type")? {
        c.mount_type = v
    }
    if let Some(v) = tri("network-address") {
        c.network_address = v
    }
    let dns = p.all("dns");
    if !dns.is_empty() {
        c.dns = dns
    }
    let env = p.all("env");
    if !env.is_empty() {
        let mut map = std::collections::BTreeMap::new();
        for pair in env {
            match pair.split_once('=') {
                Some((k, v)) if !k.is_empty() => {
                    map.insert(k.to_string(), v.to_string());
                }
                _ => {
                    return Err(
                        DeskError::invalid_input(format!("\"{pair}\" is not KEY=VALUE"))
                            .with_recovery("Write --env KEY=VALUE")
                            .into(),
                    )
                }
            }
        }
        c.env = map;
    }
    if let Some(v) = p.option("hostname") {
        c.hostname = Some(v.to_string())
    }
    if let Some(v) = tri("ssh-agent") {
        c.ssh_agent = v
    }
    if let Some(v) = choice::<PortForwarder>(p.option("port-forwarder"), "port-forwarder")? {
        c.port_forwarder = v
    }
    if let Some(v) = tri("activate") {
        c.activate = v
    }
    Ok(c)
}

fn create(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        flags: CONFIG_FLAGS,
        options: CONFIG_OPTIONS,
        ..spec("cdesk machines create", NAME, "Create and start a machine.")
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let name = name_of(&p)?;
    // desk_core's Colima adapter runs QEMU machines only (Linux first), so the default VM type of a create is qemu, not Colima's vz.
    let mut base = MachineConfig::new(&name);
    base.vm_type = VmType::Qemu;
    let config = apply(&p, base)?;
    let clients = cx.clients()?;
    check(&clients, "create", &name)?;
    let machines = clients.machines.clone();
    with_progress(cx, &clients, async { machines.create(config).await })?;
    cx.print(
        &MachineAction {
            name: name.clone(),
            action: "created".into(),
        },
        || format!("Created {name}"),
    );
    Ok(())
}

fn edit(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        flags: CONFIG_FLAGS,
        options: CONFIG_OPTIONS,
        ..spec("cdesk machines edit", NAME, "Change a machine's configuration. Colima applies a change only by starting the machine: a running machine restarts and a stopped machine is started. Colima cannot change the architecture, VM type, runtime, mount type or disk size downwards of an existing machine.")
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let name = name_of(&p)?;
    let target = TargetId::colima(&name);
    let clients = cx.clients()?;
    let config = apply(&p, block_on(clients.machines.config(&target))?)?;
    if !cx.json {
        if let Ok(m) = block_on(clients.machines.details(&target)) {
            let running = m.status == MachineStatus::Running;
            let note = format!(
                "{name} is {}. Saving {}, because Colima applies changes only by starting the machine.",
                if running { "running" } else { "stopped" },
                if running { "restarts it" } else { "starts it" }
            );
            cx.err(&note);
        }
    }
    let machines = clients.machines.clone();
    with_progress(cx, &clients, async { machines.edit(config).await })?;
    cx.print(
        &MachineAction {
            name: name.clone(),
            action: "edited".into(),
        },
        || format!("Edited {name}"),
    );
    Ok(())
}

fn delete(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = Spec {
        flags: &[
            ("force", Some('f'), "Do not ask."),
            ("yes", None, "Same as --force."),
            ("data", None, "Also delete the container data disk."),
        ],
        ..spec("cdesk machines delete", NAME, "Delete a machine.")
    };
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let name = name_of(&p)?;
    let data = p.flag("data");
    cx.confirm_tty(
        &format!(
            "Delete machine {name}{}?",
            if data { " and its data" } else { "" }
        ),
        &format!("Deleting {name}"),
        p.flag("force") || p.flag("yes"),
    )?;
    let clients = cx.clients()?;
    let machines = clients.machines.clone();
    let target = TargetId::colima(&name);
    with_progress(cx, &clients, async { machines.delete(&target, data).await })?;
    cx.print(
        &MachineAction {
            name: name.clone(),
            action: "deleted".into(),
        },
        || format!("Deleted {name}"),
    );
    Ok(())
}

fn usage(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = spec(
        "cdesk machines usage",
        NAME,
        "Show CPU, memory and disk use inside a running machine.",
    );
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let target = TargetId::colima(&name_of(&p)?);
    let clients = cx.clients()?;
    let u = block_on(clients.machines.usage(&target))?;
    cx.print(&u, || {
        [
            format!("CPU:     {:.0} %", u.cpu_percent),
            format!(
                "Memory:  {} of {}",
                gib(u.memory_used_bytes),
                gib(u.memory_total_bytes)
            ),
            format!(
                "Disk:    {} of {}",
                gib(u.disk_used_bytes),
                gib(u.disk_total_bytes)
            ),
            format!("Uptime:  {} s", u.uptime_seconds),
        ]
        .join("\n")
    });
    Ok(())
}

fn ssh(args: &[String], cx: &mut Cx<'_, '_>) -> Res {
    let s = spec(
        "cdesk machines ssh",
        NAME,
        "Open a shell in a running machine (needs a terminal).",
    );
    let Some(p) = cx.parse(args, &s)? else {
        return Ok(());
    };
    let target = TargetId::colima(&name_of(&p)?);
    let clients = cx.clients()?;
    let session = block_on(clients.exec.machine(&target, TerminalSize::default()))?;
    super::containers::pump_session(cx, session, false).map(|_| ())
}
