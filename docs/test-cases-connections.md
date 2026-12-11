# Test cases: Connections page and Add connection sheet (CON-T1)

Test names start with the spec id in lower case: `connections_s<nn>_<what>`. Reducer tests (no window) are in `crates/desk_state/src/connections.rs`; view tests in `crates/desk_ui/src/connections/`. Views are also proved by the pictures (`--state`) and the flow `Scripts/ui/rs-flows/connections-add.json`.

Folders: crates/desk_state/src/connections.rs crates/desk_ui/src/connections

| Id (spec scenario) | Title | Priority | Test name |
|---|---|---|---|
| connections-S01 | Loading state before the answer | P1 | `connections_s01_loading_until_the_list_answers` |
| connections-S02 | Rows carry the facts; Colima machines are left out | P0 | `connections_s02_rows_show_facts_and_skip_colima` |
| connections-S03 | Unreachable row gives its cause | P0 | `connections_s03_unreachable_row_says_why` |
| connections-S04 | Grouped by first tag, prod first, favourites in their own section | P0 | `connections_s04_groups_by_tag` |
| connections-S05 | Text filter | P0 | `connections_s05_filter_by_text` |
| connections-S06 | Tag chip | P1 | `connections_s06_filter_by_tag` |
| connections-S07 | Favourite star | P1 | `connections_s07_favourite_is_stored` |
| connections-S08 | Selection | P0 | `connections_s08_select_shows_detail` |
| connections-S09 | Test again on an unreachable connection | P1 | `connections_s09_retest_unreachable` |
| connections-S10 | Edit | P1 | `connections_s10_edit_name_and_tags` |
| connections-S11 | Remove names the connection | P0 | `connections_s11_remove_asks_naming_the_host` |
| connections-S12 | Confirm and cancel Remove | P0 | `connections_s12_remove_confirm_and_cancel` |
| connections-S13 | Empty page | P1 | `connections_s13_empty_page` |
| connections-S14 | List cannot be read | P0 | `connections_s14_error_and_retry` |
| connections-S15 | Refresh | P2 | `connections_s15_refresh_keeps_selection` |
| connections-S16 | Sheet opens on SSH with three tabs | P0 | `connections_s16_add_opens_the_sheet` |
| connections-S17 | SSH hosts and the one already added | P0 | `connections_s17_ssh_hosts_listed` |
| connections-S18 | Typed address | P0 | `connections_s18_typed_address` |
| connections-S19 | Docker socket | P2 | `connections_s19_socket_is_stored` |
| connections-S20 | Test shows the engine version | P0 | `connections_s20_test_shows_engine` |
| connections-S21 | Test failures and the terminal button | P0 | `connections_s21_test_failures_and_terminal` |
| connections-S22 | Add puts it on the page; refusal keeps the sheet | P0 | `connections_s22_add_ssh` |
| connections-S23 | Kubernetes tab reads the kubeconfig | P0 | `connections_s23_kubeconfig_contexts` |
| connections-S24 | Another kubeconfig path | P2 | `connections_s24_other_path` |
| connections-S25 | Test lists namespaces; expired token | P0 | `connections_s25_kube_test` |
| connections-S26 | Add ticked contexts | P0 | `connections_s26_add_ticked_contexts` |
| connections-S27 | Import lists remote Docker contexts | P0 | `connections_s27_import_lists_remote_contexts` |
| connections-S28 | Import adds the ticked ones | P0 | `connections_s28_import_adds` |
| connections-S29 | Keyboard reach and ids | P1 | `connections_s29_ids_are_drawn` |
| connections-S30 | Every named state draws | P0 | `connections_s30_every_state_draws` |
| connections-S31 | Remove sentence names host and prod tag | P1 | `connections_s31_confirmation_names_host` |
| connections-S32 | A failed action shows a banner | P1 | `connections_s32_failed_action_banner` |
| connections-S43 | The table with search, chips, Group and Sort on top | P0 | `connections_s43_table_header_and_chips` |
| connections-S44 | Tag and status chips with their counts | P0 | `connections_s44_chips_filter_by_tag_and_status` |
| connections-S45 | Sort by header and by menu | P0 | `connections_s45_sort_orders_rows` |
| connections-S46 | Group by tag, kind, none; favourites on top | P0 | `connections_s46_group_and_favourites_section` |
| connections-S47 | Detail actions and facts | P0 | `connections_s47_detail_has_actions_and_facts` |
| connections-S48 | Use switches and keeps the page | P0 | `connections_s48_use_switches_the_connection` |
| connections-S49 | Edit changes every field | P0 | `connections_s49_edit_changes_every_field` |
| connections-S50 | Duplicate | P1 | `connections_s50_duplicate_adds_a_copy` |
| connections-S51 | Copy SSH Command, Open in Terminal | P1 | `connections_s51_copy_ssh_command_and_terminal` |
| connections-S52 | Remove several, prod asks twice | P0 | `connections_s52_remove_several` |
| connections-S53 | Add many from ~/.ssh/config | P0 | `connections_s53_add_many_from_the_config` |
| connections-S54 | The empty page offers the config | P1 | `connections_s54_empty_page_offers_the_config` |
| connections-S55 | Many connections stay fast | P1 | `connections_s55_many_connections_type_ahead` |
| connections-S56 | The states of the page can all be drawn | P1 | `connections_s56_many_hosts_states_draw` |
