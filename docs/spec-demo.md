# Colima Desk Demo

Colima Desk Demo is the app's own window and pages running on made-up engines (the fake worlds of `desk_fakes`, `fixtures/worlds/`).
It is for trying the experience: every state the app can be in, without a real Colima, Docker or Kubernetes. It is a program of its
own (`apps/colima_desk_demo`, packaged by `Scripts/package-demo.sh` as "Colima Desk Demo.app" on the Mac and a `.tar.gz` on Linux),
so Colima Desk itself carries none of it.

## What it does

- demo-S01. It starts on a scenario: "A busy day" when none is asked for, or the one `--scenario <id>` names (`--list` prints them). An
  unknown id is refused in words that name the ones there are.
- demo-S02. Each scenario is a fake world and the page the window opens on. The Mac offers the Mac worlds, Linux the Linux twins; a
  scenario with no world on this system is not offered (Move from Docker Desktop is Mac only; the package managers are Linux only).
- demo-S03. A Scenarios window opens beside the main window: the scenarios by group (Everyday; First run with other Docker engines;
  First run without Colima; Connections; Move from Docker Desktop; When things go wrong), each with its title and one sentence about
  the computer it shows, the current one checked, "Now: <title>" and Start Again at the top. Its test ids are `demo.scenario.<id>`,
  `demo.current` and `demo.again`.
- demo-S04. Choosing a scenario starts again on it: a fresh world, every window closed and the Connection Manager opened (as at a start,
  docs/spec-connections-ia.md ia-S40); its connections open their own windows from there. The
  Settings window (Mac) closes, since it showed the old world. The Mac's menu bar item is made again for the new world's machines.
- demo-S05. Start Again chooses the current scenario again: every change made in the demo (a started machine, a deleted container) is gone.
- demo-S06. On the Mac the menu bar has a Scenarios menu before Help: Show Scenarios Window, Start Again, then every scenario under its
  group's title, the current one checked. ⇧⌘D (Ctrl+Shift+D on Linux) brings the Scenarios window back, ⌥⌘R (Ctrl+Alt+R) starts again.
- demo-S07. Closing the Scenarios window leaves the app as it is; closing the last window (every connection's window and the Connection
  Manager) quits the demo.
- demo-S08. Nothing real is read or changed: no live backend starts, no config folder is written, and the Mac bundle has its own id
  (`cx.castle.colima-desk.demo`) so it never shares preferences with Colima Desk.

- demo-S09. The Connections group has four scenarios for the Connection Manager: First run on an empty computer (no engine at all),
  Docker Desktop, no Colima (the manager finds Docker Desktop and offers Add), OrbStack and two Colima machines (default running, work
  stopped) and A remote host and a cluster to sign in to (gke-prod's row has Sign in). Each has a Mac world and a Linux twin.
- demo-S10. The demo starts on the Connection Manager, with the Scenarios window beside it.
- demo-S11. Part 2 of the connections IA (docs/spec-connections-ia.md ia-S41..S67): a connection's window opens on Overview, so Docker
  Desktop, no Colima and OrbStack and two Colima machines open there. A cluster to sign in to (Connections) opens gke-prod's Overview,
  which says Sign in needed; Sign in waits about two seconds for the fake browser, then the cluster shows. The Move from Docker Desktop
  group has three Linux scenarios on Overview with the migration card: Docker Desktop to copy (nothing on default yet), Some already
  on Colima (three images and the container cache are skipped, with the reason) and Not enough disk room (the sheet says so and Copy
  stays off). The Mac's three migrate scenarios stay as they were.

## Not in scope

- Real engines (that is Colima Desk itself, and its betas).
- Making new worlds from the app: a new scenario is a world file in `fixtures/worlds/` and a row in `apps/colima_desk_demo/src/scenarios.rs`.
