// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Install Colima (design `ux1-design`, O2; spec `docs/spec-install-colima.md`): what the probe of a host finds ([`ProbeFacts`]), the plan
//! of steps for it ([`plan`], the design's case table, pure), and the `Install` client that probes, plans and runs a step.
//!
//! Nothing here runs anything: the fake world answers from its file (`desk_fakes::install`), the live client is `desk_core::install`.
//! Every command in a plan is text a person can copy: what Copy Commands puts on the clipboard is what the button runs (the one
//! difference is how an administrator step is started: the page shows `sudo apt-get …`, the button runs the program itself with `pkexec`,
//! so the desktop's password dialog names it).
//!
//! Where the commands come from (read on 2026-12-11): Colima's README and `docs/INSTALL.md` (Homebrew, MacPorts, Nix, Mise, Arch AUR, the
//! release binary), Lima's installation page (the release tarball into a prefix) and Docker's static CLI downloads. apt, dnf and zypper
//! are not documented by Colima or Lima: there the package manager installs QEMU only, and Lima and Colima come from their releases.

use crate::{DeskError, DeskResult, EventStream, TargetId};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// The oldest Colima the engine adapter works with. (The adapter has no minimum of its own; this is the design's number, `0.6.0`.)
pub const MIN_COLIMA_VERSION: &str = "0.6.0";
/// Docker's static CLI that the no-package-manager route downloads (`download.docker.com/linux/static/stable/<arch>/docker-<v>.tgz`).
pub const DOCKER_CLI_VERSION: &str = "28.4.0";

/// Whether the person can be administrator on the host (`sudo -n true`, then `pkexec` for this computer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SudoFact {
    /// `sudo` works without a password (design case 12).
    #[default]
    Passwordless,
    /// `sudo` asks for a password (case 13: a terminal).
    AsksPassword,
    /// No sudo at all (case 10).
    No,
}

/// What `/dev/kvm` allows the person (design case 18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KvmFact {
    /// `/dev/kvm` exists and the person may use it.
    #[default]
    Usable,
    /// `/dev/kvm` exists, the person is not in the `kvm` group.
    NotInGroup,
    /// There is no `/dev/kvm`.
    Missing,
}

/// What the probe of a host finds. The defaults describe a healthy Ubuntu 24.04 on x86_64 with everything installed; a world file
/// (`"probe": { .. }`) says only what differs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProbeFacts {
    /// The system as `/etc/os-release` (or `sw_vers`) says: `ubuntu-24.04`, `fedora-41`, `macos-15.1`, `nixos-24.11`.
    pub os: String,
    /// `x86_64` or `aarch64` (`arm64` on a Mac is read as `aarch64`).
    pub arch: String,
    /// The package managers found with `command -v`, by program name: `apt-get`, `dnf`, `pacman`, `yay`, `paru`, `zypper`, `nix`, `brew`, `port`.
    pub package_managers: Vec<String>,
    pub sudo: SudoFact,
    /// `pkexec` and a polkit agent are there (this computer's desktop).
    pub pkexec: bool,
    pub kvm: KvmFact,
    /// `github.com` answers (a HEAD of the release URL).
    pub online: bool,
    /// Colima's version when it is installed; `None`: it is not.
    pub colima_version: Option<String>,
    /// Where `colima` was found (`/opt/homebrew/bin/colima`, `/nix/store/…`, `~/.local/bin/colima`): tells how it was installed.
    pub colima_path: Option<String>,
    pub lima: bool,
    /// A `qemu-system-*` program is there.
    pub qemu: bool,
    /// The `docker` command is there.
    pub docker_cli: bool,
    /// Its version, for the "already here" row (`28.4`).
    pub docker_version: Option<String>,
    /// A Mac that can use Krunkit (D-039).
    pub krunkit_eligible: bool,
    /// `~/.local/bin` is on the PATH of the person's shell.
    pub local_bin_on_path: bool,
    /// The person's shell (`bash`, `zsh`, `fish`), for the PATH line.
    pub shell: String,
    /// Only a fake world reads this: the id of a step that fails the first time it runs ("github.com could not be reached") and works
    /// when it is run again, so the failure and the retry can be drawn and tested. The live probe never sets it.
    pub fake_fail_once: Option<String>,
}

impl Default for ProbeFacts {
    fn default() -> Self {
        Self {
            os: "ubuntu-24.04".into(),
            arch: "x86_64".into(),
            package_managers: vec!["apt-get".into()],
            sudo: SudoFact::default(),
            pkexec: true,
            kvm: KvmFact::default(),
            online: true,
            colima_version: None,
            colima_path: None,
            lima: true,
            qemu: true,
            docker_cli: true,
            docker_version: Some("28.4".into()),
            krunkit_eligible: false,
            local_bin_on_path: true,
            shell: "bash".into(),
            fake_fail_once: None,
        }
    }
}

impl ProbeFacts {
    pub fn is_mac(&self) -> bool {
        self.os.starts_with("macos")
    }

    pub fn has(&self, program: &str) -> bool {
        self.package_managers.iter().any(|p| p == program)
    }

    fn os_id(&self) -> &str {
        self.os.split('-').next().unwrap_or("")
    }

