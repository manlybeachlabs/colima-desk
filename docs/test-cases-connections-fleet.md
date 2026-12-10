# Test cases: Fleet actions and the watch on favourites (CON-T3)

Test names start with the spec id in lower case: `connections_s<nn>_<what>`. The runner tests (no window, the remote fake world) are in `crates/desk_core/src/fleet/tests.rs`; the reducer tests in `crates/desk_state/src/fleet/tests.rs` (exhaustive `TcaStore`); view tests and the flow in `crates/desk_ui/tests/connections_fleet.rs`. Views are also proved by the pictures (`--state`).

Folders: crates/desk_core/src/fleet crates/desk_state/src/fleet.rs crates/desk_ui/src/connections/fleet

| Id (spec scenario) | Title | Priority | Test name |
|---|---|---|---|
| connections-S33 | Select with Ctrl, Shift and the checkbox | P0 | `connections_s33_selection_ctrl_shift_and_done` |
| connections-S34 | The Run sheet checks its choice | P0 | `connections_s34_run_sheet_needs_a_complete_choice` |
| connections-S35 | One row per target, a limit, progress | P0 | `connections_s35_prune_runs_on_each_host_with_its_own_result` |
| connections-S36 | Partial failure and the summary | P0 | `connections_s36_one_failure_is_named_in_the_summary` |
| connections-S37 | Cancel | P0 | `connections_s37_cancel_stops_what_runs_and_what_waits` |
| connections-S38 | A prod target asks twice | P0 | `connections_s38_prod_asks_a_second_time` |
| connections-S39 | A cluster is skipped | P1 | `connections_s39_a_cluster_is_skipped_by_image_and_container_actions` |
| connections-S40 | A favourite down for a minute: one notification | P0 | `connections_s40_a_favourite_down_for_a_minute_is_announced_once` |
| connections-S41 | Back: said once | P0 | `connections_s41_back_is_announced_once` |
| connections-S42 | Every fleet state can be drawn | P1 | `connections_s42_fleet_ids_are_drawn` |
