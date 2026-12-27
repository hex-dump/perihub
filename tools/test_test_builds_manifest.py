"""Tests for tools/test_builds_manifest.py."""

from __future__ import annotations

import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_builds_manifest as tbm  # noqa: E402

SHA1 = "1234567890abcdef1234567890abcdef12345678"
SHA2 = "fedcba0987654321fedcba0987654321fedcba09"


class NamingAndValidation(unittest.TestCase):
    def test_slug_and_filenames_are_unique_and_safe(self) -> None:
        self.assertEqual(tbm.branch_slug("test/asus-miku-509"), "asus-miku-509")
        self.assertEqual(tbm.branch_slug("refs/heads/test/foo/bar baz!"), "foo-bar-baz")
        self.assertEqual(tbm.branch_slug("test/../../etc"), "etc")
        self.assertEqual(
            tbm.asset_filename("test/asus-miku-509", SHA1, "windows-nsis"),
            "perihub-test-asus-miku-509-1234567-x64-setup.exe",
        )
        self.assertEqual(
            tbm.asset_filename("test/asus-miku-509", SHA1, "linux-appimage"),
            "perihub-test-asus-miku-509-1234567-amd64.AppImage",
        )
        self.assertEqual(
            tbm.asset_filename("test/asus-miku-509", SHA1, "linux-deb"),
            "perihub-test-asus-miku-509-1234567-amd64.deb",
        )
        self.assertEqual(
            tbm.asset_filename("test/asus-miku-509", SHA1, "linux-flatpak"),
            "perihub-test-asus-miku-509-1234567-x86_64.flatpak",
        )

    def test_safe_filename_rejects_traversal_and_control_chars(self) -> None:
        for bad in ("", ".", "..", "../a.exe", "a/b.exe", "a\\b.exe", ".hidden", "a.exe ", "a\nb.exe", "a:b.exe"):
            with self.subTest(bad=bad):
                self.assertFalse(tbm.is_safe_filename(bad))
        self.assertTrue(tbm.is_safe_filename("perihub-test-foo-1234567-x64-setup.exe"))

    def test_extract_issues_uses_only_test_trailers(self) -> None:
        log = "Fix bug #12\n\nTest: #509\nTests: #490, #520\nsee #99\n"
        self.assertEqual(tbm.extract_issues(log), [490, 509, 520])

    def test_extract_usb_ids_finds_added_and_modified_entries(self) -> None:
        base = json.dumps(
            {
                "devices": [
                    {"name": "Same", "level": "supported", "usb_ids": ["1038:1622"]},
                    {"name": "Changed", "level": "readonly", "usb_ids": ["0b05:1c56"]},
                ]
            }
        )
        head = json.dumps(
            {
                "devices": [
                    {"name": "Same", "level": "supported", "usb_ids": ["1038:1622"]},
                    {"name": "Changed", "level": "experimental", "usb_ids": ["0b05:1c56"]},
                    {"name": "New", "level": "experimental", "usb_ids": ["1B1C:2B14", "invalid"]},
                ]
            }
        )
        self.assertEqual(tbm.extract_usb_ids(base, head), ["0b05:1c56", "1b1c:2b14"])


