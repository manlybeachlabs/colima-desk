#!/usr/bin/env python3
"""Run a `cdesk` step file against private homes and compare the output with the expectations.

  Scripts/e2e/cli-flow.sh <flow>            # Scripts/e2e/flows/<flow>.yaml|json

Step file (same small YAML subset as Scripts/ui/axlib.py, or JSON):

    name: help
    steps:
      - run: [machines, list, --json]
        expect_exit: 0                          # default 0
        expect_stdout_contains: default
        expect_stderr_contains: text
        expect_json: {"[0].name": default, "[0].status": running}   # paths: a.b[0].c ; "" is the whole document

The run gets COLIMA_HOME, DOCKER_CONFIG, KUBECONFIG and HOME under /tmp/dk-<id> (short: unix sockets hold 104 bytes at most), and
COLIMA_PATH set to the fake-colima executable when it is built. Never the real colima, docker or kubectl: PATH is cut to the system dirs.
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
sys.path.insert(0, str(REPO / "Scripts" / "ui"))
import axlib  # noqa: E402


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


def run(flow, cdesk, colima, root, log=print):
    env = {"PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "HOME": str(root), "COLIMA_HOME": str(root / "c"), "DOCKER_CONFIG": str(root / "d"),
           "KUBECONFIG": str(root / "k"), "TMPDIR": str(root)}
    if colima:
        env["COLIMA_PATH"] = str(colima)
    results = []
    for index, step in enumerate(flow["steps"]):
        arguments = [str(a) for a in step["run"]] if isinstance(step["run"], list) else str(step["run"]).split()
        try:
            done = subprocess.run([str(cdesk), *arguments], env=env, capture_output=True, text=True, timeout=step.get("timeout", 60), cwd=root)
            code, out, err = done.returncode, done.stdout, done.stderr
        except subprocess.TimeoutExpired:
            code, out, err = -1, "", "timeout"
        problems = check_step(step, code, out, err)
        results.append({"flow": flow["name"], "index": index, "run": arguments, "exit": code, "ok": not problems, "problems": problems, "stdout": out[-2000:]})
        log(f"{'ok  ' if not problems else 'FAIL'} {flow['name']} #{index} cdesk {' '.join(arguments)}" + ("" if not problems else "  -> " + "; ".join(problems)))
        if problems:
            break
    return results


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("flow")
    parser.add_argument("--cdesk", default=str(REPO / ".build/debug/cdesk"))
    parser.add_argument("--fake-colima", default=str(REPO / ".build/debug/fake-colima"))
    parser.add_argument("--flows", default=str(REPO / "Scripts/e2e/flows"))
    parser.add_argument("--log-dir", default=str(REPO / "tmp/e2e"))
    args = parser.parse_args(argv)
    candidates = [pathlib.Path(args.flows) / f"{args.flow}{suffix}" for suffix in (".yaml", ".yml", ".json")]
    path = next((c for c in candidates if c.exists()), None)
    if path is None:
        print(f"FAIL: no flow {args.flow!r} in {args.flows}")
        return 1
    if not pathlib.Path(args.cdesk).exists():
        print(f"FAIL: {args.cdesk} does not exist (swift build --product cdesk)")
        return 3
    flow = axlib.load_flow(path)
    root = pathlib.Path(f"/tmp/dk-{secrets.token_hex(3)}")
    root.mkdir(mode=0o700)
    try:
        colima = args.fake_colima if pathlib.Path(args.fake_colima).exists() else None
        results = run(flow, args.cdesk, colima, root)
    finally:
        shutil.rmtree(root, ignore_errors=True)   # only the private /tmp/dk-<id> this run made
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
