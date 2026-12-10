# Test cases: Docker over a byte stream (desk_core::docker: transport, http, containers, logs, exec)

Issues ENG-002 and ENG-003 (`docs/backlog/v0.3/11-engine/README.md` in the ops repo). Specs: `docs/spec-engine.md`, `docs/spec-docker-target.md`,
`docs/spec-containers-engine.md`, `docs/spec-targets.md` (transports). Swift counterparts: `Tests/DeskEngineTests/DockerTransportTests.swift`,
`DockerContainersTests.swift`, `DockerIntegrationTests.swift`.

Test names start with the case id in lower case (`case_<area>_<nn>_…`). They are in `crates/desk_core/tests/docker_engine.rs` (in-process
scripted engines on a real unix socket, and the golden files in `fixtures/golden/docker/`) and `crates/desk_core/tests/docker_fake_dockerd.rs`
(the Swift package's `fake-dockerd`, busy-20 and error scenarios; skipped with a message when the binary is not built:
`swift build --product fake-dockerd`, or set `FAKE_DOCKERD`).

Priorities: P0 must pass before merge.

| id | Given · When · Then | prio | test |
|---|---|---|---|
| CASE-TRANSPORT-01 | A unix socket server · connect, send, receive · the bytes arrive both ways; EOF is `None` | P0 | `case_transport_01_bytes_flow_both_ways` |
| CASE-TRANSPORT-02 | A socket path that does not exist · connect · `docker-unreachable` naming the path | P0 | `case_transport_02_missing_socket_is_docker_unreachable` |
| CASE-TRANSPORT-03 | A socket file nobody listens on · connect · `docker-unreachable` (connection refused) | P0 | `case_transport_03_refused_socket_is_docker_unreachable` |
| CASE-TRANSPORT-04 | A pending receive · close from another task · the receive ends with `None` | P0 | `case_transport_04_close_ends_a_pending_receive` |
| CASE-HTTP-01 | A `Content-Length` answer · send · status, headers and body | P0 | `case_http_01_content_length_body` |
| CASE-HTTP-02 | A chunked answer cut at every byte · feed · the same body (chunk extensions, trailers) | P0 | `case_http_02_chunked_body_split_anywhere` |
| CASE-HTTP-03 | An answer with no length that ends at close · send · the body is what came before the close | P0 | `case_http_03_read_until_close` |
| CASE-HTTP-04 | An engine that never answers · send · `timeout` after the limit | P0 | `case_http_04_silent_engine_times_out` |
| CASE-HTTP-05 | A connection that closes mid-body · send · `docker-unreachable` (closed unexpectedly) | P0 | `case_http_05_cut_short_answer_is_a_closed_connection` |
| CASE-HTTP-06 | A 101 upgrade with bytes after the head · upgrade · the raw stream works both ways and the first bytes are kept | P0 | `case_http_06_upgrade_hands_over_the_stream` |
| CASE-HTTP-07 | An upgrade refused with 404 and a message · upgrade · the error carries the engine's words | P0 | `case_http_07_refused_upgrade_reads_the_error` |
| CASE-HTTP-08 | A streaming response · drop the body stream · the server sees the connection close | P0 | `case_http_08_dropping_a_stream_closes_the_connection` |
| CASE-HTTP-09 | Engines at 1.47, 1.43 and 1.30 · negotiate · 1.44, 1.43, refused; asked once | P0 | `case_http_09_version_is_negotiated_once` |
| CASE-HTTP-10 | Error statuses 400, 403, 404, 409, 500 · mapped · `invalid-input`, `permission-denied`, a not-found code, `in-use`, `command-failed` | P0 | `case_http_10_engine_errors_become_plain_errors` |
| CASE-HTTP-11 | A 404 whose name holds the word volume · mapped · still `container-not-found` | P0 | `case_http_11_not_found_ignores_words_in_the_name` |
| CASE-LOGS-01 | Multiplexed frames cut mid-header and mid-line · demux and assemble · the golden lines, stdout and stderr kept apart, timestamps parsed | P0 | `case_logs_01_multiplexed_logs_split_streams` |
| CASE-LOGS-02 | A raw (TTY) log with CRLF · stream · lines without the CR; the options are in the query | P0 | `case_logs_02_raw_logs_and_options` |
| CASE-LOGS-03 | A follow stream · drop the receiver · the connection closes | P0 | `case_logs_03_dropping_the_receiver_closes_the_connection` |
| CASE-LOGS-04 | A missing container · logs · `container-not-found` at the call | P0 | `case_logs_04_missing_container_fails_the_call` |
| CASE-CONTAINERS-01 | The golden list · list · names, Compose grouping, state, ports (one per address family), health, networks, mounts | P0 | `case_containers_01_list_matches_the_golden_file` |
| CASE-CONTAINERS-02 | The golden inspect files · inspect · details, "never ran" dates are none, missing container is `container-not-found` | P0 | `case_containers_02_inspect_matches_the_golden_file` |
| CASE-CONTAINERS-03 | Each action · act · the matching request; 304 is fine; 409 is `in-use` with a hint | P0 | `case_containers_03_actions_send_the_matching_request` |
| CASE-CONTAINERS-04 | Remove with and without force · remove · `force=1` or `force=0`; 409 is `in-use` | P0 | `case_containers_04_remove_forces_only_when_told` |
| CASE-CONTAINERS-05 | A Compose project · start, stop, remove · dependencies first, already-running skipped, paused unpaused, one failure does not stop the rest | P0 | `case_containers_05_project_actions_follow_the_plan` |
| CASE-CONTAINERS-06 | The golden events with a junk line · events · the events, junk skipped, time from `timeNano` | P0 | `case_containers_06_events_match_the_golden_file` |
| CASE-CONTAINERS-07 | An image that is missing · create · pull progress, then creating, then created with the id | P0 | `case_containers_07_create_pulls_then_creates` |
| CASE-CONTAINERS-08 | A name already taken · create · `in-use` "A container named x already exists" | P0 | `case_containers_08_taken_name_is_in_use` |
| CASE-CONTAINERS-09 | Image references · parse for a pull · tag defaults to latest, digest wins, bad names are refused | P0 | `case_containers_09_pull_parameters` |
| CASE-CONTAINERS-10 | A spec with ports, binds, auto-remove and a restart policy · create body · the Engine API's keys; auto-remove wins over the policy | P0 | `case_containers_10_create_body` |
| CASE-CONTAINERS-11 | An unknown target · any call · `target-not-found` | P0 | `case_containers_11_unknown_target` |
| CASE-EXEC-01 | A container · exec with a TTY · create, upgrade, bytes both ways, resize request, exit code after the end | P0 | `case_exec_01_terminal_session_round_trip` |
| CASE-EXEC-02 | Exec on a machine or a pod of a Docker target · exec · `unsupported` | P1 | `case_exec_02_machine_and_pod_are_unsupported` |
| CASE-FAKE-01 | fake-dockerd busy-20 · list, inspect, act, remove, project actions · answers as the Swift world: 20 containers in 3 projects | P0 | `case_fake_01_busy_20_containers` |
| CASE-FAKE-02 | fake-dockerd busy-20 · logs and events · lines arrive; an action makes an event | P0 | `case_fake_02_busy_20_logs_and_events` |
| CASE-FAKE-03 | fake-dockerd busy-20 · exec `echo` with a TTY · output arrives and the exit code is 0 | P0 | `case_fake_03_busy_20_exec` |
| CASE-FAKE-04 | fake-dockerd busy-20 · create with a missing image · pull progress then created | P0 | `case_fake_04_busy_20_create_with_pull` |
| CASE-FAKE-05 | fake-dockerd error · every endpoint · fails with the engine's words and the right code | P0 | `case_fake_05_error_scenario` |
