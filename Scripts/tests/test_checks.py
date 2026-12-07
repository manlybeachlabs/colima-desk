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
        self.assertEqual(run(SCRIPTS / "clean.py", "check", "Package.swift").returncode, 1)
        self.assertEqual(run(SCRIPTS / "clean.py", "check", ".build/x").returncode, 0)


class LayeringTests(unittest.TestCase):
    def test_planted_arrow_fails(self):
        package = {"targets": [
            {"name": "DeskEngine", "type": "regular", "dependencies": [{"byName": ["DeskBackend", None]}]},
        ]}
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            import json
            json.dump(package, f)
        r = run(SCRIPTS / "check-layering.py", "--package-json", f.name)
        self.assertEqual(r.returncode, 1, r.stdout)
        self.assertIn("DeskEngine: depends on DeskBackend", r.stdout)

    def test_unknown_target_fails(self):
        package = {"targets": [{"name": "Mystery", "type": "regular", "dependencies": []}]}
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            import json
            json.dump(package, f)
        r = run(SCRIPTS / "check-layering.py", "--package-json", f.name)
        self.assertEqual(r.returncode, 1)
        self.assertIn("no layering rule", r.stdout)


class PrefsGuardTests(unittest.TestCase):
    """Scripts/prefs-guard.sh fails on a new, changed or removed colima-desk preferences file (planted in a temp folder)."""

    def guard(self, mode, folder, snapshot):
        import subprocess
        return subprocess.run(["bash", str(SCRIPTS / "prefs-guard.sh"), mode, snapshot], capture_output=True, text=True, env={"PATH": "/usr/bin:/bin", "PREFS_DIR": folder})

    def test_new_changed_removed_fail_and_unrelated_passes(self):
        with tempfile.TemporaryDirectory() as tmp:
            prefs, snap = pathlib.Path(tmp) / "prefs", str(pathlib.Path(tmp) / "snap")
            prefs.mkdir()
            (prefs / "cx.castle.colima-desk.app.plist").write_text("a")
            self.assertEqual(self.guard("snapshot", str(prefs), snap).returncode, 0)
            (prefs / "com.other.plist").write_text("x")
            self.assertEqual(self.guard("check", str(prefs), snap).returncode, 0)
            (prefs / "cx.castle.colima-desk.test-1.plist").write_text("")
            self.assertEqual(self.guard("check", str(prefs), snap).returncode, 1)
            (prefs / "cx.castle.colima-desk.test-1.plist").unlink()
            (prefs / "cx.castle.colima-desk.test.plist").write_text("status item")   # the test app's own domain: watched too (ps-prefs)
            self.assertEqual(self.guard("check", str(prefs), snap).returncode, 1)
            (prefs / "cx.castle.colima-desk.test.plist").unlink()
            self.assertEqual(self.guard("check", str(prefs), snap).returncode, 0)
            (prefs / "cx.castle.colima-desk.app.plist").write_text("ab")
            self.assertEqual(self.guard("check", str(prefs), snap).returncode, 1)
            (prefs / "cx.castle.colima-desk.app.plist").unlink()
            self.assertEqual(self.guard("check", str(prefs), snap).returncode, 1)


class AppBundleTests(unittest.TestCase):
    """cdesk is an internal tool (docs/cdesk.md): build-app.sh never copies or signs it into the app, and keeps its own guard."""
    def test_build_app_ships_no_cdesk(self):
        script = (SCRIPTS / "build-app.sh").read_text()
        shipping = [line for line in script.splitlines()
                    if not line.lstrip().startswith("#") and "cdesk" in line and ("cp " in line or "codesign" in line or "ditto" in line)]
        self.assertEqual(shipping, [], "build-app.sh copies or signs cdesk into the app")
        self.assertIn('[[ "$shipped" == "ColimaDesk" ]]', script, "build-app.sh lost its Contents/MacOS guard")


if __name__ == "__main__":
    unittest.main()


class CaseNameTests(unittest.TestCase):
    def tree(self, tests):
        root = pathlib.Path(tempfile.mkdtemp())
        (root / "docs").mkdir()
        (root / "docs/test-cases-boats.md").write_text("Folders: FeatureBoatsTests\n| CASE-BOAT-1 | boats-S01 | x |\n| boats-S02 | y |\n| boats-sheet-S20 | z |\n")
        (root / "Tests/FeatureBoatsTests").mkdir(parents=True)
        (root / "Tests/FeatureBoatsTests/T.swift").write_text(tests)
        return root

    def test_accepted_forms_pass(self):
        root = self.tree("@Test func CASE_BOAT_1_a() {}\n@Test\nfunc S02_b() async {}\n@Test @MainActor func boats_sheet_S20_c() {}\nfunc testCASE_BOAT_1_d() {}\n")
        r = run(SCRIPTS / "check-case-test-names.py", "--root", root)
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assertIn("4 tests", r.stdout)

    def test_planted_names_fail(self):
        root = self.tree("@Test func S09_unknown() {}\n@Test func boats_sheet_S99_x() {}\n@Test func CASE_BOAT_7_x() {}\n@Test func plainName() {}\n")
        r = run(SCRIPTS / "check-case-test-names.py", "--root", root)
        self.assertEqual(r.returncode, 1, r.stdout)
        self.assertIn("FAILED (4)", r.stdout)


class CaseTestNameTests(unittest.TestCase):
    """Brief ids (`<spec>-S<nn>`) and CASE ids, `@Test` above or on the line; the backend folders are always linted."""

    def lint(self, swift):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            (root / "docs").mkdir()
            (root / "docs/test-cases-x.md").write_text("| CASE-BKD-01 | backend-S01 | a |\n| images-engine-S02 | b |\n")
            (root / "Tests/DeskEngineTests").mkdir(parents=True)
            (root / "Tests/DeskEngineTests/T.swift").write_text(swift)
            return run(SCRIPTS / "check-case-test-names.py", "--root", root)

    def test_known_ids_pass(self):
        r = self.lint("@Test func S01_a() {}\n@Test func images_engine_S02_b() {}\n@Test\nfunc CASE_BKD_01_c() {}\n@Test(\"CASE-BKD-01 d\") func e() {}\n")
        self.assertEqual(r.returncode, 0, r.stdout)

    def test_planted_names_fail(self):
        r = self.lint("@Test func plainName() {}\n@Test func images_engine_S09_x() {}\n@Test func CASE_BKD_99_y() {}\n")
        self.assertEqual(r.returncode, 1, r.stdout)
        self.assertIn("plainName: does not start with a case id", r.stdout)
        self.assertIn("unknown id images-engine-S09", r.stdout)
        self.assertIn("unknown id CASE-BKD-99", r.stdout)
