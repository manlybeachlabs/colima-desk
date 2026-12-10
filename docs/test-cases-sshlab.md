# Test cases: fake-ssh and the SSH lab (`tools/fake-ssh/`, `Scripts/real/ssh-lab.sh`)

Issue ENG-011 (`docs/backlog/v0.3/11-engine/README.md` in the ops repo). How to run both: `docs/real-tests.md`, section "The SSH lab".

`tools/fake-ssh/fake-ssh` stands in for `ssh` in tests (no network, no `~/.ssh`). `FAKE_SSH_MODE` picks what it does: `ok` (default: pipe to an
engine given by `FAKE_SSH_ENGINE` or `FAKE_SSH_SOCKET`), `host-key-unknown`, `auth-failed`, or the name of any text in `fixtures/golden/ssh/`.
The tests are in `crates/desk_core/tests/fake_ssh_tool.rs` (the Rust side, through the real SSH transport) and `tools/fake-ssh/test.sh`
(the script alone). The lab script is checked by `bash -n`, shellcheck (when installed) and `ssh-lab.sh --dry-run up` (see `docs/real-tests.md`);
it runs for real only on the Linux test host in phase M.

| id | Given · When · Then | prio | test |
|---|---|---|---|
| CASE-SSHLAB-01 | fake-ssh in mode ok, bridged to a scripted engine · Containers list through the SSH transport · the golden containers come back and the engine saw the request | P0 | `case_sshlab_01_ok_pipes_to_the_engine` |
| CASE-SSHLAB-02 | mode host-key-unknown · Containers list · `host-key-unknown`, the recovery names `ssh -p 2222 dev@box` | P0 | `case_sshlab_02_host_key_unknown_is_a_plain_error` |
| CASE-SSHLAB-03 | mode auth-failed · Containers list · `auth-failed` | P0 | `case_sshlab_03_auth_failed_is_a_plain_error` |
| CASE-SSHLAB-04 | `-o StrictHostKeyChecking=no` (or accept-new) in any mode · run · exit 2, nothing connected | P0 | `case_sshlab_04_refuses_to_accept_host_keys` |
| CASE-SSHLAB-05 | Any golden name as mode, an unknown mode · run · the golden text and code, or exit 2 with a plain line | P1 | `case_sshlab_05_golden_names_and_unknown_modes` |
| CASE-SSHLAB-06 | The lab script · `--dry-run up`, `down`, `env`, an unknown command · prints the steps with no Docker call; refuses unsafe state dirs and macOS | P0 | `case_sshlab_06_lab_dry_run_and_refusals` |
