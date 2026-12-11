# Spec: the main window (SHL-T1)

The window around every page: the sidebar with its groups, the hide-sidebar toggle, the machine picker in the title row, the keyboard shortcuts to every page, the window minimum and the toast. Feature `FeatureShell` (`ShellFeature`, `ShellView`). Ids `shell-S01` to `shell-S22`, and `shell-S40` to `shell-S49`.

```gherkin
Feature: Sidebar

  Scenario: shell-S01 The sidebar shows the four groups and Settings
    When the window opens
    Then the sidebar shows Docker with Containers, Volumes, Images and Networks
    And Kubernetes with Pods and Services
    And Colima with Machines (the heading names where Docker runs, D-038)
    And General with Activity Monitor and Commands
    And About and Settings at the foot, About just above Settings (D-041)
    And every item has a line icon in the accent

  Scenario: shell-S02 Choosing a sidebar item shows its page
    Given the Containers page is on show
    When the person chooses Images in the sidebar
    Then the Images page shows and Images is the selected row

  Scenario: shell-S03 Command 1 to 9 and Command comma reach every page
    When the person presses Command 1 to Command 9
    Then Containers, Volumes, Images, Networks, Pods, Services, Machines, Activity Monitor and Commands show in that order
    And Command comma shows Settings
    And View > Hide Sidebar (Show Sidebar while folded) is Control-Command-S (⌃⌘S), as OrbStack and the macOS default (D-042 B3; flow sidebar-shortcut reads the menu item's key)

  Scenario: shell-S04 The hide-sidebar toggle folds and brings back the sidebar
    Given the sidebar is open
    When the person presses the sidebar toggle in the toolbar next to the traffic lights (or View > Hide Sidebar, ⌃⌘S, as in macOS and the reference app)
    Then the sidebar folds and the page takes the whole window
    When the person presses the same toggle again
    Then the sidebar is back
    And the open sidebar is 168 wide and shows "Activity Monitor" in full, and the window has no title text

Feature: Machine picker

  Scenario: shell-S05 The picker opens on the machine docker uses, else default (machine-ux M24)
    Given the machines default (running) and work (stopped)
    And no machine was chosen before, Settings keeps "The one docker uses (recommended)" and docker commands go to default
    When the window opens
    Then the picker shows default with a green dot
    And when docker commands go to a running work and default is stopped, the picker opens on work, not on the stopped default
    And when docker commands go to no Colima machine, the picker takes default, else the rule of shell-S06
    And the Docker context is read with the machines, before them, so the first read can use it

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
    And while start on open waits for the settings, a stopped machine stays unknown (never a stopped frame before the start)
    And a failed read is never unknown: "unavailable" with the error (Colima missing: not installed), so every page shows something
    And it follows the read, the picked machine and the operations: no machine, Colima not installed, stopped (naming another machine
      that runs), starting or creating with the current step and time, start failed with Colima's message, running

Feature: Where docker commands go (machine-ux A2, T2, T6, D-037)

  Scenario: shell-S41 The toolbar says which machine docker commands use
    Given docker commands in Terminal go to default (the Docker context `colima`)
    When the picker shows default
    Then a `>_` tag sits beside the picker (help "docker commands in Terminal use default.")
    When the person picks work
    Then right after the picker a quiet chip shows where docker points (an amber dot, `>_` and "default"; id `shell-docker-differs`):
      the two never look the same. Pressing it opens a popover with the sentence ("docker commands in Terminal use the machine default,
      not work. …", id `shell-docker-sentence`) and [Use work for docker commands] (id `shell-docker-use`); no button in the toolbar itself
    When the person presses Use work for docker commands
    Then the Docker context becomes `colima-work` (and the Kubernetes context when it exists), the amber line goes, the `>_` tag shows
    And a toast says "docker commands now go to work."
    And when docker commands go to another Docker app, the chip says ">_ Docker Desktop" (or ">_ another Docker app"), the popover the whole sentence
      and the picker's list shows a row "Docker Desktop (not Colima)" with [Use <machine>]
    And while the target is unknown nothing is said
    And the open picker is headed "Show containers of"; docker's machine carries ">_ docker"; a running machine docker does not use offers
      "Use for docker"; "New Machine…" and "Manage Machines…" close the list
    And while a create runs the picker says "work · Creating… 1:12", the time ticking, with an orange dot (when another machine is on
      show its name stays first: "default · work · Creating… 1:12")
    And the picker's dot follows the engine state of the picked machine (orange at once when a stop starts, grey when stopped)

  Scenario: shell-S42 Start the default machine when the app opens (T12, D-038)
    Given Settings "Start the default machine when Colima Desk opens" is on (the default)
    And the machine the app opens on (shell-S05) is stopped, and first run is not showing
    When the machines are first read
    Then that machine starts, and in the same step the engine state says "Starting default…" (no stopped frame)
    And a running machine, a machine already starting, or the setting off starts nothing
    And the launch flag `--start-default on|off` wins over the setting; without it a fake backend or a private run (tests, smoke flows)
      never starts a machine, and a person's run follows the setting

  Scenario: shell-S43 Launch flags for the review tools (M55)
    Given the app is started with `--appearance light|dark|system` and `--window-size WIDTHxHEIGHT`
    Then this run uses that appearance over the saved one (nothing is saved) and the main window has that size (title bar included)

  Scenario: shell-S44 Commands says where docker commands go (M13)
    Given the Commands page shows default
    When docker commands go to default
    Then "Get started" says "docker and docker compose in Terminal use default." with a green "In use" chip
    And under it the first commands, as the reference app lists them: docker help, docker compose, docker run -it -p 80:80 docker/getting-started
    And the Docker group has no "Use this machine for Docker" item
    When docker commands go to work
    Then it says "docker commands in Terminal use work, not default." with [Use default for docker], which switches

  Scenario: shell-S45 Commands starts a stopped machine in place
    Given the machine on show is stopped
    Then a banner says "default is stopped. Start it to use these commands." with [Start default], which starts it on the page
    And while it starts the banner says "Starting default…" with no button; a failed start says "default didn't start." with Try Again
    And with no machine the page shows the engine-off state with Create Default Machine and Customize…

  Scenario: shell-S46 The Help menu (parity B4)
    Then the Help menu lists Colima Desk Help, Colima Documentation, Report a Bug, Request a Feature (Colima Desk Help on ⌘?), a line, Show Logs, Copy Diagnostics
    And the project's items go to the shared `Brand.repo` (github.com/manlybeachlabs/colima-desk, D-041), tagged utm_source=colima-desk,
    utm_medium=app, utm_campaign=help, utm_content=github; a test build's Info.plist `DeskProjectURL` (Scripts/build-app.sh, `DESK_PROJECT_URL`)
    still overrides the repo; the items are never hidden
    And the links open in the browser: the project's home, github.com/abiosoft/colima, a new issue labelled bug or enhancement
    And Show Logs shows the app's log folder (~/Library/Logs/Colima Desk of the run's home, made when missing) in Finder; on the live backend
    every finished Colima operation is written there once (operations.log: time, kind, machine, result, Colima's lines)
    And Copy Diagnostics copies the versions of the app, macOS, Colima and each running machine's Docker, the machines' shape and where
    docker commands go, with no file path and no user name, and the toast says "Copied diagnostics: versions only, no file paths or names."

  Scenario: shell-S47 Each machine is its own engine (words)
    Given the machine picker is open with at least one machine
    Then under "Show containers of" it says "Each machine has its own containers, images, volumes and networks. Docker Desktop and OrbStack have one set for everything." (id `shell-picker-own`)
    And first run's lead ends with "Each machine has its own containers, images, volumes and networks."

  Scenario: shell-S48 Open in New Window (parity C11)
    Given a container (not a project), image, volume or machine is selected on its page
    Then the toolbar's trailing button "Open in New Window" (id `shell-open-new-window`, off with nothing selected) and File > Open Container
    (Image, Volume, Machine) in New Window ⌘I open a window titled with the item's name that shows only its detail (tabs and actions as on the page)
    And the window keeps the item's machine whatever the main window's picker shows; ⌘W closes it; opening the same item again fronts its window
    And an item removed meanwhile shows "This item is gone." (images, volumes) or the page's own removed line (containers)

  Scenario: shell-S50 The About row (D-041, T15)
    Then the sidebar's foot shows About (symbol info.circle, id `sidebar-about`) directly above Settings, the same row height and spacing
    And it has no key (its tooltip is "About"); pressing it shows the About page in the main window (docs/spec-about.md)
```

  Scenario: shell-S49 One toolbar row (OrbStack's)
    Given a list-and-detail page (Containers, Images, Volumes, Networks, Pods, Services, Machines)
    Then the window has one toolbar row: the sidebar toggle; over the list column the page's title, a subtitle that starts with the
      machine picker ("default ▾ · 12 images · 3.5 GB", the same menu, ids `shell-machine-picker*`) and the docker chip, and the list's icon
      buttons; at the detail column's start the New button; the selected item's tabs as one segmented control centred between New and the
      item's actions; the actions as icon buttons (Run… ▷, Start / Stop / Restart, the Files ⋯) then Open in New Window at the trailing end
    And the detail has no title row and no close button: Esc and a click on the list's empty space clear the selection
      (`<resource>-clear-selection` is that click for Accessibility); the whole name is the first Info row
    And the other pages (Activity Monitor, Commands, Settings) keep the picker and the chip in the shell's toolbar
    And the places match the reference at 1280 x 800: toggle 92 (its circle 96 to 134, shell-S53), title 188 (shell-S52), the list's last button ending 513, New 525 to 565,
      tabs 36 high at y 8 (`PageToolbarMetrics`)
    And when docker uses the machine shown the chip says ">_ docker" with the tooltip "docker commands use default" (EV2-04); when it goes
    elsewhere the chip is short (">_ other app", ">_ Docker Desktop", ">_ work") and is cut before the page's count, which is never cut,
    at 1280 x 800 and 1040 x 680 (EV2-03, flow shell-docker-chip-fits); About and Settings show no picker or chip (EV2-12)

  Scenario: shell-S52 The page title in line (owner review 1)
    Then on every page that draws the toolbar row (all but Settings; About too, with no subtitle and no buttons) the title starts 20 pt
      past the sidebar's edge (window x 188, OrbStack's at 1280 x 800 and 1040 x 680), never against it, and with the sidebar hidden 12 pt
      after the sidebar toggle
    And the title and its subtitle, as one block, are centred on the round toolbar buttons (1 pt), the list empty or full, light and dark
    And with the sidebar hidden the subtitle ends at least 14 pt before the list's first glass button, as the toggle's circle before the
      title (it was 6 pt at 1040 x 680; `PageToolbarMetrics.titleToButtons`, flow shell-toggle-round)

  Scenario: shell-S53 The sidebar toggle is a round button beside the window buttons (owner's last notes, T1)
    Then the sidebar toggle is a true circle (as wide as high, 1 pt) of the other round toolbar buttons' size and glass (38 pt: refresh,
      Sort & Filter, New), not the toolbar's 44 x 52 capsule
    And it starts 16 pt after the window's zoom button (OrbStack's gap: 33 px at 2x from the green button's right edge to the circle on its
      pictures at 1280 x 800 and 1040 x 680) and shares the window buttons' centre line (1 pt)
    And it stays in the same place with the sidebar hidden; the page title keeps its place (shell-S52), light and dark, 1280 x 800 and 1040 x 680

  Scenario: shell-S51 Every Docker page's engine-off state is the Machines page's (EV2-05, EV2-06, EV2-08)
    Given no machine exists
    Then Containers, Volumes, Images, Networks, Pods, Services, Activity Monitor and Commands show Create Default Machine with the Machines
    empty page's caption ("2 CPUs · 4 GB memory limit · 100 GB disk limit · Lightweight engine (Krunkit)", then "about 300 MB to download,
    1 to 5 minutes"), its engine block (the line, (i), Use Apple Virtualization instead, Install Krunkit) and, while Krunkit is chosen but
    missing, Create off with "Install Krunkit or use Apple Virtualization to create the machine."
    And the one-click create there uses the engine chosen on the page
    Given Colima (or the docker command) is not installed
    Then every Docker and Kubernetes page shows the same tool list with Install with Homebrew as Machines and Commands; when everything is
    back the machines are read again

