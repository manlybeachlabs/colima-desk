# Test cases: the backend

Test names start with the case id (`CASE_BKD_<n>_...`). Spec: [spec-backend.md](spec-backend.md). Unit tests run the backend on
recorded fake ports (`Tests/DeskBackendTests/Support`); the integration case runs it on the fake Colima of FND-T3.

Folders: DeskBackendTests

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-BKD-01 | backend-S01 | Refresh lists every machine in order | P0 | `StoreTests.CASE_BKD_01_refreshListsMachines` |
| CASE-BKD-02 | backend-S02 | Running machine holds containers, images, volumes, networks | P0 | `StoreTests.CASE_BKD_02_runningMachineHoldsDockerObjects` |
| CASE-BKD-03 | backend-S03 | Stopped machine is empty with a problem | P0 | `StoreTests.CASE_BKD_03_stoppedMachineHasProblem` |
| CASE-BKD-04 | backend-S04 | Kubernetes machine holds pods | P1 | `StoreTests.CASE_BKD_04_kubernetesMachineHoldsPods` |
| CASE-BKD-05 | backend-S05 | Open window polls every few seconds | P0 | `PollerTests.CASE_BKD_05_openWindowPollsFast` |
| CASE-BKD-06 | backend-S06 | No window polls slowly | P1 | `PollerTests.CASE_BKD_06_noWindowPollsSlowly` |
| CASE-BKD-07 | backend-S07 | Running operation polls every second | P1 | `PollerTests.CASE_BKD_07_operationPollsEverySecond` |
| CASE-BKD-08 | backend-S08 | Event burst refreshes containers once | P0 | `PollerTests.CASE_BKD_08_eventBurstRefreshesOnce` |
| CASE-BKD-09 | backend-S09 | Broken event stream is followed again | P1 | `PollerTests.CASE_BKD_09_brokenEventStreamIsFollowedAgain` |
| CASE-BKD-10 | backend-S10 | Start shows progress and ends running | P0 | `OperationTests.CASE_BKD_10_startShowsProgressAndEndsRunning` |
| CASE-BKD-11 | backend-S11 | One operation at a time per machine | P0 | `OperationTests.CASE_BKD_11_oneOperationPerMachine` |
| CASE-BKD-12 | backend-S12 | Different machines run side by side | P1 | `OperationTests.CASE_BKD_12_machinesRunSideBySide` |
| CASE-BKD-13 | backend-S13 | Cancel a queued operation | P0 | `OperationTests.CASE_BKD_13_cancelQueuedNeverRuns` |
| CASE-BKD-14 | backend-S14 | Cancel a running operation | P0 | `OperationTests.CASE_BKD_14_cancelRunning` |
| CASE-BKD-15 | backend-S15 | Failed operation keeps the error | P0 | `OperationTests.CASE_BKD_15_failedOperationKeepsError` |
| CASE-BKD-16 | backend-S16 | Pull streams progress into the operation | P0 | `OperationTests.CASE_BKD_16_pullStreamsProgress` |
| CASE-BKD-17 | backend-S17 | Plain words and hints for common problems | P0 | `ErrorTests.CASE_BKD_17_commonProblems` |
| CASE-BKD-18 | backend-S18 | Adapter errors come out as DeskError | P0 | `ErrorTests.CASE_BKD_18_adapterErrorsAreWrapped` |
| CASE-BKD-19 | backend-S19 | Every live client answers over the ports | P0 | `LiveClientTests.CASE_BKD_19_*` (one test per client), `EngineFactsTests.CASE_BKD_19_*` |
| CASE-BKD-20 | backend-S10, S11 | Machine lifecycle allows only sensible operations | P1 | `LifecycleTests.CASE_BKD_20_*` |
| CASE-BKD-21 | backend-S08 | Single flight runs a refresh once per burst | P1 | `LifecycleTests.CASE_BKD_21_singleFlightCoalesces` |
| CASE-BKD-22 | backend-S01..S19 | Backend against the running fake Colima | P0 | `IntegrationTests.CASE_BKD_22_fakeColimaFlow` (skips unless the FND-T3 fakes are sourced) |
| CASE-BKD-23 | backend-S01 | `cdesk --help` lists every area, `--json` is global, tables align | P0 | `CDeskTests.CASE_BKD_23_*` |
| CASE-BKD-24 | backend-S19 | Stats of all containers follow containers that start or stop | P1 | `LiveClientTests.CASE_BKD_24_statsAllFollowsStartAndStop` |
| CASE-BKD-25 | backend-S10 | The create's download bytes move the download step and its bar, only while the download is the step; Colima's `done` finishes every step before the command ends | P0 | `OperationTests.CASE_BKD_25_downloadBytesAndTheDoneEdge` |
| CASE-BKD-26 | backend-S10 | Turning Kubernetes on: the k3s lines move Download Kubernetes, the cache bytes count only while it runs, the edit carries its purpose | P0 | `OperationTests.CASE_BKD_26_kubernetesTurnOnStepsAndAmount` |

## The Rust backend (`crates/desk_core/src/backend`, BKD-001..003)

