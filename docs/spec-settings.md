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

  Note (job fr1-first-run, owner round 4; cases in `docs/test-cases-first-run-fr1.md`): first run never asks which engine to use.
  When any engine runs, the app opens on it at once and saves "first run done" (a running Colima machine first, `default` before the others;
  else the engine of the current Docker context; else the first running one); the connection switcher says which engine it is.
  Only when nothing runs does the page show: the Swift steps (Colima is installed, A machine for Docker, docker commands in Terminal) with one
  green main action that does the useful thing (Start default, Create Default Machine, Install with Homebrew, or Check Again when other
  engines are installed), the other engines on this computer by their real names (OrbStack, Docker Desktop, Rancher Desktop, Podman,
  Colima · name, or the Docker context's name; `/var/run/docker.sock` says what it points to or "System Docker socket") each with "Open <name>,
  then Check Again", and Add a Remote Host…, Check Again and Skip for Now, which leaves the page. Every button changes the page or shows a message.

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

## First run on Linux (the Rust app, D-040 for the Mac stays as above)

The Rust app on Linux never starts an engine. It installs Colima only through the Install Colima page (`spec-install-colima.md`), when the person presses that page's own button (owner decision 6, which reverses the old "never installs" rule); the Colima row of this page says "Not installed" and has Install… (install-S12). Its first run (page id `first_run`, root
`page.first_run`, controls `first-run.<control>`, ids `settings-S50` to `settings-S58`) finds the engines this computer already has and
asks which to use, or to add a remote host. The Mac's tools steps (settings-S17, S40 to S46) stay Mac-only: *Platform note: on Linux
the tools list is replaced by the engines list below.*

```gherkin
Feature: First run on Linux

  Scenario: settings-S50 First run finds the engines of this computer
    Given a user who has not finished first run (the saved setting first_run_done is off)
    When the app opens
    Then the page says "Looking at this computer…", then lists every local engine it found: Docker, rootless Docker, Podman and each Colima machine
    And each row shows the engine's name, its socket and its state

  Scenario: settings-S51 Each engine shows its state in words
    Then a running engine reads "Running" with its Docker version, a machine that is starting reads "Starting", and any other reads "Not running"
    And Docker, rootless Docker and Podman are told apart by their socket (/var/run/docker.sock, /run/user/<uid>/docker.sock, a podman socket)

  Scenario: settings-S52 A running engine is chosen
    When the person presses Use on a running engine
    Then first run is saved as done, the Containers page opens on that engine, and the shell shows the app

  Scenario: settings-S53 An engine that is not running is never started
    When the person presses Use on an engine that is not running
    Then nothing is installed or started, and a toast says "<name> is not running. Start it yourself, then press Check Again."

  Scenario: settings-S54 A remote host is one press away
    When the person presses Add a Remote Host…
    Then the Connections page opens on its Add connection sheet

  Scenario: settings-S55 No engine found
    Given no local engine is found
    Then the page says "No engine found" and still offers Add a Remote Host… and Check Again

  Scenario: settings-S56 Check Again reads again
    When the person presses Check Again
    Then the page reads the engines again and the list shows what changed

  Scenario: settings-S57 Skip for Now
    When the person presses Skip for Now
    Then first run is saved as done and the app shows with no engine chosen

  Scenario: settings-S58 The engines cannot be read
    Given the engines cannot be read
    Then an error screen says so in plain words with Try Again, and Try Again reads them again

  Scenario: settings-S59 The Updates row says the app version (E6)
    Then the row reads "Colima Desk <version>" with the version the app was built as (see about-S13) and no build number
```

## Platform notes (Linux) for the Settings window

- settings-S03 Launch at login: on Linux the client writes an autostart entry (`~/.config/autostart/colima-desk.desktop`); a refusal reverts as S04.
- settings-S03 The switch reads "Start at login" on Linux ("Launch Colima Desk at login" on a Mac).
- settings-S06 The menu bar icon is the system tray icon; the switch reads "Show the tray icon".
- settings-S08 The "Colima was not found" notice names no Homebrew on Linux and offers no command to copy: it says "Install Colima with your package manager or from github.com/abiosoft/colima/releases" (the one Linux sentence every page uses, `desk_model::install_colima_words`); the person may choose the program by hand. (Changed from keeping Homebrew, by the review finding M12.)
- settings-S01 Updates: on Linux the updater is Velopack; the group is the same. Until its client exists the page keeps its own switches.
- The Settings window is the page's content (a 150 pt pane sidebar and the pane); the shell may show it in its own window.
