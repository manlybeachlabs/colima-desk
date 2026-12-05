#!/usr/bin/env python3
"""Planted-defect proof for the UI runners: a good flow passes against a test app, a missing id and a wrong value fail.
   python3 -I Scripts/ui/tests/test_runners.py
Needs Accessibility permission for the process (skipped with a note, exit 0, when it is not granted: the proof did NOT run)."""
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
        for name in ("bad-missing-id", "bad-wrong-value"):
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


if __name__ == "__main__":
    unittest.main(verbosity=2)