class StageAndManifest(unittest.TestCase):
    def test_stage_assets_copies_and_hashes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            raw = Path(tmp) / "raw"
            out = Path(tmp) / "out"
            (raw / "win").mkdir(parents=True)
            (raw / "lin").mkdir(parents=True)
            exe_bytes = b"fake-nsis-installer"
            app_bytes = b"fake-appimage"
            (raw / "win" / "PeriHub_0.18.1_x64-setup.exe").write_bytes(exe_bytes)
            (raw / "lin" / "PeriHub_0.18.1_amd64.AppImage").write_bytes(app_bytes)
            (raw / "lin" / "notes.txt").write_text("ignore me", encoding="utf-8")

            assets = tbm.stage_assets(raw, out, "test/fix-509", SHA1)
            self.assertEqual([a["kind"] for a in assets], ["windows-nsis", "linux-appimage"])
            self.assertEqual(assets[0]["sha256"], hashlib.sha256(exe_bytes).hexdigest())
            self.assertEqual(assets[0]["size"], len(exe_bytes))
            self.assertTrue(
                assets[0]["url"].startswith("https://github.com/hex-dump/perihub/releases/download/test-builds/")
            )
            self.assertTrue((out / assets[0]["name"]).is_file())
            self.assertTrue((out / assets[1]["name"]).is_file())

    def test_stage_assets_rejects_duplicate_kind(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            raw = Path(tmp) / "raw"
            raw.mkdir()
            (raw / "a.exe").write_bytes(b"1")
            (raw / "b.exe").write_bytes(b"2")
            with self.assertRaises(ValueError):
                tbm.stage_assets(raw, Path(tmp) / "out", "test/dup", SHA1)

    def test_update_manifest_replaces_same_branch_and_prunes_deleted_branches(self) -> None:
        existing = {
            "v": 1,
            "updated_at": "2026-12-25T00:00:00Z",
            "builds": [
                {
                    "branch": "test/foo",
                    "commit": SHA1,
                    "built_at": "2026-12-25T00:00:00Z",
                    "issues": [10],
                    "usb_ids": [],
                    "run_url": "https://github.com/hex-dump/perihub/actions/runs/1",
                    "assets": [{"name": "perihub-test-foo-1234567-x64-setup.exe", "kind": "windows-nsis"}],
                },
                {
                    "branch": "test/deleted",
                    "commit": SHA1,
                    "built_at": "2026-12-24T00:00:00Z",
                    "issues": [11],
                    "usb_ids": [],
                    "run_url": "https://github.com/hex-dump/perihub/actions/runs/2",
                    "assets": [{"name": "perihub-test-deleted-1234567-x64-setup.exe", "kind": "windows-nsis"}],
                },
                {
                    "branch": "test/kept",
                    "commit": SHA1,
                    "built_at": "2026-12-23T00:00:00Z",
                    "issues": [12],
                    "usb_ids": ["046d:c08b"],
                    "run_url": "https://github.com/hex-dump/perihub/actions/runs/3",
                    "assets": [{"name": "perihub-test-kept-1234567-x64-setup.exe", "kind": "windows-nsis"}],
                },
                {
                    "branch": "feat/manual-dispatch",
                    "commit": SHA1,
                    "built_at": "2026-12-22T00:00:00Z",
                    "issues": [],
                    "usb_ids": [],
                    "run_url": "https://github.com/hex-dump/perihub/actions/runs/4",
                    "assets": [{"name": "perihub-test-feat-manual-dispatch-1234567-x64-setup.exe", "kind": "windows-nsis"}],
                },
            ],
        }
        new_build = {
            "branch": "test/foo",
            "commit": SHA2,
            "built_at": "2026-12-26T12:00:00Z",
            "issues": [10],
            "usb_ids": ["0b05:1c56"],
            "run_url": "https://github.com/hex-dump/perihub/actions/runs/5",
            "assets": [{"name": "perihub-test-foo-fedcba0-x64-setup.exe", "kind": "windows-nsis"}],
        }
        release_assets = [
            "test-builds-manifest.json",
            "perihub-test-foo-1234567-x64-setup.exe",
            "perihub-test-deleted-1234567-x64-setup.exe",
            "perihub-test-kept-1234567-x64-setup.exe",
            "perihub-test-orphan-aaaaaaa-x64-setup.exe",
            "manual-note.txt",
        ]
        manifest, to_delete = tbm.update_manifest(
            existing=existing,
            new_build=new_build,
            active_test_branches={"test/foo", "test/kept"},
            existing_release_assets=release_assets,
            now="2026-12-26T12:00:00Z",
        )
        self.assertEqual(manifest["v"], 1)
        self.assertEqual(
            [b["branch"] for b in manifest["builds"]],
            ["test/foo", "test/kept", "feat/manual-dispatch"],
        )
        self.assertEqual(manifest["builds"][0]["commit"], SHA2)
        self.assertEqual(
            to_delete,
            [
                "perihub-test-deleted-1234567-x64-setup.exe",
                "perihub-test-foo-1234567-x64-setup.exe",
                "perihub-test-orphan-aaaaaaa-x64-setup.exe",
            ],
        )

    def test_cli_stage_writes_manifest_and_delete_list(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            raw = p / "raw"
            out = p / "out"
            raw.mkdir()
            (raw / "app.deb").write_bytes(b"deb-content")
            (p / "base.json").write_text('{"devices": []}', encoding="utf-8")
            (p / "head.json").write_text('{"devices": [{"usb_ids": ["1b1c:2b14"]}]}', encoding="utf-8")
            (p / "msgs.txt").write_text("Test: #508\n", encoding="utf-8")
            (p / "prev.json").write_text(
                json.dumps(
                    {
                        "v": 1,
                        "builds": [
                            {
                                "branch": "test/old",
                                "commit": SHA1,
                                "built_at": "2026-12-01T00:00:00Z",
                                "assets": [{"name": "perihub-test-old-1234567-amd64.deb", "kind": "linux-deb"}],
                            }
                        ],
                    }
                ),
                encoding="utf-8",
            )
            (p / "active.txt").write_text("test/k70\n", encoding="utf-8")
            (p / "assets.txt").write_text("perihub-test-old-1234567-amd64.deb\n", encoding="utf-8")
            del_file = p / "delete.txt"
            rc = tbm.main(
                [
                    "stage",
                    "--input", str(raw),
                    "--output", str(out),
                    "--branch", "test/k70",
                    "--commit", SHA2,
                    "--built-at", "2026-12-26T12:00:00Z",
                    "--run-url", "https://github.com/hex-dump/perihub/actions/runs/99",
                    "--base-devices", str(p / "base.json"),
                    "--head-devices", str(p / "head.json"),
                    "--messages-file", str(p / "msgs.txt"),
                    "--existing-manifest", str(p / "prev.json"),
                    "--active-branches-file", str(p / "active.txt"),
                    "--existing-assets-file", str(p / "assets.txt"),
                    "--write-delete-list", str(del_file),
                ]
            )
            self.assertEqual(rc, 0)
            manifest = json.loads((out / tbm.MANIFEST_NAME).read_text(encoding="utf-8"))
            self.assertEqual(len(manifest["builds"]), 1)
            self.assertEqual(manifest["builds"][0]["issues"], [508])
            self.assertEqual(manifest["builds"][0]["usb_ids"], ["1b1c:2b14"])
            self.assertEqual(del_file.read_text(encoding="utf-8").strip(), "perihub-test-old-1234567-amd64.deb")


if __name__ == "__main__":
    unittest.main()
