# Test cases: Linux desktop services (LNX-T2)

Folders: `crates/desk_platform/tests` (they run against a private D-Bus session and a temporary config folder, never the person's own),
`crates/desk_state` (the permissions reducer), `crates/desk_ui/tests/permissions.rs`.

`CASE-LINUX-<n>` covers spec scenario `linux-S<n>` in `docs/spec-linux-platform.md`. Platform tests are named `case_linux_s<nn>_…`; the
state and page tests `linux_s<nn>_…` (the lint reads the spec id).

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-LINUX-01 | linux-S01 | On writes the autostart entry, off removes it | P0 | `case_linux_s01_turning_it_on_writes_the_autostart_entry_and_off_removes_it` |
| CASE-LINUX-02 | linux-S02 | An entry the desktop turned off counts as off | P1 | `case_linux_s02_an_entry_the_desktop_turned_off_counts_as_off` |
| CASE-LINUX-03 | linux-S03 | An unwritable folder is a plain error | P1 | `case_linux_s03_a_folder_that_cannot_be_written_is_a_plain_error` |
| CASE-LINUX-04 | linux-S04 | In a sandbox the Background portal is asked | P2 | `case_linux_s04_in_a_sandbox_the_background_portal_is_asked` |
| CASE-LINUX-05 | linux-S05 | A link goes to xdg-open as one argument | P0 | `case_linux_s05_a_link_goes_to_xdg_open_as_one_argument` |
| CASE-LINUX-06 | linux-S06 | Only web links and real paths open | P0 | `case_linux_s06_only_web_links_and_real_paths_are_opened` |
| CASE-LINUX-07 | linux-S07 | No xdg-open is a plain error | P1 | `case_linux_s07_a_missing_or_failing_xdg_open_is_a_plain_error` |
| CASE-LINUX-08 | linux-S08 | In a sandbox the OpenURI portal gets the link | P2 | `case_linux_s08_in_a_sandbox_the_openuri_portal_gets_the_link_and_a_file_uri` |
| CASE-LINUX-09 | linux-S09 | A button press comes back | P0 | `case_linux_s09_a_notification_with_a_button_reaches_the_server_and_the_press_comes_back` |
| CASE-LINUX-10 | linux-S10 | A server without actions gets a plain notification | P1 | `case_linux_s10_a_server_without_actions_gets_a_plain_notification` |
| CASE-LINUX-11 | linux-S11 | Dismissal and silence | P1 | `case_linux_s11_dismissing_is_reported_and_silence_times_out` |
| CASE-LINUX-12 | linux-S12 | Do not disturb holds it back | P0 | `case_linux_s12_do_not_disturb_holds_a_notification_back_from_the_app_and_from_the_desktop` |
| CASE-LINUX-13 | linux-S13 | No notification service is a plain error | P1 | `case_linux_s13_no_notification_service_is_a_plain_error` |
| CASE-LINUX-14 | linux-S14 | A secret round-trips through a real keyring | P0 | `case_linux_s14_s15_secrets_round_trip_through_the_keyring_and_fail_plainly_without_one` |
| CASE-LINUX-15 | linux-S15 | No keyring is a plain error | P0 | same test, first half |
| CASE-LINUX-16 | linux-S16 | Not in the docker group | P0 | `linux_s16_denied_and_not_in_the_group_shows_the_usermod_command_for_this_user` |
| CASE-LINUX-17 | linux-S17 | No docker group | P1 | `linux_s17_a_missing_group_is_created_first_and_an_unknown_user_stays_a_variable` |
| CASE-LINUX-18 | linux-S18 | In the group, not in this session | P1 | `linux_s18_in_the_group_but_not_in_this_session_asks_for_a_new_login` |
| CASE-LINUX-19 | linux-S19 | No socket or no daemon | P1 | `linux_s19_no_socket_and_a_stopped_daemon_are_not_a_group_problem` |
| CASE-LINUX-20 | linux-S20 | The app never runs sudo | P0 | `linux_s20_no_command_is_ever_run_by_the_reducer_only_copied`, `linux_s20_the_page_has_copy_buttons_and_no_run_button` |
| CASE-LINUX-21 | linux-S21 | An unsafe login name shows $USER | P0 | `linux_s21_a_login_name_with_shell_characters_is_not_used_in_a_command` |
| CASE-LINUX-22 | linux-S22 | The look, light and dark | P1 | `linux_s22_the_page_draws_every_id`, pictures `permissions.docker-group` |
| CASE-LINUX-23 | linux-S23 | Check again | P1 | `linux_s23_check_again_reads_the_facts_again` |
| CASE-LINUX-24 | linux-S24 | Rootless Docker found | P2 | `linux_s24_a_rootless_socket_is_mentioned` |
