#!/usr/bin/env python3
"""Run a `cdesk` step file against private homes and compare the output with the expectations.

  Scripts/e2e/cli-flow.sh <flow>            # Scripts/e2e/flows/<flow>.yaml|json

Step file (the small YAML subset of Scripts/e2e/flowfile.py, or JSON):

    name: help
    without: [kubectl]                          # optional: remove these fake tools from PATH (a Mac without them)
    scenario: busy-20                           # fake world: Scripts/fake/env.sh <flow>-<hex> <scenario>; none (or absent): no fakes
    steps:
      - run: [machines, list, --json]
        env: {FAKE_COLIMA_FAIL: "start:disk is full"}   # optional: extra environment for this step only
        expect_exit: 0                          # default 0
        expect_stdout_contains: default
        expect_stderr_contains: text
        expect_stdout_count: {"text": 1}        # the text shows exactly this many times
        expect_file_lacks: {"$DOCKER_CONFIG/config.json": colima-x}   # files; also expect_file_contains
        expect_json: {"[0].name": default, "[0].status": running}   # paths: a.b[0].c ; "" is the whole document

With a scenario the runner starts the fakes itself through `Scripts/fake/env.sh <flow>-<hex> <scenario>` (private COLIMA_HOME, DOCKER_CONFIG,
KUBECONFIG, COLIMA_PATH, DESK_FAKE_DOCKER_SOCKET under /tmp/dk-<id>; HOME is that folder too) and stops them with `Scripts/fake/down.sh` at the
end, also on failure. Without one the run gets bare private homes under /tmp/dk-<id> and COLIMA_PATH set to the fake-colima executable when
it is built. Never the real colima, docker or kubectl: PATH is cut to the system dirs (plus the fakes' bin folder).
Exit 0 all steps passed, 1 a step failed, 3 the cdesk binary is missing. JSON log: tmp/e2e/<stamp>-<flow>.json.
"""
import argparse
import json
import os
import pathlib
import re
import secrets
import shutil
import subprocess
import sys
import time

REPO = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "Scripts" / "e2e"))
import flowfile  # noqa: E402

TARGET_DEBUG = pathlib.Path(os.environ.get("CARGO_TARGET_DIR") or REPO / "target") / "debug"   # cargo build -p cdesk -p desk_fakes


def lookup(document, path):
    """`a.b[0].c` -> the value; raises KeyError/IndexError when absent."""
    current = document
    for name, index in re.findall(r"([^.\[\]]+)|\[(-?\d+)\]", path):
        current = current[int(index)] if index != "" else current[name]
    return current


def check_step(step, code, out, err):
    problems = []
    want = step.get("expect_exit", 0)
    if code != want:
        problems.append(f"exit {code}, expected {want}")
    for key, text in (("expect_stdout_contains", out), ("expect_stderr_contains", err)):
        for needle in ([step[key]] if isinstance(step.get(key), str) else step.get(key, [])):
            if str(needle) not in text:
                problems.append(f"{key.split('_')[1]} lacks {needle!r}")
    for needle, count in (step.get("expect_stdout_count") or {}).items():
        if out.count(str(needle)) != count:
            problems.append(f"stdout has {out.count(str(needle))} of {needle!r}, expected {count}")
    if "expect_json" in step:
        try:
            document = json.loads(out)
        except json.JSONDecodeError as error:
            problems.append(f"stdout is not JSON ({error})")
            document = None
        if document is not None:
            for path, expected in step["expect_json"].items():
                try:
                    actual = lookup(document, path) if path else document
                except (KeyError, IndexError, TypeError):
                    problems.append(f"json path {path!r} is missing")
                    continue
                if actual != expected:
                    problems.append(f"json {path!r} is {actual!r}, expected {expected!r}")
    return problems


def check_files(step, env):
    """`expect_file_contains` / `expect_file_lacks`: {"$DOCKER_CONFIG/config.json": text}; $NAME is read from the step's environment."""
    problems = []
    for key, want in (("expect_file_contains", True), ("expect_file_lacks", False)):
        for raw, needle in step.get(key, {}).items():
            path = re.sub(r"\$(\w+)", lambda m: env.get(m.group(1), ""), raw)
            try:
                text = pathlib.Path(path).read_text()
            except OSError:
                text = ""
            if (str(needle) in text) != want:
                problems.append(f"file {raw} {'lacks' if want else 'has'} {needle!r}")
    return problems


SYSTEM_PATH = "/usr/bin:/bin:/usr/sbin:/sbin"


