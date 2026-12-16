# Spec: containers list and Info tab (CTR-T1)

The Containers page of the selected machine: a list grouped by Compose project with loose containers below, search, a running/all filter, row and group actions, a right-click menu, keyboard use, and a detail column with the tab bar (Info, Stats, Logs, Terminal, Files) and the Info tab. Ids `containers-list-S01` to `S19`; the test cases are in `docs/test-cases-containers-list.md`.

Accessibility ids: page root `page-containers`; controls `containers-<control>` (see the table at the end).

```gherkin
Feature: Containers list

  Scenario: containers-list-S01 The page loads the containers of the selected machine
    Given the selected machine "default" is running with 20 containers
    When the person opens the Containers page
    Then a loading line shows until the list arrives
    And the title row reads "Containers" with the subtitle "14 running"

  Scenario: containers-list-S02 Containers are grouped by Compose project, loose ones below
    Given containers of the projects "blog", "metrics" and "shop" and 6 without a project
    Then each project shows as a group row with the project icon, its name and "N of M running"
    And the group's containers show under it, and the 6 loose containers show below every group

  Scenario: containers-list-S03 A group folds and unfolds
    Given the group "shop" is open
    When the person presses the group's arrow
    Then the group's containers are hidden and the arrow points right
    And pressing it again shows them

  Scenario: containers-list-S04 Each row shows the container
    Then a row shows an image icon, the container name, the image and tag, and a state dot (green running, grey stopped, orange paused or unhealthy)
    And a row is 48 pt high with a 28 pt icon, the selected row has a grey fill (no accent), and Open Port, Start or Stop and Delete show on every row
    And inside a Compose group the row shows the service name (with the replica number when a service has several), the full name in the help tag
    And a long name is cut at the end and never pushes the actions out

  Scenario: containers-list-S05 Search narrows the list by name, image or project
    When the person types "nginx" in the search field
    Then only containers whose name, image or project contain "nginx" show, inside their groups
    And when nothing matches, a line says no container matches

  Scenario: containers-list-S06 The filter shows running containers or all
    Given the filter is "All"
    When the person picks "Running" in the filter menu
    Then stopped, created and exited containers are hidden and groups with none running are hidden

  Scenario: containers-list-S07 Selecting a row shows its detail
    When the person presses the row "shop-web-1"
    Then the row is selected and the detail column shows the tab bar with Info chosen and the container's details

  Scenario: containers-list-S08 Up and down arrows move the selection
    Given "shop-web-1" is selected
    When the person presses the down arrow
    Then the next visible row is selected, and the up arrow goes back; it stops at the first and last row

  Scenario: containers-list-S09 Stop and start a container from its row
    Given "shop-web-1" is running
    When the person presses its Stop button (shown on hover and on the selected row)
    Then the row shows it is busy, then shows it stopped, and the subtitle counts one fewer running
    And Start on a stopped row starts it again

  Scenario: containers-list-S10 Open the published port
    Given "shop-web-1" publishes port 8080
    When the person presses its link button or "Open Port" in the right-click menu
    Then http://localhost:8080 opens in the browser
    And a container without a published port has no link button and the menu item is dimmed

  Scenario: containers-list-S11 Delete a container after a confirm
    When the person presses Delete on a row, the menu item, or Command-Delete on the selected row
    Then a confirm asks "Delete shop-web-1?" with a red Delete button
    And Delete removes it (a running one is removed with force) and the selection moves to the next row
    And Cancel keeps it

  Scenario: containers-list-S12 The right-click menu
    When the person right-clicks a row
    Then the menu offers Start, Stop, Restart, Open Port, Copy ID and Delete
    And Start is dimmed on a running container and Stop on a stopped one
    And Copy ID puts the full id on the pasteboard and a toast says "Copied"

  Scenario: containers-list-S13 Start, stop or delete a whole group
    When the person uses the group row's Start, Stop or Delete (hover, or right-click)
    Then the action runs on every container of the group; Delete asks first, naming the group and its count

  Scenario: containers-list-S14 Command-F puts the cursor in the search field
    When the person presses Command-F
    Then the search field takes the focus

  Scenario: containers-list-S15 Empty, stopped machine and error states
    Given a machine with no containers
    Then the page says "No containers" with a sentence on how to run one
    Given the machine is stopped or no machine is selected
    Then the page says so instead of a list
    Given loading fails
    Then an error screen shows the message with Try Again, which loads again

  Scenario: containers-list-S16 A failing action keeps the row and says why
    When stopping a container fails
    Then the row is no longer busy and a toast shows the error message

Feature: Detail column and Info tab

  Scenario: containers-list-S17 The tab bar switches the detail tabs
    Given a container is selected
    Then the tab bar shows Info, Stats, Logs, Terminal and Files with Info chosen
    When the person picks another tab, that tab's view shows; a group shows Info only

  Scenario: containers-list-S18 The Info tab of a container
    Given "shop-db-1" is selected
    Then Info shows image, status, health, restarts, created, ports, mounts, networks, labels and command
    And each value that can be copied has a copy button

  Scenario: containers-list-S19 The Info tab of a group
    Given the group "shop" is selected
    Then Info shows its members with state dots and the Compose working folder
    And "Show in Finder" opens that folder, and pressing a member selects it

  Scenario: containers-list-S21 Choosing another container on the Stats, Logs or Files tab
    Given a container is selected and the Logs tab is open
    When the person chooses another container
    Then the tab stays, the old container's log stream stops, and the tab starts for the new container (Stats and Files too)

  Scenario: containers-list-S22 The list follows changes made outside the app
    Given the page shows
    When a container starts, stops or is removed outside the app (docker run, compose up, an exit)
    Then the list reloads by itself after a short quiet moment (a burst of events reloads once)
    And when the page is hidden the app stops following

  Scenario: containers-list-S23 Logs menu items
    Given the Logs tab is open
    Then Find, Next, Previous, Save and Clear in the menu act on the log, and on any other tab they are off (the menu items too)

  Scenario: containers-list-S24 The Terminal tab
    Given a running container
    Then the Terminal tab opens a shell (sh) in it
    And a container that is not running shows "Start the container first" with Try Again, which reloads the list; the shell opens by itself once the container runs

  Scenario: containers-list-S25 Shortcuts
    Then no Containers menu item uses a chord macOS owns (Option-Command-D is Show/Hide Dock) or one another item already has
    And Toggle Sidebar keeps Option-Command-S; Download File is Shift-Command-D
    And a test checks that on every page every command with a key gets it

  Scenario: containers-list-S29 A paused container
    Given a paused container
    Then its row's state slot shows Resume (no Start, which the engine refuses; Stop is in the menus), and its menu has Stop, Restart, Kill and Resume
    And the Container menu has Pause (a running container) and Resume (a paused one)

  Scenario: containers-list-S31 No machine, and why
    Given no machine is chosen because Colima is not installed, or `colima list` fails
    Then the page says the backend's message and next step (what the internal `cdesk containers ls` prints) with Try Again, not "No machine"
    And with Colima answering and no machine, "No machine. Choose a machine in the title row" shows

  Scenario: containers-list-S30 A failed action
    When an action fails
    Then the toast says what failed and what to do next, the backend's words (the same the internal `cdesk` prints)
  Scenario: containers-list-S32 A machine that is still stopping says Stopping
    Given the list fails because the machine is not running, and Colima says the machine is stopping
    Then the page says "Stopping…" with Open Machines, not "Machine is stopped", and says "Machine is stopped" once Colima says stopped

  Scenario: containers-list-S33 Rows on the reference numbers (ux A4)
    Then every row is 48 pt and rows touch; the disclosure arrow sits 11 to 26 pt from the list's edge, a project's 28 pt icon starts at 29 pt
      and its name at 65 pt (machine-ux round 2, measured against the reference's accessibility tree)
    And a member's icon sits 13 pt right of its project's, a loose container's at the project icon column
    And a project shows a coloured stack (colour from its name), a container a coloured tile (colour from its image) with the state dot on the tile
    And names are 15 pt regular, the line under them 13 pt secondary: the image, or "Paused · <image>" / "Unhealthy · <image>"
    And a project row ends with "<running>/<all>" (for example "3/4")
    And the action slots are fixed, 24 pt apart, centred 324, 300 and 276 pt from the list's left edge (the last ends 16 pt from its right edge): Delete, then the state button
      (Stop or Start on a project, Stop, Start or Resume on a container), then Link on a container with a published port; buttons are grey

  Scenario: containers-list-S34 Members in order, folds kept
    Then a project's members are sorted by service, then replica number
    And folding a project whose member is selected selects the project
    And the folded projects are kept per machine across launches; the list draws only the rows on screen (lazy)

  Scenario: containers-list-S35 A project's logs
    When a project is selected
    Then the detail has Info and Logs; Logs shows every member's lines in time order, each prefixed "<service> |" in the service's colour
    And a service menu shows one service's lines; the project's right-click menu has Logs, which opens that tab
    And a detail with one tab shows no tab bar

  Scenario: containers-list-S36 The container right-click menu
    Then it lists, in order: Stop or Start, Restart, Kill, Pause or Resume, Delete… | Logs, Terminal, Files, Open in Browser (with a published port)
      | Ports ▸ ("8080 → 80"), Mounts ▸ | Copy ID, Copy Name, Copy Image, Copy… ▸ (Inspect JSON, docker run Command)
    And the project menu lists Start All, Stop All, Restart All | Logs | Delete Project…

  Scenario: containers-list-S37 A container removed under you, whose containers
    When the selected container disappears from the list
    Then the detail says "<name> was removed." in place, with no toast
    And the page subtitle names the machine: "default · 14 running"

  Scenario: containers-list-S38 Whose containers: the empty page
    Given the picked machine has no containers
    When docker commands in Terminal go to it (or that is not known)
    Then the page says "No containers on default" · "Run one with docker run or docker compose up in Terminal and it shows up here."
    When docker commands go to another place (for example default while work is picked)
    Then it says "No containers on work" · "docker commands in Terminal go to default, so docker run won't show up here." with [Use work for docker]
    And Use work for docker switches the Docker context to work and says "docker commands now go to work."

  Scenario: containers-list-S39 Engine off in place
    Given the shell's engine state says the picked machine is stopped, starting, failed, missing, or Colima is not installed
    Then the page shows the one engine-off state (EngineOffView) centred in the page: Start <machine> starts it in place,
      Create Default Machine creates it, Customize… opens the New Machine sheet with the name default, Show work switches the page

  Scenario: containers-list-S40 New Container entry points
    Then the title row has a + (New Container), File > New Container… is ⌘N while the page shows, and the empty states offer New Container
    And each opens the New Container sheet on the picked machine (an image's Run… passes its reference)
    When the sheet finishes
    Then the new row is selected, the toast says "Created web" or "Started web", and Create & Start opens its Logs tab

  Scenario: containers-list-S41 Docker coming up after a start (T12)
    Given the picked machine was starting (Start in place, start on open) and Colima now says it runs
    And Docker does not answer yet (the list says "not running" or Docker is unreachable)
    Then the page keeps the starting state ("Starting default…", "Starting Docker… 0:09" with the start's time going on), never a blank page
    And it asks for the list every second; the list replaces the starting state when it comes
    When Colima says the machine is stopped instead
    Then the stopped state shows at once (the starting memory ends)

  Scenario: containers-list-S42 Compose project colours and icon frames (T3)
    Then each Compose project's stack is drawn in a colour from its name out of seven far-apart hues (blog, metrics and shop differ;
      manly-commerce purple and manly-discounts teal as the reference), with hierarchical layers
    And every row icon has its own accessibility element `<row id>-icon` (its frame can be measured), the row actions sit where the
      reference's do (centres 276, 300 and 324 from the list's left edge)

  Scenario: containers-list-S43 Sort & Filter (parity C8)
    Then the Sort & Filter menu (`containers-filter`) has Sort By Name (default), Status (running, paused, then the rest) and Created
      (newest first; a project by its newest member), and Show All, Running and Stopped (not running: paused, exited, created)
    And the order applies to projects, members and loose containers, and the arrow keys follow it

  Scenario: containers-list-S44 Several rows selected (parity C13)
    When the person chooses Edit > Select All Containers (⌘A while the search is not being typed in) or ⌘-clicks rows
    Then every chosen row draws selected and the detail says "3 projects and 20 containers selected"
    When the person chooses Edit > Delete Container… (⌘⌫)
    Then one question asks for all of them ("Delete 3 projects and 6 containers?"); Delete removes each project in one call and the
      other containers one by one, and one toast counts them
    When the person chooses Edit > Delete Container Immediately (⌥⌘⌫)
    Then the selected rows go with no question
    And a plain click selects one row again

  Scenario: containers-list-S45 Folds in the app's settings suite (EV-05)
    Then the folded projects of a machine are kept in the app's settings suite (the private suite of a private run,
      `DESK_SETTINGS_SUITE`), never in the app's standard defaults domain

  Scenario: containers-list-S46 The app's own helper containers stay out
    Given a volume's Files tab, volume import or an image's Terminal or Files tab has a helper container (label cx.castle.colima-desk.helper)
    Then the Containers list, its "N running" count, the Compose groups and the menu bar never show it (the backend's list leaves it
      out, and the page leaves out any it is given)
```

  Scenario: containers-list-S47 Migrate from Docker Desktop in the empty state (D-042, parity C17)
    Given the machine runs with no containers and Docker Desktop is on this Mac (its desktop-linux context, running or not)
    Then the empty state shows "Migrate from Docker Desktop…" under New Container
    When the person presses it
    Then the main window shows the Migrate from Docker Desktop sheet, the same as File > Migrate from Docker Desktop…
    And without Docker Desktop there is no link

  Scenario: containers-list-S48 The inactive ones folded at the end (owner's last notes, T2)
    Then the active rows come first: projects with a running (or paused) container, then running and paused loose containers
    And everything inactive sits under one header at the end, "Stopped" with its count (the rows it holds: a project counts once):
      containers that are stopped, exited or created, projects with nothing running (the project row, folded itself until opened), and
      Kubernetes' own containers (`k8s_<container>_<pod>_…`, `k8s_POD_…`, or the label io.kubernetes.pod.name: they belong to Pods), running
      or not, after the person's own
    And the header is folded at first; one press on it (the disclosure arrow, as a project row's) shows the rows, another folds them; a
      selection inside a folded header goes; the arrow keys and Select All take only the rows on show
    And the choice is kept per page in the app's settings suite (EV-05) and read again on the next launch
    And a search shows its matches inside the fold (the fold opens while the search has words; the header's press does nothing then), and
      the Stopped filter shows them too; the person's choice is untouched
    And a page with nothing running says "No container is running." above the header
    And the sort orders each part (active, then inactive) by itself

```gherkin
Feature: Containers list in the Rust app (v0.3 demo, Linux first)

  Scenario: containers-list-S49 Several rows with Shift and Ctrl (CTR-001)
    Given the list shows rows in their order
    When the person clicks a row, Shift-clicks another, then Ctrl-clicks a third
    Then Shift selects every row between them, Ctrl adds or removes one row, a plain click selects one row again
    And the detail says "N containers selected" when several are chosen, and the row actions of the toolbar act on all of them
    And Platform note: Ctrl on Linux and Windows, Command on macOS (the Swift page uses Command-click)

  Scenario: containers-list-S50 Actions from the row, the menu and the keyboard (CTR-002)
    When the person presses a row's Stop, Start, Restart, Pause, Kill or Remove, or chooses it in the right-click menu, or types its key on the selected rows
    Then the action runs on every selected container (a Compose project on all its members), the rows are busy until the answer, the list reloads and a toast says what happened
    And keys: S start or stop, R restart, P pause or resume, K kill, Delete remove (asks first), Ctrl-A select all, Ctrl-F search
    And Platform note: the Swift page uses Command-Delete for Remove; Linux has no Command key, so Delete alone asks and Shift-Delete removes with no question

  Scenario: containers-list-S51 The confirmation names the host (CTR-002)
    Given the target is an SSH host "prod-1"
    When the person asks to remove 3 containers
    Then the question reads "Delete 3 containers on prod-1?" and a local target's reads "Delete 3 containers?"; one container is named: "Delete shop-web-1 on prod-1?"
    And under it a sentence says what happens, as the Swift app does ("The container is running. It is stopped and deleted; its volumes stay. This can't be undone.")
    And Cancel and Delete stand side by side, Delete in red; Cancel keeps everything

  Scenario: containers-list-S52 Open in browser uses the target's host (CTR-003)
    Given "shop-web-1" publishes port 8080 on the target
    When the person presses Open in browser
    Then http://localhost:8080 opens for a local target, and http://prod-1:8080 for the SSH host prod-1 (the host name of the target, not localhost)

  Scenario: containers-list-S53 The detail pane and its tab bar (CTR-001, CTR-003)
    Given one container is selected
    Then the pane shows the container's name, the tab bar Info, Stats, Logs, Terminal and Files with Info chosen, and the Info tab
    And Info shows image, status, health, restarts, created, ports with Open in browser, mounts, environment, labels and command, each copyable value with a Copy button
    And the other four tabs are filled by their own modules; until then each shows a plain placeholder line

  Scenario: containers-list-S54 Unreachable and error states (CTR-001)
    Given the target answers with an error (the error world, or an SSH host that does not answer)
    Then the page shows the engine's plain message and its hint with Try Again, and no list
    And with no target chosen the page says "No target. Choose one in the toolbar."

  Scenario: containers-list-S55 A big list scrolls smoothly (CTR-001)
    Given busy-200 (200 containers)
    Then the list draws only the rows on screen, and scrolling a release build holds the frame rate of the window

  Scenario: containers-list-S56 Keys on the page never crash it (fix round)
    Given the Containers page has the focus
    When the person presses Down, Up, Tab, Escape, Ctrl-F, Ctrl-A or a letter
    Then the page answers (the selection moves, the search takes the focus) and the app keeps running
    And the search field's editor lives in the page's view and is never made inside a key handler

  Scenario: containers-list-S57 The empty state names the target (fix round)
    Given a target with no containers: a Colima machine, an SSH host, or the engine of this computer
    Then the page says "No containers on <name>" with the name the toolbar chip shows: the machine "default", the host "prod-1", or "Docker"

  Scenario: containers-list-S58 The chosen row is in view and tinted (fix round)
    Given a container far down the list is chosen (by the person, a key, or a state)
    Then the list scrolls it into view and the row is tinted; a click on a row that is already in view does not move the list

  Scenario: containers-list-S59 A row has no CPU column, so the subtitles stay whole (fix round)
    Then a row shows the tile, the name, the image (or "Unhealthy · image"), and its buttons; the figures are in the Stats tab and in Activity Monitor

  Scenario: containers-list-S60 The error and no-machine screens as the Swift app draws them (fix round)
    Given the list did not load
    Then the page shows the warning triangle on an orange tile, the message, its hint and a green Try Again
    And with no Colima machine, Customize… stands left of the green Create Default Machine

  Scenario: containers-list-S61 Image tiles use the Swift app's icons and colours (fix round)
    Then a database image shows a cylinder, a cache a bolt, a web server a globe, a language its code glyph, a metrics image a chart, a base image a terminal and the rest a box; the tile colour is the Swift app's, chosen from the image's name without registry and tag
    And the state dot is green when running, orange when unhealthy or paused, blue when restarting and red when dead

  Scenario: containers-list-S62 The no-Colima screen says how to install it with the words of the OS (fix round)
    Given Colima is not installed
    Then on a Mac the screen says "Install it with Homebrew:" with `brew install colima` in a chip that can be copied
    And on Linux it shows the package-manager sentence and no Homebrew command chip

  Scenario: containers-list-S63 The Info tab is grouped into cards like the Swift app (fix round)
    Then Info shows the groups Container (name, ID, image, status, health in words, restarts, created with its time, command), Ports, Mounts when there are any, Networks (the first row names the address), Environment and Labels, each a small title over a card with a hairline between rows, values at the right and a Copy button on those that can be copied
    And a project's Info shows the groups Project (name, how many run, the Compose folder with Show in Finder, or Show in Files off a Mac) and Containers (each member with its image and state dot, the running ones first)

  Scenario: containers-list-S64 Docker that stops answering in a running machine reads the same on every page (r07 H3)
    Given Colima says machine default runs, but Docker inside it refuses (its socket is there: connection refused or a timeout)
    Then Containers, Images, Volumes and Networks show "Docker in default is not answering", the line "default is running, but Docker
      inside it does not answer. Restart default to start Docker again.", a green "Restart default", a "Try Again", and the socket path
      with the system's reason only as the quiet line under them; no list from before stays on show
    And Overview's headline says "Docker in default is not answering" with an orange dot, shows no counts and no running list, and
      offers Restart beside Stop
    And the window's head and the picker say "Docker not answering" with an orange dot
    And Restart restarts the machine (a running machine only), shows "Starting default…", then reads the page again
    And a missing socket is a stopped machine ("default is stopped", Start default), never "not answering"

  Scenario: containers-list-S65 While Colima is first read, nothing says Colima is missing (r07 H4)
    Given `colima list` is slow at launch
    Then the Connection Manager shows the row "Looking for Colima…" (not the empty chooser) until the answer lands
    And Overview's reads run side by side: its head says "Reading default…" until Colima or Docker answers (Docker answering first
      means the machine runs), and each count shows as soon as its own read lands

  Scenario: containers-list-S66 Overview learns that Docker stopped answering while it is on show (rc1 self-test F)
    Given Overview shows machine default running, and Docker inside it then stops answering (its dockerd dies)
    Then within a few seconds Overview learns it from the same source as Containers and Volumes (Docker's events stream breaks, and
      the page reads Docker again): the headline says "Docker in default is not answering" with an orange dot, the counts, the
      running list and the migration card go, and the head offers "Try Again" and a green "Restart default" (no Stop, no Refresh)
    And a container, image or volume event while Docker answers reads the counts again (no stale count either way)
    And Restart (from Overview or any page) brings Docker back: Overview reads again, the counts and the running list return
    And Activity Monitor and the menu bar's machine line never show the numbers from before as live ones while Docker does not answer
```

## Accessibility ids

| Control | Id |
|---|---|
| Page root | `page-containers` |
| Search field | `containers-search` |
| Sort & Filter menu | `containers-filter` (value "Show All, sort by Name") |
| Row icon | `containers-row-<name>-icon`, `containers-group-<project>-icon` |
| Several selected | `containers-detail-multi` |
| Starting while Docker comes up | `containers-engine-starting` |
| Refresh | `containers-refresh` |
| Group row / its fold arrow | `containers-group-<project>` / `containers-group-<project>-toggle` |
| Group start, stop, delete | `containers-group-<project>-start`, `-stop`, `-delete` |
| Container row | `containers-row-<name>` |
| Row link, start, resume, stop, delete | `containers-row-<name>-open`, `-start`, `-resume`, `-stop`, `-delete` |
| Fold of the inactive rows (T2) | `containers-inactive-toggle` (value Open or Folded), `containers-none-active` |
| Delete confirm | `containers-delete-confirm` (buttons `-confirm`, `-cancel`) |
| Tab bar / a tab | `containers-tabs` / `containers-tab-<info,stats,logs,terminal,files>` |
| Info values | `containers-info-<field>`, copy buttons `containers-info-<field>-copy` |
| Show in Finder | `containers-info-show-in-finder` |
| Group member | `containers-info-member-<name>` |
| Empty, error, no machine | `containers-empty`, `containers-error`, `containers-no-machine`, `containers-no-colima`, `containers-machines-error` |

### Ids in the Rust app

The Rust page uses `containers.<thing>` ids (the page contract); the toolbar (`PageToolbar`) and the tab bar (`ListDetail`) are the kit's and use its `containers-<part>` ids (`containers-title`, `containers-subtitle`, `containers-refresh`, `containers-new`, `containers-tabs`, `containers-tab-<id>`). The full-page screens (no containers, no machine, machine stopped, Colima missing…) are `containers.empty`, `containers.no-machine`, `containers.machine-stopped`, `containers.engine-starting`, `containers.engine-failed`, `containers.machine-stopping`, `containers.machines-error`, `containers.no-colima`, with `containers.screen.primary`, `.secondary` and `.copy`. The "Other containers" header is `containers.other-header`: `page.containers`, `containers.search`, `containers-sort`, `containers.filter.<all|running|stopped>`, `containers-new`,
`containers.row.<name>` (and `-start`, `-stop`, `-restart`, `-pause`, `-remove`, `-open`), `containers.group.<project>` (and `-toggle`, `-start`, `-stop`, `-remove`),
`containers.inactive.toggle`, `containers.menu.<action>`, `containers.confirm` (`-confirm`, `-cancel`), `containers-tabs`, `containers-tab-<info,logs,terminal,stats,files>`,
`containers.info.<field>` (`-copy`, `containers.info.port.<n>.open`), `containers.empty`, `containers.error`, `containers.no-target`, `containers.toast`, `containers.new.*`.
