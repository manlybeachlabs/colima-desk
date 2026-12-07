# cdesk: the internal command line

**Internal, for development and tests only. `cdesk` is not shipped in Colima Desk.app and is not a user feature.**
`Scripts/build-app.sh` fails if it ever lands in `Contents/MacOS`.

`cdesk` runs the app's own backend (`DeskBackend` over `DeskEngine`) without a window. It is the backend's test surface: the end-to-end
flows in `Scripts/e2e/flows` drive it on the fakes (`Scripts/gate.sh --cli`), and the engine specs (`docs/spec-*-engine.md`) describe
their scenarios through its commands.

```bash
swift build --scratch-path .build
```

```bash
source Scripts/fake/env.sh m1 busy-20
```

```bash
.build/debug/cdesk machines list
```

Run it inside a private fake env (`Scripts/fake/env.sh`, above) or a private real env (`Scripts/real/env.sh`, [the runbook](m4r-runbook.md)),
never against your own Colima home. `Scripts/e2e/cli-flow.sh <flow>` runs one step file; the step format is at the top of
`Scripts/e2e/cli_flow.py`.

| Area | Subcommands |
|---|---|
| `cdesk machines` | `list`, `status`, `start`, `stop`, `restart`, `create`, `edit`, `delete`, `usage`, `ssh` |
| `cdesk containers` | `ls` (also `list`, `ps`), `inspect`, `start`, `stop`, `restart`, `kill`, `pause`, `unpause`, `rm`, `logs` (`--follow`, `--tail`, `--timestamps`), `exec` |
| `cdesk images` | `ls`, `pull`, `rm`, `prune`, `search`, `tags` (Docker Hub) |
| `cdesk volumes` | `ls`, `create`, `rm`, `prune` |
| `cdesk networks` | `ls`, `inspect`, `create`, `rm`, `prune` |
| `cdesk stats`, `cdesk files` | resource samples of containers and machines; `files ls` and `files cat` inside a container |
| `cdesk kube` | `pods`, `services`, `namespaces`, `logs` (`--follow`, `--previous`), `delete`, `forward` |
| `cdesk context` | `show`, `use` (the same switch as the app's "Use for docker commands") |

`--json` prints JSON a script can read (the flows compare it); `cdesk <area> --help` lists every option. Destructive commands ask first, and
`--force` skips the question.

`cdesk --version` says "dev": it has no app bundle of its own (case CASE-CDESK-01, [test-cases-cdesk.md](test-cases-cdesk.md)).
