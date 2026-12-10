# Test cases: the shell driven by the root reducer, and the second review's shell items (job fr2)

Each case proves an item of `q2-review` (N1, N4, N8, N9, N15, L-new 7, TQ1). The reducer cases use `TcaStore`, exhaustive where the steps
are few. The view cases open the shell in GPUI's test window and read the ids table, including which id has the keyboard.

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-SHELL-90 | shell-S73 | The window's reducer is the root's: the GPUI shell holds `RootState` and sends every action through `root_reducer` (TQ1) | P0 | `case_shell_90_view_the_window_runs_the_root_reducer`, and every case of `desk_state/tests/shell.rs`, which now run on the root's store |
| CASE-SHELL-91 | shell-S70 | A connection added, removed or edited makes the shell read the targets again at once: the sidebar row and the chip's menu follow (N8) | P0 | `case_shell_91_a_connection_added_on_the_connections_page_reaches_the_sidebar_and_the_chip_menu`, `case_shell_91_a_connection_removed_gives_the_target_back_to_the_first_choice`, `case_shell_91_view_adding_a_host_puts_a_row_in_the_sidebar`, flow `connections-add` |
| connections-S93 | connections-S93 | The Connections detail has a Use button: it chooses the connection as the target and opens its start page (N8) | P0 | `connections_s93_use_opens_the_target_and_its_start_page`, `case_shell_91_view_adding_a_host_puts_a_row_in_the_sidebar` |
| CASE-SHELL-92 | shell-S71 | A page the chosen target cannot show is dimmed and does nothing but say why: a tooltip on the row, a toast for a chord; it never switches the target (N9) | P0 | `case_shell_92_a_dimmed_page_does_nothing_but_say_why`, `case_shell_92_a_jump_from_the_tray_or_a_menu_opens_a_dimmed_page_anyway`, `case_shell_92_view_a_dimmed_row_does_not_change_the_page_or_the_target` |
| CASE-SHELL-93 | shell-S69 | First run's Add a Remote Host… opens Connections on its Add connection sheet (N4) | P1 | `case_shell_93_add_a_remote_host_from_first_run_asks_connections_for_its_add_sheet`, `case_shell_93_view_the_add_ask_opens_the_sheet`, flow `general-first-run` |
| CASE-SHELL-94 | shell-S72 | When the page goes the window takes the keyboard: a chord after a chord always works, after a focused page button, a sidebar fold, a page change (N1) | P0 | `case_shell_94_view_focus_goes_to_the_window_when_the_page_goes`, `case_shell_94_view_a_chord_after_a_chord_works_from_a_focused_page_button`, flows `shell-keys-focus`, `shell-keys-sidebar` |
| CASE-SHELL-95 | shell-S62 | The target chip is on the Connections page too (N15) | P1 | `case_shell_95_view_the_connections_toolbar_has_the_target_chip` |
| CASE-SHELL-96 | shell-S65 | The chosen connection's check shows on every page (L-new 7) | P1 | `case_shell_96_view_the_check_of_the_chosen_connection_shows_on_every_page` |
