# Test cases: first run fixes (job fr2-first-run-fixes)

The defects the coordinator's explore test of fr1 found: Skip for Now landed on an engine nobody chose, two Colima rows shared one test id, the
sidebar switcher claimed Docker while nothing runs, and a stopped non-Colima engine was told "Start the machine".

| Id | Title | Priority | Test name |
|---|---|---|---|
| CASE-FR2-01 | Nothing runs: the window opens on the Colima default, else the first machine, else the first engine | P1 | `case_fr2_01_nothing_runs_the_window_opens_on_the_colima_default` |
| CASE-FR2-02 | A socket that is not Colima's never says "the machine" | P1 | `case_fr2_02_a_missing_socket_names_the_engine_not_the_machine` |
| CASE-FR2-03 | The switcher does not claim Docker while nothing runs | P1 | `case_fr2_03_the_switcher_does_not_claim_docker_while_nothing_runs` |
| CASE-FR2-04 | Every Start button of the first run has its own id; the main one is also `first-run.start` | P1 | `case_fr2_04_every_row_start_has_its_own_id_and_the_main_one_starts_default` |
| CASE-FR2-05 | No two elements of a screen share an id (first run in every state, and every page) | P1 | `case_fr2_05_no_screen_has_two_elements_with_one_id`, `case_fr2_05_every_page_draws_each_id_once` |
| CASE-FR2-06 | Skip for Now with nothing running lands on the Colima default and its own Start | P1 | `case_fr2_06_skip_with_nothing_running_lands_on_the_stopped_machine` |
| CASE-FR2-07 | A stopped engine that is not Colima says which engine and what to do | P1 | `case_fr2_07_a_stopped_docker_engine_names_itself_on_the_containers_page` |
| CASE-FR2-08 | The Containers subtitle keeps the connection like the other pages | P2 | `case_fr2_08_the_containers_subtitle_names_the_connection` |
| CASE-FR2-06b | The stopped machine's Containers page has its own Start | P1 | `case_fr2_06_the_stopped_machine_page_starts_the_machine` |
