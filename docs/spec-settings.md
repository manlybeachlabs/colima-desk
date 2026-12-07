# Spec: Settings and First run (SET-T1)

Settings is its own window (D-033, as in OrbStack: 650 x 640, a 150-wide pane sidebar, the window titled with the pane; the sidebar row, ⌘, and the menu bar's Settings… open it, the main window keeps its page) with four panes (General, Colima, Docker, About). First run is the screen a person sees when Colima, a machine or the Docker context is not ready. Ids `settings-S01` to `settings-S25` and `settings-S40` to `settings-S46` (first run's tools, D-040). Control ids are `settings-<control>` and `first-run-<control>`; page roots are `page-settings` and `page-first-run`.

```gherkin
Feature: Settings window

  Scenario: settings-S01 Settings opens on General with the saved values
    Given the app has saved settings
    When the person opens Settings
    Then the General pane shows launch at login, appearance and the menu bar icon with the saved values
    And under them the Updates group (automatic checks, automatic downloads, the version and the last check, Check for Updates…): docs/spec-updates.md, updates-S03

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

  Scenario: settings-S15 Settings has no About pane (one About, EV2-11)
    When the person opens Settings
    Then the panes are General, Colima and Docker
    And the version and Licences are on the About page (about-S09); the toolbar of Settings shows no machine picker or docker chip (EV2-12)

  Scenario: settings-S16 Panes have keyboard shortcuts
    When the person presses Command-Option-1 to Command-Option-3 while Settings shows (Command-1 to Command-3 are the sidebar pages)
    Then General, Colima and Docker are shown in turn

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

  Scenario: settings-S25 When quitting with machines running (owner, after 0.2.2)
    Given the General pane
    Then a group "Quitting" has the choice "When quitting with machines running": Ask every time (the default), Stop the machines, Keep
      them running, with the help "What Quit does when machines run. Ask every time shows the question."
    And it shows the answer saved by the quit question's "Don't ask again" (menubar-S36), and a change here is saved at once and used by the
      next Quit

Feature: First run

  Scenario: settings-S17 What Colima Desk needs (D-040, T14)
    Given Colima, the docker command or (on a Mac that can use it) Krunkit is not installed
    When the app starts for the first time
    Then first run shows "What Colima Desk needs" with the lead "Unlike Docker Desktop and OrbStack, Colima Desk uses free command-line
      tools you install once with Homebrew." and one row per tool, each with one plain line on why it is needed:
      Colima "Runs the Linux machines that hold your containers." (without it there is no machine at all),
      Docker command "The docker command Colima uses, and the one you type in Terminal." (Colima's docker runtime refuses to start without it),
      Krunkit · Optional "The lightweight engine: memory goes back to your Mac." (only on Apple silicon with macOS 14 or later and, once
      Colima is there, Lima's krunkit driver: engine-S01)
    And an installed tool reads "Installed" with its version and path, quiet; a missing one "Not installed"
    And nothing is installed until the person presses Install with Homebrew
    And Check Again looks again, and moves on to the machine step once Colima and docker are found (Krunkit installed or skipped)

  Scenario: settings-S40 Install with Homebrew
    Given something is missing and Homebrew's brew is found
    When the person presses Install with Homebrew
    Then brew runs once per missing formula ("brew install colima", "brew install docker", "brew install krunkit"), in that order, never for an
      installed tool and never as upgrade, reinstall or uninstall (HOMEBREW_NO_INSTALL_UPGRADE)
    And each row says Waiting, Installing… (with Homebrew's last line under it), Installed or Failed; Show Output opens the full log (selectable)
    And Cancel ends the running brew by its own process; the tool reads Not installed again
    And when every run ends the app looks again and, with Colima and docker there, goes straight on to Create Default Machine

  Scenario: settings-S41 Krunkit already the only one missing
    Given Colima and docker are installed and Krunkit is missing on a Mac that can use it
    Then the list shows Krunkit as optional with Install with Homebrew (the one install surface: the machine step's engine line no longer installs)
    And the (i) says what Krunkit gives and costs (engine-S03), "Use Apple Virtualization instead" is one click

  Scenario: settings-S42 No Homebrew
    Given brew is not found
    Then one line says "Homebrew isn't installed. Install it first, then the tools, in Terminal:"
    And Homebrew's own install command (as brew.sh shows it) and "brew install <the missing tools>" are shown, selectable, each with Copy
    And Check Again; there is no Install button: the app never downloads or runs a script itself

  Scenario: settings-S43 A tool fails to install
    When brew fails for one formula
    Then its row reads Failed with "Couldn't install <tool>: brew install <formula> failed (<Homebrew's last line>)."
    And the other tools keep their state, and Try Again retries only what is still missing

  Scenario: settings-S44 Krunkit skipped
    When the person presses "Use Apple Virtualization instead" on the Krunkit row
    Then Krunkit is dropped from the install ("Skipped: new machines use Apple Virtualization."), the default machine's engine is Apple
      Virtualization (the same choice as the engine line), and "Use Krunkit instead" brings the row back

  Scenario: settings-S45 A Mac that cannot use Krunkit
    Given an Intel Mac or macOS 13
    Then the list has only Colima and the docker command

  Scenario: settings-S46 Past first run
    Given first run is done and Colima disappears
    Then the Machines and Commands pages keep their "Colima is not installed" screen with the command and Check Again

  Scenario: settings-S18 There is no machine yet
    Given Colima is installed and there is no machine
    When the person presses Create "default"
    Then the Machines page opens with the new machine sheet

  Scenario: settings-S19 The Docker context is not on Colima
    Given a machine exists and the Docker context is not the machine's
    When the person presses Switch to Colima
    Then the context is switched, and Get Started finishes first run and remembers it
```
