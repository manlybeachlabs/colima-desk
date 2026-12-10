# Machines: reducer tests added by the review fixes

Exhaustive `TcaStore` tests of the Machines page (`crates/desk_state/tests/machines_actions.rs`): every variant of `Action`, `SheetAction`,
`SheetDelegate`, `RowAction`, `DeleteAction`, `KubeNoticeAction` and `Delegate` is sent or received by at least one test, each saying the
exact state change. Fake worlds only; the long calls (start, stop, restart, delete, create, edit) go through a scripted `Machines` client that
answers at once, so no action is skipped. `crates/desk_state/tests/machines.rs` is exhaustive as well now; only its `run_world` helper switches
exhaustivity off while the fake world runs an operation. Ids are `machines-Snnn` (nnn from 100 up, after the scenarios of
`docs/spec-machines.md`); test names are `machines_s<nnn>_<what_in_words>`.

`machines_s150_...` is `#[ignore]`d: it states the behaviour of Swift (a reload during a create keeps the new row selected) and fails on the
Rust reducer today (reported, not fixed here).

| Id | Title | Priority | Test name |
|---|---|---|---|
| machines-S100 | Row start marks the row then reads the list again | P1 | `machines_s100_row_start_marks_the_row_then_reads_the_list_again` |
| machines-S101 | Row stop marks the row then reads the list again | P1 | `machines_s101_row_stop_marks_the_row_then_reads_the_list_again` |
| machines-S102 | Row restart marks the row then reads the list again | P1 | `machines_s102_row_restart_marks_the_row_then_reads_the_list_again` |
| machines-S103 | A failed row action says why and the next press clears it | P1 | `machines_s103_a_failed_row_action_says_why_and_the_next_press_clears_it` |
| machines-S104 | An action on the selected machine reads its detail again | P1 | `machines_s104_an_action_on_the_selected_machine_reads_its_detail_again` |
| machines-S105 | The pending mark goes when the operation list says it finished | P1 | `machines_s105_the_pending_mark_goes_when_the_operation_list_says_it_finished` |
| machines-S106 | A deleted machine leaves and the selection moves to the first | P1 | `machines_s106_a_deleted_machine_leaves_and_the_selection_moves_to_the_first` |
| machines-S107 | Deleting another machine keeps the selection | P1 | `machines_s107_deleting_another_machine_keeps_the_selection` |
| machines-S108 | A failed delete says why on the row and in a toast | P1 | `machines_s108_a_failed_delete_says_why_on_the_row_and_in_a_toast` |
| machines-S109 | Delete with data can be switched back off | P1 | `machines_s109_delete_with_data_can_be_switched_back_off` |
| machines-S110 | A create through the sheet ends in a toast and the new row | P1 | `machines_s110_a_create_through_the_sheet_ends_in_a_toast_and_the_new_row` |
| machines-S111 | A failed create with a leftover deletes it before trying again | P1 | `machines_s111_a_failed_create_with_a_leftover_deletes_it_before_trying_again` |
| machines-S112 | Try again without a leftover creates again without deleting | P1 | `machines_s112_try_again_without_a_leftover_creates_again_without_deleting` |
| machines-S113 | Hide keeps the create running and the clock ticking | P1 | `machines_s113_hide_keeps_the_create_running_and_the_clock_ticking` |
| machines-S114 | A create that fails after hide says why on the row | P1 | `machines_s114_a_create_that_fails_after_hide_says_why_on_the_row` |
| machines-S115 | Stop creating closes the sheet and deletes the partly made machine | P1 | `machines_s115_stop_creating_closes_the_sheet_and_deletes_the_partly_made_machine` |
| machines-S116 | Saving an edit runs it then closes the sheet with a toast | P1 | `machines_s116_saving_an_edit_runs_it_then_closes_the_sheet_with_a_toast` |
| machines-S117 | A failed edit stays in the sheet with the reason | P1 | `machines_s117_a_failed_edit_stays_in_the_sheet_with_the_reason` |
| machines-S118 | An edit that ends with no sheet open toasts or fails on the row | P1 | `machines_s118_an_edit_that_ends_with_no_sheet_open_toasts_or_fails_on_the_row` |
| machines-S119 | Kubernetes in the sheet of a running machine asks then the page runs the edit | P1 | `machines_s119_kubernetes_in_the_sheet_of_a_running_machine_asks_then_the_page_runs_the_edit` |
| machines-S120 | Kubernetes on a stopped machine edits without a notice | P1 | `machines_s120_kubernetes_on_a_stopped_machine_edits_without_a_notice` |
| machines-S121 | Kubernetes for a machine that is not selected does nothing | P1 | `machines_s121_kubernetes_for_a_machine_that_is_not_selected_does_nothing` |
| machines-S122 | A sheet that cannot read the machine says so and try again asks again | P1 | `machines_s122_a_sheet_that_cannot_read_the_machine_says_so_and_try_again_asks_again` |
| machines-S123 | An answer for a sheet that is gone is ignored | P1 | `machines_s123_an_answer_for_a_sheet_that_is_gone_is_ignored` |
| machines-S124 | The logs tab reads the files of the machine | P1 | `machines_s124_the_logs_tab_reads_the_files_of_the_machine` |
| machines-S125 | A typed line goes to the session and its echo comes back | P1 | `machines_s125_a_typed_line_goes_to_the_session_and_its_echo_comes_back` |
| machines-S126 | Typing exit ends the session and reconnect opens a new one | P1 | `machines_s126_typing_exit_ends_the_session_and_reconnect_opens_a_new_one` |
| machines-S127 | Reconnect to a stopped machine says why | P1 | `machines_s127_reconnect_to_a_stopped_machine_says_why` |
| machines-S128 | Terminal input and reconnect need a session and a selection | P1 | `machines_s128_terminal_input_and_reconnect_need_a_session_and_a_selection` |
| machines-S129 | A detail for a machine that is not selected any more is ignored | P1 | `machines_s129_a_detail_for_a_machine_that_is_not_selected_any_more_is_ignored` |
| machines-S130 | The stats history keeps the last 150 readings | P1 | `machines_s130_the_stats_history_keeps_the_last_150_readings` |
| machines-S131 | Use for docker switches the context and says so | P1 | `machines_s131_use_for_docker_switches_the_context_and_says_so` |
| machines-S132 | Use for docker of the default machine is the colima context | P1 | `machines_s132_use_for_docker_of_the_default_machine_is_the_colima_context` |
| machines-S133 | Use for docker that fails says why | P1 | `machines_s133_use_for_docker_that_fails_says_why` |
| machines-S134 | The docker banner names the other target until not now | P1 | `machines_s134_the_docker_banner_names_the_other_target_until_not_now` |
| machines-S135 | A newer toast replaces the older and restarts the timer | P1 | `machines_s135_a_newer_toast_replaces_the_older_and_restarts_the_timer` |
| machines-S136 | Selecting nothing clears the selection and the shared target | P1 | `machines_s136_selecting_nothing_clears_the_selection_and_the_shared_target` |
| machines-S137 | A list without the selected machine clears the selection | P1 | `machines_s137_a_list_without_the_selected_machine_clears_the_selection` |
| machines-S138 | The shell can send a delegate back and nothing changes | P1 | `machines_s138_the_shell_can_send_a_delegate_back_and_nothing_changes` |
| machines-S150 | A reload during a create keeps the new row selected | P1 | `machines_s150_a_reload_during_a_create_keeps_the_new_row_selected` |
| machines-S140 | The mount type is one the vm type offers | P1 | `machines_s140_the_mount_type_is_one_the_vm_type_offers` |
| machines-S141 | The docker context switch and the advanced section toggle | P1 | `machines_s141_the_docker_context_switch_and_the_advanced_section_toggle` |
| machines-S142 | Hide tells the page and the sheet ignores a delegate it sent | P1 | `machines_s142_hide_tells_the_page_and_the_sheet_ignores_a_delegate_it_sent` |
| machines-S143 | Close cancels a form and asks while creating | P1 | `machines_s143_close_cancels_a_form_and_asks_while_creating` |
| machines-S144 | A create that ends well tells the page to close the sheet | P1 | `machines_s144_a_create_that_ends_well_tells_the_page_to_close_the_sheet` |
| machines-S145 | Try again without a leftover does not ask to delete | P1 | `machines_s145_try_again_without_a_leftover_does_not_ask_to_delete` |
| machines-S146 | Kubernetes on a running machine needs the notice a stopped one does not | P1 | `machines_s146_kubernetes_on_a_running_machine_needs_the_notice_a_stopped_one_does_not` |
| machines-S147 | A failed save shows the reason and saving again clears it | P1 | `machines_s147_a_failed_save_shows_the_reason_and_saving_again_clears_it` |
| machines-S148 | Save does nothing while it is dimmed | P1 | `machines_s148_save_does_nothing_while_it_is_dimmed` |
