# Test cases: the Colima adapter and local engine discovery (desk_core)

Test names start with the case id (`case_ecol_<nn>_...` for the Colima adapter, `case_edisc_<nn>_...` for discovery). Issues: ENG-006 (port the
Colima adapter) and ENG-007 (find the local engines on Linux) of `docs/backlog/v0.3/11-engine/README.md` in the ops repo. Swift reference:
`Tests/DeskEngineTests/Colima`. Tests run in temp homes (`COLIMA_HOME`, `HOME`, `XDG_RUNTIME_DIR` set to a folder under `/tmp`), never on the
owner's engines. The Colima cases run against a small shell fake of `colima` written by the tests (so they need no Swift build), and
case ECOL-25 also against the Swift `fake-colima` when it is built (`DESK_FAKE_COLIMA=<path>`, or `.build/debug/fake-colima`).
Golden files: `crates/desk_core/src/colima/golden/` (copies of `Tests/DeskEngineTests/Colima/Golden`).

Folders: crates/desk_core/src/colima, crates/desk_core/src/discover

| Id | Title | Priority | Given / When / Then |
|---|---|---|---|
| CASE-ECOL-01 | List two running machines | P0 | Given `colima list --json` prints two running profiles · When the engine lists · Then both come back with CPUs, memory, disk, runtime, address and a socket |
| CASE-ECOL-02 | List all stopped | P0 | Given every profile is stopped · Then every machine reads stopped and none has a socket |
| CASE-ECOL-03 | List empty | P1 | Given no profile · Then the list is empty, not an error |
| CASE-ECOL-04 | Colima not installed | P0 | Given no colima executable · When any call runs · Then the error is colima-not-installed with the install hint |
| CASE-ECOL-05 | A failing list is a plain error | P0 | Given colima exits 1 with a fatal line · When the engine lists · Then the error is command-failed with the line's message and a hint to run it in a terminal |
| CASE-ECOL-06 | Details of a running machine | P0 | Given a running profile · Then `details` merges `colima status --json` over the list (socket, address, Kubernetes) |
| CASE-ECOL-07 | Details of a stopped or unknown machine | P0 | Given status says "not running" · Then a listed profile reads stopped and an unlisted one is machine-not-found |
| CASE-ECOL-08 | Config from colima.yaml | P0 | Given a profile's colima.yaml under `COLIMA_HOME` · Then `config` reads every field; a missing file is a plain error, an unknown profile is machine-not-found |
| CASE-ECOL-09 | The yaml reader | P1 | Given the golden colima.yaml · Then maps, lists of scalars and maps, inline lists, quotes and comments read right |
| CASE-ECOL-10 | Start with progress | P0 | Given a start prints progress and a fatal line · Then progress lines reach the channel as printed, failure lines do not, and the arguments are `start --profile x --activate=false --save-config=false` |
| CASE-ECOL-11 | A failing start | P0 | Given the start prints a fatal line and exits 1 · Then the error carries that line's message and the full command to run by hand |
| CASE-ECOL-12 | Stop and force stop | P0 | Then the arguments are `stop --profile x` and `stop --profile x --force` |
| CASE-ECOL-13 | Restart | P0 | Then restart is a stop, then a start with `--activate=false` (never `colima restart`) |
| CASE-ECOL-14 | Create passes every field | P0 | Given a full config · Then every flag is passed; vz and krunkit are refused on Linux with a plain error; the target id is `colima/<name>` |
| CASE-ECOL-15 | Edit | P0 | Given a running machine · When edited · Then it stops first, then starts with the flags; a field Colima cannot change (VM type, runtime, shrinking the disk) is refused before anything runs; an emptied list is cleared with `--mount none`, `--dns=`, `--env=` |
| CASE-ECOL-16 | Delete | P0 | Then the arguments are `delete --profile x --force` with `--data` only when asked |
| CASE-ECOL-17 | Usage | P0 | Given the golden usage output · Then CPU, memory, disk and uptime read; a stopped machine is machine-not-running; bad output is a plain error |
| CASE-ECOL-18 | Version | P1 | Given `colima version 0.10.3` · Then `0.10.3`; other output is a plain error |
| CASE-ECOL-19 | Logs | P1 | Given the three log files of a profile · Then the last lines of each come back, a missing file reads `exists: false`, and the tail is bounded |
| CASE-ECOL-20 | COLIMA_HOME is respected | P0 | Then the state folder is `COLIMA_HOME`, else `~/.colima` when it exists, else `$XDG_CONFIG_HOME/colima`, else `~/.colima`; the child process gets `COLIMA_HOME` |
| CASE-ECOL-21 | A slow command times out | P1 | Given a command that does not end · Then the error is timeout and the process is gone |
| CASE-ECOL-22 | Progress lines in plain words and steps | P0 | Given Colima's and Lima's lines · Then the words, the step and the fraction match the Swift parser |
| CASE-ECOL-23 | Finding colima | P1 | Then the order is the chosen path, `COLIMA_PATH`, PATH, the fallback folders; a pinned environment never tries the fallbacks |
| CASE-ECOL-24 | The machine process | P2 | Given a pid file and a live process · Then a sample has its pid, CPU time and memory; no file is a plain error |
| CASE-ECOL-25 | Against the Swift fake-colima | P0 | Given `fake-colima` in the worlds two-running, all-stopped, no-colima and error · Then list, details, config, stop, start, create, edit, delete behave as above |
| CASE-EDISC-01 | Rootful Docker | P0 | Given `/var/run/docker.sock` listens · Then a Docker target "Docker" with that unix endpoint, reachable |
| CASE-EDISC-02 | Rootless Docker | P0 | Given `$XDG_RUNTIME_DIR/docker.sock` listens · Then a target "Docker (rootless)" |
| CASE-EDISC-03 | Podman | P0 | Given `$XDG_RUNTIME_DIR/podman/podman.sock` listens · Then a target "Podman" |
| CASE-EDISC-04 | Colima sockets | P0 | Given `<COLIMA_HOME>/<profile>/docker.sock` for two profiles · Then `colima/<profile>` targets, reachable |
| CASE-EDISC-05 | Docker contexts | P0 | Given contexts under `DOCKER_CONFIG` · Then unix endpoints become targets named by the context; ssh and tcp contexts are left to Import |
| CASE-EDISC-06 | A stale socket | P0 | Given a socket file nobody listens on · Then the target is unreachable with docker-unreachable and a hint |
| CASE-EDISC-07 | A socket the person may not open | P1 | Given a socket file without permission · Then unreachable with permission-denied and the docker group hint |
| CASE-EDISC-08 | Nothing there | P0 | Given none of the sockets · Then no target and no error |
| CASE-EDISC-09 | One engine, one target | P0 | Given a context that names the socket of a Colima profile or of the system Docker · Then it appears once |
| CASE-EDISC-10 | Nothing is started | P0 | Then discovery only connects and closes: the fake engine receives no bytes |
| CASE-EDISC-11 | DOCKER_HOST | P1 | Given `DOCKER_HOST=unix://...` · Then it is a target "DOCKER_HOST" unless another source named the same socket |
| CASE-EDISC-12 | The order | P2 | Then system Docker, rootless Docker, Podman, Colima (by profile), contexts, DOCKER_HOST |
| CASE-ECOL-26 | Alias names | P1 | Given a new machine named `colima` or `colima-x` · Then it is refused (they mean other machines to Colima) before any command runs |
