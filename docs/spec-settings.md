# Spec: Settings and First run (SET-T1)

Settings is its own window (D-033, as in OrbStack: 650 x 640, a 150-wide pane sidebar, the window titled with the pane; the sidebar row, ⌘, and the menu bar's Settings… open it, the main window keeps its page) with four panes (General, Colima, Docker, About). First run is the screen a person sees when Colima, a machine or the Docker context is not ready. Ids `settings-S01` to `settings-S20`. Control ids are `settings-<control>` and `first-run-<control>`; page roots are `page-settings` and `page-first-run`.

```gherkin
Feature: Settings window

  Scenario: settings-S01 Settings opens on General with the saved values
    Given the app has saved settings
    When the person opens Settings
    Then the General pane shows launch at login, appearance and the menu bar icon with the saved values

  Scenario: settings-S02 Settings that cannot load say so
    Given the settings cannot be read
    When the person opens Settings
    Then an error screen says so with a Try Again button
    And Try Again loads the settings again

  Scenario: settings-S03 Launch at login is switched on
    Given launch at login is off
    When the person switches it on
    Then the app asks the system to launch it at login and the switch stays on

  Scenario: settings-S04 Launch at login that fails goes back
    Given the system refuses to change launch at login
    When the person switches it on
    Then the switch goes back to off and a toast gives the reason

  Scenario: settings-S05 Appearance is chosen
    When the person chooses Dark
    Then the choice is saved and the window draws dark at once

  Scenario: settings-S06 The menu bar icon is switched off
    When the person switches the menu bar icon off
    Then the choice is saved

  Scenario: settings-S07 The Colima pane shows where Colima is
    Given Colima is installed
    When the person opens the Colima pane
    Then the detected path is shown and marked as found automatically

  Scenario: settings-S08 Colima that is not found says so
    Given Colima is not installed
    When the person opens the Colima pane
    Then a notice says Colima was not found, with the install command to copy

  Scenario: settings-S09 A Colima path is chosen and reset
    When the person chooses another Colima path
    Then the path is saved and shown instead of the detected one
    And Use Detected Path clears it and finds Colima again

  Scenario: settings-S10 The machine shown when the app opens is chosen
    Given there are machines default and work
    When the person chooses "work" under "Machine shown when the app opens"
    Then it is saved, and "The one docker uses (recommended)" clears it (the opening rule of shell-S05: docker's machine, else default)
    And the next time the app opens, the machine picker starts on "work" while it exists

  Scenario: settings-S11 The refresh interval is changed
    When the person sets the refresh interval to 10 seconds
    Then it is saved; a value outside 1 to 60 seconds snaps into range
    And the app reads the machines again that often

  Scenario: settings-S12 The Docker pane lists where docker commands can go
    When the person opens the Docker pane
    Then it says "docker commands in Terminal go to one place at a time."
    And every Docker context is a row titled by its machine's name (`colima` → "default", `colima-work` → "work"), its socket under it,
      the current one marked "In use"; Docker's own `default` context reads "Another Docker app (not Colima)" (never a raw context name)

  Scenario: settings-S13 The Docker context is switched to a machine
    Given the current context is not the one of "work"
    When the person presses Use for that context
    Then it becomes the current context and a toast says "docker commands now go to work."

  Scenario: settings-S14 A Docker switch that fails says why
    Given the switch fails
    When the person presses Use
    Then the current context stays and a toast gives the reason

  Scenario: settings-S15 About shows the version and the licences
    When the person opens the About pane
    Then the version and build are shown
    And Licences opens the licences sheet, and Done closes it

  Scenario: settings-S16 Panes have keyboard shortcuts
    When the person presses Command-Option-1 to Command-Option-4 while Settings shows (Command-1 to Command-4 are the sidebar pages)
    Then General, Colima, Docker and About are shown in turn

  Scenario: settings-S20 Settings reads again every time it shows
    Given a machine was made or the Docker context was switched elsewhere
    When the person opens Settings again
    Then the Default machine list and the Docker contexts show the change, and the values on show stay while they load

  Scenario: settings-S22 Start the default machine when Colima Desk opens (T12, machine-ux A2)
    Given the General pane
    Then the switch "Start the default machine when Colima Desk opens" is on by default, with the help "Like Docker Desktop and OrbStack
      start their engine. Turn off to start it yourself."
    When the person turns it off
    Then it is saved and the next opening starts nothing (shell-S42)

  Scenario: settings-S23 Docker words
    Then the opening choice reads "The one docker uses (recommended)" and the Docker pane names machines (settings-S12)

Feature: First run

  Scenario: settings-S17 Colima is not installed
    Given Colima is not installed
    When the app starts for the first time
    Then the person sees the command "brew install colima" to copy and a Check Again button
    And Check Again looks again, and moves on to the next step once Colima is found

  Scenario: settings-S18 There is no machine yet
    Given Colima is installed and there is no machine
    When the person presses Create "default"
    Then the Machines page opens with the new machine sheet

  Scenario: settings-S19 The Docker context is not on Colima
    Given a machine exists and the Docker context is not the machine's
    When the person presses Switch to Colima
    Then the context is switched, and Get Started finishes first run and remembers it
```