def bare_env(root, colima):
    env = {"PATH": SYSTEM_PATH, "HOME": str(root), "COLIMA_HOME": str(root / "c"), "DOCKER_CONFIG": str(root / "d"),
           "KUBECONFIG": str(root / "k"), "TMPDIR": str(root), "DESK_NO_DEFAULT_COLIMA": "1"}
    if colima:
        env["COLIMA_PATH"] = str(colima)
    return env


def fake_env(fake_id, scenario):
    """Starts the private fake world (`Scripts/fake/env.sh`) and returns its environment; raises RuntimeError when it fails."""
    root = pathlib.Path(f"/tmp/dk-{fake_id}")
    script = 'eval "$(bash "$0" "$1" "$2")" && env -0'
    done = subprocess.run(["bash", "-c", script, str(REPO / "Scripts/fake/env.sh"), fake_id, scenario], capture_output=True, text=True,
                          env={"PATH": SYSTEM_PATH + ":" + os.path.expanduser("~/.cargo/bin"), "HOME": str(root),
                               **{k: os.environ[k] for k in ("FAKE_TOOLS", "FAKE_BIN_DIR", "CARGO_TARGET_DIR") if k in os.environ}},
                          cwd=REPO, timeout=540)
    if done.returncode != 0:
        raise RuntimeError(f"Scripts/fake/env.sh {fake_id} {scenario} failed: {done.stderr.strip()[-400:]}")
    env = dict(item.split("=", 1) for item in done.stdout.split("\0") if "=" in item)
    for name in ("PWD", "OLDPWD", "SHLVL", "_"):
        env.pop(name, None)
    env.update({"HOME": str(root), "TMPDIR": str(root)})
    return root, env


def real_env(real_id, scenario, reset=False):
    """Phase M4r: seeds the private REAL machine (`Scripts/real/seed.sh`, `--reset` to reuse a machine that runs) and returns its environment;
    raises RuntimeError when it fails."""
    root = pathlib.Path(f"/tmp/dk-real-{real_id}")
    seed = subprocess.run(["bash", str(REPO / "Scripts/real/seed.sh"), real_id, scenario, *(["--reset"] if reset else [])], capture_output=True, text=True,
                          cwd=REPO, timeout=1800)
    if seed.returncode == 3:
        raise LookupError(seed.stdout.strip())
    if seed.returncode != 0:
        raise RuntimeError(f"Scripts/real/seed.sh {real_id} {scenario} failed: {(seed.stderr or seed.stdout).strip()[-400:]}")
    script = 'eval "$(bash "$0" "$1" "$2")" && env -0'
    done = subprocess.run(["bash", "-c", script, str(REPO / "Scripts/real/env.sh"), real_id, scenario], capture_output=True, text=True,
                          env={"PATH": SYSTEM_PATH + ":/opt/homebrew/bin", "HOME": os.environ.get("HOME", "")}, cwd=REPO, timeout=60)
    if done.returncode != 0:
        raise RuntimeError(f"Scripts/real/env.sh {real_id} {scenario} failed: {done.stderr.strip()[-400:]}")
    env = dict(item.split("=", 1) for item in done.stdout.split("\0") if "=" in item)
    for name in ("_", "SHLVL", "PWD", "OLDPWD"):
        env.pop(name, None)
    env.update({"TMPDIR": str(root)})   # HOME comes from env.sh: <home>/home, never the owner's
    return root, env


def real_down(real_id):
    done = subprocess.run(["bash", str(REPO / "Scripts/real/down.sh"), real_id], capture_output=True, text=True, timeout=600)
    if done.returncode != 0:
        print(f"real down {real_id}: {(done.stderr or done.stdout).strip()}")


def fake_down(fake_id):
    subprocess.run(["bash", str(REPO / "Scripts/fake/down.sh"), fake_id], capture_output=True, text=True, timeout=60)


