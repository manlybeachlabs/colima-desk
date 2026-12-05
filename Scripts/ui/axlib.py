"""Accessibility driver and step-file runner shared by Scripts/ui/smoke.py and Scripts/ui/flow.py.

Only Accessibility API calls go through Scripts/ui/axdriver.swift (AXPress, AXValue, AXSelected, menu items by title).
Never CGEvent, never pointer moves, never key events.

Step file (JSON, or the small YAML subset parse_flow understands), one flow per file under Scripts/ui/flows/:

    name: skeleton
    scenario: busy-20            # default --scenario of the run (smoke.py --scenario overrides)
    each: [containers, machines] # optional: the steps repeat for every item, "{item}" is replaced
    steps:
      - press: sidebar-{item}    # AXPress on the element with this accessibility id
      - expect: page-{item}      # the element exists (polled up to the timeout)
      - set: {id: field, value: text}
      - expect_value: {id: field, value: text}   # or contains: text
      - expect_absent: some-id
      - press_clears: {id: logs-clear, prefix: logs-row-}   # press, then every id with the prefix that was on screen before is gone (at least one must be)
      - select: row-1
      - menu: "File>New Machine"
      - status_menu: "Settings…"          # an item of the status item's menu (the menu bar extra)
      - expect_width: {id: sidebar, value: 168}
      - expect_label_fits: {id: sidebar-monitor}       # the row's text is whole (needs its width less 48 for icon and padding)
      - expect_window: {id: page-settings, w: 650}   # the window holding the element is this wide
      - expect_height: {id: page-settings, value: 640}
      - expect_right_of: {id: settings-title, of: settings-tabs}   # no overlap
      - fake_colima: "stop -p default"    # live backend only: the fake colima of the private env acts behind the app's back (a machine stops under it)
      - wait: 0.5
"""
import json
import os
import pathlib
import re
import subprocess
import time

REPO = pathlib.Path(__file__).resolve().parents[2]
SOURCE = pathlib.Path(__file__).with_name("axdriver.swift")
BINARY = REPO / "tmp" / "bin" / "axdriver"


class StepFailure(AssertionError):
    pass


def binary():
    if not BINARY.exists() or BINARY.stat().st_mtime < SOURCE.stat().st_mtime:
        BINARY.parent.mkdir(parents=True, exist_ok=True)
        building = BINARY.with_name(f"axdriver.{time.time_ns()}.building")
        subprocess.run(["swiftc", "-O", "-o", str(building), str(SOURCE)], check=True, capture_output=True)
        building.replace(BINARY)
    return BINARY


def call(*arguments, check=True):
    done = subprocess.run([str(binary()), *map(str, arguments)], capture_output=True, text=True, timeout=60)
    if check and done.returncode != 0:
        raise StepFailure((done.stderr or done.stdout).strip() or f"axdriver exit {done.returncode}")
    return done.returncode, (json.loads(done.stdout) if done.stdout.strip() else None)


def trusted():
    answer = call("check", check=False)[1]
    return bool(answer and answer.get("trusted"))


# ---------------------------------------------------------------------------------------------- step files

def _scalar(text):
    text = text.strip()
    if text.startswith("{") and text.endswith("}"):
        out = {}
        for part in _split_top(text[1:-1]):
            key, _, value = part.partition(":")
            out[str(_scalar(key))] = _scalar(value)
        return out
    if text.startswith("[") and text.endswith("]"):
        return [_scalar(part) for part in _split_top(text[1:-1])]
    if len(text) >= 2 and text[0] == text[-1] and text[0] in "'\"":
        return text[1:-1]
    if re.fullmatch(r"-?\d+(\.\d+)?", text):
        return float(text) if "." in text else int(text)
    return {"true": True, "false": False}.get(text, text)


def _split_top(text):
    parts, depth, current, quote = [], 0, "", None
    for char in text:
        if quote:
            current += char
            quote = None if char == quote else quote
        elif char in "'\"":
            quote = char
            current += char
        elif char in "{[":
            depth += 1
            current += char
        elif char in "}]":
            depth -= 1
            current += char
        elif char == "," and depth == 0:
            parts.append(current)
            current = ""
        else:
            current += char
    if current.strip():
        parts.append(current)
    return parts


