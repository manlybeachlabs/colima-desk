# Test cases: Docker over SSH (desk_core::ssh and docker::transport::ssh)

Issues ENG-008 and ENG-009 (`docs/backlog/v0.3/11-engine/README.md` in the ops repo). Spec: `docs/spec-targets.md` (transports; the SSH
section below is what the code does until e1's spec has it). Strategy: step 3 of `docs/backlog/v0.3/strategy.md`.

## What the SSH transport does (the spec this job follows)

* A target is `[user@]host[:port]`, an `ssh://user@host:port[/socket]` URL, or an alias of `~/.ssh/config`. The app reads no keys and no config:
  `ssh` does.
* Each connection runs `ssh -o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=15 -o ServerAliveCountMax=3 -o ControlMaster=auto
  -o ControlPath=<app dir>/cm-%C -o ControlPersist=60 [-p port] <destination> docker system dial-stdio`. A custom socket runs
  `docker --host unix://<socket> system dial-stdio`; a host without a `docker` command can use `nc -U <socket>`. The app directory is
  private (mode 0700); when its path is too long for a unix socket the options for ControlMaster are left out (it still works, slower).
* The stdin and stdout of that process are the byte stream. `ssh` cannot say "connected" before the engine speaks, so a failure shows on
  the first write or read: the stream waits for `ssh` to exit and turns its standard error into a plain error.
* Never `StrictHostKeyChecking=no`, never a password prompt. An unknown host key is `host-key-unknown` with the recovery "open a terminal,
  run `ssh <destination>` and accept the key yourself" (`ssh::terminal_command` gives the command for the button).
* Errors: unknown or changed host key `host-key-unknown`; refused login `auth-failed`; no route, refused, cannot resolve, closed by the host
  `host-unreachable`; ssh gave up waiting `timeout`; `docker` not on the host `docker-missing`; Docker socket not allowed `permission-denied`;
  Docker daemon down `docker-unreachable`; anything else `command-failed` with ssh's own line.

Golden stderr texts are in `fixtures/golden/ssh/` (`README.md` there says which were recorded from real OpenSSH and which are written by hand).
Tests are in `crates/desk_core/tests/ssh_unit.rs` (no process) and `ssh_transport.rs` (a fake `ssh` script on a path the test gives, which
pipes to an in-process scripted engine or to the Swift package's `fake-dockerd`; the latter skips with a message when not built, as in
`docs/test-cases-engine-docker.md`). Nothing touches `~/.ssh` or the owner's Docker.

| id | Given · When · Then | prio | test |
|---|---|---|---|
| CASE-SSH-01 | `user@host:2222` and a control dir · build the arguments · BatchMode, ControlMaster, ControlPath `<dir>/cm-%C`, ControlPersist 60, `-p 2222`, then `docker system dial-stdio` | P0 | `case_ssh_01_arguments_use_batch_mode_and_control_master` |
| CASE-SSH-02 | A custom socket, and the `nc` fallback · build the arguments · `docker --host unix://… system dial-stdio`, and `nc -U <socket>` | P0 | `case_ssh_02_custom_socket_and_netcat_fallback` |
| CASE-SSH-03 | `host`, `user@host:22`, `ssh://u@h:2200/run/docker.sock`, `[::1]:2222`, `::1` · parse · destination, port and socket | P0 | `case_ssh_03_endpoints_parse` |
| CASE-SSH-04 | `-oProxyCommand=x`, `a b`, empty, `host:0`, `host:99999` · parse · `invalid-input` | P0 | `case_ssh_04_bad_endpoints_are_refused` |
| CASE-SSH-05 | A control dir too deep for a unix socket, and none · build the arguments · no ControlMaster options | P1 | `case_ssh_05_deep_control_dir_turns_multiplexing_off` |
| CASE-SSH-06 | Every argument list built · look · BatchMode is on and `StrictHostKeyChecking` never appears | P0 | `case_ssh_06_never_accepts_a_host_key_for_the_person` |
| CASE-SSH-07 | A destination and a port · terminal command · `ssh -p 2222 user@host` | P0 | `case_ssh_07_terminal_command_for_the_host_key` |
| CASE-SSH-08 | The golden texts recorded from real ssh · classify · host-key-unknown, auth-failed (the "Permanently added" warning ignored), host-unreachable (refused, cannot resolve), timeout, docker-missing | P0 | `case_ssh_08_real_ssh_errors_map_to_codes` |
| CASE-SSH-09 | The hand-written golden texts · classify · changed key is host-key-unknown, bash and sh docker-missing, Docker socket permission is permission-denied (not auth-failed), daemon down is docker-unreachable, closed by host is host-unreachable | P0 | `case_ssh_09_other_errors_map_to_codes` |
| CASE-SSH-10 | A fake ssh that pipes to a scripted engine · Containers list · the golden containers, the request is sent over the process | P0 | `case_ssh_10_containers_list_through_fake_ssh` |
| CASE-SSH-11 | A fake ssh that pipes to fake-dockerd busy-20 · Containers list · 20 containers incl. the three Compose projects | P0 | `case_ssh_11_busy_20_through_fake_ssh` |
| CASE-SSH-12 | A fake ssh that fails like an unknown host key · Containers list · `host-key-unknown`, the recovery names `ssh user@host`, the fake saw no `StrictHostKeyChecking` | P0 | `case_ssh_12_unknown_host_key_is_a_plain_error` |
| CASE-SSH-13 | A fake ssh that fails with each golden text · Containers list · the code of that text | P0 | `case_ssh_13_each_failure_maps_through_the_client` |
| CASE-SSH-14 | No `ssh` program · connect · `command-failed` saying ssh is not installed | P0 | `case_ssh_14_missing_ssh_is_plain` |
| CASE-SSH-15 | A pending receive · close from another task · the receive ends with `None` and the process is gone | P0 | `case_ssh_15_close_ends_a_pending_receive` |
| CASE-SSH-16 | A control dir that does not exist · connect · it is created private (0700) and passed to ssh | P1 | `case_ssh_16_control_dir_is_created_private` |
| CASE-SSH-17 | A remote that ends cleanly · receive · end of stream, not an error | P1 | `case_ssh_17_clean_exit_is_end_of_stream` |
| CASE-SSH-18 | A program just written while another thread forks · start it · the start is tried again on "Text file busy"; a missing program still fails at once | P1 | `case_ssh_18_start_retries_text_file_busy` |

## Spike S1: the cost of a new channel, with and without ControlMaster

Measured 2026-12-10 on the build Mac (macOS, OpenSSH, Apple silicon) against a throwaway `sshd` on 127.0.0.1 whose forced command answers one HTTP
request (own keys, nothing of `~/.ssh`): 30 sequential `ssh … docker system dial-stdio` runs each way.

| mode | per channel (loopback) |
|---|---|
| no ControlMaster (a new TCP connection, key exchange and login each time) | about 93 to 101 ms |
| ControlMaster, master already up | about 16 ms |

On loopback that is CPU only (key exchange and signature). Over a network the new connection also pays about 5 round trips (TCP, version
and key exchange, login, channel) where the multiplexed one pays 1 (the channel on the existing connection). A LAN host and a far host were
**not** measured; the figure to expect is the round trip time times 4 more per channel without ControlMaster. A Containers poll opens
a few channels (version probe, list), so ControlMaster is what keeps a remote poll under a round trip or two.
