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
| CASE-IA-29 | ia-S45, ia-S46, ia-S47, ia-S48, ia-S49 | Colima's Overview: the machine's headline and facts, the counts, up to six running containers, the docker CLI line | P0 | `case_ia_29_colima_overview_summarises_the_machine` |
| CASE-IA-30 | ia-S46, ia-S47, ia-S48 | Start and Stop from the machine card; a count and a running container open their page with the selection | P0 | `case_ia_30_start_stop_and_the_jumps` |
| CASE-IA-31 | ia-S51, ia-S53 | A local engine's and a cluster's Overview: no machine card, no docker CLI line; a cluster counts namespaces and pods | P0 | `case_ia_31_local_engine_and_cluster_overviews` |
| CASE-IA-32 | ia-S55, ia-S56, ia-S57 | The migration card: shown with what Docker Desktop has, Review and copy… asks for the sheet, the close is kept in the settings | P0 | `case_ia_32_the_migration_card` |
| CASE-IA-33 | ia-S62, ia-S63, ia-S64 | Sign in waits for the browser, then the cluster is tested again and answers | P0 | `case_ia_33_sign_in_waits_then_the_cluster_answers` |
| CASE-IA-34 | ia-S62, ia-S63 | Cancel stops the wait (the live adapter kills kubectl and its sign-in plugin at once, never the browser: CASE-EKUBE-32); a failed sign-in says why and offers Sign in again | P0 | `case_ia_34_cancel_and_failure_of_the_sign_in` |
| CASE-IA-35 | ia-S53, ia-S61 | A cluster that needs sign-in: "Sign in needed" and only the sign-in card, no cluster data | P0 | `case_ia_35_a_cluster_that_needs_sign_in_shows_only_the_card` |
| CASE-IA-36 | ia-S42, ia-S43, ia-S49 | Picking a machine changes the scope only, never the Docker context; Use for docker command switches the context only | P0 | `case_ia_36_the_docker_context_and_the_scope_are_apart` |
| CASE-IA-37 | ia-S45, ia-S56, ia-S65 | Overview fits every kind; a remote engine picked on the first run moves the Colima window to Overview; the sheet request | P0 | `case_ia_37_overview_fits_every_window_and_the_first_run_moves_on` |
| CASE-IA-38 | ia-S41, ia-S42, ia-S43 | Flow: the picker in the head lists the machines titled Machines with the docker CLI mark; a pick changes the scope only | P0 | flow `ia-picker-scope` |
| CASE-IA-39 | ia-S45, ia-S46, ia-S48 | Flow: the window opens on Overview; a running container opens Containers | P0 | flow `ia-overview` |
| CASE-IA-40 | ia-S55, ia-S56, ia-S59, ia-S60 | Flow: the migration card opens the Migrate sheet; the copy ends with the check and how to go back | P0 | flow `ia-migrate-card` |
| CASE-IA-41 | ia-S61, ia-S62, ia-S63 | Flow: a cluster's Overview says Sign in needed; Sign in waits, then the cluster shows | P0 | flow `ia-sign-in` |
| CASE-IA-42 | ia-S59 | Flow: not enough disk room on the machine says so and Copy stays off | P1 | flow `ia-migrate-low-disk` |
| CASE-IA-43 | ia-S59, ia-S60 | The copy that does not fit is said and Copy is off; after a copy the machine is checked and what is missing is named | P0 | `case_ia_43_the_disk_check_and_the_check_after_the_copy` |
| CASE-IA-44 | ia-S55, ia-S60 | The card counts only what the machine lacks; after a copy of everything Overview reads again, its counts grow and the card hides (and stays hidden on the next read); after a copy of the images only it shows the rest | P0 | `case_ia_44_after_a_copy_the_counts_refresh_and_the_card_shows_what_is_left` |
| CASE-IA-45 | ia-S59 | Live: the client reads the machine's free disk from the machine's usage (size less used) and the sheet asks for it when the names lack it; a usage that cannot be read leaves it unknown, so nothing blocks the copy | P0 | `case_ia_45_the_live_names_carry_the_machine_free_disk`, `case_ia_45_the_sheet_asks_for_the_room_when_the_names_lack_it` |
| CASE-IA-46 | ia-S68 | OrbStack as a source: live, the `orbstack` context that answers is listed after Docker Desktop (one that does not answer is not); the card and the sheet name OrbStack, copy from it and say how to go back; with both, the sheet offers the choice and switches | P0 | `case_ia_46_the_live_sources_list_orbstack_after_docker_desktop`, `case_ia_46_orbstack_is_a_source_of_the_card_and_the_sheet`, `case_ia_46_the_sheet_offers_docker_desktop_and_orbstack` |
| CASE-IA-47 | ia-S68 | Flow: OrbStack alone: the card names OrbStack, the sheet copies from it, the result says docker context use orbstack, the card hides | P0 | flow `ia-migrate-orbstack` |
| CASE-IA-48 | ia-S68 | Flow: Docker Desktop and OrbStack: the sheet offers Copy from with both, Docker Desktop first; choosing OrbStack reads it | P1 | flow `ia-migrate-both` |
| CASE-IA-49 | ia-S47 | A Colima machine with Kubernetes on counts its pods after the Docker counts and the count opens Pods; with Kubernetes off, or pods that cannot be read, there is no pods count | P0 | `case_ia_49_a_colima_machine_with_kubernetes_counts_its_pods` |
| CASE-IA-50 | ia-S59 | Images that share layers: the least room counts the shared part once; free room above it warns and keeps Copy on, below it turns Copy off; the live inventory reads each image's shared size | P0 | `case_ia_50_shared_layers_are_counted_once`, `case_ia_50_the_sheet_warns_when_shared_layers_may_fit`, `case_ia_50_shared_sizes_come_from_system_df` |
| CASE-IA-51 | ia-S45, ia-S58 | The first run's end lands on Overview (this window, or the other connection's window it opens); live: fresh settings, Colima's window opened from the manager shows Overview | P0 | `case_ia_51_the_first_run_ends_on_overview`, flow `live-ia-first-window` |
| CASE-IA-52 | ia-S33, ia-S67 | Live: Colima not installed and kiri running: the empty manager lists kiri under Found on this computer and Add saves it (the fakes write the other engines' contexts with no Colima too) | P0 | `case_ia_22_view_the_empty_state_draws_the_cards`, flow `live-ia-manager-found` |
| CASE-IA-53 | ia-S55 | Live: the fake Docker Desktop (FAKE_DOCKER_DESKTOP=1, busy-20's engine) next to compose-3's running `default`: Colima's Overview shows the migration card naming Docker Desktop; next to busy-20's `default`, which already has all of it, no card shows (nothing left to copy) | P0 | flows `live-ia-migrate-card`, `live-ia-migrate-nothing-to-copy` |
| CASE-IA-54 | ia-S36, ia-S61, ia-S62, ia-S63, backend-S20 | Live: a saved cluster whose sign-in expired (fake-kubectl `FAKE_KUBECTL_SIGNIN`): Overview's Sign in, Cancel, Sign in again: the card leaves for the cluster at once and does not come back on the next reads; the manager row's Sign in clears its badge the same way | P0 | `case_bkd_52_a_test_that_answers_is_the_reachability_at_once`, flows `live-ia-sign-in`, `live-ia-manager-sign-in` |
| CASE-IA-55 | ia-S71 | With no window open the Dock icon (the Mac) or a second launch (Linux) opens the start's window; an open window comes forward, a connection's before the manager (the Mac's Dock path is not run on Linux: the choice is the unit test, the call is `on_reopen`) | P0 | `case_ia_55_coming_forward_with_no_window_opens_the_start_window` |
| CASE-IA-56 | ia-S72, backend-S21 | The head says what Colima says: a machine stopped and started from the Machines page reads Stopped, then Running in the head while the window stays open | P0 | `case_bkd_53_a_machine_state_is_colimas_answer_not_an_older_poll`, `ia_s72_follow_reads_the_connections_again_quietly`, flow `live-head-follows-machine` |