def real_steps(flow, profile):
    """A cdesk flow of the fake's world on the real tools (phase M4r, one VM: the private profile):
    - left out: steps marked `real: skip`, steps naming the second machine `work` (one VM at a time), steps with a FAKE_* env (an injected failure);
    - `real_<key>` replaces `<key>` (a check only the fake's exact world can meet);
    - the machine `default` in a machine position (`machines <verb> default`, `-m default`, `context use default`) is the profile, also in the
      expected machine names (`data[0].name`) and the expected `colima` context of `default` (`colima-<profile>`); Docker's own context `default` stays;
    - a machine the flow creates (`machines create <name>` that is expected to succeed) is `<profile>-<n>`: inside the private home, so
      Scripts/real/down.sh and seed.sh --reset remove it."""
    import re as _re
    created = {}
    for step in flow["steps"]:
        args = [str(a) for a in step["run"]] if isinstance(step["run"], list) else str(step["run"]).split()
        if args[:1] == ["--json"]:
            args = args[1:]
        if args[:2] == ["machines", "create"] and len(args) > 2 and int(step.get("expect_exit", 0) or 0) == 0 and not step.get("env"):
            created.setdefault(args[2], f"{profile}-{len(created) + 2}")

    def rename(text):
        for name, real in created.items():
            text = _re.sub(rf"(?<![A-Za-z0-9-]){_re.escape(name)}(?![A-Za-z0-9-])", real, text)
        return text

    out = []
    for step in flow["steps"]:
        if str(step.get("real", "")).lower() == "skip":
            continue
        if any(str(k).startswith("FAKE_") for k in (step.get("env") or {})):
            continue
        step = {k: v for k, v in step.items() if k != "real"}
        for key in [k for k in step if k.startswith("real_")]:
            step[key[len("real_"):]] = step.pop(key)
        arguments = [str(a) for a in step["run"]] if isinstance(step["run"], list) else str(step["run"]).split()
        if "work" in arguments:
            continue
        mapped = list(arguments)
        context_default = False
        for i, arg in enumerate(arguments):
            if arg != "default" or i == 0:
                continue
            if arguments[i - 1] in ("-m", "--machine") or (i >= 2 and arguments[i - 2] == "machines"):
                mapped[i] = profile
            elif i >= 2 and arguments[i - 2:i] == ["context", "use"]:
                mapped[i] = profile
                context_default = True
        step["run"] = [rename(a) for a in mapped]
        if isinstance(step.get("expect_json"), dict):
            expected = {}
            for key, value in step["expect_json"].items():
                if value == "default" and _re.fullmatch(r"data(\[\d+\])?\.name|data\.machine\.name", str(key)):
                    value = profile
                if context_default and value == "colima":
                    value = f"colima-{profile}"
                if isinstance(value, str):
                    value = rename(value.replace("$DESK_REAL_PROFILE", profile))
                expected[key] = value
            step["expect_json"] = expected
        if step.get("expect_stdout_contains") is not None:
            items = step["expect_stdout_contains"] if isinstance(step["expect_stdout_contains"], list) else [step["expect_stdout_contains"]]
            if arguments[:1] == ["machines"] or arguments[1:2] == ["machines"]:
                items = [profile if item == "default" else item for item in items]
            step["expect_stdout_contains"] = [rename(str(item)) for item in items]
        for key in ("expect_file_lacks", "expect_file_contains"):
            if isinstance(step.get(key), dict):
                step[key] = {rename(k): v for k, v in step[key].items()}
        out.append(step)
    return out


