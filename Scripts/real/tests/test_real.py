#!/usr/bin/env python3
"""Proof for Scripts/real (phase M4r) without the real tools: python3 -I Scripts/real/tests/test_real.py
Stub colima, docker, kubectl and limactl (first on PATH, they only log their environment and argv) stand in for the real ones; HOME of the owner is a temp folder.
Asserts: every call carries the private home and profile, colima start has --activate=false and the small resources, env.sh refuses each bad case, down.sh compares the owner's state."""
import os
import pathlib
import secrets
import shutil
import subprocess
import tempfile
import unittest

REAL = pathlib.Path(__file__).resolve().parents[1]
STUB = '#!/bin/bash\nprintf \'%s\\tCOLIMA_HOME=%s\\tLIMA_HOME=%s\\tDOCKER_CONFIG=%s\\tDOCKER_HOST=%s\\tKUBECONFIG=%s\\tHOME=%s\\t--\\t%s\\n\' "$(basename "$0")" "${COLIMA_HOME-}" "${LIMA_HOME-}" "${DOCKER_CONFIG-}" "${DOCKER_HOST-}" "${KUBECONFIG-}" "${HOME-}" "$*" >> "$STUB_LOG"\nexit 0\n'
PROFILE_PREFIX = "cdesk-m4r-"


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="realtest"))
        self.bin = self.tmp / "bin"
        self.bin.mkdir()
        self.log = self.tmp / "calls.log"
        self.log.touch()
        for tool in ("colima", "docker", "kubectl", "limactl"):
            (self.bin / tool).write_text(STUB)
            (self.bin / tool).chmod(0o755)
        self.owner = self.tmp / "owner"
        (self.owner / ".docker").mkdir(parents=True)
        (self.owner / ".docker/config.json").write_text('{"currentContext": "owner-ctx"}\n')
        (self.owner / ".kube").mkdir()
        (self.owner / ".kube/config").write_text("owner kube\n")
        self.id = "t" + secrets.token_hex(3)
        self.home = pathlib.Path(f"/tmp/dk-real-{self.id}")
        self.addCleanup(self.cleanup)

    def cleanup(self):
        self.script("down.sh", self.id)
        shutil.rmtree(self.tmp, ignore_errors=True)

    def env(self, **extra):
        env = {"PATH": f"{self.bin}:/usr/bin:/bin", "HOME": str(self.owner), "DESK_REAL_OWNER_HOME": str(self.owner), "DESK_REAL_NO_BREW": "1",
               "DESK_REAL_WAIT": "0", "STUB_LOG": str(self.log), "DESK_REAL_NO_SHARED_CACHE": "1"}
        env.update(extra)
        return env

    def script(self, name, *args, **extra):
        return subprocess.run(["bash", str(REAL / name), *args], capture_output=True, text=True, env=self.env(**extra), timeout=60)

    def calls(self):
        out = []
        for line in self.log.read_text().splitlines():
            fields = line.split("\t")
            out.append({"tool": fields[0], "vars": dict(f.split("=", 1) for f in fields[1:7]), "argv": fields[8].split() if len(fields) > 8 else []})
        return out


