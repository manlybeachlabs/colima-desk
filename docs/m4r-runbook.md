# Running phase M4r (every flow on the real Colima, docker and kubectl)

M4r checks that the fakes tell the truth. It runs the same flows as the fake runs, but against the real tools, in a private home, on a Mac where
the owner's own `default` Colima profile may exist. That profile, `~/.docker` and `~/.kube/config` must stay as they are.

## What the runner does

- `Scripts/real/env.sh <id> [scenario]` makes `/tmp/dk-real-<id>/` with its own `COLIMA_HOME`, `LIMA_HOME`, `DOCKER_CONFIG` (no credential helper),
  `KUBECONFIG`, and the profile `cdesk-m4r-<id>`. Ids are short (at most 10 of `a-z0-9`) because unix socket paths are limited in length.
  It refuses, with a `REFUSED:` line, when the home is not under `/tmp/dk-real-`, the profile is `default` or already exists in `~/.colima`,
  `DOCKER_CONFIG` would be the owner's `~/.docker`, or a binary (`colima`, `limactl`, `docker`; `kubectl` for the cluster scenario) is missing.
- `Scripts/real/start.sh <id> [scenario]` starts the machine: always `--activate=false`, 2 CPU, 2 GiB memory, 10 GiB disk, `--runtime docker` (`--kubernetes` only for `k8s-on`).
- `Scripts/real/seed.sh <id> <scenario>` builds the world of `busy-20`, `compose-3`, `k8s-on`, `empty`, `all-stopped` with real commands. The comment at the top of the file lists what the fakes have and the real machine cannot (`no-colima`, `error`, injected failures and timings): those flows are SKIP on `--real`.
- `Scripts/real/down.sh <id>` stops and deletes only that profile, checks no process of the private home is left, compares the owner's docker `currentContext` and `~/.kube/config` mtime with what `env.sh` recorded, and removes the home. It is idempotent.

The proof that none of this touches anything else without running a real tool: `python3 -I Scripts/real/tests/test_real.py` (also run by `Scripts/gate.sh --checks`).

## Order

1. Check by hand that nothing of a previous run is left: `ls -d /tmp/dk-real-*` (should say no such file) and `pgrep -fl /tmp/dk-real-` (nothing).
2. One scenario first, one flow: `Scripts/build-app.sh --debug`, then `Scripts/ui/live-all.sh --real --only containers-list` (or a `cdesk` flow: `Scripts/e2e/cli-flow.sh <flow> --real`). Read the seed log `tmp/ui/live-all-seed-m4r1.log` and the flow log `tmp/ui/live-all-<flow>.log`.
3. Then all: `Scripts/gate.sh --real` (the same as `Scripts/ui/live-all.sh --real`; it is never part of `--checks` or a plain gate run). It ends with a line per flow (PASS, FAIL, SKIP) and `LIVE OK` or `LIVE FAILED`.
4. After the run: `Scripts/real/down.sh m4r1`, `m4r2`, ... is already done by the runner; check again with step 1 and check the owner's `colima list` shows only the owner's own profiles (this is the one place a real `colima` may be run by a person, read-only).

## How long

The first start of a machine downloads the VM image (a few hundred MB) and starts the VM: about 1 to 3 minutes on a good line. `k8s-on` also downloads the Kubernetes images: 3 to 8 minutes. Image pulls for `busy-20` are 12 small images: 1 to 2 minutes. Later runs reuse Lima's download cache (it lives in the owner's cache folder, not in the private home). Budget about 5 minutes per scenario group on a first run; run one group per command so no command passes 9 minutes.

## Reading a difference

- The fake says X, the real tool says Y, and Y is right (what Colima, docker and kubectl really do): the fake is wrong. Fix the fake and add a test that fails without the fix (a case in the fake's tests with the real output copied in).
- The fake and the real tool agree and the app is wrong: the adapter is wrong. Fix the adapter and add a test with the real output as the fixture.
- The difference comes from something the real machine cannot do (seed.sh header: exact counts, noisy stats, the profile name, timings): not a bug. Make the flow tolerant (at least N, a number is shown) and say so in the flow file.
- A flow that passes on the fake and fails on the real machine only because the world is not the same: fix `seed.sh` first, then re-run.

## If a run is killed

Nothing runs in the background, but a VM can survive a killed script. Per id that is left (`ls -d /tmp/dk-real-*`): `Scripts/real/down.sh <id>` (it reads the private home, stops and deletes only `cdesk-m4r-<id>`). If the home is gone but a VM remains, look at `pgrep -fl cdesk-m4r-` and stop it with `COLIMA_HOME=<a private folder> colima delete --profile cdesk-m4r-<id> --force` only after reading the name: never `default`, never a profile you did not create. Last, check `~/.docker/config.json` (`currentContext`) and the mtime of `~/.kube/config` against what you expect.

## What the real runs taught the runner (phase M4r)

- One VM per scenario: `live-all.sh --real` seeds the scenario's machine once (ids `m4rbusy`, `m4rcomp`, `m4rk8s`, `m4rempty`, `m4rstop`) and resets its world between flows
  with `seed.sh <id> <scenario> --reset`. `LIVE_REAL_KEEP=1` leaves it up at the end, so several short commands (`--scenario <s> --only <prefixes>`) share it;
  `Scripts/real/down.sh <id>` after the last one, and `Scripts/real/down.sh --cache` removes the shared VM image cache (`/tmp/dk-real-cache`).
- The seed builds the fake's world by name (shop, blog, metrics, the loose containers, the volumes, `shop_default`, the k8s-on workloads) from one pulled image,
  `alpine:3.20`: the other image names are local commits.
- Flows: on the real tools (`DESK_REAL_HOME` set) the ids of the machine `default` name the private profile, a machine a flow creates is `<profile>-<n>`
  (inside the private home: `down.sh` and `--reset` remove it), a step with `real: skip` is left out (the second machine `work`, a fixed pod name, an injected failure),
  `real: false` + `real_note` skips a whole flow, and in cdesk flows `real_<key>` replaces `<key>`. The element wait is 150 s.
- `cdesk` flows: `Scripts/e2e/cli_flow.py <flow> --real --real-id <id>` runs on the kept machine of the scenario.
- The app and cdesk get no `DOCKER_HOST` (seed.sh sets it for its own docker calls): a person normally has none, and it overrides every Docker context.
