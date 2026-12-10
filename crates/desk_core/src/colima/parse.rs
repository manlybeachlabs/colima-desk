// Adapted from colima-desktop's output parser (MIT, Miro Hudak) through Colima Desk's `ColimaOutputParser.swift`.
//! Reads what the `colima` CLI prints: `list --json`, `status --json`, `version`, logrus lines and the errors on stderr.

use desk_model::{
    ContainerRuntime, DeskError, DeskResult, ErrorCode, Machine, MachineStatus, MountType, VmType,
};
use serde::de::DeserializeOwned;
use serde::Deserialize;

/// Reads a word with the serde names of the model enums (`"docker"`, `"qemu"`, `"virtiofs"`).
pub(crate) fn word<T: DeserializeOwned>(text: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(text.to_string())).ok()
}

fn unexpected(what: &str) -> DeskError {
    DeskError::new(
        ErrorCode::CommandFailed,
        format!("Colima {what} printed something unexpected"),
    )
    .with_recovery("Update Colima and try again")
}

#[derive(Deserialize)]
struct ListEntry {
    name: String,
    status: String,
    arch: Option<String>,
    cpus: Option<u32>,
    memory: Option<i64>,
    disk: Option<i64>,
    runtime: Option<String>,
    address: Option<String>,
    #[serde(rename = "vmType")]
    vm_type: Option<String>,
    driver: Option<String>,
}

#[derive(Deserialize)]
struct StatusEntry {
    driver: Option<String>,
    arch: Option<String>,
    runtime: Option<String>,
    mount_type: Option<String>,
    docker_socket: Option<String>,
    kubernetes: Option<bool>,
    cpu: Option<u32>,
    memory: Option<i64>,
    disk: Option<i64>,
    ip_address: Option<String>,
}

/// `colima list --json`: one JSON object per line.
pub fn parse_list(output: &str) -> DeskResult<Vec<Machine>> {
    let mut machines = vec![];
    for raw in output.lines() {
        let line = raw.trim();
        if !line.starts_with('{') {
            continue;
        }
        let entry: ListEntry = serde_json::from_str(line).map_err(|_| unexpected("list"))?;
        let mut machine = Machine::new(entry.name, machine_status(&entry.status));
        machine.arch = entry.arch.unwrap_or_default();
        machine.cpus = entry.cpus.unwrap_or(0);
        machine.memory_bytes = entry.memory.unwrap_or(0);
        machine.disk_bytes = entry.disk.unwrap_or(0);
        machine.runtime = entry
            .runtime
            .as_deref()
            .and_then(word)
            .unwrap_or(ContainerRuntime::Docker);
        // Linux runs QEMU only; the yaml of the profile corrects this when it says otherwise.
        machine.vm_type =
            vm_type(entry.vm_type.as_deref().or(entry.driver.as_deref())).unwrap_or(VmType::Qemu);
        machine.address = entry.address.filter(|a| !a.is_empty());
        machines.push(machine);
    }
    Ok(machines)
}

/// `colima status --json` of a running machine, merged over the machine the list gave (or a fresh one).
pub fn parse_status(output: &str, name: &str, base: Option<Machine>) -> DeskResult<Machine> {
    let entry: StatusEntry = serde_json::from_str(output).map_err(|_| unexpected("status"))?;
    let mut machine = base.unwrap_or_else(|| Machine::new(name, MachineStatus::Running));
    machine.status = MachineStatus::Running;
    if let Some(arch) = entry.arch {
        machine.arch = arch;
    }
    if let Some(cpu) = entry.cpu {
        machine.cpus = cpu;
    }
    if let Some(memory) = entry.memory {
        machine.memory_bytes = memory;
    }
    if let Some(disk) = entry.disk {
        machine.disk_bytes = disk;
    }
    if let Some(runtime) = entry.runtime.as_deref().and_then(word) {
        machine.runtime = runtime;
    }
    if let Some(kind) = vm_type(entry.driver.as_deref()) {
        machine.vm_type = kind;
    }
    if let Some(mount) = entry.mount_type.as_deref().and_then(word::<MountType>) {
        machine.mount_type = mount;
    }
    machine.kubernetes = entry.kubernetes.unwrap_or(machine.kubernetes);
    machine.docker_socket = socket_path(entry.docker_socket.as_deref());
    if let Some(address) = entry.ip_address.filter(|a| !a.is_empty()) {
        machine.address = Some(address);
    }
    Ok(machine)
}