    /// `Ubuntu 24.04`, `Fedora 41`, `macOS 15.1`.
    pub fn os_name(&self) -> String {
        let (id, version) = match self.os.split_once('-') {
            Some((i, v)) => (i, v),
            None => (self.os.as_str(), ""),
        };
        let name = match self.os.as_str() {
            s if s.starts_with("opensuse-tumbleweed") => "openSUSE Tumbleweed".to_string(),
            s if s.starts_with("opensuse-leap") => "openSUSE Leap".to_string(),
            _ => match id {
                "ubuntu" => "Ubuntu".into(),
                "debian" => "Debian".into(),
                "fedora" => "Fedora".into(),
                "arch" => "Arch Linux".into(),
                "nixos" => "NixOS".into(),
                "macos" => "macOS".into(),
                "rocky" => "Rocky Linux".into(),
                "almalinux" => "AlmaLinux".into(),
                "rhel" => "Red Hat Enterprise Linux".into(),
                "centos" => "CentOS".into(),
                other => other.to_string(),
            },
        };
        let version = match self.os.as_str() {
            s if s.starts_with("opensuse-leap-") => &s["opensuse-leap-".len()..],
            s if s.starts_with("opensuse-tumbleweed") => "",
            _ => version,
        };
        if version.is_empty() {
            name
        } else {
            format!("{name} {version}")
        }
    }

    /// RHEL, Rocky, Alma and CentOS: their `qemu-kvm` is not the program Lima looks for (design case 4b).
    pub fn is_rhel_family(&self) -> bool {
        matches!(self.os_id(), "rhel" | "rocky" | "almalinux" | "centos")
    }

    pub fn is_nixos(&self) -> bool {
        self.os_id() == "nixos"
    }
}

/// The latest releases the plan downloads (read at run time by the live client; the fake pins them).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseVersions {
    pub colima: String,
    pub lima: String,
}

impl Default for ReleaseVersions {
    fn default() -> Self {
        Self {
            colima: "0.10.3".into(),
            lima: "2.3.1".into(),
        }
    }
}

/// An SSH host the plan is for: its commands run over `ssh`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteHost {
    /// What the person calls it (`nas`).
    pub name: String,
    /// `user@host` as given to `ssh`.
    pub destination: String,
    pub port: Option<u16>,
    /// The connection is tagged prod: an administrator step asks twice.
    pub prod: bool,
}

/// What a plan depends on besides the probe.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlanContext {
    pub remote: Option<RemoteHost>,
    pub versions: ReleaseVersions,
    /// "Use Apple Virtualization instead": leave Krunkit out (D-039).
    pub skip_krunkit: bool,
}

/// How an administrator step is carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdminRoute {
    /// This computer: `pkexec <program> …`, the desktop's own dialog (case 11).
    Pkexec,
    /// `sudo -n <program> …` (over `ssh` on a host, case 12).
    SudoNoPassword,
    /// A terminal where the person types the password: `ssh -t host 'sudo …'` or `sudo …` (case 13, and no polkit agent).
    Terminal,
    /// No way to be administrator: the step is shown to copy ("ask an administrator", case 10).
    Blocked,
}

/// How the person can be administrator on the host the facts describe.
pub fn admin_route(facts: &ProbeFacts, remote: bool) -> AdminRoute {
    if !remote && facts.pkexec {
        return AdminRoute::Pkexec;
    }
    match facts.sudo {
        SudoFact::Passwordless => AdminRoute::SudoNoPassword,
        SudoFact::AsksPassword => AdminRoute::Terminal,
        SudoFact::No => AdminRoute::Blocked,
    }
}

/// How a step runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepRun {
    /// Nothing to run: it is there already.
    AlreadyThere,
    /// A shell script with the person's own rights; its text is the step's command.
    Script { script: String },
    /// An administrator program and its arguments (never a shell string, so the dialog names the program).
    Admin {
        program: String,
        args: Vec<String>,
        route: AdminRoute,
    },
    /// Only for the person to copy (Homebrew's own installer, a command for an administrator): the button never runs it.
    CopyOnly,
    /// Opened in a terminal window (the update of a Colima that is too old): the person watches it and types what it asks; the page waits
    /// for its end.
    Terminal { command: String },
}

/// One step of the plan: its words, its tag and the exact command (what Copy Commands copies and the button runs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallPlanStep {
    pub id: String,
    /// The step before it runs: "Install QEMU, which runs the machine".
    pub words: String,
    /// While it runs: "Installing QEMU…" / "Downloading Lima 2.3.1 and Colima 0.10.3…".
    pub running_words: String,
    /// When it is done: "QEMU installed".
    pub done_words: String,
    /// When it fails: "Could not download Lima and Colima".
    pub failed_words: String,
    /// `needs administrator`, `ask an administrator`, `about 1 minute`, `already there`, or a version.
    pub tag: Option<String>,
    /// What Copy Commands copies and the page shows (on a host the `ssh …` form).
    pub command: String,
    pub needs_admin: bool,
    /// A small grey line under the command.
    pub detail: Option<String>,
    /// The question before an administrator step on a host: "Install QEMU on nas as root?" (empty for any other step).
    pub ask: String,
    pub run: StepRun,
}

impl InstallPlanStep {
    pub fn already_there(&self) -> bool {
        self.run == StepRun::AlreadyThere
    }
    /// Whether the button runs it (not already there, not only to copy, and not blocked).
    pub fn runnable(&self) -> bool {
        match &self.run {
            StepRun::AlreadyThere | StepRun::CopyOnly => false,
            StepRun::Admin { route, .. } => *route != AdminRoute::Blocked,
            StepRun::Script { .. } | StepRun::Terminal { .. } => true,
        }
    }
    /// A step that runs in a terminal, where the person types a password.
    pub fn in_terminal(&self) -> bool {
        matches!(
            &self.run,
            StepRun::Admin {
                route: AdminRoute::Terminal,
                ..
            } | StepRun::Terminal { .. }
        )
    }
}