def parse_flow(text):
    """JSON, or YAML limited to: `key: scalar|[list]|{map}` lines, comments, and a `steps:` list of `- verb: scalar|{map}` lines."""
    if text.lstrip().startswith("{"):
        return json.loads(text)
    flow, steps, in_steps = {}, [], False
    for raw in text.splitlines():
        line = re.sub(r"(^|\s)#.*$", "", raw).rstrip()
        if not line.strip():
            continue
        if line.startswith("steps:"):
            in_steps = True
            continue
        if in_steps and line.lstrip().startswith("- "):
            verb, _, value = line.lstrip()[2:].partition(":")
            steps.append({verb.strip(): _scalar(value) if value.strip() else True})
        elif in_steps and steps and line.startswith("    "):   # more keys of the same step (the cdesk flows)
            key, _, value = line.strip().partition(":")
            steps[-1][key.strip()] = _scalar(value)
        elif not line.startswith(" "):
            key, _, value = line.partition(":")
            flow[key.strip()] = _scalar(value)
            in_steps = False
    flow["steps"] = steps
    return flow


def load_flow(path):
    flow = parse_flow(pathlib.Path(path).read_text())
    flow.setdefault("name", pathlib.Path(path).stem)
    return flow


def real_run(environ=None):
    """Phase M4r: the live backend runs over the REAL tools of a private home (Scripts/real/env.sh exports DESK_REAL_HOME)."""
    environ = os.environ if environ is None else environ
    return environ.get("DESK_REAL_HOME", "").startswith("/tmp/dk-real-")


# The fake's machine is `default`; the real machine is the private profile. Only ids that END in a machine name are mapped
# (`machines-row-default`), never a namespace (`kubernetes-row-default/redis-0`).
_MACHINE_ID = re.compile(r"^((?:machines-row|monitor-row-machine|monitor-fold|menubar-machine|shell-machine|kubernetes-row)-)default$")
# The Docker context of the fake's `default` is `colima`; the real profile's is `colima-<profile>`.
_CONTEXT_ID = re.compile(r"^(settings-docker-(?:row|use)-colima)$")
# Elements whose VALUE is a machine name (`expect_value`, `set`): `default` there is the private profile too (and a machine named `default` is never made).
_MACHINE_VALUE_IDS = {"shell-machine-picker", "machines-detail-name", "machines-sheet-name-field"}


def real_name(text, profile):
    if not isinstance(text, str):
        return text
    text = _CONTEXT_ID.sub(lambda m: f"{m.group(1)}-{profile}", text)
    return _MACHINE_ID.sub(lambda m: m.group(1) + profile, text)


def map_real(step, profile):
    """A step of the fake's world in the real one: element ids of the machine `default` name the private profile."""
    out = {}
    for key, value in step.items():
        if isinstance(value, dict):
            value = {real_name(k, profile): real_name(v, profile) if k in ("id",) else v for k, v in value.items()}
            if value.get("id") in _MACHINE_VALUE_IDS and value.get("value") == "default":
                value["value"] = profile
        else:
            value = real_name(value, profile)
        out[key] = value
    return out


def expand(flow, environ=None):
    """The steps with `each` applied: [(label, step)]. On the real tools (real_run) a step with `real: skip` is left out (the real machine
    cannot have it: the second machine `work`, an injected failure) and the machine `default` is the private profile."""
    environ = os.environ if environ is None else environ
    real, profile = real_run(environ), environ.get("DESK_REAL_PROFILE", "")
    # A machine the flow CREATES (a name set into the sheet, other than `default`) is `<profile>-<n>` on the real tools: inside the private home,
    # so Scripts/real/down.sh and seed.sh --reset remove it. Every element id, value and toast text naming it follows.
    created = {}
    if real:
        for step in flow["steps"]:
            arg = step.get("set")
            if isinstance(arg, dict) and arg.get("id") == "machines-sheet-name-field" and arg.get("value") not in (None, "default"):
                created.setdefault(str(arg["value"]), f"{profile}-{len(created) + 2}")
    out = []
    for item in flow.get("each") or [None]:
        for step in flow["steps"]:
            step = dict(step)
            marker = step.pop("real", None)
            if real and str(marker).lower() == "skip":
                continue
            if real:
                step = map_real(step, profile)
            text = json.dumps(step)
            for name, real_machine in created.items():
                text = re.sub(rf"(?<![A-Za-z0-9]){re.escape(name)}(?![A-Za-z0-9-])", real_machine, text)
            if item is not None:
                text = text.replace("{item}", str(item))
            out.append((list(step)[0] + (f"[{item}]" if item is not None else ""), json.loads(text)))
    return out


