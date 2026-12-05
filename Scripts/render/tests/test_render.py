#!/usr/bin/env python3
"""Planted-defect proof for CastleUIRender: a surface that draws renders and passes, a blank one makes the run fail (exit 1) and is named.
   python3 -I Scripts/render/tests/test_render.py   (needs `swift build --product CastleUIRender` first; skipped with a note when it is not built)"""
import pathlib
import subprocess
import tempfile
import unittest

REPO = pathlib.Path(__file__).resolve().parents[3]
BIN = REPO / ".build/debug/CastleUIRender"


def render(*arguments):
    with tempfile.TemporaryDirectory() as out:
        done = subprocess.run([str(BIN), "--selftest", "--out", out, *arguments], capture_output=True, text=True, timeout=120)
        files = sorted(str(p.relative_to(out)) for p in pathlib.Path(out).rglob("*.png"))
        return done, files


@unittest.skipUnless(BIN.exists(), "CastleUIRender is not built: the planted-defect proof did NOT run")
class Render(unittest.TestCase):
    def test_drawing_surface_passes_in_both_appearances(self):
        done, files = render("--surface", "_selftest.draws")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(files, ["_selftest.draws/busy-20-dark-200x120.png", "_selftest.draws/busy-20-light-200x120.png"])

    def test_blank_surface_fails(self):
        done, _ = render("--surface", "_selftest.blank", "--appearance", "light")
        self.assertEqual(done.returncode, 1)
        self.assertIn("blank", done.stderr)

    def test_size_option(self):
        done, files = render("--surface", "_selftest.draws", "--appearance", "dark", "--size", "1040x680")
        self.assertEqual(files, ["_selftest.draws/busy-20-dark-1040x680.png"])

    def test_unknown_surface_fails(self):
        done, _ = render("--surface", "nope")
        self.assertEqual(done.returncode, 2)


if __name__ == "__main__":
    unittest.main(verbosity=2)
