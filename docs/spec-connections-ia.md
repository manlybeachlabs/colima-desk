# Spec: connections, one window each, and the Connection Manager (IA-T1, v0.3 round R06)

The app is built around **connections**. A connection is one place you manage containers or Kubernetes, and the way the app reaches it.
You open a connection, and it opens in a window of its own. That window never turns into another connection. The **Connection Manager**
is the way in: it says what the app is for, offers the three ways to use it, and lists the saved connections.

This replaces the connection switcher at the top of the sidebar (`docs/spec-shell.md` shell-S75 to S82) and the "This computer"
connection that held every local engine. Ids `ia-S01` to `ia-S40`; cases `docs/test-cases-connections-ia.md` (`CASE-IA-01` on).
Owner decisions (round R06, 2026-12-14): Colima machines live inside one connection; exactly one window per connection; a kubeconfig
cluster is its own connection, under Remote. Design and research: `docs/backlog/v0.3/_work/r06-ia-proposal.html` (ops repo).

State: `crates/desk_state/src/shell.rs` (the window), `crates/desk_state/src/manager.rs` (the manager). Views:
`crates/desk_ui/src/shell/`, `crates/desk_ui/src/manager/`. Windows: `apps/colima_desk/src/app.rs`.

## Words

| Word | What it is | Examples |
|---|---|---|
| Connection | A place you manage, and how the app reaches it. It has a state. One window each. | Colima on this computer · Docker Desktop · nas (SSH) · prod-eks (kubeconfig) |
| Machine | A Colima virtual machine. It belongs to a connection. Picked inside the window. | default, work |
| Engine | What runs the containers: Docker, or Kubernetes (k3s) inside a machine. | Docker 27 · k3s |

## The kinds of connection

- ia-S01. **Colima on this computer** is one connection. It holds every Colima machine of this computer, from none to many. A machine is
  never a connection of its own. The Kubernetes (k3s) of a machine belongs to this connection too, never a cluster connection of its own.
  The Docker context `colima` or `colima-<name>` of a machine is that machine, never a second engine.
- ia-S02. **A local engine** is any other Docker engine on this computer: Docker Desktop, OrbStack, Podman, rootless Docker, any Docker
  context with a unix socket. Each is a connection of its own, kind "local" (a cube icon). It has no machines.
- ia-S03. **A remote host** is an SSH, TLS or TCP Docker host. Each is a connection of its own, as before.
- ia-S04. **A cluster** from a kubeconfig is a connection of its own, grouped under Remote. It has no machines.
- ia-S05. The connection of a target follows from the target alone: a Colima machine, its k3s context and its Docker context are
  "Colima on this computer"; anything else is its own connection.

## One window per connection

- ia-S06. A window shows exactly one connection, set when the window opens. No action in the window changes it: not a machine pick,
  not a page jump, not a key, not a list that loads again, not a connection that stops answering.
- ia-S07. Opening a connection that has a window already brings that window to the front. It never opens a second one.
- ia-S08. The window's title is "<connection> — <page>", for example "Colima on this computer — Containers" or "prod-1 — Images". The
  first run page is just "<connection>". The connection part never changes in a window.
- ia-S09. The top of the sidebar names the connection: its kind icon with the state dot, the name in semibold, and a second line with its
  state in words (id `shell.connection`). It is not a button and opens no list. While the sidebar is folded the same head, smaller, sits
  after the round toggle.
- ia-S10. "Switch Host…" on a page notice, Ctrl+Shift+O (⌘⇧O) and Ctrl+Shift+K (⇧⌘K) open the Connection Manager. Ctrl+Shift+1 to 9
  no longer choose a connection.
- ia-S11. A connection that is removed while its window is open: the window stays on it, its pages say it is gone, and a toast says
  "<name> was removed from your connections." It never switches to another connection by itself.

## The machine picker

