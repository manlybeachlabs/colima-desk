# Test cases: Machines page

Test names start with the case id. Reducer tests use `TestStore`; snapshot surfaces are listed in `Sources/FeatureMachines/Surfaces.swift`.

Folders: Sources/FeatureMachines/List Sources/FeatureMachines/Detail Tests/FeatureMachinesTests

| Id | Title | Priority | Test name |
|---|---|---|---|
| machines-S01 | Loading state | P1 | `MachinesListTests.S01_loadingState` |
| machines-S02 | Rows show facts, badge and Docker context marker | P0 | `MachinesListTests.S02_rowsShowFacts` |
| machines-S03 | Empty list | P1 | `MachinesListTests.S03_emptyList` |
| machines-S04 | Colima not installed | P1 | `MachinesListTests.S04_notInstalled` |
| machines-S05 | Error and Try Again | P0 | `MachinesListTests.S05_errorAndRetry` |
| machines-S06 | Select shows detail and shared selection | P0 | `MachinesListTests.S06_selectShowsDetail` |
| machines-S07 | Start shows progress | P0 | `MachinesListTests.S07_startShowsProgress` |
| machines-S08 | Stop | P0 | `MachinesListTests.S08_stop` |
| machines-S09 | Restart | P0 | `MachinesListTests.S09_restart` |
| machines-S10 | Delete confirm keeps data | P0 | `MachinesListTests.S10_deleteKeepsData` |
| machines-S11 | Delete with data | P0 | `MachinesListTests.S11_deleteWithData` |
| machines-S12 | Cancel delete | P1 | `MachinesListTests.S12_cancelDelete` |
| machines-S13 | Failed action shows error | P0 | `MachinesListTests.S13_failedAction` |
| machines-S14 | Info loads config, usage and sockets | P0 | `MachinesDetailTests.S14_infoLoads` |
| machines-S15 | Terminal opens a session | P0 | `MachinesDetailTests.S15_terminalOpens` |
| machines-S16 | Terminal input, output and end | P1 | `MachinesDetailTests.S16_terminalInputAndEnd` |
| machines-S17 | Terminal of a stopped machine | P1 | `MachinesDetailTests.S17_terminalStopped` |
| machines-S18 | New Machine and Edit ask for the sheet | P0 | `MachinesListTests.S18_sheetRequests` |
| machines-S19 | Many rows, long names and Show Containers | P2 | `MachinesListTests.S19_manyRowsAndJump` |
| machines-S20 | Operation updates change rows (fake world, end to end) | P1 | `MachinesListTests.S20_operationsOnFakeWorld` |
