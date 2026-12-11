# Test cases: the main window (SHL-T1)

Test names start with the case id (`CASE_SHELL_<n>_…`); `CASE-SHELL-<n>` covers spec scenario `shell-S<n>` in `docs/spec-shell.md`. Reducer tests use `TestStore`; the look is covered by the `shell.*` snapshot surfaces and the `shell` smoke flow.

Folders: FeatureShellTests

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-SHELL-01 | shell-S01 | Sidebar groups and items in order | P0 | `CASE_SHELL_01_sidebarGroups` |
| CASE-SHELL-02 | shell-S02 | Choosing an item selects its page | P0 | `CASE_SHELL_02_selectItem` |
| CASE-SHELL-03 | shell-S03 | Command 1 to 9 and Command comma | P0 | `CASE_SHELL_03_shortcuts`, `CASE_SHELL_03_menuCommands`, `CASE_SHELL_03_toggleSidebarChordMatchesTheList`; flow `sidebar-shortcut` (⌃⌘S in the View menu) |
| CASE-SHELL-04 | shell-S04 | Hide and show the sidebar | P1 | `CASE_SHELL_04_hideSidebar` |
| CASE-SHELL-05 | shell-S05 | Default machine first | P0 | `CASE_SHELL_05_defaultFirst` |
| CASE-SHELL-06 | shell-S06 | First running, else first | P0 | `CASE_SHELL_06_firstRunning` |
| CASE-SHELL-07 | shell-S07 | Remembered machine kept, gone one replaced | P1 | `CASE_SHELL_07_keepsChoice` |
| CASE-SHELL-08 | shell-S08 | Switching machine sets the shared machine and toasts | P0 | `CASE_SHELL_08_switchMachine` |
| CASE-SHELL-09 | shell-S09 | Picker rows: state words, Manage Machines | P1 | `CASE_SHELL_09_pickerRows` |
| CASE-SHELL-10 | shell-S10 | No machine: New Machine goes to Machines | P1 | `CASE_SHELL_10_noMachine` |
| CASE-SHELL-11 | shell-S11 | Colima not installed | P1 | `CASE_SHELL_11_noColima` |
| CASE-SHELL-12 | shell-S12 | Failed list, Try Again | P1 | `CASE_SHELL_12_retry` |
| CASE-SHELL-13 | shell-S13 | Unhealthy containers badge | P1 | `CASE_SHELL_13_containersBadge`, `case_shell_13_the_containers_badge_counts_the_unhealthy_containers` |
| CASE-SHELL-14 | shell-S14 | Machines in error badge | P2 | `CASE_SHELL_14_machinesBadge`, `case_shell_14_the_machines_badge_counts_the_machines_in_error` |
| CASE-SHELL-15 | shell-S15 | Pods not running badge | P2 | `CASE_SHELL_15_podsBadge`, `case_shell_15_the_pods_badge_counts_pods_not_running_and_ready` |
| CASE-SHELL-16 | shell-S16 | Navigation request with a machine | P0 | `CASE_SHELL_16_navigate`, `case_shell_16_a_page_jump_through_the_navigator_shows_the_page_and_the_target` |
| CASE-SHELL-17 | shell-S17 | Navigation to services | P2 | `CASE_SHELL_17_services` |
| CASE-SHELL-18 | shell-S18 | Operations reload the machines | P1 | `CASE_SHELL_18_operationsReload` |
| CASE-SHELL-19 | shell-S19 | Toast hides after 3 s, new one replaces | P1 | `CASE_SHELL_19_toast` |
| CASE-SHELL-20 | shell-S01 | The fake world drives the whole start (busy-20) | P0 | `CASE_SHELL_20_busyWorld` |
| CASE-SHELL-21 | shell-S20 | Requests reach the shell without its page on screen (first run) | P0 | `CASE_SHELL_21_listensWithoutThePage` |
| CASE-SHELL-22 | shell-S21 | The saved default machine is the picker's first choice | P1 | `CASE_SHELL_22_savedDefaultMachine` |
| CASE-SHELL-23 | shell-S22 | The saved refresh interval reads the machines again | P1 | `CASE_SHELL_23_refreshInterval` |
| CASE-SHELL-40 | shell-S40 | The engine state is unknown before the first read, then follows the machines and a start operation (machine-ux A0) | P0 | `CASE_SHELL_40_engineStateFollowsMachines` |
| CASE-SHELL-41 | shell-S41 | docker uses another machine than the one on show: the toolbar says so; Use switches the context, the target and toast follow (machine-ux A2, T2) | P0 | `CASE_SHELL_41_dockerTargetDiffersAndUse`, `case_shell_41_a_docker_target_that_differs_shows_a_chip_and_use_switches_it` |
| CASE-SHELL-42 | shell-S05 | The app opens on the machine docker uses (M24); the target is read before the machines | P0 | `CASE_SHELL_42_opensOnDockersMachine` |
| CASE-SHELL-43 | shell-S42 | Start on open: the stopped opening machine starts, the engine says starting in the same step, never stopped (T12) | P0 | `CASE_SHELL_43_startOnOpen` |
| CASE-SHELL-44 | shell-S42 | Start on open with the settings read first | P1 | `CASE_SHELL_44_startOnOpenSettingsFirst` |
| CASE-SHELL-45 | shell-S42 | Start on open off: nothing starts; a running machine is never started again | P0 | `CASE_SHELL_45_startOnOpenOff` |
| CASE-SHELL-46 | shell-S40 | A failed machines read leaves the engine state unknown for "unavailable" (Colima missing: not installed), so pages always show something | P0 | `CASE_SHELL_46_failedReadLeavesUnknown` |
| CASE-SHELL-47 | shell-S42 | Start on open, live ordering (settings after the first read, an operations update between the start's return and the next read): never a stopped frame | P0 | `CASE_SHELL_47_startOnOpenLiveOrderingNeverStopped` |
| CASE-SHELL-48 | shell-S41 | No "docker uses … · Use" for a machine being created or started, or stopped (D-037: the first machine becomes docker's target by itself); a running idle machine shows a real difference | P0 | `CASE_SHELL_48_noUseForAMachineBeingCreated`, `case_shell_48_a_machine_being_created_cannot_serve_docker` |
| CASE-SHELL-49 | shell-S46 | Help menu: items with and without the project's home (hidden, not off), links open through the host client, Show Logs reveals the log folder, menu command ids | P1 | `CASE_SHELL_49_helpMenuItemsAndLinks`, flow `help-menu` |
| CASE-SHELL-50 | shell-S46 | Copy Diagnostics: versions of the app, macOS, Colima and each running machine's Docker, no path or user name, a toast | P1 | `CASE_SHELL_50_copyDiagnosticsHasVersionsAndNoPaths`, flow `help-menu` |
| CASE-SHELL-51 | shell-S47 | The picker and first run say each machine has its own containers, images, volumes and networks | P2 | `CASE_SHELL_51_eachMachineIsItsOwnEngine`, surface `shell.picker-open`, flow `help-menu` |
| CASE-SHELL-52 | shell-S46 | Each finished Colima operation is written once to operations.log in the app's log folder (live backend only), so Show Logs has something to show | P2 | `CASE_SHELL_52_finishedOperationsGoToTheLogOnce` |
| CASE-SHELL-53 | shell-S49 | One toolbar row: the docker notice is a quiet chip after the picker in the page subtitle (">_ Docker Desktop", amber dot) whose popover has the sentence and "Use <machine> for docker commands"; no inline Use; the pages that draw the row | P0 | `CASE_SHELL_53_quietDockerChipAndPopover`, flows `shell-docker-target`, `containers-two-machines`, `machines-use-for-docker`, surfaces `shell.*`, `case_shell_53_a_context_that_is_not_colima_says_not_colima_and_a_stopped_machine_says_waiting`, `case_shell_53_docker_waits_for_a_stopped_machine_and_start_starts_it`, `case_shell_70_view_the_docker_chip_opens_its_popover_and_use_switches_the_context` |
| CASE-SHELL-54 | shell-S50 | The About row sits at the foot just above Settings (info.circle, no key, tooltip "About") and shows the About page | P1 | `CASE_SHELL_01_sidebarGroups`, `CASE_SHELL_03_shortcuts`, flow `about` |
| CASE-SHELL-55 | shell-S51 | Every Docker page's engine-off state is the Machines page's: caption with the time, engine block, why Create is off, the tool list (EV2-05, EV2-06, EV2-08) | P0 | `CASE_SHELL_55_engineOffBlocksLikeMachines`, `SharedPiecesTests.createDefaultMachineUsesTheChosenEngine`, surfaces `shell.engine-off-none`, `shell.engine-off-krunkit-missing`, `shell.engine-off-no-colima`, flows `containers-empty`, `monitor-empty`, `containers-no-colima` |
| CASE-SHELL-56 | shell-S52 | The page title in line: 20 pt past the sidebar's edge (OrbStack's 188), its block centred on the round buttons, on every page including About, light and dark, 1280 x 800 and 1040 x 680, sidebar shown and hidden (owner review 1, T1) | P1 | `CASE_SHELL_56_toolbarTitleInLine`, flow `toolbar-title-in-line`, surfaces `shell.*` |
| CASE-SHELL-57 | shell-S53 | The sidebar toggle is a true 38 pt circle (the round toolbar buttons' size and glass), 16 pt after the zoom button on its centre line, in the same place with the sidebar shown and hidden, light and dark, 1280 x 800 and 1040 x 680 (owner's last notes, T1) | P1 | `CASE_SHELL_57_sidebarToggleRound`, flows `shell-toggle-round`, `shell-toggle-round-dark`, surfaces `shell.*` |

## The Rust window (SHL-T1, v0.3 demo)

Tests of the Rust shell: reducer cases in `crates/desk_state/tests/shell.rs`, view cases in `crates/desk_ui/tests/shell.rs`. A platform note for a case is in its spec scenario.

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-SHELL-60 | shell-S60 | The Connections group has one row per SSH host and cluster, each with a reachability dot and words | P0 | `case_shell_60_the_connections_group_has_a_row_per_host_and_cluster`, `case_shell_60_view_sidebar_groups_rows_and_ids` |
| CASE-SHELL-61 | shell-S61 | The same page per number as the Swift app (1 Containers … 9 Commands), Connections on 0, Ctrl+, Settings (⌘ on the Mac); the sidebar chord; Ctrl+I opens a new window; no reserved Linux key | P0 | `case_shell_61_digits_reach_the_pages_the_swift_app_gives_them_and_ctrl_comma_is_settings`, `case_shell_61_view_chords_per_platform`, `case_shell_61_view_keys_show_pages`, `case_shell_61_the_spec_and_the_code_give_every_digit_the_same_page`, flows `shell-main`, `shell-keys-sidebar` |
| CASE-SHELL-62 | shell-S62 | The target chip names the target, shows its dot, and opens a menu of Machines, SSH hosts and Clusters | P0 | `case_shell_62_the_chip_names_the_target_and_opens_a_menu_of_three_groups`, `case_shell_62_view_chip_and_menu_are_drawn` |
| CASE-SHELL-63 | shell-S63 | Switching the chip changes the target every page reads, closes the menu and toasts "Showing <name>" | P0 | `case_shell_63_switching_the_chip_changes_the_target_every_page_reads`, `case_shell_63_view_choosing_in_the_menu_rebuilds_the_page`, flow `shell-main`, `case_shell_63_a_cluster_gives_the_docker_page_way_to_pods_and_a_host_gives_pods_way_back` |
| CASE-SHELL-64 | shell-S64 | Loading, failed and empty target lists each have a state; Try Again loads again | P1 | `case_shell_64_loading_failing_and_empty_target_lists_have_a_state` |
| CASE-SHELL-65 | shell-S65 | A connection row in the sidebar chooses the target and opens its start page | P1 | `case_shell_65_a_connection_row_chooses_the_target_and_its_start_page` |
| CASE-SHELL-66 | shell-S66 | The sidebar folds and comes back; no row is dimmed | P1 | `case_shell_66_the_sidebar_folds_and_comes_back_and_no_row_is_dimmed`, `case_shell_66_view_toggle_folds_the_sidebar`, flow `shell-main` |
| CASE-SHELL-67 | shell-S67 | A toast goes after 3 seconds and a new one replaces it | P1 | `case_shell_67_a_toast_goes_after_its_time_and_a_new_one_replaces_it` |
| CASE-SHELL-68 | shell-S68 | The toolbar row: title, actions slot, search slot, target chip; every state is drawn light and dark | P1 | `case_shell_68_view_toolbar_slots_and_every_state_draws` |
| CASE-SHELL-69 | shell-S68 | A page fills the toolbar slots (`PageEnv::toolbar`): its subtitle after the target label, its round buttons, its search; a page that is gone takes them with it; Settings and About show none | P1 | `case_shell_69_view_a_page_fills_the_toolbar_slots` |
| CASE-SHELL-70 | shell-S41 | The docker chip opens its popover with the sentence; Use for docker commands switches the context, closes it and toasts | P0 | `case_shell_70_view_the_docker_chip_opens_its_popover_and_use_switches_the_context` |
| CASE-SHELL-71 | shell-S21 | A page opens another through the shell's navigator (`PageEnv::toolbar.navigator()`) | P1 | `case_shell_71_view_a_page_opens_another_through_the_shells_navigator`, `case_shell_21_the_shell_hears_the_navigator_without_a_page_asking` |
| CASE-SHELL-72 | shell-S49 | Open in New Window (round button at the right end, Ctrl+I) asks the window for the page on show and the chosen target | P1 | `case_shell_72_open_in_new_window_asks_the_window_for_the_page_and_target_on_show` |
| CASE-SHELL-73 | shell-S60 | Tab walks the sidebar toggle, the sidebar rows, the target chip and the page's toolbar buttons in order, one at a time, and the focus ring shows (finding H7); every kit button of the toolbar is a stop | P0 | `case_shell_73_tab_walks_the_sidebar_rows_and_shows_the_ring`, `case_shell_73_the_toolbar_buttons_are_tab_stops`, flows `shell-keys-sidebar`, `shell-keys-toolbar` |
| CASE-SHELL-74 | shell-S60 | Enter and Space press the focused sidebar row or toolbar button once (the target menu opens, Esc closes it) | P0 | `case_shell_74_enter_and_space_press_the_focused_row`, `case_shell_74_enter_and_space_open_the_target_menu_once`, flows `shell-keys-sidebar`, `shell-keys-toolbar` |
| CASE-SHELL-75 | shell-S60 | A list is one Tab stop; Down and Up move its selection and the detail follows | P0 | `case_shell_75_down_and_up_move_the_selection_in_the_images_list`, `case_shell_75_the_containers_list_is_a_tab_stop`, `case_shell_75_the_monitor_list_is_a_tab_stop`, flows `shell-keys-volumes`, `shell-keys-images`, `shell-keys-networks`, `shell-keys-machines` |
| CASE-SHELL-76 | shell-S60 | No key crashes a page: every page takes Tab, the list keys and the form keys and still shows itself (Containers: after the H1 fix of the containers page) | P0 | `case_shell_76_images_survives_the_keys` and one per page, flows `shell-keys-pods`, `shell-keys-services`, `shell-keys-monitor`, `shell-keys-commands`, `shell-keys-about`, `shell-keys-first-run`, `shell-keys-containers` |
| CASE-SHELL-77 | shell-S68 | The detail tab bar is the regular segmented size (30 pt segments, 73 pt a tab, 13 pt medium) and the toolbar title is 15 pt semibold, as the Swift toolbar (findings M2, L2) | P1 | `case_shell_77_the_detail_tab_bar_is_the_regular_segmented_size`, `case_shell_77_the_toolbar_title_is_the_callout_size` |
| CASE-SHELL-78 | shell-S65 | The connection in use shows a check on its sidebar row, never the selection fill; the page row is the one selected row (finding M11) | P1 | `case_shell_78_the_chosen_connection_has_a_check_and_no_second_selection` — replaced by the switcher (J1): the check on the chosen connection moves to the switcher button and popover |
| CASE-SHELL-79 | shell-S68 | A page that says "no machine" or "could not read the machines" leaves no target chip in the toolbar and no count in the sidebar (finding M14) | P1 | `case_shell_79_a_no_machine_page_has_no_target_chip_and_no_badge` |
