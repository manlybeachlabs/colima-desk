# Test cases: fixes from the Linux review (job fx5)

Each case below proves a finding of `q1-review` (the id is the finding: M6, L3 and so on) or a TCA item (T4, T7, T9, T10). The view cases
draw the page in `GPUI`'s test window and read the ids table; the reducer cases use `TcaStore`, exhaustive.

| Id | Title | Priority | Test name |
|---|---|---|---|
| pods-S91 | Pods: the status word of a crash-looping pod is written whole, not "Crash…kOff" (M6) | P1 | `pods_s91_the_status_word_is_not_cut` |
| pods-S92 | Pods and Services: where Colima is not installed, the Linux words are one sentence with no Homebrew chip; the Mac keeps the command to copy | P1 | `pods_s92_no_homebrew_chip_off_the_mac` |
| images-S91 | Images: a size figure keeps clear of the delete button, so "8.4 MB" keeps its last letter (L3) | P1 | `images_s91_a_size_figure_clears_the_delete_button` |
| images-S92 | Images: the delete button of an image in use is grey (L4) | P1 | `images_s92_delete_is_grey_on_an_image_in_use` |
| images-S93 | Images: ages count from `deps.date`, not the wall clock (T10) | P1 | `images_s93_ages_count_from_the_date_dependency` |
| images-S94 | Images: Prune is live only when an image is unused (L4) | P1 | `images_s94_prune_is_live_only_when_an_image_is_unused` |
| networks-S91 | Networks: the delete button of a built-in network is grey (L4) | P1 | `networks_s91_delete_is_grey_on_a_built_in_network` |
| networks-S32 | Networks: Prune is live only when a network is unused (L4) | P1 | `networks_s32_prune_is_live_only_when_a_network_is_unused` |
| volumes-S93 | Volumes: (dropped in round 2) an imported volume used to carry the date of `deps.date`; the list is now reloaded from the engine after the job, so there is no stamp to test | P2 | none (`volumes_s93_an_imported_volume_carries_the_dependency_date` removed) |
| commands-S91 | Commands: the DOCKER_HOST line sits in a grey chip like the other commands (L6) | P2 | `commands_s91_the_docker_host_line_is_in_a_chip` |
| machines-S91 | Machines: `--state error` on a world that lists machines draws the error page | P1 | `machines_s91_state_error_draws_the_error_page` |
| connections-S90 | Connections: the fleet is a child of the page, scoped with its own action (T7) | P1 | `connections_s90_the_page_scopes_the_fleet_child` |
| connections-S91 | Connections: a finished run is the child's delegate and the page reads its list again (T7) | P1 | `connections_s91_a_finished_run_reads_the_list_again` |
| connections-S92 | Connections: rows that leave the list leave the fleet's ticks (T7) | P2 | `connections_s92_rows_that_leave_leave_the_fleet_ticks` |
| menubar-S90 | Tray panel: closing is an action (T4); the state hears it | P1 | `menubar_s90_closed_is_an_action_and_the_panel_is_not_open_after_it` |
| menubar-S91 | Tray panel: Retry reads the machines again (T9) | P2 | `menubar_s91_retry_reads_the_machines_again` |
| menubar-S92 | Tray panel: a failed count leaves the number unknown (T9) | P2 | `menubar_s92_a_failed_count_leaves_the_number_unknown` |
| monitor-S95 | Activity Monitor: the Stop question is the kit alert, Cancel and Stop side by side (second review, N11) | P1 | `monitor_s95_the_stop_question_has_its_buttons_side_by_side` |
| networks-S92 | Networks: a selected built-in network has its badge, a grey Delete and the line why (second review, N13) | P1 | `networks_s92_a_built_in_network_has_its_badge_a_grey_delete_and_a_line` |
| machines-S92 | Machines: the error page has Try Again and Details (second review, L-new 5) | P2 | `machines_s92_the_error_page_has_try_again_and_details` |
| screens-S95 | Containers, Images, Activity Monitor: no Colima is one screen (second review, N12) | P1 | `screens_s95_no_colima_is_one_screen_on_containers_images_and_monitor` |
| toolbar-S95 | Containers, Images: with no machine the add buttons are grey (second review, L-new 1, L4) | P1 | `toolbar_s95_with_no_machine_the_add_buttons_are_grey` |
| pods-S93 | Pods: a long name is cut in the middle, two pods of one deployment stay apart (second review, M6) | P1 | `pods_s93_a_long_name_is_cut_in_the_middle_and_two_pods_stay_apart` |
