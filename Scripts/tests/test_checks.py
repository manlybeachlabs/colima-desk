"""Unit tests of the gate scripts (planted findings must be found; the clean repo passes)."""
import pathlib
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = pathlib.Path(__file__).resolve().parent.parent
ROOT = SCRIPTS.parent


def run(*args):
    return subprocess.run([sys.executable, *map(str, args)], cwd=ROOT, capture_output=True, text=True)


class BrandTests(unittest.TestCase):
    def test_planted_words_fail(self):
        with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as f:
            f.write("host " + "q" + "mini1\npath /Users/" + "somebody/x\nmail a.b@" + "corp.io\n")
        r = run(SCRIPTS / "check-brand.py", f.name)
        self.assertEqual(r.returncode, 1, r.stdout)
        self.assertIn("private name", r.stdout)
        self.assertIn("private home path", r.stdout)
        self.assertIn("e-mail address", r.stdout)

    def test_castle_names_pass(self):
        with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as f:
            f.write("CastleDesign CastleButtonStyle /Users/<name>/x noreply@anthropic.com\n")
        self.assertEqual(run(SCRIPTS / "check-brand.py", f.name).returncode, 0)


class CleanTests(unittest.TestCase):
    def test_refuses_outside_and_tracked(self):
        self.assertEqual(run(SCRIPTS / "clean.py", "check", "/tmp/anything").returncode, 1)
        self.assertEqual(run(SCRIPTS / "clean.py", "check", "Cargo.toml").returncode, 1)
        self.assertEqual(run(SCRIPTS / "clean.py", "check", ".build/x").returncode, 0)


if __name__ == "__main__":
    unittest.main()
