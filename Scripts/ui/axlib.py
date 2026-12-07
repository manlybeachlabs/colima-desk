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
      - status_menu: "Settings…"          # an item of the status item's menu (the menu bar extra); a list walks titles holding ">"
      - expect_status_menu: {path: [shop], items: [shop-web-1, Restart All], exact: false}   # the titles in a (sub)menu of the status item
      - expect_width: {id: sidebar, value: 168}
      - expect_label_fits: {id: sidebar-monitor}       # the row's text is whole (needs its width less 48 for icon and padding)
      - expect_window: {id: page-settings, w: 650}   # the window holding the element is this wide
      - expect_height: {id: page-settings, value: 640}
      - expect_right_of: {id: settings-title, of: settings-tabs}   # no overlap (gap: n, at least n pt apart)
      - fake_colima: "stop -p default"    # live backend only: the fake colima of the private env acts behind the app's back (a machine stops under it)
      - wait: 0.5
      - snap: name                        # the app's window only (screencapture -l) as <DESK_SNAP_DIR or tmp/ui/snaps>/name.png
      - close_window: item-window-container   # presses the close button of the window that holds the element (what ⌘W does)
      - expect_app_ended: {seconds: 15, never: [menubar-quit-question]}   # the app's process ends in time; the ids never show meanwhile
      - expect_setting: {key: quitWithMachinesRunning, value: keepRunning}   # live only: the saved settings of the flow's private suite
                                                                             # (missing: ask: a file or key not written yet reads as ask)
