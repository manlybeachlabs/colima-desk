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

## First run in the Rust app (Mac and Linux, owner round R05, decision D-057)

First run never asks which engine to use: it opens on the engine that runs, and the person switches later with the connection switcher.
Only when nothing runs does it show a page, whose one green action does the useful thing. On the Mac the page is the Swift app's three steps
(settings-S17, S18, S19 words); on Linux it is the engines list. The Rust app never starts or installs an engine without a press; it installs
Colima only through the Install Colima page (`spec-install-colima.md`, owner decision 6). Page id `first_run`, root `page.first_run`,
controls `first-run.<control>`; a control on a row is `first-run.<control>-<row key>`. Ids `settings-S50` to `settings-S58` were the
picker of the first Linux build; they are rewritten here, and `settings-S60` to `settings-S65` are new. Cases: `docs/test-cases-settings.md`
(the S rows) and `docs/test-cases-first-run-fr1.md` (CASE-FR1).

```gherkin
Feature: First run opens on what runs

  Scenario: settings-S50 An engine that runs opens the app at once
    Given a user who has not finished first run (the saved setting first_run_done is off)
    And at least one engine on this computer runs
    When the app opens
    Then the Containers page opens on that engine with no question, and first run is saved as done
    And when several run, the order is: a running Colima machine (default before the others), then the engine of the current Docker
      context, then the first running engine in the list
    And the connection switcher names the engine ("This Mac · kiri", "This computer · Colima · default")

  Scenario: settings-S51 Engines are named by what they are
    Then an engine is named from its Docker context and socket: OrbStack (~/.orbstack), Docker Desktop (desktop-linux, ~/.docker/run),
      Rancher Desktop (~/.rd), Podman (a podman socket), Colima · <machine>, or else the Docker context's own name ("kiri", "arcbox")
    And /var/run/docker.sock says where it points when it is a link ("System Docker socket · OrbStack") or "System Docker socket"
    And a row shows the name, the socket and the state in words: "Running · <version>", "Starting", "Not running"
    And the toolbar's engine picker lists each engine once with the same names and a state word: a machine "Running" / "Stopped" /
      "Starting", any other engine "Running" / "Starting" / "Not running" (the socket does not answer or is missing), never "Not Colima"
    And a Docker context whose endpoint is a Colima machine's socket (<COLIMA_HOME>/<name>/docker.sock), or the machine's own context
      (colima, colima-<name>), is that machine: one row, the machine's, while the machine is listed
    And the system socket is listed only when it is there; a named context whose socket is missing reads "Not running"
    And "Not Colima" stays only where it means docker commands go elsewhere (the chip, Settings > Docker, the popover) and those name the
      engine ("docker commands in Terminal go to kiri, not Colima")

  Scenario: settings-S52 Every engine row is its own
    Given four Docker engines on one computer (the system socket, arcbox, kiri, orbstack)
    Then they are four rows, each keyed by its own target, each control with its own element id
    And a press on a row acts on that row's engine, never on another of the same kind

  Scenario: settings-S53 An engine that is not running is never started
    Given an engine that is not Colima and does not run
    Then its row has no green button: "Not running" and the hint "Open <name>, then Check Again"
    And nothing is started or installed unless the person presses Start, Create or Install

  Scenario: settings-S54 A remote host is one press away
    When the person presses Add a Remote Host…
    Then the Connections page opens on its Add connection sheet

  Scenario: settings-S55 No engine and no Colima
    Given no engine is found and Colima is not installed
    Then the main action is Install with Homebrew on the Mac (settings-S40) or Install… on Linux (the Install Colima page)
    And Add a Remote Host…, Check Again and Skip for Now still show

  Scenario: settings-S56 Check Again reads again
    When the person presses Check Again
    Then the page reads the engines again; when one now runs, S50 applies and the app opens on it

  Scenario: settings-S57 Skip for Now lands on a sensible target
    When the person presses Skip for Now
    Then first run is saved as done and the app shows its pages
    And it opens on the Colima default machine when Colima has machines (its page shows the machine's stopped notice with Start),
      else on the first engine in the S50 order
    And a target that does not run and is not a Colima machine says "<name> is not running. Open <name>, then Try Again.";
      the words "Start the machine" are only for Colima machines

  Scenario: settings-S58 The engines cannot be read
    Given the engines cannot be read
    Then an error screen says so in plain words with Try Again, and Try Again reads them again

  Scenario: settings-S60 Nothing runs: one main action
    Given no engine runs
    Then the page shows one green action, by state: Start default (Colima installed, default stopped), Create Default Machine (Colima,
      no machine), Install with Homebrew / Install… (no Colima), or Check Again (only other engines are installed)
    And on the Mac the page is the three steps "Colima is installed", "A machine for Docker" (with Customize…), "docker commands in Terminal"
      with the Swift app's words, and "Other engines on this Mac" below with the S51 names and S53 hints
    And Start default and Create Default Machine open the app on the machine when it runs

  Scenario: settings-S61 Every button changes the page or shows a message
    Then each control of the first-run page (Start, Create, Customize…, Install, Use Colima, Check Again, Add a Remote Host…, Skip for Now)
      either changes the page or shows a message the person can read; a failure says why and the button comes back
    And Skip for Now is never a dead press: while the app is opening on an engine, or after an earlier press, it still saves and opens Containers;
      and the page is not built again (back to "Looking at this computer…") when the targets load or the target changes, so a press is never lost

  Scenario: settings-S62 No two elements on one screen share an element id
    Then on every screen of the app each element id is unique (rows add their key), and a check over the drawn screen fails on a repeat

  Scenario: settings-S63 The switcher while nothing runs
    Given nothing runs and the person skipped first run
    Then the connection switcher names the chosen target and its state ("Colima · default · Stopped"), or "Nothing running"; never "Docker"
      when no Docker answers

  Scenario: settings-S64 Past first run
    Given first run is done
    Then the app opens on the saved target, and first run never shows again on its own

  Scenario: settings-S65 The owner's computer (R05)
    Given a Mac with /var/run/docker.sock (not running), arcbox (not running), kiri (running, Docker 27.5.1), orbstack (not running) and
      Colima with a stopped default
    When the app opens for the first time
    Then it opens on kiri's Containers with no question, and the switcher reads "This Mac · kiri"

  Scenario: settings-S59 The Updates row says the app version (E6)
    Then the row reads "Colima Desk <version>" with the version the app was built as (see about-S13) and no build number
```