class Refusals(Base):
    def refused(self, scenario="busy-20", **extra):
        done = self.script("env.sh", self.id, scenario, **extra)
        self.assertNotEqual(done.returncode, 0, done.stdout)
        self.assertIn("REFUSED", done.stderr)
        return done

    def test_good_case_prints_the_private_exports(self):
        done = self.script("env.sh", self.id)
        self.assertEqual(done.returncode, 0, done.stderr)
        for want in (f"'{self.home}/colima'", f"'{self.home}/colima/_lima'", f"'{self.home}/docker'",
                     f"'{self.home}/kube/config'", f"HOME='{self.home}/home'", "DESK_NO_DEFAULT_COLIMA=1", f"DESK_SETTINGS_SUITE='{self.home}/settings/desk'", "--activate=false --cpus 2 --memory 2 --disk 10 --runtime docker'",
                     f"DESK_REAL_PROFILE='{PROFILE_PREFIX}{self.id}'", f"COLIMA_PATH='{self.bin}/colima'"):
            self.assertIn(want, done.stdout)
        config = (self.home / "docker/config.json").read_text()
        self.assertNotIn("credsStore", config)
        self.assertNotIn("credHelpers", config)

    def test_refuses_a_home_outside_dk_real(self):
        self.assertIn("not under /tmp/dk-real-", self.refused(DESK_REAL_HOME="/tmp/elsewhere-" + self.id).stderr)

    def test_refuses_the_default_profile(self):
        self.assertIn("default", self.refused(DESK_REAL_PROFILE="default").stderr)

    def test_refuses_a_profile_without_the_prefix(self):
        self.refused(DESK_REAL_PROFILE="work")

    def test_refuses_a_profile_that_exists_in_the_owner_colima_folder(self):
        (self.owner / ".colima" / f"{PROFILE_PREFIX}{self.id}").mkdir(parents=True)
        self.assertIn("already exists", self.refused().stderr)

    def test_refuses_a_profile_that_exists_as_a_lima_instance(self):
        (self.owner / ".colima/_lima" / f"colima-{PROFILE_PREFIX}{self.id}").mkdir(parents=True)
        self.assertIn("already exists", self.refused().stderr)

    def test_refuses_when_docker_config_is_the_owners_docker_folder(self):
        self.home.mkdir()
        os.symlink(self.owner / ".docker", self.home / "docker")
        self.assertIn("owner's ~/.docker", self.refused().stderr)

    def test_refuses_a_symbolic_link_as_home(self):
        os.symlink(self.owner, self.home)
        self.assertIn("symbolic link", self.refused().stderr)
        os.unlink(self.home)

    def test_refuses_each_missing_binary(self):
        for tool in ("colima", "limactl", "docker"):
            (self.bin / tool).rename(self.bin / f"{tool}.off")
            self.assertIn(f"binary {tool} not found", self.refused().stderr)
            (self.bin / f"{tool}.off").rename(self.bin / tool)

    def test_kubectl_is_needed_for_k8s_on_only(self):
        (self.bin / "kubectl").unlink()
        self.assertEqual(self.script("env.sh", self.id, "busy-20").returncode, 0)
        self.assertIn("binary kubectl not found", self.refused("k8s-on").stderr)

    def test_never_picks_a_fake_from_a_dk_folder(self):
        fake = pathlib.Path(f"/tmp/dk-fakecheck-{self.id}/bin")
        fake.mkdir(parents=True)
        self.addCleanup(shutil.rmtree, fake.parent, True)
        (self.bin / "colima").unlink()
        (fake / "colima").write_text(STUB)
        (fake / "colima").chmod(0o755)
        self.assertIn("binary colima not found", self.refused(PATH=f"{fake}:{self.bin}:/usr/bin:/bin").stderr)

    def test_refuses_a_bad_id(self):
        done = self.script("env.sh", "../x")
        self.assertEqual(done.returncode, 2)

    def test_no_binary_is_run_by_env_sh(self):
        self.script("env.sh", self.id, "k8s-on")
        self.assertEqual(self.log.read_text(), "")


