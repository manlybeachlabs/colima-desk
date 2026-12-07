# Spec: Colima machines engine

The adapter that turns the `colima` command line into machines, lifecycle, create and edit, usage and a shell, and the
`cdesk machines` commands on top. Words are the product's words. Ids: `machines-engine-S01` to `S19`.

Folders: `Sources/DeskEngine/Colima`, `Sources/DeskEngine/Process`, `Sources/DeskCLI/Areas/MachinesCommand.swift`.

## Machines are listed and read

```gherkin
Feature: Machines

  Scenario: S01 Every machine is listed
    Given Colima reports two machines, one per line
    When I list the machines
    Then I get both, with status, CPUs, memory, disk, runtime and address

  Scenario: S02 No machine yet
    Given Colima reports nothing
    When I list the machines
    Then the list is empty

  Scenario: S03 Colima is not installed
    Given there is no colima executable
    When I ask for anything
    Then I get "Colima is not installed" with the Homebrew hint

  Scenario: S04 The colima executable is found
    Given a settings override, the PATH and the Homebrew folders
    When I look for colima
    Then the override wins, else the PATH, else /opt/homebrew/bin, else /usr/local/bin
    And an override that is not executable finds nothing

  Scenario: S05 A running machine's status
    Given the machine runs
    When I ask for its status
    Then I get its sockets, runtime, mount type, VM type and Kubernetes flag

  Scenario: S06 A stopped machine's status
    Given Colima answers that the machine is not running
    When I ask for its status
    Then I get the machine as stopped, not an error

  Scenario: S07 The version
    When I ask for the version
    Then I get the number, for example 0.10.3

  Scenario: S18 The machine's configuration
    Given the profile has a colima.yaml
    When I read its configuration
    Then I get CPUs, memory, disks, VM type, runtime, mounts, DNS, environment, hostname and Kubernetes
```

## Machines are controlled

```gherkin
  Scenario: S08 Start shows progress
    When I start a machine
    Then each Colima log line arrives as a progress message
    And it returns when Colima exits with 0

  Scenario: S09 Stop, and force stop
    When I stop a machine, with or without force
    Then Colima runs stop with --force only when asked

  Scenario: S10 Restart
    When I restart a machine
    Then Colima runs restart for that profile

  Scenario: S11 Create passes every field as a flag
    When I create a machine from a configuration
    Then colima start gets the profile and every field as a flag
    And --activate=false unless the configuration asks to activate

  Scenario: S12 Edit restarts with the new flags
    Given the machine runs
    When I edit it
    Then it is stopped first, then started with the new flags

  Scenario: S13 Delete
    When I delete a machine, with or without its data
    Then Colima runs delete with --force, and --data only when asked

  Scenario: S14 A failing command explains itself
    Given Colima exits with an error
    Then I get "command failed" with the last error message of Colima

  Scenario: S15 A command that hangs ends
    Given a command runs longer than its time limit
    Then it is stopped and I get a timeout error
```

## Usage and shell

