# Test cases: installing the agent and agent-backed targets (AGT-005, AGT-006)

Area `agentinstall`. Spec: `docs/spec-agent-install.md`. Tests: `crates/desk_core/src/agent/tests.rs` (the install against a stand-in `ssh` with a temporary
home, the agent routes against the fake agent of `desk_proto`).

The stand-in `ssh` is `tools/fake-ssh/fake-ssh` behind a small wrapper that runs the remote command through a shell, as a real `ssh` does, with `HOME` set to a
temporary folder. Failure modes (`host-key-unknown`, `auth-failed`) come from the tool itself. No test reads `~/.ssh`, `~/.docker`, `~/.kube` or `~/.colima`.

| Case | Title | Test name |
|---|---|---|
| CASE-AGENTINSTALL-01 | `uname -sm` is read into an OS and an architecture; an unknown one is a plain error | `case_agentinstall_01_platform_detection` |
| CASE-AGENTINSTALL-02 | The binary list: one file per target and a checksum list; a missing file, a missing entry or a file that does not match its checksum is refused | `case_agentinstall_02_binary_store` |
| CASE-AGENTINSTALL-03 | Install on a fresh home: the binary lands in `~/.local/share/colima-desk/deskd-<version>`, runs, has the right checksum, `~/.local/bin/deskd` points at it, and nothing is written outside the home | `case_agentinstall_03_install_fresh_home` |
| CASE-AGENTINSTALL-04 | Installing again with the same version changes nothing and says it is up to date | `case_agentinstall_04_install_is_idempotent` |
| CASE-AGENTINSTALL-05 | Upgrade: an older version on the host is replaced, the link moves, the old file goes | `case_agentinstall_05_upgrade` |
| CASE-AGENTINSTALL-06 | Remove: files, link and folder go; a second remove is fine; a link that is not ours stays | `case_agentinstall_06_remove` |
| CASE-AGENTINSTALL-07 | A host with no room left is refused before anything is copied, with the numbers in plain words | `case_agentinstall_07_no_space` |
| CASE-AGENTINSTALL-08 | A home mounted noexec is refused with a plain message and a hint; nothing is left behind | `case_agentinstall_08_noexec_home` |
| CASE-AGENTINSTALL-09 | A host whose architecture has no bundled binary is refused before anything is copied | `case_agentinstall_09_unknown_arch` |
| CASE-AGENTINSTALL-10 | A binary damaged on the way (the checksum on the host differs) is removed and refused | `case_agentinstall_10_checksum_mismatch` |
| CASE-AGENTINSTALL-11 | A binary that does not run on the host is removed and refused | `case_agentinstall_11_binary_does_not_run` |
| CASE-AGENTINSTALL-12 | An unknown host key and a refused login come back as the plain SSH errors, not as install errors | `case_agentinstall_12_ssh_errors` |
| CASE-AGENTINSTALL-13 | The status of a host: nothing, current, older, newer, broken file | `case_agentinstall_13_status` |
| CASE-AGENTINSTALL-14 | Progress steps are reported in order | `case_agentinstall_14_progress_steps` |
| CASE-AGENTINSTALL-15 | The command that starts the agent over ssh is `ssh [options] host ~/.local/bin/deskd serve --stdio` | `case_agentinstall_15_serve_command_line` |
| CASE-AGENTINSTALL-16 | A snapshot through the fake agent: containers, images, volumes and networks of a target come from one request | `case_agentinstall_16_snapshot_through_agent` |
| CASE-AGENTINSTALL-17 | Several lists in one poll share one snapshot; an action asks again | `case_agentinstall_17_one_request_per_poll` |
| CASE-AGENTINSTALL-18 | A host without the agent works through the fallback; the answer is the fallback's | `case_agentinstall_18_fallback_when_no_agent` |
| CASE-AGENTINSTALL-19 | The link to the agent breaks: the call falls back, and the next call dials again | `case_agentinstall_19_link_breaks_then_redial` |
| CASE-AGENTINSTALL-20 | A Docker error from the agent (no such container) is the answer; it does not fall back | `case_agentinstall_20_agent_errors_are_answers` |
| CASE-AGENTINSTALL-21 | Logs, events, files and a terminal go through the agent; closing the stream tells the agent | `case_agentinstall_21_streams_through_agent` |
| CASE-AGENTINSTALL-22 | Targets that are not on an agent host go to the fallback untouched; actions go to the fallback and refresh the snapshot | `case_agentinstall_22_other_targets_and_actions` |
| CASE-AGENTINSTALL-23 | Pods and services come through the agent for a Kubernetes target on the host | `case_agentinstall_23_kube_through_agent` |
| CASE-AGENTINSTALL-24 | A section the agent could not read is that section's error; the other sections still answer | `case_agentinstall_24_partial_snapshot` |
| CASE-AGENTINSTALL-25 | End to end through a real process: `ssh` (the stand-in) starts `~/.local/bin/deskd serve --stdio`, hello works, lists come from the agent; a host with no agent there is served by the fallback | `case_agentinstall_25_ssh_dialer_end_to_end` |
| CASE-AGENTINSTALL-26 | (helper, not a case) the process the test above starts: serves the fake agent on its standard input and output | `case_agentinstall_26_fake_agent_process` |
| CASE-AGENTINSTALL-27 | The real `deskd` binary is installed into a temporary home, started over the stand-in ssh and says hello; remove leaves nothing (skips without a built `deskd`; `DESK_REQUIRE_DESKD=1` makes the skip a failure) | `case_agentinstall_27_real_deskd_install_and_serve` |