/// Colima's status words (`Running`, `Stopped`, `Broken`, ...).
pub fn machine_status(word: &str) -> MachineStatus {
    match word.to_lowercase().as_str() {
        "running" => MachineStatus::Running,
        "stopped" => MachineStatus::Stopped,
        "starting" => MachineStatus::Starting,
        "stopping" => MachineStatus::Stopping,
        _ => MachineStatus::Error,
    }
}

/// The VM type from Colima's driver text (`macOS Virtualization.Framework`, `QEMU`, `krunkit`).
pub fn vm_type(text: Option<&str>) -> Option<VmType> {
    let text = text?.to_lowercase();
    if text.is_empty() {
        None
    } else if text.contains("virtualization") || text == "vz" {
        Some(VmType::Vz)
    } else if text.contains("qemu") {
        Some(VmType::Qemu)
    } else if text.contains("krunkit") {
        Some(VmType::Krunkit)
    } else {
        None
    }
}

/// Whether stderr says the profile is not running (a state, not an error). Status prints `colima [profile=x] is not running`, ssh prints
/// `colima [profile=x] not running`.
pub fn is_not_running(stderr: &str) -> bool {
    stderr.contains("not running")
}

/// `colima version 0.10.3` → `0.10.3`.
pub fn parse_version(output: &str) -> Option<String> {
    let first = output.lines().next()?;
    first
        .strip_prefix("colima version ")
        .map(|v| v.trim().to_string())
}

fn socket_path(value: Option<&str>) -> Option<String> {
    let value = value.filter(|v| !v.is_empty())?;
    Some(value.strip_prefix("unix://").unwrap_or(value).to_string())
}

// MARK: Lines

/// The message of a logrus line (`time=… level=info msg="starting colima"`), or the trimmed line without one; none for blank lines.
pub fn log_message(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let Some(at) = trimmed.find("msg=") else {
        return Some(strip_brackets(trimmed));
    };
    let rest = &trimmed[at + 4..];
    if !rest.starts_with('"') {
        return Some(rest.chars().take_while(|c| *c != ' ').collect());
    }
    let mut message = String::new();
    let mut escaped = false;
    for c in rest.chars().skip(1) {
        if escaped {
            message.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            break;
        } else {
            message.push(c);
        }
    }
    Some(message)
}

/// `INFO[0000] starting colima` → `starting colima`.
fn strip_brackets(line: &str) -> String {
    for level in ["INFO", "WARN", "ERRO", "FATA", "DEBU"] {
        if let Some(rest) = line.strip_prefix(level) {
            if rest.starts_with('[') {
                if let Some(close) = line.find(']') {
                    return line[close + 1..].trim().to_string();
                }
            }
        }
    }
    line.to_string()
}

/// A fatal or error line: it ends the command and comes back as the error, so it is not also a progress line.
pub fn is_failure_line(line: &str) -> bool {
    line.contains("level=fatal")
        || line.contains("level=error")
        || line.starts_with("FATA")
        || line.starts_with("ERRO")
}

/// The most useful error message of stderr: the last fatal or error message, else the last line.
pub fn error_message(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().collect();
    if let Some(fatal) = lines.iter().rev().find(|l| is_failure_line(l)) {
        return log_message(fatal).unwrap_or_else(|| (*fatal).to_string());
    }
    lines
        .last()
        .and_then(|l| log_message(l))
        .unwrap_or_default()
}