def run(flow, cdesk, env, root, log=print):
    results = []
    steps = real_steps(flow, env["DESK_REAL_PROFILE"]) if env.get("DESK_REAL_HOME", "").startswith("/tmp/dk-real-") else flow["steps"]
    for index, step in enumerate(steps):
        arguments = [str(a) for a in step["run"]] if isinstance(step["run"], list) else str(step["run"]).split()
        try:
            done = subprocess.run([str(cdesk), *arguments], env={**env, **{str(k): str(v) for k, v in (step.get('env') or {}).items()}}, capture_output=True, text=True, timeout=step.get("timeout", 60), cwd=root)
            code, out, err = done.returncode, done.stdout, done.stderr
        except subprocess.TimeoutExpired:
            code, out, err = -1, "", "timeout"
        problems = check_step(step, code, out, err) + check_files(step, env)
        results.append({"flow": flow["name"], "index": index, "run": arguments, "exit": code, "ok": not problems, "problems": problems, "stdout": out[-2000:]})
        log(f"{'ok  ' if not problems else 'FAIL'} {flow['name']} #{index} cdesk {' '.join(arguments)}" + ("" if not problems else "  -> " + "; ".join(problems)))
        if problems:
            break
    return results


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("flow")
    parser.add_argument("--cdesk", default=str(TARGET_DEBUG / "cdesk"))
    parser.add_argument("--fake-colima", default=os.environ.get("FAKE_COLIMA_BIN") or str(pathlib.Path(os.environ.get("FAKE_BIN_DIR") or TARGET_DEBUG) / "fake-colima"))
    parser.add_argument("--flows", default=str(REPO / "Scripts/e2e/flows"))
    parser.add_argument("--real", action="store_true", help="phase M4r: the real colima, docker and kubectl in a private home (Scripts/real); default: the fakes")
    parser.add_argument("--real-id", help="with --real: reuse the private machine /tmp/dk-real-<id> of the flow's scenario (live-all.sh --real keeps "
                        "m4rbusy, m4rk8s with LIVE_REAL_KEEP=1): its world is reset first and it stays up after (one VM at a time)")
    parser.add_argument("--log-dir", default=str(REPO / "tmp/e2e"))
    args = parser.parse_args(argv)
    candidates = [pathlib.Path(args.flows) / f"{args.flow}{suffix}" for suffix in (".yaml", ".yml", ".json")]
    path = next((c for c in candidates if c.exists()), None)
    if path is None:
        print(f"FAIL: no flow {args.flow!r} in {args.flows}")
        return 1
    if not pathlib.Path(args.cdesk).exists():
        print(f"FAIL: {args.cdesk} does not exist (cargo build -p cdesk)")
        return 3
    flow = flowfile.load_flow(path)
    scenario = str(flow.get("scenario") or "none")
    fake_id = f"{re.sub(r'[^A-Za-z0-9._-]', '-', str(flow['name']))[:24]}-{secrets.token_hex(3)}"
    if args.real and str(flow.get("real", "")).lower() == "false":
        print(f"SKIP e2e {flow['name']} (real): {flow.get('real_note') or 'real: false'}")
        return 0
    if args.real and scenario != "none":
        real_id = args.real_id or "c" + secrets.token_hex(3)
        if args.real_id and not re.fullmatch(r"[a-z0-9]{1,10}", args.real_id):
            print("FAIL: --real-id is 1 to 10 of a-z0-9")
            return 2
        try:
            root, env = real_env(real_id, scenario, reset=bool(args.real_id) and pathlib.Path(f"/tmp/dk-real-{real_id}").is_dir())
            print(f"real: scenario {scenario} in {root}")
            results = run(flow, args.cdesk, env, root)
        except LookupError as error:
            print(f"SKIP e2e {flow['name']} (real): {error}")
            return 0
        except (RuntimeError, subprocess.TimeoutExpired) as error:
            print(f"FAIL: e2e {flow['name']}: {error}")
            results = []
        finally:
            if not args.real_id:
                real_down(real_id)
    elif scenario == "none":
        root = pathlib.Path(f"/tmp/dk-{fake_id}")
        root.mkdir(mode=0o700)
        try:
            colima = args.fake_colima if pathlib.Path(args.fake_colima).exists() else None
            results = run(flow, args.cdesk, bare_env(root, colima), root)
        finally:
            shutil.rmtree(root, ignore_errors=True)   # only the private /tmp/dk-<id> this run made
    else:
        try:
            root, env = fake_env(fake_id, scenario)
            print(f"fakes: scenario {scenario} in {root}")
            for tool in flow.get("without", []):   # a Mac without that tool: its link leaves the fakes' bin folder
                (root / "bin" / str(tool)).unlink(missing_ok=True)
                # and no other PATH folder may give a real one (a real kubectl in Homebrew would be run instead)
                env["PATH"] = ":".join(d for d in env.get("PATH", "").split(":")
                                       if d and not os.access(os.path.join(d, str(tool)), os.X_OK))
            results = run(flow, args.cdesk, env, root)
        except (RuntimeError, subprocess.TimeoutExpired) as error:
            print(f"FAIL: e2e {flow['name']}: {error}")
            results = []
        finally:
            fake_down(fake_id)   # stops the fake daemons of this run and removes its /tmp/dk-<id>, also after a failure
    passed = bool(results) and all(r["ok"] for r in results)
    if not passed and flow.get("pending"):   # waiting for work of another job: reported, neither a pass nor a failure
        print(f"PENDING e2e {flow['name']}: {flow['pending']}")
        return 0
    out = pathlib.Path(args.log_dir)
    out.mkdir(parents=True, exist_ok=True)
    log = out / f"{time.strftime('%Y%m%dT%H%M%S')}-{flow['name']}.json"
    log.write_text(json.dumps({"flow": flow["name"], "passed": passed, "results": results}, indent=2))
    print(f"{'PASS' if passed else 'FAIL'}: e2e {flow['name']} ({len(results)} steps); log {log}")
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
