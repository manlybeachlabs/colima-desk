# Test cases: connections, one window each, and the Connection Manager (IA-T1)

Spec: [spec-connections-ia.md](spec-connections-ia.md). `CASE-IA-<n>` covers the `ia-S<n>` scenarios named in its row. Reducer cases
(no window) are in `crates/desk_state/tests/connections_ia.rs` and `crates/desk_state/src/manager.rs`; view cases in
`crates/desk_ui/tests/manager.rs` and `crates/desk_ui/tests/shell.rs`; the windows in `apps/colima_desk/src/app.rs`. Flows (by test id,
`castle_xrun`): `Scripts/ui/rs-flows/ia-manager.json`, `ia-manager-empty.json`, `ia-machine-picker.json`, `ia-local-engine.json`.

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-IA-01 | ia-S01, ia-S02, ia-S05 | A Colima machine, its k3s context and its Docker context belong to Colima on this computer; Docker Desktop, OrbStack, Podman are each a local connection with the cube icon | P0 | `case_ia_01_colima_machines_are_one_connection_and_local_engines_their_own` |
| CASE-IA-02 | ia-S03, ia-S04 | SSH, TLS and TCP hosts and kubeconfig clusters keep their own connection and kind | P0 | `case_ia_02_hosts_and_clusters_keep_their_own_connection` |
| CASE-IA-03 | ia-S06, ia-S14 | Picking the machine `work` in the Colima window changes the target only: the window's connection, its head and its title stay | P0 | `case_ia_03_picking_a_machine_never_changes_the_connection` |
| CASE-IA-04 | ia-S06 | No action of the window changes its connection: selecting a target of another connection, a page jump that names one, a start target of another connection, a reload, a connection that stops answering | P0 | `case_ia_04_no_action_changes_the_window_connection` |
| CASE-IA-05 | ia-S10 | Switch Host…, the switcher chord and choosing another connection ask the app for the manager or for that connection's window | P0 | `case_ia_05_switch_and_choose_ask_the_app_and_keep_the_connection` |
| CASE-IA-06 | ia-S11 | A removed connection keeps its window: no target, a toast, no switch | P1 | `case_ia_06_a_removed_connection_keeps_its_window` |
| CASE-IA-07 | ia-S12, ia-S13, ia-S15 | The machine picker lists only the Colima machines; a local engine, host or cluster window has none | P0 | `case_ia_07_the_picker_lists_only_colima_machines` |
| CASE-IA-08 | ia-S16, ia-S17 | The Colima window opens on default when it runs, else the first running machine; a local window opens on its engine; no machine leaves no target | P0 | `case_ia_08_each_window_opens_on_its_own_target` |
| CASE-IA-09 | ia-S18, ia-S19, ia-S24 | The Colima sidebar has Pods and Services only when the chosen machine runs Kubernetes; the page on show keeps its row | P0 | `case_ia_09_colima_sidebar_follows_the_chosen_machine` |
| CASE-IA-10 | ia-S20, ia-S21, ia-S22, ia-S23 | The sidebar of a local engine, a remote host and a cluster | P0 | `case_ia_10_the_sidebar_fits_each_kind` |
| CASE-IA-11 | ia-S08 | The window title is "<connection> — <page>" and follows the page only | P0 | `case_ia_11_the_title_is_connection_then_page` |
| CASE-IA-12 | ia-S28, ia-S29, ia-S32 | The manager lists Colima first under This computer, the added local engines, then hosts and clusters under Remote, each with its where line | P0 | `case_ia_12_manager_groups_and_where_lines` |
| CASE-IA-13 | ia-S29, ia-S36 | A cluster whose sign-in expired reads "sign in needed" with Sign in; Sign in tests it again | P0 | `case_ia_13_a_cluster_that_needs_sign_in_has_the_button` |
| CASE-IA-14 | ia-S30 | Up, Down, Home, End move the highlight without wrap; Return opens the highlighted connection | P0 | `case_ia_14_keys_walk_the_list_and_return_opens` |
| CASE-IA-15 | ia-S31 | The search matches name, address and tag in any case; nothing matches says so; an address offers Add as an SSH host | P0 | `case_ia_15_search_filters_and_offers_an_address` |
| CASE-IA-16 | ia-S32, ia-S33 | Found engines are suggestions until added; Add saves the choice in the settings and moves the row | P0 | `case_ia_16_found_engines_are_suggestions_until_added` |
| CASE-IA-17 | ia-S34 | No saved connection: the empty state with the three actions and the suggestions | P0 | `case_ia_17_empty_state_offers_the_three_actions` |
| CASE-IA-18 | ia-S35 | The three actions and + New ask for the Colima window (first run or Machines), the suggestions, and the Add sheet on SSH | P0 | `case_ia_18_the_three_actions_route_to_the_flows` |
| CASE-IA-19 | ia-S26, ia-S38 | The checkbox is kept in the settings; the start opens the manager, or the last connection when the box is off | P0 | `case_ia_19_show_on_start_and_the_start_choice` |
| CASE-IA-20 | ia-S37 | Opening the manager tests only the remote answers older than a minute | P1 | `case_ia_20_opening_tests_only_stale_answers` |
| CASE-IA-21 | ia-S26, ia-S28, ia-S29 | View: the manager window draws both panes with its test ids | P0 | `case_ia_21_view_the_manager_draws_both_panes` |
| CASE-IA-22 | ia-S34 | View: the empty state draws the three cards and the suggestions | P0 | `case_ia_22_view_the_empty_state_draws_the_cards` |
| CASE-IA-23 | ia-S09, ia-S18 | View: the locked window draws the connection head (no switcher button) and only the rows that fit | P0 | `case_ia_23_view_the_head_names_the_connection_and_rows_fit` |
| CASE-IA-24 | ia-S07, ia-S39 | One window per connection: opening it again finds the open one; the chords of the manager | P0 | `case_ia_24_one_window_per_connection_and_the_manager_chords` |
| CASE-IA-25 | ia-S12, ia-S14 | Flow: in the Colima window the picker changes the machine and the head and title stay | P0 | flow `ia-machine-picker` |
| CASE-IA-26 | ia-S26 to ia-S30 | Flow: the manager opens at start, lists the connections, Return opens a window | P0 | flow `ia-manager` |
| CASE-IA-27 | ia-S34, ia-S33 | Flow: the empty manager offers the three actions and Add on a found engine | P0 | flow `ia-manager-empty` |
| CASE-IA-28 | ia-S20 | Flow: a local engine's window has the Docker rows only | P1 | flow `ia-local-engine` |
