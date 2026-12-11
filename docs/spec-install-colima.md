# Spec: Install Colima (owner O2)

The app installs Colima for the person, on this computer and on SSH hosts: it looks at the host, shows the exact commands, and runs them when
the person presses one button. The design, with its pictures and the reasons, is `ux1-design` (O2, "Install Colima, the whole journey"); this
file is the contract the Rust app is built and tested against. Ids `install-S01` to `install-S22`. Test ids are `install.<control>`.
State: `desk_state::install` (probe, plan, steps, output, alert, retry). Plan and case table: `desk_model::install`. Live runner:
`desk_core::install`. Fake runner: `desk_fakes::install` (the world file's `probe` facts). View: `desk_ui::install`.

Safety rules for every scenario: tests and flows run on the fakes only; the real install is never run by a test on a developer's computer.
Nothing runs until the person presses the page's primary button. The app never runs a downloaded script (no `curl | sh`); it downloads
binaries and tarballs, checks their SHA-256 against the release's checksum file, and moves them into place only after the check. It never
upgrades or removes an installed tool (D-040).

```gherkin
Feature: Install Colima

  Scenario: install-S01 The page says what is missing and shows every command first
    Given the world no-colima-apt-linux
    When the person opens Machines
    Then the page shows "Colima is not installed", the line "Colima runs the Linux machines that hold your containers. Ubuntu 24.04 ·
      x86_64 · apt found · you can use sudo." and the numbered steps with their words, their tag and their exact commands
    And the buttons are Copy Commands, Check Again and Install Colima (the default)
    And on a host the title is "Colima is not installed on nas" and the button reads "Install Colima on nas"
    And a line under the card says "The Docker pages work without Colima. Other ways: Homebrew · Nix · install yourself"

  Scenario: install-S02 Each system gets its own steps
    Then the steps follow the case table (`desk_model::install::plan`), one world per case:
      1 macOS with Homebrew: `brew install colima docker` (and `krunkit` on a Mac that can use it; the step's note has the link "Use Apple Virtualization instead", which leaves it out and turns into "Use Krunkit")
      2 macOS without Homebrew: Homebrew's own line to copy and the route without it (Colima, Lima and the Docker command into ~/.local)
      3 apt (Debian, Ubuntu): QEMU by apt, then Lima and Colima into ~/.local, then the Docker command if it is missing
      4 dnf (Fedora): `qemu-kvm qemu-img`, then the same; 4b RHEL, Rocky, Alma: no automatic QEMU ("This system's QEMU is not the one Lima looks for.")
      5 pacman (Arch): Colima's documented route when yay or paru is found, else pacman then the release downloads
      6 zypper (openSUSE): `qemu-x86 qemu-tools` (`qemu-arm qemu-uefi-aarch64 qemu-tools` on aarch64)
      7 Nix: `nix-env -iA nixpkgs.colima nixpkgs.docker-client` (`nixos.` on NixOS)
      8 Homebrew on Linux: `brew install colima docker qemu`
      9 none of these: Lima and Colima only, with "QEMU is needed and must come from your system's packages."
      10 no sudo: steps that need it say "ask an administrator" and keep their command; the button reads "Install the Rest"
      14 Colima too old, 15 Lima missing, 16 QEMU missing, 17 the Docker command missing, 19 offline, 21 PATH: see their own scenarios
    And each step has a tag: `needs administrator`, `about 1 minute`, `already there`

  Scenario: install-S03 An administrator step asks the desktop way
    Given this computer is Linux with pkexec and a polkit agent
    When the person presses Install Colima
    Then the step marked "needs administrator" runs as `pkexec /usr/bin/apt-get install -y qemu-system-x86 qemu-utils` (the program itself,
      never `pkexec sh -c`), so the desktop's own password dialog names it
    And with no polkit agent the step opens a terminal with the same command after `sudo`, and the page waits for its result
    And with no way to be administrator the step says "ask an administrator", keeps its command to copy, and "Install the Rest" runs the others

  Scenario: install-S04 On an SSH host the administrator step is confirmed and named
    Given nas is chosen and its sudo needs no password
    When the person presses Install Colima on nas
    Then an alert asks "Install QEMU on nas as root?" with the command, Install and Cancel; a host tagged prod asks a second time
    And each step runs as `ssh <host> sh -es` with the step's commands on its standard input (the same text Copy Commands gives)
    And when sudo on nas asks a password the button reads "Install in a Terminal…" and that step runs in a terminal over `ssh -t`, the page
      waits for its result, then runs the other steps itself

  Scenario: install-S05 Progress, failure and retry
    When the install runs
    Then the steps tick one by one, downloads show a bar, the last six lines of output stream under them, Show Output shows all of them and
      Cancel stops after the current command; the other pages stay usable
    When step 2 fails because github.com cannot be reached
    Then the step says "github.com could not be reached. Check the network, then press Retry.", step 1 stays done and the default button is
      "Retry from Step 2"; Copy Output and Copy Commands are there; nothing half downloaded is ever in ~/.local/bin
    And every step is safe to run again: it checks before it does

  Scenario: install-S06 Success leads to the first machine
    When every step is done
    Then the page says "Colima 0.10.3 is installed" with Create a Machine… (the default), which opens the New Machine sheet
    And on Linux, when the person was added to the kvm group, the note says to log out and back in once
    And the Machines page and the switcher read Colima again without a restart

  Scenario: install-S07 What Colima Desk never does
    Then it never runs a downloaded script, never upgrades or removes a tool, and never moves a download into place before its checksum matches
    And for Colima too old the page is titled "Colima 0.5.6 is too old" and says "Colima Desk needs Colima 0.6.0 or newer. Your machines and their containers stay as they are." (the mock's words: the table's longer line repeated the title) with
      Update in Terminal…, which opens the command by how it was installed (brew, nix, yay, or the release step)
    And offline it says "Colima Desk cannot reach github.com." before anything runs, with Check Again and Copy Commands

  Scenario: install-S08 The probe reads the host
    Then it finds: the system and its version, the architecture, which of brew, port, nix, apt-get, dnf, pacman, yay, paru and zypper exist,
      whether `sudo -n true` works, pkexec and a polkit agent, `/dev/kvm` and the person's groups, whether github.com answers
      (a HEAD of the release URL, 5 s), and colima, limactl, qemu-system-* and docker with their versions
    And on an SSH host the same probe runs over `ssh` with the connection's own address; it never asks a question (BatchMode)
    And a probe that cannot run says why in words with Try Again, never a blank page

  Scenario: install-S09 Copy Commands gives exactly what the button runs
    When the person presses Copy Commands
    Then the clipboard holds every step's commands in order, a `#` line naming each step, checksum lines included (`sha256sum -c`,
      `shasum -a 256 -c` on macOS), and `sudo` before an administrator step
    And the page says "Copied" for two seconds

  Scenario: install-S10 Cancel
    When the person presses Cancel while a step runs
    Then the page says "Stopping after this step…", the running command ends, the steps after it do not start, and the page offers
      "Retry from Step N" for the step that was stopped

  Scenario: install-S11 Where the page shows
    Then Machines on this computer or an SSH host without Colima shows it in place of the grey sentence
    And first run's row `Colima · Not installed` has an Install… button that opens the same steps in place
    And Containers, Images, Monitor and the other no-Colima screens keep their "Install Colima" button, which opens Machines
    And while the page installs, the Machines subtitle says "installing Colima", "install stopped at step 2" or "no machine yet" after it, and the New Machine button waits until Colima is there
    And a cluster has no Colima: Machines says "eks-staging is a cluster" (install-S19)

  Scenario: install-S12 First run
    Given the world no-colima-apt-linux
    When the first run lists the engines
    Then Colima reads "Not installed" in orange with Install…; Docker keeps its Use button (the page's one main action, D-040)
    When the person presses Install…
    Then the install steps open in place with a way back to the engines; when they are done the engines are read again

  Scenario: install-S13 No sudo at all
    Given sudo fails, there is no pkexec and the person is not in sudoers
    Then the line reads "… · you cannot use sudo here", step 1 reads "ask an administrator" with its command and "You cannot use sudo on this
      computer. Send this line to the person who looks after it.", Copy Step 1 copies it, and the button is "Install the Rest"
    And after the rest ran the page says "Colima can start a machine once QEMU is there. Check Again finds it."

  Scenario: install-S14 A password in a terminal
    Given sudo asks for a password (on an SSH host), or this computer has no polkit agent
    Then the step shows `ssh -t deploy@nas 'sudo dnf install -y qemu-kvm qemu-img'` (or `sudo …` locally) and the words "nas asks for the
      password of deploy. Colima Desk opens a terminal for it, then goes on by itself."
    And the primary button reads "Install in a Terminal…"; the app waits for the step's result and runs the others itself

  Scenario: install-S15 Offline
    Given github.com does not answer
    Then the page says "Colima Desk cannot reach github.com." with the steps greyed, Copy Commands and Check Again (the default); nothing runs

  Scenario: install-S16 Colima present but something is missing
    Then Colima too old shows install-S07's words; Lima missing "Colima is here but Lima, which runs its machines, is not." with only the
      Lima step and Install Lima; QEMU missing (Linux) "QEMU, which runs the machine, is not installed." with Install QEMU; the Docker
      command missing "The docker command is missing; Colima needs it for the Docker runtime." with Install the Docker Command

  Scenario: install-S17 KVM
    Given /dev/kvm exists and the person is not in the kvm group
    Then the plan has its own last step `sudo usermod -aG kvm $USER` (tag needs administrator), and after success the page says "One more thing
      on Linux. You were added to the kvm group so machines run fast. Log out and back in once; until then a machine starts slower."

  Scenario: install-S18 ~/.local/bin is not on the PATH
    Given the steps put Colima in ~/.local/bin and the PATH of the person's shell lacks it
    Then after success the page adds "Add ~/.local/bin to your PATH to use colima in a terminal." with the line for the person's shell to
      copy (`fish_add_path ~/.local/bin` or `export PATH="$HOME/.local/bin:$PATH"`); the app itself calls the binaries by full path

  Scenario: install-S19 Machines on a cluster
    Given eks-staging (a Kubernetes cluster) is chosen
    Then Machines says "eks-staging is a cluster" and "Machines are the Colima machines of a computer. Switch to this computer or an SSH
      host to see them." with Switch to This Computer and Switch Host…

  Scenario: install-S20 Check Again
    When the person presses Check Again
    Then the host is probed again and the plan is made again; a Colima that is there now shows the machines

  Scenario: install-S21 The page never installs behind the person's back
    Then the primary button is the only thing that starts a step; Copy Commands, Check Again and the others change nothing on the host
    And an alert for a remote administrator step names the host and the command; Cancel in it runs nothing and keeps the plan

  Scenario: install-S22 States of the page (pictures)
    Then `--state install-plan`, `install-run`, `install-fail` and `install-done` draw the page in that state over the world's probe
```
