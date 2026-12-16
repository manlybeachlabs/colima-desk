# Test cases: Kubernetes on a remote cluster, day to day (R07)

Spec: [spec-kube-remote.md](spec-kube-remote.md). `CASE-KRM-<n>` covers `kube-remote-S<n>`. The kubectl adapter's cases are in
`crates/desk_core/src/kube/tests.rs`; the reducer's in `crates/desk_state/tests/kube_more.rs` (on the fake world `k8s-big`: 1550 pods in
53 namespaces, 8 nodes). Flows (`castle_xrun`, by test id): `Scripts/ui/rs-flows/kube-big-scroll.json`, `kube-pod-whole.json`,
`kube-kinds.json`, `kube-pods.json`.

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-KRM-01 | kube-remote-S01, S29 | The big list is read once and listed whole; the view keeps its rows until they change and finds a pod by index; a flow scrolls to the end | P0 | `case_krm_01_the_big_list_is_read_once_and_listed_whole`, flow `kube-big-scroll` |
| CASE-KRM-03 | kube-remote-S03 | Search narrows by name, namespace, node or status, every word must match | P0 | `case_krm_03_search_narrows_by_name_namespace_node_or_status`, `case_krm_03_the_namespace_picker_lists_all_then_every_namespace_and_searches` |
| CASE-KRM-04 | kube-remote-S04 | A column title sorts; a second press turns the order round | P1 | `case_krm_04_a_column_title_sorts_and_a_second_press_turns_it_round` |
| CASE-KRM-05 | kube-remote-S05 | Failing pods (CrashLoopBackOff, Error, ImagePullBackOff, Pending over 5 min) are counted and can be shown alone | P0 | `case_krm_05_failing_pods_are_counted_and_filtered`, `case_krm_05_one_failing_count_for_badge_page_and_overview` |
| CASE-KRM-06 | kube-remote-S06 | A quiet reload keeps the list and the selection (the view reloads every 15 s) | P1 | `case_krm_06_a_quiet_reload_keeps_the_list_and_the_selection`, `case_krm_06_a_quiet_read_of_the_same_lists_keeps_the_rows_and_every_kind_searches`, `case_krm_06_the_same_target_written_again_keeps_the_selection` |
| CASE-KRM-07 | kube-remote-S07, S10 | Selecting a pod reads its whole (owner, containers, conditions) and its events | P0 | `case_krm_07_selecting_a_pod_reads_its_whole_and_its_events` |
| CASE-KRM-08 | kube-remote-S08 | Env from Secrets and ConfigMaps shows by reference, never resolved | P0 | `case_krm_08_a_pod_whole_with_env_by_reference`, `case_krm_08_env_from_secrets_shows_by_reference_only` |
| CASE-KRM-09 | kube-remote-S09 | A log follow is `kubectl logs -f` of the chosen container, and stopping it ends kubectl | P0 | `case_krm_09_logs_follow_args_and_stop` |
| CASE-KRM-11 | kube-remote-S11 | YAML without managed fields, read once per pod | P1 | `case_krm_11_yaml_without_managed_fields`, `case_krm_11_the_yaml_tab_reads_the_pod_once` |
| CASE-KRM-12 | kube-remote-S12 | Exec runs one command and keeps its output and exit code; a shell opens in the system terminal with a quoted line | P0 | `case_krm_12_exec_runs_one_command_and_keeps_its_output`, `case_krm_12_a_shell_line_is_quoted_for_sh`, `case_krm_12_exec_passes_the_command_as_one_word_after_the_separator`, `case_krm_12_open_shell_line_splits_into_the_exact_kubectl_words`, `case_krm_12_terminal_launchers_per_system` |
| CASE-KRM-13 | kube-remote-S13 | A pod port is forwarded and opened | P1 | `case_krm_13_a_pod_port_is_forwarded_and_opened`, `case_krm_13_pod_port_forward_args_and_stop` |
| CASE-KRM-14 | kube-remote-S14 | Restart asks first, then deletes the pod so its controller starts a new one | P0 | `case_krm_14_restart_asks_then_deletes_the_pod` |
| CASE-KRM-15 | kube-remote-S15 | Workloads list each kind with ready of desired | P0 | `case_krm_15_workloads_list_each_kind_with_ready_of_desired` |
| CASE-KRM-16 | kube-remote-S16 | Scale a Deployment; the list is read again | P0 | `case_krm_16_scale_a_deployment` |
| CASE-KRM-17 | kube-remote-S17 | Rollout restart asks first | P1 | `case_krm_17_rollout_restart_asks_first` |
| CASE-KRM-18 | kube-remote-S18 | A workload lists its pods | P1 | `case_krm_18_a_workload_lists_its_pods` |
| CASE-KRM-20 | kube-remote-S20 | Ingresses open their host | P1 | `case_krm_20_ingresses_open_their_host` |
| CASE-KRM-21 | kube-remote-S21 | ConfigMaps list keys and values | P1 | `case_krm_21_config_maps_list_keys_and_values` |
| CASE-KRM-22 | kube-remote-S22 | Secrets list keys, never values; one value shows on request and goes on Hide or on leaving | P0 | `case_krm_22_a_secret_list_keeps_keys_never_values`, `case_krm_22_a_secret_value_shows_only_when_asked_and_goes_on_hide` |
| CASE-KRM-23 | kube-remote-S23 | Nodes with what they use when metrics-server answers | P1 | `case_krm_23_node_metrics_read`, `case_krm_23_nodes_with_their_use` |
| CASE-KRM-24 | kube-remote-S24 | Events: warnings first, all on request, newest first | P1 | `case_krm_24_events_warnings_first_and_all_on_request` |
| CASE-KRM-25 | kube-remote-S25 | The Overview of a cluster has its health | P0 | `case_krm_25_the_overview_of_a_cluster_has_its_health` |
| CASE-KRM-26 | kube-remote-S26 | A Colima machine with Kubernetes has the same health | P1 | `case_krm_26_a_colima_machine_with_kubernetes_has_the_same_health` |
| CASE-KRM-27 | kube-remote-S27 | One list per kind, in chunks of 500, no call per pod; the health reads one list per kind | P0 | `case_krm_27_one_list_per_kind_in_chunks`, `case_krm_27_cluster_health_from_one_list_per_kind` |
| CASE-KRM-28 | kube-remote-S28 | Failures read plainly | P1 | `case_krm_28_failures_read_plainly` |
| CASE-KRM-29 | kube-remote-S29 | Every kind reads back from kubectl's JSON, on the big world | P0 | `case_krm_29_every_kind_reads_back_from_kubectl_json` |
| CASE-KRM-30 | kube-remote-S31 | A cluster whose lists fail: the headline says it cannot be read (orange), no counts; an answer brings "answers" and the counts back | P1 | `crates/desk_state/tests/overview.rs` `case_krm_30_a_cluster_whose_lists_fail_is_not_said_to_answer`; live flow `Scripts/ui/rs-flows/live-kube-unreadable.json` |
| CASE-KRM-31 | kube-remote-S32 | The wheel over the rows scrolls a long list; the indicator, pressed or dragged, moves it | P0 | `crates/castle_kit/src/table/tests.rs` `case_krm_31_the_wheel_over_the_rows_and_the_indicator_scroll_a_long_list`; `crates/castle_kit/src/scroll_indicator.rs` thumb tests; real wheel and drag on Linux (xdotool) and the Mac, pictures in the ops findings |

Not automated: S02 (readable names: middle cut and tooltip; seen in the pictures), S09 (logs container, filter, copy: flow
`kube-pod-whole`), S19 (no Open on a service without selector: flow `kube-services` and the picture `service-no-selector`), S30 (the
sidebar group: flow `kube-kinds`).
