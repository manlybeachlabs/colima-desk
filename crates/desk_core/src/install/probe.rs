// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The probe: one POSIX shell script that only reads (it never changes anything), its `key=value` output, and the parse of it into
//! [`ProbeFacts`]. The same script runs on this computer (`sh -s`) and over `ssh <host> sh -s`.

use desk_model::{KvmFact, ProbeFacts, SudoFact};

/// What the host is asked. Read only: `command -v`, `sudo -n true`, `uname`, a HEAD request of the release URL.
pub const PROBE_SCRIPT: &str = r#"
here_path="$PATH"
# A pinned run (`DESK_NO_DEFAULT_COLIMA=1`: a test, a picture, a check on a computer that has a real Colima) looks only where its PATH says,
# as `find_colima` does, so the probe never reaches the real Colima of the person who runs it.
if [ "${DESK_NO_DEFAULT_COLIMA:-}" != 1 ]; then
  PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:/home/linuxbrew/.linuxbrew/bin:$HOME/.local/bin:$HOME/.nix-profile/bin:/run/current-system/sw/bin:/usr/sbin:/sbin"
fi
echo "uname=$(uname -s)"
echo "arch=$(uname -m)"
if [ "$(uname -s)" = Darwin ]; then
  echo "os=macos-$(sw_vers -productVersion 2>/dev/null)"
else
  ( . /etc/os-release 2>/dev/null; echo "os=${ID:-linux}-${VERSION_ID:-}" )
fi
for p in apt-get dnf pacman yay paru zypper brew port; do command -v "$p" >/dev/null 2>&1 && echo "pm=$p"; done
command -v nix-env >/dev/null 2>&1 && echo "pm=nix"
if sudo -n true >/dev/null 2>&1; then echo "sudo=passwordless"
elif command -v sudo >/dev/null 2>&1 && id -nG 2>/dev/null | tr ' ' '\n' | grep -Eqx 'sudo|wheel|admin'; then echo "sudo=asks"
else echo "sudo=no"; fi
if command -v pkexec >/dev/null 2>&1 && ps -e -o args= 2>/dev/null | grep -Eqi 'polkit.*agent|polkit-gnome|polkit-kde|lxqt-policykit|mate-polkit|xfce-polkit'; then echo "pkexec=1"; fi
if [ -e /dev/kvm ]; then
  if [ -r /dev/kvm ] && [ -w /dev/kvm ]; then echo "kvm=usable"; else echo "kvm=notingroup"; fi
else echo "kvm=missing"; fi
if curl -fsSI -m 5 -o /dev/null https://github.com/abiosoft/colima/releases/latest 2>/dev/null; then echo "online=1"; else echo "online=0"; fi
c="$(command -v colima 2>/dev/null)"
if [ -n "$c" ]; then
  echo "colima_path=$c"
  echo "colima_version=$("$c" version 2>/dev/null | sed -n 's/.*\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\).*/\1/p' | head -1)"
fi
command -v limactl >/dev/null 2>&1 && echo "lima=1"
for q in qemu-system-x86_64 qemu-system-aarch64; do command -v "$q" >/dev/null 2>&1 && echo "qemu=1"; done
if command -v docker >/dev/null 2>&1; then
  echo "docker=1"
  echo "docker_version=$(docker --version 2>/dev/null | sed -n 's/^Docker version \([0-9][0-9]*\.[0-9][0-9]*\).*/\1/p')"
fi
if [ "$(uname -s)" = Darwin ] && [ "$(uname -m)" = arm64 ] && [ "$(sw_vers -productVersion 2>/dev/null | cut -d. -f1)" -ge 14 ] 2>/dev/null; then echo "krunkit=1"; fi
case ":$here_path:" in *":$HOME/.local/bin:"*) echo "local_bin=1";; esac
echo "shell=$(basename "${SHELL:-sh}")"
"#;

/// Reads the script's output. A line it does not know is ignored; a fact left out keeps "not there".
pub fn parse(output: &str) -> ProbeFacts {
    let mut f = ProbeFacts {
        os: String::new(),
        arch: "x86_64".into(),
        package_managers: vec![],
        sudo: SudoFact::No,
        pkexec: false,
        kvm: KvmFact::Missing,
        online: false,
        colima_version: None,
        colima_path: None,
        lima: false,
        qemu: false,
        docker_cli: false,
        docker_version: None,
        krunkit_eligible: false,
        local_bin_on_path: false,
        shell: "sh".into(),
        fake_fail_once: None,
    };
    for line in output.lines() {
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key {
            "arch" => {
                f.arch = if value == "arm64" || value == "aarch64" {
                    "aarch64".into()
                } else {
                    value.to_string()
                }
            }
            "os" => f.os = value.trim_end_matches('-').to_lowercase(),
            "pm" => {
                let pm = if value == "nix" { "nix" } else { value };
                if !f.package_managers.iter().any(|p| p == pm) {
                    f.package_managers.push(pm.to_string());
                }
            }
            "sudo" => {
                f.sudo = match value {
                    "passwordless" => SudoFact::Passwordless,
                    "asks" => SudoFact::AsksPassword,
                    _ => SudoFact::No,
                }
            }
            "pkexec" => f.pkexec = value == "1",
            "kvm" => {
                f.kvm = match value {
                    "usable" => KvmFact::Usable,
                    "notingroup" => KvmFact::NotInGroup,
                    _ => KvmFact::Missing,
                }
            }
            "online" => f.online = value == "1",
            "colima_path" => f.colima_path = Some(value.to_string()),
            "colima_version" if !value.is_empty() => f.colima_version = Some(value.to_string()),
            "lima" => f.lima = value == "1",
            "qemu" => f.qemu = value == "1",
            "docker" => f.docker_cli = value == "1",
            "docker_version" if !value.is_empty() => f.docker_version = Some(value.to_string()),
            "krunkit" => f.krunkit_eligible = value == "1",
            "local_bin" => f.local_bin_on_path = value == "1",
            "shell" => f.shell = value.to_string(),
            _ => {}
        }
    }
    // A Colima found but whose version could not be read is still a Colima (the plan then treats it as present).
    if f.colima_path.is_some() && f.colima_version.is_none() {
        f.colima_version = Some("unknown".into());
    }
    if f.os.is_empty() {
        f.os = "linux".into();
    }
    f
}
