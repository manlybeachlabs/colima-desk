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
| CASE-MAC-06 | The toolbar subtitle drops the connection part first and keeps the count whole | P0 | `desk_ui shell/toolbar.rs::case_mac_06_the_subtitle_drops_the_connection_part_first_and_keeps_the_count` |
| CASE-MAC-07 | The page's count line gives up its trailing parts before it is cut (folded sidebar) | P1 | `desk_ui shell/toolbar.rs::case_mac_07_the_pages_count_gives_up_trailing_parts_before_it_is_cut` |
| CASE-MAC-08 | The menu bar item lists Containers before Machines as the Swift app does | P2 | `desk_platform mac/tray.rs::case_mac_08_the_menu_lists_containers_before_machines_as_the_swift_app_does` |
