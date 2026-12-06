# Spec: the main window (SHL-T1)

The window around every page: the sidebar with its groups, the hide-sidebar toggle, the machine picker in the title row, the keyboard shortcuts to every page, the window minimum and the toast. Feature `FeatureShell` (`ShellFeature`, `ShellView`). Ids `shell-S01` to `shell-S22`, and `shell-S40`.

```gherkin
Feature: Sidebar

  Scenario: shell-S01 The sidebar shows the four groups and Settings
    When the window opens
    Then the sidebar shows Docker with Containers, Volumes, Images and Networks
    And Kubernetes with Pods and Services
    And Colima with Machines (the heading names where Docker runs, D-038)
    And General with Activity Monitor and Commands
    And Settings at the foot
    And every item has a line icon in the accent

  Scenario: shell-S02 Choosing a sidebar item shows its page
    Given the Containers page is on show
    When the person chooses Images in the sidebar
    Then the Images page shows and Images is the selected row

  Scenario: shell-S03 Command 1 to 9 and Command comma reach every page
    When the person presses Command 1 to Command 9
    Then Containers, Volumes, Images, Networks, Pods, Services, Machines, Activity Monitor and Commands show in that order
    And Command comma shows Settings

  Scenario: shell-S04 The hide-sidebar toggle folds and brings back the sidebar
    Given the sidebar is open
    When the person presses the sidebar toggle in the toolbar next to the traffic lights (or View > Hide Sidebar, ⌃⌘S, as in macOS and the reference app)
    Then the sidebar folds and the page takes the whole window
    When the person presses the same toggle again
    Then the sidebar is back
    And the open sidebar is 168 wide and shows "Activity Monitor" in full, and the window has no title text

Feature: Machine picker

  Scenario: shell-S05 The picker chooses the default machine first
    Given the machines default (running) and work (stopped)
    And no machine was chosen before
    When the window opens
    Then the picker shows default with a green dot

  Scenario: shell-S06 Without a default machine the picker takes the first running one
    Given the machines alpha (stopped) and beta (running)
    When the window opens
    Then the picker shows beta
    And with every machine stopped it shows the first one

  Scenario: shell-S07 A machine chosen before stays chosen
    Given work was chosen before and still exists
    When the machines load again
    Then the picker still shows work
    And when work no longer exists the picker falls back to the rule of shell-S05

  Scenario: shell-S08 Switching the machine changes what the pages show
    Given the picker shows default
    When the person picks work
    Then every Docker and Kubernetes page shows work
    And a toast says "Showing work"

  Scenario: shell-S09 The picker lists every machine with its state
    When the person opens the picker
    Then each machine shows with a dot in its state colour and its state in words
    And a long machine name is cut at the end, not wrapped
    And the last item is Manage Machines, which shows the Machines page

  Scenario: shell-S10 With no machine the picker offers to make one
    Given Colima has no machine
    Then the picker says "No machine"
    And its item New Machine shows the Machines page

  Scenario: shell-S11 Without Colima the picker says so
    Given Colima is not installed
    Then the picker says "Colima not installed" with a grey dot

  Scenario: shell-S12 A failed machine list can be tried again
    Given the machine list fails
    Then the picker says "Machines unavailable" with a red dot
    When the person chooses Try Again in the picker
    Then the machines load again

Feature: Badges

  Scenario: shell-S13 Containers carries the count of unhealthy containers
    Given 2 containers of the chosen machine fail their health check
    Then the Containers row shows a red 2

  Scenario: shell-S14 Machines carries the count of machines in error
    Given one machine is in error
    Then the Machines row shows a red 1

  Scenario: shell-S15 Pods carries the count of pods that are not running
    Given the chosen machine runs Kubernetes and one pod is Pending
    Then the Pods row shows a red 1
    And without Kubernetes the Pods row has no badge

Feature: Moving between pages and keeping up to date

  Scenario: shell-S16 Another page opens a page with an item on another machine
    Given the Volumes page asks to show a container on machine work
    Then the picker shows work and the Containers page shows

  Scenario: shell-S17 A request for a service shows Services
    When a page asks for the kubernetes page with services/default/web
    Then the Services row is selected

  Scenario: shell-S18 The picker follows machine operations
    Given work is starting
    When the start finishes
    Then the machines load again and the dot of work turns green

  Scenario: shell-S19 A toast goes away by itself
    Given a toast shows
    Then it is gone after 3 seconds
    And a new toast replaces the one on show

  Scenario: shell-S20 A request from another page works while first run shows
    Given the first-run screen is showing
    When first run asks for the new-machine sheet, or the menu bar asks for Settings
    Then first run steps aside for the session and the shell shows that page

  Scenario: shell-S21 The saved default machine
    Given Settings chose "work" as the default machine
    When the picker has no machine chosen yet
    Then it picks "work" while it exists, then the rule of shell-S05

  Scenario: shell-S22 The machines are read again on the saved interval
    Given Settings chose a refresh interval
    Then the picker and the badges read the machines again that often

  Scenario: shell-S40 The shell keeps the engine state of the picked machine
    Given the shared engine state every page reads
    Then it is unknown until the first machines read answers (pages show nothing, never "No machine running")
    And it follows the read, the picked machine and the operations: no machine, Colima not installed, stopped (naming another machine
      that runs), starting or creating with the current step and time, start failed with Colima's message, running
```

## Window rules

- Smallest window 1040 x 680 (the content minimum is 1040 x 628: the title row takes the rest).
- The page column scrolls on its own; the sidebar scrolls when the window is short.
- Ids: sidebar rows `sidebar-<item>` (`containers`, `volumes`, `images`, `networks`, `pods`, `services`, `machines`, `monitor`, `commands`, `settings`); `shell-hide-sidebar`, `shell-show-sidebar`, `shell-machine-picker`, `shell-machine-<name>`, `shell-manage-machines`, `shell-new-machine`, `shell-retry`, `shell-machine-list` (the open picker); the shell root `page-shell`. The toast is the CastleDesign `.toast` (no id).
