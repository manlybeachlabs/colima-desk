# Test cases: networks

Test names start with the case id. Reducer tests use `TestStore`; the empty-state words are value tests; every state also has a snapshot surface (`networks.*`).

| Id | Title | Priority | Test name |
|---|---|---|---|
| networks-S01 | List shows name, driver, subnet, attached count | P0 | `NetworksTests.S01_listRows` |
| networks-S02 | Loading state and refresh | P1 | `NetworksTests.S02_loadingAndRefresh` |
| networks-S03 | No machine or a stopped one: the engine-off state with Create or Start in place | P1 | `NetworksTests.S03_noMachine` |
| networks-S04 | Empty list | P1 | `NetworksTests.S04_emptyList` |
| networks-S05 | Load failure and retry | P0 | `NetworksTests.S05_failureAndRetry` |
| networks-S06 | Select shows details, select again hides | P0 | `NetworksTests.S06_selectShowsDetail` |
| networks-S07 | Attached containers and open container | P1 | `NetworksTests.S07_attachedContainers` |
| networks-S08 | Built-in networks cannot be deleted | P0 | `NetworksTests.S08_builtInNotDeletable` |
| networks-S09 | Delete confirmed removes | P0 | `NetworksTests.S09_deleteConfirmed` |
| networks-S10 | Delete cancelled keeps | P1 | `NetworksTests.S10_deleteCancelled` |
| networks-S11 | Delete in use refused | P0 | `NetworksTests.S11_deleteInUse` |
| networks-S12 | Create sheet name validation | P0 | `NetworksTests.S12_createValidation` |
| networks-S13 | Create adds and selects | P0 | `NetworksTests.S13_createSucceeds` |
| networks-S14 | Create failure stays in sheet | P1 | `NetworksTests.S14_createFails` |
| networks-S15 | Prune removes unused | P0 | `NetworksTests.S15_pruneRemoves` |
| networks-S16 | Prune with nothing | P1 | `NetworksTests.S16_pruneNothing` |
| networks-S17 | Copy id | P2 | `NetworksTests.S17_copyID` |
| networks-S18 | Filter the list | P1 | `NetworksTests.S18_filter` |
| networks-S19 | One engine-off voice on every page; shared empty state | P1 | `NetworksTests.S19_resourceEmptyStates` |
| networks-S20 | Menu items and the Delete key act on the page | P0 | `NetworksTests.networks_S20_menuCommandsAndDeleteKeyReachThePage` |
| networks-S21 | A machine that starts under the engine-off page fills it (engine state turns running) | P1 | `NetworksTests.networks_S21_noMachineLooksAgainUntilTheMachineRuns` |
| networks-S22 | Deleting a network with containers is blocked first; Show Container opens it (m3-rev-3-05) | P0 | `NetworksTests.networks_S22_blockedShowContainerOpensTheContainersPage` |
| networks-S23 | The machine stops under the open page: no error while Docker refuses, engine-off state once the shell sees the stop (m3-rev-3-01, r4-01) | P0 | `NetworksTests.networks_S23_machineStopsUnderTheOpenPage` |
| networks-S05 | Back on the page, an error of the same machine stays shown while it reads again | P2 | `NetworksTests.networks_S05_errorStaysShownWhileItReadsAgainOnShow` |
| networks-S24 | Start in place: Start default starts it; starting keeps the calm layout with the step line | P0 | `NetworksTests.networks_S24_startInPlace` |
| networks-S25 | A background reload never shows Loading (also over an error); unknown engine shows nothing | P0 | `NetworksTests.networks_S25_backgroundReloadNeverShowsLoading` |
| networks-S26 | The machines cannot be read (`.unavailable`): the page shows that error with Try Again (it reads the machines again), never nothing; while unknown an answer the page has shows | P0 | `NetworksEngineUnavailableTests.networks_S26_unavailableShowsTheMachinesError`, `networks_S26_unknownShowsNothingUntilThePageHasAnAnswer`, smoke `launch-error` |
| networks-S27 | Between Colima running and Docker answering the page keeps the starting state and asks again each second; 60 s of refusals is an error (T12, EV-01) | P0 | `NetworksTests.networks_S27_dockerGapKeepsTheStartingState`, smoke `networks-docker-gap` |
| networks-S28 | Sort menu: Name, Driver, Created; the same field again turns the direction round (parity N3) | P1 | `NetworksTests.networks_S28_sortMenu`, smoke `networks` |
| networks-S29 | Networks with no container under a folded "Unused" header at the end (bridge, host, none stay); the choice kept; a search shows the matches (owner's last notes, T2) | P1 | `networks_S29_unusedFolded`, flow `resources-inactive-fold`, surface `networks.list` |
| networks-S30 | New Network sheet: name, driver, subnet check (Rust) | P0 | `networks_s12_the_create_sheet_checks_the_name_and_the_subnet`, `networks_s13_creating_adds_the_network_and_selects_it` |
| networks-S31 | Built-in networks cannot be deleted (Rust) | P1 | `networks_s06_07_08_select_and_built_ins_cannot_be_deleted` |
