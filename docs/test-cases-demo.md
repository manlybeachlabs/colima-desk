# Test cases: Colima Desk Demo

Spec: [spec-demo.md](spec-demo.md). Crate: `apps/colima_desk_demo`.

| Id | Title | Priority | Test name |
|---|---|---|---|
| demo-S02 (CASE-DEMO-01) | Every scenario offered on a Mac and on Linux loads its world | P0 | `case_demo_01_every_scenario_loads_its_world_on_both_hosts` |
| demo-S01, demo-S03 (CASE-DEMO-02) | Scenario ids are unique, every group has one, the default is offered on both systems | P0 | `case_demo_02_ids_are_unique_and_every_group_has_a_scenario_on_some_host` |
| demo-S02 (CASE-DEMO-03) | Each system gets only its own worlds | P0 | `case_demo_03_each_host_gets_only_its_own_worlds` |
| demo-S01 (CASE-DEMO-04) | `--scenario` takes a known id and refuses an unknown one in words | P1 | `case_demo_04_scenario_flag_takes_known_ids_only` |
| demo-S06 (CASE-DEMO-05) | The Scenarios menu: two actions, then groups with the current scenario checked | P1 | `case_demo_05_the_scenarios_menu_checks_the_current_one` |
| demo-S03, demo-S04, demo-S05 | Choose a scenario in the Scenarios window, the window opens on its page; Start Again | P0 | explore run on Linux (Xvfb, test socket) and on the Mac; no automated flow yet |
| demo-S09 (CASE-DEMO-06) | The Connection Manager's four scenarios are offered on a Mac and on Linux | P0 | `case_demo_06_the_connection_manager_scenarios_are_offered_on_both_hosts` |
| demo-S11 (CASE-DEMO-07) | The migration and cluster sign-in scenarios, and the part 1 ones that open a connection's window, open on Overview | P1 | `case_demo_07_migration_and_sign_in_scenarios_open_on_overview` |
| demo-S04, demo-S07, demo-S10 | The demo starts on the Connection Manager; a scenario reopens it; closing the last window quits | P1 | explore run on Linux (Xvfb, test socket); gap: no test |
