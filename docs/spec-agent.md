# Spec: the agent protocol and `deskd serve --stdio` (AGT-001, AGT-002, AGT-003)

`desk_proto` is the protocol between the app and `deskd`, the optional agent on a remote host. `deskd serve --stdio` is the agent: the app runs
`ssh <host> ~/.local/bin/deskd serve --stdio` and the one SSH session carries every request, every pushed event and every byte channel.
Decisions: D-047 (an optional agent over SSH, no root, no open port). Cases: `docs/test-cases-agent.md`. Ids `agent-S01` to `agent-S12`.

## Wire format

**JSON-RPC 2.0 messages inside length-prefixed frames.** Chosen over NDJSON because logs, terminal output and file bytes are binary and would
need base64 (a third more bytes) inside NDJSON lines, and because a length prefix needs no escaping rule and bounds memory per frame.

```
preamble   8 bytes   00 'd' 'e' 's' 'k' 'd' '1' 0A     written once by the agent, first
frame      u32 big-endian length N (of kind + payload, 1..=16 MiB), then N bytes:
             kind 0x00  a JSON-RPC 2.0 message, UTF-8 JSON, one message per frame
             kind 0x01  channel data: u32 big-endian channel id, then the bytes of that channel
```

* The **preamble** is how the app skips whatever a login shell prints to stdout before `deskd` starts (a `.bashrc` that echoes): the reader
  discards bytes until it has seen the 8 preamble bytes, then reads frames. After the preamble the agent writes nothing but frames; its own
  messages go to stderr (which the app may show in the activity log).
* A frame that is empty or too long, or of a kind that is not 0 or 1, ends the session (the stream cannot be resynchronized).
  JSON that does not parse gets a `-32700` answer, and a well-formed message with a bad method or bad parameters gets an error answer;
  the session goes on in both cases.

## JSON-RPC use

Requests have an integer `id`, answers have the same `id` and either `result` or `error`; notifications have no `id`. Either side may send
requests; today only the app does. Error codes: `-32700` parse, `-32600` invalid request, `-32601` method not found, `-32602` invalid params,
`-32001` hello first (any method before `hello`), and `-32000` for a `DeskError`, whose `data` is `{"code": "<error code>", "recovery": "<hint>"}`
(the codes and words of `desk_model::DeskError`, so a page shows the same message for a local and a remote failure).

## Versioning and hello

