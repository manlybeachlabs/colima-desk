# Test cases: Kubernetes reducer, every action (job fx5)

The Rust reducer tests of `desk_state::kube` (`crates/desk_state/tests/kube.rs`) are exhaustive (`TcaStore`, exhaustivity on): each
`send` and `receive` states the exact change of state, and every variant of `KubeAction` and of its child enums (`Stage`, `Delegate`,
`AlertAction`) is sent or received by at least one test. The cases below are the ones added for that; the earlier ones are in
`docs/test-cases-kubernetes.md`.

| Id | Title | Priority | Test name |
|---|---|---|---|
| kubernetes-S90 | Pods and Services: the page clock ticks every 2 s (date and forwards read), a moved date reaches the state, and the clock stops when the page goes | P1 | `kubernetes_s90_the_page_clock_ticks_until_the_page_goes` |
| kubernetes-S100 | Pods and Services: selecting a section switches the page and closes the pod tabs | P1 | `kubernetes_s100_selecting_a_section_switches_the_page_and_closes_the_pod_tabs` |
| kubernetes-S101 | Pods and Services: the menu refreshes and switches the section | P1 | `kubernetes_s101_the_menu_refreshes_and_switches_the_section` |
| kubernetes-S102 | Pods: the menu opens the Logs and the Terminal and asks to delete the selected pod | P1 | `kubernetes_s102_the_menu_opens_the_logs_and_the_terminal_and_asks_to_delete` |
| kubernetes-S103 | Pods and Services: a menu command that does not apply does nothing | P2 | `kubernetes_s103_a_menu_command_that_does_not_apply_does_nothing` |
| kubernetes-S104 | Pods: the Terminal tab collects lines (a partial prompt is replaced) and shows a failure | P1 | `kubernetes_s104_the_terminal_tab_collects_lines_and_failures` |
| kubernetes-S105 | Pods: the Exec tab (was Terminal) runs no hidden shell session (R07, kube-remote-S12) | P1 | `kubernetes_s105_the_exec_tab_runs_no_hidden_shell` |
| kubernetes-S106 | Pods: failed logs say so and Try Again streams again | P1 | `kubernetes_s106_failed_logs_say_so_and_try_again_streams_again` |
| kubernetes-S107 | Pods and Services: a stopped machine starts in place; a start that fails says why | P0 | `kubernetes_s107_a_stopped_machine_starts_in_place` |
| kubernetes-S108 | Pods and Services: a kubeconfig cluster has no machine actions | P2 | `kubernetes_s108_a_cluster_without_a_machine_has_no_machine_actions` |
| kubernetes-S109 | Pods and Services: Open Machines goes to the machine of the cluster | P1 | `kubernetes_s109_open_machines_goes_to_the_machine_of_the_cluster` |
| kubernetes-S110 | Services: a forward that ends by itself says so | P1 | `kubernetes_s110_a_forward_that_ends_by_itself_says_so` |
| kubernetes-S111 | Services: Open does not reuse a dead forward | P1 | `kubernetes_s111_open_does_not_reuse_a_dead_forward` |
| kubernetes-S112 | Services: Open that cannot start says why in a toast | P1 | `kubernetes_s112_open_that_cannot_start_says_why` |
| kubernetes-S113 | Services: Open on a chosen TLS port uses https | P2 | `kubernetes_s113_open_on_a_chosen_port_uses_that_port` |
| kubernetes-S114 | Services: stopping a forward that is gone or refused is said in plain words | P2 | `kubernetes_s114_stopping_a_forward_that_is_gone_or_refused_is_plain` |
| kubernetes-S115 | Pods and Services: each picture Stage sets its own part of the state | P2 | `kubernetes_s115_each_stage_sets_its_own_part_of_the_state` |
| kubernetes-S116 | Pods: Turn On and Turn Off failures say why | P1 | `kubernetes_s116_turn_on_and_off_failures_say_why` |
| kubernetes-S117 | Pods: the Stats tab reads again every third tick | P1 | `kubernetes_s117_the_stats_tab_reads_again_every_third_tick` |
| kubernetes-S118 | Pods: every answer of the Stats tab has its words | P1 | `kubernetes_s118_every_answer_of_the_stats_tab_has_its_words` |
| kubernetes-S119 | Pods: tabs without a pod or on the same tab do nothing | P2 | `kubernetes_s119_tabs_without_a_pod_or_on_the_same_tab_do_nothing` |
| kubernetes-S120 | Services: selecting a service shows its detail and again clears | P1 | `kubernetes_s120_selecting_a_service_shows_its_detail_and_again_clears` |
| kubernetes-S121 | Pods and Services: Reload resolves first; quiet reloads wait for a load; no target asks nothing | P2 | `kubernetes_s121_reload_resolves_first_and_quiet_reloads_wait_for_a_load` |
| kubernetes-S122 | Pods and Services: a new read drops what is gone or failed | P1 | `kubernetes_s122_a_new_read_drops_what_is_gone_or_failed` |
| kubernetes-S123 | Pods and Services: a tick of a page that is not loaded reads nothing | P2 | `kubernetes_s123_a_tick_of_a_page_that_is_not_loaded_reads_nothing` |
| kubernetes-S124 | Pods and Services: leaving drops the detail; coming back reads again without the loading screen | P1 | `kubernetes_s124_leaving_drops_the_detail_and_coming_back_reads_again_quietly` |
| kubernetes-S125 | Pods and Services: leaving during a load sets it back to idle | P1 | `kubernetes_s125_leaving_during_a_load_sets_it_back_to_idle` |
| kubernetes-S126 | Pods and Services: the shell picking another target is observed and the old answer is dropped | P0 | `kubernetes_s126_the_shell_picking_another_target_is_observed_and_the_old_answer_is_dropped` |
