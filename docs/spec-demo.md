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
- demo-S04. Choosing a scenario starts the main window again on it: a fresh world, its page, where the window stood and at its size. The
  Settings window (Mac) closes, since it showed the old world. The Mac's menu bar item is made again for the new world's machines.
- demo-S05. Start Again chooses the current scenario again: every change made in the demo (a started machine, a deleted container) is gone.
- demo-S06. On the Mac the menu bar has a Scenarios menu before Help: Show Scenarios Window, Start Again, then every scenario under its
  group's title, the current one checked. ⇧⌘D (Ctrl+Shift+D on Linux) brings the Scenarios window back, ⌥⌘R (Ctrl+Alt+R) starts again.
- demo-S07. Closing the Scenarios window leaves the app as it is; closing the main window quits the demo.
- demo-S08. Nothing real is read or changed: no live backend starts, no config folder is written, and the Mac bundle has its own id
  (`cx.castle.colima-desk.demo`) so it never shares preferences with Colima Desk.

## Not in scope

- Real engines (that is Colima Desk itself, and its betas).
- Making new worlds from the app: a new scenario is a world file in `fixtures/worlds/` and a row in `apps/colima_desk_demo/src/scenarios.rs`.
