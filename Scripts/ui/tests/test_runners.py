#!/usr/bin/env python3
"""Planted-defect proof for the UI runners: a good flow passes against a test app, a missing id, a wrong value and a press_clears whose rows stay (or were never there) fail.
   python3 -I Scripts/ui/tests/test_runners.py
Needs Accessibility permission for the process (skipped with a note, exit 0, when it is not granted: the proof did NOT run)."""
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import axlib  # noqa: E402
import smoke  # noqa: E402

BIN = axlib.REPO / "tmp" / "bin" / "axtestapp"


def build_app():
    if not BIN.exists() or BIN.stat().st_mtime < (HERE / "AXTestApp.swift").stat().st_mtime:
        BIN.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run(["swiftc", "-o", str(BIN), str(HERE / "AXTestApp.swift")], check=True, capture_output=True)


def run_smoke(flows):
    with tempfile.TemporaryDirectory() as logs:
        return smoke.main(["--app", str(BIN), "--flows", str(HERE / flows), "--timeout", "2", "--log-dir", logs])


class Runners(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if not axlib.trusted():
            raise unittest.SkipTest("Accessibility is not granted: the planted-defect proof did NOT run")
        build_app()

    def test_good_flow_passes(self):
        self.assertEqual(run_smoke("flows-good"), 0)

    def test_missing_id_fails(self):
        self.assertEqual(run_smoke("flows-bad"), 1)   # both bad flows run; the run fails

    def test_each_defect_fails_alone(self):
        for name in ("bad-missing-id", "bad-wrong-value", "bad-press-clears-stays", "bad-press-clears-nothing", "bad-flash", "bad-never", "bad-menu-items", "bad-frame-offset"):
            with tempfile.TemporaryDirectory() as logs:
                code = smoke.main(["--app", str(BIN), "--flows", str(HERE / "flows-bad"), "--only", name, "--timeout", "2", "--log-dir", logs])
            self.assertEqual(code, 1, name)

    def test_parser(self):
        flow = axlib.parse_flow("name: x\neach: [a, b]\nsteps:\n  - press: id-{item}\n  - set: {id: f, value: 'a, b'}\n")
        self.assertEqual(len(axlib.expand(flow)), 4)
        self.assertEqual(flow["steps"][1]["set"]["value"], "a, b")

    def test_fake_colima_refuses_a_path_outside_the_private_env(self):
        with self.assertRaises(axlib.StepFailure):
            axlib.fake_colima("list", {"COLIMA_PATH": "/usr/local/bin/colima"})
        with self.assertRaises(axlib.StepFailure):
            axlib.fake_colima("list", {})


class QuitSteps(unittest.TestCase):
    """expect_setting and expect_app_ended (menubar-S36 flows), no window needed."""

    def test_expect_setting_reads_the_private_suite_and_refuses_any_other(self):
        import json
        import plistlib
        home = tempfile.mkdtemp(prefix="dk-", dir="/tmp")
        os.makedirs(f"{home}/settings")
        suite = f"{home}/settings/desk"
        with self.assertRaises(axlib.StepFailure):
            axlib.expect_setting(suite, "quitWithMachinesRunning", "keepRunning", seconds=0)   # no file yet
        axlib.expect_setting(suite, "quitWithMachinesRunning", "ask", seconds=0, missing="ask")
        pathlib.Path(suite + ".plist").write_bytes(plistlib.dumps({"settings.v1": json.dumps({"quitWithMachinesRunning": "keepRunning"}).encode()}))
        axlib.expect_setting(suite, "quitWithMachinesRunning", "keepRunning", seconds=0)
        with self.assertRaises(axlib.StepFailure):
            axlib.expect_setting(suite, "quitWithMachinesRunning", "stop", seconds=0)
        for other in (None, "", "cx.castle.colima-desk", os.path.expanduser("~/Library/Preferences/x/settings/desk")):
            with self.assertRaises(axlib.StepFailure):
                axlib.expect_setting(other, "quitWithMachinesRunning", "keepRunning", seconds=0)
        pathlib.Path(suite + ".plist").unlink()
        os.rmdir(f"{home}/settings")
        os.rmdir(home)

    def test_expect_app_ended(self):
        child = subprocess.Popen(["sleep", "0.3"])
        axlib.Driver(child.pid, timeout=5).run_step({"expect_app_ended": 5})   # an ended, unreaped child counts as ended
        child.wait()
        running = subprocess.Popen(["sleep", "30"])
        try:
            with self.assertRaises(axlib.StepFailure):
                axlib.Driver(running.pid).run_step({"expect_app_ended": 0.3})
        finally:
            running.kill()
            running.wait()


class FlowFiles(unittest.TestCase):
    def test_every_step_reads_as_one_verb(self):
        # The step parser is line based: a step map written over two lines becomes a second key and the runner cannot run it.
        for path in sorted((axlib.REPO / "Scripts" / "ui" / "flows").glob("*.yaml")):
            for index, step in enumerate(axlib.load_flow(path)["steps"], 1):
                verbs = [key for key in step if key != "real"]
                self.assertEqual(len(verbs), 1, f"{path.name} step {index}: {sorted(step)} (write the step on one line)")


class LiveKeys(unittest.TestCase):
    """The one design of the live flow keys (no window needed)."""

    def flow(self, text):
        return axlib.parse_flow("name: x\n" + text + "steps:\n  - expect: a\n")

    def test_live_scenario_defaults_to_the_flow_scenario(self):
        self.assertEqual(smoke.live_scenarios(self.flow("")), ["busy-20"])
        self.assertEqual(smoke.live_scenarios(self.flow("scenario: empty\n")), ["empty"])
        self.assertEqual(smoke.live_scenarios(self.flow("scenario: busy-20\nlive_scenario: \"busy-20, k8s-on\"\n")), ["busy-20", "k8s-on"])

    def test_live_run_over_another_scenario_skips(self):
        flow = self.flow("scenario: error\n")
        self.assertIsNone(smoke.skip_reason(flow, True, "error"))
        self.assertIn("error", smoke.skip_reason(flow, True, "busy-20"))
        self.assertIsNone(smoke.skip_reason(flow, True, "busy-20", forced=True))
        self.assertIsNone(smoke.skip_reason(flow, False, ""))   # the in-memory world: the flow's own scenario

    def test_live_false_needs_its_reason_and_live_only_skips_on_fake(self):
        self.assertIn("ids differ", smoke.skip_reason(self.flow("live: false\nlive_note: ids differ\n"), True, ""))
        self.assertIn("no reason", smoke.skip_reason(self.flow("live: false\n"), True, ""))
        self.assertIn("no slow ops", smoke.skip_reason(self.flow("live_only: no slow ops\n"), False, ""))
        self.assertIn("live backend only", smoke.skip_reason(self.flow("live_only: true\n"), False, ""))
        self.assertIsNone(smoke.skip_reason(self.flow("live_only: true\n"), True, "busy-20"))

    def test_flows_that_change_the_world_get_their_own_env(self):
        self.assertFalse(smoke.changes_world(self.flow("")))
        self.assertTrue(smoke.changes_world(axlib.parse_flow("name: x\nsteps:\n  - fake_colima: stop default\n")))
        self.assertTrue(smoke.changes_world(self.flow("live_env: {FAKE_COLIMA_SPEED: real}\n")))
        self.assertTrue(smoke.changes_world(self.flow("live_isolated: it stops the machine\n")))

    def test_timeout_is_the_longer_one(self):
        self.assertEqual(smoke.flow_timeout(self.flow("timeout: 30\n"), 8), 30)
        self.assertEqual(smoke.flow_timeout(self.flow(""), 8), 8)
        self.assertEqual(smoke.flow_timeout(self.flow("timeout: 1\n"), 2), 2)

    def test_every_real_flow_is_planned(self):
        files = smoke.flow_files(axlib.REPO / "Scripts/ui/flows", ())
        plan = smoke.live_plan(files)
        self.assertEqual(len(plan), len(files))
        for line in plan:
            kind = line.split()[0]
            if kind != "skip":
                self.assertIn(line.split()[1], ("shared", "own"), line)
        for file in files:   # one design: the keys of the merged branches that it replaced are gone
            flow = axlib.load_flow(file)
            self.assertNotIn("fake", flow, f"{file.name}: `fake: false` is `live_only: <reason>`")
            self.assertNotIn("host", [verb for step in flow["steps"] if isinstance(step, dict) for verb in step], f"{file.name}: `host:` is `fake_colima:`")
            self.assertNotIn("colima", [verb for step in flow["steps"] if isinstance(step, dict) for verb in step], file.name)
            if flow.get("live") is False:
                self.assertTrue(flow.get("live_note"), f"{file.name}: live: false needs live_note")

    def test_fake_colima_step_refuses_outside_the_private_env(self):
        with self.assertRaises(axlib.StepFailure):
            axlib.fake_colima("stop default", {"COLIMA_PATH": "/opt/homebrew/bin/colima"})


class RenderHelp(unittest.TestCase):
    def test_help_prints_usage_and_does_not_render(self):
        binary = axlib.REPO / ".build" / "debug" / "CastleUIRender"
        if not binary.exists():
            self.skipTest("CastleUIRender is not built")
        with tempfile.TemporaryDirectory() as out:
            done = subprocess.run([str(binary), "--help", "--out", out], capture_output=True, text=True, timeout=60)
            self.assertEqual(done.returncode, 0)
            self.assertIn("Usage:", done.stdout)
            for option in ("--surface", "--scenario", "--appearance", "--size", "--out", "--list"):
                self.assertIn(option, done.stdout)
            self.assertEqual(list(pathlib.Path(out).iterdir()), [], "--help renders nothing")


class TestBundleId(unittest.TestCase):
    """D-036: a run launches only an .app with the test id of build-app.sh; the real id (--release-id) is refused before any launch."""

    def bundle(self, root, bundle_id):
        import plistlib
        app = pathlib.Path(root) / f"{bundle_id or 'none'}" / "Colima Desk.app"
        (app / "Contents").mkdir(parents=True)
        if bundle_id is not None:
            (app / "Contents" / "Info.plist").write_bytes(plistlib.dumps({"CFBundleIdentifier": bundle_id, "CFBundleExecutable": "ColimaDesk"}))
        return app

    def test_only_the_test_id_is_launched(self):
        with tempfile.TemporaryDirectory() as root:
            self.assertIsNone(smoke.bundle_id_problem(self.bundle(root, "cx.castle.colima-desk.test")))
            self.assertIn("not the test id", smoke.bundle_id_problem(self.bundle(root, "cx.castle.colima-desk.app")))
            self.assertIn("not the test id", smoke.bundle_id_problem(self.bundle(root, "cx.castle.colima-desk")))
            self.assertIn("no readable Info.plist", smoke.bundle_id_problem(self.bundle(root, None)))
            self.assertIsNone(smoke.bundle_id_problem(pathlib.Path(root) / "bare-binary"))

    def test_build_app_defaults_to_the_test_id(self):
        script = (axlib.REPO / "Scripts/build-app.sh").read_text()
        self.assertIn('APP_ID="cx.castle.colima-desk.test"', script)
        self.assertIn('--release-id) APP_ID="cx.castle.colima-desk.app"', script)


class PrefsGuard(unittest.TestCase):
    """ps-prefs: smoke.py and live-all.sh end with Scripts/prefs-guard.sh's check; the test app's own domain counts like any other."""

    def test_smoke_fails_on_a_new_or_changed_colima_desk_file(self):
        with tempfile.TemporaryDirectory() as prefs:
            old = os.environ.get("PREFS_DIR")
            os.environ["PREFS_DIR"] = prefs
            try:
                self.assertIsNone(smoke.prefs_problem(smoke.prefs_snapshot()))
                snapshot = smoke.prefs_snapshot()
                (pathlib.Path(prefs) / "com.other.plist").write_text("x")
                (pathlib.Path(prefs) / "cx.castle.colima-desk.test.plist").write_text("logsTextSize")
                self.assertIn("cx.castle.colima-desk.test.plist", smoke.prefs_problem(snapshot))
                snapshot = smoke.prefs_snapshot()
                (pathlib.Path(prefs) / "cx.castle.colima-desk.test.plist").write_text("NSStatusItem VisibleCC Item-0")
                self.assertIn("cx.castle.colima-desk.test.plist", smoke.prefs_problem(snapshot))
            finally:
                if old is None:
                    os.environ.pop("PREFS_DIR", None)
                else:
                    os.environ["PREFS_DIR"] = old

    def test_runners_end_with_the_guard(self):
        live_all = (axlib.REPO / "Scripts/ui/live-all.sh").read_text()
        self.assertIn("prefs-guard.sh snapshot", live_all)
        self.assertIn("prefs-guard.sh check", live_all)
        self.assertIn("prefs_problem(prefs_before)", (axlib.REPO / "Scripts/ui/smoke.py").read_text())


class RealEnv(unittest.TestCase):
    """Phase M4r: smoke.py accepts --backend live over the real tools only in a private home of Scripts/real/env.sh; everything else is refused as before."""
    HOME = "/tmp/dk-real-zt1"

    def good(self, **change):
        env = {"DESK_REAL_HOME": self.HOME, "COLIMA_HOME": f"{self.HOME}/colima", "LIMA_HOME": f"{self.HOME}/colima/_lima", "DOCKER_CONFIG": f"{self.HOME}/docker",
               "KUBECONFIG": f"{self.HOME}/kube/config", "HOME": f"{self.HOME}/home", "DESK_REAL_PROFILE": "cdesk-m4r-zt1",
               "DESK_SETTINGS_SUITE": f"{self.HOME}/settings/desk", "COLIMA_PATH": "/opt/homebrew/bin/colima"}
        env.update(change)
        return {k: v for k, v in env.items() if v is not None}

    def main_with(self, env):
        saved = dict(os.environ)
        try:
            os.environ.clear(); os.environ.update(env)
            return smoke.main(["--backend", "live", "--app", "/nonexistent/app", "--flows", str(HERE / "flows-good")])
        finally:
            os.environ.clear(); os.environ.update(saved)

    def test_the_private_real_env_is_accepted(self):
        self.assertIsNone(smoke.real_env_problem(self.good()))
        self.assertTrue(axlib.real_run(self.good()))

    def test_every_other_real_env_is_refused(self):
        bad = {
            "home outside dk-real": {"DESK_REAL_HOME": "/var/empty/x", "COLIMA_HOME": "/var/empty/x/colima"},
            "the owner's colima home": {"COLIMA_HOME": os.path.expanduser("~/.colima")},
            "the owner's HOME": {"HOME": os.path.expanduser("~")},
            "the owner's docker config": {"DOCKER_CONFIG": os.path.expanduser("~/.docker")},
            "the owner's kube config": {"KUBECONFIG": os.path.expanduser("~/.kube/config")},
            "profile default": {"DESK_REAL_PROFILE": "default"},
            "no settings suite": {"DESK_SETTINGS_SUITE": None},
            "a preferences domain as suite": {"DESK_SETTINGS_SUITE": "cx.castle.colima-desk.test-real-zt1"},
        }
        for name, change in bad.items():
            with self.subTest(name):
                self.assertIsNotNone(smoke.real_env_problem(self.good(**change)))
                if change.get("DESK_REAL_HOME", self.HOME).startswith("/tmp/dk-real-"):
                    self.assertEqual(self.main_with(self.good(**change)), 3)

    def test_without_a_real_home_the_fake_guard_still_refuses_a_real_colima(self):
        env = self.good(DESK_REAL_HOME=None)
        self.assertFalse(axlib.real_run(env))
        self.assertEqual(self.main_with(env), 3)

    def test_real_steps_map_the_machine_and_drop_real_skip(self):
        flow = {"name": "x", "steps": [{"expect": "machines-row-default"}, {"expect": "kubernetes-row-default/redis-0"},
                                        {"press": "machines-row-work", "real": "skip"}, {"expect_value": {"id": "monitor-row-machine-default", "value": "default"}}]}
        real = [s for _, s in axlib.expand(flow, self.good())]
        self.assertEqual(real, [{"expect": "machines-row-cdesk-m4r-zt1"}, {"expect": "kubernetes-row-default/redis-0"},
                                {"expect_value": {"id": "monitor-row-machine-cdesk-m4r-zt1", "value": "default"}}])
        created = {"name": "y", "steps": [{"set": {"id": "machines-sheet-name-field", "value": "work-2"}}, {"expect": "machines-row-work-2"},
                                           {"expect_value": {"id": "toast", "contains": "Created work-2"}}, {"expect": "machines-row-work"}]}
        self.assertEqual([s for _, s in axlib.expand(created, self.good())],
                         [{"set": {"id": "machines-sheet-name-field", "value": "cdesk-m4r-zt1-2"}}, {"expect": "machines-row-cdesk-m4r-zt1-2"},
                          {"expect_value": {"id": "toast", "contains": "Created cdesk-m4r-zt1-2"}}, {"expect": "machines-row-work"}])
        self.assertEqual([s for _, s in axlib.expand(created, {})][0]["set"]["value"], "work-2")
        fake = [s for _, s in axlib.expand(flow, {})]
        self.assertEqual(len(fake), 4)
        self.assertEqual(fake[2], {"press": "machines-row-work"})

    def test_a_flow_that_creates_default_keeps_default_on_the_real_tools(self):
        # machines-create-default presses Create Default Machine: the app makes `default` in the private home, so its ids stay `default`
        # (mapping them to the private profile failed the flow on live-all.sh --real).
        flow = {"name": "machines-create-default", "steps": [{"press": "machines-empty-create"}, {"expect": "machines-row-default"},
                                                             {"expect_value": {"id": "machines-detail-name", "value": "default"}}]}
        self.assertTrue(axlib.creates_default(flow))
        self.assertEqual([s for _, s in axlib.expand(flow, self.good())], flow["steps"])
        marked = {"name": "z", "real_ids": "keep-default", "steps": [{"expect": "machines-row-default"}]}
        self.assertEqual([s for _, s in axlib.expand(marked, self.good())], [{"expect": "machines-row-default"}])
        other = {"name": "w", "steps": [{"press": "machines-new"}, {"expect": "machines-row-default"}]}
        self.assertFalse(axlib.creates_default(other))
        self.assertEqual([s for _, s in axlib.expand(other, self.good())][1], {"expect": "machines-row-cdesk-m4r-zt1"})
        # the flow file itself
        real_flow = axlib.load_flow(axlib.REPO / "Scripts/ui/flows/machines-create-default.yaml")
        self.assertTrue(axlib.creates_default(real_flow))
        self.assertIn({"expect": "machines-row-default"}, [s for _, s in axlib.expand(real_flow, self.good())])


if __name__ == "__main__":
    unittest.main(verbosity=2)
