# Spec: install, upgrade and remove the agent; agent-backed targets (AGT-005, AGT-006)

Part of the agent (`docs/spec-agent.md` has the protocol). Cases: `docs/test-cases-agent-install.md`, ids `agentinstall-S01` to `agentinstall-S08`.
Code: `crates/desk_core/src/agent`. Decision D-047: no root, no open port, no service.

## Where things go on the host

```
~/.local/share/colima-desk/deskd-<version>     the binary (mode 755), one per installed version, normally one
~/.local/bin/deskd                             a symbolic link to the binary above: what `ssh host ~/.local/bin/deskd serve --stdio` runs
```

Nothing else, and never `sudo`. The app reads and writes only through `ssh`; the host's `~/.local` is the only place touched.

## The install, step by step

1. **Detect** the system: `uname -sm` gives `Linux x86_64`, `Linux aarch64`, `Darwin arm64` and so on. A system that is not Linux or macOS on x86_64
   or arm64 is refused: "Colima Desk has no agent for <system> yet".
2. **Choose** the binary: the app carries one `deskd` per system (static musl for Linux) and a `SHA256SUMS` list. A system without a binary, a file
   missing from the list, or a file that does not match its listed checksum is refused before anything is sent.
3. **Check the host** with one small script: the folder can be made; free space is at least the binary's size plus 8 MiB; a program can run from there
   (a tiny script is written, run and removed, which a `noexec` mount refuses).
4. **Copy** the binary to `.deskd-<version>.part` in the folder (over the ssh session, `cat > file`).
5. **Verify**: the host computes SHA-256 (`sha256sum`, else `shasum -a 256`) and it must equal the listed one; else the part file is removed.
6. **Finish**: mode 755, rename to `deskd-<version>` (atomic), move the link, run `deskd-<version> --version` (`deskd <version> protocol <n>`), then
   delete the other `deskd-*` files. A binary that does not run on this host is removed and refused.

**Upgrade** is the same install, chosen when the version on the host differs from the app's (an older agent is replaced; a newer one is replaced too:
the app and the agent are released together). The same version with a good link is "up to date" and nothing is copied. A session that is open keeps
running its old file (a different name, and unlinking an open file is fine); the next session starts the new one.

**Remove** deletes `deskd-*`, any part file, the link when it points into `colima-desk/`, and the folder when empty. Removing what is not there is fine.

## Words of the errors

| What happened | Message | Hint |
|---|---|---|
| unknown system | Colima Desk has no agent for `<system>` yet | Use the host without the agent; every page still works |
| no room | `<host>` has no room for the agent: it needs `<n>` MB and `<m>` MB are free | Free some space in the home folder of the user on the host, then try again |
| noexec | Programs cannot run from the home folder of `<host>` | The folder is mounted without permission to run programs. Ask the host's administrator, or use the host without the agent |
| damaged | The agent arrived damaged on `<host>` | Try again; if it happens twice, check the connection |
| does not run | The agent does not run on `<host>`: `<first line of what it said>` | Use the host without the agent |
| no sha256 tool | `<host>` cannot check the agent (no sha256sum or shasum) | Install coreutils on the host or use it without the agent |
| ssh errors | the plain errors of `ssh` (unknown host key, refused login, unreachable) | as in the SSH transport |

## Agent-backed targets

A host that has the agent can be attached to a target (`AgentTargets::attach(target, dialer)`). The live clients are then wrapped
(`AgentTargets::wrap(DeskClients)`): for such a target the Containers, Images, Volumes, Networks, Kube, Logs, Exec and Archive clients ask the agent;
anything else goes to the client underneath (the dial-stdio one), as does every call the protocol has no method for (actions, pulls, stats, machine
life cycle).

* **One request per poll**: the lists of one host come from one `snapshot`, kept for 1.5 s, so containers, images, volumes and networks asked one after the
  other cost one request. Any action through the wrapper drops it.
* **One session per host**, dialed on the first call (`ssh host ~/.local/bin/deskd serve --stdio`, then `hello`), kept, and dialed again after it
  breaks.
* **Prefer the agent, fall back**: a host with no agent (the command is not found), an agent that speaks another protocol, a session that cannot start or
  that breaks mid-call all end in the fallback. A host without the agent is not asked again for 60 s (or until `AgentTargets::retry`). An error that the agent
  *answers* (no such container, Docker not running on the host) is the answer and never falls back.

```gherkin
Feature: install the agent and use it

  Scenario: agentinstall-S01 Install on a fresh host
    Given an SSH host with no agent
    When the person presses Install Agent
    Then the binary for the host's system is copied, its checksum is checked, the link is made and the version shows

  Scenario: agentinstall-S02 Upgrade
    Given a host with an older agent
    When the app has a newer one
    Then the status says an upgrade is due, and Install replaces it

  Scenario: agentinstall-S03 Remove
    Given a host with the agent
    When the person removes it
    Then the files, the link and the folder are gone

  Scenario: agentinstall-S04 Plain errors
    When there is no space, the home is noexec, the system is unknown or the file is damaged
    Then the message says what happened and the hint says what to do, with no code in it

  Scenario: agentinstall-S05 One request per poll
    Given a host with the agent
    When containers, images, volumes and networks are listed one after the other
    Then the agent got one snapshot request

  Scenario: agentinstall-S06 One host with the agent and one without
    When both are open
    Then both work; the one without the agent works through dial-stdio

  Scenario: agentinstall-S07 The link breaks
    When the session to the agent ends in the middle of a call
    Then the call is answered by the fallback and the next call dials a new session

  Scenario: agentinstall-S08 The agent's own answers are kept
    When the agent says there is no such container
    Then that is the answer; the fallback is not asked
```

## After an install, an upgrade or a remove

The installer does not touch the sessions. The caller (the host's page) calls `AgentTargets::retry(target)` after a successful install or upgrade
(the old session is dropped, the cooldown ends, the next call starts the new agent) and after a remove (the next call finds no agent and the host is served
by dial-stdio). Pass a `control_dir` in the `SshOptions` so the several short commands of an install share one login.
