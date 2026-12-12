# Spec: where docker commands go (the docker target)

The person picks a Colima machine for `docker` and `docker compose` in Terminal; the app keeps that choice across the machine's stop,
start, restart and edit, and while the machine is stopped docker commands wait for it (they fail to connect) instead of reaching another
engine, as with Docker Desktop and OrbStack. Colima Desk shows only Colima's state: a context that is not a Colima machine reads
"not Colima", never another app's name. Ids: `docker-target-S01` to `S16`.

Folders: `Sources/DeskKit/Support/DockerTarget.swift`, `Sources/DeskBackend/Core/DockerChoiceSteps.swift`,
`Sources/DeskEngine/System/SystemAdapter.swift` (`restoreColimaContext`), `Sources/FeatureShell` (chip and popover).

## The choice

- Stored in the app's settings suite under its own key (`dockerChoice.v1`, a context name such as `colima` or `colima-work`), apart from
  the settings JSON so a settings save never drops it.
- Every switch through the live ContextClient's `useDocker` stores it: the toolbar chip's popover, the picker's "Use for docker", the
  Machines banner, Settings > Docker, Commands' Get started; also `cdesk context use`, the internal test command on the same backend
  (docs/cdesk.md, not shipped in the app). A context that is not a Colima machine clears it.
- A create with "Use this machine for docker commands in Terminal" checked stores it.
- A change made outside the app (`docker context use colima-work` while the chosen machine runs) is the person's new choice: the app
  follows it at its next read and never switches back. `docker context use orbstack` clears it.
- Colima removing the context at a stop (`docker context rm --force <ctx>`, which sends docker to its `default` context) is not a choice.
- Deleting the chosen machine clears the choice; its delete confirmation says so.

## Colima's flags

- A start, restart or edit (Kubernetes on or off too) of the chosen machine passes `--activate=true` (Colima runs `docker context use`,
  and sets kubectl with Kubernetes). Every other machine keeps `--activate=false` (D-018). All starts keep `--save-config=false`.
- When Colima says done and docker's current context is not the chosen machine's, the app switches it (and kubectl when the machine has a
  context there) and writes "docker commands → default (switched by Colima Desk after the start)" into the operation.

## While the chosen machine is stopped

- After the app's own stop (and at each read: launch, or a stop from Terminal), when the chosen machine is stopped with no operation on it
  and its context is gone, the app writes the context back as Colima writes it and makes it current:
  `docker context create <colima|colima-<name>> --description <colima|colima [profile=<name>]> --docker host=unix://<COLIMA_HOME>/<profile>/docker.sock`
  (only when missing) then `docker context use <name>`, done on the files (no docker CLI). `docker ps` then fails on the machine's socket.
  Colima's next start keeps an existing context (`setupContext` skips create).
- The toolbar chip reads `>_ waiting`; its popover and the Machines detail say "default is stopped. docker commands wait for it." with
  [Start default] (no "Use default", which would fail on a stopped machine). The app's own stop toasts "default stopped. docker commands wait
  for it.". When the machine runs again the chip goes back to `>_ docker` on its own.
- Commands' Get started says the same with a "Waiting" badge.

## Words

- `colima` → "default", `colima-work` → "work", anything else → "not Colima" (the chip). Popover for a context that is not Colima's:
  "docker commands in Terminal go to kiri, not Colima." [Use default] (the engine by its settings-S51 name: kiri, OrbStack, Docker
  Desktop, Docker; "don't use Colima" when the engine is not known by name). Settings > Docker lists Colima machines only; a current context that is not
  Colima's is one read-only row "Not Colima".
- Commands' Get started has one line for apps that skip contexts: "Apps that read /var/run/docker.sock directly (some IDEs,
  Testcontainers) don't use Colima. To send them to default, set:" with the machine's `DOCKER_HOST=unix://…` and Copy.
- Exceptions kept by the owner: File > Migrate from Docker Desktop, the About Colima sentence and first run's `DeskTools.lead`.

## operations.log

Every change of docker's context the app makes or sees is one line: `2026-12-07T11:54:05+07:00 docker commands → default (context
written back while default is stopped)`, `… docker commands → work (changed outside Colima Desk, kept as the choice)`, `… docker commands
→ default (chosen in Colima Desk)`; stop, restart, create and delete operations carry their own lines. No paths, no names.

```gherkin
Feature: The docker target

  Scenario: S01 The choice rules
    Given a stored choice and a read of docker's contexts
    Then an outside change is followed, Colima's removal at a stop is not a choice, and nothing is decided while busy

  Scenario: S02 The write-back rule
    Given the chosen machine is stopped, nothing runs on it and its context is gone
    Then the app writes it back; never while busy, never for a running or deleted machine

  Scenario: S03 Words and log
    Then a context that is not Colima's reads "not Colima" and the log line has no path

  Scenario: S04 --activate for the chosen machine only
    When the chosen machine starts or restarts
    Then Colima gets --activate=true; any other machine --activate=false

  Scenario: S05 The context written back as Colima writes it
    Then its name, endpoint in COLIMA_HOME and description are Colima's, it is current, an existing one is kept, and a settings save keeps the choice

  Scenario: S06 Every switch stores the choice
  Scenario: S07 Start, restart and edit of the chosen machine activate
  Scenario: S08 The chosen machine's stop keeps the choice and its context
  Scenario: S09 Deleting the chosen machine clears the choice
  Scenario: S10 A create with docker commands checked is a choice
  Scenario: S11 The app switches when Colima did not
  Scenario: S12 At launch the stopped chosen machine's context comes back
  Scenario: S13 A change outside the app replaces the choice
  Scenario: S14 The app's own stop keeps the choice and says docker waits
  Scenario: S15 Machines detail and delete words
  Scenario: S16 Commands waiting and the socket line
```
