#!/usr/bin/env python3
"""Planted-defect proof of the Rust gate (Scripts/gate.sh --rust).

Builds a throwaway workspace in a temp copy of the repo's scripts and docs (the real crates and the vendored GPUI are not copied), shows that
the clean one ends GATE OK, then plants one defect at a time and shows that the gate fails with that defect's own message:
  (a) a clippy warning, (b) an AGPL dependency, (c) a wrong crate arrow, (d) a test with no case id.

  python3 Scripts/tests/test_gate_rust.py        # needs cargo and cargo-deny; a few minutes the first time
"""
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

REPO = pathlib.Path(__file__).resolve().parent.parent.parent
CARGO_BIN = str(pathlib.Path.home() / ".cargo" / "bin")


def manifest(name, license_="MIT", deps=()):
    lines = [f'[package]\nname = "{name}"\nversion = "0.0.0"\nedition = "2021"\nlicense = "{license_}"\npublish = false\n\n[dependencies]']
    lines += [f'{dep} = {{ path = "{path}" }}' for dep, path in deps]
    return "\n".join(lines) + "\n"


@unittest.skipUnless(shutil.which("cargo", path=CARGO_BIN + os.pathsep + os.environ["PATH"]), "cargo is not installed")
class GateRustTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.target = pathlib.Path(cls.tmp.name) / "target"   # one build cache for every copy

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def workspace(self):
        """A clean throwaway repo: desk_model, desk_fakes, desk_core, desk_state, each with one passing, case-named test."""
        root = pathlib.Path(tempfile.mkdtemp(dir=self.tmp.name, prefix="repo-"))
        ignore = shutil.ignore_patterns("__pycache__", ".build", "tmp")
        shutil.copytree(REPO / "Scripts", root / "Scripts", ignore=ignore)
        shutil.copytree(REPO / "docs", root / "docs")
        for table in (root / "docs").glob("test-cases-*.md"):   # the real tables name the real repo's tests; this throwaway repo has four
            table.write_text(re.sub(r"\bcase_[a-z0-9]+_\d+\w*", "gap_no_test", table.read_text()))
        for name in ("deny.toml", "rust-toolchain.toml", "README.md", "SECURITY.md", "CONTRIBUTING.md", "LICENSE", "THIRD-PARTY-NOTICES.md", "Package.swift"):   # the last five are only link targets of the docs
            shutil.copy(REPO / name, root / name)
        root_toml = (REPO / "Cargo.toml").read_text()
        (root / "apps").mkdir()   # the real repo keeps apps/ and crates/ with a .keep file; cargo fails on a glob folder that is missing or empty
        (root / "apps" / ".keep").write_text("")
        (root / "Cargo.toml").write_text(re.sub(r"\n\[patch\.crates-io\].*", "\n", root_toml, flags=re.S))
        for name, deps in (("desk_model", []), ("desk_fakes", [("desk_model", "../desk_model")]), ("desk_core", [("desk_model", "../desk_model")]),
                           ("desk_state", [("desk_model", "../desk_model")])):
            self.write(root, f"crates/{name}/Cargo.toml", manifest(name, deps=deps))
            self.write(root, f"crates/{name}/src/lib.rs",
                       "pub fn one() -> u32 {\n    1\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn case_about_01_one_is_one() {\n        assert_eq!(super::one(), 1);\n    }\n}\n")
        return root

    @staticmethod
    def write(root, rel, text):
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def gate(self, root):
        env = dict(os.environ, PATH=CARGO_BIN + os.pathsep + os.environ["PATH"], CARGO_TARGET_DIR=str(self.target), PYTHONDONTWRITEBYTECODE="1")
        run = subprocess.run(["bash", "Scripts/gate.sh", "--rust"], cwd=root, env=env, capture_output=True, text=True)
        return run.returncode, run.stdout + run.stderr

    def assert_fails(self, root, *messages):
        code, out = self.gate(root)
        self.assertNotEqual(code, 0, out[-2000:])
        self.assertNotIn("GATE OK", out)
        for message in messages:
            self.assertIn(message, out, out[-3000:])

    def test_clean_workspace_ends_gate_ok(self):
        code, out = self.gate(self.workspace())
        self.assertEqual(code, 0, out[-3000:])
        self.assertIn("GATE OK", out)

    def test_planted_clippy_warning(self):
        root = self.workspace()
        self.write(root, "crates/desk_model/src/lib.rs", "pub fn one(x: bool) -> u32 {\n    if x == true {\n        1\n    } else {\n        0\n    }\n}\n")
        self.assert_fails(root, "GATE FAILED: cargo clippy", "bool_comparison")

    def test_planted_agpl_dependency(self):
        root = self.workspace()
        self.write(root, "extra/agpl_dep/Cargo.toml", manifest("agpl_dep", license_="AGPL-3.0-only"))
        self.write(root, "extra/agpl_dep/src/lib.rs", "pub fn x() {}\n")
        self.write(root, "crates/desk_model/Cargo.toml", manifest("desk_model", deps=[("agpl_dep", "../../extra/agpl_dep")]))
        self.assert_fails(root, "GATE FAILED: cargo deny", "AGPL-3.0")

    def test_planted_wrong_crate_arrow(self):
        root = self.workspace()
        self.write(root, "crates/desk_fakes/Cargo.toml", manifest("desk_fakes", deps=[("desk_model", "../desk_model"), ("desk_core", "../desk_core")]))
        self.assert_fails(root, "GATE FAILED: crate layering", "wrong crate arrow: desk_fakes depends on desk_core")

    def test_planted_test_without_case_id(self):
        root = self.workspace()
        self.write(root, "crates/desk_state/src/lib.rs", "#[cfg(test)]\nmod tests {\n    #[test]\n    fn adds_two() {\n        assert_eq!(1 + 1, 2);\n    }\n}\n")
        self.assert_fails(root, "GATE FAILED: case ids in Rust test names", "adds_two: test has no case id")

    def test_planted_case_table_row_naming_a_missing_test(self):
        root = self.workspace()
        table = root / "docs" / "test-cases-about.md"
        table.write_text(table.read_text() + "\n| CASE-ABOUT-99 | a row | P2 | `case_about_99_no_such_test` |\n")
        self.assert_fails(root, "GATE FAILED: case tables name real Rust tests", "case_about_99_no_such_test` is no test fn")


if __name__ == "__main__":
    unittest.main(verbosity=2)
