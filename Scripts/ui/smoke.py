#!/usr/bin/env python3
"""Accessibility smoke: launch the built debug app on a fake backend and run step files (Scripts/ui/flows/*.yaml|json).

  Scripts/build-app.sh --debug
  Scripts/ui/smoke.py --scenario busy-20 [--only skeleton] [--flows Scripts/ui/flows] [--app ".build/app/Colima Desk.app"]
  source Scripts/fake/env.sh m1 busy-20; Scripts/ui/smoke.py --backend live --only machines; Scripts/fake/down.sh m1   (live backend over the fakes)
  Scripts/ui/live-all.sh   (every flow on live, each over its own scenario: Scripts/ui/smoke.py --live-plan says which)

Flow keys for the live backend (one design for every flow):
  live_scenario: a, b   the fake scenarios the flow runs on live (default: its `scenario`, else busy-20); a live run over another
                        scenario skips it (`--scenario` forces every selected flow)
  live_only: <reason>   runs only on the live backend over the fakes (it needs the fake binaries: real-speed, scripted failures,
                        a fake_colima step); skipped on the in-memory world with the reason (it replaces `fake: false`)
  live: false           never on live; `live_note: <reason>` says why (required)
  live_env: {K: V}      set on the app's process on live (FAKE_COLIMA_SPEED: real, FAKE_COLIMA_FAIL: start:<message>)
  timeout: <seconds>    the element wait of this flow when longer than --timeout
  open_file: <path>     the file the app's open panels answer with (DESK_OPEN_FILE), relative to the repo: Import flows
  Step `fake_colima: <args>` runs the private env's fake colima (refuses any COLIMA_PATH outside /tmp/dk-, D-029).
  Step `fake_docker: {args, out|contains, fails}` runs the private env's fake docker (DESK_TOOLS_DIR under /tmp/dk-) until it answers so;
  step `seed_docker_context: {name, current}` writes a context into the private DOCKER_CONFIG (T7).
  live_isolated: <why>  live-all.sh gives the flow its own fake env (it leaves the world changed for the flows after it); a flow
                        with a fake_colima step or a live_env gets one too. `--live-plan` says `own`.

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


TEST_BUNDLE_ID = "cx.castle.colima-desk.test"


def bundle_id_problem(app):
    """Why this app may not be launched by a run (None when it may): an .app bundle must carry the test id of build-app.sh (D-036),
    so the preferences AppKit writes for it (the status item) never reach the real cx.castle.colima-desk.app domain."""
    app = pathlib.Path(app)
    if app.suffix != ".app":
        return None   # a bare test binary (the runner proofs)
    import plistlib
    try:
        bundle_id = plistlib.loads((app / "Contents" / "Info.plist").read_bytes()).get("CFBundleIdentifier")
    except (OSError, ValueError) as error:
        return f"{app} has no readable Info.plist ({error})"
    if bundle_id != TEST_BUNDLE_ID:
        return f"{app} has bundle id {bundle_id!r}, not the test id {TEST_BUNDLE_ID} (Scripts/build-app.sh without --release-id)"
    return None


def launch(app, arguments, env, wait_window=20):
    # Never save window restoration to the person's account (and never reopen what an earlier run left open).
    arguments = ["-ApplePersistenceIgnoreState", "YES", *arguments]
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


def real_env_problem(env):
    """Why this shell is not a private REAL env of Scripts/real/env.sh (None when it is): every path private, the profile cdesk-m4r-*."""
    home = env.get("DESK_REAL_HOME", "")
    if not home.startswith("/tmp/dk-real-"):
        return f"DESK_REAL_HOME {home!r} is not under /tmp/dk-real-"
    for key, want in (("COLIMA_HOME", f"{home}/colima"), ("LIMA_HOME", f"{home}/colima/_lima"), ("DOCKER_CONFIG", f"{home}/docker"),
                      ("KUBECONFIG", f"{home}/kube/config"), ("HOME", f"{home}/home")):
        if env.get(key) != want:
            return f"{key} is {env.get(key)!r}, not {want!r}"
    profile = env.get("DESK_REAL_PROFILE", "")
    if not profile.startswith("cdesk-m4r-"):
        return f"profile {profile!r} does not start with cdesk-m4r-"
    if not env.get("DESK_SETTINGS_SUITE", "").startswith(f"{home}/settings/"):   # a plist path in the private home: nothing in ~/Library/Preferences
        return f"DESK_SETTINGS_SUITE {env.get('DESK_SETTINGS_SUITE')!r} is not a plist path under {home}/settings/"
    if not env.get("COLIMA_PATH") or not os.path.isabs(env["COLIMA_PATH"]):
        return "COLIMA_PATH is not set"
    return None


def erase_suite(env):
    """Removes the private settings suite of one flow (a test domain, never cx.castle.colima-desk itself)."""
    suite = env.get("DESK_SETTINGS_SUITE", "")
    if suite.startswith("/tmp/dk-") and "/settings/" in suite and ".." not in suite:   # a plist path in a private folder
        pathlib.Path(suite + ".plist").unlink(missing_ok=True)


def stop(process):
    process.terminate()
    try:
        process.wait(timeout=8)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()


def flow_files(folder, only, exact=None):
    files = sorted(p for p in pathlib.Path(folder).iterdir() if p.suffix in (".yaml", ".yml", ".json"))
    if exact:
        return [p for p in files if p.stem == exact]
    return [p for p in files if not only or any(p.stem.startswith(prefix) for prefix in only)]


def scenarios(value):
    """`a, b` or [a, b] -> [a, b]."""
    items = value if isinstance(value, list) else str(value).split(",")
    return [str(item).strip() for item in items if str(item).strip()]


def live_scenarios(flow):
    """The fake scenarios a flow runs on over the live backend (never empty)."""
    return scenarios(flow.get("live_scenario") or flow.get("scenario", "busy-20"))


def skip_reason(flow, live_run, env_scenario, forced=False):
    """Why this run skips the flow, or None. The only place the live keys are read."""
    if live_run:
        if flow.get("live", True) is False or str(flow.get("live")).lower() == "false":
            return f"not on live: {flow.get('live_note') or 'live: false (no reason given)'}"
        if axlib.real_run() and (flow.get("real") is False or str(flow.get("real")).lower() == "false"):
            return f"not on the real tools: {flow.get('real_note') or 'real: false (no reason given)'}"
        if axlib.real_run():
            fake_env = sorted(key for key in (flow.get("live_env") or {}) if key.startswith("FAKE_"))
            if fake_env or any(isinstance(step, dict) and "fake_colima" in step for step in flow.get("steps", [])):
                what = ", ".join(fake_env) if fake_env else "a fake_colima step"
                return f"not on the real tools: it needs the fake binaries ({what}), the fake owns it"
        wanted = live_scenarios(flow)
        if not forced and env_scenario and env_scenario not in wanted:
            return f"live over {', '.join(wanted)} (this env is {env_scenario})"
    elif flow.get("live_only"):
        note = flow["live_only"] if isinstance(flow["live_only"], str) and flow["live_only"].lower() != "true" else "it needs the fake binaries"
        return f"live backend only: {note}"
    return None


def changes_world(flow):
    """A flow that changes the fake world for the flows after it (a fake_colima step, a live_env): live-all.sh gives it its own env."""
    return bool(flow.get("live_isolated") or flow.get("live_env")) or any("fake_colima" in step for step in flow.get("steps", []) if isinstance(step, dict))


REAL_TIMEOUT = 150.0   # the real tools: a VM stop and start, a k3s pod, take tens of seconds where the fake takes none (the wait only costs time when a step fails)


def flow_timeout(flow, default):
    wait = max(float(default), float(flow.get("timeout", 0) or 0))
    return max(wait, REAL_TIMEOUT) if axlib.real_run() else wait


def live_plan(files):
    """Lines `<scenario> <shared|own> <flow file stem>` (each flow on its first live scenario), then `skip <stem> <reason>`."""
    lines = []
    for file in files:
        flow = axlib.load_flow(file)
        reason = skip_reason(flow, True, "")
        if reason:
            lines.append(f"skip {file.stem} {reason}")
        else:
            lines.append(f"{live_scenarios(flow)[0]} {'own' if changes_world(flow) else 'shared'} {file.stem}")
    return lines


PREFS_GUARD = REPO / "Scripts" / "prefs-guard.sh"


def prefs_snapshot():
    """Records every ~/Library/Preferences/*colima-desk* file before a run (Scripts/prefs-guard.sh snapshot; PREFS_DIR overrides the folder)."""
    handle, snapshot = tempfile.mkstemp(prefix="prefs-guard-")
    os.close(handle)
    subprocess.run(["bash", str(PREFS_GUARD), "snapshot", snapshot], check=True)
    return snapshot


def prefs_problem(snapshot):
    """None when no colima-desk preferences file is new, changed or removed since the snapshot; else the guard's report (L-36, L-42, ps-prefs)."""
    result = subprocess.run(["bash", str(PREFS_GUARD), "check", snapshot], capture_output=True, text=True)
    os.unlink(snapshot)
    return None if result.returncode == 0 else (result.stderr or result.stdout).strip()


def run(args, mode="fake"):
    only = tuple(prefix for prefix in (args.only or "").split(",") if prefix)
    log = {"mode": mode, "scenario": args.scenario, "started": time.strftime("%Y-%m-%dT%H:%M:%S"), "flows": [], "results": []}
    out = pathlib.Path(getattr(args, "log_dir", None) or REPO / "tmp" / "ui")
    out.mkdir(parents=True, exist_ok=True)
    path = out / f"{time.strftime('%Y%m%dT%H%M%S')}-{mode}.json"
    # A run leaves nothing in ~/Library/Preferences, the test app's own domain (cx.castle.colima-desk.test) included: checked at the end.
    prefs_before = prefs_snapshot()

    def finish(code, note=None):
        problem = prefs_problem(prefs_before)
        if problem:
            print(problem)
            code, note = code or 1, ((note + "; ") if note else "") + "PREFERENCES GUARD FAILED: the run wrote a colima-desk preferences file"
            log["prefs_guard"] = problem
        log.update(exit=code, note=note, passed=code == 0)
        path.write_text(json.dumps(log, indent=2))
        pending = f", {len(log['pending'])} PENDING" if log.get("pending") else ""
        print(f"{'PASS' if code == 0 else 'FAIL'}: ui {mode} ({len(log['results'])} steps, exit {code}{pending}){' ' + note if note else ''}; log {path}")
        return code

    if not axlib.trusted():
        return finish(3, "Accessibility is not granted to this process")
    files = flow_files(args.flows, only, getattr(args, "flow", None))
    if not files:
        return finish(1, f"no flow in {args.flows} starts with {only}")
    app = pathlib.Path(args.app)
    if not app.exists():
        return finish(3, f"{app} does not exist (Scripts/build-app.sh --debug)")
    problem = bundle_id_problem(app)
    if problem:
        return finish(3, problem)
    failed = False
    for file in files:
        flow = axlib.load_flow(file)
        live_run = mode == "live" or getattr(args, "backend", "fake") == "live"
        reason = skip_reason(flow, live_run, os.environ.get("FAKE_COLIMA_SCENARIO", ""), forced=bool(args.scenario))
        if reason:
            print(f"SKIP {flow['name']}: {reason}")
            log.setdefault("skipped", []).append({"flow": flow["name"], "reason": reason})
            continue
        scenario = args.scenario or flow.get("scenario", "busy-20")
        log["flows"].append(flow["name"])
        home = tempfile.mkdtemp(prefix="dk-", dir="/tmp")
        env = dict(os.environ, HOME=home, COLIMA_HOME=f"{home}/c", DOCKER_CONFIG=f"{home}/d", KUBECONFIG=f"{home}/k")
        arguments = list(flow.get("app_args", []))
        # `appearance: dark` and `window_size: 1040x680` in a flow become the launch flags of the app (M55).
        if flow.get("appearance") and "--appearance" not in arguments:
            arguments += ["--appearance", str(flow["appearance"])]
        if flow.get("window_size") and "--window-size" not in arguments:
            arguments += ["--window-size", str(flow["window_size"])]
        if mode == "fake" and getattr(args, "backend", "fake") == "live":
            # The live backend over the fake env of this shell (Scripts/fake/env.sh): its colima, dockerd and kubectl, a private HOME.
            env = dict(os.environ, HOME=home, **{key: str(value) for key, value in (flow.get("live_env") or {}).items()})
            if axlib.real_run():   # the real tools keep the private HOME of Scripts/real/env.sh (Colima writes contexts and ~/.kube there)
                env["HOME"] = os.environ["HOME"]
            # First run follows the saved settings of the private settings suite (DESK_SETTINGS_SUITE: not done); flows skip it unless they ask for it.
            first_run = [] if "--first-run" in arguments else ["--first-run", "skip"]
            # One settings plist per flow, a PATH inside the flow's private folder: nothing reaches ~/Library/Preferences (L-36).
            os.makedirs(f"{home}/settings", exist_ok=True)
            env["DESK_SETTINGS_SUITE"] = f"{home}/settings/desk"
            arguments = ["--backend", "live", *first_run, *arguments]
        elif mode == "fake":
            arguments = ["--backend", "fake", "--scenario", scenario, *arguments]
        else:
            env["COLIMA_PATH"] = args.colima_path or ""
            arguments = ["--backend", "live", *arguments]
        if flow.get("open_file"):   # the file an open panel answers with (an app's open panel cannot be driven by Accessibility)
            env["DESK_OPEN_FILE"] = os.path.abspath(str(flow["open_file"]))
        try:
            process = launch(app, arguments, env)
        except (RuntimeError, FileNotFoundError) as error:
            erase_suite(env)
            log["results"].append({"flow": flow["name"], "ok": False, "error": str(error)})
            if flow.get("pending"):
                log.setdefault("pending", []).append({"flow": flow["name"], "reason": flow["pending"]})
                print(f"PENDING {flow['name']}: {flow['pending']} ({error})")
                continue
            print(f"FAIL {flow['name']}: {error}")
            failed = True
            continue
        try:
            suite = env.get("DESK_SETTINGS_SUITE") if env.get("DESK_SETTINGS_SUITE", "").startswith("/tmp/dk-") else None
            results = axlib.run_flow(flow, axlib.Driver(process.pid, timeout=flow_timeout(flow, args.timeout), settings_suite=suite))
        finally:
            stop(process)
            erase_suite(env)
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
    parser.add_argument("--flow", help="run only the flow with this exact file name (without .yaml)")
    parser.add_argument("--live-plan", action="store_true", help="print which scenario (and shared or own env) each flow runs on live, then exit")
    args = parser.parse_args(argv)
    if args.live_plan:
        only = tuple(prefix for prefix in (args.only or "").split(",") if prefix)
        print("\n".join(live_plan(flow_files(args.flows, only))))
        return 0
    if args.backend == "live":
        colima = os.environ.get("COLIMA_PATH", "")
        # Never the person's colima, docker or kubectl: only the private fake env (D-029).
        if axlib.real_run():
            # Phase M4r: the real colima in the private home of Scripts/real/env.sh, never the person's own (docs/m4r-runbook.md).
            problem = real_env_problem(os.environ)
            if problem:
                print(f"FAIL: --backend live over the real tools refuses: {problem}")
                return 3
        elif not colima.startswith("/tmp/dk-") or not os.environ.get("DESK_FAKE_DOCKER_SOCKET") or not os.environ.get("KUBECONFIG", "").startswith("/tmp/dk-") \
                or not os.environ.get("DESK_SETTINGS_SUITE", "").startswith("/tmp/dk-"):
            print("FAIL: --backend live needs the fake env in this shell (source Scripts/fake/env.sh <id> <scenario>)")
            return 3
    return run(args)


if __name__ == "__main__":
    sys.exit(main())
