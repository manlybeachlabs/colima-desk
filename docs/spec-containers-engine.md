# Spec: containers engine (ENG-T3)

The Docker transport and the container adapter (`DeskEngine/Docker/Transport`, `DeskEngine/Docker/Containers`) and `cdesk containers`. Ids `containers-engine-S01` to `S19`.

```gherkin
Feature: Talking to the engine

  Scenario: containers-engine-S01 The newest API both sides know is used
    Given an engine that reports API 1.43 with minimum 1.24
    When the first request is made
    Then the app asks the engine for its version once and uses /v1.43 for every call after it
    And an engine on 1.47 is used at 1.44, the version the app is written for

  Scenario: containers-engine-S02 The socket comes from the machine
    Given a machine whose Docker socket is a path
    When the app connects
    Then it uses that path and no other
    And a missing socket says Docker cannot be reached and to start the machine

  Scenario: containers-engine-S03 Engine errors become plain errors
    When the engine answers 404, 409 or 400
    Then the error is container-not-found, in-use or invalid-input, with the engine's message

  Scenario: containers-engine-S04 Answers are read however they arrive
    Given an answer with a length, a chunked answer, or an answer split in odd pieces
    Then the body is the same each time

Feature: Containers

  Scenario: containers-engine-S05 The list shows every container with its Compose project
    Given containers of two Compose projects and one loose container
    Then each has its project and service from the labels and the loose one has none

  Scenario: containers-engine-S06 The list maps state, ports, health, networks and mounts
    Then a published port shows once even when the engine lists it for IPv4 and IPv6
    And health comes from the status text and mounts show type, source and destination

  Scenario: containers-engine-S07 Inspect adds command, environment, address and times
    Then a container that never ran has no start or finish time

  Scenario: containers-engine-S08 Start, stop, restart, kill, pause, unpause
    Then each sends the matching request, and "already in that state" is not an error

  Scenario: containers-engine-S09 Remove asks the engine to force only when told
    Then a running container is removed with force, or refused with in-use

  Scenario: containers-engine-S10 A Compose project acts as one
    When the person stops, starts, restarts or removes a project
    Then every member is acted on, stop-like actions in reverse order, and members already in the target state are skipped
    And an unknown project says so

Feature: Logs, events and terminals

  Scenario: containers-engine-S11 Logs split stdout and stderr with times
    Given the engine's multiplexed stream
    Then each line has its stream, its time and its text, and a line cut between two reads is joined

  Scenario: containers-engine-S12 Logs of a terminal container are one raw stream
    Then lines come as stdout and the follow, tail and since options reach the engine

  Scenario: containers-engine-S13 Stopping the log view closes the connection
    When the reader stops
    Then the connection to the engine is closed

  Scenario: containers-engine-S14 Events arrive as they happen
    Then each has type, action, object id and time; a broken line is skipped

  Scenario: containers-engine-S15 An exec session is a terminal
    When a command starts in a container
    Then output arrives, typed bytes reach it, and the session ends when the connection ends

  Scenario: containers-engine-S16 Resize and exit code
    Then resize tells the engine the new size, and the exit code is empty while running and set when it ended

Feature: cdesk containers

  Scenario: containers-engine-S17 ls prints a table, or JSON with --json
    Then the table has the id, name, image, state, project and ports; --project and --all filter

  Scenario: containers-engine-S18 inspect, start, stop, restart, rm
    Then each prints a one-line result, or JSON, and a missing container exits 1 with the message and a hint

  Scenario: containers-engine-S19 logs and exec
    Then logs prints lines (--follow, --tail, --timestamps), and exec runs a command and exits with its code

  Scenario: containers-engine-S22 A signal that is not KILL
    When `cdesk containers kill --signal HUP shop-web-1` runs
    Then it prints `sent SIGHUP to shop-web-1` (not "killed"), and the container keeps running unless the signal ends it (KILL, TERM, INT, QUIT)

  Scenario: containers-engine-S23 A folder listing shows each entry once
    Then `cdesk files ls <container> /` lists a symbolic link such as `bin` once, in the table and in the JSON
  Scenario: containers-engine-S30 Create a container (New Container)
    When the app creates from a spec (image, platform, name, Remove after stop, restart policy, ports, environment, volumes, command, entrypoint, working directory, privileged)
    Then it sends `POST /containers/create?name=<name>&platform=<platform>` with Image, Env, Cmd, Entrypoint, WorkingDir, ExposedPorts and HostConfig (AutoRemove, RestartPolicy, Privileged, PortBindings, Binds), only the fields set

  Scenario: containers-engine-S31 An empty form sends only the image
    Then the body has Image and HostConfig (AutoRemove false, RestartPolicy no, Privileged false) and no query

  Scenario: containers-engine-S32 Remove after stop wins
    Then a spec with Remove after stop sends RestartPolicy "no" (the engine refuses both)

  Scenario: containers-engine-S33 Pull when the image is missing
    Given `GET /images/<ref>/json` answers 404
    Then the image is pulled first (`POST /images/create?fromImage&tag&platform`), the progress streams as `.pulling`, then `.creating` and `.created(id)`

  Scenario: containers-engine-S34 A taken name
    Then a 409 is `.inUse` "A container named web already exists"

  Scenario: containers-engine-S35 An unknown image
    Then a pull that finds nothing is `.imageNotFound` with the pull recovery

  Scenario: containers-engine-S36 Exposed ports
    Then `exposedPorts(image)` reads the image's Config.ExposedPorts as same-number mappings, empty when the image is missing
```
