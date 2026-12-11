# Spec: New and Edit Machine sheet

The sheet creates a Colima machine or changes an existing one. It runs on the fake world through `MachinesClient` and `SystemClient`. Ids: `machines-sheet-S20` to `S46`. Control ids: `machines-sheet-<control>`.

```gherkin
Feature: New and Edit Machine sheet

  @machines-sheet-S20
  Scenario: A new machine starts with safe defaults; the first machine becomes docker's target
    When I open New Machine
    Then the name is empty and Create is dimmed
    And the sheet shows the name, CPUs, memory and disk first, then "Use this machine for docker commands in Terminal", how long it takes, and a folded "Advanced"
    And the runtime is Docker, CPUs are 2, memory is 2 GB and disk is 100 GB
    Platform note (Linux): the Engine group offers "Standard (QEMU)" only, selected and fixed (machines-sheet-S46)
    And the Engine group shows the engine this Mac offers: "Lightweight (Krunkit) · recommended" on an eligible Mac, else "Compatibility (Apple Virtualization)" (spec-engine.md, engine-S06)
    And Kubernetes is off; Rosetta shows only under Compatibility (never on Linux)
    And with a machine already there the docker commands toggle is off, help "Off: Terminal keeps using <machine>.", and the time line says "Usually takes under a minute."
    And with no machine yet the toggle is on, help "On for your first machine.", and the time line says "The first machine downloads about 300 MB and takes 1 to 5 minutes." (D-037)

  @machines-sheet-S21
  Scenario: A name has lower case letters, digits and dashes
    When I type "Work_Machine"
    Then I see "Use lower case letters, digits and dashes only." and Create stays dimmed
    When I type "work-2"
    Then the message goes away and Create is available

  @machines-sheet-S41
  Scenario: Names Colima reserves are refused
    When I type "colima" or "colima-work"
    Then the name shows "This name is reserved by Colima." and Create is dimmed
    And a name is also taken when Colima's short name matches an existing machine ("colima-work" and "work")

  @machines-sheet-S22
  Scenario: A name is unique
    Given a machine called "default" exists
    When I type "default"
    Then I see "A machine with this name exists." and Create stays dimmed

  @machines-sheet-S23
  Scenario: CPUs and memory stay within the Mac
    Given the Mac has 10 CPUs and 32 GB of memory
    Then the CPU slider goes from 1 to 10 and the memory slider from 1 to 32 GB
    And a value above the limit is brought back to the limit

  @machines-sheet-S24
  Scenario: Disk only grows on edit
    Given the machine has a 100 GB disk
    When I edit it
    Then the disk slider starts at 100 GB and cannot go lower
    And a hint says a disk can grow but not shrink

  @machines-sheet-S25
  Scenario: I choose the runtime, VM type and architecture
    When I pick containerd, qemu and x86_64
    Then the sheet shows those choices and the summary uses them

  @machines-sheet-S26
  Scenario: Rosetta needs vz and an Apple silicon guest
    When the VM type is vz and the architecture is the Mac's own
    Then the Rosetta switch is available
    When I pick qemu or x86_64
    Then Rosetta is switched off and dimmed with a hint

  @machines-sheet-S27
  Scenario: Kubernetes has an optional version
    When I switch Kubernetes on
    Then a version field appears
    When I switch it off
    Then the field goes away and the version is forgotten

  @machines-sheet-S28
  Scenario: Mounts are a list of folders
    When I add "/Users/me/src"
    Then the folder shows read-only
    When I switch Writable on and then remove it
    Then the list is empty again
    And adding the same folder twice or an empty path does nothing

  @machines-sheet-S29
  Scenario: The mount type follows the VM type
    When I pick qemu while the mount type is virtiofs
    Then the mount type becomes sshfs
    And the mount type menu of a qemu machine offers sshfs and 9p only (virtiofs needs vz)

  @machines-sheet-S30
  Scenario: The active Docker context is opt in
    When I switch "Make this the active Docker context" on
    Then the summary has --activate and otherwise --activate=false

  @machines-sheet-S31
  Scenario: Fields that cannot change are read-only on edit
    When I edit a machine
    Then the name, runtime, architecture and mount type are shown as text with the hint "Fixed when the machine was created."
    And the engine is shown read-only with "The engine is chosen when a machine is created. Make a new machine to use another." (engine-S07)

  @machines-sheet-S32
  Scenario: The summary shows the colima start command for a new machine
    Then the summary lists every flag, can be copied and updates as I change fields

  @machines-sheet-S33
  Scenario: The summary of an edit lists only what changed
    When I change CPUs from 2 to 4 on "default"
    Then the summary is "colima start --profile default --cpus 4"
    And with nothing changed it says "No changes yet." and Save is dimmed

  @machines-sheet-S34
  Scenario: Create closes the sheet at once and the create goes on in the list (owner round 2; was "the sheet shows the steps")
    When I fill in "work-2" and press Create
    Then the checks of the form run (name, taken name, host resources) and, when they pass, the sheet closes at once: there is no "Creating work-2" step view, no Hide, no Failed view in the sheet
    And the work is a background job of the app (the Jobs store the shell owns), so it goes on while another page is open and while the Machines page is built again
    And the Machines page shows it in its list: the new row "work-2 · Creating…" (selected, with the steps in the detail, the same words as before) and, until Colima lists the machine, a job row above the list with the elapsed time
    When the create ends
    Then the list is read again and the toast says "work-2 is ready" (first machine: "default is ready. docker commands now use it.")

  @machines-sheet-S35
  Scenario: Save applies the edit in the background
    When I change memory and press Save
    Then the sheet closes at once and the machine's edit goes on as a job of the app (a running machine restarts to apply it)
    And the row shows "Applying…" and, when it ends, the toast says "<name> is ready" and the list is read again

  @machines-sheet-S36
  Scenario: A failed create or edit is a failed row with the reason, Retry and Edit…
    Given Colima fails at the machine step
    When I press Create
    Then the sheet has closed already, and the job row on the Machines page turns to "Couldn't create work-2" with Colima's message and what to do: download "Check your internet connection and try again.", machine "Check free disk space and try again.", other "Open the log for details."
    And the row has Retry, Edit… and Dismiss
    When Colima left a partly made machine and I press Retry
    Then I am asked "Delete the partly made work-2 and try again?" and Delete and Try Again deletes it, then creates again; Keep leaves the failed row as it is
    When nothing was left, Retry creates again without a question
    When I press Edit…
    Then the sheet opens again with what I typed (not the defaults) and the failed row goes into it; Create there starts a new job
    And a failed edit is the same: a failed row with the reason, Retry (the same edit again) and Edit… (the Edit sheet with the typed values)

  @machines-sheet-S37
  Scenario: Cancel closes without changes
    When I press Cancel
    Then the sheet closes and no machine changes

  @machines-sheet-S38
  Scenario: The host cannot be read
    Given the Mac's resources cannot be read
    Then I see "Could not read this Mac" with Try again and Cancel
    When it works on retry
    Then the form shows

  @machines-sheet-S39
  Scenario: A small Mac brings the defaults down
    Given the Mac has 1 CPU and 1 GB of memory
    Then the defaults are 1 CPU and 1 GB

  @machines-sheet-S43
  Scenario: Editing a running machine says that saving restarts it
    Given the machine runs
    When I change CPUs
    Then the foot says "<name> is running. Saving restarts it, because Colima applies changes only by starting the machine." and the button reads Save and Restart
    When I press Save and Restart
    Then the change is saved and the machine is restarted

  @machines-sheet-S44
  Scenario: Editing a stopped machine says that saving starts it
    Given the machine is stopped
    When I change CPUs
    Then the foot says "<name> is stopped. Saving starts it, because Colima applies changes only by starting the machine." and the button reads Save and Start
    And there is no Save without a start: Colima 0.10.3 writes the settings only as part of `colima start`, and Desk never writes colima.yaml itself

  @machines-sheet-S45
  Scenario: The free space of the Mac does not cap the disk
    Given the Mac has 35 GB free
    When I open New Machine
    Then the disk is 100 GB, the same as `cdesk machines create` without flags, and the slider goes up to 2000 GB
    And a hint says the Mac has 35 GB free and the disk may run out of space

  @machines-sheet-S40
  Scenario: Cancel stops a create cleanly, after asking (on the page, not in the sheet)
    Given a create is running (its row on the Machines page, or the selected machine's steps)
    When I press Cancel…
    Then I am asked "Stop creating work-2?" with "The partly made machine is deleted." [Keep Creating] [Stop and Delete]
    When I press Stop and Delete
    Then the operation is cancelled, the partly made machine is deleted with its data (the job's cleanup), the row goes and the list is read again
    And an edit cannot be stopped half-way: its row has no Cancel…

  @machines-sheet-S46
  Scenario: Linux offers QEMU only
    Given Linux (no vz, no krunkit)
    When I open New Machine
    Then the VM type is qemu, the mount type is sshfs (9p is the other choice) and there is no Rosetta switch
    And the Engine group says "Colima on Linux runs machines with QEMU."
```