"""
import fnmatch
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


# Buttons that make the machine `default` itself (one-click Create Default Machine, D-037): on the real tools the app rightly makes `default`
# inside the private home, so a flow that presses one keeps `default` as it is (no mapping to the private profile).
_CREATES_DEFAULT = {"machines-empty-create", "first-run-create-default", "resources-create-default", "menubar-create-default"}


def creates_default(flow):
    """Whether the flow makes the machine `default` itself (it presses a create-default button, or says `real_ids: keep-default`)."""
    if str(flow.get("real_ids", "")).lower() == "keep-default":
        return True
    return any(isinstance(step, dict) and step.get("press") in _CREATES_DEFAULT for step in flow.get("steps", []))


def expand(flow, environ=None):
    """The steps with `each` applied: [(label, step)]. On the real tools (real_run) a step with `real: skip` is left out (the real machine
    cannot have it: the second machine `work`, an injected failure) and the machine `default` is the private profile, unless the flow makes
    `default` itself (creates_default: it is then the private home's own `default`, removed by Scripts/real/down.sh)."""
    environ = os.environ if environ is None else environ
    real, profile = real_run(environ), environ.get("DESK_REAL_PROFILE", "")
    # A machine the flow CREATES (a name set into the sheet, other than `default`) is `<profile>-<n>` on the real tools: inside the private home,
    # so Scripts/real/down.sh and seed.sh --reset remove it. Every element id, value and toast text naming it follows.
    created = {}
    keep_default = real and creates_default(flow)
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
            if real and not keep_default:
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
    def __init__(self, pid, timeout=8.0, settings_suite=None):
        self.pid, self.timeout = pid, timeout
        # The live run's private settings suite (DESK_SETTINGS_SUITE, a plist path under /tmp/dk-): expect_setting reads it.
        self.settings_suite = settings_suite
        self.frames = {}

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

    def menu_titles(self, element_id):
        """Opens the element's context menu, reads the titles, closes it."""
        shown = call("showmenu", self.pid, element_id)[1]
        try:
            if not shown.get("open"):
                raise StepFailure(f"{element_id!r} opened no context menu")
            items = call("menuitems", self.pid)[1]["items"]
            return [i.get("title", "") for i in items]
        finally:
            call("cancelmenu", self.pid, check=False)

    def status_path(self, path):
        """The status menu path with each glob title ("*default · Running": with or without the >_ mark) replaced by the title shown."""
        resolved = []
        for title in map(str, path):
            if any(c in title for c in "*?["):
                deadline = time.time() + self.timeout
                while True:
                    shown = [i["title"] for i in call("statusmenu", self.pid, "\t".join(resolved))[1]["items"]]
                    hits = [t for t in shown if fnmatch.fnmatchcase(t, title)]
                    if hits:
                        title = hits[0]
                        break
                    if time.time() > deadline:
                        raise StepFailure(f"status menu {resolved}: no title like {title!r} in {shown}")
                    time.sleep(0.5)
            resolved.append(title)
        return resolved

    def context_menu(self, element_id, item):
        self.wait_for(element_id)
        shown = call("showmenu", self.pid, element_id)[1]
        if not shown.get("open"):
            raise StepFailure(f"{element_id!r} opened no context menu")
        try:
            call("pressmenu", self.pid, item)
        except StepFailure:
            call("cancelmenu", self.pid, check=False)
            raise

    def expect_steady(self, arg):
        """{ids: [a, b], seconds: 3, min: 1.0}: polls every 100 ms for `seconds`. Each id that shows must stay shown for at least `min` seconds
        (a state shown for less than that is a flash: it fails, even if it was gone by the end). `never`: ids that must not show at all.
        Ids may be globs. With `one_of: true` the ids are the states of one page: at every poll one of them must show (no blank between)."""
        ids, never = list(arg.get("ids", [])), list(arg.get("never", []))
        seconds, minimum = float(arg.get("seconds", 3)), float(arg.get("min", 1.0))
        started = time.time()
        shown_since, flashes, seen_never, blank_polls = {}, [], set(), 0
        while time.time() - started < seconds:
            now = time.time()
            nodes = (call("tree", self.pid, check=False)[1] or {}).get("nodes", [])
            present = {n["id"] for n in nodes if n.get("id")}
            def has(pattern):
                return any(fnmatch.fnmatchcase(i, pattern) for i in present)
            for pattern in ids:
                if has(pattern):
                    shown_since.setdefault(pattern, now)
                elif pattern in shown_since:
                    length = now - shown_since.pop(pattern)
                    if length < minimum:
                        flashes.append(f"{pattern!r} showed for {length:.2f}s")
            for pattern in never:
                if has(pattern):
                    seen_never.add(pattern)
            if arg.get("one_of") and ids and not any(has(p) for p in ids):
                blank_polls += 1
            time.sleep(0.1)
        if flashes:
            raise StepFailure("expect_steady: " + "; ".join(flashes) + f" (each state must hold {minimum:g}s)")
        if seen_never:
            raise StepFailure(f"expect_steady: {sorted(seen_never)} showed, it must never show")
        if blank_polls > 1:
            raise StepFailure(f"expect_steady: none of {ids} showed on {blank_polls} polls (a blank between states)")

    def expect_frame(self, arg):
        node = self.wait_for(arg["id"])
        tolerance = float(arg.get("tolerance", 1))
        if arg.get("square"):                # {id, square: true}: as wide as high (a round button drawn as a true circle)
            if node.get("w") is None or node.get("h") is None or abs(node["w"] - node["h"]) > tolerance:
                raise StepFailure(f"{arg['id']!r}: {node.get('w')}x{node.get('h')}, expected as wide as high (±{tolerance:g})")
        if arg.get("of") == "@zoom":         # {id, of: "@zoom", gap: 16, dcy: 0}: measured from the window's zoom button (the green one)
            arg = dict(arg)
            other = call("zoombutton", self.pid, arg["id"])[1]
            if "gap" in arg:
                actual = node["x"] - (other["x"] + other["w"])
                if abs(actual - float(arg["gap"])) > tolerance:
                    raise StepFailure(f"{arg['id']!r}: starts {actual:g} after the zoom button's right edge, expected {float(arg['gap']):g} (±{tolerance:g}); "
                                      f"frame x{node.get('x')} w{node.get('w')}, zoom x{other.get('x')} w{other.get('w')}")
            if "dcy" in arg:
                actual = (node["y"] + node["h"] / 2) - (other["y"] + other["h"] / 2)
                if abs(actual - float(arg["dcy"])) > tolerance:
                    raise StepFailure(f"{arg['id']!r}: centre y is {actual:g} from the zoom button's, expected {float(arg['dcy']):g} (±{tolerance:g}); "
                                      f"frames y{node.get('y')} h{node.get('h')} / y{other.get('y')} h{other.get('h')}")
            return
        if "of" in arg:                      # {id, of: other-id, dx: 13, dy: 0}: the element sits this far from the other (x/y/w/h differences)
            other = self.wait_for(arg["of"])
            for key, field in (("dx", "x"), ("dy", "y"), ("dw", "w"), ("dh", "h")):
                if key not in arg:
                    continue
                if node.get(field) is None or other.get(field) is None:
                    raise StepFailure(f"expect_frame: no {field} on {arg['id']!r} or {arg['of']!r}")
                actual = node[field] - other[field]
                if abs(actual - float(arg[key])) > tolerance:
                    raise StepFailure(f"{arg['id']!r}: {field} is {actual:g} from {arg['of']!r}, expected {float(arg[key]):g} (±{tolerance:g})")
            # dcy / dcx: the centres' difference (a title block centred on a round button: dcy 0)
            for key, pos, size in (("dcy", "y", "h"), ("dcx", "x", "w")):
                if key not in arg:
                    continue
                if any(n.get(f) is None for n in (node, other) for f in (pos, size)):
                    raise StepFailure(f"expect_frame: no {pos}/{size} on {arg['id']!r} or {arg['of']!r}")
                actual = (node[pos] + node[size] / 2) - (other[pos] + other[size] / 2)
                if abs(actual - float(arg[key])) > tolerance:
                    raise StepFailure(f"{arg['id']!r}: centre {pos} is {actual:g} from {arg['of']!r}'s, expected {float(arg[key]):g} (±{tolerance:g}); "
                                      f"frames y{node.get('y')} h{node.get('h')} / y{other.get('y')} h{other.get('h')}")
            return
        if "same_as" in arg or "saved" in arg:
            other = self.wait_for(arg["same_as"]) if "same_as" in arg else self.frames.get(arg["saved"])
            if other is None:
                raise StepFailure(f"expect_frame: nothing saved as {arg['saved']!r}")
            checks = {k: other.get(k) for k in arg.get("keys", ["x", "y", "w", "h"])}
        else:
            checks = {k: float(arg[k]) for k in ("x", "y", "w", "h") if k in arg}
        for key, wanted in checks.items():
            if node.get(key) is None or wanted is None or abs(node[key] - wanted) > tolerance:
                raise StepFailure(f"{arg['id']!r}: {key} {node.get(key)}, expected {wanted} (±{tolerance:g}); frame x{node.get('x')} y{node.get('y')} {node.get('w')}x{node.get('h')}")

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
            if isinstance(arg, dict):        # {id: row-x, item: "Stop"} (item "A>B" walks a submenu): the right-click menu of an element
                self.context_menu(arg["id"], arg["item"])
            else:
                call("menu", self.pid, arg)
        elif verb == "expect_menu_key":      # {path: "View>Hide Sidebar", key: S, modifiers: "ctrl cmd"}: the app menu item's key equivalent
            shown = call("menukey", self.pid, arg["path"])[1]
            if str(shown.get("key", "")).lower() != str(arg["key"]).lower() or shown.get("modifiers") != arg["modifiers"]:
                raise StepFailure(f"menu {arg['path']!r}: key {shown.get('key')!r} with {shown.get('modifiers')!r}, expected {arg['key']!r} with {arg['modifiers']!r}")
        elif verb == "expect_menu":          # {id: row-x, items: [Stop, Restart]}: the element's context menu offers exactly these titles, in order
            self.wait_for(arg["id"])
            titles = self.menu_titles(arg["id"])
            wanted = [str(t) for t in arg["items"]]
            shown = [t for t in titles if t]
            if (shown if arg.get("exact", True) else [t for t in shown if t in wanted]) != wanted:
                raise StepFailure(f"context menu of {arg['id']!r}: {shown}, expected {wanted}")
        elif verb == "press_label":          # a button by its visible words, when it has no id
            call("press-label", self.pid, arg)
        elif verb == "close_window":         # id: the window holding the element closes (its close button, as ⌘W)
            self.wait_for(arg)
            call("closewindow", self.pid, arg)
        elif verb == "resize":               # {w: 1040, h: 680}: the window is resized through AXSize
            node = call("resize", self.pid, arg["w"], arg["h"])[1]
            if abs(node.get("w", -999) - float(arg["w"])) > float(arg.get("tolerance", 1)) or abs(node.get("h", -999) - float(arg["h"])) > float(arg.get("tolerance", 1)):
                raise StepFailure(f"resize to {arg['w']}x{arg['h']}: the window is {node.get('w')}x{node.get('h')} (a minimum size?)")
        elif verb == "expect_steady":
            self.expect_steady(arg)
        elif verb == "expect_changes":       # {id, seconds}: the element's value moves within the window (a download amount growing)
            first = self.wait_for(arg["id"])
            before = str(first.get("value", first.get("title", first.get("desc", ""))))
            deadline = time.time() + float(arg.get("seconds", self.timeout))
            while True:
                node = self.find(arg["id"])
                now = str(node.get("value", node.get("title", node.get("desc", ""))))
                if node.get("found") and now != before:
                    return
                if time.time() > deadline:
                    raise StepFailure(f"{arg['id']!r}: value stayed {before!r} for {arg.get('seconds', self.timeout)}s")
                time.sleep(0.25)
        elif verb == "expect_never":         # id, or {id, seconds}: the element does not show at any moment of the window
            self.expect_steady({"ids": [], "never": [arg] if isinstance(arg, str) else [arg["id"]], "seconds": 1.5 if isinstance(arg, str) else arg.get("seconds", 1.5)})
        elif verb == "expect_frame":         # {id, x, y, w, h, tolerance: 1} (each key optional), {id, square: true}, {id, of: "@zoom", gap, dcy} or {id, same_as: other-id, keys: [x, w]} or {id, saved: name, keys} or {id, of: other-id, dx, dy, dw, dh, dcx, dcy}
            # A frame is read once the layout settles: the toolbar places a new page's item after the page shows (a stale x for a moment
            # under load). Up to 3 s of retries; a frame that stays wrong still fails.
            deadline = time.time() + float(arg.get("settle", 3))
            while True:
                try:
                    self.expect_frame(arg)
                    break
                except StepFailure:
                    if time.time() > deadline:
                        raise
                    time.sleep(0.25)
        elif verb == "save_frame":           # {id, as: name}: remembers the frame for a later expect_frame {saved: name}
            self.frames[arg["as"]] = self.wait_for(arg["id"])
        elif verb == "status_menu":      # an item of the status item's menu: "Settings…", "Help>About", or a list ["*default · Running", Stop] (globs allowed)
            call("menu", self.pid, "\t".join(self.status_path(arg)) if isinstance(arg, list) else arg, "--extras")
        elif verb == "expect_status_menu":   # {path: [shop], items: [a, b], exact: false, enabled: true}: the titles there, in order
            path = self.status_path(arg.get("path", []))
            wanted = [str(t) for t in arg["items"]]
            deadline = time.time() + self.timeout
            while True:
                shown = call("statusmenu", self.pid, "\t".join(path))[1]["items"]
                titles = [i["title"] for i in shown if i["title"] and (not arg.get("enabled") or i["enabled"])]
                got = titles if arg.get("exact", True) else [t for t in titles if t in wanted]
                if got == wanted:
                    return
                if time.time() > deadline:
                    raise StepFailure(f"status menu {path}: {titles}, expected {wanted}")
                time.sleep(0.5)
        elif verb == "snap_status_menu":     # {path: [shop, shop-web-1], name: x}: the open status menu's windows (menu and submenus) as <snap dir>/x.png (x-0, x-1 …)
            folder = pathlib.Path(os.environ.get("DESK_SNAP_DIR", str(REPO / "tmp" / "ui" / "snaps")))
            folder.mkdir(parents=True, exist_ok=True)
            path = "\t".join(self.status_path(arg.get("path", [])))
            for _ in range(4):   # the menu window can be late on screen right after the menu was closed: try again
                shown = call("statusmenu", self.pid, path, str(folder / f"{arg['name']}.png"))[1]
                if shown.get("files"):
                    break
                time.sleep(1)
            if not shown.get("files"):
                raise StepFailure(f"snap_status_menu: no menu window to capture (the app's windows: {shown.get('windows')})")
        elif verb == "expect_status_menu_absent":   # {path: [], items: [Context]}: none of these titles show there
            path = self.status_path(arg.get("path", []))
            titles = [i["title"] for i in call("statusmenu", self.pid, "\t".join(path))[1]["items"]]
            found = [t for t in arg["items"] if str(t) in titles]
            if found:
                raise StepFailure(f"status menu {path} shows {found}")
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
            measured = call("measure", self.pid, arg["id"], arg.get("size", 13), arg.get("weight", "medium"))[1]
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
        elif verb == "expect_right_of":     # {id: settings-title, of: settings-tabs, gap: 12}: the first element starts at or after the right edge of the second (plus gap)
            node, other = self.wait_for(arg["id"]), self.wait_for(arg["of"])
            if node.get("x") is None or other.get("x") is None or node["x"] < other["x"] + other["w"] + float(arg.get("gap", 0)) - float(arg.get("tolerance", 1)):
                raise StepFailure(f"{arg['id']!r} (x {node.get('x')}) overlaps {arg['of']!r} (x {other.get('x')}..{other.get('x', 0) + other.get('w', 0)})")
        elif verb == "expect_label":        # {id, value | contains}: the element's label (its description, else its title), not its value
            deadline = time.time() + self.timeout
            while True:
                node = self.wait_for(arg["id"])
                actual = str(node.get("desc", node.get("title", "")))
                if ("value" in arg and actual == str(arg["value"])) or ("contains" in arg and str(arg["contains"]) in actual):
                    return
                if time.time() > deadline:
                    raise StepFailure(f"{arg['id']!r}: label {actual!r}, expected {arg.get('value', arg.get('contains'))!r}")
                time.sleep(0.25)
        elif verb == "expect_below":        # {id: about-colima-heading, of: about-brand-github}: the first element starts at or below the second's bottom edge
            node, other = self.wait_for(arg["id"]), self.wait_for(arg["of"])
            if node.get("y") is None or other.get("y") is None or node["y"] < other["y"] + other["h"] - float(arg.get("tolerance", 1)):
                raise StepFailure(f"{arg['id']!r} (y {node.get('y')}) is not below {arg['of']!r} (y {other.get('y')}..{other.get('y', 0) + other.get('h', 0)})")
        elif verb == "fake_colima":
            fake_colima(arg)
        elif verb == "fake_docker":          # {args: "context show", out: colima} or {args: ps, fails: true, contains: "Cannot connect"} (T7)
            fake_docker(arg)
        elif verb == "seed_docker_context":  # {name: orbstack, current: true}: a context in the private DOCKER_CONFIG, as `docker context create/use`
            seed_docker_context(arg)
        elif verb == "snap":                 # name: the app's window only (screencapture -l <window id>) into $DESK_SNAP_DIR or tmp/ui/snaps
            ids = call("windowid", self.pid)[1].get("ids", [])
            if not ids:
                raise StepFailure("snap: the app has no window")
            folder = pathlib.Path(os.environ.get("DESK_SNAP_DIR", str(REPO / "tmp" / "ui" / "snaps")))
            folder.mkdir(parents=True, exist_ok=True)
            time.sleep(0.4)
            subprocess.run(["screencapture", "-x", "-o", "-l", str(ids[0]), str(folder / f"{arg}.png")], check=True, timeout=20)
        elif verb == "expect_app_ended":     # seconds, or {seconds, never: [ids]}: the app's process ends (Quit without a question)
            self.expect_app_ended(arg)
        elif verb == "expect_setting":       # {key, value}: the settings the app saved in the flow's private suite (live backend)
            expect_setting(self.settings_suite, arg["key"], arg["value"], seconds=float(arg.get("seconds", self.timeout)), missing=arg.get("missing"))
        elif verb == "wait":
            time.sleep(float(arg))
        else:
            raise StepFailure(f"unknown step {verb!r}")

    def expect_app_ended(self, arg):
        arg = arg if isinstance(arg, dict) else {"seconds": arg}
        never = list(arg.get("never", []))
        deadline = time.time() + float(arg.get("seconds", self.timeout))
        while process_alive(self.pid):
            if never:
                nodes = (call("tree", self.pid, check=False)[1] or {}).get("nodes", [])
                shown = [i for i in never if any(fnmatch.fnmatchcase(n.get("id") or "", i) for n in nodes)]
                if shown:
                    raise StepFailure(f"expect_app_ended: {shown} showed before the app ended")
            if time.time() > deadline:
                raise StepFailure(f"expect_app_ended: the app (pid {self.pid}) still runs after {arg.get('seconds', self.timeout)}s")
            time.sleep(0.1)


def process_alive(pid):
    """The process runs (a zombie, ended but not yet reaped by its parent the runner, counts as ended). Never reaps it."""
    done = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True, timeout=10)
    state = done.stdout.strip()
    return bool(state) and not state.startswith("Z")


