//! Tests of the install plan (the design's case table), the probe parse and the command line of every kind of step. Nothing here runs a
//! step: the real install is never run by a test.

use super::exec::{launch_for, ssh_args, Launch};
use super::probe;
use crate::ssh::SshEndpoint;
use desk_model::*;

fn facts(os: &str, arch: &str, managers: &[&str]) -> ProbeFacts {
    ProbeFacts {
        os: os.into(),
        arch: arch.into(),
        package_managers: managers.iter().map(|m| m.to_string()).collect(),
        lima: false,
        qemu: false,
        docker_cli: true,
        docker_version: Some("28.4".into()),
        ..ProbeFacts::default()
    }
}

fn host(name: &str, prod: bool) -> RemoteHost {
    RemoteHost {
        name: name.into(),
        destination: format!("deploy@{name}"),
        port: None,
        prod,
    }
}

fn plan_of(f: &ProbeFacts) -> InstallPlan {
    plan(f, &PlanContext::default())
}

fn remote_plan(f: &ProbeFacts, name: &str, prod: bool) -> InstallPlan {
    plan(
        f,
        &PlanContext {
            remote: Some(host(name, prod)),
            ..PlanContext::default()
        },
    )
}

fn ids(p: &InstallPlan) -> Vec<&str> {
    p.steps.iter().map(|s| s.id.as_str()).collect()
}

#[test]
fn install_s01_the_apt_plan_says_what_is_found_and_shows_every_command() {
    let p = plan_of(&facts("ubuntu-24.04", "x86_64", &["apt-get"]));
    assert_eq!(p.case, Some(InstallCase::Apt));
    assert_eq!(p.title, "Colima is not installed");
    assert_eq!(
        p.line,
        "Colima runs the Linux machines that hold your containers. Ubuntu 24.04 · x86_64 · apt found · you can use sudo"
    );
    assert_eq!(p.primary_label, "Install Colima");
    assert_eq!(ids(&p), ["qemu", "lima-colima", "docker"]);
    assert_eq!(
        p.steps[0].command,
        "sudo apt-get install -y qemu-system-x86 qemu-utils"
    );
    assert_eq!(p.steps[0].tag.as_deref(), Some("needs administrator"));
    assert!(p.steps[2].already_there());
    assert_eq!(p.steps[2].tag.as_deref(), Some("docker 28.4"));
}

#[test]
fn install_s01_on_a_host_the_title_and_button_name_it() {
    let mut f = facts("fedora-41", "aarch64", &["dnf"]);
    f.sudo = SudoFact::Passwordless;
    let p = remote_plan(&f, "nas", false);
    assert_eq!(p.title, "Colima is not installed on nas");
    assert_eq!(p.primary_label, "Install Colima on nas");
    assert!(p
        .line
        .ends_with("Fedora 41 · aarch64 · dnf found · sudo works"));
}

#[test]
fn install_s02_each_package_manager_has_its_own_first_step() {
    let step1 =
        |os: &str, arch: &str, m: &[&str]| plan_of(&facts(os, arch, m)).steps[0].command.clone();
    assert_eq!(
        step1("ubuntu-24.04", "aarch64", &["apt-get"]),
        "sudo apt-get install -y qemu-system-arm qemu-efi-aarch64 qemu-utils"
    );
    assert_eq!(
        step1("fedora-41", "x86_64", &["dnf"]),
        "sudo dnf install -y qemu-kvm qemu-img"
    );
    assert_eq!(
        step1("opensuse-leap-15.6", "x86_64", &["zypper"]),
        "sudo zypper install -y qemu-x86 qemu-tools"
    );
    assert_eq!(
        step1("opensuse-leap-15.6", "aarch64", &["zypper"]),
        "sudo zypper install -y qemu-arm qemu-uefi-aarch64 qemu-tools"
    );
    assert_eq!(
        step1("arch", "x86_64", &["pacman"]),
        "sudo pacman -S --needed qemu-full"
    );
    assert_eq!(
        step1("macos-15.1", "aarch64", &["brew"]),
        "brew install colima docker"
    );
    assert_eq!(
        step1("nixos-24.11", "x86_64", &["nix"]),
        "nix-env -iA nixos.colima nixos.docker-client"
    );
    assert_eq!(
        step1("ubuntu-24.04", "x86_64", &["nix"]),
        "nix-env -iA nixpkgs.colima nixpkgs.docker-client"
    );
}

