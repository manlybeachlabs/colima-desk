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


if __name__ == "__main__":
    unittest.main(verbosity=2)
