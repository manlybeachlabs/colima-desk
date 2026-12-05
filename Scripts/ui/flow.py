#!/usr/bin/env python3
"""Run one flow against the LIVE backend, pointed at the fake Colima (phase M).

  Scripts/ui/flow.py <flow> --live [--fake-colima .build/debug/fake-colima] [--app ".build/app/Colima Desk.app"]

The same driver as smoke.py. The app gets `--backend live`, COLIMA_PATH set to the fake-colima executable and private
homes (HOME, COLIMA_HOME, DOCKER_CONFIG, KUBECONFIG) under /tmp/dk-*. It never touches a real colima, docker or kubectl.
"""
import argparse
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import axlib  # noqa: E402
import smoke  # noqa: E402

REPO = axlib.REPO


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("flow", help="the flow name (Scripts/ui/flows/<flow>.yaml|json)")
    parser.add_argument("--live", action="store_true", required=True, help="the live backend on the fake Colima (the only mode of this script)")
    parser.add_argument("--fake-colima", default=str(REPO / ".build/debug/fake-colima"))
    parser.add_argument("--app", default=str(REPO / ".build/app/Colima Desk.app"))
    parser.add_argument("--flows", default=str(REPO / "Scripts/ui/flows"))
    parser.add_argument("--timeout", type=float, default=8.0)
    args = parser.parse_args(argv)
    if not pathlib.Path(args.fake_colima).exists():
        print(f"FAIL: {args.fake_colima} does not exist (swift build --product fake-colima)")
        return 3
    args.only, args.scenario, args.colima_path, args.log_dir = args.flow, None, args.fake_colima, None
    return smoke.run(args, mode="live")


if __name__ == "__main__":
    sys.exit(main())
