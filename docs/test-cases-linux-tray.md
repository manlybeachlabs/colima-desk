# Test cases: the tray and the launcher panel (LNX-001, LNX-002)

Spec: [spec-linux-platform.md](spec-linux-platform.md), ids `linux-S25` to `linux-S42`. Test names start with the spec id (`linux_s<nn>_`).
Tray tests live in `crates/desk_platform/tests/tray.rs` and each start their own private `dbus-daemon` (the same isolation as `dbus-run-session`, but also under a plain `cargo test`); the reducer tests in
`crates/desk_state/src/menubar.rs`; the panel tests and pictures in `crates/desk_ui/tests/menubar.rs`.

| Spec | Title | Priority | Test |
|---|---|---|---|
| linux-S25 | One item registered on a private bus | P0 | `tray.rs::linux_s25_one_item_is_registered_with_its_id_and_title` |
| linux-S26 | Icon and tooltip per state | P1 | `menubar.rs::linux_s26_the_icon_state_follows_the_machines`, `tray.rs::linux_s26_the_tooltip_names_the_state` |
| linux-S27 | Light and dark pixmaps in three sizes | P1 | `tray.rs::linux_s27_the_icon_has_light_and_dark_pixmaps` |
| linux-S28 | Click opens the panel, middle click the window | P0 | `tray.rs::linux_s28_a_click_sends_the_panel_event_with_the_pointer` |
| linux-S29 | The tray menu has the actions in order | P0 | `tray.rs::linux_s29_the_menu_lists_the_actions_in_order` |
| linux-S30 | Headers, rows, loading and error words | P0 | `menubar.rs::linux_s30_*` (reducer: four tests), `menubar.rs::linux_s30_the_panel_lists_projects_then_lone_containers_of_each_running_machine`, `menubar.rs::linux_s30_check_for_updates_says_it_is_checking_then_what_it_found`, `desk_ui menubar.rs::linux_s30_the_panel_draws_its_rows`, `linux_s30_the_panel_draws_the_containers_section_and_check_for_updates`, `linux_s30_no_colima_and_errors_say_so` |
| linux-S31 | Panel position near the pointer, kept on screen | P1 | `desk_ui menubar.rs::linux_s31_the_panel_opens_near_the_pointer_and_stays_on_screen` |
| linux-S32 | Closes on focus loss and Escape | P1 | `desk_ui menubar.rs::linux_s32_the_panel_closes_on_escape` |
| linux-S33 | Start and Stop in a row | P0 | `menubar.rs::linux_s33_*` (two tests), `desk_ui menubar.rs::linux_s33_start_in_the_panel_starts_the_machine` |
| linux-S34 | Stop with running containers asks | P0 | `menubar.rs::linux_s34_stop_with_containers_asks_first`, `desk_ui menubar.rs::linux_s34_stop_with_containers_asks_the_app` |
| linux-S35 | Open, Settings, Quit are events | P0 | `menubar.rs::linux_s35_open_settings_and_quit_are_events_for_the_app`, `desk_ui menubar.rs::linux_s35_open_settings_and_quit_reach_the_app` |
| linux-S36 | No tray found: no error, no wait | P0 | `tray.rs::linux_s36_a_bus_without_a_watcher_is_no_tray`, `tray.rs::linux_s36_a_watcher_without_a_host_is_no_tray` |
| linux-S37 | Closing with and without a tray | P0 | `menubar.rs::linux_s37_closing_without_a_tray_never_hides` |
| linux-S38 | One notice in Settings, once | P1 | `menubar.rs::linux_s38_the_notice_shows_once` |
| linux-S39 | A tray that appears later is used | P1 | `tray.rs::linux_s39_a_watcher_that_appears_later_is_used` |
| linux-S40 | A tray that goes away is noticed | P2 | `tray.rs::linux_s40_a_watcher_that_leaves_is_noticed` |
| linux-S41 | Tests refuse the real session bus | P0 | `tray.rs::linux_s41_the_tests_refuse_the_real_bus` |
| linux-S42 | No sudo, no writes outside the app's folders | P2 | by construction; `tray.rs` runs with a temp XDG home |

Pictures: `cargo run -p desk_ui --example menubar_render -- <world> <light|dark> <out.png>` (the panel is not a page, so `castle_render` does not draw it). The Swift app has no picture of its menu bar menu (the system draws it).