`hello` is the first request. The app sends `{client: {name, version}, versions: [1], capabilities: [...]}`. The agent answers
`{version, agent: {name, version}, capabilities, host}` with the highest version both support, or the error `unsupported` ("This agent speaks
protocol 1, the app 2-3") with the hint "Upgrade the agent from the host's page". Protocol 1 is this document. A change that old peers cannot
ignore bumps the number; new optional fields and new methods do not (unknown fields are ignored, a capability says a method exists).
Capabilities of protocol 1: `snapshot`, `events`, `logs`, `exec`, `files`, `operations`, `docker`, `kube`, `colima`. The agent lists only what it
can serve on this host (no `kube` without kubectl, no `colima` without Colima).

## Methods

| method | params | result |
|---|---|---|
| `hello` | see above | see above |
| `ping` | none | `"pong"` |
| `snapshot` | `{kube?: TargetId}` | `Snapshot`: `taken_at`, `host` (name, os, arch, deskd version, CPU count, CPU use, memory, disk), `docker` (target, containers, images, volumes, networks: each part is none when it failed), `kube` (namespaces, pods, services; only when asked), `machines` (Colima), `operations`, and `errors`: a map from section to `DeskError` for a section that failed while the others still answer |
| `events.subscribe` | `{channel}` | `{}`; then each event is one data frame on `channel`: `{"type": "docker", "data": ContainerEvent}` or `{"type": "operations", "data": [DeskOperation]}` (the whole queue) |
| `logs.open` | `{channel, source: container{id} or pod{namespace, pod, container?}, options}` | `{}`; then one data frame per `LogLine` (JSON) |
| `exec.open` | `{channel, source: container{id} or machine or pod{...}, command, size}` | `{}`; output bytes arrive as data frames on `channel`, input bytes go the other way on the same channel |
| `exec.resize` | `{channel, size}` | `{}` |
| `files.list` | `{id, path}` | `FileListing` |
| `files.read` | `{channel, id, path, max_bytes}` | `{}`; then raw bytes in data frames, then `channel.closed` |
| `operations.list` / `operations.cancel` | none / `{id}` | the queue / `{}` |
| `operations.start` | `{request: OpRequest}`: `{"kind": "pull", "reference"}`, `{"kind": "prune_images", "all"}` or `{"kind": "machine", "action": {"action": "start" or "stop" or "restart" or "create" or "edit" or "delete", ...}}` | `{id}` at once; the operation goes on in the host's queue (`operations.list`, the events channel) |
| `machines.details` / `machines.config` / `machines.usage` / `machines.logs` / `machines.process` | `{target}` | `Machine` / `MachineConfig` / `VmUsage` / `[MachineLog]` / `MachineProcessSample`; a host with no Colima answers "unsupported" |
| `machines.version` | none | Colima's version, as a string |
| `channel.close` | notification `{channel}` | the app is done with the channel (stops the log, closes the terminal) |

`target` fields default to the host's own engine (`docker/local`); a `TargetId` can name a Kubernetes context.

**Channels.** The app picks the channel id (a `u32`, unique among its open channels) and sends it in the opening request, so it can register the
channel before the first data frame can arrive. The agent ends a channel with the notification `channel.closed {channel, error?, exit_code?}`
after the last data frame (an error is a `DeskError`; `exit_code` is a terminal's). Data for a channel the agent does not know is dropped.
Closing the stream (the SSH session ends) closes every channel: logs stop, terminals close. There is no credit-based flow control in
protocol 1: the agent's writer queue is bounded (a slow link slows every channel of the session, not memory), the app's side is unbounded.

## Scenarios

```gherkin
Feature: the agent protocol

  Scenario: agent-S01 Hello agrees a version and capabilities
    Given the app and an agent on one stream
    When the app sends hello
    Then both know the protocol version, the agent's version and capabilities, and the host

  Scenario: agent-S02 No hello, no service
    When a request other than hello is the first
    Then the answer is the error "Say hello first" and the session stays open

  Scenario: agent-S03 A newer app than agent
    When the app only speaks protocol 2
    Then hello fails with "This agent speaks protocol 1" and the hint to upgrade

  Scenario: agent-S04 Noise before the preamble is skipped
    When the host prints text before deskd starts
    Then the app reads the frames that follow

  Scenario: agent-S05 Bad input does not end the session
    When the app sends an unknown method or wrong parameters
    Then the answers are "method not found" and "invalid params" and the next request works

  Scenario: agent-S06 One answer for a host
    When the app asks for a snapshot
    Then containers, images, volumes, networks, host CPU, memory and disk come back in one answer; pods when a Kubernetes target is named
    And a section that failed is in errors while the others are there

  Scenario: agent-S07 Events are pushed
    Given the app subscribed to events
    When a container starts
    Then an event arrives without a request

  Scenario: agent-S08 Logs, a terminal and events at the same time
    Given one session
    When logs follow and a terminal runs and events stream
    Then each has its own channel and none blocks or mixes with another

  Scenario: agent-S09 A terminal round trip
    When the app writes bytes to a terminal channel
    Then the program's output comes back on the channel, a resize reaches it, and its exit code comes with channel.closed

  Scenario: agent-S10 Files
    When the app lists a folder of a container and reads a file
    Then it gets the entries, and the file's bytes (at most max_bytes) in order

  Scenario: agent-S11 Cancelling a channel stops the work
    When the app closes a log channel
    Then the log reader behind it stops

  Scenario: agent-S12 The link ends
    When the stream closes
    Then deskd stops every channel and exits, and the app's pending calls fail with "The connection to the agent closed"
```

## What deskd serves

`deskd serve --stdio` reads its engines from the environment of the host: Docker at `DOCKER_HOST=unix://<path>` (else `/var/run/docker.sock`, then
`$XDG_RUNTIME_DIR/docker.sock`, then `$HOME/.colima/default/docker.sock`); kubectl from `PATH` with the host's own kubeconfig; Colima from `PATH`. It never
writes outside its own process: no files, no ports. `deskd --version` prints `deskd <version> protocol <n>`.

## Durable operations (AGT-004, AGT-007)

A long action (an image pull, a prune, a Colima start, stop, restart, create, edit or delete) runs in a worker of the `deskd` process that
was asked, not in the SSH session. When the stream ends, `deskd serve` leaves its operations running and exits when the last one ends
(`DESKD_OPS_GRACE_SECS`, four hours by default). Cases: `docs/test-cases-agent-ops.md`.

* **State files.** Each operation is one file `<data>/ops/<id>.json` (`$DESKD_DATA_DIR`, else `$XDG_DATA_HOME/deskd`, else
  `~/.local/share/deskd`): the `DeskOperation` (progress lines, fraction, steps, state, error), the time of the last write and the owner.
  The worker writes it whole (a temporary file, then a rename) at each change, at most ten times a second, and at least once a second while
  it runs. A file of a finished operation is removed after a day, when any `deskd` opens the folder.
* **Reattaching.** `operations.list`, the `operations` part of the snapshot and the `operations` events read the folder, so a new session
  (a new `deskd` process on the same host) shows what the old one still runs, with its progress, and then its result.
* **A lost owner.** A running file not written for ten seconds belongs to a `deskd` that died (a reboot, a kill): it is shown, and written,
  as failed with "The agent that ran this stopped before it finished" and the hint "Start it again".
* **Cancel.** `operations.cancel {id}`: the process that runs it stops the work (another process finds a `<id>.cancel` mark in the folder).
  A finished operation cancels to `{}`; an unknown id is `invalid_input`; one nobody runs any more is marked cancelled.
* **One at a time.** A second operation on the same target and subject while one runs is refused: "default is already starting",
  hint "Wait for it to finish" (code `in_use`).
* **Machine operations** carry the steps of the Swift app (`plan_steps`): the machine, Docker, Kubernetes, and for a create the image
  download. Colima's lines are read into steps, words and the download fraction; the operation's lines are Colima's own words.
* **Starting an operation** is `operations.start {request}` (`desk_proto::OpRequest`: `pull`, `prune_images`, `machine` with an action),
  which the agent hands to `ops::OpsHost::start`; it returns the id at once. A machine start, stop, create, edit or delete runs the Colima
  adapter of `desk_core` (`MachineControl`), so the host's machines change as they do on the Mac. The reads of a machine (`machines.*`) go to
  the same adapter.
* **Not covered.** A host that gives `deskd` a terminal (`ssh -t`) sends it a hangup when the session drops, which ends it and its work.
  The app runs `deskd` without a terminal.
