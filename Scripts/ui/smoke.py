#!/usr/bin/env python3
"""Accessibility smoke: launch the built debug app on a fake backend and run step files (Scripts/ui/flows/*.yaml|json).

  Scripts/build-app.sh --debug
  Scripts/ui/smoke.py --scenario busy-20 [--only skeleton] [--flows Scripts/ui/flows] [--app ".build/app/Colima Desk.app"]
  source Scripts/fake/env.sh m1 busy-20; Scripts/ui/smoke.py --backend live --only machines; Scripts/fake/down.sh m1   (live backend over the fakes)

UI automation only: Accessibility calls by the app's pid (Scripts/ui/axdriver.swift). No CGEvent, no pointer, no key events.
Exit 0 when every flow passed, 1 when a step failed, 3 when the app could not be driven (no Accessibility permission, no app).
A JSON log is written to tmp/ui/<stamp>-<mode>.json.
"""
import argparse
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import axlib  # noqa: E402

REPO = axlib.REPO


def app_executable(app):
    app = pathlib.Path(app)
    if app.suffix == ".app":
        try:
            import plistlib
            name = plistlib.loads((app / "Contents" / "Info.plist").read_bytes())["CFBundleExecutable"]
            return app / "Contents" / "MacOS" / name
        except (OSError, KeyError, ValueError):
            pass
        contents = app / "Contents" / "MacOS"
        candidates = sorted(contents.iterdir()) if contents.is_dir() else []
        if not candidates:
            raise FileNotFoundError(f"no executable in {contents}")
        return candidates[0]
    return app


def launch(app, arguments, env, wait_window=20):
    process = subprocess.Popen([str(app_executable(app)), *arguments], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    deadline = time.time() + wait_window
    while time.time() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"the app exited at launch with status {process.returncode}")
        nodes = (axlib.call("tree", process.pid, check=False)[1] or {}).get("nodes", [])
        if nodes:
            return process
        time.sleep(0.5)
    process.terminate()
    raise RuntimeError(f"the app showed no window within {wait_window}s")


def stop(process):
    process.terminate()
    try:
        process.wait(timeout=8)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()


def flow_files(folder, only):
    files = sorted(p for p in pathlib.Path(folder).iterdir() if p.suffix in (".yaml", ".yml", ".json"))
    return [p for p in files if not only or any(p.stem.startswith(prefix) for prefix in only)]


