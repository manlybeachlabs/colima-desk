# Test cases: the app skeleton (FND-007, FND-008)

Folders: desk_ui, apps/colima_desk, castle_xrun, castle_render

Tests are in `crates/desk_ui/tests/skeleton.rs` (the registry, the shell, the effect runner), `crates/castle_xrun` (the runner) and
`crates/castle_render` (the picture tool), named `case_skel_<nn>_…`.

| Id | Title | Priority | Test name |
|---|---|---|---|
| CASE-SKEL-01 | Every page has a unique id, a title and a registry entry; twelve sit in the sidebar and the first run does not | P0 | `case_skel_01_every_page_has_one_id_a_title_and_an_entry` |
| CASE-SKEL-02 | Every page draws the test ids it declares, and its root `page.<id>` shows the page title | P0 | `case_skel_02_every_page_draws_the_ids_it_declares` |
| CASE-SKEL-03 | Pressing each sidebar item shows that page | P0 | `case_skel_03_pressing_each_sidebar_item_shows_its_page` |
| CASE-SKEL-04 | The toolbar chip names the chosen target; the first reachable one is chosen | P1 | `case_skel_04_the_target_flag_chooses_the_target_once_loaded` |
| CASE-SKEL-05 | An effect runs against the clients and its action comes back; the runner counts it while it runs | P0 | `case_skel_05_an_effect_runs_against_the_clients_and_its_action_comes_back` |
| CASE-SKEL-06 | The size flag refuses a window under 900x600; the appearance flag takes light or dark | P1 | `case_skel_06_the_size_flag_refuses_a_window_under_the_minimum` |
| CASE-SKEL-07 | The skeleton flow starts the app on busy-20, presses every sidebar item and finds its page id | P0 | `case_skel_07_the_skeleton_flow_presses_every_sidebar_item_and_finds_its_page` |
| CASE-SKEL-08 | A planted missing id makes the runner fail and name it | P0 | `case_skel_08_a_planted_missing_id_makes_the_runner_fail_and_name_it` |
| CASE-SKEL-09 | The picture tool draws every page light and dark, none one flat colour | P0 | `case_skel_09_every_page_is_drawn_light_and_dark_and_none_is_blank` |
| CASE-SKEL-10 | A page that goes takes its streams with it: six round trips between Containers and Images leave the open streams where one visit left them | P0 | `case_skel_10_a_page_that_goes_takes_its_streams_with_it`, `case_skel_10_no_page_leaves_a_stream_open_after_the_shell_moves_on` |
| CASE-SKEL-11 | An `EffectRunner` stops every effect it started when it is dropped (its owner, a page's view, is gone) | P0 | `case_skel_11_a_runner_stops_what_it_started_when_it_is_dropped` |
| CASE-SKEL-12 | The host client (`deps.host`): an effect copies a text and opens a link through it; a test reads what was asked; in the window the request reaches the clipboard | P1 | `case_skel_12_an_effect_copies_and_opens_through_the_host_client`, `case_skel_12_an_effect_copies_to_the_clipboard_through_the_host_client` |
| CASE-SKEL-13 | A test that never sets the host fails with the name of the dependency when an effect touches it | P2 | `case_skel_13_a_test_that_never_sets_the_host_fails_when_an_effect_touches_it` |
| CASE-SKEL-14 | The shell's one shared target reaches Images, Volumes, Networks, Commands and Pods as `TargetChanged`; a page that has gone no longer hears it | P0 | `case_skel_14_the_shared_target_reaches_images_volumes_networks_and_commands`, `case_skel_14_a_page_that_has_gone_no_longer_hears_the_target` |
| CASE-SKEL-15 | The root is the shell's reducer plus what only the root knows (the reason there is no target, `--target`): its state holds the one shared target every page's state is built with; a page's effects end with its view, so page round trips leave nothing but the shell's own listeners running | P0 | `case_skel_15_the_root_hands_every_page_the_shells_one_handle`, `case_skel_15_the_root_leaves_nothing_of_a_page_running_across_page_round_trips`, `case_skel_15_the_window_starts_on_the_target_it_was_given_without_a_toast`, `case_skel_15_an_empty_list_has_the_root_ask_colima_why` |
| CASE-SKEL-16 | When no target is chosen the shell says why: still loading, the machines could not be read, none exist, Colima is not installed | P0 | `case_skel_16_no_target_says_why_in_the_error_empty_and_no_colima_worlds` |
| CASE-SKEL-17 | Try Again on a page without a target asks the shell to read the targets again | P1 | `case_skel_17_try_again_on_a_page_without_a_target_reads_the_targets_again` |
| CASE-SKEL-18 | A page that follows the target (Images, Volumes, Networks, Pods, Services, Commands) is kept when the target changes; the others are built again | P1 | `case_skel_18_a_page_that_follows_the_target_is_kept_and_the_others_are_built_again` |
| CASE-SKEL-19 | In the error, empty and no-Colima worlds Containers and Images draw the screen that says why, not "No target" | P0 | `case_skel_19_containers_and_images_draw_why_there_is_no_target_in_the_error_empty_and_no_colima_worlds` |
