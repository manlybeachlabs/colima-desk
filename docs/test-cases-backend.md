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