/// The step of a machine operation one Colima line belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The Linux disk image download of a first create.
    Download,
    /// Creating, booting or stopping the VM (`context=vm`).
    Vm,
    /// The container runtime inside the VM.
    Docker,
    /// Colima downloads and installs Kubernetes (k3s) into the VM.
    KubernetesDownload,
    /// Kubernetes inside the VM.
    Kubernetes,
    /// Pointing docker commands at the machine.
    DockerCommands,
}

/// One Colima progress line, read: the words to show, the step it belongs to and a done fraction when the line has a percentage.
#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    pub text: String,
    pub step: Option<Step>,
    pub fraction: Option<f64>,
}

/// Reads one line Colima printed: its tidy words, its step and its fraction. None for blank lines and failure lines (those come back as the
/// error).
pub fn progress(line: &str) -> Option<Progress> {
    if is_failure_line(line) {
        return None;
    }
    let mut message = log_message(line)?;
    if message.is_empty() {
        return None;
    }
    // `docker context create` echoes the context's name alone before "Successfully created context": not words.
    let bare = line.trim();
    if bare.starts_with("colima") && !bare.contains(' ') && !bare.contains('=') {
        return None;
    }
    let context = context_value(line);
    // `INFO[0001] starting ...      context=vm`: the bracket form keeps the field in the message.
    if let Some(at) = message.find(" context=") {
        message = message[..at].trim().to_string();
    }
    let fraction = percentage(&message);
    let lower = message.to_lowercase();
    let kube = matches!(context.as_deref(), Some("kubernetes" | "k8s"));
    let step = if lower.starts_with("stopping") {
        // An edit or restart stops the machine first: those lines start no step of the start that follows.
        None
    } else if kube
        && (lower.starts_with("provisioning")
            || lower.contains("download")
            || lower.contains("installing")
            || lower.starts_with("loading oci images")
            || lower.starts_with("changing runtime"))
    {
        Some(Step::KubernetesDownload)
    } else if lower.contains("download")
        || lower.starts_with("decompressing")
        || (fraction.is_some() && context.is_none())
    {
        Some(Step::Download)
    } else if lower.contains("docker context")
        || lower.contains("setting up context")
        || lower.starts_with("successfully created context")
    {
        Some(Step::DockerCommands)
    } else if context.is_none() && is_lima_boot_line(&lower) {
        // Lima's own lines while the VM boots carry no `context=`.
        Some(Step::Vm)
    } else {
        match context.as_deref() {
            Some("vm") => Some(Step::Vm),
            Some("docker" | "containerd" | "incus") => Some(Step::Docker),
            Some("kubernetes" | "k8s") => Some(Step::Kubernetes),
            _ => None,
        }
    };
    let subject: Option<String> = match step {
        Some(Step::Download) => None,
        Some(Step::KubernetesDownload) => {
            (!lower.starts_with("loading")).then(|| "Kubernetes".to_string())
        }
        _ => match context.as_deref() {
            Some("vm") => Some("the machine".to_string()),
            _ if kube => Some("Kubernetes".to_string()),
            other => other.map(str::to_string),
        },
    };
    Some(Progress {
        text: plain_words(&tidy(&message, subject.as_deref())),
        step,
        fraction,
    })
}

/// Lima's boot lines: `Starting the instance …`, `[hostagent] …`, `( 1/5) 🕐 SSH connection`, `SSH Local Port`, `Resize instance …`, `READY.`
fn is_lima_boot_line(lower: &str) -> bool {
    lower.starts_with("starting the instance")
        || lower.starts_with("[hostagent]")
        || lower.starts_with('(')
        || lower.starts_with("ssh local port")
        || lower.starts_with("resize instance")
        || lower.starts_with("ready.")
}

