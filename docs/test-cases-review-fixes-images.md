# Images: reducer tests added by the review fixes

Exhaustive `TcaStore` tests of the Images page (`crates/desk_state/tests/images_actions.rs`): every variant of `Action`, `FilesAction`,
`PullAction`, `PullDelegate`, `ImportAction`, `ImportDelegate`, `EngineOffTap` and `Delegate` is sent or received by at least one test, each
saying the exact state change. Fake worlds only. Ids are `images-Snnn` (nnn from 100 up, after the scenarios of `docs/spec-images.md`); test names are
`images_s<nnn>_<what_in_words>`.

| Id | Title | Priority | Test name |
|---|---|---|---|
| images-S100 | Files container ready ok reads the root and the listing arrives | P1 | `images_s100_files_container_ready_ok_reads_the_root_and_the_listing_arrives` |
| images-S101 | Files container ready err stops loading and shows the message | P1 | `images_s101_files_container_ready_err_stops_loading_and_shows_the_message` |
| images-S102 | Files listed ok sets the listing | P1 | `images_s102_files_listed_ok_sets_the_listing` |
| images-S103 | Files listed err keeps the folder and shows the message | P1 | `images_s103_files_listed_err_keeps_the_folder_and_shows_the_message` |
| images-S104 | Files open folder lists that folder | P1 | `images_s104_files_open_folder_lists_that_folder` |
| images-S105 | Files up goes to the parent and at the root does nothing | P1 | `images_s105_files_up_goes_to_the_parent_and_at_the_root_does_nothing` |
| images-S106 | Files refresh reads the same folder again | P1 | `images_s106_files_refresh_reads_the_same_folder_again` |
| images-S107 | Files container that arrives after the tab closed changes nothing | P1 | `images_s107_files_container_that_arrives_after_the_tab_closed_changes_nothing` |
| images-S108 | Files tab makes the scratch container and leaving removes it | P1 | `images_s108_files_tab_makes_the_scratch_container_and_leaving_removes_it` |
| images-S110 | On appear loads the list and opens the event stream | P1 | `images_s110_on_appear_loads_the_list_and_opens_the_event_stream` |
| images-S111 | On appear without a target loads nothing | P1 | `images_s111_on_appear_without_a_target_loads_nothing` |
| images-S112 | Target changed clears the page closes files and reads again | P1 | `images_s112_target_changed_clears_the_page_closes_files_and_reads_again` |
| images-S113 | Target changed to none empties the page | P1 | `images_s113_target_changed_to_none_empties_the_page` |
| images-S114 | Refresh keeps the list on screen and replaces it | P1 | `images_s114_refresh_keeps_the_list_on_screen_and_replaces_it` |
| images-S115 | Loaded ok drops a selection that is gone and closes files | P1 | `images_s115_loaded_ok_drops_a_selection_that_is_gone_and_closes_files` |
| images-S116 | Loaded err fails the page with the error | P1 | `images_s116_loaded_err_fails_the_page_with_the_error` |
| images-S117 | Event received reloads once after the quiet time | P1 | `images_s117_event_received_reloads_once_after_the_quiet_time` |
| images-S118 | Events reload due before the first read does nothing | P1 | `images_s118_events_reload_due_before_the_first_read_does_nothing` |
| images-S119 | Engine off start starts the machine then reads the list | P1 | `images_s119_engine_off_start_starts_the_machine_then_reads_the_list` |
| images-S120 | Engine off start without a target does nothing | P1 | `images_s120_engine_off_start_without_a_target_does_nothing` |
| images-S121 | Engine start finished err fails the page | P1 | `images_s121_engine_start_finished_err_fails_the_page` |
| images-S122 | Engine off check again reads the list again | P1 | `images_s122_engine_off_check_again_reads_the_list_again` |
| images-S123 | Engine off open machines opens the machines page | P1 | `images_s123_engine_off_open_machines_opens_the_machines_page` |
| images-S124 | Search changed sets the text and filters the rows | P1 | `images_s124_search_changed_sets_the_text_and_filters_the_rows` |
| images-S125 | Clear search tapped empties the text | P1 | `images_s125_clear_search_tapped_empties_the_text` |
| images-S126 | Sort tapped picks a field and the same field flips it | P1 | `images_s126_sort_tapped_picks_a_field_and_the_same_field_flips_it` |
| images-S127 | Row tapped selects a row and a second tap deselects it | P1 | `images_s127_row_tapped_selects_a_row_and_a_second_tap_deselects_it` |
| images-S128 | Row tapped on an image in use loads the containers that use it | P1 | `images_s128_row_tapped_on_an_image_in_use_loads_the_containers_that_use_it` |
| images-S129 | Users loaded for another row is ignored | P1 | `images_s129_users_loaded_for_another_row_is_ignored` |
| images-S130 | Show user tapped opens that container on the containers page | P1 | `images_s130_show_user_tapped_opens_that_container_on_the_containers_page` |
| images-S131 | Run tapped asks the shell to open new container with the image | P1 | `images_s131_run_tapped_asks_the_shell_to_open_new_container_with_the_image` |
| images-S132 | Escape closes the topmost layer first then the selection | P1 | `images_s132_escape_closes_the_topmost_layer_first_then_the_selection` |
| images-S133 | Escape keeps the pull sheet while it pulls and clears the selection behind | P1 | `images_s133_escape_keeps_the_pull_sheet_while_it_pulls_and_clears_the_selection_behind` |
| images-S134 | Inactive fold toggles and folding closes the detail of an unused image | P1 | `images_s134_inactive_fold_toggles_and_folding_closes_the_detail_of_an_unused_image` |
| images-S135 | Detail tab selected switches tabs and the same tab does nothing | P1 | `images_s135_detail_tab_selected_switches_tabs_and_the_same_tab_does_nothing` |
| images-S136 | Set search focused follows the field | P1 | `images_s136_set_search_focused_follows_the_field` |
| images-S137 | Delete tapped asks for an unused image and blocks one in use | P1 | `images_s137_delete_tapped_asks_for_an_unused_image_and_blocks_one_in_use` |
| images-S138 | Delete selected tapped asks about the selected row and without one does nothing | P1 | `images_s138_delete_selected_tapped_asks_about_the_selected_row_and_without_one_does_nothing` |
| images-S139 | Delete confirmed removes the image closes the detail and toasts then the toast goes | P1 | `images_s139_delete_confirmed_removes_the_image_closes_the_detail_and_toasts_then_the_toast_goes` |
| images-S140 | Delete that fails toasts the reason and keeps the list | P1 | `images_s140_delete_that_fails_toasts_the_reason_and_keeps_the_list` |
| images-S141 | Delete response for one tag of several keeps the image | P1 | `images_s141_delete_response_for_one_tag_of_several_keeps_the_image` |
| images-S142 | Delete confirmed prune confirmed and show containers without their dialog do nothing | P1 | `images_s142_delete_confirmed_prune_confirmed_and_show_containers_without_their_dialog_do_nothing` |
| images-S143 | Blocked show containers opens the first container that uses the image | P1 | `images_s143_blocked_show_containers_opens_the_first_container_that_uses_the_image` |
| images-S144 | Dialog dismissed closes the dialog | P1 | `images_s144_dialog_dismissed_closes_the_dialog` |
| images-S145 | Prune tapped asks and resets also tagged | P1 | `images_s145_prune_tapped_asks_and_resets_also_tagged` |
| images-S146 | Prune tapped with nothing unused toasts and the toast goes | P1 | `images_s146_prune_tapped_with_nothing_unused_toasts_and_the_toast_goes` |
| images-S147 | Prune tapped before the list is read toasts too | P1 | `images_s147_prune_tapped_before_the_list_is_read_toasts_too` |
| images-S148 | Prune also tagged changed sets the switch | P1 | `images_s148_prune_also_tagged_changed_sets_the_switch` |
| images-S149 | Prune confirmed removes only dangling images unless also tagged is on | P1 | `images_s149_prune_confirmed_removes_only_dangling_images_unless_also_tagged_is_on` |
| images-S150 | Prune confirmed also tagged removes every unused image and the note dismisses | P1 | `images_s150_prune_confirmed_also_tagged_removes_every_unused_image_and_the_note_dismisses` |
| images-S151 | Prune response ok closes the detail of a pruned selection | P1 | `images_s151_prune_response_ok_closes_the_detail_of_a_pruned_selection` |
| images-S152 | Prune response err toasts the reason | P1 | `images_s152_prune_response_err_toasts_the_reason` |
| images-S153 | Dismiss prune note and toast cleared clear their notes | P1 | `images_s153_dismiss_prune_note_and_toast_cleared_clear_their_notes` |
| images-S154 | Pull tapped presents the sheet only when the list is read and a target is set | P1 | `images_s154_pull_tapped_presents_the_sheet_only_when_the_list_is_read_and_a_target_is_set` |
| images-S155 | Pull dismiss closes the sheet and cancels its lookup | P1 | `images_s155_pull_dismiss_closes_the_sheet_and_cancels_its_lookup` |
| images-S156 | Pull reference changed empty short or spaced clears results and cancels the lookup | P1 | `images_s156_pull_reference_changed_empty_short_or_spaced_clears_results_and_cancels_the_lookup` |
| images-S157 | Pull reference changed searches the hub after 300 ms and reads the tags | P1 | `images_s157_pull_reference_changed_searches_the_hub_after_300_ms_and_reads_the_tags` |
| images-S158 | Pull search response and tags response for an old query are ignored | P1 | `images_s158_pull_search_response_and_tags_response_for_an_old_query_are_ignored` |
| images-S159 | Pull search failed says the hub cannot be reached and names a rate limit | P1 | `images_s159_pull_search_failed_says_the_hub_cannot_be_reached_and_names_a_rate_limit` |
| images-S160 | Pull search failed with a rate limit and for an old query | P1 | `images_s160_pull_search_failed_with_a_rate_limit_and_for_an_old_query` |
| images-S161 | Pull result tapped takes the name and reads its tags | P1 | `images_s161_pull_result_tapped_takes_the_name_and_reads_its_tags` |
| images-S162 | Pull tag picked replaces the tag of the reference | P1 | `images_s162_pull_tag_picked_replaces_the_tag_of_the_reference` |
| images-S163 | Pull tapped with a bad reference or a pull that is over does nothing | P1 | `images_s163_pull_tapped_with_a_bad_reference_or_a_pull_that_is_over_does_nothing` |
| images-S164 | Pull tapped streams every layer to done and the list reloads | P1 | `images_s164_pull_tapped_streams_every_layer_to_done_and_the_list_reloads` |
| images-S165 | Pull of a missing image fails with the plain sentence and keeps the reference | P1 | `images_s165_pull_of_a_missing_image_fails_with_the_plain_sentence_and_keeps_the_reference` |
| images-S166 | Pull that cannot reach the registry says so | P1 | `images_s166_pull_that_cannot_reach_the_registry_says_so` |
| images-S167 | Pull progress outside a pull is ignored | P1 | `images_s167_pull_progress_outside_a_pull_is_ignored` |
| images-S168 | Pull progress adds a layer updates it and keeps the bytes it had | P1 | `images_s168_pull_progress_adds_a_layer_updates_it_and_keeps_the_bytes_it_had` |
| images-S169 | Pull finished without a tag means latest and the page reloads | P1 | `images_s169_pull_finished_without_a_tag_means_latest_and_the_page_reloads` |
| images-S170 | Pull finished outside a pull or cancelled changes nothing | P1 | `images_s170_pull_finished_outside_a_pull_or_cancelled_changes_nothing` |
| images-S171 | Pull cancel tapped returns to the form and a cancel outside a pull does nothing | P1 | `images_s171_pull_cancel_tapped_returns_to_the_form_and_a_cancel_outside_a_pull_does_nothing` |
| images-S172 | Pull close tapped closes an idle sheet and not one that pulls | P1 | `images_s172_pull_close_tapped_closes_an_idle_sheet_and_not_one_that_pulls` |
| images-S173 | Pull delegate pulled reloads the list quietly | P1 | `images_s173_pull_delegate_pulled_reloads_the_list_quietly` |
| images-S174 | Pull delegate close dismisses the sheet | P1 | `images_s174_pull_delegate_close_dismisses_the_sheet` |
| images-S175 | Import tapped opens the path field only when the list is read | P1 | `images_s175_import_tapped_opens_the_path_field_only_when_the_list_is_read` |
| images-S176 | Import path changed types into the field and cancelled closes it | P1 | `images_s176_import_path_changed_types_into_the_field_and_cancelled_closes_it` |
| images-S177 | Import file chosen without a file closes the path field | P1 | `images_s177_import_file_chosen_without_a_file_closes_the_path_field` |
| images-S178 | Import loads an archive to done and the list reloads | P1 | `images_s178_import_loads_an_archive_to_done_and_the_list_reloads` |
| images-S179 | Import of a file that is not an archive says why | P1 | `images_s179_import_of_a_file_that_is_not_an_archive_says_why` |
| images-S180 | Import choose another closes the sheet and opens the path field again | P1 | `images_s180_import_choose_another_closes_the_sheet_and_opens_the_path_field_again` |
| images-S181 | Import dismiss closes the sheet | P1 | `images_s181_import_dismiss_closes_the_sheet` |
| images-S182 | Import delegate loaded reloads and a progress message in a failed sheet is kept out | P1 | `images_s182_import_delegate_loaded_reloads_and_a_progress_message_in_a_failed_sheet_is_kept_out` |
| images-S183 | Import finished without a made list still says done | P1 | `images_s183_import_finished_without_a_made_list_still_says_done` |