#[test]
fn install_s02_arch_with_an_aur_helper_uses_colimas_own_route() {
    let p = plan_of(&facts("arch", "x86_64", &["pacman", "yay"]));
    assert_eq!(p.case, Some(InstallCase::Pacman));
    assert_eq!(
        p.steps[0].command,
        "sudo pacman -S --needed qemu-full docker"
    );
    assert_eq!(p.steps[1].command, "yay -S lima-bin colima-bin");
}

#[test]
fn install_s02_homebrew_on_linux_adds_qemu() {
    let p = plan_of(&facts("alpine-3.20", "x86_64", &["brew"]));
    assert_eq!(p.case, Some(InstallCase::BrewLinux));
    assert_eq!(p.steps[0].command, "brew install colima docker qemu");
}

/// True when a pipe in the script feeds a shell (`| sh`, `| bash`, `| sudo sh`), as `curl … | sh` does. `| shasum` and `| sha256sum` are checks.
fn pipes_into_a_shell(script: &str) -> bool {
    script.split('|').skip(1).any(|rest| {
        let mut words = rest.split_whitespace();
        let first = words.next().unwrap_or("");
        let cmd = if first == "sudo" {
            words.next().unwrap_or("")
        } else {
            first
        };
        matches!(cmd, "sh" | "bash" | "zsh" | "dash")
    })
}

#[test]
fn install_s02_a_mac_without_homebrew_gets_the_route_without_it_and_never_runs_a_downloaded_script()
{
    let p = plan_of(&facts("macos-15.1", "aarch64", &[]));
    assert_eq!(p.case, Some(InstallCase::MacNoBrew));
    assert_eq!(p.primary_label, "Install without Homebrew");
    assert_eq!(
        p.line,
        "Colima runs the Linux machines that hold your containers. Homebrew is not on this Mac."
    );
    // Homebrew's own installer is shown to copy and never run.
    assert_eq!(p.steps[0].run, StepRun::CopyOnly);
    assert!(!p.steps[0].runnable());
    let colima = &p.steps[1].command;
    assert!(colima.contains("colima-Darwin-arm64"));
    assert!(colima.contains("shasum -a 256 -c"));
    assert!(p.steps[1]
        .command
        .contains("lima-2.3.1-Darwin-arm64.tar.gz"));
    for s in &p.steps {
        if let StepRun::Script { script } = &s.run {
            assert!(!pipes_into_a_shell(script), "{script}");
        }
    }
}

#[test]
fn install_s02_krunkit_is_added_on_a_mac_that_can_use_it_and_left_out_on_request() {
    let mut f = facts("macos-15.1", "aarch64", &["brew"]);
    f.krunkit_eligible = true;
    assert_eq!(
        plan_of(&f).steps[0].command,
        "brew install colima docker krunkit"
    );
    let p = plan(
        &f,
        &PlanContext {
            skip_krunkit: true,
            ..PlanContext::default()
        },
    );
    assert_eq!(p.steps[0].command, "brew install colima docker");
}

#[test]
fn install_s02_rhel_family_gets_no_automatic_qemu() {
    let p = plan_of(&facts("rocky-9.4", "x86_64", &["dnf"]));
    assert_eq!(p.case, Some(InstallCase::Rhel));
    assert_eq!(p.line, "Colima runs the Linux machines that hold your containers. This system's QEMU is not the one Lima looks for.");
    assert_eq!(p.steps[0].run, StepRun::CopyOnly);
    assert_eq!(p.primary_label, "Install Lima and Colima");
}

#[test]
fn install_s02_no_package_manager_installs_lima_and_colima_only() {
    let p = plan_of(&facts("alpine-3.20", "x86_64", &[]));
    assert_eq!(p.case, Some(InstallCase::NoManager));
    assert_eq!(p.primary_label, "Install Lima and Colima");
    assert!(p.steps[0]
        .detail
        .as_deref()
        .unwrap()
        .contains("QEMU is needed and must come from your system's packages."));
    assert!(ids(&p).contains(&"lima-colima"));
}

#[test]
fn install_s02_the_release_downloads_name_the_files_by_architecture_and_check_their_sums() {
    let linux = plan_of(&facts("ubuntu-24.04", "aarch64", &["apt-get"]));
    let c = &linux.steps[1].command;
    assert!(c.contains("lima-2.3.1-Linux-aarch64.tar.gz"), "{c}");
    assert!(c.contains("colima-Linux-aarch64.sha256sum"), "{c}");
    assert!(
        c.contains("sha256sum -c colima-Linux-aarch64.sha256sum"),
        "{c}"
    );
    assert!(c.contains("SHA256SUMS"), "{c}");
    assert!(
        c.contains("github.com/abiosoft/colima/releases/download/v0.10.3/"),
        "{c}"
    );
    assert!(
        c.contains("github.com/lima-vm/lima/releases/download/v2.3.1/"),
        "{c}"
    );
    // The install into ~/.local comes after the check.
    let check = c.find("sha256sum -c colima").unwrap();
    let put = c.find("install -m 755").unwrap();
    assert!(check < put);
}