## Platform notes (Mac): start at login and notifications (r07 H2)

The Swift app had a login item and notifications; the Rust app keeps both on the Mac (`desk_platform::mac::login`, `mac::notify`, the
plain logic in `desk_platform::apple`). Cases: `docs/test-cases-mac.md` CASE-MAC-20 to 23.

- settings-S70 Start at login on a Mac is the app's own login item (`SMAppService.mainAppService`): turning the switch on registers it,
  off unregisters it, and the switch reads the system's status (registered or waiting for approval: on; not registered: off).
- settings-S71 When the system holds the item for approval, the toast reads "Allow Colima Desk in System Settings > General > Login
  Items, then it opens at login" and the switch stays on.
- settings-S72 A refusal reads "macOS did not turn on Start at login: <the system's reason>"; a development build outside an `.app`
  says "Start at login works for Colima Desk in the Applications folder, not for a development build" and registers nothing.
- settings-S73 Notifications from the `.app` go through `UNUserNotificationCenter`: the first one asks the person (Alert and Sound),
  a refusal reads "Notifications are off for Colima Desk in System Settings > Notifications". A program outside a bundle shows them with
  `osascript`'s `display notification`, the words passed as arguments. On the Mac a notification has no button yet (a click opens
  nothing); Linux keeps its button (linux-S09).

## Platform notes (Linux) for the Settings window

- settings-S03 Launch at login: on Linux the client writes an autostart entry (`~/.config/autostart/colima-desk.desktop`); a refusal reverts as S04.
- settings-S03 The switch reads "Start at login" on Linux ("Launch Colima Desk at login" on a Mac).
- settings-S06 The menu bar icon is the system tray icon; the switch reads "Show the tray icon".
- settings-S08 The "Colima was not found" notice names no Homebrew on Linux and offers no command to copy: it says "Install Colima with your package manager or from github.com/abiosoft/colima/releases" (the one Linux sentence every page uses, `desk_model::install_colima_words`); the person may choose the program by hand. (Changed from keeping Homebrew, by the review finding M12.)
- settings-S01 Updates: on Linux the updater is Velopack; the group is the same. Until its client exists the page keeps its own switches.
- The Settings window is the page's content (a 150 pt pane sidebar and the pane); the shell may show it in its own window.