/// The design's case table, by what is wrong or which way installs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallCase {
    /// 1: macOS with Homebrew.
    MacBrew,
    /// 2: macOS, no Homebrew.
    MacNoBrew,
    /// 3: apt.
    Apt,
    /// 4: dnf.
    Dnf,
    /// 4b: RHEL, Rocky, Alma (dnf, but QEMU is not the one Lima looks for).
    Rhel,
    /// 5: pacman.
    Pacman,
    /// 6: zypper.
    Zypper,
    /// 7: Nix.
    Nix,
    /// 8: Homebrew on Linux.
    BrewLinux,
    /// 9: no package manager Colima Desk knows.
    NoManager,
    /// 14: Colima there, too old.
    TooOld,
    /// 15: Colima there, Lima missing.
    LimaMissing,
    /// 16: Colima there, QEMU missing.
    QemuMissing,
    /// 17: Colima there, the Docker command missing.
    DockerMissing,
    /// 19: github.com does not answer.
    Offline,
    /// Colima, Lima, QEMU and the Docker command are all there.
    Installed,
}

/// What the page's primary button is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Primary {
    /// Runs the steps (Install Colima, Install the Rest, Install Lima…).
    Install,
    /// Opens a terminal for the step that needs a password (Install in a Terminal…).
    InstallInTerminal,
    /// Opens the command that updates Colima in a terminal.
    UpdateInTerminal,
    /// Offline: look again.
    CheckAgain,
    /// Everything is there: nothing to install.
    None,
}

/// The steps for a host, in order, and the words around them.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct InstallPlan {
    pub case: Option<InstallCase>,
    /// `Colima is not installed`, `Colima is not installed on nas`, `Colima 0.5.6 is too old`.
    pub title: String,
    /// The line under the title.
    pub line: String,
    pub primary: Option<Primary>,
    pub primary_label: String,
    /// A grey line under the steps ("Checksums are checked before anything is moved into place.").
    pub foot: Option<String>,
    /// The command that updates a Colima that is too old.
    pub update_command: Option<String>,
    pub steps: Vec<InstallPlanStep>,
}

impl InstallPlan {
    pub fn primary(&self) -> Primary {
        self.primary.unwrap_or(Primary::None)
    }
    /// The steps the button runs, in order, with their index in `steps`.
    pub fn runnable(&self) -> Vec<(usize, &InstallPlanStep)> {
        self.steps
            .iter()
            .enumerate()
            .filter(|(_, s)| s.runnable())
            .collect()
    }
    pub fn first_admin(&self) -> Option<(usize, &InstallPlanStep)> {
        self.runnable().into_iter().find(|(_, s)| s.needs_admin)
    }
    /// What Copy Commands puts on the clipboard: every step that is not there already, a `#` line naming it, then its command.
    pub fn commands_text(&self) -> String {
        let mut out = String::new();
        let mut n = 0;
        for step in &self.steps {
            n += 1;
            if step.already_there() {
                continue;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("# Step {n}: {}\n{}\n", step.words, step.command));
        }
        out
    }
}

// MARK: Versions

/// `0.10.3` or `v0.10.3` as numbers; `None` when it is not a version.
pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let t = text.trim().trim_start_matches('v');
    let mut parts = t.split(|c: char| !c.is_ascii_digit());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

/// Colima older than [`MIN_COLIMA_VERSION`].
pub fn colima_too_old(version: &str) -> bool {
    match (parse_version(version), parse_version(MIN_COLIMA_VERSION)) {
        (Some(have), Some(need)) => have < need,
        _ => false,
    }
}

// MARK: The plan

fn quote(script: &str) -> String {
    format!("'{}'", script.replace('\'', r"'\''"))
}

fn ssh_prefix(remote: &RemoteHost, tty: bool) -> String {
    let mut s = String::from("ssh");
    if tty {
        s.push_str(" -t");
    }
    if let Some(p) = remote.port {
        s.push_str(&format!(" -p {p}"));
    }
    s.push(' ');
    s.push_str(&remote.destination);
    s
}

/// Which package manager installs QEMU or the tools, in the design's order of preference.
fn manager(facts: &ProbeFacts) -> Option<&'static str> {
    if facts.is_mac() {
        return Some(if facts.has("brew") { "brew" } else { "none" });
    }
    if facts.is_nixos() && facts.has("nix") {
        return Some("nix");
    }
    for m in ["apt-get", "dnf", "pacman", "zypper"] {
        if facts.has(m) {
            return Some(match m {
                "apt-get" => "apt-get",
                "dnf" => "dnf",
                "pacman" => "pacman",
                _ => "zypper",
            });
        }
    }
    if facts.has("nix") {
        return Some("nix");
    }
    if facts.has("brew") {
        return Some("brew");
    }
    None
}