/// Colima's and Lima's lines in plain words (no emoji, no `[hostagent]`, no "(essential)"):
/// `( 1/5) 🕐 SSH connection (essential)` → `Waiting for SSH connection (1 of 5)`, `READY. Run …` → `Machine ready`.
pub fn plain_words(text: &str) -> String {
    let mut line = text.trim().to_string();
    if line.to_lowercase().starts_with("[hostagent] ") {
        line = line["[hostagent] ".len()..].to_string();
    }
    if line.starts_with("READY.") {
        return "Machine ready".to_string();
    }
    if let Some((n, of, mark, what)) = lima_step_line(&line) {
        let what = what.replace("(essential)", "");
        let mut what = what.trim().to_string();
        what = upper_first(&what);
        let count = format!("({n} of {of})");
        if mark.contains('✅') {
            return format!("{what} ready {count}");
        }
        if mark.contains('❌') || mark.contains('⚠') {
            return format!("{what} failed {count}");
        }
        // "SSH connection" keeps its capitals; "User session …" reads "user session …" mid-sentence.
        let lowered = if what.chars().nth(1).is_some_and(char::is_lowercase) {
            let mut chars = what.chars();
            let first = chars
                .next()
                .map(|c| c.to_lowercase().to_string())
                .unwrap_or_default();
            first + chars.as_str()
        } else {
            what
        };
        return format!("Waiting for {lowered} {count}");
    }
    line = line.chars().filter(|c| !is_pictograph(*c)).collect();
    line = line.replace("  ", " ").trim().to_string();
    upper_first(&line)
}

/// `( 1/5) 🕐 SSH connection` → (1, 5, "🕐", "SSH connection").
fn lima_step_line(line: &str) -> Option<(String, String, String, String)> {
    let rest = line.strip_prefix('(')?.trim_start();
    let (n, rest) = split_digits(rest)?;
    let rest = rest.trim_start().strip_prefix('/')?.trim_start();
    let (of, rest) = split_digits(rest)?;
    let rest = rest.strip_prefix(')')?.trim_start();
    let (mark, what) = rest.split_once(char::is_whitespace)?;
    if mark.is_empty() {
        return None;
    }
    Some((
        n.to_string(),
        of.to_string(),
        mark.to_string(),
        what.trim_start().to_string(),
    ))
}

fn split_digits(text: &str) -> Option<(&str, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    (end > 0).then(|| text.split_at(end))
}

fn is_pictograph(c: char) -> bool {
    let v = c as u32;
    v == 0xFE0F
        || v == 0x200D
        || (0x2300..=0x23FF).contains(&v)
        || (0x2600..=0x27BF).contains(&v)
        || (0x2B00..=0x2BFF).contains(&v)
        || (0x1F000..=0x1FAFF).contains(&v)
}

fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// The `context=` value of a logrus line, none when it has none.
pub(crate) fn context_value(line: &str) -> Option<String> {
    let at = line.find(" context=")?;
    let rest = &line[at + " context=".len()..];
    if let Some(quoted) = rest.strip_prefix('"') {
        return Some(quoted.chars().take_while(|c| *c != '"').collect());
    }
    let value: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
    (!value.is_empty()).then_some(value)
}

/// The last percentage of a line (`42%`, `42.5 %`) as 0..=1; none without one.
pub(crate) fn percentage(text: &str) -> Option<f64> {
    let mut found = None;
    for (at, _) in text.match_indices('%') {
        let before = text[..at].strip_suffix(' ').unwrap_or(&text[..at]);
        let start = before
            .rfind(|c: char| !(c.is_ascii_digit() || c == '.'))
            .map(|i| i + 1)
            .unwrap_or(0);
        let number = &before[start..];
        let whole = number.split('.').next().unwrap_or("");
        if number.is_empty() || whole.is_empty() || whole.len() > 3 {
            continue;
        }
        if let Ok(value) = number.parse::<f64>() {
            if value <= 100.0 {
                found = Some(value / 100.0);
            }
        }
    }
    found
}

/// `provisioning ...` with subject `docker` → `Provisioning docker…`.
fn tidy(message: &str, subject: Option<&str>) -> String {
    let mut text = message.trim().to_string();
    if let Some(stripped) = text.strip_suffix("...") {
        text = stripped.trim().to_string();
        if let Some(subject) = subject.filter(|s| !s.is_empty()) {
            text.push(' ');
            text.push_str(subject);
        }
        text.push('…');
    }
    upper_first(&text)
}
