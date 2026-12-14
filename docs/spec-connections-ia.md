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
- ia-S13. The picker lists only the Colima machines of this computer, with their state, a check on the chosen one, and "Use for docker"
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
  checkbox "Show this window when Colima Desk opens" (`manager.show-on-start`).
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

- ia-S38. The app starts on the Connection Manager. When the person has unticked "Show this window when Colima Desk opens" and has
  opened a connection before, it starts on that connection's window instead. A start that names a page or a target (`--page`,
  `--target`, `--state`) opens that connection's window, as before.
- ia-S39. The menus (the Mac's menu bar; Linux has the same keys) have "Connection Manager" (⇧⌘1, Ctrl+Shift+1) and "Open
  Connection…" (⇧⌘K, Ctrl+Shift+K), both open the manager. Closing the last window leaves the app in the tray, as before.
- ia-S40. The demo's scenario switch closes every window and opens the manager on the new world.