fn qemu_packages(manager: &str, arch: &str) -> Option<(&'static str, &'static [&'static str])> {
    let arm = arch == "aarch64";
    Some(match (manager, arm) {
        ("apt-get", false) => (
            "/usr/bin/apt-get",
            &["install", "-y", "qemu-system-x86", "qemu-utils"][..],
        ),
        ("apt-get", true) => (
            "/usr/bin/apt-get",
            &[
                "install",
                "-y",
                "qemu-system-arm",
                "qemu-efi-aarch64",
                "qemu-utils",
            ][..],
        ),
        ("dnf", _) => (
            "/usr/bin/dnf",
            &["install", "-y", "qemu-kvm", "qemu-img"][..],
        ),
        ("pacman", _) => ("/usr/bin/pacman", &["-S", "--needed", "qemu-full"][..]),
        ("zypper", false) => (
            "/usr/bin/zypper",
            &["install", "-y", "qemu-x86", "qemu-tools"][..],
        ),
        ("zypper", true) => (
            "/usr/bin/zypper",
            &[
                "install",
                "-y",
                "qemu-arm",
                "qemu-uefi-aarch64",
                "qemu-tools",
            ][..],
        ),
        _ => return None,
    })
}

fn is_arm(facts: &ProbeFacts) -> bool {
    facts.arch == "aarch64" || facts.arch == "arm64"
}

/// The release file names: Colima's `colima-Linux-x86_64`, `colima-Darwin-arm64`; Lima's `lima-2.3.1-Linux-aarch64.tar.gz`.
fn release_names(facts: &ProbeFacts, v: &ReleaseVersions) -> (String, String, String) {
    let arm = is_arm(facts);
    let (os, colima_arch, lima_arch) = if facts.is_mac() {
        (
            "Darwin",
            if arm { "arm64" } else { "x86_64" },
            if arm { "arm64" } else { "x86_64" },
        )
    } else {
        (
            "Linux",
            if arm { "aarch64" } else { "x86_64" },
            if arm { "aarch64" } else { "x86_64" },
        )
    };
    (
        format!("colima-{os}-{colima_arch}"),
        format!("lima-{}-{os}-{lima_arch}.tar.gz", v.lima),
        format!("{os}-{colima_arch}"),
    )
}

/// The checksum command: `sha256sum` on Linux, `shasum -a 256` on macOS.
fn sum(facts: &ProbeFacts) -> &'static str {
    if facts.is_mac() {
        "shasum -a 256"
    } else {
        "sha256sum"
    }
}

fn lima_script(facts: &ProbeFacts, v: &ReleaseVersions) -> String {
    let (_, lima_file, _) = release_names(facts, v);
    let base = format!(
        "https://github.com/lima-vm/lima/releases/download/v{}",
        v.lima
    );
    let sum = sum(facts);
    format!(
        "(cd \"$(mktemp -d)\" && \\\n  curl -fsSLO {base}/{lima_file} && \\\n  curl -fsSLO {base}/SHA256SUMS && \\\n  grep -F \"  {lima_file}\" SHA256SUMS | {sum} -c - && \\\n  mkdir -p ~/.local && tar -C ~/.local -xzf {lima_file})"
    )
}

fn colima_script(facts: &ProbeFacts, v: &ReleaseVersions) -> String {
    let (colima_file, _, _) = release_names(facts, v);
    let base = format!(
        "https://github.com/abiosoft/colima/releases/download/v{}",
        v.colima
    );
    let sum = sum(facts);
    format!(
        "(cd \"$(mktemp -d)\" && \\\n  curl -fsSLO {base}/{colima_file} && \\\n  curl -fsSLO {base}/{colima_file}.sha256sum && \\\n  {sum} -c {colima_file}.sha256sum && \\\n  mkdir -p ~/.local/bin && install -m 755 {colima_file} ~/.local/bin/colima)"
    )
}

fn docker_script(facts: &ProbeFacts) -> String {
    let arch = if is_arm(facts) { "aarch64" } else { "x86_64" };
    let os = if facts.is_mac() { "mac" } else { "linux" };
    let file = format!("docker-{DOCKER_CLI_VERSION}.tgz");
    let base = format!("https://download.docker.com/{os}/static/stable/{arch}");
    let sum = sum(facts);
    format!(
        "(cd \"$(mktemp -d)\" && \\\n  curl -fsSLO {base}/{file} && \\\n  curl -fsSL {base}/{file}.sha256 -o {file}.sha256 && \\\n  {sum} -c {file}.sha256 && \\\n  mkdir -p ~/.local/bin && tar -xzf {file} --strip-components=1 -C ~/.local/bin docker/docker)"
    )
}

/// A script step: on a host its command is the `ssh` form.
#[allow(clippy::too_many_arguments)]
fn script_step(
    id: &str,
    words: &str,
    running: &str,
    done: &str,
    failed: &str,
    tag: Option<&str>,
    script: String,
    remote: Option<&RemoteHost>,
) -> InstallPlanStep {
    let command = match remote {
        Some(r) => format!("{} {}", ssh_prefix(r, false), quote(&script)),
        None => script.clone(),
    };
    InstallPlanStep {
        id: id.into(),
        words: words.into(),
        running_words: running.into(),
        done_words: done.into(),
        failed_words: failed.into(),
        tag: tag.map(String::from),
        command,
        needs_admin: false,
        detail: None,
        ask: String::new(),
        run: StepRun::Script { script },
    }
}

