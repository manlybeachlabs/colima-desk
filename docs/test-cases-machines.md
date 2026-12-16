# Test cases: Machines page

Test names start with the case id. Reducer tests use `TestStore`; snapshot surfaces are listed in `Sources/FeatureMachines/Surfaces.swift`.

Folders: Sources/FeatureMachines/List Sources/FeatureMachines/Detail Tests/FeatureMachinesTests

| Id (spec scenario machines-Snn) | Title | Priority | Test name |
|---|---|---|---|
| CASE-MCH-01 | Loading state | P1 | `MachinesListTests.CASE_MCH_01_S01_loadingState` |
| CASE-MCH-02 | Rows show facts, badge and Docker context marker | P0 | `MachinesListTests.CASE_MCH_02_S02_rowsShowFacts` |
| CASE-MCH-03 | Empty list | P1 | `MachinesListTests.CASE_MCH_03_S03_emptyList` |
| CASE-MCH-04 | Colima not installed | P1 | `MachinesListTests.CASE_MCH_04_S04_notInstalled` |
| CASE-MCH-05 | Error and Try Again | P0 | `MachinesListTests.CASE_MCH_05_S05_errorAndRetry` |
| CASE-MCH-06 | Select shows detail and shared selection | P0 | `MachinesListTests.CASE_MCH_06_S06_selectShowsDetail` |
| CASE-MCH-07 | Start shows progress | P0 | `MachinesListTests.CASE_MCH_07_S07_startShowsProgress` |
| CASE-MCH-08 | Stop; Start pressed while the stop runs is queued behind it | P0 | `MachinesListTests.CASE_MCH_08_S08_stop`, `MachinesListTests.CASE_MCH_08_S08_startQueuedBehindStop` |
| CASE-MCH-09 | Restart | P0 | `MachinesListTests.CASE_MCH_09_S09_restart` |
| CASE-MCH-10 | Delete confirm keeps data | P0 | `MachinesListTests.CASE_MCH_10_S10_deleteKeepsData` |
| CASE-MCH-11 | Delete with data | P0 | `MachinesListTests.CASE_MCH_11_S11_deleteWithData` |
| CASE-MCH-12 | Cancel delete | P1 | `MachinesListTests.CASE_MCH_12_S12_cancelDelete` |
| CASE-MCH-13 | Failed action shows error; a failed stop offers Force Stop (MachinesClient.forceStop) | P0 | `MachinesListTests.CASE_MCH_13_S13_failedAction`, `MachinesListTests.CASE_MCH_13_S13_forceStopAfterFailedStop` |
| CASE-MCH-14 | Info loads config, usage and sockets | P0 | `MachinesDetailTests.CASE_MCH_14_S14_infoLoads` |
| CASE-MCH-15 | Terminal opens a session (the opener the reducer keeps feeds a TerminalModel) | P0 | `MachinesDetailTests.CASE_MCH_15_S15_terminalOpens` |
| CASE-MCH-16 | Terminal input, output and end | P1 | `MachinesDetailTests.CASE_MCH_16_S16_terminalInputAndEnd` |
| CASE-MCH-17 | Terminal of a stopped machine | P1 | `MachinesDetailTests.CASE_MCH_17_S17_terminalStopped` |
| CASE-MCH-18 | New Machine and Edit ask for the sheet | P0 | `MachinesListTests.CASE_MCH_18_S18_sheetRequests` |
| CASE-MCH-19 | Many rows, long names and Show Containers | P2 | `MachinesListTests.CASE_MCH_19_S19_manyRowsAndJump` |
| CASE-MCH-20 | Operation updates change rows (fake world, end to end) | P1 | `MachinesListTests.CASE_MCH_20_S20_operationsOnFakeWorld` |
| CASE-MCH-21 | The terminal's opener comes from the ExecClient dependency | P1 | `MachinesDetailTests.CASE_MCH_21_S15_openerIsDependency` |
| CASE-MCH-22 | Leaving the page ends the operations stream | P1 | `MachinesListTests.CASE_MCH_22_S20_leavingStopsUpdates` |
| CASE-MCH-23 | Arrow keys move the selection | P1 | `MachinesListTests.CASE_MCH_23_S06_keyboardSelection` |
| CASE-MCH-24 | The open page re-reads the list: an outside stop shows, a failed read keeps the list, leaving stops it | P1 | `MachinesListTests.CASE_MCH_24_S03_watchFollowsOutsideChanges` |
| CASE-MCH-25 | A failed start shows colima's message and a next step, never the raw logfmt line (L-30) | P1 | `MachinesListTests.CASE_MCH_25_S13_failedStartShowsMessageNotLogfmt` |
| CASE-MCH-60 | The sheet opened with a name (`new?name=default`) when there is no machine makes the machine docker's target (D-037) | P0 | `PrefilledSheetTests.CASE_MCH_60_firstMachineActivates` |
| CASE-MCH-61 | The sheet opened with a name when a machine exists leaves docker's target alone | P1 | `PrefilledSheetTests.CASE_MCH_61_laterMachineAsksLater` |
| CASE-MCH-30 | A create Colima does not list yet shows as a placeholder row "Creating…" | P0 | `CreateMachinesTests.CASE_MCH_30_placeholderRowForAnUnlistedCreate`, flow `machines-create-progress` |
| CASE-MCH-31 | Progress lines do not read the list again; only a new operation or a changed state does (ux-r1-create-12) | P0 | `CreateMachinesTests.CASE_MCH_31_progressLinesDoNotReloadTheList` |
| CASE-MCH-32 | The create is a background job of the app (no Hide; the sheet is closed at once): it outlives the sheet and the page view; the end says "<name> is ready" | P0 | `machines_s110_a_create_through_the_sheet_closes_it_at_once_runs_in_the_list_and_ends_in_a_toast`, `machines_s113_the_create_goes_on_and_the_clock_ticks_while_the_page_does_something_else`, `machines_s114_a_page_built_again_finds_the_row_of_a_create_that_is_still_running`, flow `machines-background` |
| CASE-MCH-33 | The first machine is created with docker commands on (D-037) | P0 | `CreateMachinesTests.CASE_MCH_33_firstMachineActivates` |
| CASE-MCH-34 | Stop and Delete cancels the operation, then deletes the partly made machine | P0 | `machines_s115_cancel_on_the_creating_machine_asks_first_then_stops_and_deletes_it` |
| CASE-MCH-35 | A failed create is a failed row (reason, Retry, Edit…); Retry deletes a leftover first, after asking | P0 | `machines_s111_a_failed_create_with_a_leftover_is_a_row_with_retry_that_deletes_it_first` |
| CASE-MCH-36 | A later machine asks before docker commands move: "work is running. docker commands in Terminal still go to default." [Use work] [Keep default] | P0 | `CreateMachinesTests.CASE_MCH_36_laterMachineAsksBeforeDockerMoves`, flow `machines-use-for-docker` |
| CASE-MCH-37 | The empty page explains Colima against Docker Desktop and OrbStack; Create Default Machine is one click with the recommended settings | P0 | `CreateMachinesTests.CASE_MCH_37_emptyPageCreatesTheDefaultMachine`, flow `machines-create-default` |
| CASE-MCH-39 | While an operation runs the row says the step and the time so far ("Starting Docker… 0:42"), ticking each second | P1 | `CreateMachinesTests.CASE_MCH_39_rowTimeTicks` |
| CASE-MCH-38 | The row selection stays on the page; Show Containers changes the machine other pages show | P1 | `CreateMachinesTests.CASE_MCH_38_selectionStaysOnThePage` |
| CASE-MCH-62 | One-click create: the new row is selected at once and its detail is the step view (download, machine, Docker, docker commands) with the time from the press and Cancel…, never the Info table of a machine that does not exist yet; the header says "1 machine · creating default" | P0 | `CreateMachinesTests.CASE_MCH_62_oneClickCreateShowsStepsInTheDetailAtOnce`, flow `machines-create-default-steps`, surface `machines.creating-download` |
| CASE-MCH-63 | The download shows its amount measured from Colima's cache ("Downloading the Linux image · 120 of about 330 MB", determinate bar; row "Downloading 120 MB"); a stripe when no file grows | P0 | `CreateMachinesTests.CASE_MCH_63_downloadAmountInTheStepsAndTheRow`, flow `machines-create-default-steps` |
| CASE-MCH-64 | At Colima's `done` the row reads Running with its facts once, the header counts it running and the detail is the normal one, before the command closes | P0 | `CreateMachinesTests.CASE_MCH_64_runningAtColimasDone`, surface `machines.creating-done-edge` |
| CASE-MCH-65 | While creating, rows and the step view show the config being created (100 GB), never Colima's early report | P1 | `CreateMachinesTests.CASE_MCH_65_whileCreatingTheConfigNotColimasEarlyReport`, surface `machines.creating-vm` |
| CASE-MCH-66 | Cancel… in the detail's step view asks "Stop creating default?"; Stop and Delete cancels the create | P0 | `CreateMachinesTests.CASE_MCH_66_cancelFromTheDetailStepView` |
| CASE-MCH-67 | The row's step words are short (≤ 26 characters, whole at 1280 px); the full sentence is in the step view | P1 | `CreateMachinesTests.CASE_MCH_67_rowStepWordsAreShort` |
| CASE-MCH-68 | A one-click create that fails reads like the sheet: the failed step red, Colima's message alone, what to do, Try Again that asks about the partly made machine; a short toast | P0 | `CreateMachinesTests.CASE_MCH_68_oneClickCreateFailureLikeTheSheet`, flow `machines-create-default-fails`, surface `machines.creating-failed` |
| CASE-MCH-69 | A double-click on a stopped machine's row starts it (OrbStack's double-click to start) | P1 | `CreateMachinesTests.CASE_MCH_69_doubleClickStartsAStoppedMachine` |
| CASE-MCH-70 | The Logs tab shows the machine's log files (Colima, Lima, boot console), read only, read again every 2 s while it shows | P2 | `MachinesDetailTests.CASE_MCH_70_logsTabFollowsTheFiles`, flow `machines-logs`, surface `machines.logs` |
| CASE-MCH-85 | The Stats tab reads the machine's process every 2 s while it shows: CPU from two readings, memory, inside disk every fifth reading; leaving the tab or a stopped machine stops the reads and clears the charts | P1 | `MachinesDetailTests.CASE_MCH_85_statsTabReadsTheMachineProcess`, flow `machines-stats`, surface `machines.stats` |
| CASE-MCH-86 | Stats: a process that cannot be read says so in plain words; another pid starts a new line; a stopped machine reads "Start default to see its usage" with Start | P1 | `MachinesDetailTests.CASE_MCH_86_statsTabMissingProcessAndNewPid`, flow `machines-stats`, surface `machines.stats-stopped` |
| CASE-MCH-87 | A busy row shows no badges and its line (step and time) fits the 352 column beside the status word, measured for every step; no label ends in two ellipses (machines-S31) | P1 | `PolishR2MachinesTests.CASE_MCH_87_busyRowLineKeepsItsRoom`, surface `machines.creating-vm` |
| CASE-MCH-88 | No address reads "–" with no copy button; an address keeps its copy button (machines-S32) | P1 | `PolishR2MachinesTests.CASE_MCH_88_noAddressReadsDash`, flow `machines`, surface `machines.info-no-address` |
| CASE-MCH-89 | Memory in use under 1 GB reads MB on Stats, its axis, inside and Info; "now" ends inside the chart (machines-S33) | P1 | `PolishR2MachinesTests.CASE_MCH_89_memoryInUseReadsMB`, `PolishR2Tests.memoryInUse`, `PolishR2Tests.timeLabelsStayInside`, surface `machines.stats-small-memory` |
| CASE-MCH-90 | Colima gone: the page shows first run's tool list; Install with Homebrew installs it and the page reads again into the empty page (machines-S04) | P0 | `PolishR2MachinesToolsTests.CASE_MCH_90_notInstalledShowsToolListAndInstalls`, flow `machines-no-colima-install`, surface `machines.not-installed` |
| CASE-MCH-91 | Step 4 "Set up docker commands" waits its turn while Docker starts (Colima makes the context then: one step runs at a time, never two spinners) and reads done "docker commands use default" for 0.6 s after Colima's done before the running machine shows, with no Cancel… then; a create that does not take docker switches at once (EV3-01, EV4-01) | P1 | `CreateMachinesTests.CASE_MCH_91_dockerCommandsStepWaitsThenDoneBeforeTheSwitch`, `OperationStepsTests.dockerCommandsWaitsItsTurnAndOnlyWhenPlanned`, flow `machines-create-step4` |
| CASE-MCH-92 | The Edit sheet of a running machine that turns Kubernetes on or off asks the one notice; Cancel keeps the sheet as it was; Turn On hands the edit to the page (machines-S34) | P0 | `KubernetesSwitchMachinesTests.CASE_MCH_92_editSheetAsksTheKubernetesNoticeFirst`, surface `machines.sheet-kubernetes-notice` |
| CASE-MCH-93 | Info row Turn Off…: the off notice, Cancel changes nothing, Turn Off edits with the other settings kept, toast "Kubernetes is off for default" (machines-S34) | P0 | `KubernetesSwitchMachinesTests.CASE_MCH_93_infoRowTurnsKubernetesOffAfterTheNotice`, flow `machines-kubernetes-on` |
| CASE-MCH-94 | Restarting for Kubernetes shows the real steps (restart, Download Kubernetes with "42 of about 240 MB", start), never the Linux image; the pages' line names why (machines-S34) | P0 | `KubernetesSwitchMachinesTests.CASE_MCH_94_restartForKubernetesShowsTheRealSteps`, surface `machines.restarting-kubernetes`, flow `machines-kubernetes-on` |
| CASE-MCH-95 | The docker banner names the other app, says Use default / Not now (never "Keep current"), remembers Not now per machine, never shows for docker's target (machines-S35) | P0 | `KubernetesSwitchMachinesTests.CASE_MCH_95_dockerBannerNamesTheOtherAppAndRemembersNotNow`, surface `machines.use-for-docker-orbstack` |
| CASE-MCH-96 | Linux without Colima: the page tells the shell (`Delegate::ColimaAvailable(false)`) and says how to add Colima, no Homebrew button (machines-S36) | P0 | `machines_s04_the_shell_is_told_colima_is_missing`, `machines_s36_linux_without_colima_hides_the_group`, surface `machines.not-installed` |
| CASE-MCH-97 | A row's context menu offers the row's actions by state (machines-S37) | P1 | `machines_s37_context_menu_by_state` |

