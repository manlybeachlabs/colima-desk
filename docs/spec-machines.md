# Spec: Machines page (MCH-T1)

The Machines page lists the Colima machines (profiles) and shows one of them in detail (Info, Terminal). It runs on the fake world through the DeskKit clients. Ids `machines-S01` to `S36`. Accessibility ids are `machines-<control>`.

```gherkin
Feature: Machines page

  Scenario: machines-S01 The page shows that it is loading
    Given the machine list has been asked for and has not answered
    Then the page shows "Loading machines" with a progress line
    And no machine row is shown

  Scenario: machines-S02 Each machine row shows its facts
    Given Colima has the machines "default" (running) and "work" (stopped)
    When the page shows the list
    Then every row shows the name, the state word, the runtime, the architecture, the CPU count, the memory and the disk size
    And a machine with Kubernetes on carries a "Kubernetes" badge
    And the machine whose Docker context is in use carries a "Docker context" marker

  Scenario: machines-S03 No machine yet
    Given Colima has no machine
    Then the page says "No machines yet" and offers "New Machine"
    Platform note (Linux): "on your computer" where the Mac page says "on your Mac"

  Scenario: machines-S04 Colima is not installed
    Given Colima (or the docker command) is gone after first run
    Then the page shows first run's list "What Colima Desk needs" (D-040): Colima, Docker command, Krunkit on Macs that can use it, each
      Installed or Not installed, with "Check Again" and "Install with Homebrew" (ids `machines-tools`, `machines-tool-<tool>-state`,
      `machines-tools-install`; first run keeps its `first-run-…` ids); without Homebrew the two commands to copy
    Platform note (the Rust app, v0.3, owner O2): the page is the Install Colima page of `spec-install-colima.md` on this computer and
      on an SSH host without Colima: the probe's findings, numbered steps with their exact commands, Copy Commands, Check Again and
      the primary Install Colima (install-S01 to S22), then "Create a Machine…", which opens the New Machine sheet. A cluster has no
      machines: the page says "eks-staging is a cluster" (install-S19). On Linux the old words ("Install colima and docker from your
      package manager…") are gone; the shell no longer hides the Colima group (every page opens, shell-S81)
    When the person presses "Install with Homebrew"
    Then each missing tool installs in turn (Installing…, Homebrew's last line), and once Colima is back the page reads again: the empty
      page with "Create Default Machine"

  Scenario: machines-S05 The list cannot be read
    Given Colima fails with "The fake world fails every call"
    Then the page shows the problem in words with "Try Again" and Details
    When the person presses "Try Again"
    Then the list is asked for again

  Scenario: machines-S06 Selecting a machine shows its detail
    Given the list shows two machines
    When the person selects "work"
    Then the detail shows "work" with the Info tab open
    And the shared selected machine is "work"

  Scenario: machines-S07 Starting a machine shows progress
    Given "work" is stopped
    When the person presses Start on "work"
    Then the row shows "Starting" with the latest Colima progress line and a progress bar
    And when the operation finishes the row shows "Running"

  Scenario: machines-S08 Stopping a machine
    Given "default" is running
    When the person presses Stop on "default"
    Then the row shows "Stopping" and then "Stopped"

  Scenario: machines-S09 Restarting a machine
    Given "default" is running
    When the person presses Restart on "default"
    Then the row goes through "Stopping" and "Starting" and ends "Running"

  Scenario: machines-S10 Delete asks first and keeps the data by default
    Given "work" is stopped
    When the person presses Delete on "work"
    Then a dialog asks "Delete work?" with the box "Also delete its data" off
    When the person confirms
    Then "work" is deleted and its data is kept
    And the row is gone

  Scenario: machines-S11 Delete can also delete the data
    When the person presses Delete, ticks "Also delete its data" and confirms
    Then the machine is deleted with its data

  Scenario: machines-S12 Cancelling the delete changes nothing
    When the person presses Delete and then Cancel (or Escape)
    Then the dialog closes and the machine is still listed

  Scenario: machines-S13 A failed action says why
    Given Colima fails to stop "default"
    When the person presses Stop on "default"
    Then the row shows the error in orange under the name
    And the toast says what went wrong
    And both show colima's message, not its raw log line (`time=… level=fatal msg=…`), followed by a next step: the error's own, else "Check the machine’s Logs tab, then try again."

  Scenario: machines-S14 Info shows every configuration value
    Given "default" is selected and running
    Platform note (Linux): the Engine row reads "Standard (QEMU)": Colima on Linux has no vz or krunkit.
    Then Info lists CPUs, memory, disk, root disk, the engine ("Engine  Lightweight (Krunkit)", engine-S08), runtime, architecture, Kubernetes and its version, mounts, mount type, network address, DNS, environment, hostname, SSH agent, port forwarder
    And the Docker socket and the address each have a copy button
    And live use (CPU, memory, disk, uptime) shows while it runs

  Scenario: machines-S15 Terminal opens a shell in a running machine
    Given "default" is selected and running
    When the person opens the Terminal tab
    Then a shell session opens through `colima ssh` and its banner shows

  Scenario: machines-S16 Terminal takes input and shows when it ends
    Given a terminal session is open
    When the person types a line and presses Return
    Then the line is sent to the session and the answer shows
    When the session ends
    Then the terminal says "Process exited with code N." with Reconnect (the button, or View > Reconnect Terminal; no key of its own)

  Scenario: machines-S17 Terminal of a stopped machine
    Given "work" is selected and stopped
    When the person opens the Terminal tab
    Then it says the machine is not running and offers Start

  Scenario: machines-S30 Stats shows the machine's usage over the last minutes (parity M2)
    Given "default" is selected and running
    When the person opens the Stats tab (Info, Terminal, Stats, Logs)
    Then under "Machine process on your Mac" two cards CPU and Memory show the value now and a line chart of the last 5 minutes
      (the container Stats card: same chart, axis "5 min · 3 min · now"), read every 2 s from the machine's process on the Mac
      (Lima's host agent; CPU 100 % per core, memory as Activity Monitor counts it)
    And "Inside the machine" shows Disk and Memory in use with a bar ("12 GB of 100 GB"), read every 10 s
    And leaving the tab stops the reads; a machine that restarts starts a new line
    And before the first reading it says "Reading the machine's usage…"; a process that cannot be read says so in plain words and keeps trying
    Given "work" is selected and stopped
    When the person opens the Stats tab
    Then one calm line reads "Start work to see its usage" with Start, and nothing is read

  Scenario: machines-S18 New Machine and Edit open the sheet
    When the person presses "New Machine" (or Command-N)
    Then the new machine sheet is asked for
    When the person presses Edit on a machine
    Then the sheet is asked for with that machine

  Scenario: machines-S19 Long names, many rows and jumps
    Given 40 machines, one with a 60 character name
    Then the list scrolls and the long name is cut at the end (the shared list row; the detail head cuts in the middle)
    When the person presses "Show Containers" on a running machine
    Then the Containers page is opened for that machine through the navigator

  Scenario: machines-S20 Leaving the page stops the live updates
    Given the Machines page is open
    When the person goes to another page
    Then the operation stream and the detail's reads end and nothing reloads the list

  Scenario: machines-S06b Arrow keys move the selection
    Given the list has the focus
    When the person presses the Up or Down arrow
    Then the previous or next machine is selected and the detail follows (the ends stop)

  Scenario: machines-S21 A create shows its steps in the detail from the press
    Given the page has no machine (or the sheet's Create, which closes at once)
    When the person presses Create Default Machine
    Then within a second the new row is selected and the detail is the step view: "Creating default", the config being created
      ("Docker · 2 CPU · 4 GB · 100 GB"), the steps (Download Linux image, Start the machine, Start Docker, Set up docker commands)
      with the current one moving, "step 1 of 4 · 0:07", "Colima: <latest line>" and Cancel… (the StepProgressView; the sheet has no steps view any more)
    And the header says "1 machine · creating default", never "No machines"
    And the download step reads "Downloading the Linux image · 120 of about 330 MB" with a determinate bar; the row "Downloading 120 MB 1:59"
    And the row's step words are short ("Starting machine…", "Starting Docker…", "Setting up docker…")
    And never the Info table of a machine that does not exist yet

  Scenario: machines-S21b A create or edit is a background job (owner round 2)
    Given the New Machine sheet's Create or the Edit sheet's Save (or a Kubernetes change), after the sheet's own checks
    Then the sheet closes at once and the page starts a job in the app's Jobs store (`PageEnv.jobs`), so the work goes on while another page is open
      and while this page is built again; the page follows the store (`Effect::observe_jobs`, `JobsChanged`) and takes the running create
      back from it (the selected placeholder row, the elapsed time the store counts)
    And until Colima lists the machine a job row above the list says "Creating work-2…" with the time and Cancel…
    When it ends well
    Then the list is read again and the toast says "work-2 is ready"
    When it fails
    Then the job row stays: the reason in Colima's words, what to do, Retry, Edit… and Dismiss
      (Retry asks "Delete the partly made work-2 and try again?" when Colima left a machine; Edit… opens the sheet again with what was typed)
    When the person presses Cancel… on a running create
    Then the question "Stop creating work-2?" (Keep Creating · Stop and Delete) is on the page; Stop and Delete cancels the operation,
      deletes the partly made machine with its data and takes the row away

  Scenario: machines-S22 Running at Colima's done
    Given a create or start whose Colima printed `done`
    Then the row reads Running with its facts once, the header counts it running and the detail is the normal one,
      even while the command closes and Colima's list still reads it starting
    And a create that makes the machine docker's target first shows every step done, "docker commands use default" last, for 0.6 s,
      then the normal detail (EV3-01)

  Scenario: machines-S34 Step 4 "Set up docker commands" moves (EV3-01, EV4-01)
    Given a create that makes the machine docker's target
    When Colima prints `Successfully created context "colima"` while it provisions Docker
    Then "Set up docker commands" waits its turn while "Starting Docker…" runs: one step runs at a time, never two spinners
    And at Colima's done it reads "docker commands use default" with a check for 0.6 s before the running machine shows
    And Cancel… is gone (its room kept) while the done steps stay

  Scenario: machines-S31 A busy row keeps its line (r2-polish)
    Given a machine is created, started, restarted or changed
    Then its row shows no Docker, engine or K8s badge, only the status word ("Creating…", "Applying…") and the line under the name with the
      step and its time ("Starting machine… 1:38"), which fits the 352-wide list column at 1040 and 1280 wide windows
    And no row line or step label ever ends in two ellipses
    When it is done the badges come back

  Scenario: machines-S32 No address
    Given a machine without an address (Krunkit, or Apple Virtualization without a network address; Colima may print an empty one)
    Then Info's Address reads "–" (the app's empty value, quieter) with no copy button; an address keeps its copy button

  Scenario: machines-S33 Memory in use reads MB under 1 GB
    Then the Stats tab's Memory value, its chart axis, "Inside the machine" and Info's "Memory in use" say whole MB under 1 GB
      ("48 MB", "512 MB") and GB with one decimal from 1 GB ("1.5 GB"), never "0 GB"
    And the chart's "now" ends at the plot's right edge (never cut)

  Scenario: machines-S34 Kubernetes on and off from Machines (owner review T2, T3, T4)
    Given a running machine
    When the person changes Kubernetes in the Edit sheet and saves, or presses the Info row's Turn On… / Turn Off…
    Then the one Kubernetes notice asks first; Cancel leaves everything as it was
    And Turn On closes the sheet and the detail shows "Restarting default to turn on Kubernetes" with the real steps, the bar while
      Kubernetes downloads, Colima's latest line and "Colima downloads and starts Kubernetes; Colima Desk shows its progress."
    And the row reads "Restarting machine…", "Getting Kubernetes…" or "Downloading 42 MB" with the time
    And the time counts up every second in the row and beside the running step for as long as it runs, also when Colima prints no
      progress for minutes (the first download), and the note says it can take several minutes; the progress stays on the machine
      (its row and detail), never a bar over the other pages, which stay usable (R07 old-2)

  Scenario: machines-S35 docker commands go to another app (owner review T9)
    Given a machine starts or restarts while docker commands go to OrbStack, Docker Desktop or another app
    Then the banner says "default is running. docker commands in Terminal still go to OrbStack." with Not now and Use default (never "Keep current")
    And Not now is remembered for that machine (a restart or the next launch does not ask again; Settings and the toolbar can still switch)
    And it never shows when the machine is already docker's target
    And it never shows while there is only one Colima machine: there is nothing to choose (owner review R07 old-7, where docker's
      own `default` context after a restart read "default is running … still go to default")

  Scenario: machines-S36 Linux without Colima hides the Colima group
    Given Linux where `colima` is not installed (the machine list fails with "Colima is not installed")
    When the Machines page asks for the list
    Then the page tells the shell so with `Delegate::ColimaAvailable(false)` and the shell hides the Colima group
    And a link to the page still shows how to add Colima, with Check Again
    When Check Again finds Colima
    Then the page sends `Delegate::ColimaAvailable(true)` and the shell shows the group again

  Scenario: machines-S37 A row's context menu has the row's actions
    Given a running machine and a stopped machine
    When the person opens the menu of the running one
    Then it offers Stop, Restart, Edit…, Show Containers and Delete…; the stopped one offers Start, Edit… and Delete…
```
