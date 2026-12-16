# Test cases: the Rust app on the Mac (MAC-003, MAC-004, MAC-005)

Module `15-mac` of the v0.3 backlog (ops repo). Test names start with the case id (`case_mac_<nn>_`). The window, menu and key behaviours that only a real Mac shows
(Settings opening once on ⌘, repeated, the Machine and Container menus greyed by the selected row, the menu bar item staying after the last window closes, the Dock icon
going and coming back) were proven with real key presses, menu clicks and mouse clicks on a Mac, with pictures beside the Swift app's in the ops repo
(`docs/backlog/v0.3/_work/findings/mac2/`); the tests below are the ones a plain `cargo test` can run.

| Case | Title | Priority | Test |
|---|---|---|---|
| CASE-MAC-01 | The menu bar llama is whole when machines run and fainter when none does | P1 | `desk_platform mac/tray.rs::case_mac_01_the_llama_is_whole_when_machines_run_and_faint_when_none_does` |
| CASE-MAC-02 | The llama image is the brand kit's 36 pixel template | P2 | `desk_platform mac/tray.rs::case_mac_02_the_llama_image_is_the_brand_kits_36_pixel_template` |
| CASE-MAC-03 | The Settings window is 650 by 640, fixed, named after the app | P0 | `desk_ui settings/window.rs::case_mac_03_the_settings_window_is_650_by_640_and_named_after_the_app` |
| CASE-MAC-04 | A key is shared by two page commands only when their pages differ | P0 | `desk_ui shell/page_menu.rs::case_mac_04_a_key_is_shared_only_by_commands_of_different_pages` |
| CASE-MAC-05 | The Swift app's keys and words of the Machine and Container menus are kept | P1 | `desk_ui shell/page_menu.rs::case_mac_05_the_swift_apps_keys_and_words_are_kept` |
| CASE-MAC-06 | The toolbar subtitle drops the connection part first and keeps the count whole | P0 | gap: no test (since docs/spec-connections-ia.md ia-S41 the subtitle is the page's count alone: the connection and the machine are in the head; `case_mac_07` covers the count) |
| CASE-MAC-07 | The page's count line gives up its trailing parts before it is cut (folded sidebar) | P1 | `desk_ui shell/toolbar.rs::case_mac_07_the_pages_count_gives_up_trailing_parts_before_it_is_cut` |
| CASE-MAC-08 | The menu bar item lists Containers before Machines as the Swift app does | P2 | `desk_platform mac/tray.rs::case_mac_08_the_menu_lists_containers_before_machines_as_the_swift_app_does` |
| CASE-MAC-09 | Help: Colima Desk Help, Colima Documentation, Report a Bug and Request a Feature open their pages through the host, the project's with the `help` tag | P1 | `desk_state tests/help.rs::case_mac_09_the_help_links_open_in_the_browser_with_the_help_tag` |
| CASE-MAC-10 | Help: Show Logs asks the host for the app's log folder | P1 | `desk_state tests/help.rs::case_mac_10_show_logs_asks_the_host_for_the_log_folder` |
| CASE-MAC-11 | Help: Copy Diagnostics reads Colima's version and each machine, copies versions only (no path, no name) and says so in a toast | P0 | `desk_state tests/help.rs::case_mac_11_copy_diagnostics_copies_versions_and_machines_and_says_so` |
| CASE-MAC-12 | The app's log line has the time and the words on one line | P2 | `desk_ui applog.rs::case_mac_12_a_line_has_the_time_and_the_words_on_one_line` |
| CASE-MAC-13 | A log over 1 MB is moved aside and a new one starts; Show Logs on an empty log shows an empty folder | P2 | `desk_ui applog.rs::case_mac_13_a_log_over_the_limit_is_moved_aside_and_a_new_one_starts` |
| CASE-MAC-14 | The Help menu has every item of the Swift app (a line before Show Logs) and ⌘? on Colima Desk Help | P0 | `colima_desk menus.rs::case_mac_14_the_help_menu_has_every_item_of_the_swift_app_with_a_line_before_show_logs` |
| CASE-MAC-15 | The File menu keeps Migrate from Docker Desktop… between its two lines | P1 | `colima_desk menus.rs::case_mac_15_the_file_menu_keeps_migrate_between_its_lines` |
| CASE-MAC-16 | The Pod items of the Container menu (Show Pod Logs ⌘L, Delete Pod ⌘⌫, Open Pod Terminal, no key) have the Swift app's words and keys | P1 | `desk_ui shell/page_menu.rs::case_mac_16_the_pod_items_have_the_swift_apps_words_and_keys` |
| CASE-MAC-17 | The Pod items are on only while Pods shows a selected pod; Show Pod Logs and Open Pod Terminal open the pod's tabs | P1 | `desk_ui tests/pod_menu.rs::case_mac_17_*` |
| CASE-MAC-18 | A crash entry in the log: the time, "Colima Desk <version> crashed: <message at file:line:column (thread)>" on one line, then the backtrace indented | P1 | `desk_ui applog.rs::case_mac_18_a_crash_entry_has_the_version_the_message_and_the_backtrace_indented` |
| CASE-MAC-19 | A panic (the hook the app installs at start, Mac and Linux) writes its message, place and backtrace to the log, then to stderr | P0 | `desk_ui tests/panic_log.rs::case_mac_19_a_panic_writes_its_message_place_and_backtrace_to_the_log` |
| CASE-MAC-20 | Start at login reads SMAppService's status as the switch (registered or waiting for approval: on) | P0 | `desk_platform apple.rs::case_mac_20_the_login_items_status_is_read_as_the_switch` |
| CASE-MAC-21 | A refused login item change is one plain sentence with the system's reason | P1 | `desk_platform apple.rs::case_mac_21_a_refusal_is_one_plain_sentence_with_the_systems_reason` |
| CASE-MAC-22 | Only a program inside an `.app` bundle registers a login item or posts through UNUserNotificationCenter | P0 | `desk_platform apple.rs::case_mac_22_only_a_program_in_an_app_bundle_counts_as_the_app` |
| CASE-MAC-23 | The osascript fallback passes the notification's words as arguments, never in the script | P0 | `desk_platform apple.rs::case_mac_23_the_osascript_fallback_passes_the_words_as_arguments` |
