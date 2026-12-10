# Spec: Activity Monitor and Commands (MON-T1)

Two pages. The Activity Monitor is a table of the machines and the containers running in them with CPU, memory, network and disk figures that move once a second. The Commands page lists copyable terminal commands for the selected machine. Ids `monitor-S01` to `monitor-S19`; the test-case ids (`CASE-MONITOR-1` to `CASE-MONITOR-19`) are in `docs/test-cases-monitor.md`.

```gherkin
Feature: Activity Monitor

  Scenario: monitor-S01 Opening the page shows a loading state, then the table
    Given the person opens Activity Monitor
    Then the page shows "Loading machines" until the first answer
    And then a table with the columns Name, CPU, Memory, Network and Disk

  Scenario: monitor-S02 A machine row shows its own figures
    Given the machine "default" is running
    Then its row shows the CPU share of the whole machine, the memory in use of the memory it has, the network speed and the disk speed
    And a stopped machine shows a dash in every figure and a quiet row

  Scenario: monitor-S03 Containers sit under their running machine
    Given "default" runs 20 containers
    Then each container is a row under it, indented, with the container's name and its own figures
    And a stopped machine has no container rows

  Scenario: monitor-S04 The figures refresh by themselves
    Given the table is shown
    When a second passes
    Then every figure takes its new value
    And the selected row and the sort order stay as they were

  Scenario: monitor-S05 A column header sorts the table
    When the person presses the header "CPU"
    Then machines are ordered by CPU, highest first, and containers under each machine in the same order
    When the person presses it again the order reverses
    When the person presses it a third time the table returns to its own order

  Scenario: monitor-S06 A machine's containers fold away
    When the person presses the arrow of "default"
    Then its container rows hide and the arrow turns
    And pressing it again shows them

  Scenario: monitor-S07 The totals line sums what runs
    Then under the table a line says how many machines and containers run, the CPU in use, the memory in use and the network and disk speed together

  Scenario: monitor-S08 Opening a row jumps to the page of that item
    When the person selects a container row and presses Open (or double-clicks it, or presses Return)
    Then the Containers page opens with that container selected, on its machine
    And opening a machine row shows the Machines page with that machine selected

  Scenario: monitor-S09 Live refresh can be paused
    When the person presses Pause
    Then the figures stop moving and the button says Resume
    When the person presses Resume the figures move again

  Scenario: monitor-S10 Nothing running says so
    Given every machine is stopped or there is no machine
    Then the page says "Nothing is running" and tells the person to start a machine
    And with every machine stopped the machine rows still show, quiet

  Scenario: monitor-S11 A failure shows the error screen
    Given the machine list cannot be read
    Then the page shows the error in plain words with Details, Copy and Try again
    When the person presses Try again the page loads again

  Scenario: monitor-S12 Long names and many rows stay readable
    Given a container with a very long name and 200 containers
    Then the name is cut with an ellipsis in the middle of the line, the figures stay aligned, and the table scrolls

  Scenario: monitor-S13 Keyboard shortcuts act on the page
    Then Option-Command-P pauses and resumes, Option-Command-R refreshes the list, and Option-Command-O opens the selected row
    And Shift-Option-Command-D copies the Docker context command of the selected machine, on any page (Option-Command-D is the system shortcut for the Dock)
    And every control has an accessibility id starting with "monitor-"

Feature: Commands

  Scenario: monitor-S14 The page shows commands of the selected machine
    Given the machine "default" is selected
    Then the page lists, in groups Docker, Colima and Kubernetes, the commands to use it from a terminal
    And each command has a Copy button beside it

  Scenario: monitor-S15 A named machine puts its profile in the commands
    Given the machine "work" is selected
    Then the Docker context is "colima-work", and the Colima commands carry "--profile work"
    And for "default" there is no profile flag and the context is "colima"

  Scenario: monitor-S16 Start carries the machine's settings
    Then "colima start" lists the machine's CPUs, memory, disk, VM type, runtime, mount type and every other setting that is not Colima's default

  Scenario: monitor-S17 The Kubernetes group follows the machine
    Given Kubernetes is on for the machine
    Then the group shows "kubectl config use-context colima"
    And when it is off the group says Kubernetes is off on this machine and shows nothing to copy

  Scenario: monitor-S18 Copy puts the command on the clipboard
    When the person presses Copy beside a command
    Then the command is on the clipboard and the button says "Copied" for a moment

  Scenario: monitor-S19 States without a machine
    Given no machine is selected, or the selected machine is gone, or Colima is not installed
    Then the page says so in plain words with what to do next
    And when the selected machine changes, the commands change with it

  Scenario: monitor-S20 A machine that starts or stops elsewhere, or a stream that dies, shows
    Given the page is open
    Then the machine list is read again every few seconds, and a machine that started shows its row with figures
    And when a machine's stream ends, its row goes to dashes (quiet) and the list is read again; a machine that stopped shows as stopped

  Scenario: monitor-S21 A container started later gets its name
    Given a container whose name is not known yet shows its 12 character ID
    Then the names are asked for again a few samples later, never in parallel, and the name replaces the ID

  Scenario: monitor-S22 Rows are buttons and move with the arrow keys
    Then a row can be pressed (it is selected), the Up and Down arrow keys move the selection, and Return or a double click opens it

  Scenario: monitor-S23 Copy Docker Context Command follows the selected machine
    Given any page is shown
    When the person chooses Copy Docker Context Command
    Then the command of the machine selected now is on the clipboard ("docker context use colima-work"), even if the Commands page was never opened

  Scenario: monitor-S24 Memory reads the same on the page and in cdesk stats
    Then a memory figure is said one way by the Monitor page and `cdesk stats`: binary units written MB and GB, MB below a gigabyte ("39 MB", "99.5 MB", "2.4 GB"), one decimal at most, so a small container never reads "0 GB"
    And `cdesk stats` labels the total row "all containers", and the total's memory limit is the machine's memory (not the sum of the containers' limits)

  Scenario: monitor-S25 Nothing runs: the engine-off state (T12, T1)
    Given no machine runs and the picked machine's engine is off (no machine, stopped, starting, failed, Colima missing)
    Then the page shows the one engine-off state centred in the page, with the noun "activity" (ids `monitor-engine-off`, `monitor-engine-starting`)
    And no machine offers [Create Default Machine] and Customize…; a stopped machine [Start default]
    And a machine that runs elsewhere keeps the table; the toolbar's Open, Refresh and Pause are round icon buttons as on the other pages

  Scenario: monitor-S26 Update Frequency (parity A1, OrbStack's clock menu)
    Given the toolbar's round clock button with a menu (id `monitor-frequency`): Every Second (default, not saved), Every 2 Seconds, Every 5 Seconds
    When a period longer than a second is chosen
    Then each machine's figures and its containers' figures change at most once a period (a sample a quarter second early counts)

  Scenario: monitor-S27 Stop the selected row (parity A1, OrbStack's ⓧ Stop)
    Given a running machine or container row is selected (Stop, id `monitor-stop`, is off otherwise)
    When Stop is pressed
    Then the question "Stop <name>?" shows (machine: "Its containers stop too, and docker commands that use it stop working until you start it again."; container: "The container stops; start it again from Containers."), Cancel / Stop (id `monitor-stop-dialog`)
    And Stop stops it through the machines or containers client, the table is read again and the toast says "Stopped <name>" (or "Couldn't stop <name>: <why>")

  Scenario: monitor-S28 One toolbar row (r2-polish)
    Then Activity Monitor and Commands draw the one toolbar row of every other page: the title and the subtitle after the machine picker
      ("default ▾ · 1 machine running · 20 containers", "default ▾ · running") where Containers' title sits (1 pt), the Activity Monitor
      buttons (Open, Refresh, Pause, Update Frequency, Stop) as glass icon buttons at the trailing end, and no title row under the toolbar

  Scenario: monitor-S29 Commands without Colima or docker (D-040)
    Given Colima or the docker command is gone after first run (also with no machine picked)
    Then Commands shows first run's list "What Colima Desk needs" with "Install with Homebrew" (ids `commands-tools`, …); once everything
      is back the page reads again
      *Platform note: on Linux Commands shows "Colima is not installed" with Check Again; it never installs anything.*

  Scenario: monitor-S30 Live charts of the totals (the Rust app)
    Given a machine runs
    Then four small charts above the table (CPU, Memory, Network, Disk) draw the totals of the last two minutes and slide by themselves once a second
    And pausing stops them, and with nothing running the charts are not drawn

  Scenario: monitor-S31 Docker hosts are rows too (the Rust app)
    Given a Docker host that is not a Colima machine (a remote host, a local socket) is reachable
    Then it is a row with its containers under it and the sum of their figures; it has no Stop (only Colima machines and containers stop) and Open shows Connections

  Scenario: monitor-S32 Commands for a Docker host that is not a Colima machine (the Rust app)
    Given the selected target is a Docker host
    Then Commands lists one Docker group built with --host and DOCKER_HOST, and no Colima or Kubernetes group

  Scenario: monitor-S33 The page on a target that is not a Colima machine (the Rust app)
    Given the chosen target is a Docker engine (the system socket, rootless Docker, Podman or a remote host), with or without Colima installed
    Then the table shows one group named after the target with that engine's containers; the page never asks Colima for its machines, so a missing Colima is not an error here
    And on no chosen target a missing Colima counts as no machines: the Docker hosts still show, and only a real failure of the machine list is the error "Can't read the machines"
    And choosing another target reads the page again for it, and leaving the page stops the poll, the chart clock and every stream
```