The same specs (`backend-S01..S19`) plus `docs/spec-targets.md` (reachability, polling per target), now per target and not only per
Colima machine. Test names start with the case id in lower case (`case_bkd_<nn>_…`); the tests are in the modules of
`crates/desk_core/src/backend/` and run on the scripted in-crate fake engine (`backend/testkit.rs`) and the `desk_fakes` world, never on
a real engine. Intervals in tests are milliseconds (`BackendConfig`), so every test finishes within a second or two.

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-BKD-30 | backend-S01, S02 | A refresh of a Docker target holds its containers, images, volumes and networks and the time of the refresh | P0 | `case_bkd_30_refresh_holds_the_docker_objects` |
| CASE-BKD-31 | backend-S03 | A stopped machine's store is empty and its problem reads "Machine work is not running" | P0 | `case_bkd_31_stopped_machine_has_a_problem` |
| CASE-BKD-32 | backend-S05, S06, S07 | Local targets poll every 3 s with a window, 30 s without, 1 s during an operation; remote ones 10 s and 60 s | P0 | `case_bkd_32_each_target_kind_polls_at_its_own_pace` |
| CASE-BKD-33 | backend-S08 | A burst of events refreshes the containers once | P0 | `case_bkd_33_event_burst_refreshes_once` |
| CASE-BKD-34 | backend-S09 | A broken event stream is followed again on a later poll | P1 | `case_bkd_34_broken_event_stream_is_followed_again` |
| CASE-BKD-35 | backend-S08 | Single flight runs a refresh once per burst and once more for callers that came during it | P1 | `case_bkd_35_single_flight_coalesces` |
| CASE-BKD-36 | backend-S11, S12 | Two operations on one target queue, one on another runs at once | P0 | `case_bkd_36_one_operation_per_target_others_side_by_side` |
| CASE-BKD-37 | backend-S10 | An operation shows its progress lines in order and ends succeeded with fraction 1 | P0 | `case_bkd_37_progress_lines_in_order_and_success` |
| CASE-BKD-38 | backend-S13 | Cancelling a queued operation means it never runs | P0 | `case_bkd_38_cancel_queued_never_runs` |
| CASE-BKD-39 | backend-S14 | Cancelling a running operation ends it cancelled and the caller hears "Cancelled" | P0 | `case_bkd_39_cancel_running` |
| CASE-BKD-40 | backend-S15 | A failed operation keeps the error and its hint; the caller gets the same error | P0 | `case_bkd_40_failed_operation_keeps_the_error` |
| CASE-BKD-41 | backend-S16 | A pull streams its progress into the operation and to the caller, then the images refresh | P0 | `case_bkd_41_pull_streams_progress_and_refreshes_images` |
| CASE-BKD-42 | backend-S17, S18 | Foreign errors read in plain words (no trailing period); a cancellation reads "Cancelled" | P0 | `case_bkd_42_errors_read_plainly` |
| CASE-BKD-43 | targets | A host that stops answering shows unreachable with the reason and the time it began, keeps that time while it stays down, and recovers alone | P0 | `case_bkd_43_unreachable_and_back` |
| CASE-BKD-44 | targets | The back-off doubles from 2 s to a cap of 60 s and starts over after a success | P0 | `case_bkd_44_backoff_doubles_to_a_cap` |
| CASE-BKD-45 | targets | An unreachable target never blocks the others | P0 | `case_bkd_45_unreachable_never_blocks_others` |
| CASE-BKD-46 | targets | The connection list shows the backend's reachability and last known container count | P1 | `case_bkd_46_connections_show_backend_reachability` |
| CASE-BKD-47 | backend-S10, S19 | `DeskClients::live`: machine start and image prune go through the queue; lists feed the store | P0 | `case_bkd_47_live_clients_use_the_queue_and_store` |
| CASE-BKD-48 | backend-S10..S15, targets | Two targets, one going unreachable and back, an operation with progress and a cancel, all at once | P0 | `case_bkd_48_two_targets_unreachable_and_back_with_operations` |
| CASE-BKD-49 | backend-S11 | A caller that drops a waiting or running operation frees the target for the next one | P1 | `case_bkd_49_dropped_operation_frees_the_target` |
| CASE-BKD-50 | backend-S10 | The live machines client refuses start on a running machine, stop on a stopped one, restart on a stopped one, a missing machine and a name that exists and a name the sheet would not allow, in the Swift words | P0 | `case_bkd_50_lifecycle_refusals_in_the_swift_words` |
| CASE-BKD-51 | backend-S10 | A machine call whose client has a runner shows the lines the command prints as the operation's progress and steps (a failure line is not progress) | P0 | `case_bkd_51_machine_operations_show_the_lines_the_command_prints` |
| CASE-BKD-52 | backend-S20 | A cluster unreachable with KubeAuthExpired and backing off: a test that answers makes the live connection list say reachable at once (no wait for the poller) and reads its lists; a failing test makes it unreachable; an unsaved connection's test leaves the store alone | P0 | `case_bkd_52_a_test_that_answers_is_the_reachability_at_once` |
| CASE-BKD-53 | backend-S21 | A Colima machine's state in the live connection list is Colima's own answer (`colima list`), never an older reading of the poller: running reads reachable, stopped reads not running, whatever the poller saw last (R07-4) | P0 | `case_bkd_53_a_machine_state_is_colimas_answer_not_an_older_poll` |
| CASE-BKD-54 | backend-S21 | A running machine whose Docker refuses (its socket there) reads as Docker not answering in the live connection list; a missing socket never overrides Colima's Running (r07 H3, containers-list-S64) | P0 | `case_bkd_54_a_running_machine_whose_docker_refuses_is_not_answering` |
