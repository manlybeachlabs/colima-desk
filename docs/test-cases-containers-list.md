# Test cases: containers list and Info tab

Spec: `docs/spec-containers-list.md`. Test names start with the case id (`CASE_CTRLIST_<n>_...`); the case `CASE-CTRLIST-<n>` covers scenario `containers-list-S<n>`. Reducer tests use `TestStore`; snapshots are the surfaces in `Sources/FeatureContainers/Surfaces.swift`.

Folders: FeatureContainersTests

| Id | Scenario | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-CTRLIST-01 | containers-list-S01 | Loads the list of the selected machine; subtitle counts running | P0 | `ListLoadTests.CASE_CTRLIST_01_loadsList` |
| CASE-CTRLIST-02 | containers-list-S02 | Groups by Compose project, loose below | P0 | `ListModelTests.CASE_CTRLIST_02_groupsAndLoose` |
| CASE-CTRLIST-03 | containers-list-S03 | Group folds and unfolds | P1 | `ListTests.CASE_CTRLIST_03_foldGroup` |
| CASE-CTRLIST-04 | containers-list-S04 | Row text and state tone | P1 | `ListModelTests.CASE_CTRLIST_04_rowTone` |
| CASE-CTRLIST-05 | containers-list-S05 | Search by name, image, project; no match | P0 | `ListModelTests.CASE_CTRLIST_05_search` |
| CASE-CTRLIST-06 | containers-list-S06 | Running filter hides stopped and empty groups | P0 | `ListModelTests.CASE_CTRLIST_06_runningFilter` |
| CASE-CTRLIST-07 | containers-list-S07 | Select shows detail with Info | P0 | `ListTests.CASE_CTRLIST_07_selectShowsDetail` |
| CASE-CTRLIST-08 | containers-list-S08 | Arrows move the selection and stop at the ends | P1 | `ListTests.CASE_CTRLIST_08_arrowsMove` |
| CASE-CTRLIST-09 | containers-list-S09 | Stop then start changes the fake world | P0 | `ListActionTests.CASE_CTRLIST_09_stopStart` |
| CASE-CTRLIST-10 | containers-list-S10 | Open port opens localhost URL; none without port | P1 | `ListActionTests.CASE_CTRLIST_10_openPort` |
| CASE-CTRLIST-11 | containers-list-S11 | Delete asks, removes, moves selection; cancel keeps | P0 | `ListActionTests.CASE_CTRLIST_11_deleteConfirm` |
| CASE-CTRLIST-12 | containers-list-S12 | Copy ID copies the full id and shows a toast; menu dims | P1 | `ListActionTests.CASE_CTRLIST_12_copyID` |
| CASE-CTRLIST-13 | containers-list-S13 | Group start, stop and delete go through projectAction / removeProject (one call per group) and toast the result; a member that fails is counted in the toast | P0 | `ListActionTests.CASE_CTRLIST_13_groupActions`, `ListActionTests.CASE_CTRLIST_13_groupActionMemberFails` |
| CASE-CTRLIST-14 | containers-list-S14 | Command-F focuses search; menu commands route | P2 | `ListTests.CASE_CTRLIST_14_findFocus` |
| CASE-CTRLIST-15 | containers-list-S15 | Empty, no machine and error states; Try Again | P0 | `ListLoadTests.CASE_CTRLIST_15_states` |
| CASE-CTRLIST-16 | containers-list-S16 | Failed action clears busy and shows the error | P1 | `ListActionTests.CASE_CTRLIST_16_actionFails` |
| CASE-CTRLIST-17 | containers-list-S17 | Tab bar switches tabs; group shows Info only | P1 | `InfoTests.CASE_CTRLIST_17_tabs` |
| CASE-CTRLIST-18 | containers-list-S18 | Info loads inspect details; copy | P0 | `InfoTests.CASE_CTRLIST_18_containerInfo` |
| CASE-CTRLIST-19 | containers-list-S19 | Group Info: Show in Finder, member select | P1 | `InfoTests.CASE_CTRLIST_19_groupInfo` |
| CASE-CTRLIST-20 | containers-list-S01 | Snapshot surfaces render every state | P2 | `ListSurfaceTests.CASE_CTRLIST_20_surfacesListed` |
| CASE-CTRLIST-21 | containers-list-S21 | Choosing another container keeps the tab, stops the old streams, opens the tab for the new one | P0 | `FixRoundTests.CASE_CTRLIST_21_switchKeepsTabAndStopsOldStreams` |
| CASE-CTRLIST-22 | containers-list-S22 | The list follows Docker events; a burst reloads once; hiding the page stops it | P1 | `FixRoundTests.CASE_CTRLIST_22_eventsReloadCoalesced` |
| CASE-CTRLIST-23 | containers-list-S23 | Logs menu items reach the open Logs tab only | P2 | `FixRoundTests.CASE_CTRLIST_23_logsMenuRouting` |
| CASE-CTRLIST-24 | containers-list-S24 | Terminal tab: sh, "Start the container first" with Try Again | P1 | `FixRoundTests.CASE_CTRLIST_24_terminalTab` |
| CASE-CTRLIST-25 | containers-list-S04 | Row 48 high, tile 28; group rows show the service | P1 | `FixRoundTests.CASE_CTRLIST_25_rowMetricsAndGroupNames` |
| CASE-CTRLIST-26 | containers-list-S25 | No Containers shortcut is a macOS default chord or a duplicate | P2 | `FixRoundTests.CASE_CTRLIST_26_noReservedChords` |
| CASE-CTRLIST-27 | containers-list-S01 | Logs surfaces are registered | P2 | `FixRoundTests.CASE_CTRLIST_27_logsSurfacesRegistered` |
| CASE-CTRLIST-28 | containers-list-S26 | Back on the page the list reloads; a machine that stopped meanwhile shows the stopped notice | P0 | `FixRoundTests.CASE_CTRLIST_28_returningToThePageReloads` |
| CASE-CTRLIST-29 | containers-list-S27 | A machine chosen while the page was hidden shows its own list | P0 | `FixRoundTests.CASE_CTRLIST_29_machineChangedWhileHidden` |
| CASE-CTRLIST-30 | containers-list-S28 | The events stream ending (machine stopped from outside) reloads the list at once and again before each reconnect | P0 | `FixRoundTests.CASE_CTRLIST_30_streamEndReloads` |
| CASE-CTRLIST-31 | containers-list-S22 | A Docker event stream that ends (the machine stopped under the app) reads the list again after the reconnect wait | P1 | `FixRoundTests.CASE_CTRLIST_31_streamEndReloadsTheList` |
| CASE-CTRLIST-40 | containers-list-S01 | A filled surface stays filled when shown (the sheet never shows Loading on a loaded page) | P1 | `SurfaceLoadedTests.CASE_CTRLIST_40_filledSurfaceStaysFilledOnShow` |
| CASE-CTRLIST-41 | containers-list-S29 | A paused row offers Resume and Stop, never Start | P0 | `PausedTests.CASE_CTRLIST_41_pausedRowOffersResume` |
| CASE-CTRLIST-42 | containers-list-S29 | Pause and Resume in the Container menu act on the selected container | P1 | `PausedTests.CASE_CTRLIST_42_pauseAndResumeFromTheMenu` |
| CASE-CTRLIST-43 | containers-list-S30 | A failed action's toast carries the recovery | P1 | `PausedTests.CASE_CTRLIST_43_failedActionToastShowsTheRecovery` |
| CASE-CTRLIST-44 | containers-list-S31 | With no machine the page says why (Colima missing or failing), with Try Again | P1 | `NoMachineTests.CASE_CTRLIST_44_noMachineSaysWhy` |
| CASE-CTRLIST-45 | containers-list-S31 | The no-colima and machines-error surfaces exist | P2 | `NoMachineTests.CASE_CTRLIST_45_noMachineSurfacesExist` |
| CASE-CTRLIST-46 | containers-list-S32 | A machine that is still stopping shows Stopping…, a stopped one Machine is stopped | P1 | `NoMachineTests.CASE_CTRLIST_46_stoppingMachineSaysStopping` |
| CASE-CTRLIST-47 | containers-list-S33 | Outline numbers: child icon +13, pitch 48, slots 24 apart ending 20 from the edge, 15/13 pt type | P1 | `OutlineTests.CASE_CTRLIST_47_outlineMetrics` |
| CASE-CTRLIST-48 | containers-list-S33 | A project's state button keeps its slot; trailing count running/all | P1 | `OutlineTests.CASE_CTRLIST_48_projectSlotAndCount` |
| CASE-CTRLIST-49 | containers-list-S34 | Members sorted by service then replica | P2 | `OutlineTests.CASE_CTRLIST_49_membersSorted` |
| CASE-CTRLIST-50 | containers-list-S33 | Paused and Unhealthy in the second line; icon colours stable per name | P2 | `OutlineTests.CASE_CTRLIST_50_secondLineAndHue` |
| CASE-CTRLIST-51 | containers-list-S34 | Folding a project with a selected member selects the project | P2 | `OutlineTests.CASE_CTRLIST_51_foldSelectsParent` |
| CASE-CTRLIST-52 | containers-list-S34 | Folds kept per machine | P2 | `OutlineTests.CASE_CTRLIST_52_foldKeptPerMachine` |
| CASE-CTRLIST-53 | containers-list-S35 | A project's Logs read every member; the project menu's Logs opens the tab | P1 | `OutlineTests.CASE_CTRLIST_53_projectLogsReadEveryMember` |
| CASE-CTRLIST-54 | containers-list-S35 | Combined lines merge by time with the service prefix; service filter | P1 | `OutlineTests.CASE_CTRLIST_54_combinedLinesMergeByTime` |
| CASE-CTRLIST-55 | containers-list-S37 | A selected container removed outside: the detail says it was removed | P2 | `OutlineTests.CASE_CTRLIST_55_removedUnderYou` |
| CASE-CTRLIST-56 | containers-list-S36 | Right-click Copy Name, Copy Image, docker run Command, Logs tab, Ports entries | P1 | `OutlineTests.CASE_CTRLIST_56_menuCopyAndTabs` |
| CASE-CTRLIST-57 | containers-list-S38 | Empty while docker commands go elsewhere: not-target words, Use work switches the context, subtitle names the machine | P1 | `TargetTests.CASE_CTRLIST_57_emptyNotTarget` |
| CASE-CTRLIST-58 | containers-list-S39 | Engine off: Start starts the named machine; Show work switches the page | P1 | `TargetTests.CASE_CTRLIST_58_engineOffStart` |
| CASE-CTRLIST-59 | containers-list-S39 | Loading only after 300 ms from nothing; the engine-off state follows the shell for the picked machine | P1 | `NoFlashTests.CASE_CTRLIST_59_loadingOnlyAfter300ms` |
| CASE-CTRLIST-60 | containers-list-S39 | Docker unreachable while the machine stops under the page: no error screen in the 10 s grace, the stopped state once Colima says so | P1 | `UnreachableTests.CASE_CTRLIST_60_unreachableWhileStoppingIsQuiet` |
| CASE-CTRLIST-61 | containers-list-S40 | New Container from +, ⌘N and the empty state on the picked machine; its result selects the row with the toast, Create & Start opens Logs | P1 | `NewContainerEntryTests.CASE_CTRLIST_61_newContainerEntryAndResult` |
| CASE-CTRLIST-62 | containers-list-S39 | The page's own "not running" read shows nothing while the shell says unknown (start on open deciding); starting and running come from the shell (T12) | P0 | `ShellUnknownTests.CASE_CTRLIST_62_notRunningWhileShellUnknownShowsNothing` |
| CASE-CTRLIST-63 | containers-list-S41 | Colima says running before Docker answers: the starting state with the step and time stays, the list follows (T12) | P0 | `RoundTwoTests.CASE_CTRLIST_63_dockerComingUpKeepsStarting` |
| CASE-CTRLIST-64 | containers-list-S41 | Colima saying stopped ends the starting state at once | P1 | `RoundTwoTests.CASE_CTRLIST_64_stopEndsTheStartingState` |
| CASE-CTRLIST-65 | containers-list-S42 | A colour per Compose project from its name (compose-3 all differ; the reference's two keep theirs) | P1 | `RoundTwoTests.CASE_CTRLIST_65_projectColoursDiffer` |
| CASE-CTRLIST-66 | containers-list-S45 | Folds go to the app's settings suite, never the standard domain | P1 | `RoundTwoTests.CASE_CTRLIST_66_foldsInTheSettingsSuite` |
| CASE-CTRLIST-67 | containers-list-S43 | Sort by name, status, created; show all, running, stopped | P1 | `RoundTwoTests.CASE_CTRLIST_67_sortAndFilter` |
| CASE-CTRLIST-68 | containers-list-S43 | The menu's sort and filter reach the page's order | P1 | `RoundTwoTests.CASE_CTRLIST_68_sortChangesTheOrder` |
| CASE-CTRLIST-69 | containers-list-S44 | Select All selects every row; Delete asks once for all; the list empties | P1 | `RoundTwoTests.CASE_CTRLIST_69_selectAllDeleteAsksOnce` |
| CASE-CTRLIST-70 | containers-list-S44 | ⌘-click adds and removes rows; Delete Immediately asks nothing; a click selects one row | P1 | `RoundTwoTests.CASE_CTRLIST_70_commandClickAndDeleteImmediately`, `CASE_CTRLIST_70_accessibilityPressNeverCommandClicks` (⌘ counts only on the click's own mouse event: an Accessibility press is a plain click; flow containers-list step 20) |
| CASE-CTRLIST-71 | containers-list-S46 | The app's helper containers (label cx.castle.colima-desk.helper) are never a row, a count or a group member | P0 | `RoundTwoTests.CASE_CTRLIST_71_helperContainersHidden` |
| CASE-CTRLIST-72 | containers-list-S47 | The empty list offers Migrate from Docker Desktop… when Docker Desktop is on the Mac; it opens the Migrate sheet | P1 | `RoundTwoTests.CASE_CTRLIST_72_emptyStateOffersMigrate`, flow `containers-empty-migrate` |
| CASE-CTRLIST-73 | containers-list-S48 | Active first; stopped containers, projects with nothing running (folded) and Kubernetes' own k8s_* containers under one folded "Stopped" header with the count (owner's last notes, T2) | P0 | `InactiveFoldTests.CASE_CTRLIST_73_activeFirstInactiveFolded`, `CASE_CTRLIST_02_groupsAndLoose`, surfaces `containers.list`, `containers.inactive-open`, `containers.inactive-none-active`, `containers.inactive-project`, flows `containers-inactive-fold`, `containers-inactive-fold-dark` |
| CASE-CTRLIST-74 | containers-list-S48 | One press shows the fold, another folds it (the selection inside goes); the choice is kept in the app's settings and read again after a relaunch | P1 | `InactiveFoldTests.CASE_CTRLIST_74_foldRemembered`, flow `containers-inactive-fold` |
| CASE-CTRLIST-75 | containers-list-S48 | A search shows its matches inside the fold (the fold opens while searching), the Stopped filter too; the choice is untouched | P1 | `InactiveFoldTests.CASE_CTRLIST_75_searchOpensTheFold`, flow `containers-inactive-fold` |
| CASE-CTRLIST-76 | containers-list-S49 | Shift selects a range, Ctrl toggles, a click selects one; the detail counts them | P1 | `desk_state::containers` reducer tests `case_ctrlist_76_*`, pictures, flow `containers-main` |
| CASE-CTRLIST-77 | containers-list-S50 | Stop, start, restart, pause, kill act on the fake world, one, many and a project; paused offers Resume | P1 | `desk_state::containers` reducer tests `case_ctrlist_77_*`, pictures, flow `containers-main` |
| CASE-CTRLIST-78 | containers-list-S51 | The remove question names the host of an SSH target and counts the containers | P1 | `desk_state::containers` reducer tests `case_ctrlist_78_*`, pictures, flow `containers-main` |
| CASE-CTRLIST-79 | containers-list-S52 | Open in browser uses the target host for an SSH target and localhost otherwise | P1 | `desk_state::containers` reducer tests `case_ctrlist_79_*`, pictures, flow `containers-main` |
| CASE-CTRLIST-80 | containers-list-S53 | The detail pane shows the tab bar and the Info tab from inspect; tabs switch | P1 | `desk_state::containers` reducer tests `case_ctrlist_80_*`, pictures, flow `containers-main` |
| CASE-CTRLIST-81 | containers-list-S54 | Error, unreachable and no-target states with Try Again | P1 | `desk_state::containers` reducer tests `case_ctrlist_81_*`, pictures, flow `containers-main` |
| CASE-CTRLIST-82 | containers-list-S55 | The list holds only the visible rows of busy-200 in view | P1 | `desk_state::containers` reducer tests `case_ctrlist_82_*`, pictures, flow `containers-main` |
| CASE-CTRLIST-83 | containers-list-S49 | A load sends, then receives the list (exhaustive `TcaStore`) | P1 | `desk_state::containers` exhaustive tests `case_ctrlist_83_*` |
| CASE-CTRLIST-84 | containers-list-S54 | A failed list keeps the error in the state | P1 | `desk_state::containers` exhaustive tests `case_ctrlist_84_*` |
| CASE-CTRLIST-85 | containers-list-S51 | Remove asks in a presented alert; Cancel closes it; Remove selects the next row | P1 | `desk_state::containers` exhaustive tests `case_ctrlist_85_*` |
| CASE-CTRLIST-86 | containers-list-S49 | A burst of events reads the list once after a quiet moment (test clock) | P1 | `desk_state::containers` exhaustive tests `case_ctrlist_86_*` |
| CASE-CTRLIST-87 | containers-list-S49 | Copy toasts and the toast ends on the clock | P2 | `desk_state::containers` exhaustive tests `case_ctrlist_87_*` |
| CASE-CTRLIST-88 | containers-list-S49 | A newer toast restarts the time | P2 | `desk_state::containers` exhaustive tests `case_ctrlist_88_*` |
| CASE-CTRLIST-89 | containers-list-S55 | Scrolling busy-200 draws each frame inside a 60 Hz frame (p95; release build) | P1 | `desk_ui` test `case_ctrlist_89_*` |
| CASE-CTRLIST-90 | containers-list-S51 | The delete question and its sentence use the Swift words for one, a project, many, running or stopped, local and remote | P1 | `desk_state::containers` tests `case_ctrlist_90_*` |
| CASE-CTRLIST-91 | containers-list-S56 | Keys on the focused page do not crash the app (Down, Up, Tab, Escape, Ctrl-F, a letter) | P0 | `desk_ui` test `case_ctrlist_91_*` |
| CASE-CTRLIST-92 | containers-list-S57 | The empty state names the target of the toolbar chip | P1 | `desk_state::containers` test and `desk_ui` test `case_ctrlist_92_*` |
| CASE-CTRLIST-93 | containers-list-S58 | A chosen row far down the list is scrolled into view | P1 | `desk_ui` test `case_ctrlist_93_*` |
| CASE-CTRLIST-94 | containers-list-S59 | A row draws no CPU figure | P2 | `desk_ui` test `case_ctrlist_94_*` |
| CASE-CTRLIST-95 | containers-list-S60 | The error screen has the warning tile and a Try Again; Customize… stands left of Create Default Machine | P1 | `desk_ui` test `case_ctrlist_95_*` |
| CASE-CTRLIST-96 | containers-list-S61 | Image glyphs, tile colours and state tones as the Swift app | P2 | `desk_ui` tests `case_ctrlist_96_*` |
| CASE-CTRLIST-97 | containers-list-S53 | The detail is a child of the page: its four tabs live in the page's state and stop with it | P0 | `desk_state::containers` exhaustive tests `case_ctrlist_97_*` |
| CASE-CTRLIST-98 | containers-list-S62 | The "Colima is not installed" screen says how to install it with the words of the OS: Homebrew and a command to copy on a Mac, a package-manager sentence with no command chip on Linux | P1 | `desk_ui::containers::screens` `case_ctrlist_98_*` |
| CASE-CTRLIST-99 | containers-list-S63 | The Info tab is grouped into cards with the Swift rows and words | P2 | `crates/desk_ui/tests/containers.rs` `case_ctrlist_99_*` |
| CASE-CTRLIST-100 | containers-list-S63 | A project's Info shows Name, Running and the Compose folder with a button that shows it in the file manager | P2 | `desk_state::containers` `case_ctrlist_100_*` |
| CASE-CTRLIST-101 | containers-list-S64 | A Colima socket that refuses is "Docker not answering"; a missing one is a stopped machine; other engines and hosts are neither | P0 | `desk_model engine_names.rs::case_ctrlist_101_a_colima_socket_that_refuses_is_docker_not_answering`, `desk_core backend/tests.rs::case_bkd_54_a_running_machine_whose_docker_refuses_is_not_answering` |
| CASE-CTRLIST-102 | containers-list-S64 | Overview: Docker in a running machine that refuses makes the headline "Docker in default is not answering", drops the counts and the running list, keeps the socket path as the quiet line; an answer brings the counts back | P0 | `crates/desk_state/tests/overview.rs` `case_ctrlist_102_overview_says_docker_in_the_machine_is_not_answering` |
| CASE-CTRLIST-103 | containers-list-S65 | Overview says "Reading default…" until Colima's list answers; a stopped machine's Docker error is left unsaid | P1 | `crates/desk_state/tests/overview.rs` `case_ctrlist_103_overview_says_reading_until_colima_answers`, `case_ctrlist_103_the_counts_show_before_colima_answers` |
| CASE-CTRLIST-104 | containers-list-S65 | The Connection Manager shows "Looking for Colima…" while the list or Colima's answer is out, the chooser only after both answered | P0 | `desk_state manager.rs::case_ctrlist_104_the_manager_looks_for_colima_until_it_answers` |
| CASE-CTRLIST-105 | containers-list-S66 | Overview follows Docker's events: a broken stream reads again and a refused Docker turns the head into "Docker in default is not answering" with no counts, no running list, Try Again and Restart; Restart brings the counts back; a container event reads the counts again | P0 | `crates/desk_state/tests/overview.rs` `case_ctrlist_105_*`; live flow `Scripts/ui/rs-flows/live-docker-not-answering.json` |
