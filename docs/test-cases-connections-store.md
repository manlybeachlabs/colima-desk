# Test cases: the connections store, the secrets trait and the activity log

Test names start with the case id (`case_cons_<nn>_...`). Issues: CON-005 (one file shared with `cdesk`, no secret in it), CON-006
(secrets in the system store), CON-008 (local activity log); module page `docs/backlog/v0.3/09-connections/README.md` in the ops repo.
Code: `crates/desk_core/src/connections/`, `crates/desk_platform/src/secrets.rs`. Fixtures: `crates/desk_core/src/connections/fixtures/`.
Every test runs on a temporary home (`HOME`, `KUBECONFIG`, `DOCKER_CONFIG` are parameters of `Environment`), never on the owner's files.

## Store behaviour (what the code promises)

* `connections.json` sits in the app's config folder: `{ "version": 1, "connections": [...] }`. It holds the connection kinds
  (Docker over unix, ssh, tcp with TLS file paths; Kubernetes), name, group, tags, favourite. It never holds a secret.
* A write replaces the file whole (temporary file in the same folder, flush, rename); readers never see half a file.
* Every call reads the file again, so `cdesk` and the app share one list.
* A file without a version (a bare list, or an object without `version`) is read as version 0 and written back as version 1.
  A file with a newer version, or one that is not valid JSON, is refused with a plain message and left untouched.
* The activity log is `activity.jsonl`, one JSON line per action, append-only, newest 1000 kept; an unreadable line is skipped.

| Id | Spec | Title | Priority | Test name |
|---|---|---|---|---|
| CASE-CONS-01 | connections-S01 | Every connection kind survives a round trip through the file | P0 | `store::case_cons_01_every_kind_round_trips` |
| CASE-CONS-02 | connections-S02 | The file has a version and holds no secret | P0 | `store::case_cons_02_file_has_version_and_no_secret` |
| CASE-CONS-03 | connections-S03 | Adding an id that exists is an error; an empty name is refused | P0 | `store::case_cons_03_duplicate_and_empty_name_refused` |
| CASE-CONS-04 | connections-S04 | Update and remove work; an unknown id says so | P0 | `store::case_cons_04_update_remove_and_unknown` |
| CASE-CONS-05 | connections-S05 | A write is atomic: readers never see a broken file, no temporary file is left | P0 | `store::case_cons_05_atomic_write` |
| CASE-CONS-06 | connections-S06 | A version 0 file is migrated on the next write | P1 | `store::case_cons_06_migrates_version_zero` |
| CASE-CONS-07 | connections-S07 | A newer version is refused and left untouched | P1 | `store::case_cons_07_newer_version_refused` |
| CASE-CONS-08 | connections-S08 | A broken file is refused and left untouched | P1 | `store::case_cons_08_broken_file_refused` |
| CASE-CONS-09 | connections-S09 | A second store on the same file (cdesk) sees the app's entry | P0 | `store::case_cons_09_two_stores_share_the_file` |
| CASE-CONS-10 | connections-S10 | ssh_config: hosts with user, port, hostname, ProxyJump | P0 | `ssh::case_cons_10_ssh_hosts_of_the_fixture` |
| CASE-CONS-11 | connections-S11 | ssh_config: Include (relative, glob, nested) in place | P0 | `ssh::case_cons_11_include_is_followed` |
| CASE-CONS-12 | connections-S12 | ssh_config: patterns, negation and `Host *` give defaults, never rows; Match is skipped | P0 | `ssh::case_cons_12_patterns_give_defaults_not_rows` |
| CASE-CONS-13 | connections-S13 | ssh_config: no file is an empty list; an include loop ends | P1 | `ssh::case_cons_13_missing_file_and_include_loop` |
| CASE-CONS-14 | connections-S14 | kubeconfig: contexts, servers, namespace, current context | P0 | `kube::case_cons_14_contexts_of_one_file` |
| CASE-CONS-15 | connections-S15 | kubeconfig: several files merge, the first wins | P0 | `kube::case_cons_15_several_files_merge` |
| CASE-CONS-16 | connections-S16 | kubeconfig: a named file that is missing or not YAML is a plain error; the default one missing is no contexts | P1 | `kube::case_cons_16_errors_and_default` |
| CASE-CONS-17 | connections-S17 | A ticked context becomes a connection with the right id | P1 | `kube::case_cons_17_context_becomes_connection` |
| CASE-CONS-18 | connections-S18 | Docker contexts: ssh and tcp only, current mark, TLS file paths, import as connections | P0 | `docker::case_cons_18_docker_contexts_for_import` |
| CASE-CONS-19 | connections-S19 | Activity log: appended entries read newest first with a limit | P0 | `activity::case_cons_19_newest_first` |
| CASE-CONS-20 | connections-S20 | Activity log is capped | P0 | `activity::case_cons_20_capped` |
| CASE-CONS-21 | connections-S21 | Activity log skips a torn line; two handles both append | P1 | `activity::case_cons_21_torn_line_and_two_writers` |
| CASE-CONS-22 | connections-S22 | The client trait: add, list, remove, status from the poller, activity of each | P0 | `live::case_cons_22_client_trait_round` |
| CASE-CONS-23 | connections-S23 | Test goes through the tester; no tester says "Not built yet"; the result is logged | P0 | `live::case_cons_23_test_goes_through_the_tester` |
| CASE-CONS-24 | connections-S24 | The client trait reads the pick lists from the given home only | P1 | `live::case_cons_24_pick_lists_from_given_home` |
| CASE-CONS-25 | connections-S25 | Secrets trait: get, set, replace, delete (twice) by key | P0 | `desk_platform secrets::case_cons_25_memory_store_get_set_delete` |

Not covered here (later jobs): Test over the real SSH and Kubernetes transports (CASE-CONS-23 uses a fake tester); the libsecret and
Keychain implementations of the trait (per platform); `cdesk --target` reading the file (the cdesk job).