def run(args, mode="fake"):
    only = tuple(prefix for prefix in (args.only or "").split(",") if prefix)
    log = {"mode": mode, "scenario": args.scenario, "started": time.strftime("%Y-%m-%dT%H:%M:%S"), "flows": [], "results": []}
    out = pathlib.Path(getattr(args, "log_dir", None) or REPO / "tmp" / "ui")
    out.mkdir(parents=True, exist_ok=True)
    path = out / f"{time.strftime('%Y%m%dT%H%M%S')}-{mode}.json"

    def finish(code, note=None):
        log.update(exit=code, note=note, passed=code == 0)
        path.write_text(json.dumps(log, indent=2))
        pending = f", {len(log['pending'])} PENDING" if log.get("pending") else ""
        print(f"{'PASS' if code == 0 else 'FAIL'}: ui {mode} ({len(log['results'])} steps, exit {code}{pending}){' ' + note if note else ''}; log {path}")
        return code

    if not axlib.trusted():
        return finish(3, "Accessibility is not granted to this process")
    files = flow_files(args.flows, only)
    if not files:
        return finish(1, f"no flow in {args.flows} starts with {only}")
    app = pathlib.Path(args.app)
    if not app.exists():
        return finish(3, f"{app} does not exist (Scripts/build-app.sh --debug)")
    failed = False
    for file in files:
        flow = axlib.load_flow(file)
        if (mode == "live" or getattr(args, "backend", "fake") == "live") and not flow.get("live", True):
            print(f"SKIP {flow['name']} on the live backend: {flow.get('live_note', 'live: false')}")
            log.setdefault("skipped", []).append(flow["name"])
            continue
        live_run = mode == "live" or getattr(args, "backend", "fake") == "live"
        if flow.get("live_only") and not live_run:
            print(f"SKIP {flow['name']}: {flow['live_only']} (live backend over the fakes only)")
            log.setdefault("skipped", []).append(flow["name"])
            continue
        wanted_env = flow.get("live_env") or {}
        if live_run and any(os.environ.get(k) != str(v) for k, v in wanted_env.items()):
            print(f"SKIP {flow['name']} on the live backend: needs the environment {wanted_env} in this shell")
            log.setdefault("skipped", []).append(flow["name"])
            continue
        if live_run and flow.get("live_scenario") and flow["live_scenario"] != os.environ.get("FAKE_COLIMA_SCENARIO"):
            print(f"SKIP {flow['name']} on the live backend: needs the fake scenario {flow['live_scenario']} (source Scripts/fake/env.sh <id> {flow['live_scenario']})")
            log.setdefault("skipped", []).append(flow["name"])
            continue
        scenario = args.scenario or flow.get("scenario", "busy-20")
        log["flows"].append(flow["name"])
        home = tempfile.mkdtemp(prefix="dk-", dir="/tmp")
        env = dict(os.environ, HOME=home, COLIMA_HOME=f"{home}/c", DOCKER_CONFIG=f"{home}/d", KUBECONFIG=f"{home}/k")
        arguments = list(flow.get("app_args", []))
        if mode == "fake" and getattr(args, "backend", "fake") == "live":
            # The live backend over the fake env of this shell (Scripts/fake/env.sh): its colima, dockerd and kubectl, a private HOME.
            env = dict(os.environ, HOME=home)
            # First run follows the saved settings on live (a fresh HOME: not done); flows skip it unless they ask for it.
            first_run = [] if "--first-run" in arguments else ["--first-run", "skip"]
            arguments = ["--backend", "live", *first_run, *arguments]
        elif mode == "fake":
            arguments = ["--backend", "fake", "--scenario", scenario, *arguments]
        else:
            env["COLIMA_PATH"] = args.colima_path or ""
            arguments = ["--backend", "live", *arguments]
        try:
            process = launch(app, arguments, env)
        except (RuntimeError, FileNotFoundError) as error:
            log["results"].append({"flow": flow["name"], "ok": False, "error": str(error)})
            if flow.get("pending"):
                log.setdefault("pending", []).append({"flow": flow["name"], "reason": flow["pending"]})
                print(f"PENDING {flow['name']}: {flow['pending']} ({error})")
                continue
            print(f"FAIL {flow['name']}: {error}")
            failed = True
            continue
        try:
            results = axlib.run_flow(flow, axlib.Driver(process.pid, timeout=float(flow.get("timeout", args.timeout))))
        finally:
            stop(process)
        log["results"].extend(results)
        flow_failed = any(not r["ok"] for r in results)
        if flow_failed and flow.get("pending"):   # a flow waiting for work of another job: reported, never a pass, never a failure
            log.setdefault("pending", []).append({"flow": flow["name"], "reason": flow["pending"]})
            print(f"PENDING {flow['name']}: {flow['pending']}")
            flow_failed = False
        failed = failed or flow_failed
    return finish(1 if failed else 0)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--app", default=str(REPO / ".build/app/Colima Desk.app"))
    parser.add_argument("--scenario", help="the fake scenario (default: the flow's own, else busy-20)")
    parser.add_argument("--only", help="run only the flows whose file name starts with one of these comma-separated prefixes")
    parser.add_argument("--flows", default=str(REPO / "Scripts/ui/flows"))
    parser.add_argument("--timeout", type=float, default=8.0, help="seconds an element is waited for")
    parser.add_argument("--log-dir", help=argparse.SUPPRESS)
    parser.add_argument("--colima-path", help=argparse.SUPPRESS)
    parser.add_argument("--backend", choices=["fake", "live"], default="fake",
                        help="live: the app's live backend over the fake env sourced in this shell (source Scripts/fake/env.sh <id> <scenario>)")
    args = parser.parse_args(argv)
    if args.backend == "live":
        colima = os.environ.get("COLIMA_PATH", "")
        # Never the person's colima, docker or kubectl: only the private fake env (D-029).
        if not colima.startswith("/tmp/dk-") or not os.environ.get("DESK_FAKE_DOCKER_SOCKET") or not os.environ.get("KUBECONFIG", "").startswith("/tmp/dk-"):
            print("FAIL: --backend live needs the fake env in this shell (source Scripts/fake/env.sh <id> <scenario>)")
            return 3
    return run(args)


if __name__ == "__main__":
    sys.exit(main())