class Calls(Base):
    def run_scenario(self, scenario):
        seed = self.script("seed.sh", self.id, scenario)
        self.assertEqual(seed.returncode, 0, seed.stderr)
        down = self.script("down.sh", self.id)
        self.assertEqual(down.returncode, 0, down.stderr)
        self.assertFalse(self.home.exists())
        return self.calls()

    def check_private(self, calls):
        profile = PROFILE_PREFIX + self.id
        self.assertTrue(calls)
        for call in calls:
            self.assertNotIn("default", call["argv"], call)
            self.assertEqual(call["vars"]["HOME"], f"{self.home}/home", call)   # never the owner's home: Colima writes ~/.kube and contexts there
            if call["tool"] == "colima":
                self.assertEqual(call["vars"]["COLIMA_HOME"], f"{self.home}/colima", call)
                self.assertEqual(call["vars"]["LIMA_HOME"], f"{self.home}/colima/_lima", call)
                self.assertEqual(call["argv"][call["argv"].index("--profile") + 1], profile, call)
                if call["argv"][0] == "start":
                    self.assertIn("--activate=false", call["argv"])
                    self.assertEqual(call["argv"][call["argv"].index("--cpus") + 1], "2")
                    self.assertEqual(call["argv"][call["argv"].index("--memory") + 1], "2")
                    self.assertEqual(call["argv"][call["argv"].index("--disk") + 1], "10")
            elif call["tool"] == "docker":
                self.assertEqual(call["vars"]["DOCKER_HOST"], f"unix://{self.home}/colima/{profile}/docker.sock", call)
                self.assertEqual(call["vars"]["DOCKER_CONFIG"], f"{self.home}/docker", call)
            elif call["tool"] == "kubectl":
                self.assertEqual(call["vars"]["KUBECONFIG"], f"{self.home}/kube/config", call)
                self.assertEqual(call["argv"][call["argv"].index("--context") + 1], f"colima-{profile}", call)
                self.assertEqual(call["argv"][call["argv"].index("--kubeconfig") + 1], f"{self.home}/kube/config", call)
            else:
                self.fail(f"unexpected tool {call}")

    def test_every_scenario_only_touches_the_private_machine(self):
        for scenario in ("busy-20", "compose-3", "k8s-on", "all-stopped", "empty"):
            with self.subTest(scenario=scenario):
                self.log.write_text("")
                calls = self.run_scenario(scenario)
                self.check_private(calls)
                starts = [c for c in calls if c["tool"] == "colima" and c["argv"][0] == "start"]
                self.assertEqual(len(starts), 0 if scenario == "empty" else 1)
                for start in starts:
                    self.assertEqual("--kubernetes" in start["argv"], scenario == "k8s-on")
                # down: stop and delete, once each, with force
                for verb in (["stop"], ["delete"]):
                    downs = [c for c in calls if c["tool"] == "colima" and c["argv"][0] == verb[0] and "--force" in c["argv"]]
                    self.assertEqual(len(downs), 1, (scenario, verb))

    def test_busy_20_makes_twenty_containers_and_compose_has_its_label(self):
        self.script("seed.sh", self.id, "busy-20")
        runs = [c for c in self.calls() if c["tool"] == "docker" and c["argv"][:1] in (["run"], ["create"]) and "desk-image-base" not in c["argv"]]
        self.assertEqual(len(runs), 20)
        self.log.write_text("")
        self.script("down.sh", self.id)
        self.script("seed.sh", self.id, "compose-3")
        labelled = [c for c in self.calls() if c["tool"] == "docker" and "com.docker.compose.project=desk-compose" in c["argv"]]
        self.assertEqual(len(labelled), 0)
        projects = [c for c in self.calls() if c["tool"] == "docker" and c["argv"][:1] in (["run"], ["create"]) and any(a.startswith("com.docker.compose.project=") for a in c["argv"])]
        self.assertEqual(len(projects), 14)   # shop, blog, metrics as in the fake's compose-3

    def test_busy_20_uses_the_fake_names_and_pulls_one_small_image(self):
        self.script("seed.sh", self.id, "busy-20")
        docker = [c for c in self.calls() if c["tool"] == "docker"]
        names = {c["argv"][c["argv"].index("--name") + 1] for c in docker if "--name" in c["argv"]}
        for name in ("shop-web-1", "shop-db-1", "blog-mysql-1", "metrics-proxy-1", "dev-ubuntu", "cache", "temp-alpine"):
            self.assertIn(name, names)
        pulls = sorted(c["argv"][-1] for c in docker if c["argv"][:1] == ["pull"])
        self.assertEqual(sorted(set(pulls)), ["alpine:3.20"])
        commits = [c["argv"][-1] for c in docker if c["argv"][:1] == ["commit"]]
        self.assertIn("postgres:16", commits)

    def test_reset_wipes_then_builds_again(self):
        self.script("seed.sh", self.id, "busy-20")
        self.log.write_text("")
        done = self.script("seed.sh", self.id, "busy-20", "--reset")
        self.assertEqual(done.returncode, 0, done.stderr)
        docker = [c["argv"][:2] for c in self.calls() if c["tool"] == "docker"]
        self.assertIn(["network", "prune"], docker)
        self.assertIn(["volume", "prune"], docker)

    def test_reset_removes_a_machine_a_flow_made_but_keeps_its_own(self):
        self.script("seed.sh", self.id, "busy-20")
        (self.home / "colima" / f"{PROFILE_PREFIX}{self.id}-2").mkdir(parents=True)
        self.log.write_text("")
        self.assertEqual(self.script("seed.sh", self.id, "busy-20", "--reset").returncode, 0)
        deleted = [c["argv"][c["argv"].index("--profile") + 1] for c in self.calls() if c["tool"] == "colima" and c["argv"][0] == "delete"]
        self.assertEqual(deleted, [f"{PROFILE_PREFIX}{self.id}-2"])

    def test_reset_puts_back_the_clean_private_docker_config(self):
        self.script("seed.sh", self.id, "busy-20")
        (self.home / "docker/config.json").write_text('{"auths": {}, "credsStore": "osxkeychain", "currentContext": "colima-x-2"}')
        self.assertEqual(self.script("seed.sh", self.id, "busy-20", "--reset").returncode, 0)
        self.assertNotIn("currentContext", (self.home / "docker/config.json").read_text())
        self.assertEqual((self.owner / ".docker/config.json").read_text(), '{"currentContext": "owner-ctx"}\n')

    def test_unreproducible_scenarios_exit_3_and_run_nothing(self):
        for scenario in ("no-colima", "error"):
            done = self.script("seed.sh", self.id, scenario)
            self.assertEqual(done.returncode, 3)
            self.assertIn("UNREPRODUCIBLE", done.stdout)
        self.assertEqual(self.log.read_text(), "")

    def test_seed_refuses_when_env_refuses(self):
        done = self.script("seed.sh", self.id, "busy-20", DESK_REAL_PROFILE="default")
        self.assertNotEqual(done.returncode, 0)
        self.assertEqual(self.log.read_text(), "")


