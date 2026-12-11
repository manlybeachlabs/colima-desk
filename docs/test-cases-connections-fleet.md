# Test cases: Fleet actions and the watch on favourites (CON-T3)

Test names start with the spec id in lower case: `connections_s<nn>_<what>`. The runner tests (no window, the remote fake world) are in `crates/desk_core/src/fleet/tests.rs`; the reducer tests in `crates/desk_state/src/fleet/tests.rs` (exhaustive `TcaStore`); view tests and the flow in `crates/desk_ui/tests/connections_fleet.rs`. A run is a job of the window's `desk_state::jobs` store: the state tests use `Jobs::manual` with `exec.run_until_stalled()`. Views are also proved by the pictures (`--state fleet-progress`, `fleet-failed`, `fleet-done`, `fleet-cancelled`, `fleet-details`) and by the flow `Scripts/ui/rs-flows/connections-fleet.json`.

Folders: crates/desk_core/src/fleet crates/desk_state/src/fleet.rs crates/desk_ui/src/connections/fleet

| Id (spec scenario) | Title | Priority | Test name |
|---|---|---|---|
| connections-S33 | Select with Ctrl, Shift and the checkbox | P0 | `connections_s33_selection_ctrl_shift_and_done` |
| connections-S34 | The Run sheet checks its choice | P0 | `connections_s34_run_sheet_needs_a_complete_choice` |
| connections-S35 | Run closes the sheet at once; the run is a row with its words; Details | P0 | `connections_s35_run_closes_the_sheet_at_once_and_the_run_is_a_row_above_the_table` |
| connections-S35 | The same by clicks, and back from another page | P0 | `connections_s35_run_prune_closes_the_sheet_at_once_and_the_row_says_the_summary` |
| connections-S36 | Partial failure: the failed row, Details, Retry runs the failed target only | P0 | `connections_s36_one_failure_is_named_in_the_row_and_retry_runs_only_that_one` |
| connections-S37 | Cancel | P0 | `connections_s37_cancel_stops_what_runs_and_what_waits` |
| connections-S57 | Leaving the page does not stop the run | P0 | `connections_s37_leaving_the_page_does_not_stop_the_run` |
| connections-S57 | The same in the window: the row is back after a visit to Images | P0 | `connections_s35_run_prune_closes_the_sheet_at_once_and_the_row_says_the_summary` |
| connections-S58 | The row in each state (ids drawn, no sheet in the way) | P1 | `connections_s42_fleet_ids_are_drawn` |
| connections-S59 | Test and Add stay in their sheets (a rule; the Test and Add cases keep their sheets) | P2 | no new test |
| connections-S38 | A prod target asks twice | P0 | `connections_s38_prod_asks_a_second_time` |
| connections-S39 | A cluster is skipped | P1 | `connections_s39_a_cluster_is_skipped_by_image_and_container_actions` |
| connections-S40 | A favourite down for a minute: one notification | P0 | `connections_s40_a_favourite_down_for_a_minute_is_announced_once` |
| connections-S41 | Back: said once | P0 | `connections_s41_back_is_announced_once` |
| connections-S42 | Every fleet state can be drawn (the run as a row: running, failed, done, cancelled; Details) | P1 | `connections_s42_fleet_ids_are_drawn` |
