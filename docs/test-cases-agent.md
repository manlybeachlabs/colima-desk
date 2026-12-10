# Test cases: the agent protocol and deskd (AGT-001, AGT-002, AGT-003)

Area `agent`. Spec: `docs/spec-agent.md`. Tests: `crates/desk_proto/tests/*.rs` (frames, rpc, the fake agent over an in-memory pipe) and `apps/deskd/tests/*.rs`
(deskd over a pipe: in-process with the fake world, and the real `deskd` binary against the Swift `fake-dockerd`).

The fake-dockerd tests need `swift build --product fake-dockerd` (found in `$FAKE_DOCKERD` or `.build/debug`); without it they print `SKIPPED` and pass, and
`DESK_REQUIRE_FAKE_DOCKERD=1` turns the skip into a failure. Every test uses a temp `HOME`, `DOCKER_CONFIG`, `KUBECONFIG`; none reads `~/.docker`, `~/.kube`, `~/.colima` or `~/.ssh`.

| Case | Title | Test name |
|---|---|---|
| CASE-AGENT-01 | A frame round trips (JSON and data kinds), also when the bytes arrive one at a time | `case_agent_01_frame_round_trip` |
| CASE-AGENT-02 | A frame of 0 bytes, over 16 MiB, or of an unknown kind is refused | `case_agent_02_bad_frames` |
| CASE-AGENT-03 | Noise before the preamble is skipped; no preamble at all is an error at end of stream | `case_agent_03_preamble_skips_noise` |
| CASE-AGENT-04 | Errors: a `DeskError` round trips through a JSON-RPC error with code and hint | `case_agent_04_desk_error_round_trip` |
| CASE-AGENT-05 | Hello agrees version 1 and the capabilities, the fake agent answers | `case_agent_05_hello` |
| CASE-AGENT-06 | A request before hello gets "hello first"; the session works after hello | `case_agent_06_hello_first` |
| CASE-AGENT-07 | A client that only speaks protocol 2 is refused with the hint | `case_agent_07_version_mismatch` |
| CASE-AGENT-08 | Unknown method and wrong params are answered, the next call works | `case_agent_08_bad_requests_survive` |
| CASE-AGENT-09 | The fake agent answers snapshot, events, logs, exec, files and operations | `case_agent_09_fake_agent_every_method` |
| CASE-AGENT-10 | Logs, a terminal and events at the same time keep to their channels | `case_agent_10_channels_do_not_mix` |
| CASE-AGENT-11 | Closing a channel stops the source; the stream closing fails pending calls and closes channels | `case_agent_11_close_and_link_end` |
| CASE-AGENT-12 | A terminal: write, output, resize, exit code with the close | `case_agent_12_exec_round_trip` |
| CASE-AGENT-13 | Files: list and read with max_bytes, in order | `case_agent_13_files` |
| CASE-AGENT-14 | deskd over a pipe, in process, on the fake world: a snapshot with every section and the host numbers | `case_agent_14_deskd_snapshot_fake_world` |
| CASE-AGENT-15 | A section that fails is in `errors`, the others are there | `case_agent_15_partial_snapshot` |
| CASE-AGENT-16 | The real `deskd serve --stdio` over its pipes against fake-dockerd: hello, snapshot, an event, a log stream, an exec round trip | `case_agent_16_deskd_binary_fake_dockerd` |
| CASE-AGENT-17 | The `deskd` binary: `--version`, an unknown command exits 2 with a plain message, EOF on stdin exits 0 | `case_agent_17_deskd_cli` |
| CASE-AGENT-18 | Host numbers: `/proc` text parsers (memory, CPU, load) and `df` output | `case_agent_18_host_metrics_parsers` |

Also: `case_agent_11b_pending_calls_fail_when_the_stream_ends` (CASE-AGENT-11: a call waiting when the stream ends fails with "The connection to the agent closed").
| CASE-AGENT-19 | `operations.start {request}` answers `{id}` over the protocol; the `machines.*` reads (details, config, usage, version, logs, process) answer or say the host has no Colima | `case_agent_19_start_operation_and_machine_reads` |
| CASE-AGENT-20 | deskd serves `operations.start` through `ops::OpsHost::start` (a machine start ends in the queue; a missing machine fails at once; a host with no operation host says unsupported) and the machine reads | `case_agent_20_deskd_starts_operations_and_reads_machines` |
