# Test cases: the Rust cdesk (BKD-006)

Folders: apps/cdesk. Spec: [spec-cdesk.md](spec-cdesk.md). Ids are `CASE-CDRS-<nn>` ("cdesk, Rust"); tests in `apps/cdesk/tests/` are named `case_cdrs_<nn>_…`.
The Swift tool's own case is CASE-CDESK-01 in [test-cases-cdesk.md](test-cases-cdesk.md). The unit tests run on the in-process fake world (`desk_fakes`),
the flows (`Scripts/e2e/flows`) on the Swift fake tools.

| Id | Title | Priority | Test name |
|---|---|---|---|
| CASE-CDRS-01 | `--help` lists every area; `--version` says dev; an unknown command or option exits 64 with plain text, also with `--json` | P0 | `case_cdrs_01_help_version_and_usage_errors` |
| CASE-CDRS-02 | `--json` anywhere on the line; ok results are `{"ok":true,"data":…}` with camelCase keys; errors are `{"ok":false,"error":{code,message,recovery}}`, exit 1 | P0 | `case_cdrs_02_json_envelope_and_camel_case_keys` |
| CASE-CDRS-03 | Text errors go to stderr as `cdesk: message` and `hint: …`; nothing on stdout | P0 | `case_cdrs_03_text_errors_go_to_stderr_with_a_hint` |
| CASE-CDRS-04 | `--target` names the target; a bare word is a Colima profile; `--machine` is the same; both together are refused | P0 | `case_cdrs_04_target_machine_and_bare_name` |
| CASE-CDRS-05 | Without a target the running machine of the current Docker context is used, else the first running one, else "No machine is running" | P0 | `case_cdrs_05_default_target_resolution` |
| CASE-CDRS-06 | `cdesk targets` lists machines and local engines with id, name, kind and reachability (text and JSON) | P0 | `case_cdrs_06_targets_lists_every_target` |
| CASE-CDRS-07 | `machines list/status/usage` print the Swift tables and sentences | P0 | `case_cdrs_07_machines_read_commands` |
| CASE-CDRS-08 | `machines start/stop/restart/create/edit/delete` report `{name, action}`; delete asks first without `--force`; unknown machine is machine-not-found | P0 | `case_cdrs_08_machines_life_cycle_and_confirmation` |
| CASE-CDRS-09 | `containers ls` hides stopped ones without `--all`, filters by `--project`, aliases `list` and `ps` | P0 | `case_cdrs_09_containers_list_filters_and_aliases` |
| CASE-CDRS-10 | `containers start/stop/restart/kill/pause/unpause/rm` report one result per container; a single failure is the command's error; several are listed and exit 1 | P0 | `case_cdrs_10_container_actions_report_per_container` |
| CASE-CDRS-11 | `containers kill --signal` normalizes names and numbers and refuses nonsense; `--project` acts on every member; removing a project needs `--yes` | P1 | `case_cdrs_11_kill_signal_and_project_actions` |
| CASE-CDRS-12 | `containers logs` prints lines, `--tail` and `--since` are read like Swift, JSON collects the lines | P1 | `case_cdrs_12_container_logs_options` |
| CASE-CDRS-13 | `containers exec` returns the command's output and exit code (JSON: `{output, exitCode}`) | P1 | `case_cdrs_13_container_exec_exit_code` |
| CASE-CDRS-14 | `images ls/pull/rm/prune/search/tags` print the Swift tables; prune asks first; `--json` pull collects the progress | P0 | `case_cdrs_14_images_commands` |
| CASE-CDRS-15 | `volumes ls/create/rm/prune`: a bad name is refused before the engine, an existing name changes nothing | P0 | `case_cdrs_15_volumes_commands` |
| CASE-CDRS-16 | `networks ls/inspect/create/rm/prune`: inspect finds by name, id or unique id prefix; an ambiguous prefix is refused | P0 | `case_cdrs_16_networks_commands` |
| CASE-CDRS-17 | `stats` prints one sample per running container and a total row; `stats <container>` one row; unknown container is container-not-found | P1 | `case_cdrs_17_stats_commands` |
| CASE-CDRS-18 | `files ls` and `files cat` (limit, truncation note, JSON with text or base64) | P1 | `case_cdrs_18_files_commands` |
| CASE-CDRS-19 | `kube pods/services/namespaces/logs/delete/forward` print the Swift tables; deleting a service asks first | P1 | `case_cdrs_19_kube_commands` |
| CASE-CDRS-20 | `context show` lists Docker and kube contexts; `context use` switches and says the sentence; a machine with no context is refused | P1 | `case_cdrs_20_context_commands` |
| CASE-CDRS-21 | The table printer pads columns left aligned and leaves the last column unpadded | P1 | `case_cdrs_21_table_layout` |
| CASE-CDRS-22 | Every Swift e2e flow in `Scripts/e2e/flows` passes with the Rust binary on the fake tools | P0 | `Scripts/e2e/rust-flows.sh` (and `case_cdrs_22_the_flow_files_all_parse` here) |
