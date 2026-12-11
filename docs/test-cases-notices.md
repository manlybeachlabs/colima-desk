# Test cases: Notices of pages a connection cannot show (O4)

Spec `docs/spec-notices.md`. Test names start with the spec id in lower case: `notices_s<nn>_<what>`. The reducer tests (exhaustive `TcaStore`) are in `crates/desk_state/src/connections/notices.rs`; the view tests in `crates/desk_ui/tests/notices.rs`; flows `notice-pods-turn-on-k8s` and `notice-commands-ssh-host`. Views are also proved by the pictures (`--world`, `--target`).

Folders: crates/desk_state/src/connections crates/desk_ui/src/notices.rs

| Id (spec scenario) | Title | Priority | Test name |
|---|---|---|---|
| notices-S01 | A Docker page on a cluster: words, Show Pods, Switch Host… | P0 | `notices_s01_a_docker_page_on_a_cluster_says_it_has_no_docker` |
| notices-S02 | Pods and Services on a host without Colima: the three buttons | P0 | `notices_s02_pods_on_a_host_without_colima_offers_install_switch_and_add` |
| notices-S03 | No cluster known: Add a Cluster… first | P1 | `notices_s03_no_cluster_known_puts_add_a_cluster_first` |
| notices-S04 | Colima machine with Kubernetes off keeps S16 and gains Switch to a Cluster… | P0 | `notices_s04_kubernetes_off_on_a_machine_gains_switch_to_a_cluster` |
| notices-S05 | Commands on an SSH host: the two commands, Create the Context, Copy Commands | P0 | `notices_s05_commands_on_an_ssh_host_shows_the_context_commands` |
| notices-S06 | An existing context is never overwritten | P0 | `notices_s06_an_existing_context_is_never_overwritten` |
| notices-S07 | Commands on a cluster: the kubectl line | P1 | `notices_s07_commands_on_a_cluster_copies_the_kubectl_line` |
| notices-S08 | Every page opens, none is dimmed | P0 | `notices_s08_every_page_opens_with_a_notice_on_an_ssh_host` |
| notices-S09 | Each notice can be drawn | P1 | `notices_s09_notice_ids_are_drawn` |
