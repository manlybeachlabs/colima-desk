# Test cases: durable operations and Colima on a remote host (AGT-004, AGT-007)

Areas `ops` (the operation store and manager, `apps/deskd/src/ops`) and `colima` (machine operations, `apps/deskd/src/colima`). Spec:
`docs/spec-agent.md`, section "Durable operations". Tests: `apps/deskd/tests/ops.rs`, `apps/deskd/tests/colima.rs` and unit tests next to the code.

A long action (pull, machine start, prune) runs on the host in a worker that does not belong to the SSH session. It writes one small state file
per operation under the agent's data folder (`$DESKD_DATA_DIR`, else `$XDG_DATA_HOME/deskd`, else `$HOME/.local/share/deskd`, then `ops/`).
A new session of `deskd` on the same host reads those files, so the app sees the progress and the result again. A file whose owner stopped
beating (no heartbeat for ten seconds while it says "running") shows as failed with a plain message. Finished files go after a day.
Every test uses a temp folder for the state; none touches a real engine, `~/.colima` or `~/.ssh`.

| Case | Title | Test name |
|---|---|---|
| CASE-OPS-01 | A state file round trips, is written whole (no half file), a damaged file is skipped, an id that is not a plain name is refused | `case_ops_01_store_round_trip` |
| CASE-OPS-02 | Cleanup removes finished operations older than a day and keeps younger ones and running ones; orphan cancel marks go | `case_ops_02_cleanup_after_a_day` |
| CASE-OPS-03 | An operation runs: progress lines, fraction and steps are in the file as it goes; it ends `succeeded` with every step done | `case_ops_03_runs_and_records_progress` |
| CASE-OPS-04 | A failing operation ends `failed` with the plain error (code, message, hint) and its running step failed | `case_ops_04_failure_is_recorded` |
| CASE-OPS-05 | Cancel from another process (another manager on the same folder) stops the work and ends `cancelled`; cancelling a finished one is fine; an unknown id is an error | `case_ops_05_cancel_from_another_process` |
| CASE-OPS-06 | A running record whose owner stopped beating shows `failed` ("The agent that ran this stopped"); a fresh one shows `running` | `case_ops_06_lost_owner_shows_failed` |
| CASE-OPS-07 | **The stream drops in the middle of an operation**: the session ends, the work goes on, a new session over the real protocol sees the progress so far in a snapshot, then more lines by events, then the result | `case_ops_07_drop_and_reattach_over_the_protocol` |
| CASE-OPS-08 | `updates()` sends the whole queue again at every change and stops when the receiver is dropped | `case_ops_08_updates_stream` |
| CASE-OPS-09 | A pull records layer lines once per status, the overall fraction, and ends with "Pulled <reference>" | `case_ops_09_pull_operation` |
| CASE-OPS-10 | A prune records what it removed and the space it gave back | `case_ops_10_prune_operation` |
| CASE-OPS-11 | `wait_idle` returns when the running operations end (deskd stays alive after its stream ends), and times out when they do not | `case_ops_11_wait_idle` |
| CASE-OPS-12 | The kept progress lines are bounded and writes are not one per line; the last line and the final state are always written | `case_ops_12_bounded_lines_and_writes` |
| CASE-OPS-13 | A second operation on the same target and subject is refused while the first runs ("default is already starting"), also from another process; another subject is fine | `case_ops_13_one_at_a_time_per_subject` |
| CASE-OPS-14 | A worker that panics ends `failed`, not `running` forever | `case_ops_14_panicking_work_fails` |
| CASE-COLIMA-01 | Starting a machine runs Colima's lines into steps: the machine, then Docker, with the lines as printed; all steps done at the end | `case_colima_01_start_steps` |
| CASE-COLIMA-02 | A start that fails fails its running step and carries Colima's error | `case_colima_02_start_failure` |
| CASE-COLIMA-03 | Create plans the download step, takes the machine's name as target, and the machine exists after | `case_colima_03_create` |
| CASE-COLIMA-04 | Stop, force stop and delete are operations without steps | `case_colima_04_stop_and_delete` |
| CASE-COLIMA-05 | The `Machines` calls wait for the operation and return its result; reads pass through | `case_colima_05_machines_trait_waits` |
| CASE-COLIMA-06 | Colima's lines read into steps, fractions and plain words (golden lines of Colima 0.10) | `case_colima_06_line_reader` |
| CASE-COLIMA-07 | An edit that turns Kubernetes on plans the Kubernetes steps and says why it restarts | `case_colima_07_edit_purpose` |
| CASE-COLIMA-08 | The caller of a start stops waiting (the session dropped): the operation still ends, and its result is in the queue | `case_colima_08_caller_gone_operation_goes_on` |
| CASE-COLIMA-09 | An unknown machine fails at once with the adapter's "not found" error, before any operation starts | `case_colima_09_unknown_machine` |
| CASE-COLIMA-10 | Over the real protocol: a start on the fake world, the app sees its progress and result in the operations queue | `case_colima_10_start_seen_through_the_agent` |
| CASE-COLIMA-11 | `ColimaMachines` is the machine control of a remote host: a start, a stop and an edit run the real adapter (`colima start --profile ...`, the new CPU count in the edit), Colima's lines are the operation's lines | `case_colima_11_the_colima_adapter_is_the_control` |