## Window rules

- Smallest window 1040 x 680 (the content minimum is 1040 x 628: the title row takes the rest).
- The page column scrolls on its own; the sidebar scrolls when the window is short.
- Ids: sidebar rows `sidebar-<item>` (`containers`, `volumes`, `images`, `networks`, `pods`, `services`, `machines`, `monitor`, `commands`, `about`, `settings`); `shell-hide-sidebar`, `shell-show-sidebar`, `shell-machine-picker`, `shell-machine-<name>`, `shell-manage-machines`, `shell-new-machine`, `shell-retry`, `shell-machine-list` (the open picker);
  where docker commands go: `shell-machine-picker-docker` (value: the target's words; the `>_` tag or the chip's words), `shell-docker-differs`
  (the chip), `shell-docker-popover`, `shell-docker-sentence`, `shell-docker-use` (in the popover), `shell-machine-<name>-use`, `shell-docker-other`, `shell-docker-other-use`, `shell-picker-new-machine`;
  Commands: `commands-get-started`, `commands-docker-target`, `commands-docker-in-use`, `commands-docker-use`, `commands-stopped-note`,
  `commands-start`; the shell root `page-shell`. The toast is the CastleDesign `.toast` (no id).

## The Rust window (v0.3 demo): `shell-S60` to `shell-S73`

