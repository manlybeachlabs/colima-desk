#!/usr/bin/env python3
"""Planted-defect proof for the sheet and the snapshot check: a blank picture fails the build, a real one passes, references are matched by id.
   python3 -I Scripts/sheet/tests/test_sheet.py"""
import pathlib
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import build  # noqa: E402
import snaplib  # noqa: E402


def png(path, width, height, pixel):
    path.parent.mkdir(parents=True, exist_ok=True)
    rows = b"".join(b"\x00" + b"".join(bytes(pixel(x, y)) for x in range(width)) for y in range(height))

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def busy(x, y):
    return ((x * 7) % 256, (y * 13) % 256, (x + y) % 256, 255)


class Sheet(unittest.TestCase):
    def setUp(self):
        self.tmp = pathlib.Path(tempfile.mkdtemp())
        self.snaps, self.out = self.tmp / "snaps", self.tmp / "sheet"

    def test_good_snapshots_build_with_references(self):
        for appearance in ("light", "dark"):
            png(self.snaps / "containers-list" / f"busy-20-{appearance}-64x40.png", 64, 40, busy)
        refs = self.tmp / "refs"
        png(refs / "containers-list-dark.png", 8, 8, busy)
        png(refs / "images-list.png", 8, 8, busy)
        self.assertEqual(build.build(self.snaps, self.out, refs), 0)
        page = (self.out / "index.html").read_text()
        self.assertIn("containers-list-dark.png", page)
        self.assertEqual(page.count("OrbStack"), 2)           # the light one falls back to... only the dark file exists for this id
        self.assertNotIn("images-list.png", page)

    def test_blank_snapshot_fails(self):
        png(self.snaps / "volumes" / "empty-light-64x40.png", 64, 40, lambda x, y: (255, 255, 255, 255))
        self.assertEqual(build.build(self.snaps, self.out), 1)

    def test_loading_only_surface_fails(self):
        """m3-rev-2-01: a surface whose picture equals the page's loading picture shows nothing of its page."""
        png(self.snaps / "containers.loading" / "busy-20-dark-64x40.png", 64, 40, busy)
        png(self.snaps / "containers.list" / "busy-20-dark-64x40.png", 64, 40, busy)
        self.assertEqual(build.build(self.snaps, self.out), 1)
        png(self.snaps / "containers.list" / "busy-20-dark-64x40.png", 64, 40, lambda x, y: ((x * 3) % 256, (y * 5) % 256, (x * y) % 256, 255))
        self.assertEqual(build.build(self.snaps, self.out), 0)

    def drawn(self, path, text):
        path.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run([str(snaplib.compiled(snaplib.OCR_BINARY, snaplib.OCR_SOURCE)), "--render", text, str(path)], check=True)

    def test_loading_text_only_surface_fails(self):
        """L-37: a picture of a different size that only says "Loading containers…" fails; one with real content passes."""
        self.drawn(self.snaps / "images.list" / "busy-20-light-480x240.png", "Loading containers…")
        self.assertEqual(build.build(self.snaps, self.out), 1)
        self.drawn(self.snaps / "images.list" / "busy-20-light-480x240.png", "nginx   latest   190 MB")
        self.assertEqual(build.build(self.snaps, self.out), 0)

    def test_loading_surface_itself_may_say_loading(self):
        self.drawn(self.snaps / "images.loading" / "busy-20-light-480x240.png", "Loading…")
        self.assertEqual(build.build(self.snaps, self.out), 0)

    def test_loading_line_judgement(self):
        self.assertTrue(snaplib.is_loading_text(["Loading…"]))
        self.assertTrue(snaplib.is_loading_text(["Loading networks...", "·"]))
        self.assertFalse(snaplib.is_loading_text(["Loading…", "Images", "nginx"]))
        self.assertFalse(snaplib.is_loading_text([]))
        self.assertFalse(snaplib.is_loading_text(["Could not load images"]))

    def test_no_snapshots_fails(self):
        self.assertEqual(build.build(self.snaps, self.out), 1)

    def test_name_pattern(self):
        self.assertEqual(snaplib.NAME.match("busy-20-dark-1040x680.png")["scenario"], "busy-20")


if __name__ == "__main__":
    unittest.main(verbosity=2)
