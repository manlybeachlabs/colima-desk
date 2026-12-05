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
```
