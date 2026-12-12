# Test cases: first run fixes (job fr2-first-run-fixes)

The defects the coordinator's explore test of fr1 found: Skip for Now landed on an engine nobody chose, two Colima rows shared one test id, the
sidebar switcher claimed Docker while nothing runs, and a stopped non-Colima engine was told "Start the machine". The ids CASE-SET-57, 62, 63 and 65
are the settings spec's (first run); `docs/test-cases-settings.md` lists them now (with their priorities); these rows keep the job's own record.

| Id | Title | Priority | Test name |
|---|---|---|---|
| CASE-SET-57 | Skip opens on the Colima default (stopped, with its own Start), else the first machine, else the first engine; a not-running non-Colima engine says "<name> is not running. Open <name>, then Try Again", never "Start the machine" | P1 | `case_set_57_nothing_runs_the_window_opens_on_the_colima_default`, `case_set_57_a_missing_socket_names_the_engine_not_the_machine`, `case_set_57_the_stopped_machine_page_starts_the_machine`, `case_set_57_skip_with_nothing_running_lands_on_the_stopped_machine`, `case_set_57_a_stopped_docker_engine_names_itself_on_the_containers_page` |
| CASE-SET-62 | No two elements on one screen share an id (first run in every state, every page; the driver step `expectUniqueIds`) | P1 | `case_set_62_every_row_start_has_its_own_id_and_the_main_one_starts_default`, `case_set_62_the_start_of_another_row_starts_that_machine`, `case_set_62_no_screen_has_two_elements_with_one_id`, `case_set_62_every_page_draws_each_id_once` |
| CASE-SET-63 | While nothing runs the switcher says "Nothing running", not "Docker" | P1 | `case_set_63_the_switcher_does_not_claim_docker_while_nothing_runs` |
| CASE-SET-65 | The owner's four sockets (system, arcbox, kiri running, orbstack, Colima default stopped) open on kiri's Containers, no question | P1 | `case_set_65_the_owners_four_sockets_open_on_the_running_kiri` |
| CASE-FR2-08 | After Start default the toolbar says the machine runs (no stale "Stopped" taking the room of "This Mac ·") | P2 | `case_fr2_08_after_start_default_the_toolbar_says_the_machine_runs` |
