# Test cases: Activity Monitor and Commands

Test names start with the case id written with underscores (`CASE_MONITOR_1_...`), as `Scripts/check-case-test-names.py` wants. Scenario ids are in `docs/spec-monitor.md`.

Folders: FeatureMonitorTests, FeatureCommandsTests

| Id | Title | Priority | Test name |
|---|---|---|---|
| monitor-S01 CASE-MONITOR-1 | Page loads, shows loading then table | P0 | `FeatureMonitorTests.CASE_MONITOR_1_loadsAndShowsTable` |
| monitor-S02 CASE-MONITOR-2 | Machine figures and stopped dashes | P0 | `FeatureMonitorTests.CASE_MONITOR_2_machineFigures` |
| monitor-S03 CASE-MONITOR-3 | Container rows under running machine | P0 | `FeatureMonitorTests.CASE_MONITOR_3_containerRows` |
| monitor-S04 CASE-MONITOR-4 | Samples refresh figures and keep selection | P0 | `FeatureMonitorTests.CASE_MONITOR_4_samplesKeepSelection` |
| monitor-S05 CASE-MONITOR-5 | Header sorts: descending, ascending, none | P0 | `FeatureMonitorTests.CASE_MONITOR_5_sortCycle` |
| monitor-S06 CASE-MONITOR-6 | Fold and unfold | P1 | `FeatureMonitorTests.CASE_MONITOR_6_fold` |
| monitor-S07 CASE-MONITOR-7 | Totals | P1 | `FeatureMonitorTests.CASE_MONITOR_7_totals` |
| monitor-S08 CASE-MONITOR-8 | Open jumps through Navigator | P0 | `FeatureMonitorTests.CASE_MONITOR_8_openJumps` |
| monitor-S09 CASE-MONITOR-9 | Pause and resume | P1 | `FeatureMonitorTests.CASE_MONITOR_9_pauseResume` |
| monitor-S10 CASE-MONITOR-10 | Nothing running and all stopped | P1 | `FeatureMonitorTests.CASE_MONITOR_10_emptyStates` |
| monitor-S11 CASE-MONITOR-11 | Error and try again | P0 | `FeatureMonitorTests.CASE_MONITOR_11_errorRetry` |
| monitor-S12 CASE-MONITOR-12 | Long names and many rows | P2 | `FeatureMonitorTests.CASE_MONITOR_12_longNamesManyRows` |
| monitor-S13 CASE-MONITOR-13 | Menu commands and ids | P2 | `FeatureMonitorTests.CASE_MONITOR_13_menuCommands` |
| monitor-S14 CASE-MONITOR-14 | Commands for the default machine | P0 | `FeatureCommandsTests.CASE_MONITOR_14_defaultCommands` |
| monitor-S15 CASE-MONITOR-15 | Named machine profile and context | P0 | `FeatureCommandsTests.CASE_MONITOR_15_namedMachine` |
| monitor-S16 CASE-MONITOR-16 | Start carries machine settings | P0 | `FeatureCommandsTests.CASE_MONITOR_16_startFlags` |
| monitor-S17 CASE-MONITOR-17 | Kubernetes group follows machine | P1 | `FeatureCommandsTests.CASE_MONITOR_17_kubernetesGroup` |
| monitor-S18 CASE-MONITOR-18 | Copy records the command | P1 | `FeatureCommandsTests.CASE_MONITOR_18_copyCommand` |
| monitor-S19 CASE-MONITOR-19 | No machine, gone machine, no Colima, machine change | P0 | `FeatureCommandsTests.CASE_MONITOR_19_commandStates` |
| monitor-S20 CASE-MONITOR-20 | Ended stream and machine changes show | P1 | `FeatureMonitorTests.CASE_MONITOR_20_endedStreamAndMachineChangesShow` |
| monitor-S21 CASE-MONITOR-21 | Unknown names are asked again | P1 | `FeatureMonitorTests.CASE_MONITOR_21_unknownNamesAreAskedAgain` |
| monitor-S22 CASE-MONITOR-22 | Rows move with arrows, Open | P1 | `FeatureMonitorTests.CASE_MONITOR_22_rowsMoveWithArrowsAndOpenWithReturn` and flow `monitor` (press a row, Open, menu) |
| monitor-S23 CASE-MONITOR-23 | Copy Docker Context follows the selected machine | P1 | `FeatureCommandsTests.CASE_MONITOR_23_copyDockerContextFollowsTheSelectedMachine` |
| monitor-S13 CASE-MONITOR-24 | Copy Docker Context key is clear of the system shortcut | P2 | `FeatureCommandsTests.CASE_MONITOR_24_copyDockerContextKeepsClearOfTheSystemShortcut` |
| monitor-S24 CASE-MONITOR-25 | Monitor and `cdesk stats` say memory the same way (MB below a gigabyte); the stats total limit is the machine's memory | P2 | `DeskCLITests.CASE_MONITOR_25_memoryFigureIsTheSameInGuiAndCli` |
| monitor-S25 CASE-MONITOR-26 | Nothing runs and the picked machine is off: the one engine-off state centred in the page (Start in place, Create Default Machine with no machine); a machine running elsewhere keeps the table; round icon buttons Open, Refresh, Pause | P0 | `FeatureMonitorTests.CASE_MONITOR_26_engineOffWhenNothingRuns`, surfaces `monitor.engine-off.*` |
| monitor-S26 CASE-MONITOR-27 | Update Frequency (Every Second, Every 2 Seconds, Every 5 Seconds; OrbStack's clock menu): the page shows one sample per machine and stream each period; every second shows each sample | P1 | `FeatureMonitorTests.CASE_MONITOR_27_updateFrequencyShowsOneSamplePerPeriod`, surface `monitor.frequency-menu`, flow `monitor-stop` |
| monitor-S27 CASE-MONITOR-28 | Stop (OrbStack's ⓧ) on the selected running machine or container: off with nothing running selected; asks "Stop <name>?" (Cancel / Stop), then stops it and says "Stopped <name>" | P0 | `FeatureMonitorTests.CASE_MONITOR_28_stopAsksThenStopsTheSelectedRow`, surface `monitor.stop-dialog`, flow `monitor-stop` |
| monitor-S27 CASE-MONITOR-29 | A Stop that fails says why in a toast | P1 | `FeatureMonitorTests.CASE_MONITOR_29_stopThatFailsSaysWhy` |
| monitor-S28 CASE-MONITOR-30 | Activity Monitor and Commands draw the one toolbar row (no title row); every page but Settings owns it and shows the picker | P1 | `ShellFeatureTests` (ownsToolbar, showsPickerInToolbar), flow `pages-one-toolbar-row`, surfaces `monitor.selected`, `commands.default` |
| monitor-S30 CASE-MONITOR-31 | The chart history takes a point a second, keeps two minutes, stops when paused | P1 | `monitor_s30_chart_history_follows_the_clock` |
| monitor-S31 CASE-MONITOR-32 | A Docker host is a row, has no Stop, Open shows Connections | P1 | `monitor_s31_docker_host_rows` |
| monitor-S32 CASE-MONITOR-33 | Commands of a Docker host | P2 | `monitor_s32_docker_host_commands` |