/// An administrator step: the page shows `sudo <program> <args>` (on a host `ssh [-t] dest 'sudo …'`), the button runs the program.
#[allow(clippy::too_many_arguments)]
fn admin_step(
    id: &str,
    subject: &str,
    words: &str,
    running: &str,
    done: &str,
    failed: &str,
    program: &str,
    args: &[&str],
    facts: &ProbeFacts,
    remote: Option<&RemoteHost>,
) -> InstallPlanStep {
    let route = admin_route(facts, remote.is_some());
    let name = program.rsplit('/').next().unwrap_or(program);
    let sudo = format!("sudo {name} {}", args.join(" "));
    let command = match remote {
        Some(r) => format!(
            "{} {}",
            ssh_prefix(r, route == AdminRoute::Terminal),
            quote(&sudo)
        ),
        None => sudo,
    };
    let (tag, detail) = match route {
        AdminRoute::Blocked => (
            "ask an administrator",
            Some(match remote {
                Some(r) => format!(
                    "You cannot use sudo on {}. Send this line to the person who looks after it.",
                    r.name
                ),
                None => "You cannot use sudo on this computer. Send this line to the person who looks after it.".to_string(),
            }),
        ),
        AdminRoute::Terminal => (
            "needs administrator",
            Some(match remote {
                Some(r) => format!(
                    "{} asks for the password of {}. Colima Desk opens a terminal for it, then goes on by itself.",
                    r.name,
                    r.destination.split('@').next().unwrap_or(&r.destination)
                ),
                None => "This computer asks for your password. Colima Desk opens a terminal for it, then goes on by itself.".to_string(),
            }),
        ),
        _ => ("needs administrator", None),
    };
    InstallPlanStep {
        id: id.into(),
        words: words.into(),
        running_words: running.into(),
        done_words: done.into(),
        failed_words: failed.into(),
        tag: Some(tag.into()),
        command,
        needs_admin: true,
        detail,
        ask: match remote {
            Some(r) => format!("{subject} on {} as root?", r.name),
            None => String::new(),
        },
        run: StepRun::Admin {
            program: program.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            route,
        },
    }
}

fn copy_only(id: &str, words: &str, command: &str, detail: Option<&str>) -> InstallPlanStep {
    InstallPlanStep {
        id: id.into(),
        words: words.into(),
        running_words: words.into(),
        done_words: words.into(),
        failed_words: words.into(),
        tag: None,
        command: command.into(),
        needs_admin: false,
        detail: detail.map(String::from),
        ask: String::new(),
        run: StepRun::CopyOnly,
    }
}

fn already(id: &str, words: &str, tag: Option<String>) -> InstallPlanStep {
    InstallPlanStep {
        id: id.into(),
        words: words.into(),
        running_words: words.into(),
        done_words: words.into(),
        failed_words: words.into(),
        tag,
        command: String::new(),
        needs_admin: false,
        detail: None,
        ask: String::new(),
        run: StepRun::AlreadyThere,
    }
}

/// How Colima was installed, from where it is.
fn update_command(facts: &ProbeFacts, ctx: &PlanContext) -> String {
    let path = facts.colima_path.as_deref().unwrap_or("");
    if path.contains("/nix/store") || path.contains("/.nix-profile") {
        "nix-env -uA nixpkgs.colima".into()
    } else if path.starts_with("/opt/homebrew")
        || path.contains("linuxbrew")
        || path.starts_with("/usr/local/Cellar")
        || (facts.is_mac() && path.is_empty())
    {
        "brew upgrade colima".into()
    } else if path.contains("/.local/bin") {
        colima_script(facts, &ctx.versions)
    } else if facts.has("yay") || facts.has("paru") {
        format!(
            "{} -S colima-bin",
            if facts.has("yay") { "yay" } else { "paru" }
        )
    } else {
        colima_script(facts, &ctx.versions)
    }
}

fn facts_line(facts: &ProbeFacts, ctx: &PlanContext) -> String {
    let remote = ctx.remote.is_some();
    let pm = match manager(facts) {
        Some("apt-get") => "apt found".to_string(),
        Some("dnf") => "dnf found".to_string(),
        Some("pacman") if facts.has("yay") || facts.has("paru") => format!(
            "pacman found ({} found)",
            if facts.has("yay") { "yay" } else { "paru" }
        ),
        Some("pacman") => "pacman found".to_string(),
        Some("zypper") => "zypper found".to_string(),
        Some("nix") => "Nix found".to_string(),
        Some("brew") => "Homebrew found".to_string(),
        _ => "no package manager Colima Desk knows".to_string(),
    };
    let sudo = match (facts.sudo, remote, facts.pkexec) {
        (SudoFact::Passwordless, true, _) => "sudo works",
        (SudoFact::Passwordless, false, _) | (_, false, true) => "you can use sudo",
        (SudoFact::AsksPassword, _, _) => "sudo asks for a password",
        (SudoFact::No, _, _) => "you cannot use sudo here",
    };
    format!("{} · {} · {pm} · {sudo}", facts.os_name(), facts.arch)
}