## Rust (desk_state, desk_ui): one row per spec scenario

| Id | Title | Priority | Test name |
|---|---|---|---|
| machines-S01 | Loading | P1 | `machines_s01_*` |
| machines-S02 | Rows and first selected | P1 | `machines_s02_*` |
| machines-S03 | Empty list | P1 | `machines_s03_*` |
| machines-S04 | Colima not installed | P1 | `machines_s04_*` |
| machines-S05 | List cannot be read | P1 | `machines_s05_*` |
| machines-S06 | Selecting and arrow keys | P1 | `machines_s06_*` |
| machines-S07 | Start shows progress | P1 | `machines_s07_*` |
| machines-S08 | Stop | P1 | `machines_s08_*` |
| machines-S09 | Restart | P1 | `machines_s09_*` |
| machines-S10 | Delete keeps the data | P1 | `machines_s10_*` |
| machines-S11 | Delete with data | P1 | `machines_s11_*` |
| machines-S12 | Cancel delete | P1 | `machines_s12_*` |
| machines-S13 | Failed action in Colima's words | P1 | `machines_s13_*` |
| machines-S14 | Info | P1 | `machines_s14_*` |
| machines-S15 | Terminal opens | P1 | `machines_s15_*` |
| machines-S16 | Terminal input and end | P1 | `machines_s16_*` |
| machines-S17 | Terminal of a stopped machine | P1 | `machines_s17_*` |
| machines-S18 | New and Edit open the sheet | P1 | `machines_s18_*` |
| machines-S19 | Show Containers | P1 | `machines_s19_*` |
| machines-S20 | Leaving stops live reads | P1 | `machines_s20_*` |
| machines-S21 | A create shows its steps | P1 | `machines_s21_*` |
| machines-S30 | Stats | P1 | `machines_s30_*` |
| machines-S34 | Kubernetes notice | P1 | `machines_s34_*` |
| machines-S35 | One machine is never asked which docker to keep (R07 old-7) | P0 | `machines_s35_*` |
| machines-S36 | Linux without Colima | P1 | `machines_s36_*` |
| machines-S37 | Context menu | P1 | `machines_s37_*` |
| machines-S151 | Edit… on a failed create reopens the sheet with what was typed; Dismiss takes the row away | P1 | `machines_s151_edit_on_a_failed_create_reopens_the_sheet_with_what_was_typed_and_dismiss_takes_the_row_away` |