# ---------------------------------------------------------------------------------------------- running

class Driver:
    def __init__(self, pid, timeout=8.0):
        self.pid, self.timeout = pid, timeout

    def find(self, element_id):
        return call("find", self.pid, element_id)[1] or {"found": False}

    def wait_for(self, element_id, present=True):
        deadline = time.time() + self.timeout
        while True:
            node = self.find(element_id)
            if bool(node.get("found")) == present:
                return node
            if time.time() > deadline:
                raise StepFailure(f"accessibility id {element_id!r} {'not found' if present else 'still present'} after {self.timeout:g}s"
                                  + (self.seen(element_id) if present else ""))
            time.sleep(0.25)

    def ids_with(self, prefix):
        nodes = (call("tree", self.pid, check=False)[1] or {}).get("nodes", [])
        return {n["id"] for n in nodes if n.get("id", "").startswith(prefix)}

    def seen(self, element_id):
        """For a failure message: the ids on screen with the same first word (machines-…), and any toast text, so a flake leaves a clue."""
        prefix = element_id.split("-")[0] + "-"
        try:
            nodes = (call("tree", self.pid, check=False)[1] or {}).get("nodes", [])
        except Exception:  # the message must not fail
            return ""
        ids = sorted({n["id"] for n in nodes if n.get("id", "").startswith(prefix)})
        said = {n["id"]: n.get("value") or n.get("title") or n.get("desc") for n in nodes
                if any(word in n.get("id", "") for word in ("toast", "state", "error", "progress"))
                and (n.get("value") or n.get("title") or n.get("desc"))}
        words = "; ".join(f"{key}={str(text)[:120]!r}" for key, text in sorted(said.items()))
        return f"; on screen: {', '.join(ids)[:600] or '(none with ' + prefix + ')'}" + (f"; says: {words[:600]}" if words else "")

    def window_of(self, element_id):
        """The app window whose frame contains the element (its top left corner)."""
        node = self.find(element_id)
        for window in call("windows", self.pid)[1]["nodes"]:
            if window.get("role") == "AXWindow" and window["x"] <= node["x"] <= window["x"] + window["w"] and window["y"] <= node["y"] <= window["y"] + window["h"]:
                return window
        raise StepFailure(f"no window holds {element_id!r}")

    def run_step(self, step):
        (verb, arg), = step.items()
        if verb in ("press", "select"):
            self.wait_for(arg)
            call(verb, self.pid, arg)
        elif verb == "set":
            if "id" not in arg and len(arg) == 1:  # shorthand: {element-id: value}
                (element_id, value), = arg.items()
                arg = {"id": element_id, "value": value}
            self.wait_for(arg["id"])
            call("set", self.pid, arg["id"], str(arg["value"]))
        elif verb == "expect":
            self.wait_for(arg)
        elif verb == "expect_absent":
            self.wait_for(arg, present=False)
        elif verb == "press_clears":
            # Whatever part of a list is on screen (its top, or its end when it follows new lines), the rows seen before the press
            # must all go; rows added after it have new ids. Durable where an empty state is not (new lines can end it: L-40).
            before = self.ids_with(arg["prefix"])
            if not before:
                raise StepFailure(f"press_clears {arg['id']!r}: no id starting {arg['prefix']!r} on screen before the press")
            self.wait_for(arg["id"])
            call("press", self.pid, arg["id"])
            deadline = time.time() + self.timeout
            while (left := before & self.ids_with(arg["prefix"])):
                if time.time() > deadline:
                    raise StepFailure(f"press_clears {arg['id']!r}: {len(left)} of {len(before)} rows still on screen after {self.timeout:g}s ({sorted(left)[:3]})")
                time.sleep(0.25)
        elif verb == "expect_value":
            deadline = time.time() + self.timeout
            while True:
                node = self.wait_for(arg["id"])
                actual = str(node.get("value", node.get("title", node.get("desc", ""))))
                if "value" in arg and actual == str(arg["value"]):
                    return
                if "contains" in arg and str(arg["contains"]) in actual:
                    return
                if time.time() > deadline:
                    raise StepFailure(f"{arg['id']!r}: value {actual!r}, expected {arg.get('value', arg.get('contains'))!r}")
                time.sleep(0.25)
        elif verb == "menu":
            call("menu", self.pid, arg)
        elif verb == "status_menu":      # an item of the status item's menu: "Settings…"
            call("menu", self.pid, arg, "--extras")
        elif verb == "expect_width":     # {id: sidebar, value: 168, tolerance: 2}
            node = self.wait_for(arg["id"])
            width, wanted, tolerance = node.get("w"), float(arg["value"]), float(arg.get("tolerance", 2))
            if width is None or abs(width - wanted) > tolerance:
                raise StepFailure(f"{arg['id']!r}: width {width}, expected {wanted:g} (±{tolerance:g})")
        elif verb == "expect_height":    # {id: page-settings, value: 640, tolerance: 2}
            node = self.wait_for(arg["id"])
            height, wanted, tolerance = node.get("h"), float(arg["value"]), float(arg.get("tolerance", 2))
            if height is None or abs(height - wanted) > tolerance:
                raise StepFailure(f"{arg['id']!r}: height {height}, expected {wanted:g} (±{tolerance:g})")
        elif verb == "expect_label_fits":   # {id: sidebar-monitor, chrome: 48, scale: 0.9}: the row's text is whole, not cut ("Cont…")
            node = self.wait_for(arg["id"])
            measured = call("measure", self.pid, arg["id"], arg.get("size", 13))[1]
            room = float(measured["w"]) - float(arg.get("chrome", 48))
            needed = float(measured["textWidth"]) * float(arg.get("scale", 0.9))
            if not measured["text"] or needed > room:
                raise StepFailure(f"{arg['id']!r}: label {measured['text']!r} needs {needed:.0f} pt, the row leaves {room:.0f} pt (it would be cut)")
        elif verb == "expect_window":       # {id: page-settings, w: 650, h: 640, tolerance: 2}: the window that holds the element has this size
            self.wait_for(arg["id"])
            window = self.window_of(arg["id"])
            tolerance = float(arg.get("tolerance", 2))
            for key in ("w", "h"):
                if key in arg and abs(window.get(key, -999) - float(arg[key])) > tolerance:
                    raise StepFailure(f"window of {arg['id']!r}: {key} {window.get(key)}, expected {arg[key]} (±{tolerance:g}); window {window}")
        elif verb == "expect_right_of":     # {id: settings-title, of: settings-tabs}: the first element starts at or after the right edge of the second
            node, other = self.wait_for(arg["id"]), self.wait_for(arg["of"])
            if node.get("x") is None or other.get("x") is None or node["x"] < other["x"] + other["w"] - float(arg.get("tolerance", 1)):
                raise StepFailure(f"{arg['id']!r} (x {node.get('x')}) overlaps {arg['of']!r} (x {other.get('x')}..{other.get('x', 0) + other.get('w', 0)})")
        elif verb == "fake_colima":
            fake_colima(arg)
        elif verb == "wait":
            time.sleep(float(arg))
        else:
            raise StepFailure(f"unknown step {verb!r}")


