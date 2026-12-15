# Test cases: engine, kubectl adapter (ENG-005)

Area `ekube`. Test names start with the case id (`case_ekube_<nn>_...` in `crates/desk_core/src/kube/tests.rs`). Spec: `docs/spec-kubernetes.md`, section "Targets and auth plugins".

Two kinds of tests run the same flows:

* **sh fake** (`case_ekube_*` without `swift` in the name): a small POSIX `kubectl` written to a temp folder by the test. It checks `--kubeconfig` and `--context` against the kubeconfig file, answers from `fixtures/golden/kube/`, records each call, and plays failure scenarios (`FAKE_SCENARIO`). It runs on every host.
* **Swift fake** (`..._swift_...`): the real `fake-kubectl` of the Swift package (`swift build --product fake-kubectl`, found in `$FAKE_BIN_DIR` or `.build/debug`). Needs a Swift toolchain, so on a host without the binary these tests print `SKIPPED` and pass; `DESK_REQUIRE_FAKES=1` turns the skip into a failure. Two kubeconfig files, three contexts.

Every test uses a temp `HOME` and `KUBECONFIG`; none reads `~/.kube`, `~/.colima` or `~/.ssh`.

| Case | Title | Priority | Test name |
|---|---|---|---|
| CASE-EKUBE-01 | The target id says which file and context: `kube/<ctx>`, `kube/<file>#<ctx>`, `colima/<profile>`; a Docker id is refused | P0 | `case_ekube_01_target_ids` |
| CASE-EKUBE-02 | Pods of all namespaces read with `--all-namespaces`; fields (ready, restarts, node, labels, created) | P0 | `case_ekube_02_pods_all_namespaces` |
| CASE-EKUBE-03 | Pods of one namespace read with `-n` | P0 | `case_ekube_03_pods_one_namespace` |
| CASE-EKUBE-04 | Failing, terminating and pending pods | P0 | `case_ekube_04_pod_states` |
| CASE-EKUBE-05 | Services: type, cluster IP, external IP, ports | P0 | `case_ekube_05_services` |
| CASE-EKUBE-06 | Namespaces | P0 | `case_ekube_06_namespaces` |
| CASE-EKUBE-07 | `--kubeconfig` and `--context` are on every call, the default kubeconfig adds no flag, `~/` expands | P0 | `case_ekube_07_flags_on_every_call` |
| CASE-EKUBE-08 | Two kubeconfig files and three contexts each reach their own cluster (sh fake) | P0 | `case_ekube_08_two_files_three_contexts` |
| CASE-EKUBE-09 | Two kubeconfig files and three contexts against the Swift `fake-kubectl`: namespaces, pods, services, delete, logs, top, forward | P0 | `case_ekube_09_swift_two_files_three_contexts` |
| CASE-EKUBE-10 | A context the file does not have reads plainly (and "Kubernetes is off" for a Colima machine) | P1 | `case_ekube_10_unknown_context` |
| CASE-EKUBE-11 | Delete a pod and a service; a missing object says `No pod x in ns` | P0 | `case_ekube_11_delete` |
| CASE-EKUBE-12 | Pod logs follow: `logs -f --timestamps -n ns --tail=N pod -c c`, time and text split, stderr is not a line | P0 | `case_ekube_12_logs_follow` |
| CASE-EKUBE-13 | Previous logs use `--previous` and end; a missing pod ends the stream with an error | P1 | `case_ekube_13_logs_previous_and_missing` |
| CASE-EKUBE-14 | Dropping the log stream ends kubectl | P1 | `case_ekube_14_logs_cancel_kills_kubectl` |
| CASE-EKUBE-15 | Port forward start, list, stop (the process ends, the list is empty) | P0 | `case_ekube_15_port_forward_start_list_stop` |
| CASE-EKUBE-16 | A forward that fails to start says why; a forward that dies leaves the list | P0 | `case_ekube_16_port_forward_failure_and_death` |
| CASE-EKUBE-17 | Quitting (dropping the adapter) ends every forward | P0 | `case_ekube_17_drop_stops_forwards` |
| CASE-EKUBE-18 | `top`: figures, no metrics API, no sample yet | P1 | `case_ekube_18_top` |
| CASE-EKUBE-19 | Exec opens a shell in the pod over a pseudo terminal | P1 | `case_ekube_19_exec_pod_terminal` |
| CASE-EKUBE-20 | No kubectl: a plain error with the install hint | P0 | `case_ekube_20_no_kubectl` |
| CASE-EKUBE-21 | Unreachable cluster: `HostUnreachable` with a hint | P0 | `case_ekube_21_unreachable` |
| CASE-EKUBE-22 | Expired sign-in: `KubeAuthExpired` (Unauthorized, token expired, `getting credentials`) | P0 | `case_ekube_22_expired_token` |
| CASE-EKUBE-23 | Forbidden: `PermissionDenied` with kubectl's sentence | P0 | `case_ekube_23_forbidden` |
| CASE-EKUBE-24 | An auth plugin that is not installed is named | P0 | `case_ekube_24_auth_plugin_missing` |
| CASE-EKUBE-25 | An auth plugin on the login shell's PATH, not the app's, is found (merge of PATHs; kubectl gets it) | P0 | `case_ekube_25_plugin_on_login_path` |
| CASE-EKUBE-26 | A call that hangs ends with `Timeout` and kubectl is killed | P1 | `case_ekube_26_call_timeout` |
| CASE-EKUBE-27 | A pinned run never looks at the real PATH or the login shell | P0 | `case_ekube_27_pinned_run_ignores_real_path` |
| CASE-EKUBE-28 | The Docker side of `Logs` and `Exec` is refused as unsupported | P2 | `case_ekube_28_docker_side_unsupported` |
| CASE-EKUBE-29 | Top figures and quantities parse (`3m`, `250000000n`, `12Mi`, `1Gi`) | P2 | `case_ekube_29_quantities` |
| CASE-EKUBE-30 | No kubectl on the Mac, a Colima machine's cluster: lists and delete run through `colima ssh --profile <p> -- sudo k3s kubectl` (kube-engine S14) | P0 | `case_ekube_30_colima_ssh_fallback` |
| CASE-EKUBE-31 | The fallback does not cover a port forward (S15), a cluster that is not a Colima machine's, or a Mac without `colima` (S16) | P1 | `case_ekube_31_fallback_needs_a_colima_cluster_and_no_port_forward` |
| CASE-EKUBE-32 | Cancelling a sign-in (dropping it) kills `kubectl version` and its sign-in plugin (a child that waits) at once, not at the three-minute deadline; a "browser" the plugin started in the background is not killed (ia-S63) | P0 | `case_ekube_32_cancelled_sign_in_kills_kubectl_and_its_plugin_not_the_browser` |