class Down(Base):
    def up(self):
        self.assertEqual(self.script("env.sh", self.id).returncode, 0)

    def test_the_shared_image_cache_is_a_link_that_down_does_not_follow(self):
        done = self.script("env.sh", self.id, "busy-20", DESK_REAL_NO_SHARED_CACHE="")
        self.assertEqual(done.returncode, 0, done.stderr)
        link = self.home / "home/Library/Caches/colima"
        self.assertTrue(link.is_symlink())
        self.assertEqual(os.readlink(link), "/tmp/dk-real-cache/colima")
        marker = pathlib.Path("/tmp/dk-real-cache/colima/.realtest-" + self.id)
        marker.touch()
        self.addCleanup(lambda: marker.unlink(missing_ok=True))
        down = self.script("down.sh", self.id)
        self.assertEqual(down.returncode, 0, down.stderr)
        self.assertTrue(marker.exists())   # rm of the home never follows the link into the cache

    def test_down_also_removes_every_profile_inside_the_private_home_default_included(self):
        # The app creates `default` in the private home (one-click Create Default Machine, D-037): down.sh stops and deletes it too,
        # with HOME, COLIMA_HOME and LIMA_HOME private on each call (never the owner's `default`).
        self.script("env.sh", self.id, "busy-20")
        for name in ("work-2", "default", "_lima"):
            (self.home / "colima" / name).mkdir(parents=True, exist_ok=True)
        self.log.write_text("")
        down = self.script("down.sh", self.id)
        self.assertEqual(down.returncode, 0, down.stderr)
        calls = [c for c in self.calls() if c["tool"] == "colima"]
        deleted = [c["argv"][c["argv"].index("--profile") + 1] for c in calls if c["argv"][0] == "delete"]
        stopped = [c["argv"][c["argv"].index("--profile") + 1] for c in calls if c["argv"][0] == "stop"]
        self.assertEqual(deleted, [PROFILE_PREFIX + self.id, "default", "work-2"])
        self.assertEqual(stopped, deleted)
        for call in calls:
            self.assertNotIn("_lima", call["argv"])
            self.assertEqual((call["vars"]["HOME"], call["vars"]["COLIMA_HOME"], call["vars"]["LIMA_HOME"]),
                             (f"{self.home}/home", f"{self.home}/colima", f"{self.home}/colima/_lima"))

    def test_down_calls_nothing_when_the_home_fails_the_guard(self):
        outside = self.tmp / "not-private"
        (outside / "colima/work-2").mkdir(parents=True)
        (outside / "exports.sh").write_text(f"export COLIMA_PATH='{self.bin}/colima'\n")
        self.log.write_text("")
        down = self.script("down.sh", self.id, DESK_REAL_HOME=str(outside))
        self.assertNotEqual(down.returncode, 0)
        self.assertIn("REFUSED", down.stderr)
        self.assertEqual(self.log.read_text(), "")
        self.assertTrue((outside / "colima/work-2").exists())

    def test_idempotent_without_a_home(self):
        self.assertEqual(self.script("down.sh", self.id).returncode, 0)
        self.assertEqual(self.script("down.sh", self.id).returncode, 0)

    def test_clean_run_removes_the_home(self):
        self.up()
        done = self.script("down.sh", self.id)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertFalse(self.home.exists())

    def test_reports_a_changed_docker_context_of_the_owner(self):
        self.up()
        (self.owner / ".docker/config.json").write_text('{"currentContext": "colima-other"}\n')
        done = self.script("down.sh", self.id)
        self.assertEqual(done.returncode, 1)
        self.assertIn("currentContext 'owner-ctx' -> 'colima-other'", done.stderr)

    def test_reports_a_changed_kube_config_of_the_owner(self):
        self.up()
        os.utime(self.owner / ".kube/config", (1, 1))
        done = self.script("down.sh", self.id)
        self.assertEqual(done.returncode, 1)
        self.assertIn("~/.kube/config mtime", done.stderr)

    def test_second_env_call_does_not_overwrite_the_record(self):
        self.up()
        (self.owner / ".docker/config.json").write_text('{"currentContext": "moved"}\n')
        self.up()
        self.assertEqual(self.script("down.sh", self.id).returncode, 1)

    def test_refuses_a_home_outside_dk_real(self):
        done = self.script("down.sh", self.id, DESK_REAL_HOME="/tmp/not-real-" + self.id)
        self.assertEqual(done.returncode, 1)
        self.assertIn("REFUSED", done.stderr)

    def test_down_only_calls_colima_for_the_private_profile(self):
        self.up()
        self.script("down.sh", self.id)
        calls = self.calls()
        self.assertEqual([c["argv"][0] for c in calls], ["stop", "delete"])
        for call in calls:
            self.assertEqual(call["vars"]["COLIMA_HOME"], f"{self.home}/colima")
            self.assertEqual(call["argv"][call["argv"].index("--profile") + 1], PROFILE_PREFIX + self.id)


class Scripts(unittest.TestCase):
    def test_the_syntax_of_every_script_is_valid(self):
        for path in [*REAL.glob("*.sh"), REAL.parents[1] / "Scripts/ui/live-all.sh", REAL.parents[1] / "Scripts/gate.sh"]:
            self.assertEqual(subprocess.run(["bash", "-n", str(path)], capture_output=True).returncode, 0, path)

    def test_the_gate_keeps_real_out_of_the_checks(self):
        text = (REAL.parents[1] / "Scripts/gate.sh").read_text()
        self.assertIn("run_real=0", text)
        self.assertIn("--real) run_real=1", text)
        self.assertNotIn("checks_only=1 ; run_real", text)
        self.assertLess(text.index("CHECKS OK"), text.index("live-all.sh --real ||"))


if __name__ == "__main__":
    unittest.main()