The Rust app is the same window with two additions the Swift app does not have: the **Connections** group in the sidebar and the **target chip** in the toolbar, which replaces the machine picker (`shell-S05` to `S12`, `S41`). Targets are Colima machines, SSH hosts and Kubernetes clusters (`docs/spec-targets.md`). State: `crates/desk_state/src/shell.rs`; views: `crates/desk_ui/src/shell/`. Cases: `docs/test-cases-shell.md` (`CASE-SHELL-60` to `68`, `97`).

```gherkin
Feature: Sidebar, shortcuts and fold (Rust)

  Scenario: shell-S60 The sidebar lists the groups and one row per SSH host and cluster
    When the window opens on the remote world
    Then the sidebar shows Docker (Containers, Volumes, Images, Networks), Kubernetes (Pods, Services), Colima (Machines),
      Connections (the Connections page, then one row per SSH host and cluster) and General (Activity Monitor, Commands)
    And About sits just above Settings at the foot, the same row height
    And each connection row has a dot in its reachability colour (green answers, orange does not) and the words of why in its text
    And pressing a connection row chooses it as the target and opens Containers (an SSH host) or Pods (a cluster)
    And every row opens its page: none is dimmed, and a page the chosen target cannot show opens with a notice (shell-S71)
    And every row is a keyboard stop with the focus ring after Tab, and Enter or Space presses it

  Scenario: shell-S61 Ctrl+1 to Ctrl+9, Ctrl+0 and Ctrl+, reach the pages
    When the person presses Ctrl+1 to Ctrl+9
    Then Containers, Volumes, Images, Networks, Pods, Services, Machines, Activity Monitor and Commands show in that order (the Swift app's)
    And Ctrl+0 shows Connections (the page the Swift app does not have) and Ctrl+, shows Settings; About has no key
    And the sidebar toggle is Ctrl+B
    Note (platform): on the Mac the same chords are ⌘1 to ⌘9, ⌘0, ⌘, and ⌃⌘S (the Swift app's chord, shell-S03)
    Note (platform): the Mac's ⌃⌘S would collapse to Ctrl+S off the Mac, which is Save, so Linux and Windows use Ctrl+B
    Note (platform): no chord uses the Super key, Ctrl+Alt, Alt+Tab, Alt+F4, Ctrl+Q or Ctrl+Alt+T (a test lists every chord against that rule)
    Note: the Swift list stops at ⌘9 (Commands), so 1 to 9 keep the Swift order and the new Connections page takes the next free key, 0

  Scenario: shell-S66 The sidebar folds and comes back
    When the person presses the round toggle (or the sidebar chord)
    Then the sidebar folds, the page takes the whole window and the toggle stays at the start of the toolbar
    When the person presses it again
    Then the sidebar is back

Feature: The target chip (Rust)

  Scenario: shell-S62 The chip names the target and opens a menu
    Given a target is chosen
    Then the chip at the toolbar's end shows a dot in its reachability colour and its name (id `toolbar.target`, its text is the name)
    And a target that does not answer adds the reason in orange ("Not answering", "Login expired"); a stopped machine says "Stopped" in grey
    When the person presses the chip
    Then a menu opens under it headed "Show pages of" with the line "Each target has its own containers, images, volumes and networks."
    And it lists Machines, SSH hosts and Clusters (a group with no member is left out), each row with a dot, the name, the state in words and a check on the chosen one
    And New Machine… shows the Machines page and Manage Connections… shows the Connections page
    And Esc or a press outside closes it

  Scenario: shell-S63 Choosing a target changes what every page shows
    When the person chooses prod-1 in the menu
    Then every Docker and Kubernetes page is built again on prod-1 (`PageEnv::target`), the chip names it and the menu closes
    And a toast says "Showing prod-1"; choosing the target already chosen says nothing
    And a page the new target cannot show gives way to its start page (Pods for a cluster, Containers for a host)

  Scenario: shell-S64 The chip says so while the targets load, fail or are none
    Then while the list loads the chip says "Connecting…" with an accent dot
    And when the list fails it says "Targets unavailable" with an orange dot, and its menu shows the error's sentence and Try Again
    And with no target at all (Colima not installed, no connections) it says "No target" with a grey dot and does not open

Feature: Toolbar and toast (Rust)

  Scenario: shell-S65 --target starts on a target without a toast
    When the app starts with `--target <id>` (or `--page`, `--world`, `--appearance`, `--size`, `--state`)
    Then it opens on that page and target once the targets are loaded, and says nothing about it

  Scenario: shell-S67 A toast goes after 3 seconds and a new one replaces it

  Scenario: shell-S68 One toolbar row
    Then the toolbar is 56 high with a hairline under it: the round toggle (only while the sidebar is folded), the page title (`toolbar.title`),
      the page's actions and search slots (`toolbar.actions`, `toolbar.search`; empty until the list-detail page of job u2 fills them) and the chip
    And the smallest window is 900 x 600 (the Swift app's is 1040 x 680: a Linux window is allowed smaller)
    And every state is drawn light and dark: chip-open, sidebar-hidden, toast, unreachable, loading, targets-failed
```

