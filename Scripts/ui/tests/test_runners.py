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


if __name__ == "__main__":
    unittest.main(verbosity=2)
