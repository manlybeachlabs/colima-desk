# Networks and Volumes: reducer tests added by the review fixes

Exhaustive `TcaStore` tests of the Networks page (`crates/desk_state/tests/networks_actions.rs`) and the Volumes page
(`crates/desk_state/tests/volumes_actions.rs`): every variant of the page `Action`, the Create sheet's `CreateAction` and `CreateDelegate`
(networks), the New Volume sheet's `NewVolumeAction` and `NewVolumeDelegate`, the Files child's `FilesAction`, and `EngineOffTap` is sent or
received by at least one test, each saying the exact state change. Fake worlds only (`busy-20`, `all-stopped`, `error`); Volumes also wraps the
fake volumes client to see closed helpers and to feed an import by hand. Ids are `networks-Snnn` and `volumes-Snnn` (nnn from 100 up, after the
scenarios of `docs/test-cases-networks.md` and `docs/test-cases-volumes.md`); test names are `networks_s<nnn>_<what_in_words>` and
`volumes_s<nnn>_<what_in_words>`.

| Id | Title | Priority | Test name |
|---|---|---|---|
| networks-S100 | Create sheet: typing a name sets it and drops an old failure | P1 | `networks_s100_create_name_changed_sets_the_name_and_drops_the_failure` |
| networks-S101 | Create sheet: the driver picker sets the driver index | P1 | `networks_s101_create_driver_selected_sets_the_driver` |
| networks-S102 | Create sheet: Advanced opens and closes | P1 | `networks_s102_create_advanced_toggled_flips_the_section` |
| networks-S103 | Create sheet: the IPv6 switch sets the flag both ways | P1 | `networks_s103_create_ipv6_changed_sets_the_flag` |
| networks-S104 | Create sheet: typing a subnet sets it and drops an old failure; a bad range keeps Create off (Swift S21) | P1 | `networks_s104_create_subnet_changed_sets_it_and_a_bad_range_keeps_create_off` |
| networks-S105 | Create sheet: Submit with an empty or taken name does nothing | P1 | `networks_s105_create_submit_with_a_bad_name_does_nothing` |
| networks-S106 | Create sheet: Submit creates the network, the sheet hands it to the page, which adds it, selects it and says so | P1 | `networks_s106_create_submit_adds_the_network_and_selects_it` |
| networks-S107 | Create sheet: a failed create stays in the sheet with the error and can be retried after an edit | P1 | `networks_s107_create_response_error_keeps_the_sheet_with_the_failure` |
| networks-S108 | Create sheet: a create the engine refuses (a name that appeared meanwhile) shows its message | P1 | `networks_s108_create_response_error_from_a_name_taken_meanwhile` |
| networks-S109 | Create sheet: Cancel tells the page, which closes the sheet without a toast | P1 | `networks_s109_create_cancel_closes_the_sheet` |
| networks-S110 | Create sheet: the delegate actions reach the page too when sent directly (Cancelled, Created) | P1 | `networks_s110_create_delegate_actions_are_handled_by_the_page` |
| networks-S111 | Create sheet: swiping it away dismisses it | P1 | `networks_s111_create_dismiss_closes_the_sheet` |
| networks-S112 | Create sheet: Submit while a create is running does nothing (no second create) | P1 | `networks_s112_create_submit_while_creating_does_nothing` |
| networks-S113 | Page: appearing loads the list and listens to events | P1 | `networks_s113_on_appear_loads_and_listens` |
| networks-S114 | Page: appearing with no machine stays idle and loads nothing | P1 | `networks_s114_on_appear_with_no_machine_stays_idle` |
| networks-S115 | Page: Refresh reads again without a Loading flash when the list is shown, and clears the notice | P1 | `networks_s115_refresh_does_not_flash_loading_and_clears_the_notice` |
| networks-S116 | Page: a failed read says Unavailable and the list is kept for the retry | P1 | `networks_s116_loaded_error_marks_the_page_failed_and_retry_reads_again` |
| networks-S117 | Page: a background read that fails after a good one marks the page failed but keeps the rows | P1 | `networks_s117_loaded_error_after_a_list_keeps_the_rows` |
| networks-S118 | Page: a fresh list drops a selection that vanished | P1 | `networks_s118_loaded_ok_drops_a_selection_that_vanished` |
| networks-S119 | Page: an event is quiet for 400 ms, then the list is read again; events inside the window make one read | P1 | `networks_s119_event_received_coalesces_into_one_reload` |
| networks-S120 | Page: the reload after an event does nothing before the first list or without a machine | P1 | `networks_s120_events_reload_due_needs_a_loaded_list_and_a_machine` |
| networks-S121 | Page: events reload the loaded list and keep the Loaded phase (no Loading flash) | P1 | `networks_s121_events_reload_due_reads_the_list_again` |
| networks-S122 | Page: a machine change clears the page, closes the sheet and reads the new machine | P1 | `networks_s122_target_changed_clears_the_page_and_reads_the_new_machine` |
| networks-S123 | Page: no machine any more empties the page and stops the event stream | P1 | `networks_s123_target_changed_to_none_empties_the_page_and_stops_listening` |
| networks-S124 | Engine off: Check again reads again; Start starts the machine in place and then reads the list | P1 | `networks_s124_engine_off_start_starts_the_machine_and_reads_again` |
| networks-S125 | Engine off: Open Machines jumps to the Machines page | P1 | `networks_s125_engine_off_open_machines_jumps_to_the_machines_page` |
| networks-S126 | Engine off: Start without a machine does nothing | P1 | `networks_s126_engine_off_start_without_a_machine_does_nothing` |
| networks-S127 | Engine off: a start that fails says Unavailable and leaves the starting state | P1 | `networks_s127_engine_start_finished_error_marks_the_page_failed` |
| networks-S128 | Engine off: a start that the engine refuses ends in the failed page, not in the starting state | P1 | `networks_s128_engine_off_start_on_a_world_that_fails` |
| networks-S129 | Filter: matches the name, the driver and the subnet; Clear shows all again | P1 | `networks_s129_filter_changed_matches_name_driver_and_subnet` |
| networks-S130 | Filter: nothing matches shows no rows; blanks do not filter | P1 | `networks_s130_filter_with_no_match_shows_no_rows_and_blanks_are_ignored` |
| networks-S131 | Sort: a new field starts at its own direction, the same field flips it (Swift S28) | P1 | `networks_s131_sort_tapped_picks_the_field_and_flips_the_direction` |
| networks-S132 | Selection: a row opens its detail, the same row closes it, Close detail clears it | P1 | `networks_s132_row_tapped_toggles_the_selection_and_close_detail_clears_it` |
| networks-S133 | Escape: closes a dialog first, then the sheet, then the detail | P1 | `networks_s133_escape_pressed_closes_the_front_most_thing_first` |
| networks-S134 | Fold: unused networks sit under a fold that opens and closes; selecting inside it keeps it open and closing it closes the detail | P1 | `networks_s134_inactive_fold_toggled_opens_closes_and_closes_a_detail_inside` |
| networks-S135 | New network: opens the sheet with the names in use, only after the list is read | P1 | `networks_s135_new_tapped_opens_the_sheet_with_the_taken_names_once_loaded` |
| networks-S136 | New network: without a machine nothing opens | P1 | `networks_s136_new_tapped_without_a_machine_does_nothing` |
| networks-S137 | Delete: a built-in, an unknown id and a network in use never reach the confirmation; an unused one asks, Cancel closes | P1 | `networks_s137_delete_tapped_asks_only_for_an_unused_network` |
| networks-S138 | Delete selected (Delete key / menu): nothing selected does nothing, a selection asks as the row would | P1 | `networks_s138_delete_selected_tapped_asks_about_the_selection` |
| networks-S139 | Delete: Delete removes the network, the selection and says so; the toast goes after its time | P1 | `networks_s139_delete_confirmed_removes_the_network_and_clears_the_selection` |
| networks-S140 | Delete: a failed removal shows a notice that stays until dismissed, and keeps the row | P1 | `networks_s140_delete_response_error_shows_a_notice_until_dismissed` |
| networks-S141 | Delete: a response for a network the page no longer lists says "network" | P2 | `networks_s141_delete_response_for_an_unknown_network_still_toasts` |
| networks-S142 | Blocked: the dialog's "Show container" closes it and opens the Containers page on the first container by name | P1 | `networks_s142_blocked_show_container_opens_the_containers_page_on_the_first_container` |
| networks-S143 | Containers jump: a name no container has is passed on as it is | P1 | `networks_s143_open_container_tapped_with_an_unknown_name_uses_the_name` |
| networks-S144 | Containers jump: without a machine nothing is looked up | P1 | `networks_s144_open_container_tapped_without_a_machine_does_nothing` |
| networks-S145 | Containers jump: a found container opens the Containers page selected | P1 | `networks_s145_container_found_opens_the_containers_page` |
| networks-S146 | Prune: asks first, only once the list is read; Cancel closes it | P1 | `networks_s146_prune_tapped_asks_once_loaded_and_cancel_closes` |
| networks-S147 | Prune: removes the unused networks, drops a selection that went, says how many; nothing to remove says so | P1 | `networks_s147_prune_response_ok_removes_what_the_engine_removed` |
| networks-S148 | Prune: a failed prune shows a notice and stops working | P1 | `networks_s148_prune_response_error_shows_a_notice` |
| networks-S149 | Prune: without a machine nothing runs | P1 | `networks_s149_prune_confirmed_without_a_machine_does_nothing` |
| networks-S150 | Copy ID: the page changes nothing (the view puts the id on the pasteboard) | P2 | `networks_s150_copy_id_tapped_changes_nothing` |
| networks-S151 | Search field: focus is kept in the state both ways | P2 | `networks_s151_set_search_focused_keeps_the_focus` |
| networks-S152 | Toast: a second toast restarts the timer, the first one's expiry does not clear it early | P2 | `networks_s152_toast_expired_after_a_second_toast_waits_the_full_time` |
| networks-S153 | Everything at once off, then on: a long preamble may be skipped but the action under test is still exact | P2 | `networks_s153_exhaustivity_off_for_the_preamble_and_on_for_the_action` |
| volumes-S100 | New Volume: typing a name sets it, drops an old failure and the name is checked while typing | P1 | `volumes_s100_new_volume_name_changed_sets_the_name_and_drops_the_failure` |
| volumes-S101 | New Volume: Create with a name that has a problem does nothing | P1 | `volumes_s101_new_volume_create_tapped_with_a_bad_name_does_nothing` |
| volumes-S102 | New Volume: Create makes the volume; the sheet hands it to the page, which adds it in order, selects it and says so | P1 | `volumes_s102_new_volume_created_adds_the_volume_and_selects_it` |
| volumes-S103 | New Volume: Create is allowed with an empty name; Docker picks one | P1 | `volumes_s103_new_volume_create_with_an_empty_name_lets_docker_pick_one` |
| volumes-S104 | New Volume: a failed create stays in the sheet with the engine's words; typing again drops them (Swift S11) | P1 | `volumes_s104_new_volume_create_failed_keeps_the_sheet_with_the_message` |
| volumes-S105 | New Volume: a cancelled create shows no failure | P1 | `volumes_s105_new_volume_create_failed_with_a_cancel_shows_nothing` |
| volumes-S106 | New Volume: Cancel tells the page, which closes the sheet without a toast | P1 | `volumes_s106_new_volume_cancel_tapped_closes_the_sheet` |
| volumes-S107 | New Volume: swiping the sheet away dismisses it | P1 | `volumes_s107_create_dismiss_closes_the_sheet` |
| volumes-S108 | New Volume: Import from File asks for a path (only with a good name); a path is typed; no file closes the field | P1 | `volumes_s108_new_volume_import_tapped_asks_for_a_file_path` |
| volumes-S109 | New Volume: choosing a file with a name that has a problem does nothing | P1 | `volumes_s109_new_volume_import_file_chosen_with_a_bad_name_does_nothing` |
| volumes-S110 | New Volume: an import shows its progress, makes the volume and the page selects it (Swift S27) | P1 | `volumes_s110_new_volume_import_progressed_shows_progress_then_the_page_adds_the_volume` |
| volumes-S111 | New Volume: a progress step with no volume made (and no file) only records the progress | P1 | `volumes_s111_new_volume_import_progressed_without_a_made_volume_only_records` |
| volumes-S112 | New Volume: an archive Docker cannot unpack fails in the sheet with its recovery hint; a second try with a good one works | P1 | `volumes_s112_new_volume_import_failure_stays_in_the_sheet_with_the_hint` |
| volumes-S113 | New Volume: Cancel while an import runs stops it (the stream is dropped) and closes the sheet | P1 | `volumes_s113_new_volume_cancel_tapped_stops_a_running_import` |
| volumes-S114 | New Volume: an error in the middle of an import is the failure; a cancel error is not | P1 | `volumes_s114_new_volume_import_stream_error_is_the_failure` |
| volumes-S115 | New Volume: the delegate actions reach the page when sent directly: Created, Imported (replacing a row of the same name), Cancelled | P1 | `volumes_s115_new_volume_delegate_actions_are_handled_by_the_page` |
| volumes-S116 | New Volume: opens with the names in use once the list is read; not before, not without a machine | P1 | `volumes_s116_new_volume_tapped_opens_the_sheet_once_loaded` |
| volumes-S117 | Page: appearing loads the list in name order and listens to events | P1 | `volumes_s117_on_appear_loads_and_listens` |
| volumes-S118 | Page: appearing without a machine loads nothing | P1 | `volumes_s118_on_appear_without_a_machine_stays_idle` |
| volumes-S119 | Page: a failed read says Unavailable; the retry reads again; a background failure keeps the rows | P1 | `volumes_s119_loaded_error_marks_the_page_failed_and_retry_reads_again` |
| volumes-S120 | Page: Retry on a loaded page reads again without a Loading flash | P1 | `volumes_s120_retry_tapped_on_a_loaded_page_does_not_flash_loading` |
| volumes-S121 | Page: a fresh list is sorted by name; a selection that vanished goes and its helper is closed | P1 | `volumes_s121_loaded_ok_sorts_and_drops_a_vanished_selection_with_its_files` |
| volumes-S122 | Page: events are quiet for 400 ms then the list is read again, once for a burst | P1 | `volumes_s122_event_received_coalesces_into_one_reload` |
| volumes-S123 | Page: the reload after an event does nothing before the first list or without a machine | P1 | `volumes_s123_events_reload_due_needs_a_loaded_list_and_a_machine` |
| volumes-S124 | Page: the reload reads what the world holds now, with no Loading flash | P1 | `volumes_s124_events_reload_due_reads_the_list_again` |
| volumes-S125 | Page: a machine change clears the page, closes the sheet, dialog and files, and reads the new machine | P1 | `volumes_s125_target_changed_clears_the_page_and_closes_the_files` |
| volumes-S126 | Page: no machine any more empties the page and stops the event stream | P1 | `volumes_s126_target_changed_to_none_empties_the_page_and_stops_listening` |
| volumes-S127 | Engine off: Check again reads again; Start starts the machine in place, then reads the list | P1 | `volumes_s127_engine_off_start_starts_the_machine_and_reads_again` |
| volumes-S128 | Engine off: Open Machines jumps to the Machines page | P1 | `volumes_s128_engine_off_open_machines_jumps_to_the_machines_page` |
| volumes-S129 | Engine off: Start and Check again without a machine do nothing | P1 | `volumes_s129_engine_off_without_a_machine_does_nothing` |
| volumes-S130 | Engine off: a start that fails says Unavailable and leaves the starting state | P1 | `volumes_s130_engine_start_finished_error_marks_the_page_failed` |
| volumes-S131 | Search: matches the name only, ignores case and blanks around; Clear shows all again | P1 | `volumes_s131_query_changed_filters_by_name_and_clear_shows_all` |
| volumes-S132 | Sort: a new field starts at its own direction, the same field flips it (Swift S26) | P1 | `volumes_s132_sort_tapped_picks_the_field_and_flips_the_direction` |
| volumes-S133 | Selection: a row opens its detail on Info; the same row again keeps it; Close detail clears it | P1 | `volumes_s133_row_tapped_selects_and_close_detail_clears` |
| volumes-S134 | Escape: closes a dialog first, then the sheet, then the detail | P1 | `volumes_s134_escape_pressed_closes_the_front_most_thing_first` |
| volumes-S135 | Fold: unused volumes sit under a fold; selecting one opens it; closing the fold closes its detail; searching shows it | P1 | `volumes_s135_inactive_fold_toggled_opens_closes_and_closes_a_detail_inside` |
| volumes-S136 | Files: the tab opens a helper on the volume, reads /volume, and leaving the tab closes the helper (Swift S29) | P1 | `volumes_s136_files_tab_opens_a_helper_reads_the_volume_and_closes_it_on_leaving` |
| volumes-S137 | Files: opening a folder, going up and refreshing read the container's listing (child actions OpenFolder, Up, Refresh, Listed) | P1 | `volumes_s137_files_open_folder_up_and_refresh_list_the_folder` |
| volumes-S138 | Files: a folder that cannot be read shows the error and keeps the path; a container that is not ready shows it too | P1 | `volumes_s138_files_errors_are_shown_in_the_browser` |
| volumes-S139 | Files: an action for the browser with no browser open is ignored | P1 | `volumes_s139_files_action_without_the_files_tab_does_nothing` |
| volumes-S140 | Files: a helper that cannot be made goes back to Info with a toast | P2 | `volumes_s140_helper_failed_goes_back_to_info_with_a_toast` |
| volumes-S141 | Files: a helper that arrives after the tab or the row changed is closed at once and changes nothing | P1 | `volumes_s141_helper_opened_late_is_closed_at_once` |
| volumes-S142 | Files: another row, closing the detail and deleting the volume all close the helper | P1 | `volumes_s142_changing_the_row_or_closing_the_detail_closes_the_helper` |
| volumes-S143 | Delete: a volume in use is blocked with its users; an unused one asks; Dismiss and an unknown name change nothing more | P1 | `volumes_s143_delete_tapped_blocks_a_used_volume_and_asks_for_an_unused_one` |
| volumes-S144 | Delete: confirming removes the volume, clears its selection and closes its files; the toast goes later | P1 | `volumes_s144_deleted_removes_the_volume_and_the_selection` |
| volumes-S145 | Delete: deleting a volume that is not the selected one keeps the selection (Swift S12) | P1 | `volumes_s145_deleted_another_volume_keeps_the_selection` |
| volumes-S146 | Delete: a refused removal shows the engine's reason as a toast and keeps the row | P1 | `volumes_s146_delete_failed_shows_the_reason` |
| volumes-S147 | Prune: asks with the count and the bytes, nothing to prune does nothing | P1 | `volumes_s147_prune_tapped_asks_with_the_count_and_the_size` |
| volumes-S148 | Prune: removes what the engine removed, closes a selection that went, says what it freed; nothing says so | P1 | `volumes_s148_pruned_removes_the_volumes_and_says_what_it_freed` |
| volumes-S149 | Prune: a refused prune shows the reason as a toast | P1 | `volumes_s149_prune_failed_shows_the_reason` |
| volumes-S150 | Prune and delete: confirming without a machine does nothing | P1 | `volumes_s150_confirming_without_a_machine_does_nothing` |
| volumes-S151 | Copy mountpoint: toasts only with a volume selected (the view puts it on the pasteboard) | P2 | `volumes_s151_copy_mountpoint_tapped_toasts_when_a_volume_is_selected` |
| volumes-S152 | Containers jump: the blocked dialog's container closes it and opens the Containers page on that container's id | P1 | `volumes_s152_show_container_closes_the_dialog_and_opens_the_container` |
| volumes-S153 | Containers jump: an unknown name is passed on; a found id opens the page; without a machine nothing is looked up | P1 | `volumes_s153_container_found_opens_the_page_and_an_unknown_name_is_used_as_it_is` |
| volumes-S154 | Search field: focus is kept in the state both ways | P2 | `volumes_s154_set_search_focused_keeps_the_focus` |
| volumes-S155 | Toast: a second toast restarts the timer, the first one's expiry does not clear it early | P2 | `volumes_s155_toast_cleared_after_a_second_toast_waits_the_full_time` |
| volumes-S156 | A long preamble may run with exhaustivity off; the action under test is exact again after it | P2 | `volumes_s156_exhaustivity_off_for_the_preamble_and_on_for_the_action` |
| volumes-S157 | A picture of a named state is an action (`Stage`), so the view writes no state itself (second review, TQ4) | P2 | `volumes_s157_a_staged_picture_state_is_an_action` |