#[test]
fn install_s03_an_administrator_step_runs_the_program_itself_with_pkexec() {
    let f = facts("ubuntu-24.04", "x86_64", &["apt-get"]);
    let p = plan_of(&f);
    let Launch::Process(spec) = launch_for(None, &p.steps[0], "dev").unwrap() else {
        panic!("a process");
    };
    assert_eq!(spec.program, "pkexec");
    assert_eq!(
        spec.args,
        [
            "/usr/bin/apt-get",
            "install",
            "-y",
            "qemu-system-x86",
            "qemu-utils"
        ]
    );
    assert_eq!(spec.stdin, None);
}

#[test]
fn install_s03_without_a_polkit_agent_the_step_opens_a_terminal() {
    let mut f = facts("ubuntu-24.04", "x86_64", &["apt-get"]);
    f.pkexec = false;
    f.sudo = SudoFact::AsksPassword;
    let p = plan_of(&f);
    assert_eq!(p.primary(), Primary::InstallInTerminal);
    assert_eq!(p.primary_label, "Install in a Terminal…");
    match launch_for(None, &p.steps[0], "dev").unwrap() {
        Launch::Terminal { command } => {
            assert_eq!(
                command,
                "sudo apt-get install -y qemu-system-x86 qemu-utils"
            )
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn install_s03_the_kvm_step_puts_the_login_name_in_the_argument_only_when_it_is_safe() {
    let mut f = facts("ubuntu-24.04", "x86_64", &["apt-get"]);
    f.kvm = KvmFact::NotInGroup;
    let p = plan_of(&f);
    let kvm = p.steps.iter().find(|s| s.id == "kvm").unwrap();
    let Launch::Process(spec) = launch_for(None, kvm, "dev.user").unwrap() else {
        panic!("a process")
    };
    assert_eq!(spec.args, ["/usr/sbin/usermod", "-aG", "kvm", "dev.user"]);
    assert!(launch_for(None, kvm, "-evil").is_err());
    assert!(launch_for(None, kvm, "a b").is_err());
}

#[test]
fn install_s13_without_any_way_to_be_administrator_the_step_is_for_someone_else() {
    let mut f = facts("ubuntu-24.04", "x86_64", &["apt-get"]);
    f.pkexec = false;
    f.sudo = SudoFact::No;
    let p = plan_of(&f);
    assert_eq!(p.primary_label, "Install the Rest");
    assert_eq!(p.steps[0].tag.as_deref(), Some("ask an administrator"));
    assert!(!p.steps[0].runnable());
    assert!(p.line.ends_with("you cannot use sudo here"));
    assert!(launch_for(None, &p.steps[0], "dev").is_err());
    assert!(p.steps[1].runnable());
    assert_eq!(p.runnable().len(), 1);
}

#[test]
fn install_s04_on_a_host_every_step_runs_over_ssh_with_its_commands_on_stdin() {
    let mut f = facts("fedora-41", "aarch64", &["dnf"]);
    f.sudo = SudoFact::Passwordless;
    f.pkexec = false;
    let p = remote_plan(&f, "nas", false);
    let e = SshEndpoint::parse("deploy@nas").unwrap();
    let Launch::Process(spec) = launch_for(Some(&e), &p.steps[0], "dev").unwrap() else {
        panic!("a process")
    };
    assert_eq!(spec.program, "ssh");
    assert_eq!(
        spec.args,
        [
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=10",
            "deploy@nas",
            "sh -es"
        ]
    );
    assert_eq!(
        spec.stdin.as_deref(),
        Some("sudo -n /usr/bin/dnf install -y qemu-kvm qemu-img")
    );
    assert_eq!(p.steps[0].ask, "Install QEMU on nas as root?");
    assert_eq!(
        p.steps[0].command,
        "ssh deploy@nas 'sudo dnf install -y qemu-kvm qemu-img'"
    );
}

#[test]
fn install_s14_a_password_on_a_host_runs_in_a_terminal_over_ssh() {
    let mut f = facts("fedora-41", "aarch64", &["dnf"]);
    f.sudo = SudoFact::AsksPassword;
    f.pkexec = false;
    let p = remote_plan(&f, "nas", false);
    assert_eq!(p.primary(), Primary::InstallInTerminal);
    assert_eq!(
        p.steps[0].command,
        "ssh -t deploy@nas 'sudo dnf install -y qemu-kvm qemu-img'"
    );
    assert!(p.steps[0]
        .detail
        .as_deref()
        .unwrap()
        .starts_with("nas asks for the password of deploy."));
    assert!(p.steps[0].in_terminal());
}

#[test]
fn install_s04_a_port_goes_into_the_ssh_command() {
    let e = SshEndpoint::parse("deploy@nas:2222").unwrap();
    assert_eq!(
        ssh_args(&e, true, "sudo true"),
        [
            "-t",
            "-o",
            "ConnectTimeout=10",
            "-p",
            "2222",
            "deploy@nas",
            "sudo true"
        ]
    );
}

#[test]
fn install_s15_offline_runs_nothing_and_says_why() {
    let mut f = facts("ubuntu-24.04", "x86_64", &["apt-get"]);
    f.online = false;
    let p = plan_of(&f);
    assert_eq!(p.case, Some(InstallCase::Offline));
    assert_eq!(p.line, "Colima Desk cannot reach github.com.");
    assert_eq!(p.primary(), Primary::CheckAgain);
    assert_eq!(p.primary_label, "Check Again");
}

#[test]
fn install_s07_too_old_names_the_minimum_and_the_command_by_how_it_was_installed() {
    let mut f = facts("macos-15.1", "aarch64", &["brew"]);
    f.colima_version = Some("0.5.6".into());
    f.colima_path = Some("/opt/homebrew/bin/colima".into());
    let p = plan_of(&f);
    assert_eq!(p.case, Some(InstallCase::TooOld));
    assert_eq!(p.title, "Colima 0.5.6 is too old");
    assert_eq!(
        p.line,
        "Colima Desk needs Colima 0.6.0 or newer. Your machines and their containers stay as they are."
    );
    assert_eq!(p.primary_label, "Update in Terminal…");
    assert_eq!(p.update_command.as_deref(), Some("brew upgrade colima"));
    assert!(matches!(p.steps[0].run, StepRun::Terminal { .. }));
    f.colima_path = Some("/nix/store/abc-colima/bin/colima".into());
    assert_eq!(
        plan_of(&f).update_command.as_deref(),
        Some("nix-env -uA nixpkgs.colima")
    );
}

#[test]
fn install_s16_only_the_missing_part_is_planned() {
    let mut f = facts("ubuntu-24.04", "x86_64", &["apt-get"]);
    f.colima_version = Some("0.10.3".into());
    f.qemu = true;
    let p = plan_of(&f);
    assert_eq!(p.case, Some(InstallCase::LimaMissing));
    assert_eq!(
        p.line,
        "Colima is here but Lima, which runs its machines, is not."
    );
    assert_eq!(p.primary_label, "Install Lima");
    assert_eq!(ids(&p), ["lima"]);
    f.lima = true;
    f.qemu = false;
    let p = plan_of(&f);
    assert_eq!(p.case, Some(InstallCase::QemuMissing));
    assert_eq!(p.line, "QEMU, which runs the machine, is not installed.");
    assert_eq!(p.primary_label, "Install QEMU");
    f.qemu = true;
    f.docker_cli = false;
    let p = plan_of(&f);
    assert_eq!(p.case, Some(InstallCase::DockerMissing));
    assert_eq!(
        p.line,
        "The docker command is missing; Colima needs it for the Docker runtime."
    );
    assert_eq!(p.primary_label, "Install the Docker Command");
    f.docker_cli = true;
    assert_eq!(plan_of(&f).case, Some(InstallCase::Installed));
}

#[test]
fn install_s17_kvm_is_its_own_last_administrator_step() {
    let mut f = facts("ubuntu-24.04", "x86_64", &["apt-get"]);
    f.kvm = KvmFact::NotInGroup;
    let p = plan_of(&f);
    let last = p.steps.last().unwrap();
    assert_eq!(last.id, "kvm");
    assert_eq!(last.command, "sudo usermod -aG kvm $USER");
    assert!(last.needs_admin);
    // A Mac has no kvm.
    let mut m = facts("macos-15.1", "aarch64", &["brew"]);
    m.kvm = KvmFact::NotInGroup;
    assert!(plan_of(&m).steps.iter().all(|s| s.id != "kvm"));
}

#[test]
fn install_s09_copy_commands_gives_every_step_that_is_not_there_already_with_its_checks() {
    let p = plan_of(&facts("ubuntu-24.04", "x86_64", &["apt-get"]));
    let text = p.commands_text();
    assert!(
        text.starts_with("# Step 1: Install QEMU, which runs the machine\nsudo apt-get install")
    );
    assert!(text.contains("# Step 2: Install Lima 2.3.1 and Colima 0.10.3 into ~/.local"));
    assert!(text.contains("sha256sum -c colima-Linux-x86_64.sha256sum"));
    // The Docker command is there already: no step 3.
    assert!(!text.contains("# Step 3"));
    // What the button runs is the same text for a user step.
    let StepRun::Script { script } = &p.steps[1].run else {
        panic!("a script")
    };
    assert_eq!(script, &p.steps[1].command);
}

#[test]
fn install_s07_the_app_never_pipes_a_download_into_a_shell() {
    for (os, m) in [
        ("ubuntu-24.04", vec!["apt-get"]),
        ("macos-15.1", vec![]),
        ("alpine-3.20", vec![]),
        ("rocky-9.4", vec!["dnf"]),
    ] {
        let mut f = facts(os, "x86_64", &m);
        f.docker_cli = false;
        for s in plan_of(&f).steps {
            if let StepRun::Script { script } = &s.run {
                assert!(!pipes_into_a_shell(script), "{script}");
                assert!(!script.contains("sh -c \"$(curl"), "{script}");
            }
        }
    }
}

#[test]
fn install_s08_the_probe_output_becomes_facts() {
    let out = "uname=Linux\narch=aarch64\nos=fedora-41\npm=dnf\npm=nix\nsudo=asks\nkvm=notingroup\nonline=1\ncolima_path=/home/dev/.local/bin/colima\ncolima_version=0.10.3\nlima=1\nqemu=1\ndocker=1\ndocker_version=28.4\nlocal_bin=1\nshell=fish\n";
    let f = probe::parse(out);
    assert_eq!(f.os, "fedora-41");
    assert_eq!(f.arch, "aarch64");
    assert_eq!(f.package_managers, ["dnf", "nix"]);
    assert_eq!(f.sudo, SudoFact::AsksPassword);
    assert_eq!(f.kvm, KvmFact::NotInGroup);
    assert!(f.online && f.lima && f.qemu && f.docker_cli && f.local_bin_on_path);
    assert_eq!(f.colima_version.as_deref(), Some("0.10.3"));
    assert_eq!(f.docker_version.as_deref(), Some("28.4"));
    assert_eq!(f.shell, "fish");
    assert!(!f.pkexec);
    // A Mac reports arm64.
    let mac = probe::parse("arch=arm64\nos=macos-15.1\npm=brew\n");
    assert_eq!(mac.arch, "aarch64");
    assert!(mac.is_mac());
    // Nothing found is nothing there.
    let none = probe::parse("");
    assert_eq!(none.colima_version, None);
    assert_eq!(none.sudo, SudoFact::No);
    assert!(!none.online && !none.qemu);
}

#[test]
fn install_s08_the_probe_script_only_reads() {
    let script = probe::PROBE_SCRIPT;
    for word in [
        "rm ",
        "mv ",
        "install ",
        "apt-get install",
        "apt install",
        "dnf install",
        "tee ",
        "> /",
        ">>",
    ] {
        assert!(
            !script.contains(word),
            "the probe must not contain {word:?}"
        );
    }
    assert!(script.contains("sudo -n true"));
}

#[test]
fn install_s05_a_failed_step_reads_in_plain_words() {
    use super::exec::failure;
    let e = failure(
        Some(6),
        &["curl: (6) Could not resolve host: github.com".into()],
        false,
    );
    assert_eq!(e.message, "github.com could not be reached.");
    assert_eq!(
        e.recovery.as_deref(),
        Some("Check the network, then press Retry.")
    );
    let e = failure(Some(1), &["colima-Linux-x86_64: FAILED".into()], false);
    assert!(e.message.contains("checksum"));
    let e = failure(Some(255), &[], true);
    assert!(e.message.contains("SSH"));
}

#[test]
fn install_s08_a_release_tag_comes_from_the_redirect_url() {
    assert_eq!(
        super::parse_release_tag("https://github.com/abiosoft/colima/releases/tag/v0.10.3"),
        Some("0.10.3".to_string())
    );
    assert_eq!(
        super::parse_release_tag("https://github.com/x/releases"),
        None
    );
}

#[test]
fn install_s02_versions_compare_as_numbers() {
    assert!(colima_too_old("0.5.6"));
    assert!(colima_too_old("v0.5.9"));
    assert!(!colima_too_old("0.6.0"));
    assert!(!colima_too_old("0.10.3"));
    assert!(!colima_too_old("unknown"));
}
