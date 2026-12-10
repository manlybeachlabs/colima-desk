# Test cases: the TCA layer of desk_state (FND-T5)

Folders: desk_state

Tests are in `crates/desk_state/tests/tca_reference.rs` (the reference port of a slice of `FeatureContainers` with its Swift tests
translated) and `crates/desk_state/tests/tca_framework.rs` (the pieces). Test names start with the case id in lower case.

## The reference port (Swift: `Tests/FeatureContainersTests`)

| Id | Title | Priority | Test name |
|---|---|---|---|
| CASE-TCA-01 | Load: send, receive the list, finish (ListLoaded) | P0 | `case_tca_01_list_load_sends_then_receives_the_list` |
| CASE-TCA-02 | A failed list keeps the error | P0 | `case_tca_02_a_failed_list_keeps_the_error` |
| CASE-TCA-03 | Stop and start with progress (CASE_CTRLIST_09) | P0 | `case_tca_03_stop_and_start_with_progress` |
| CASE-TCA-04 | Delete asks first, Cancel keeps, Confirm removes (CASE_CTRLIST_11) | P0 | `case_tca_04_delete_asks_first_cancel_keeps_confirm_removes` |
| CASE-TCA-05 | Copy shows a toast the clock takes away (CASE_CTRLIST_12) | P1 | `case_tca_05_copy_id_shows_a_toast_that_the_clock_takes_away` |
| CASE-TCA-06 | A burst of events reloads once | P1 | `case_tca_06_a_burst_of_events_reloads_once` |
| CASE-TCA-07 | Open Machines goes through the navigator | P1 | `case_tca_07_open_machines_goes_through_the_navigator` |
| CASE-TCA-08 | A child delegates to the shell | P0 | `case_tca_08_a_child_delegates_to_the_shell` |
| CASE-TCA-09 | The shell and the page read the same target | P0 | `case_tca_09_the_shell_and_the_page_read_the_same_target` |

## The pieces

| Id | Title | Priority | Test name |
|---|---|---|---|
| CASE-TCA-10 | send asserts the state change | P0 | `case_tca_10_send_asserts_the_state_change` |
| CASE-TCA-11 | A wrong expectation fails with a diff | P0 | `case_tca_11_a_wrong_expectation_fails_with_a_diff` |
| CASE-TCA-12 | An unreceived action fails | P0 | `case_tca_12_an_unreceived_action_fails` |
| CASE-TCA-13 | An effect still running fails | P0 | `case_tca_13_an_effect_still_running_fails` |
| CASE-TCA-14 | skip_in_flight and skip_received | P1 | `case_tca_14_skip_in_flight_and_skip_received_are_the_ways_out` |
| CASE-TCA-15 | exhaustivity Off allows unasserted changes and actions | P1 | `case_tca_15_exhaustivity_off_allows_unasserted_changes_and_actions` |
| CASE-TCA-16 | A timer ticks once per interval; cancel stops it | P0 | `case_tca_16_a_timer_ticks_once_per_interval_and_cancel_stops_it` |
| CASE-TCA-17 | cancel_in_flight keeps the latest run only | P0 | `case_tca_17_cancel_in_flight_keeps_the_latest_run_only` |
| CASE-TCA-18 | debounce runs the last query after the quiet time | P0 | `case_tca_18_debounce_runs_the_last_query_after_the_quiet_time` |
| CASE-TCA-19 | throttle: first at once, latest at the end | P1 | `case_tca_19_throttle_runs_the_first_at_once_and_the_latest_at_the_end` |
| CASE-TCA-20 | An unset dependency fails loudly | P0 | `case_tca_20_an_unset_dependency_fails_loudly` |
| CASE-TCA-21 | Test dependencies are overridable (uuid, date) | P1 | `case_tca_21_test_dependencies_are_overridable` |
| CASE-TCA-22 | for_each routes to the row; removal cancels its effects | P0 | `case_tca_22_for_each_routes_to_the_row_and_removal_cancels_its_effects` |
| CASE-TCA-23 | if_let routes to the child; nil cancels its effects | P0 | `case_tca_23_if_let_routes_to_the_child_and_nil_cancels_its_effects` |
| CASE-TCA-24 | A child action for a missing child is reported | P1 | `case_tca_24_a_child_action_for_a_missing_child_is_reported` |
| CASE-TCA-25 | Dismissing a presented child cancels its effects | P0 | `case_tca_25_dismissing_a_presented_child_cancels_its_effects` |
| CASE-TCA-26 | The parent closing a sheet cancels it too | P1 | `case_tca_26_the_parent_closing_a_sheet_cancels_it_too` |
| CASE-TCA-27 | Scope runs the child reducer on part of the state | P0 | `case_tca_27_scope_runs_the_child_reducer_on_part_of_the_state` |
| CASE-TCA-28 | An effect observes a shared value written elsewhere | P0 | `case_tca_28_an_effect_observes_a_shared_value_written_elsewhere` |
| CASE-TCA-29 | A binding action sets a field and compares by field and value | P1 | `case_tca_29_a_binding_action_sets_a_field_and_compares_by_field_and_value` |
| CASE-TCA-30 | The real store runs effects and tells subscribers | P0 | `case_tca_30_the_real_store_runs_effects_and_tells_subscribers` |