def expect_setting(suite, key, value, seconds=8.0, missing=None):
    """The settings JSON (`settings.v1`) of a private settings suite has `key` = `value`; read again until `seconds` pass (the
    preferences daemon writes the file a moment after the app saved). `missing`: the value of a file or key not written (yet).
    Only a suite under /tmp/dk-: never the person's preferences."""
    import plistlib
    if not suite or not str(suite).startswith("/tmp/dk-") or "/settings/" not in str(suite) or ".." in str(suite):
        raise StepFailure("expect_setting needs the live backend's private settings suite (DESK_SETTINGS_SUITE under /tmp/dk-)")
    path = pathlib.Path(str(suite) + ".plist")
    deadline = time.time() + seconds
    while True:
        actual = missing
        try:
            data = plistlib.loads(path.read_bytes()).get("settings.v1") if path.exists() else None
            actual = json.loads(data).get(key, missing) if data else missing
        except (OSError, ValueError, plistlib.InvalidFileException):
            actual = None
        if actual == value:
            return
        if time.time() > deadline:
            raise StepFailure(f"expect_setting: {key} is {actual!r} in {path}, expected {value!r}")
        time.sleep(0.25)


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


def _private_docker_config(environ):
    folder = environ.get("DOCKER_CONFIG", "")
    if not folder.startswith("/tmp/dk-"):
        raise StepFailure("needs the fake env of this shell (DOCKER_CONFIG under /tmp/dk-): never the person's docker")
    return pathlib.Path(folder)


