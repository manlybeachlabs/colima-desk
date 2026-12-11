# Test cases: the open items of the second review (job fr3-finish)

Each case proves an item of `q2-review` (the id of the finding: TQ2, L10, L-new 6 and so on) or the tab freeze. View cases draw the page in
GPUI's test window; reducer cases use `TcaStore`.

| Id | Title | Priority | Test name |
|---|---|---|---|
| CASE-FR3-01 | Fleet picture states are made from the rows the page loaded, not by waiting on a client (TQ5) | P2 | `case_fr3_01_a_fleet_state_is_made_from_the_rows_it_is_given` |
| CASE-FR3-03 | The New Container help link is an action of the sheet and opens through `deps.host` (TQ2) | P1 | `case_fr3_03_the_new_container_help_link_opens_through_the_host` |
| CASE-FR3-05 | Logs Save asks the host where; the chosen path comes back as an action (TQ2) | P1 | `case_fr3_05_save_asks_the_host_where_and_the_answer_comes_back_as_an_action` |
| CASE-FR3-06 | A cancelled save prompt writes nothing and says nothing (TQ2) | P2 | `case_fr3_06_a_cancelled_save_prompt_writes_nothing_and_says_nothing` |
| CASE-FR3-07 | A picture's made-up Machines state goes in as a reducer action, `Stage` (TQ4) | P2 | `case_fr3_07_a_made_up_state_goes_in_as_an_action` |
| CASE-FR3-08 | A picture's made-up tab state goes in as an action of the tab child, `Stage` (TQ4) | P2 | `case_fr3_08_a_made_up_tab_state_goes_in_as_an_action` |
| CASE-FR3-09 | The Kubernetes target of a machine reads whole in the sidebar: "colima (k8s)", not "colima (Kubern…" (L10) | P2 | `case_fr3_09_the_kubernetes_target_of_a_machine_reads_whole_in_the_sidebar` — replaced by the switcher (J1): connection names are no longer drawn in the sidebar; the switcher button and popover show them |
| CASE-FR3-10 | The New Container sheet shows its first Environment row above the foot; the restart help is a line under its row (L-new 6) | P2 | `case_fr3_10_the_new_container_sheet_shows_its_first_environment_row` |
| CASE-FR3-11 | Right to Terminal and Left back to Info, key by key, does not freeze the Containers page (the page's tab and the tab bar's no longer undo each other) | P1 | `case_fr3_11_the_tab_keys_walk_there_and_back_without_a_freeze` |
| CASE-FR3-12 | A key that moves the tab bar and a page action that runs before the bar's event is heard leave the tab the person chose; the two do not undo each other for ever | P1 | `case_fr3_12_a_key_and_an_action_that_cross_leave_the_tab_the_person_chose` |
| CASE-FR3-13 | With no target the round Open in New Window button is disabled (its entry says so), not only dim; with a target it is live (L-new 1, M14) | P2 | `case_fr3_13_with_no_target_the_open_in_new_window_button_is_disabled` |
| CASE-FR3-14 | The Settings Appearance choice has Swift's segment size: 22 pt segments, every label body medium (L2) | P3 | `case_fr3_14_the_settings_appearance_choice_has_swifts_segment_size` |
