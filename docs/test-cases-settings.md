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
| settings-S50 (CASE-SET-50) | An engine that runs opens the app at once; order Colima, current context, first running | P0 | `case_fr1_05_four_docker_sockets_one_runs_the_app_opens_on_it`, `case_fr1_08_the_pick_prefers_colima_then_the_current_context`, `case_fr1_23_a_jump_before_the_targets_are_read_is_kept_and_chosen_when_they_are`, flow `first-run-kiri` |
| settings-S51 (CASE-SET-51) | Engines are named by what they are; state in words | P1 | `case_fr1_01_names_say_what_an_engine_is`, `case_fr1_02_the_system_socket_says_what_it_points_to`, `case_fr1_03_sockets_are_classified`, `case_set_51_state_words`, `case_set_51_the_picker_names_engines_and_says_running_or_not_running`, `case_set_51_a_context_that_does_not_run_reads_not_running_and_a_missing_system_socket_is_left_out`, `case_set_51_not_colima_names_the_engine_docker_commands_go_to`, flows `engine-picker`, `engine-picker-linux` |
| settings-S52 (CASE-SET-52) | Every engine row is its own: four Docker engines are four rows, a press acts on its row | P0 | `case_fr1_24_two_rows_with_one_name_have_two_element_ids`, `case_fr1_05_four_docker_sockets_one_runs_the_app_opens_on_it`, `case_set_52_one_row_per_engine_the_colima_context_is_merged_into_the_machine`, `case_set_52_the_rows_of_the_picker_have_their_own_names`, flows `engine-picker`, `engine-picker-linux` |
| settings-S53 (CASE-SET-53) | A stopped non-Colima engine has a hint and no green button; nothing starts without a press | P0 | `case_fr1_04_a_stopped_engine_has_a_hint_and_no_dead_button`, `case_fr1_09_nothing_runs_the_page_stays_and_nothing_opens` |
| settings-S54 (CASE-SET-54) | Add a Remote Host… opens Connections | P0 | `case_fr1_18_button_add_a_remote_host_opens_connections`, `case_fr1_29_button_add_a_remote_host_opens_connections` |
| settings-S55 (CASE-SET-55) | No engine and no Colima: Install is the main action | P1 | `case_fr1_11_install_label`, `case_fr1_33_button_install_with_homebrew_opens_the_steps`, `case_set_55_docker_only_host_lists_docker` |
| settings-S56 (CASE-SET-56) | Check Again reads again and opens on an engine that now runs | P1 | `case_fr1_16_button_check_again_looks_again`, `case_fr1_30_button_check_again_reads_again` |
| settings-S57 (CASE-SET-57) | Skip for Now leaves, lands on Colima default (else the S50 order); a stopped non-Colima target says "Open <name>, then Try Again" | P0 | `case_fr1_17_button_skip_leaves_the_page`, `case_fr1_28_button_skip_leaves_the_page`; `case_set_57_nothing_runs_the_window_opens_on_the_colima_default`, `case_set_57_skip_with_nothing_running_lands_on_the_stopped_machine`, `case_set_57_the_stopped_machine_page_starts_the_machine`, `case_set_57_a_missing_socket_names_the_engine_not_the_machine`, `case_set_57_a_stopped_docker_engine_names_itself_on_the_containers_page`, `case_set_57_skip_with_no_colima_lands_on_the_engine_that_does_not_run`, `case_set_57_skip_with_no_colima_and_no_engine_keeps_the_not_installed_page`, `case_set_57_skip_with_no_colima_and_arcbox_down_keeps_colimas_window` (the live app over a private home), flow `first-run-skip` |
| settings-S58 (CASE-SET-58) | The engines cannot be read: error and Try Again | P1 | `case_set_58_load_failure_then_retry` |
| settings-S59 (CASE-SET-59) | The Updates row says "Colima Desk <the app version>" with no build number (E6) | P1 | `case_set_59_the_updates_row_says_the_app_version` |
| settings-S60 (CASE-SET-60) | Nothing runs: one green action by state; the Mac shows the Swift steps and other engines | P0 | `case_fr1_10_primary_by_state`, `case_fr1_22_swift_words_of_the_steps`, `case_fr1_26_nothing_runs_the_page_says_what_to_do`, `case_fr1_12_button_start_default_starts_and_opens`, `case_fr1_13_button_create_default_creates_and_opens`, `case_fr1_27_button_start_default_opens_the_app_on_the_machine`, `case_fr1_31_button_create_default_opens_the_app_on_the_new_machine`, `case_fr1_34_linux_lists_the_engines_and_starts_the_machine`, flow `first-run-start-default` |
| settings-S61 (CASE-SET-61) | Every first-run button changes the page or shows a message; a failure says why | P0 | `case_fr1_12`..`case_fr1_21`, `case_fr1_27`..`case_fr1_33`, `case_fr1_36_a_message_shows_on_the_page`, `case_fr1_37_button_use_colima_says_what_happened`, `case_fr1_14_create_default_failure_says_why_and_the_button_comes_back`, `case_fr1_21_a_failed_save_is_a_message_not_a_dead_click`, `case_set_61_skip_while_the_app_is_opening_still_leaves_the_page`, `case_set_61_skip_pressed_again_leaves_again`, `case_set_61_the_first_run_page_is_not_built_again_when_the_target_changes` |
| settings-S62 (CASE-SET-62) | No two elements on one screen share an element id | P1 | `case_set_62_every_row_start_has_its_own_id_and_the_main_one_starts_default`, `case_set_62_the_start_of_another_row_starts_that_machine`, `case_set_62_no_screen_has_two_elements_with_one_id`, `case_set_62_every_page_draws_each_id_once`, driver step `expectUniqueIds` |
| settings-S63 (CASE-SET-63) | The switcher while nothing runs never says Docker | P1 | `case_set_63_the_switcher_does_not_claim_docker_while_nothing_runs` |
| settings-S64 (CASE-SET-64) | Past first run the app opens on the saved target | P1 | `case_fr1_38_all_ready_shows_the_steps_done_and_get_started_waiting` (partly); gap: no test that first run does not show again |
| settings-S65 (CASE-SET-65) | The owner's computer: four Docker sockets, kiri runs, Colima stopped: opens on kiri | P0 | `case_fr1_25_kiri_runs_the_app_opens_on_it_without_a_question`, `case_fr1_35_linux_kiri_runs_the_app_opens_on_it`, flows `first-run-kiri`, `first-run-linux-kiri`, `case_set_65_the_owners_four_sockets_open_on_the_running_kiri`, `case_set_65_the_switcher_names_kiri_when_it_runs`, `case_set_65_every_engine_is_named_by_what_it_is_in_the_switcher`, `case_set_65_the_switcher_button_names_kiri`, `case_set_65_the_computer_row_names_the_current_engine` |