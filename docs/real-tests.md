# Real tests

Tests that use a real engine or a real host, never the owner's own. Each kind has a script that makes a private, throwaway thing and removes it.

| kind | what is real | script | where it runs | read |
|---|---|---|---|---|
| Colima machines | a private Colima profile in a temp home | `Scripts/real/start.sh`, `down.sh`, `seed.sh` | the Mac build host | `docs/m4r-runbook.md` |
| Docker over SSH | an `sshd` with a Docker engine of its own, in a container | `Scripts/real/ssh-lab.sh` | the Linux test host (qnix1), phase M | this page |

Tests that need no real host use the fakes: for SSH that is `tools/fake-ssh/fake-ssh` (below), for Docker the Swift package's `fake-dockerd`.

## The SSH lab

A throwaway SSH host for the remote tests: one container, an `sshd` on `127.0.0.1:2299`, and a Docker engine inside it that is separate from the
machine's own. It needs `docker`, `ssh` and `ssh-keygen` on the host, and permission to run a privileged container (the engine inside needs it).
It refuses to run on macOS (the Docker there is usually the owner's) unless `SSH_LAB_FORCE=1`.

```sh
Scripts/real/ssh-lab.sh --dry-run up   # print every step and the docker commands, change nothing (no docker needed)
Scripts/real/ssh-lab.sh up             # build the image, start the container, wait until Docker answers over ssh
Scripts/real/ssh-lab.sh status         # is it running, and do the three aliases behave
eval "$(Scripts/real/ssh-lab.sh env)"  # DESK_SSH_LAB_PROGRAM, DESK_SSH_LAB_CONFIG and the three alias names
Scripts/real/ssh-lab.sh down           # remove the container, the image and the state directory
```

What `up` makes, all under `$SSH_LAB_DIR` (default `/tmp/dk-sshlab-<uid>`, mode 0700; it must be under `/tmp`, `/var/tmp` or `$TMPDIR`
and never inside a `.ssh` folder):

* `id_ed25519` (accepted by the host) and `id_unauthorized` (not accepted), both without passphrase, made for this run;
* `known_hosts` with the container's own host key, and an empty `known_hosts_empty`;
* `ssh_config` with three aliases, and `bin/ssh`, a wrapper that runs the real `ssh -F <ssh_config>`. The app is told to use that program
  (`SshTransport::with_program`, or `DESK_SSH_LAB_PROGRAM` in the test harness), so no key, config or `known_hosts` of the owner is read.

| alias | known_hosts | key | what ssh says | the app's error |
|---|---|---|---|---|
| `desk-lab` | has the host key | accepted | nothing; `docker system dial-stdio` works | none |
| `desk-lab-unknown-key` | empty | accepted | `Host key verification failed.` | `host-key-unknown` |
| `desk-lab-auth-fails` | has the host key | not accepted | `Permission denied (publickey).` | `auth-failed` |

The same three outcomes are what `fake-ssh` produces without a network, so a flow can be run on the fake first and on the lab after.

Variables: `SSH_LAB_DIR`, `SSH_LAB_PORT` (1024-65535, default 2299), `SSH_LAB_NAME` (container name, default `dk-sshlab`), `SSH_LAB_FORCE=1`.
`down` removes the state directory only when it holds the marker file `.ssh-lab` that `up` wrote.

Checks that run anywhere: `bash -n`, `shellcheck -x Scripts/real/ssh-lab.sh`, and `--dry-run` (case CASE-SSHLAB-06 in
`docs/test-cases-sshlab.md`). Starting the container for real is phase M on qnix1 and is **not** run on the Mac builders.

Not in the lab yet: a Kubernetes cluster (a `kind` cluster in the same container), and a second host for jump-host tests.

## fake-ssh

`tools/fake-ssh/fake-ssh` stands in for `ssh` when a test gives the transport a program path (`SshTransport::with_program`). It opens no
connection and reads nothing of `~/.ssh`. It always refuses `-o StrictHostKeyChecking=no|off|accept-new` (exit 2): the app must never accept
a host key for the person.

| `FAKE_SSH_MODE` | what it does |
|---|---|
| `ok` (default) | runs the engine and pipes stdin and stdout to it: `FAKE_SSH_ENGINE` (a shell command, for example `fake-dockerd` in stdio mode) or `FAKE_SSH_SOCKET` (a running fake engine's unix socket, via `nc -U`) |
| `host-key-unknown` | prints `Host key verification failed.` and exits 255 |
| `auth-failed` | prints `Permission denied (publickey).` (with the "Permanently added" warning, as real ssh does) and exits 255 |
| any file name in `fixtures/golden/ssh/` | prints that text and exits with its recorded code (`changed-key`, `refused`, `resolve`, `timeout`, `docker-missing-bash`, `docker-daemon-down`, ...) |

`FAKE_SSH_LOG=<file>` records the arguments, one per line. An unknown mode exits 2 with a plain line.

Use it from a Rust test through a small wrapper script that sets the variables (the test never changes its own environment), as in
`crates/desk_core/tests/fake_ssh_tool.rs`; or from a shell:

```sh
FAKE_SSH_MODE=auth-failed tools/fake-ssh/fake-ssh dev@box docker system dial-stdio; echo $?   # 255
tools/fake-ssh/test.sh                                                                           # the three cases, no cargo
cargo test -p desk_core --test fake_ssh_tool                                                    # the three cases through the SSH transport
```
