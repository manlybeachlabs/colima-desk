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
