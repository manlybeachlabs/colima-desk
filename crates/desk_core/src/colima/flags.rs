// Adapted from Colima Desk's `ColimaStartFlags.swift`.
//! `colima start` flags of a [`MachineConfig`]. Create passes every field; `--activate=false` unless the config asks to activate.

use desk_model::{DeskError, ErrorCode, MachineArch, MachineConfig, VmType};

fn word<T: serde::Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(s)) => s,
        _ => String::new(),
    }
}

fn number(value: f64) -> String {
    if value == value.round() {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// `current` is the machine's present configuration on an edit. Colima keeps the old value of a list flag that is not passed, so a list
/// that became empty is cleared explicitly (`--mount none`, `--dns=`, `--env=`, `--hostname=`).
pub fn arguments(config: &MachineConfig, current: Option<&MachineConfig>) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "start".into(),
        "--profile".into(),
        config.name.clone(),
        "--cpus".into(),
        config.cpus.to_string(),
        "--memory".into(),
        number(config.memory_gib),
        "--disk".into(),
        config.disk_gib.to_string(),
        "--root-disk".into(),
        config.root_disk_gib.to_string(),
        "--vm-type".into(),
        word(&config.vm_type),
        "--runtime".into(),
        word(&config.runtime),
        "--arch".into(),
        word(&config.arch),
        format!("--kubernetes={}", config.kubernetes),
    ];
    if config.kubernetes {
        if let Some(version) = config
            .kubernetes_version
            .as_deref()
            .filter(|v| !v.is_empty())
        {
            args.push("--kubernetes-version".into());
            args.push(version.to_string());
        }
    }
    // `--vz-rosetta` belongs to Apple Virtualization only: a krunkit or qemu machine never gets it.
    if config.vm_type == VmType::Vz {
        args.push(format!("--vz-rosetta={}", config.vz_rosetta));
    }
    args.extend([
        "--mount-type".into(),
        word(&config.mount_type),
        format!("--network-address={}", config.network_address),
        format!("--ssh-agent={}", config.ssh_agent),
        "--port-forwarder".into(),
        word(&config.port_forwarder),
    ]);
    if current.is_some_and(|c| config.mounts.is_empty() && !c.mounts.is_empty()) {
        args.extend(["--mount".into(), "none".into()]);
    }
    for mount in &config.mounts {
        args.push("--mount".into());
        args.push(if mount.writable {
            format!("{}:w", mount.location)
        } else {
            mount.location.clone()
        });
    }
    if current.is_some_and(|c| config.dns.is_empty() && !c.dns.is_empty()) {
        args.push("--dns=".into());
    }
    for server in &config.dns {
        args.push("--dns".into());
        args.push(server.clone());
    }
    if current.is_some_and(|c| config.env.is_empty() && !c.env.is_empty()) {
        args.push("--env=".into());
    }
    for (key, value) in &config.env {
        args.push("--env".into());
        args.push(format!("{key}={value}"));
    }
    match config.hostname.as_deref().filter(|h| !h.is_empty()) {
        Some(hostname) => {
            args.push("--hostname".into());
            args.push(hostname.to_string());
        }
        None => {
            if current.is_some_and(|c| c.hostname.as_deref().is_some_and(|h| !h.is_empty())) {
                args.push("--hostname=".into());
            }
        }
    }
    args.push(format!("--activate={}", config.activate));
    args
}

/// The fields Colima will not change on an existing machine (it drops them with a warning and exits 0). None when the edit is possible.
pub fn fixed_field_change(current: &MachineConfig, config: &MachineConfig) -> Option<DeskError> {
    let mut fields: Vec<&str> = vec![];
    // `host` means whatever the host is: it matches a concrete architecture Colima wrote into the yaml.
    if config.arch != current.arch && !is_host(config.arch) && !is_host(current.arch) {
        fields.push("architecture");
    }
    if config.vm_type != current.vm_type {
        fields.push("VM type");
    }
    if config.runtime != current.runtime {
        fields.push("container runtime");
    }
    if config.mount_type != current.mount_type {
        fields.push("mount type");
    }
    if current.network_address && !config.network_address {
        fields.push("network address");
    }
    if config.disk_gib < current.disk_gib {
        fields.push("disk size (it cannot shrink)");
    }
    if fields.is_empty() {
        return None;
    }
    Some(
        DeskError::new(
            ErrorCode::InvalidInput,
            format!(
                "Colima cannot change the {} of an existing machine",
                fields.join(", ")
            ),
        )
        .with_recovery("Delete the machine and create it again with the new setting"),
    )
}

fn is_host(arch: MachineArch) -> bool {
    arch == MachineArch::Host
}
