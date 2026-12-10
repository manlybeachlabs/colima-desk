# Test cases: the fake worlds and the state framework (FND-005, FND-006)

Folders: desk_fakes, desk_state

Test names start with the case id in lower case (`case_fakes_<nn>_…`); the tests are in `crates/desk_fakes/tests/fakes.rs` and
`crates/desk_state/tests/framework.rs`. Every one runs against a world of `fixtures/worlds/*.json`, which have the content of
`Sources/DeskFakes/World*.swift` plus the new `remote` world. `every_world_loads_and_prints_a_summary` loads all ten worlds and prints
a one-line summary of each (run it with `-- --nocapture`).

## The fake clients

| Id | Title | Priority | Test name |
|---|---|---|---|
| CASE-FAKES-01 | busy-20 has the Swift world's content: 20 containers in 3 Compose projects and 6 loose, 12 images, 6 volumes, 4 networks, two machines | P0 | `case_fakes_01_busy_20_has_the_swift_content` |
| CASE-FAKES-02 | Stopping a container shows it stopped; starting it again runs it with an address | P0 | `case_fakes_02_stopping_a_container_shows_it_stopped` |
| CASE-FAKES-03 | Removing a running container needs force; a removed one is gone | P0 | `case_fakes_03_remove_needs_force_for_a_running_container` |
| CASE-FAKES-04 | A Compose project action gives a result per member (done, skipped; a paused member of start is unpaused) | P1 | `case_fakes_04_a_compose_project_action_gives_a_result_per_member` |
| CASE-FAKES-05 | A pull shows progress, then the image appears; the operation succeeds | P0 | `case_fakes_05_a_pull_shows_progress_then_the_image_appears` |
| CASE-FAKES-06 | A pull of an unknown image fails with image-not-found and adds nothing | P1 | `case_fakes_06_a_pull_of_an_unknown_image_fails_and_adds_nothing` |
| CASE-FAKES-07 | An image in use stays; prune takes the dangling one and reports its size | P1 | `case_fakes_07_images_in_use_stay_and_prune_takes_the_dangling_one` |
| CASE-FAKES-08 | Volumes: create, in-use refusal, prune of the unused one | P1 | `case_fakes_08_volumes_create_remove_and_prune` |
| CASE-FAKES-09 | Networks: built-in ones cannot go; create with a subnet and remove | P1 | `case_fakes_09_networks_built_in_cannot_go` |
| CASE-FAKES-10 | Starting a machine runs the steps; stopping one stops its containers and removes its Docker context | P0 | `case_fakes_10_starting_a_machine_runs_steps_and_a_stop_stops_its_containers` |
| CASE-FAKES-11 | A machine is created and started; a duplicate and a bad name are refused; delete removes it | P1 | `case_fakes_11_a_machine_is_created_started_and_a_duplicate_refused` |
| CASE-FAKES-12 | Logs stream scripted lines, follow until the receiver is dropped; an unknown container fails | P0 | `case_fakes_12_logs_stream_scripted_lines_and_follow_until_dropped` |
| CASE-FAKES-13 | Stats stream for a running container and end at once for a stopped one; the all-stream and the machine stream tick | P1 | `case_fakes_13_stats_stream_for_a_running_container_and_none_for_a_stopped_one` |
| CASE-FAKES-14 | The terminal echoes typing and answers `ls`, `ps`, `env`, `cat`; unknown commands and `exit` behave | P0 | `case_fakes_14_the_terminal_echoes_and_answers_like_a_small_shell` |
| CASE-FAKES-15 | The files of a container list and read; a volume helper shows the volume | P1 | `case_fakes_15_files_of_a_container_list_and_read` |
| CASE-FAKES-16 | Kubernetes: pods, namespaces, delete (replaced by its controller), port forward, Kubernetes off | P1 | `case_fakes_16_kubernetes_pods_delete_and_forward` |
| CASE-FAKES-17 | The remote world lists every target: prod-1, build-box, staging-2, lab-tls, eks-staging, kind-dev, gke-prod, the ssh hosts, the kubeconfig and the two importable Docker contexts | P0 | `case_fakes_17_the_remote_world_lists_every_target` |
| CASE-FAKES-18 | Connections: test (timeout, expired token, namespaces, new host), add, duplicate, update, remove, a Colima machine cannot be removed here | P0 | `case_fakes_18_connections_test_add_and_remove` |
| CASE-FAKES-19 | Remote targets use the same clients; only remote actions are logged; an unreachable host fails with its cause | P0 | `case_fakes_19_remote_targets_use_the_same_clients_and_log_activity` |
| CASE-FAKES-20 | The error, empty, no-colima and all-stopped worlds answer as the Swift ones | P1 | `case_fakes_20_error_empty_and_no_colima_worlds_answer_as_the_swift_ones` |
| CASE-FAKES-21 | Settings, login item, host resources, disk usage and Docker contexts round-trip | P2 | `case_fakes_21_settings_and_system_round_trip` |
| CASE-FAKES-22 | New Container pulls the missing image, then creates; a taken name fails | P1 | `case_fakes_22_new_container_pulls_then_creates` |
| CASE-FAKES-23 | busy-200, two-running and compose-3 have the Swift worlds' counts | P2 | `case_fakes_23_busy_200_and_two_running_and_compose_3_content` |

## The state framework (`desk_state`)

| Id | Title | Priority | Test name |
|---|---|---|---|
| CASE-STATE-01 | Load runs its effect against a fake and selects the first reachable target | P0 | `case_state_01_load_runs_the_effect_and_selects_the_first_reachable_target` |
| CASE-STATE-02 | A page the selected target cannot show gives way to one it can | P1 | `case_state_02_a_page_the_target_cannot_show_gives_way` |
| CASE-STATE-03 | A failed load keeps the error for the shell | P1 | `case_state_03_a_failed_load_keeps_the_error_for_the_shell` |
| CASE-STATE-04 | Page ids round-trip | P2 | `case_state_04_page_ids_round_trip` |
| CASE-STATE-05 | Selection: click, toggle, range, refresh | P1 | `case_state_05_selection_click_toggle_range_and_refresh` |
| CASE-STATE-06 | Sort: header clicks flip and apply stably | P1 | `case_state_06_sort_clicks_flip_and_apply_stably` |
| CASE-STATE-07 | Streams open as effects, are read with `pump` and stop on cancel | P1 | `case_state_07_effect_streams_are_read_with_pump_and_cancelled` |
| CASE-STATE-08 | `Effect::map` wraps a child page's actions | P2 | `case_state_08_effect_map_wraps_the_actions_of_a_child_page` |
| CASE-FAKES-24 | The `*-linux` worlds are the Mac worlds on a Linux host: QEMU machines on x86_64 with sshfs, no Rosetta, amd64 images, `/home` paths, no "Apple Virtualization"; a pull, a new machine and the Lima log follow the host | `case_fakes_24_linux_worlds_describe_a_linux_host` |
| CASE-FAKES-25 | The default world is `busy-20-linux` on Linux and `busy-20` elsewhere; a Mac world name asks for the host's variant; the Mac worlds stay | `case_fakes_25_the_default_world_follows_the_host` |
