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
| CASE-MBR-27 (menubar-S21) | A machine's ">_" and its "Use for docker commands"; no other app or context listed (M27, T8) | P0 | `CASE_MBR_27_useForDockerCommands` |
| CASE-MBR-28 (menubar-S22) | No machine: Create Default Machine… makes the recommended machine, activated, and opens the window (M03) | P1 | `CASE_MBR_28_createDefaultMachine` |
| CASE-MBR-29 (menubar-S01) | The status icon is the brand kit's llama template (18 x 18, template), not the old container; stopped draws it faint (owner review 6, T8) | P1 | `CASE_MBR_29_iconIsTheBrandLlama` |
| CASE-MBR-30 (menubar-S24) | Containers grouped: one submenu per project, then per lone container; stopped and k8s_* left out | P0 | `MenuBarContainersTests.CASE_MBR_30_groupsByProject` |
| CASE-MBR-31 (menubar-S25) | Two running machines: a header and a group each; a stopped machine's containers not listed | P0 | `MenuBarContainersTests.CASE_MBR_31_twoMachinesGrouped` |
| CASE-MBR-32 (menubar-S26) | At most ten entries, then "N more in Colima Desk…" opens Containers | P1 | `MenuBarContainersTests.CASE_MBR_32_limitThenMore` |
| CASE-MBR-33 (menubar-S27) | Open in Browser: one item per published TCP port, https for 443 | P1 | `MenuBarContainersTests.CASE_MBR_33_portsOfAContainer` |
| CASE-MBR-34 (menubar-S29) | Nothing running says so; a machine not read yet does not | P1 | `MenuBarContainersTests.CASE_MBR_34_nothingRunning` |
| CASE-MBR-35 (menubar-S31, S32) | A machine's items by state; the Kubernetes line's words | P0 | `MenuBarContainersTests.CASE_MBR_35_machineItemsAndKubernetes` |
| CASE-MBR-36 (menubar-S30) | Opening reads the running machines' containers and pods | P0 | `MenuBarContainersTests.CASE_MBR_36_readsOnOpen` |
| CASE-MBR-37 (menubar-S30) | A slow or failed read keeps the last list with "Updating…" | P0 | `MenuBarContainersTests.CASE_MBR_37_slowEngineKeepsTheLastList` |
| CASE-MBR-38 (menubar-S27) | A container's Restart and Stop act at once, then read again | P0 | `MenuBarContainersTests.CASE_MBR_38_containerRestartAndStop` |
| CASE-MBR-39 (menubar-S28) | A project's Restart All and Stop All; a member's failure is said | P1 | `MenuBarContainersTests.CASE_MBR_39_projectActions` |
| CASE-MBR-40 (menubar-S27, S31, S32) | Logs, Terminal, Kubernetes and Open in Colima Desk open the window there | P0 | `MenuBarContainersTests.CASE_MBR_40_opensTheWindowThere` |
| CASE-MBR-41 (menubar-S33) | Stop on a machine with running containers asks; Restart; Stop with none goes at once | P0 | `MenuBarContainersTests.CASE_MBR_41_machineStopAsks` |
| CASE-MBR-43 (menubar-S34) | Check for Updates… near Settings… asks the updater (T10) | P1 | `MenuBarContainersTests.CASE_MBR_43_checkForUpdates` |
| CASE-MBR-42 (menubar-S24, T8) | busy-20 from the fake world: shop, blog, metrics and three lone ones; no other app named | P0 | `MenuBarContainersTests.CASE_MBR_42_busy20FromTheFakeWorld` |
| CASE-MBR-44 (menubar-S36) | Don't ask again with Also stop the machines: Quit saves Stop the machines (the other settings stay), stops, quits | P0 | `MenuBarFeatureTests.CASE_MBR_44_rememberWithStopSavesStop` |
| CASE-MBR-45 (menubar-S36) | Don't ask again with Also stop clear: Quit saves Keep them running before the app ends | P0 | `MenuBarFeatureTests.CASE_MBR_45_rememberWithoutStopSavesKeepRunning`; live flow `menubar-quit-remember` |
| CASE-MBR-46 (menubar-S36) | Cancel saves nothing and clears both boxes; Quit without the box saves nothing | P0 | `MenuBarFeatureTests.CASE_MBR_46_cancelSavesNothing`; live flow `menubar-quit-remember` |
| CASE-MBR-47 (menubar-S36) | Saved Keep them running: Quit ends the app at once, no question | P0 | `MenuBarFeatureTests.CASE_MBR_47_keepRunningQuitsAtOnce`; live flow `settings-quit-machines` |
| CASE-MBR-48 (menubar-S36) | Saved Stop the machines: the question opens stopping ("Stopping default…"), the app quits once they stop | P0 | `MenuBarFeatureTests.CASE_MBR_48_stopGoesToStoppingThenQuits`; `RootFeatureTests.CASE_ROOT_50_savedQuitChoice` |
| CASE-MBR-49 (menubar-S36) | Saved Stop the machines and the stop fails: Quit Anyway and Cancel, no quit by itself | P0 | `MenuBarFeatureTests.CASE_MBR_49_savedStopFailureShowsQuitAnyway` |
| CASE-MBR-50 (menubar-S36) | A machine starting or stopping asks whatever the saved choice | P0 | `MenuBarFeatureTests.CASE_MBR_50_changingMachineAsksDespiteTheChoice` |
| CASE-MBR-51 (menubar-S36) | Settings that cannot be read ask; Don't ask again then writes nothing over them | P1 | `MenuBarFeatureTests.CASE_MBR_51_failedSettingsReadAsks` |
| CASE-MBR-52 (menubar-S36) | The dialog's second box and its note; surfaces `menubar.quit-question-remember` and `menubar.quit-question-saved-stop` | P1 | `MenuBarFeatureTests.CASE_MBR_52_rememberBoxWordsAndSurfaces` |
| CASE-MBR-53 (menubar-S37) | The menu lists the saved connections (not the machines) with their state, favourites then recent, at most five, then Connection Manager…; a row opens its window, the item the manager | P0 | `menubar_s37_the_menu_lists_the_saved_connections_and_opens_them`, `menubar_s37_favourites_then_recent_and_the_manager_always` |
| CASE-MBR-54 (menubar-S38) | An update that is ready puts "Update Ready: Install and Relaunch…" first in the tray menu and the panel; pressing it opens the Software Update window at Ready; with none ready the item is gone | P0 | `menubar_s38_an_update_that_is_ready_is_the_first_item_and_opens_the_window`, `case_updr_31_*` in `crates/desk_ui/tests/menubar.rs` |