```gherkin
Feature: The window's reducer and the second review's shell items (Rust)

  Scenario: shell-S69 Add a Remote Host… opens Connections on its Add connection sheet
    Given the first run shows "No engine found" or the Docker-only list
    When the person presses Add a Remote Host… (Enter on it works the same)
    Then the Connections page shows with its Add connection sheet open
    But a visit by the sidebar, Ctrl+0 or Manage Connections… shows the page with no sheet

  Scenario: shell-S70 A connection added, removed or edited reaches the sidebar and the chip menu at once
    When the Connections page adds an SSH host
    Then the sidebar has a row for it and the chip's menu lists it under SSH hosts, with no restart and no page change
    And the host's detail has a Use button that chooses it as the target and opens Containers (Pods for a cluster)
    And a removed connection that was the target gives the choice back to the first target that answers

  Scenario: shell-S71 A page the chosen target cannot show opens with a notice that says why and what to do
    Given an SSH host is the target, so it has no Colima machines and no cluster
    When the person presses the Machines, Commands, Pods or Services row, or its chord
    Then the page opens and a full-page notice takes the place of its body, in the same screen style as "Colima is not installed"
    And the target stays as it is (opening a page never switches the target)
    And Machines and Commands say "This host has no Colima" with the main button "Install Colima" and "Switch host" beside it
    And Pods and Services say "Kubernetes is not running on this host" with the main button "Switch host"
    And on a cluster the Docker pages (Containers, Images, Volumes, Networks, Activity Monitor) say "This cluster has no Docker engine" with "Switch host"
    And the toolbar shows no buttons of the page behind the notice, only its title and the target chip
    And "Install Colima" opens Colima's install page (a later change makes the same button run the install: the seam is
      `NoticeAction::InstallColima` in `desk_state::shell`) and "Switch host" opens the list of connections, where choosing a Colima
      machine brings the page itself at once
    Note: a Colima machine never gets a notice for Pods and Services: they open and say Kubernetes is off for the machine, with Turn On
      Kubernetes (the Swift app's page)
    Note: a jump from the tray or a menu opens the page the same way; a window that starts on a page and a target (`--page machines
      --target prod-1`) keeps the page
    Note: this reverses the review finding N9 (dimmed rows that do nothing) at the owner's word after his first test of the Linux app
      ("all tabs should be clickable, just have a notice"); the Swift app has no targets, so it never had dimmed rows

  Scenario: shell-S72 When the page goes the window takes the keyboard
    Given a button of the page, a sidebar row or the toggle has the keyboard
    When a chord changes the page, or Ctrl+B folds the sidebar, so that control is gone
    Then the window has the keyboard (id `shell.root`), and the next chord, Tab or Escape works
    And a chord after a chord works as often as it is pressed

  Scenario: shell-S73 One reducer
    Then the window holds `RootState` and sends every action through `root_reducer` (`desk_state::app`); the tests drive the same reducer
    And no logic of the root is written a second time in the view

  Scenario: shell-S74 The window has a title, and the desktop joins it to the launcher, the icon and the name
    When the window opens on any page
    Then its title is "<Page> — Colima Desk" ("Containers — Colima Desk", "Activity Monitor — Colima Desk"; the first run is "Colima Desk")
    And the title follows the page when the page changes
    And the window's app id is `cx.castle.colima-desk`: the X11 WM_CLASS, the Wayland app id, the name of the desktop file and its StartupWMClass and Icon
    And the menu-bar panel and a window opened by Open in New Window carry the same app id
    Note: the Swift window is "Colima Desk" on a hidden title bar, so nobody reads it there; on GNOME the title shows in the overview and
      Alt+Tab, so it names the page (the owner asked for "the page or host as GNOME does"), and the app's name ends it
    Note: the id is one constant (`desk_ui::APP_ID`); a test and `packaging/test/check-app-id.sh` (run by `Scripts/package-linux.sh`) fail when it differs from the desktop file

```