def fake_docker(arg, environ=None):
    """Runs the fake docker of the private env (DESK_TOOLS_DIR/docker under /tmp/dk-, fake-colima answering as docker); retried for a few
    seconds while the answer is not the expected one (the app writes contexts after Colima's lines)."""
    import shlex
    environ = os.environ if environ is None else environ
    tools = environ.get("DESK_TOOLS_DIR", "")
    real_home = environ.get("DESK_REAL_HOME", "")
    if tools.startswith("/tmp/dk-"):
        docker, env = tools + "/docker", dict(environ)
    elif real_home.startswith("/tmp/dk-real-") and environ.get("DOCKER_CONFIG", "").startswith(real_home + "/"):
        docker, env, arg = _real_docker(arg, environ)
    else:
        raise StepFailure("fake_docker needs the fake env of this shell (DESK_TOOLS_DIR under /tmp/dk-) or a private real env (Scripts/real/env.sh)")
    _private_docker_config(environ)
    deadline = time.time() + float(arg.get("seconds", 10))
    while True:
        done = subprocess.run([docker, *shlex.split(arg["args"])], capture_output=True, text=True, timeout=30, env=env)
        text = (done.stdout + done.stderr).strip()
        failed = done.returncode != 0
        ok = failed == bool(arg.get("fails", False))
        if "out" in arg: ok = ok and done.stdout.strip() == str(arg["out"])
        if "contains" in arg: ok = ok and str(arg["contains"]) in text
        if ok:
            return
        if time.time() > deadline:
            raise StepFailure(f"fake docker {arg['args']}: exit {done.returncode}, {text[-200:]!r}; expected {arg}")
        time.sleep(0.25)