- ia-S12. In the Colima window the page subtitle reads "Colima on this computer › default ⌄ · 6 containers": the connection, then the
  machine picker (id `toolbar.engine`, its text is the machine's name, and the state in words when it is not running), then the page's own
  count.
- ia-S13. The picker lists only the Colima machines of this computer, with their state, a check on the chosen one, and "Use for docker commands"
  on a running machine that docker does not use. Then New Machine… and Manage Machines…. It never lists Docker Desktop, OrbStack,
  Podman, a host or a cluster.
- ia-S14. Picking a machine changes only what the pages show. The connection, the sidebar head and the connection part of the title stay
  the same. The toast says "Showing work".
- ia-S15. A window of a local engine, a host or a cluster has no picker: its subtitle is the connection's name and the page's count.
- ia-S16. The Colima window opens on the machine `default` when it runs, else the first machine that runs, else `default`, else the
  first machine. A machine chosen before stays chosen when the list loads again.
- ia-S17. A Colima window with no machine (Colima not installed, or no machine yet) still opens. Its pages say why, as before
  ("Colima is not installed", "No Colima machine yet").

## The sidebar fits the connection

- ia-S18. The sidebar shows only the rows that fit the connection. A row that does not fit is not drawn, rather than drawn with a notice.
- ia-S19. Colima on this computer: Containers, Volumes, Images, Networks; Pods and Services only when the chosen machine runs
  Kubernetes; Machines; Activity Monitor and Commands.
- ia-S20. A local engine: Containers, Volumes, Images, Networks; Activity Monitor and Commands (the Docker commands for its socket).
- ia-S21. A remote Docker host: Containers, Volumes, Images, Networks and Activity Monitor.
- ia-S22. A cluster: Pods and Services.
- ia-S23. About and Settings stay at the foot of every window. Settings is for the whole app. The Connections page has no row: managing
  connections is the Connection Manager's.
- ia-S24. A group with no row left has no title. The page on show keeps its row while it is on show (Pods after picking a machine without
  Kubernetes), and the page says why it is empty, as before.
- ia-S25. A key or a jump that names a page the connection does not have still opens it, with its notice (shell-S71).
  Note: part 2 adds an Overview page at the top of every connection; the sidebar keeps a place for it.

## The Connection Manager

- ia-S26. The Connection Manager is a window of its own, at most one (id `manager`). Its title is "Colima Desk". The left pane has the
  app's icon, "Colima Desk", one line "Containers and Kubernetes, without Docker Desktop", three large actions and, at the foot, the
  checkbox "Show this window at startup" (`manager.show-on-start`).
- ia-S27. The three actions: "Run Colima on this computer" ("Replace Docker Desktop or OrbStack", `manager.action.colima`), "Use an
  engine you already have" ("Docker Desktop, OrbStack, Podman", `manager.action.local`), "Connect to a remote host" ("SSH, TLS,
  Kubernetes cluster", `manager.action.remote`).
- ia-S28. The right pane has a search field "Search connections…" (`manager.search`) and "+ New" (`manager.new`), then the saved
  connections in two groups, "This computer" and "Remote", each by name with "Colima on this computer" first.
- ia-S29. Each row (`manager.row.<slug of the name>`, `manager.row.colima` for Colima) has the kind icon with the state dot, the name and
  a "where" line: "2 machines · default running · Docker 28.4", "~/.orbstack/run/docker.sock · 4 containers", "deploy@prod-1 over SSH ·
  Docker 29.1", "~/.kube/config · sign in needed". A cluster whose sign-in expired has a "Sign in" button
  (`manager.row.<slug>.sign-in`).
- ia-S30. Up and Down move the highlight (no wrap), Return opens the highlighted connection. A double click opens a row too, and a single
  click highlights it. Opening a connection brings its window to the front when it is open (ia-S07).
- ia-S31. The search keeps the rows whose name, address or tag contains the text, in any letter case. With no match it says "No
  connection matches"; text that reads as an address offers "Add <address> as an SSH host…".
- ia-S32. "Colima on this computer" is a saved connection as soon as Colima is installed or has a machine. A local engine is a saved
  connection only after the person adds it. The app never adds one by itself.
- ia-S33. Engines found on this computer and not added yet are listed as suggestions, "Found on this computer", each with "Add"
  (`manager.found.<slug>.add`). Add saves it as a connection; the row moves to "This computer". The choice is kept between starts.
- ia-S34. With no saved connection the right pane says "What do you want to do?" with the three actions as cards and "You can change
  this or add more at any time.", then the suggestions (ia-S33).
- ia-S35. "Run Colima on this computer" opens the Colima window: on the first-run page when Colima is not installed or has no machine,
  else on Machines. "Use an engine you already have" shows the suggestions with the keyboard on the first Add, or says "No Docker Desktop,
  OrbStack or Podman found on this computer." "Connect to a remote host" and "+ New" open the Add connection sheet on its SSH tab in the
  manager (its Kubernetes tab is one click away). Saving there lists the new connection at once.
- ia-S36. "Sign in" asks the cluster again (a kubeconfig with a sign-in plugin opens the browser then). The row says the new state.
- ia-S37. Opening the manager tests every remote connection whose answer is older than a minute, four at a time.

## Start and menus

- ia-S38. The app starts on the Connection Manager. When the person has unticked "Show this window at startup" and has
  opened a connection before, it starts on that connection's window instead. A start that names a page or a target (`--page`,
  `--target`, `--state`) opens that connection's window, as before.
