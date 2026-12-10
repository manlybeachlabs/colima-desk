# Spec: New Container and New Network (create flows)

New Container makes a container on the picked machine the way `docker run` does, from a sheet with OrbStack's fields; New Network gains
the Advanced fields IPv6 and Subnet (IPv4), with Driver moved there. Ids `containers-new-S01` to `S23`; the cases are in
[test-cases-containers-new.md](test-cases-containers-new.md). Engine calls: [spec-containers-engine.md](spec-containers-engine.md)
(New Container) and [spec-volumes-networks-engine.md](spec-volumes-networks-engine.md) (network create).

## New Container sheet

470 wide on `SheetSurface`: title "New Container", message "Runs on the Colima machine <machine>.", ? opens the `docker run` reference.
The fields scroll; the footer stays.

| Row | Control | Default | Help line | Rule | Engine |
|---|---|---|---|---|---|
| Image | field that takes what is typed (no Docker Hub suggestions: owner review 5); the image's exposed ports load 300 ms after typing stops | empty, or the image of "Run…" | - | Docker's reference rules; required | pulled first when the machine lacks it |
| Platform | pop-up auto, linux/arm64, linux/amd64 | auto | "amd64 runs through Rosetta or QEMU on this machine." on Apple silicon with amd64 | - | `?platform=` on pull and create |
| Name | field, placeholder "Docker picks a name" | empty | - | `[a-zA-Z0-9][a-zA-Z0-9_.-]+`; a 409 shows "A container named web already exists on default." | `?name=` |
| Remove after stop | switch | off | "Automatically delete the container after it stops. (--rm)" | - | `HostConfig.AutoRemove` |
| Restart policy | pop-up no, always, unless-stopped, on-failure | no | "Whether to restart the container automatically if it stops or if Colima restarts. (--restart)" | off and dimmed while Remove after stop is on | `HostConfig.RestartPolicy.Name` |
| Ports | rows host → container, tcp/udp, "Add Port" | the image's exposed ports, same number on the Mac, until edited by hand | "Reach a port on this Mac at localhost:<host port>. (-p)" | 1 to 65535; a host port used twice is refused | `ExposedPorts`, `HostConfig.PortBindings` |
| Environment | rows KEY = value, "Add Variable"; a paste of several `KEY=value` lines fills one row per line | empty | "(-e)" | key not empty, no spaces or `=` | `Env` |
| Volumes | rows volume or Mac folder : path, "Add Volume or Folder" | empty | "Mac folders must be inside a folder the machine mounts (Edit Machine > Mounts)." | path in the container starts with / | `HostConfig.Binds` |
| Payload: Command, Entrypoint, Working directory | fields, placeholder "default" | empty (the image's) | OrbStack's lines | shell-split; working directory starts with / | `Cmd`, `Entrypoint`, `WorkingDir` |
| Advanced: Privileged | switch | off | "Allow access to privileged APIs and resources. (--privileged)" | - | `HostConfig.Privileged` |

Footer: ? · Cancel · Create · **Create & Start** (default). Create and Create & Start are off until the image passes and no row is wrong.
While working the footer says "Pulling postgres:17 · 34 of 120 MB" (bytes summed over the layers that said their size), "Creating…",
"Starting…"; Cancel stops a pull or create and keeps the sheet. A start that fails after the create keeps the sheet with
"Created web, but it couldn't start: <engine message>" and Close (the container stays) / Try Again (starts it again).
Result: delegate `.finished(containerID:, started:)`; the Containers page selects the row and shows "Created web" or "Started web";
Create & Start opens the Logs tab. When the sheet's machine is stopped, starting or failed (the shared engine state), the sheet shows
the engine-off view in place of the fields with Start <machine>.

AX ids: `containers-new-sheet`, `containers-new-image`, `containers-new-platform`, `containers-new-name`
(`-problem`), `containers-new-remove-after-stop`, `containers-new-restart`, `containers-new-port-<n>-host|container|proto|remove|problem`,
`containers-new-port-add`, `containers-new-env-<n>-key|value|remove`, `containers-new-env-add`, `containers-new-volume-<n>-source|target|remove`,
`containers-new-volume-add`, `containers-new-command`, `containers-new-entrypoint`, `containers-new-workdir`, `containers-new-privileged`,
`containers-new-step`, `containers-new-failure`, `containers-new-start-failed`, `containers-new-cancel`, `containers-new-create`,
`containers-new-create-start`, `containers-new-close`, `containers-new-try-again`; engine off: `containers-new-engine-off*`.

### Rust app (v0.3 demo)

The Rust sheet has the same rows, words and footer (Cancel, Create, Create & Start) on the kit's sheet, ids `containers.new.<thing>`. Differences:
- Platform note: the Rust app targets Linux first; "Mac folder" reads "Folder on this computer", and the Rosetta/QEMU help line is shown on Apple silicon only.
- S24 The pull and create steps show in the footer from the engine's steps: "Pulling nginx:1.27 · 40 of 120 MB", "Creating…", "Starting…" (containers-new-S07).
- S25 The sheet opens on the target the page shows; its message names an SSH host: "Runs on prod-1."
- S28 Each published port has a tcp/udp choice (default tcp); a UDP row gives a `udp` mapping, and tcp and udp on the same host port do not clash.
- S29 The sheet is laid out as the Swift one: labelled rows in cards (Image, Platform; Name, Remove after stop, Restart policy), Platform and Restart policy as pop-ups, Ports, Environment and Volumes cards with their help lines, a round ? help button at the foot's left, and a body that scrolls above a foot that stays.
- The ports prefill from the image's exposed ports (S10) and the 300 ms wait are not in the demo; Docker Hub is never searched (S16 holds).

## New Network sheet

`SheetSurface` with message "Containers on the same network reach each other by name. Compose makes one for each project, so you rarely
need to make one yourself."; card Name (placeholder "my-network"); "Advanced" (closed at first): IPv6 switch (off), Subnet (IPv4)
(placeholder 172.30.30.0/24, help "Leave empty to let Docker choose.", an IPv4 CIDR or empty), Driver pop-up bridge / macvlan / ipvlan
(help "macvlan and ipvlan attach to the machine's network, not your Mac's."). Footer ? · Cancel · Create; a bad subnet keeps Create off.
Only name and driver set: the plain `create`; IPv6 or a subnet: `createWithSpec`.
AX ids added: `networks-create-message`, `networks-create-advanced`, `networks-create-ipv6`, `networks-create-subnet` (`-problem`).

## Scenarios

- S01 Create is off until the image passes; name and working directory rules.
- S02 A filled form gives the spec with every field.
- S03 Remove after stop turns the restart policy off.
- S04 Create & Start sends the spec, then starts; result started.
- S05 Create does not start.
- S06 A taken name shows under Name; changing the name clears it.
- S07 A missing image is pulled first with summed bytes, then created.
- S08 A start failure keeps the sheet; Try Again starts again.
- S09 Close after a start failure keeps the container.
- S10 The image fills the ports until they are edited.
- S11 A paste of several env lines splits; an empty port row keeps Create off.
- S12 Cancel stops a pull and keeps the sheet.
- S13 Words and shell split.
- S14 A stopped machine offers Start in place.
- S15 The in-process world creates and starts from the sheet.
- S16 Typing the image never searches Docker Hub and shows no suggestion list (the Images page's Pull sheet keeps its own search).
- S20 New Network's Advanced fields go in the spec.
- S21 A bad subnet keeps Create off.
- S22 A plain network uses the plain create.
- S23 New Network words.
- S24 The footer shows the pull bytes, then Creating…, then Starting….
- S25 The sheet names the target it runs on.
- S28 A port row has a tcp/udp choice.
- S29 The sheet is laid out as form rows with pop-ups and a help button.

## Fakes

The fake engine keeps every create field (Entrypoint, WorkingDir, RestartPolicy, AutoRemove with removal on stop, Privileged, platform),
refuses `--rm` with a restart policy (400) and a taken name (409), lists `ExposedPorts` for the official images, and keeps a network's
subnet (gateway .1) and IPv6, refusing an overlapping subnet (403). The in-process world creates containers (`World+NewContainer.swift`;
`ContainersClient.fakeWithCreate`).