/// The plan for a host: the design's case table. Pure: the same facts give the same plan.
pub fn plan(facts: &ProbeFacts, ctx: &PlanContext) -> InstallPlan {
    let remote = ctx.remote.as_ref();
    let v = &ctx.versions;
    let on = remote
        .map(|r| format!(" on {}", r.name))
        .unwrap_or_default();
    let mac = facts.is_mac();
    let colima_here = facts.colima_version.is_some();
    let mgr = manager(facts);
    let mut steps: Vec<InstallPlanStep> = vec![];
    let mut case;
    let mut line: String;
    let mut foot: Option<String> = None;
    let mut primary_label = format!("Install Colima{on}");

    let lima_colima_step = |lima: bool, colima: bool| -> InstallPlanStep {
        let (words, running, done, failed) = match (lima, colima) {
            (true, true) => (
                format!(
                    "Install Lima {} and Colima {} into ~/.local{on}",
                    v.lima, v.colima
                ),
                format!("Downloading Lima {} and Colima {}…", v.lima, v.colima),
                format!("Lima {} and Colima {} installed", v.lima, v.colima),
                "Could not download Lima and Colima".to_string(),
            ),
            (true, false) => (
                format!("Install Lima {} into ~/.local{on}", v.lima),
                format!("Downloading Lima {}…", v.lima),
                format!("Lima {} installed", v.lima),
                "Could not download Lima".to_string(),
            ),
            _ => (
                format!("Install Colima {} into ~/.local{on}", v.colima),
                format!("Downloading Colima {}…", v.colima),
                format!("Colima {} installed", v.colima),
                "Could not download Colima".to_string(),
            ),
        };
        let mut script = String::new();
        if lima {
            script.push_str(&lima_script(facts, v));
        }
        if colima {
            if !script.is_empty() {
                script.push('\n');
            }
            script.push_str(&colima_script(facts, v));
        }
        let id = match (lima, colima) {
            (true, true) => "lima-colima",
            (true, false) => "lima",
            _ => "colima",
        };
        script_step(
            id,
            &words,
            &running,
            &done,
            &failed,
            Some("about 1 minute"),
            script,
            remote,
        )
    };
    let docker_step = || -> InstallPlanStep {
        if facts.docker_cli {
            let tag = facts.docker_version.as_ref().map(|v| format!("docker {v}"));
            already(
                "docker",
                &match remote {
                    Some(r) => format!("Docker is already on {}", r.name),
                    None => "The Docker command is already here".to_string(),
                },
                tag,
            )
        } else {
            script_step(
                "docker",
                &format!("Install the Docker command into ~/.local/bin{on}"),
                "Downloading the Docker command…",
                "Docker command installed",
                "Could not download the Docker command",
                Some("about 1 minute"),
                docker_script(facts),
                remote,
            )
        }
    };
    let kvm_step = |steps: &mut Vec<InstallPlanStep>| {
        if !mac && facts.kvm == KvmFact::NotInGroup {
            steps.push(admin_step(
                "kvm",
                "Add your account to the kvm group",
                "Let your account use KVM, so machines run fast",
                "Adding you to the kvm group…",
                "Added to the kvm group",
                "Could not add you to the kvm group",
                "/usr/sbin/usermod",
                &["-aG", "kvm", "$USER"],
                facts,
                remote,
            ));
        }
    };
    let qemu_step = |manager: &str| -> Option<InstallPlanStep> {
        let (program, args) = qemu_packages(manager, &facts.arch)?;
        Some(admin_step(
            "qemu",
            "Install QEMU",
            &format!("Install QEMU, which runs the machine{on}"),
            "Installing QEMU…",
            "QEMU installed",
            "Could not install QEMU",
            program,
            args,
            facts,
            remote,
        ))
    };
    let qemu_present = || -> InstallPlanStep { already("qemu", "QEMU is already here", None) };

    // The state of Colima itself decides the case first.
    let too_old = facts.colima_version.as_deref().is_some_and(colima_too_old);
    let linux_needs_qemu = !mac && !facts.qemu;

    if colima_here && !too_old && facts.lima && !linux_needs_qemu && facts.docker_cli {
        return InstallPlan {
            case: Some(InstallCase::Installed),
            title: format!("Colima is installed{on}"),
            line: format!(
                "Colima {} is here.",
                facts.colima_version.clone().unwrap_or_default()
            ),
            primary: Some(Primary::None),
            primary_label: String::new(),
            foot: None,
            update_command: None,
            steps: vec![],
        };
    }

    if too_old {
        case = InstallCase::TooOld;
        let have = facts.colima_version.clone().unwrap_or_default();
        let cmd = update_command(facts, ctx);
        line = format!(
            "Colima Desk needs Colima {MIN_COLIMA_VERSION} or newer. Your machines and their containers stay as they are."
        );
        let shown = match remote {
            Some(r) => format!("{} {}", ssh_prefix(r, true), quote(&cmd)),
            None => cmd.clone(),
        };
        let via = if cmd.starts_with("brew ") {
            " with Homebrew"
        } else if cmd.starts_with("nix-env") {
            " with Nix"
        } else {
            ""
        };
        let mut step = copy_only(
            "update",
            &format!("Update Colima{via}{on}"),
            &shown,
            Some("Colima Desk never updates a tool by itself. The command opens in a terminal."),
        );
        step.run = StepRun::Terminal {
            command: shown.clone(),
        };
        steps.push(step);
        return InstallPlan {
            case: Some(case),
            title: format!("Colima {have} is too old"),
            line,
            primary: Some(Primary::UpdateInTerminal),
            primary_label: "Update in Terminal…".into(),
            foot: None,
            update_command: Some(shown),
            steps,
        };
    }

    // Colima there, one part missing: only that part.
    if colima_here {
        if !facts.lima {
            case = InstallCase::LimaMissing;
            line = "Colima is here but Lima, which runs its machines, is not.".into();
            primary_label = "Install Lima".into();
            match mgr {
                Some("brew") => steps.push(script_step(
                    "lima",
                    &format!("Install Lima{on}"),
                    "Installing Lima…",
                    "Lima installed",
                    "Could not install Lima",
                    Some("about 1 minute"),
                    "brew install lima".into(),
                    remote,
                )),
                Some("nix") => steps.push(script_step(
                    "lima",
                    &format!("Install Lima{on}"),
                    "Installing Lima…",
                    "Lima installed",
                    "Could not install Lima",
                    Some("about 1 minute"),
                    "nix-env -iA nixpkgs.lima".into(),
                    remote,
                )),
                _ => steps.push(lima_colima_step(true, false)),
            }
        } else if linux_needs_qemu {
            case = InstallCase::QemuMissing;
            line = "QEMU, which runs the machine, is not installed.".into();
            primary_label = "Install QEMU".into();
            match mgr.and_then(|m| if m == "brew" { Some(()) } else { None }) {
                Some(()) => steps.push(script_step(
                    "qemu",
                    &format!("Install QEMU, which runs the machine{on}"),
                    "Installing QEMU…",
                    "QEMU installed",
                    "Could not install QEMU",
                    Some("about 1 minute"),
                    "brew install qemu".into(),
                    remote,
                )),
                None => match mgr.and_then(qemu_step) {
                    Some(s) => steps.push(s),
                    None => {
                        steps.push(copy_only(
                            "qemu",
                            "QEMU is needed and must come from your system's packages",
                            "",
                            Some("QEMU is needed and must come from your system's packages."),
                        ));
                    }
                },
            }
            kvm_step(&mut steps);
        } else {
            case = InstallCase::DockerMissing;
            line = "The docker command is missing; Colima needs it for the Docker runtime.".into();
            primary_label = "Install the Docker Command".into();
            match mgr {
                Some("brew") => steps.push(script_step(
                    "docker",
                    &format!("Install the Docker command{on}"),
                    "Installing the Docker command…",
                    "Docker command installed",
                    "Could not install the Docker command",
                    Some("about 1 minute"),
                    "brew install docker".into(),
                    remote,
                )),
                _ => steps.push(docker_step()),
            }
        }
    } else {
        // Colima is not there: the package manager's route.
        match mgr {
            Some("brew") if mac => {
                case = InstallCase::MacBrew;
                line = "Homebrew is on this Mac, so one command adds it.".into();
                let krunkit = facts.krunkit_eligible && !ctx.skip_krunkit;
                let mut tools = String::from("brew install colima docker");
                if krunkit {
                    tools.push_str(" krunkit");
                }
                let title = if krunkit {
                    format!("Install Colima, the Docker command and Krunkit with Homebrew{on}")
                } else {
                    format!("Install Colima and the Docker command with Homebrew{on}")
                };
                steps.push(script_step(
                    "brew",
                    &title,
                    "Installing with Homebrew…",
                    "Colima installed",
                    "Homebrew could not install Colima",
                    Some("about 1 minute"),
                    tools,
                    remote,
                ));
                // The Krunkit sentence is the step's own note (the page makes "Use Apple Virtualization instead" a link).
                if krunkit {
                    if let Some(step) = steps.last_mut() {
                        step.detail = Some("Krunkit is there because this Mac can use it: memory goes back to the Mac when a machine is idle. Use Apple Virtualization instead leaves it out.".into());
                    }
                }
            }
            Some("none") if mac => {
                case = InstallCase::MacNoBrew;
                line = "Homebrew is not on this Mac.".into();
                primary_label = "Install without Homebrew".into();
                steps.push(copy_only(
                    "homebrew",
                    "Or install Homebrew first (its own line, to copy)",
                    "/bin/bash -c \"$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)\"",
                    Some("Colima Desk never runs a downloaded script. Copy this line into Terminal if you want Homebrew, then press Check Again."),
                ));
                steps.push(lima_colima_step(!facts.lima, true));
                steps.push(docker_step());
            }
            Some("nix") => {
                case = InstallCase::Nix;
                let channel = if facts.is_nixos() { "nixos" } else { "nixpkgs" };
                steps.push(script_step(
                    "nix",
                    &format!("Install Colima{on} with Nix"),
                    "Installing with Nix…",
                    "Colima installed",
                    "Nix could not install Colima",
                    Some("about 1 minute"),
                    format!("nix-env -iA {channel}.colima {channel}.docker-client"),
                    remote,
                ));
                line =
                    "Nix found, and nixpkgs' Colima brings Lima, QEMU and docker with it.".into();
            }
            Some("brew") => {
                case = InstallCase::BrewLinux;
                line = "Homebrew found.".into();
                steps.push(script_step(
                    "brew",
                    &format!("Install Colima{on} with Homebrew"),
                    "Installing with Homebrew…",
                    "Colima installed",
                    "Homebrew could not install Colima",
                    Some("about 1 minute"),
                    "brew install colima docker qemu".into(),
                    remote,
                ));
                kvm_step(&mut steps);
            }
            Some("dnf") if facts.is_rhel_family() => {
                case = InstallCase::Rhel;
                line = "This system's QEMU is not the one Lima looks for.".into();
                primary_label = "Install Lima and Colima".into();
                steps.push(copy_only(
                    "qemu",
                    "QEMU: install it yourself (Colima's install page says how)",
                    "https://github.com/abiosoft/colima#installation",
                    Some("Red Hat's qemu-kvm is not the qemu-system program Lima looks for, so Colima Desk does not install it."),
                ));
                steps.push(lima_colima_step(!facts.lima, true));
                steps.push(docker_step());
                kvm_step(&mut steps);
            }
            Some(m @ ("apt-get" | "dnf" | "zypper")) => {
                case = match m {
                    "apt-get" => InstallCase::Apt,
                    "dnf" => InstallCase::Dnf,
                    _ => InstallCase::Zypper,
                };
                line = facts_line(facts, ctx);
                if facts.qemu {
                    steps.push(qemu_present());
                } else if let Some(s) = qemu_step(m) {
                    steps.push(s);
                }
                steps.push(lima_colima_step(!facts.lima, true));
                steps.push(docker_step());
                kvm_step(&mut steps);
            }
            Some("pacman") => {
                case = InstallCase::Pacman;
                line = facts_line(facts, ctx);
                let helper = if facts.has("yay") {
                    Some("yay")
                } else if facts.has("paru") {
                    Some("paru")
                } else {
                    None
                };
                if let Some(h) = helper {
                    // Colima's documented Arch route.
                    steps.push(admin_step(
                        "qemu",
                        "Install QEMU and Docker",
                        &format!("Install QEMU and Docker{on}"),
                        "Installing QEMU and Docker…",
                        "QEMU and Docker installed",
                        "Could not install QEMU and Docker",
                        "/usr/bin/pacman",
                        &["-S", "--needed", "qemu-full", "docker"],
                        facts,
                        remote,
                    ));
                    steps.push(script_step(
                        "lima-colima",
                        &format!("Install Lima and Colima from the AUR{on}"),
                        "Building Lima and Colima…",
                        "Lima and Colima installed",
                        "Could not install Lima and Colima",
                        Some("about 2 minutes"),
                        format!("{h} -S lima-bin colima-bin"),
                        remote,
                    ));
                } else {
                    if facts.qemu {
                        steps.push(qemu_present());
                    } else if let Some(s) = qemu_step("pacman") {
                        steps.push(s);
                    }
                    steps.push(lima_colima_step(!facts.lima, true));
                    steps.push(docker_step());
                }
                kvm_step(&mut steps);
            }
            _ => {
                case = InstallCase::NoManager;
                line = if mac {
                    "Homebrew is not on this Mac.".into()
                } else {
                    "No package manager Colima Desk knows.".to_string()
                };
                primary_label = "Install Lima and Colima".into();
                if !mac {
                    steps.push(copy_only(
                        "qemu",
                        "QEMU: install it with your system's packages",
                        "",
                        Some("QEMU is needed and must come from your system's packages."),
                    ));
                }
                steps.push(lima_colima_step(!facts.lima, true));
                steps.push(docker_step());
                kvm_step(&mut steps);
            }
        }
    }
    // What the button is, by what the steps need.
    let runnable: Vec<&InstallPlanStep> = steps.iter().filter(|s| s.runnable()).collect();
    let blocked = steps.iter().any(|s| {
        matches!(
            &s.run,
            StepRun::Admin {
                route: AdminRoute::Blocked,
                ..
            }
        )
    });
    let terminal = steps.iter().any(|s| s.in_terminal());
    let mut primary = Primary::Install;
    if terminal && !blocked {
        primary = Primary::InstallInTerminal;
        primary_label = "Install in a Terminal…".into();
    } else if blocked {
        primary_label = "Install the Rest".into();
        foot = Some(
            "Colima can start a machine once QEMU is there. Check Again finds it.".to_string(),
        );
    }
    if runnable.is_empty() {
        // Nothing the button can run (only commands to copy): Check Again is the button.
        primary = Primary::CheckAgain;
        primary_label = "Check Again".into();
    }
    if !facts.online && !runnable.is_empty() {
        line = "Colima Desk cannot reach github.com.".to_string();
        primary = Primary::CheckAgain;
        primary_label = "Check Again".into();
        foot = Some("Copy Commands to run them later, then press Check Again.".into());
        case = InstallCase::Offline;
    }
    let lead = "Colima runs the Linux machines that hold your containers.";
    let full_line = match case {
        InstallCase::Offline => line,
        InstallCase::LimaMissing | InstallCase::QemuMissing | InstallCase::DockerMissing => line,
        _ => format!("{lead} {line}"),
    };
    let title = match case {
        InstallCase::LimaMissing | InstallCase::QemuMissing | InstallCase::DockerMissing => {
            format!("Colima needs one more tool{on}")
        }
        _ => format!("Colima is not installed{on}"),
    };
    InstallPlan {
        case: Some(case),
        title,
        line: full_line,
        primary: Some(primary),
        primary_label,
        foot,
        update_command: None,
        steps,
    }
}

