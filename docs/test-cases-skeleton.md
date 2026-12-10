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
