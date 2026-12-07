# Test cases: menu bar

Folders: FeatureMenuBarTests

Test names start with the case id (`CASE_MBR_<nn>_`, the lint's form of `menubar-S<nn>`).

| Id | Title | Priority | Test name |
|---|---|---|---|
| CASE-MBR-01 (menubar-S01) | Icon running when a machine runs | P0 | `MenuBarFeatureTests.CASE_MBR_01_iconRunning` |
| CASE-MBR-02 (menubar-S02) | Icon changing while starting or stopping | P0 | `MenuBarFeatureTests.CASE_MBR_02_iconChanging` |
| CASE-MBR-03 (menubar-S03) | Icon stopped when none runs | P0 | `MenuBarFeatureTests.CASE_MBR_03_iconStopped` |
| CASE-MBR-04 (menubar-S04) | Icon error on error or failure | P0 | `MenuBarFeatureTests.CASE_MBR_04_iconError` |
| CASE-MBR-05 (menubar-S05) | One row per machine with state word | P0 | `MenuBarFeatureTests.CASE_MBR_05_rowsPerMachine` |
| CASE-MBR-06 (menubar-S06) | Start a stopped machine | P0 | `MenuBarFeatureTests.CASE_MBR_06_startMachine` |
| CASE-MBR-07 (menubar-S07) | Stop a running machine | P0 | `MenuBarFeatureTests.CASE_MBR_07_stopMachine` |
| CASE-MBR-08 (menubar-S08) | Busy row has no item | P1 | `MenuBarFeatureTests.CASE_MBR_08_busyRowHasNoItem` |
| CASE-MBR-09 (menubar-S09) | Failed start or stop shows the problem | P0 | `MenuBarFeatureTests.CASE_MBR_09_failureShowsError` |
| CASE-MBR-10 (menubar-S10) | Menu loads machines on open | P0 | `MenuBarFeatureTests.CASE_MBR_10_loadsOnAppear`, `CASE_MBR_10_reloadsOnEveryOpen`, `CASE_MBR_10_operationChangeReloads` |
| CASE-MBR-11 (menubar-S11) | No machines yet | P1 | `MenuBarFeatureTests.CASE_MBR_11_emptyList` |
| CASE-MBR-12 (menubar-S12) | Colima not installed | P1 | `MenuBarFeatureTests.CASE_MBR_12_notInstalled` |
| CASE-MBR-13 (menubar-S13) | List cannot be read, Try Again | P1 | `MenuBarFeatureTests.CASE_MBR_13_loadFailsAndRetries` |
| CASE-MBR-14 (menubar-S14) | Long names and many machines | P2 | `MenuBarFeatureTests.CASE_MBR_14_manyRowsCapped` |
| CASE-MBR-15 (menubar-S15) | Open Colima Desk | P0 | `MenuBarFeatureTests.CASE_MBR_15_openAsksForWindow` |
| CASE-MBR-16 (menubar-S16) | Settings opens the Settings page | P0 | `MenuBarFeatureTests.CASE_MBR_16_settingsOpensPage` |
| CASE-MBR-17 (menubar-S17) | Quit asks once when machines run | P0 | `MenuBarFeatureTests.CASE_MBR_17_quitAsksWhenRunning` |
| CASE-MBR-18 (menubar-S18) | Quit does not ask when nothing runs | P0 | `MenuBarFeatureTests.CASE_MBR_18_quitSkipsQuestion` |
| CASE-MBR-19 (menubar-S19) | Dock icon only while a window is open | P0 | `MenuBarFeatureTests.CASE_MBR_19_dockPolicy` |
| CASE-MBR-20 (menubar-S17) | Quit asks while a machine is starting or stopping | P1 | `MenuBarFeatureTests.CASE_MBR_20_quitAsksWhileAMachineChanges` |
| CASE-MBR-21 (menubar-S17) | Quit reads the machines first (outside stop or start) | P1 | `CASE_MBR_21_quitReadsTheMachinesFirst` |
| CASE-MBR-22 (menubar-S17) | The menu reads the machines on a timer; the icon follows | P1 | `CASE_MBR_22_pollsTheMachines` |
| CASE-MBR-23 (menubar-S17) | A stop that never ends is cut at a minute and says so | P1 | `CASE_MBR_23_quitStopTimesOut` |
| CASE-MBR-24 (menubar-S10) | Opening the menu on a failure keeps it shown while the machines are read again | P2 | `CASE_MBR_24_openingOnAFailureKeepsItShown` |
| CASE-MBR-25 (menubar-S03) | The header says "Colima not installed" when it is missing (machine-ux A2, M40) | P1 | `CASE_MBR_25_headerWords` |
| CASE-MBR-26 (menubar-S20) | A create shows "work · Creating… 1:12" and the changing icon (M20) | P0 | `CASE_MBR_26_createShows` |
| CASE-MBR-27 (menubar-S21) | Context ▸ lists the running machines, docker's checked, "Another Docker app" when not Colima; picking one switches (M27) | P0 | `CASE_MBR_27_contextSubmenu` |
| CASE-MBR-28 (menubar-S22) | No machine: Create Default Machine… makes the recommended machine, activated, and opens the window (M03) | P1 | `CASE_MBR_28_createDefaultMachine` |
| CASE-MBR-29 (menubar-S01) | The status icon is the brand kit's llama template (18 x 18, template), not the old container; stopped draws it faint (owner review 6, T8) | P1 | `CASE_MBR_29_iconIsTheBrandLlama` |