- ia-S39. The menus (the Mac's menu bar; Linux has the same keys) have "Connection Manager" (⇧⌘1, Ctrl+Shift+1) and "Open
  Connection…" (⇧⌘K, Ctrl+Shift+K), both open the manager. Closing the last window leaves the app in the tray, as before.
- ia-S40. The demo's scenario switch closes every window and opens the manager on the new world.

# Part 2 (round R06): the picker in the head, Overview, migration, sign in

Ids `ia-S41` to `ia-S70`; cases continue at `CASE-IA-29`. State: `crates/desk_state/src/overview.rs` (the Overview page),
`crates/desk_state/src/sign_in.rs` (the sign-in state machine), `crates/desk_state/src/shell.rs` (the picker), `crates/desk_state/src/manager.rs`.
Views: `crates/desk_ui/src/overview/`, `crates/desk_ui/src/shell/head.rs`, `crates/desk_ui/src/shell/toolbar.rs` (the open picker),
`crates/desk_ui/src/manager/`. This part replaces ia-S12 and ia-S13 (the picker in the page subtitle, "Use for docker commands" in its rows).

## The machine picker: scope only, in the head

- ia-S41. The picker sits in the window head, right under the connection's name, so the two read as one path: "Colima on this computer"
  then "› default ⌄" (id `toolbar.engine`, its text the machine's name, and the state in words when it does not run). While the sidebar
  is folded the compact head reads "Colima on this computer › default ⌄" in one line after the toggle; the name is cut with an ellipsis
  first, the machine never overlaps the page title. The page subtitle no longer names the connection or the machine: it is the page's own
  count ("14 running").
- ia-S42. The open picker is titled "Machines" (`toolbar.engine.menu`). Its rows are the Colima machines of this connection, each with its
  dot, its state in words and a check on the machine on show. A click on a row (`toolbar.engine.<slug>`) changes what the window shows
  (toast "Showing work") and nothing else: the docker command's context stays as it was. No row names another engine (Docker Desktop,
  OrbStack, Podman, a host or a cluster), and there is no "docker goes to …" row. New Machine… and Manage Machines… stay at its foot.
- ia-S43. Which machine the `docker` command uses is a separate, quieter thing: the machine that is the Docker context has the mark
  ">_ docker CLI" in its row (`toolbar.engine.<slug>.docker`); a running machine that is not has a small "Use for docker commands" at its end
  (`toolbar.engine.use.<slug>`), which switches the context only (toast "docker commands now go to work."), never the window's machine.
  The Overview page says the same with its own button (ia-S49).
- ia-S44. A window of a local engine, a host or a cluster has no picker; its head's second line is the connection's state.

## Overview

- ia-S45. Every connection window has Overview as the first row of its sidebar (`sidebar.overview`, no group title) and opens on it. The
  window title reads "<connection> — Overview". Overview reads only what the other pages read (the clients of machines, containers,
  images, volumes, Kubernetes, connections); nothing is fetched a second way.
- ia-S46. Colima on this computer, a machine chosen: a card for the machine (`overview.machine`): "Machine default is running" (or
  stopped, starting…), its CPU, memory and disk ("2 CPU · 4 GB memory · 60 GB disk"), Docker's version, Kubernetes on or off, and Start or
  Stop (`overview.start`, `overview.stop`). Stop asks nothing (the Machines page has the other actions). While it starts or stops the
  button says "Starting…" / "Stopping…" and is off.
- ia-S47. Counts (`overview.counts`): containers "<running> of <total> running", images, volumes. Each count is a button that opens its
  page (`overview.count.containers`, `…images`, `…volumes`; a cluster's `…namespaces`, `…pods`). A running Colima machine with
  Kubernetes on also counts its pods ("10 of 12 pods running", `overview.count.pods`, opening Pods), read from the machine's own
  cluster (in the live app too); the count is left out while the machine is stopped or Kubernetes is off, or its pods cannot be read.
- ia-S48. "Running containers" (`overview.running`): up to six running containers, each with its name, image and first published port
  (`overview.running.<slug of the name>`); a click opens Containers with that container selected. "No container is running." when none.
- ia-S49. The docker command line (`overview.docker`): "docker commands use default." when the context is the machine on show; else
  "docker commands use <other>." with "Use for docker command" (`overview.use-docker`), which switches the context only (ia-S43).
- ia-S50. Colima with no machine (or not installed): Overview says why, as the other pages do, with New Machine… (opens Machines) or
  Install Colima (the first run).
- ia-S51. A local engine: its name, the socket, "Docker 28.0 · running" or "Not running" with what to do ("Open OrbStack, then press
  Refresh."), the counts and running containers as above (no machine card, no docker CLI line).
- ia-S52. A remote Docker host: the address, "Docker 29.1 · Ubuntu 24.04", the counts and running containers. Unreachable: the
  shell's notice (shell-S71) as on its other pages.
- ia-S53. A cluster: the context, the kubeconfig, "Kubernetes v1.31", the namespaces and pods counts ("3 namespaces · 12 pods, 10
  running"); Pods and Services open from the counts. When sign-in is needed: only the sign-in card (ia-S61), no cluster data.
- ia-S54. Refresh (`overview.refresh`, Ctrl+R) reads everything again. The page reads nothing while it is not on show.

## Copy from Docker Desktop or OrbStack (the migration card)

- ia-S55. On Overview of Colima on this computer, when a running machine is on show and Docker Desktop is found with something to copy, a
  card says "Copy your containers, images and volumes from Docker Desktop to Colima" with what was found: "4 images, 2 volumes and 3
  containers (790 MB). Docker Desktop keeps everything." (`overview.migrate`), with "Review and copy…" (`overview.migrate.open`) and a
  close button (`overview.migrate.dismiss`). The counts are what Docker Desktop has that the machine lacks (the plan of every kind against
  the machine's names, as the sheet skips them): an image whose tags are all on the machine, a volume or a container whose name is, is
  not counted, and the card hides when nothing is left. Each read of the page reads this again. The source is Docker Desktop (its `desktop-linux` context) or
  OrbStack (ia-S68).
- ia-S56. "Review and copy…" opens the Migrate sheet (the same as File > Migrate from Docker Desktop…, docs/spec-migrate.md).
- ia-S57. The close button hides the card and the settings keep it (`migrate_card_dismissed`): it does not come back after a restart.
- ia-S58. After the first run the window lands on Overview, so the same card is the first run's last step when Docker Desktop has data
  (not a card of the first-run page itself).
  The first run's end (Get Started, Skip for Now, an engine chosen, the app finding Colima ready) always lands on Overview, in the
  live app as in the demo, also when the window opened on the first run because the settings are fresh; when the chosen engine is
  another connection, its window opens on Overview too.
- ia-S59. The Migrate sheet lists everything before it copies (migrate-S03), compares the size with the machine's free disk and says
  "Not enough room on default: the copy needs 737.1 MB and the machine has 209.7 MB free. Free some room or copy fewer kinds." (`migrate-disk`,
  titled "Not enough disk room") with Copy off; switching kinds off can make it fit. When the machine's free space cannot be read nothing
  is said. The live app reads the room from the machine's usage (the same read-only `df` of `/var/lib/docker` over `colima ssh` the
  Machines page uses: its size less what is used); the fakes give `free_bytes` of the world's Docker Desktop. When the read fails (an
  old Colima, ssh not answering) the copy is not blocked. Images share layers, so their sizes added up overstate the room a copy
  takes: the check counts each image's own layers plus the largest shared part once (`SharedSize` from the engine's `system df`).
  Copy is off only when the room is below that least; when it is between that and the plain sum the sheet warns and Copy stays on
  ("The copy may need up to 11 GB on default, which has 4 GB free. Images that share layers take less room.", `migrate-disk-tight`).
- ia-S60. While the copy runs, a step per kind with its progress and the item under way (migrate-S05). After it, the machine's names are
  read back ("Checking what arrived…", `migrate-checking`) and the result says each item skipped with why (`migrate-skipped`, already
  there; `migrate-not-copied`), the check ("Checked: all 8 items are on default." or "Checked: 7 of 8 items are on default. Not found:
  uploads.", `migrate-checked`, also in the job row's last words) and how to go back: "To go back, run docker context use desktop-linux.
  Docker Desktop still has everything." (`migrate-go-back`). The source is never changed or deleted. A stopped copy is not checked.
  When a copy that moved something ends, Overview reads everything again (in the live app too): its counts show the new images,
  volumes and containers, and the migration card shows only what is still left, or hides when the machine has everything; it does not
  come back on a later read for items already on the machine.

- ia-S68. OrbStack is a source too: when the Docker context `orbstack` exists and its socket answers, the card and the sheet copy from
  it as from Docker Desktop, with its name in the words ("Copy your containers, images and volumes from OrbStack to Colima", "… OrbStack
  keeps everything.", the sheet "Migrate from OrbStack", "To go back, run docker context use orbstack. OrbStack still has
  everything."). OrbStack that does not answer is not offered (Docker Desktop is, to say it is not running). When both are found the
  card counts the first that has something the machine lacks, Docker Desktop first, and the sheet heads with a choice "Copy from"
  (`migrate-source`: Docker Desktop, OrbStack), starting on the card's source (else the first that answers); a change reads the other
  source again. Both are only read. The fakes: the world's `orbstack` block (worlds `migrate-orbstack-linux`, `migrate-both-linux`).

## Sign in needed (clusters)

- ia-S61. A cluster whose test says its sign-in expired (`kube-auth-expired`, the kubeconfig user is a sign-in plugin) reads "Sign in
  needed" everywhere: the manager's row, the window head's second line, and Overview, which shows only a card "Sign in to gke-prod"
  (`overview.sign-in`) with "Sign in" (`overview.sign-in.start`). No pods, services or counts show while sign-in is needed.
- ia-S62. Sign in runs the kubeconfig's own sign-in (the live app runs `kubectl version` for that context, which starts the plugin and
  its browser page), and allows it three minutes, not the usual 30 seconds. Meanwhile the card says "Waiting for sign-in in your
  browser…" with Cancel (`overview.sign-in.cancel`); the manager's row says "Signing in…".
- ia-S63. When it succeeds the connection is tested again, the head and the manager say its state, and Overview shows the cluster.
  When it fails: "Sign-in did not finish: <cause>" with Sign in again. Cancel stops it and goes back to "Sign in needed": in the live
  app Cancel kills `kubectl version` and the sign-in plugins it started (its direct children) at once, not at the three-minute
  deadline. Nothing further down is signalled: a browser the plugin opened (on Linux through `xdg-open`, which may leave it a
  descendant) stays open. kubectl keeps the app's process group, so a port forward or a followed log still ends with the app.
- ia-S64. The demo and the fakes sign in after a short wait (a few steps of the world's delay) with no browser.

## Leftovers of part 1

- ia-S65. Picking an engine that is another connection on the first-run page (for example "Use OrbStack") opens that connection's
  window and moves the Colima window from the first run to Overview.
- ia-S66. The Connection Manager clears its search each time it comes to the front.
- ia-S67. With no saved connection the manager's left pane shows only the app (icon, name, one line) and the startup checkbox; the three
  ways in are only the right pane's cards, and under them "Found on this computer" lists every engine found that is not a connection
  yet (kiri, OrbStack, Docker Desktop) with Add (ia-S33), also when Colima is not installed, so one press adds it. With saved
  connections both panes stay as ia-S26 to S28.

# Part 3 (round R07): the shell for the public release

Ids `ia-S71` to `ia-S80`; cases continue at `CASE-IA-55`. The owner's round R07 (beta.13).

- ia-S71. Coming forward (R07-5). With every window closed, pressing the Dock icon on the Mac (`applicationShouldHandleReopen`, GPUI
  `on_reopen`) opens the start's window (ia-S38): the Connection Manager, or the last connection's window when "Show this window at
  startup" is off. On Linux a second launch (the desktop file, the launcher) does the same; with a window open, that window comes
  forward (a connection's window first, else the manager). `Ctl::reopen`, `reopen_choice`.
- ia-S72. The head follows the machine live (R07-4). The head's state and dot read the same answer Overview and Machines read
  (`colima list`, backend-S21): a machine that runs never reads "Stopped" in the head while Overview says it runs. The window reads its
  connections again every five seconds while it is open (`ShellAction::Follow`, quiet: no loading state) and at once when a machine job
  ends or Overview starts or stops the machine, so a start or stop from the menu bar, Terminal or another window shows within seconds.
- ia-S73. The head is laid out whole (R07-4, old-1). The two lines of the head (the connection's name, then "› default ⌄") are never
  cut at their top or bottom at any text size; the head grows with its text rather than clipping it. On the Mac it sits under the band
  of the traffic lights, its tile on the column of the sidebar rows' icons.