def _real_docker(arg, environ):
    """On a private real run (Scripts/real/env.sh: DESK_REAL_HOME, its own DOCKER_CONFIG, no DOCKER_HOST) the step runs the REAL docker
    against that private config, so it reads the contexts the app wrote there. The fake's words become the real ones: the machine
    `default` of a flow is the private profile, its context colima-<profile>; the fake's "colima answered" is just a docker that
    answers. `real_out` / `real_contains` replace `out` / `contains` when a flow gives them."""
    import shutil
    profile = environ["DESK_REAL_PROFILE"]
    path = os.pathsep.join(d for d in environ.get("PATH", "").split(os.pathsep) if not d.startswith("/tmp/dk-"))
    docker = shutil.which("docker", path=path)
    if not docker:
        raise StepFailure("the real docker is not on PATH")
    env = {k: v for k, v in environ.items() if k not in ("DOCKER_HOST", "DOCKER_CONTEXT")}
    real = {k: v for k, v in arg.items() if not k.startswith("real_")}
    for key in ("out", "contains"):
        if "real_" + key in arg:
            real[key] = arg["real_" + key]
        if key in real:
            value = str(real[key])
            if value == "colima answered":
                del real[key]; continue
            if value == "colima":
                value = "colima-" + profile
            real[key] = value.replace("/default/", f"/{profile}/")
    return docker, env, real


def seed_docker_context(arg, environ=None):
    """Writes a Docker context into the private DOCKER_CONFIG (meta.json under the sha256 of its name), optionally current."""
    import hashlib
    environ = os.environ if environ is None else environ
    folder = _private_docker_config(environ)
    name = str(arg["name"])
    meta = folder / "contexts" / "meta" / hashlib.sha256(name.encode()).hexdigest()
    meta.mkdir(parents=True, exist_ok=True)
    endpoint = f"unix://{folder}/{name}.sock"
    (meta / "meta.json").write_text(json.dumps({"Name": name, "Metadata": {}, "Endpoints": {"docker": {"Host": endpoint, "SkipTLSVerify": False}}}))
    if arg.get("current"):
        config_path = folder / "config.json"
        config = json.loads(config_path.read_text()) if config_path.exists() and config_path.read_text().strip() else {}
        config["currentContext"] = name
        config_path.write_text(json.dumps(config, indent=2))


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
