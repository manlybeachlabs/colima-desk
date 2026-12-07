# Spec: menu bar launcher (MBR-T1)

A small menu in the menu bar that opens the app. A status icon with four states, one row per machine with a Start or Stop item, Open Colima Desk, Settings… and Quit. The Dock icon shows only while a window is open. Ids `menubar-S01` to `S22`.

```gherkin
Feature: The status icon

  Scenario: menubar-S01 The icon shows running when a machine runs
    Given a machine is running
    Then the menu bar icon is the brand kit's llama (a template image, 18 pt), whole, and VoiceOver reads "Colima running"

  Scenario: menubar-S02 The icon shows changing while a machine starts or stops
    Given a machine is starting or stopping
    Then the llama fades in step by step and VoiceOver reads "Colima changing state"

  Scenario: menubar-S03 The icon shows stopped when no machine runs
    Given every machine is stopped, or there are none
    Then the llama is faint and VoiceOver reads "Colima stopped"

  Scenario: menubar-S04 The icon shows an error when something went wrong
    Given a machine is in error, or the list of machines could not be read, or a start or stop failed
    Then the llama carries a badge and VoiceOver reads "Colima error"

Feature: Machines in the menu

  Scenario: menubar-S05 One row per machine with its state
    Given the machines "default" (running) and "work" (stopped)
    Then the menu shows a row for each with the name and the state word

  Scenario: menubar-S06 A stopped machine offers Start
    Given a stopped machine
    When the person presses Start on its row
    Then the row shows "Starting…" and then "Running"

  Scenario: menubar-S07 A running machine offers Stop
    Given a running machine
    When the person presses Stop on its row
    Then the row shows "Stopping…" and then "Stopped"

  Scenario: menubar-S08 A row that is busy cannot be pressed again
    Given a machine is starting
    Then its row shows "Starting…" and has no Start or Stop item

  Scenario: menubar-S09 A failed start or stop says so
    Given Start fails
    Then the row shows the problem in one sentence, the machine keeps its state and the icon shows an error
    And pressing Start again tries again

  Scenario: menubar-S10 The menu loads the machines when it opens
    When the menu opens
    Then it shows "Looking for machines…" until the list arrives
    And every later open reads the list again while the rows (or the failure) already on show stay; Refresh shows the loading line
    And a start or stop anywhere in the app (the window, the picker) updates the rows and the icon without opening the menu

  Scenario: menubar-S11 No machines yet
    Given Colima has no machines
    Then the menu says "No machines yet" with "Create Default Machine…" (machine-ux M03)
    When the person chooses it
    Then the recommended default machine is created and activated for docker commands (D-037) and the main window opens on its progress

  Scenario: menubar-S12 Colima is not installed
    Given Colima is not installed
    Then the header says "Colima not installed" (never "Colima stopped", M40), the line says "Install it with Homebrew: brew install colima",
      Check Again reads again, and the icon is stopped

  Scenario: menubar-S13 The list could not be read
    Given reading the machines fails
    Then the menu shows the sentence and Try Again, and the icon shows an error

  Scenario: menubar-S14 Long names and many machines
    Given a machine with a very long name and more than eight machines
    Then names are shortened in the middle, the first eight rows show and "N more in Colima Desk…" opens the Machines page

Feature: Opening and leaving

  Scenario: menubar-S15 Open Colima Desk
    When the person chooses Open Colima Desk or presses ⌘O in the menu
    Then the app window opens and comes to the front

  Scenario: menubar-S16 Settings
    When the person chooses Settings… (⌘,)
    Then the app opens on the Settings page

  Scenario: menubar-S17 Quit asks once when machines run
    Given a machine is running
    When the person chooses Quit Colima Desk from this menu or from the app menu (⌘Q)
    Then the main window comes to the front and one question asks whether to stop the machines too, with a checkbox "Also stop the machines", Quit and Cancel
    And Quit with the box ticked stops the machines first, with it clear leaves them running, and Cancel closes the question and the app stays
    And the menu reads the machines again when Quit is chosen (a machine changed outside the app counts), and every 10 seconds while the app runs
    And the question also asks when a machine is starting or stopping ("work is still starting or stopping. Quitting now can leave it half done.")
    And while the machines stop the question stays open with "Stopping default…"; a stop that fails or takes longer than a minute shows its sentence with Quit Anyway and Cancel, and the app does not quit by itself

  Scenario: menubar-S18 Quit with nothing running does not ask
    Given no machine runs
    When the person chooses Quit
    Then the app quits at once

Feature: The Dock icon

  Scenario: menubar-S19 The Dock icon shows only while a window is open
    Given the app has no window open
    Then the app lives in the menu bar only
    When a window opens
    Then the Dock icon shows, and it goes away when the last window closes

Feature: Where docker commands go and a create (machine-ux A2)

  Scenario: menubar-S20 A create shows in the menu
    Given a machine is being created (from the window, the menu or cdesk)
    Then its row says "work · Creating… 1:12" (a row of its own while Colima does not list it yet) and the icon shows changing

  Scenario: menubar-S21 docker's machine and the Context submenu
    Given docker commands go to default
    Then default's row carries `>_`
    And "Context ▸" lists the running machines with default checked; choosing work makes docker commands use work
    And when docker commands go to another Docker app, the submenu ends with a checked "Another Docker app"

  Scenario: menubar-S22 The header says what Colima is doing
    Then the menu starts with "Colima running", "Colima stopped" or "Colima not installed"

  Scenario: menubar-S23 Help submenu (parity B1, OrbStack's Help ▸)
    Then after Open Colima Desk a "Help" submenu (id `menubar-help`) lists the app's Help menu items (shell-S46), and each does what it does there
```
Ids: `menubar-header`, `menubar-creating`, `menubar-create-default`, `menubar-context`, `menubar-context-<machine>` (`menubar-context-other`),
`menubar-docker-<machine>` (the drawn menu's `>_`).
