#!/usr/bin/env python3
"""Planted-defect proof for Scripts/e2e/cli_flow.py: python3 -I Scripts/e2e/tests/test_cli_flow.py"""
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import cli_flow  # noqa: E402


def run(flow):
    with tempfile.TemporaryDirectory() as logs:
        return cli_flow.main([flow, "--cdesk", str(HERE / "fake-cdesk"), "--fake-colima", "/nonexistent", "--flows", str(HERE / "flows"), "--log-dir", logs])


class CliFlow(unittest.TestCase):
    def test_good(self):
        self.assertEqual(run("good"), 0)

    def test_wrong_json_value_fails(self):
        self.assertEqual(run("bad-json"), 1)

    def test_missing_json_path_fails(self):
        self.assertEqual(run("bad-path"), 1)

    def test_the_reasons_are_the_planted_defects(self):
        out = '[{"name": "default"}]'
        self.assertEqual(cli_flow.check_step({"expect_json": {"[0].name": "default"}}, 0, out, ""), [])
        self.assertIn("is 'default', expected 'wrong'", cli_flow.check_step({"expect_json": {"[0].name": "wrong"}}, 0, out, "")[0])
        self.assertIn("is missing", cli_flow.check_step({"expect_json": {"[5].name": "x"}}, 0, out, "")[0])
        self.assertIn("not JSON", cli_flow.check_step({"expect_json": {"": 1}}, 0, "oops", "")[0])
        self.assertIn("exit 1", cli_flow.check_step({}, 1, out, "")[0])

    def test_stdout_count(self):
        self.assertEqual(cli_flow.check_step({"expect_stdout_count": {"bin": 1}}, 0, "bin\nsh\n", ""), [])
        self.assertIn("expected 1", cli_flow.check_step({"expect_stdout_count": {"bin\n": 1}}, 0, "bin\nbin\n", "")[0])

    def test_missing_binary_is_not_a_pass(self):
        with tempfile.TemporaryDirectory() as logs:
            self.assertEqual(cli_flow.main(["good", "--cdesk", "/nonexistent", "--flows", str(HERE / "flows"), "--log-dir", logs]), 3)


class RealSteps(unittest.TestCase):
    """Phase M4r: a cdesk flow of the fake's world on the real tools (one VM, the private profile)."""
    P = "cdesk-m4r-zt1"

    def steps(self, steps):
        return cli_flow.real_steps({"name": "x", "steps": steps}, self.P)

    def test_default_as_a_machine_is_the_profile_and_dockers_default_context_stays(self):
        out = self.steps([
            {"run": ["--json", "machines", "stop", "default"], "expect_json": {"data[0].name": "default"}},
            {"run": ["containers", "ls", "-m", "default"]},
            {"run": ["--json", "context", "use", "default"], "expect_json": {"data.docker": "colima"}},
            {"run": ["--json", "context", "show"], "expect_json": {"data.dockerCurrent": "default"}},
        ])
        self.assertEqual(out[0]["run"], ["--json", "machines", "stop", self.P])
        self.assertEqual(out[0]["expect_json"], {"data[0].name": self.P})
        self.assertEqual(out[1]["run"], ["containers", "ls", "-m", self.P])
        self.assertEqual(out[2]["expect_json"], {"data.docker": f"colima-{self.P}"})
        self.assertEqual(out[3]["expect_json"], {"data.dockerCurrent": "default"})

    def test_work_fake_failures_and_real_skip_are_left_out_and_real_keys_replace(self):
        out = self.steps([
            {"run": ["machines", "start", "work"]},
            {"run": ["machines", "stop", "x"], "env": {"FAKE_COLIMA_FAIL": "stop:boom"}},
            {"run": ["kube", "logs", "web-1"], "real": "skip"},
            {"run": ["images", "ls"], "expect_json": {"data[0].tags[0]": "a"}, "real_expect_json": {"ok": True}},
        ])
        self.assertEqual(len(out), 1)
        self.assertEqual(out[0]["expect_json"], {"ok": True})

    def test_a_created_machine_is_a_numbered_profile_but_a_refused_name_stays(self):
        out = self.steps([
            {"run": ["--json", "machines", "create", "scratch", "--cpus", "2"], "expect_json": {"data.action": "created"}},
            {"run": ["--json", "machines", "status", "scratch"], "expect_json": {"data.machine.name": "scratch"}},
            {"run": ["--json", "machines", "create", "Default"], "expect_exit": 1},
            {"run": ["machines", "create", "viewer"], "expect_stdout_contains": ["Created viewer"]},
        ])
        self.assertEqual(out[0]["run"][3], f"{self.P}-2")
        self.assertEqual(out[1]["expect_json"], {"data.machine.name": f"{self.P}-2"})
        self.assertEqual(out[2]["run"][3], "Default")
        self.assertEqual(out[3]["expect_stdout_contains"], [f"Created {self.P}-3"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
