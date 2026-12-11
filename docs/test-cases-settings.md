# Test cases: Settings and First run

Folders: FeatureSettingsTests, FeatureFirstRunTests

Test names start with the case id (`CASE_SET_<n>` is the lint form of `settings-S<n>`).

| Id | Title | Priority | Test name |
|---|---|---|---|
| settings-S01 (CASE-SET-01) | Opens on General with saved values | P0 | `CASE_SET_01_opensWithSavedValues` |
| settings-S02 (CASE-SET-02) | Load failure shows error and Try Again reloads | P0 | `CASE_SET_02_loadFailureThenRetry` |
| settings-S03 (CASE-SET-03) | Launch at login on | P0 | `CASE_SET_03_launchAtLoginOn` |
| settings-S04 (CASE-SET-04) | Launch at login failure reverts | P0 | `CASE_SET_04_launchAtLoginFailsReverts` |
| settings-S05 (CASE-SET-05) | Appearance saved | P1 | `CASE_SET_05_appearanceSaved` |
| settings-S06 (CASE-SET-06) | Menu bar icon off saved | P1 | `CASE_SET_06_menuBarIconOff` |
| settings-S07 (CASE-SET-07) | Colima pane shows detected path | P1 | `CASE_SET_07_detectedPath` |
| settings-S08 (CASE-SET-08) | Colima not found notice | P0 | `CASE_SET_08_colimaNotFound` |
| settings-S09 (CASE-SET-09) | Path override and reset | P0 | `CASE_SET_09_pathOverrideAndReset` |
| settings-S10 (CASE-SET-10) | Default machine chosen and cleared | P1 | `CASE_SET_10_defaultMachine` |
| settings-S11 (CASE-SET-11) | Refresh interval clamps | P1 | `CASE_SET_11_refreshClamps` |
| settings-S12 (CASE-SET-12) | Docker pane lists contexts | P0 | `CASE_SET_12_dockerContextsListed` |
| settings-S13 (CASE-SET-13) | Docker context switched | P0 | `CASE_SET_13_dockerSwitch` |
| settings-S14 (CASE-SET-14) | Docker switch failure | P1 | `CASE_SET_14_dockerSwitchFails` |
| settings-S15 (CASE-SET-15) | No About pane: one About (the page has the version and Licences, EV2-11) | P1 | `CASE_SET_15_noAboutPane`; Licences: `CASE_ABOUT_09_licences` |
| settings-S16 (CASE-SET-16) | Pane shortcuts | P2 | `CASE_SET_16_paneShortcuts` (modifiers), root dispatch `CASE_SET_16_rootDispatchesPaneShortcuts` |
| settings-S17 (CASE-SET-17) | First run: Colima missing shows What Colima Desk needs, Check Again moves on once found | P0 | `CASE_SET_17_firstRunColimaMissing`; flow `first-run-install` (rows missing) |
| settings-S18 (CASE-SET-18) | First run: create default opens sheet | P0 | `CASE_SET_18_firstRunCreateDefault` |
| settings-S19 (CASE-SET-19) | First run: switch context and finish | P0 | `CASE_SET_19_firstRunSwitchAndFinish` |
| settings-S20 (CASE-SET-20) | Settings reads again every time it shows | P1 | `CASE_SET_20_reloadsOnEveryAppearance` |
| settings-S21 (CASE-SET-21) | The Settings window in front turns the pane shortcuts on (it is its own window) | P1 | `CASE_SET_21_settingsWindowKeyStateIsKept`, root dispatch `CASE_SET_16_rootDispatchesPaneShortcuts` |
| settings-S13 (CASE-SET-22) | "Use this machine" in Settings and First run switches Docker and Kubernetes (rolls Docker back when Kubernetes fails), one sentence shared with cdesk | P1 | `UseMachineContextTests.CASE_SET_22_*` |
| settings-S22 (CASE-SET-23) | "Start the default machine when Colima Desk opens" is on by default, saved when turned off (machine-ux A2, T12) | P0 | `CASE_SET_23_startDefaultMachineSwitch` |
| settings-S23 (CASE-SET-24) | "Machine shown when the app opens" follows docker by default; the Docker pane names machines, never raw contexts | P1 | `CASE_SET_24_dockerWords` |
| settings-S25 (CASE-SET-47) | General > Quitting: "When quitting with machines running" saves Ask every time, Stop the machines, Keep them running | P0 | `CASE_SET_47_quitChoiceSavesEachValue`; live flow `settings-quit-machines` |
| settings-S25 (CASE-SET-48) | A settings file without the choice, or with a value this version does not know, asks | P0 | `CASE_SET_48_quitChoiceDecodesSafely` |
| settings-S25 (CASE-SET-49) | The pane shows what the quit question saved (it reads again when it shows); surfaces `settings.general-quit-keep-running`, `settings.general-quit-stop` | P1 | `CASE_SET_49_showsWhatTheQuestionSaved`; live flow `menubar-quit-remember` |
| settings-S40 (CASE-SET-40) | Tools: all missing, Install with Homebrew installs the three one formula per call, then Create Default Machine | P0 | `FirstRunToolsTests.CASE_SET_40_toolsAllMissingInstallAll`; surfaces `first-run.colima-missing`, `first-run.tools-installing`, `first-run.tools-output`; live flow `first-run-install` |
| settings-S41 (CASE-SET-41) | Tools: only Krunkit missing, only `brew install krunkit` runs | P0 | `FirstRunToolsTests.CASE_SET_41_toolsOnlyKrunkitMissing`; surface `first-run.tools-krunkit-only` |
| settings-S42 (CASE-SET-42) | Tools: no Homebrew, commands to copy and Check Again, no Install | P0 | `FirstRunToolsTests.CASE_SET_42_toolsNoHomebrew`; surface `first-run.tools-no-brew`; live flow `first-run-no-brew` |
| settings-S43 (CASE-SET-43) | Tools: one formula fails, the row says which, Try Again retries only it | P0 | `FirstRunToolsTests.CASE_SET_43_toolsOneFailsThenTryAgain`; surface `first-run.tools-failed`; live flow `first-run-install-fail` |
| settings-S44 (CASE-SET-44) | Tools: Krunkit skipped for Apple Virtualization | P1 | `FirstRunToolsTests.CASE_SET_44_toolsKrunkitSkipped`; surface `first-run.tools-krunkit-skipped` |
| settings-S45 (CASE-SET-45) | Tools: a Mac that cannot use Krunkit has no Krunkit row | P1 | `FirstRunToolsTests.CASE_SET_45_toolsNotEligibleNoKrunkitRow`; surface `first-run.tools-not-eligible` |
| settings-S40 (CASE-SET-46) | Tools: Cancel ends the running brew | P1 | `FirstRunToolsTests.CASE_SET_46_toolsCancel` |
| settings-S50 (CASE-SET-50) | Linux first run finds the engines of the world and lists each with its state | P0 | `case_set_50_first_run_lists_engines`, surfaces `first-run.all-ready`, `first-run.mixed` |
| settings-S51 (CASE-SET-51) | Engines are told apart by socket; states in words | P1 | `case_set_51_sockets_are_classified`, `case_set_51_state_words` |
| settings-S52 (CASE-SET-52) | Use on a running engine saves first run done and opens Containers on it | P0 | `case_set_52_use_running_engine`, flow `general-first-run` |
| settings-S53 (CASE-SET-53) | Use on an engine that is not running starts nothing and says so | P0 | `case_set_53_not_running_is_not_started`, surface `first-run.not-running` |
| settings-S54 (CASE-SET-54) | Add a Remote Host… opens Connections | P0 | `case_set_54_add_remote_host_opens_connections` |
| settings-S55 (CASE-SET-55) | No engine found | P1 | `case_set_55_no_engine`, surface `first-run.no-machine` |
| settings-S56 (CASE-SET-56) | Check Again reads again | P1 | `case_set_56_check_again`, surface `first-run.checking` |
| settings-S57 (CASE-SET-57) | Skip for Now | P1 | `case_set_57_skip` |
| settings-S58 (CASE-SET-58) | The engines cannot be read: error and Try Again | P1 | `case_set_58_load_failure_then_retry`, surface `first-run.error` |
| settings-S59 (CASE-SET-59) | The Updates row says "Colima Desk <the app version>" with no build number (E6) | P1 | `case_set_59_the_updates_row_says_the_app_version` |