def fake_colima(arguments, environ=None):
    """Runs the fake colima of the private env (COLIMA_PATH under /tmp/dk-) with these arguments; never any other colima (D-029)."""
    import shlex
    environ = os.environ if environ is None else environ
    path = environ.get("COLIMA_PATH", "")
    if not path.startswith("/tmp/dk-"):
        raise StepFailure("fake_colima needs the fake env of this shell (COLIMA_PATH under /tmp/dk-): never the real colima")
    done = subprocess.run([path, *shlex.split(arguments)], capture_output=True, text=True, timeout=120, env=dict(environ))
    if done.returncode != 0:
        raise StepFailure(f"fake colima {arguments}: exit {done.returncode}: {done.stderr.strip()[-200:]}")


def run_flow(flow, driver, log=print):
    """Runs the flow's steps; the list of result dicts. Stops at the first failure."""
    results, name = [], flow["name"]
    for index, (label, step) in enumerate(expand(flow)):
        started = time.time()
        entry = {"flow": name, "index": index, "step": step, "label": label}
        try:
            driver.run_step(step)
            entry["ok"] = True
        except (StepFailure, subprocess.TimeoutExpired) as failure:
            entry.update(ok=False, error=str(failure))
        entry["seconds"] = round(time.time() - started, 2)
        results.append(entry)
        log(f"{'ok  ' if entry['ok'] else 'FAIL'} {name} #{index} {json.dumps(step)}" + ("" if entry["ok"] else f"  -> {entry['error']}"))
        if not entry["ok"]:
            break
    return results