```gherkin
  Scenario: S16 Usage of a running machine
    Given the machine runs
    When I ask for its usage
    Then I get CPU load in percent, memory, disk and uptime

  Scenario: S17 Usage of a stopped machine
    Given the machine is stopped
    When I ask for its usage
    Then I get "Machine <name> is not running"

  Scenario: S20 Start and restart leave the person's colima.yaml alone
    When Desk starts or restarts a machine
    Then Colima runs start with --activate=false and --save-config=false (Colima 0.10.3 saves the flags into the profile's colima.yaml by default, so the person's own `colima start` would stop switching the Docker context)
    And create and edit still save, because they are the person's change

  Scenario: S21 The hint of a failure names the machine
    Given a command failed
    Then the recovery says "Run colima <command> --profile <name> in a terminal for the full output" (a start adds --activate=false), never a bare `colima start` that would act on the default machine
    And a failed create or edit names every flag, so running it makes the machine with the settings chosen in the sheet

  Scenario: S22 The error is shown once
    Given a command failed
    Then the last error line of Colima is the error and not also a progress line

  Scenario: S23 Colima's lines carry their step
    Given Colima prints `msg="provisioning ..." context=docker`
    Then the operation shows "Provisioning docker…" and its step "Start Docker" runs, the steps before it are done
    And `context=vm` is the machine step, `context=kubernetes` the Kubernetes step, a "downloading" line or a bare percentage the download step
    And a create's steps are planned at its start (download, machine, Docker, Kubernetes when on, docker commands when it activates); success finishes all, a failure fails the running one

  Scenario: S24 A download bar moves
    Given Colima redraws a download bar with carriage returns
    Then each redraw is a line, the percentage is the operation's fraction, and the redraw replaces the previous bar line (never hundreds of lines)

  Scenario: S25 Colima's latest line in plain words
    Given Colima (Lima) prints `( 1/5) 🕐 SSH connection (essential)`, `[hostagent] Guest agent is running` or `msg="creating and starting ..." context=vm`
    Then the latest line reads "Waiting for SSH connection (1 of 5)", "Guest agent is running", "Creating and starting the machine…": no emoji, no `time=`, no `[hostagent]`
    And Lima's boot lines (the instance, the host agent, the SSH waits) are the machine step; its image lines (download, decompress) the download step
    And Colima's `done` finishes every step at once, before the command has closed (the page reads Running there, tells the detail at
      once and reads the list once right away; a running machine listed without a socket gets the one in its profile folder)

  Scenario: S26 The download amount comes from Colima's cache
    Given a first create with no terminal, where Colima prints only `downloading disk image ...` until the image is in place
    Then the app reads (never writes) the newest file growing in `$HOME/Library/Caches/colima/caches` every half second
    And the download step reads "Downloading the Linux image · 120 of about 330 MB" with a determinate bar (the image is 332,354,401 bytes)
    And when no file grows (a cached image) the bar is a stripe
    And once the file has stopped growing for 2 s at 90 % of its size or more, the step reads "Unpacking the Linux image…" with no bar
      (Colima unpacks and checks the image and prints nothing for about 20 s)
    And the fake's first create grows a sparse file in its private cache `DESK_COLIMA_CACHE_DIR` the same way

  Scenario: S27 The machine's log files
    When I open the Logs tab of a machine
    Then I see Colima's daemon log (`<COLIMA_HOME>/<profile>/daemon/daemon.log`), Lima's host agent log (`<LIMA_HOME>/colima[-<profile>]/ha.stderr.log`)
      and the boot console (`serial.log`), the last 400 lines of each, read again every 2 s; the files are never written
    And a file that does not exist yet says so

  Scenario: S30 The machine's process on the Mac
    When the Stats tab reads a running machine
    Then the pid comes from Lima's `<LIMA_HOME>/colima[-<profile>]/ha.pid` (LIMA_HOME default `<COLIMA_HOME>/_lima`; with the vz driver the VM runs
      inside the host agent), and its CPU time and physical footprint from `proc_pid_rusage`; the file and the process are only read
    And no pid file says "The machine's process was not found"
    And fake-colima writes ha.pid in its private Lima home with the pid of the running fake machine's fake-dockerd, and removes it at stop

  Scenario: S31 Kubernetes turning on (Colima 0.10, environment/container/kubernetes)
    Given an edit that turns Kubernetes on for a machine (`colima start --kubernetes=true` after a stop)
    Then Colima provisions Docker, then prints `provisioning ...`, the first time `downloading and installing ...` (it downloads the k3s
      program, 69,009,592 bytes, and its images, 170,695,526 bytes for arm64 v1.35.0+k3s1, into `$HOME/Library/Caches/colima/caches` as
      `<sha256 of the URL>.downloading`, renamed when done, no amount without a terminal), `loading oci images ...`, `starting ...` and
      `updating config ...`, all with `context=kubernetes`
    And those download lines are the "Download Kubernetes" step, never the Linux image; its amount adds up every cache file that grew since
      the start, read only, only while that step runs
    And turning it off (`--kubernetes=false`) starts the machine without k3s; Colima leaves kubectl's `colima` context in place
    And fake-colima prints the same lines (FAKE_COLIMA_K3S_SECONDS, default 40 at real speed) and grows the two files in its private cache

  Scenario: S19 A shell in the machine
    When I open a shell
    Then I can type, resize, read the output and see the exit code when it ends
```

## The command line

`cdesk machines list|status|start|stop|restart|create|edit|delete|ssh`. A table by default, `--json` prints
`{"ok":true,"data":...}`. `delete` needs `--force` or `--yes` outside a terminal. `create` and `edit` take one flag per field
(`--cpus`, `--memory`, `--disk`, `--root-disk`, `--vm-type`, `--runtime`, `--arch`, `--kubernetes`, `--kubernetes-version`,
`--rosetta`, `--mount`, `--mount-type`, `--network-address`, `--dns`, `--env`, `--hostname`, `--ssh-agent`,
`--port-forwarder`, `--activate`). Colima applies a change only by starting the machine, so `edit` says before it saves that a
running machine restarts and a stopped machine is started (the same words as the machine sheet).
