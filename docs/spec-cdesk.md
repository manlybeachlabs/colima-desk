# Spec: cdesk in Rust (BKD-006)

`cdesk` is the internal command line of Colima Desk ([cdesk.md](cdesk.md): not shipped in the app, a test surface for the backend). The Rust
`cdesk` (`apps/cdesk`) has the same commands, words and exit codes as the Swift `DeskCLI`, runs over `desk_core` and the client traits of
`desk_model::clients`, and adds the **target**: every command that acts on an engine can name one with `--target <id>`.
Test cases: [test-cases-cdesk-rust.md](test-cases-cdesk-rust.md).

## Targets

A target id is the one of `desk_model::TargetId`: `colima/<profile>`, `docker/<endpoint>` (for example `docker/unix:///var/run/docker.sock`),
`kube/<context>`. The commands that take a target accept:

| Option | Means |
|---|---|
| `--target <id>` | That target. A bare word with no `/` is a Colima profile (`--target work` is `colima/work`). |
| `--machine <name>`, `-m <name>` | `colima/<name>` (the Swift option, kept). Not together with `--target`. |
| neither | The Colima machine docker commands use (the current Docker context) when it runs, else the first running machine; else the error "No machine is running" (hint: start one or pass `--target`). |

`cdesk targets` lists the targets this computer knows (the Colima machines, then the local engines found by discovery) with the id,
the name, the kind and whether it answers. With `--json` the data is the list of `{id, name, kind, reachable, detail}`.
Remote targets (ssh, tls) need the transports of the connection jobs: until `desk_core` has them, a `docker/ssh://…` or `docker/tcp://…`
target answers `unsupported` with a plain message. They need no change in cdesk when they arrive: the command line only builds the target id.

## Commands

The same as the Swift list ([cdesk.md](cdesk.md)): `machines`, `containers` (`ls`/`list`/`ps`, `inspect`, `start`, `stop`, `restart`, `kill`,
`pause`, `unpause`, `rm`/`remove`, `logs`, `exec`), `images`, `volumes`, `networks`, `stats`, `files`, `kube`, `context`, and `targets`. Every option,
default, text table and sentence of the Swift commands is kept. `--json` is accepted anywhere on the line. `--help` (or `-h`) works at
every level and lists the areas, `--version` prints `dev`.

## Output

* Text: results on stdout; errors on stderr as `cdesk: <message>` and a `hint: <recovery>` line; questions and progress lines of operations on stderr.
* `--json`: a result is `{"ok":true,"data":…}`, an error `{"ok":false,"error":{"code","message","recovery"}}`, both on stdout, pretty printed with
  sorted keys. Key names are camelCase as in the Swift tool (`composeProject`, `isCurrent`, `reclaimedBytes`): the Rust model is snake_case and
  cdesk converts the keys when it prints. Streams with `--follow` print one compact JSON object per line.
* Exit status: 0 ok, 1 an error of the engine or of the input (DeskError), 64 a usage error (unknown command or option, missing argument; plain text, also with `--json`),
  69 the command is not built yet, a container command's own exit code for `exec`.
* Destructive commands ask first on a terminal (`[y/N]`), `--force`/`--yes` skips the question; with `--json` or no terminal they refuse without it.

## Wiring

`cdesk` builds its clients with `Wiring::live(env)` over the process environment (`COLIMA_HOME`, `DOCKER_CONFIG`, `KUBECONFIG`, `COLIMA_PATH`, `HOME`):
the Colima, Docker (containers, logs, exec, stats, files, images, volumes, networks) and kubectl adapters of `desk_core`, wrapped by
`DeskClients::live(&Backend)` so long actions run as operations with their progress lines. Docker targets resolve to a socket: `colima/<p>` to
`$COLIMA_HOME/<p>/docker.sock`, `docker/unix://<path>` to that path. What `desk_core` does not have yet (the connection list, Settings, System)
is answered inside cdesk by small local adapters over the same files (`DOCKER_CONFIG`, kubectl). The Docker Hub is the canned catalogue when
`DESK_FAKE_HUB=canned`, offline for `offline`, else Docker Hub through `curl`.
The tests drive the command line as a library (`cdesk::run`) over the in-process fake world of `desk_fakes`; the binary has no fake mode.
cdesk never reads `~/.docker`, `~/.kube`, `~/.colima` or `~/.ssh` unless the environment points there: the e2e runner and the tests set private homes.

## The e2e flows

`Scripts/e2e/cli-flow.sh <flow> --cdesk target/debug/cdesk` runs a step file against the Rust binary (default `.build/debug/cdesk`, the Swift one);
`Scripts/e2e/rust-flows.sh` runs every flow with the Rust binary on the fake tools (`fake-colima`, `fake-dockerd`, `fake-kubectl`, built by `swift build`).

## Known gaps (this version)

* `cdesk machines ssh`: the live backend has no machine terminal yet; the command answers "Not built yet" (exit 69).
* `cdesk context use` switches Docker only; kubectl's current context is not changed.
* `cdesk kube forward` holds until the forward ends; stop it with Ctrl-C (no signal handler: kubectl may outlive it).
* The lifecycle refusals (start a running machine, stop a stopped one, create an existing name) are in cdesk until the backend of `desk_core` has them.
* Without `kubectl` on the PATH, reads and deletes of a Colima machine's cluster go through `colima ssh -- sudo k3s kubectl` (a small shim script in the temp folder); a port forward says kubectl is missing.
* A create without `--vm-type` uses qemu (the Colima adapter of `desk_core` runs qemu machines only).