// MARK: Running

/// What a running step reports.
#[derive(Debug, Clone, PartialEq)]
pub enum InstallEvent {
    /// A line the step's command printed.
    Output(String),
    /// A download's progress, 0.0 to 1.0.
    Progress(f32),
}

/// Install Colima on this computer or an SSH host: probe it, plan the steps, run one step, cancel. Every call says "Not built yet" until a
/// client (the fake world, `desk_core::install`) overrides it.
///
/// Next consumer: the install page (`desk_ui::install`) on Machines, the first run and the Connections detail.
#[async_trait]
pub trait Install: Send + Sync {
    /// What the host `target` has (OS, package managers, sudo, Colima, Lima, QEMU, Docker command, KVM, network). `None`: this computer.
    async fn probe(&self, _target: Option<&TargetId>) -> DeskResult<ProbeFacts> {
        Err(DeskError::not_built_yet())
    }
    /// The latest Colima and Lima releases (read at run time; a fake world pins them).
    async fn latest_versions(&self) -> DeskResult<ReleaseVersions> {
        Ok(ReleaseVersions::default())
    }
    /// Runs one step; its output and progress come on the stream, which ends when the step ends (an error is the last item).
    async fn run_step(
        &self,
        _target: Option<&TargetId>,
        _step: &InstallPlanStep,
    ) -> DeskResult<EventStream<InstallEvent>> {
        Err(DeskError::not_built_yet())
    }
    /// Stops the step that is running (and so the steps after it).
    async fn cancel(&self, _target: Option<&TargetId>) -> DeskResult<()> {
        Err(DeskError::not_built_yet())
    }
}
