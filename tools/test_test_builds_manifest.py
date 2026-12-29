"""Tests for tools/test_builds_manifest.py."""

from __future__ import annotations

import hashlib
import json
import subprocess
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

    def test_update_manifest_preserves_prior_metadata_only_for_same_sha_or_proven_ancestor(self) -> None:
        existing = {
            "v": 1,
            "updated_at": "2026-12-28T00:00:00Z",
            "builds": [
                {
                    "branch": "test/logitech-8071-timers-575",
                    "commit": SHA1,
                    "built_at": "2026-12-28T00:00:00Z",
                    "issues": [575, True, "bad", -1],
                    "usb_ids": ["046D:C358", "not-usb"],
                    "run_url": "https://github.com/hex-dump/perihub/actions/runs/10",
                    "assets": [
                        {"name": "perihub-test-logitech-8071-timers-575-1234567-x64-setup.exe", "kind": "windows-nsis"}
                    ],
                }
            ],
        }
        same_sha_build = {
            "branch": "test/logitech-8071-timers-575",
            "commit": SHA1,
            "built_at": "2026-12-29T12:00:00Z",
            "issues": [],
            "usb_ids": [],
            "run_url": "https://github.com/hex-dump/perihub/actions/runs/11",
            "assets": [
                {"name": "perihub-test-logitech-8071-timers-575-1234567-x64-setup.exe", "kind": "windows-nsis"}
            ],
        }
        manifest_same, _ = tbm.update_manifest(
            existing=existing,
            new_build=same_sha_build,
            active_test_branches={"test/logitech-8071-timers-575"},
            now="2026-12-29T12:00:00Z",
        )
        self.assertEqual(manifest_same["builds"][0]["issues"], [575])
        self.assertEqual(manifest_same["builds"][0]["usb_ids"], ["046d:c358"])

        diff_sha_build = {
            **same_sha_build,
            "commit": SHA2,
            "assets": [
                {"name": "perihub-test-logitech-8071-timers-575-fedcba0-x64-setup.exe", "kind": "windows-nsis"}
            ],
        }
        # Different SHA without ancestry proof must not inherit stale metadata.
        manifest_unproven, _ = tbm.update_manifest(
            existing=existing,
            new_build=diff_sha_build,
            active_test_branches={"test/logitech-8071-timers-575"},
            now="2026-12-29T12:00:00Z",
        )
        self.assertEqual(manifest_unproven["builds"][0]["issues"], [])
        self.assertEqual(manifest_unproven["builds"][0]["usb_ids"], [])

        # Different SHA with proven ancestry retains prior metadata.
        manifest_proven, _ = tbm.update_manifest(
            existing=existing,
            new_build=diff_sha_build,
            active_test_branches={"test/logitech-8071-timers-575"},
            now="2026-12-29T12:00:00Z",
            retain_prior_metadata=lambda b: b.get("commit") == SHA1,
        )
        self.assertEqual(manifest_proven["builds"][0]["issues"], [575])
        self.assertEqual(manifest_proven["builds"][0]["usb_ids"], ["046d:c358"])

    def test_cli_stage_fails_if_listed_manifest_is_missing_or_invalid_without_pruning(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            raw = p / "raw"
            raw.mkdir()
            (raw / "app.exe").write_bytes(b"exe")
            (p / "active.txt").write_text("test/k70\n", encoding="utf-8")
            (p / "assets.txt").write_text(
                f"{tbm.MANIFEST_NAME}\nperihub-test-keep-1234567-x64-setup.exe\n",
                encoding="utf-8",
            )

            cases: list[tuple[str, str | None]] = [
                ("missing", None),
                ("empty", ""),
                ("bad-json", "{not-json"),
                ("wrong-version", json.dumps({"v": 99, "builds": []})),
                ("bool-version", json.dumps({"v": True, "builds": []})),
                ("bad-builds", json.dumps({"v": 1, "builds": "nope"})),
                ("bad-build-entry", json.dumps({"v": 1, "builds": [{"commit": SHA1}]})),
            ]
            for label, content in cases:
                with self.subTest(case=label):
                    out = p / f"out-{label}"
                    manifest_out = p / f"manifest-{label}.json"
                    del_file = p / f"delete-{label}.txt"
                    prev_path = p / f"prev-{label}.json"
                    if content is not None:
                        prev_path.write_text(content, encoding="utf-8")
                    with self.assertRaises(SystemExit):
                        tbm.main(
                            [
                                "stage",
                                "--input", str(raw),
                                "--output", str(out),
                                "--branch", "test/k70",
                                "--commit", SHA2,
                                "--built-at", "2026-12-29T12:00:00Z",
                                "--existing-manifest", str(prev_path),
                                "--active-branches-file", str(p / "active.txt"),
                                "--existing-assets-file", str(p / "assets.txt"),
                                "--write-manifest", str(manifest_out),
                                "--write-delete-list", str(del_file),
                            ]
                        )
                    self.assertFalse(manifest_out.exists())
                    self.assertFalse(del_file.exists())

    def test_cli_stage_allows_missing_manifest_when_not_listed_in_existing_assets(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            raw = p / "raw"
            out = p / "out"
            raw.mkdir()
            (raw / "app.exe").write_bytes(b"exe")
            (p / "active.txt").write_text("test/k70\n", encoding="utf-8")
            # Near-match name must not trigger the exact-match guard.
            (p / "assets.txt").write_text(f"other-{tbm.MANIFEST_NAME}\n", encoding="utf-8")
            rc = tbm.main(
                [
                    "stage",
                    "--input", str(raw),
                    "--output", str(out),
                    "--branch", "test/k70",
                    "--commit", SHA2,
                    "--built-at", "2026-12-29T12:00:00Z",
                    "--existing-manifest", str(p / "does-not-exist.json"),
                    "--active-branches-file", str(p / "active.txt"),
                    "--existing-assets-file", str(p / "assets.txt"),
                ]
            )
            self.assertEqual(rc, 0)
            self.assertTrue((out / tbm.MANIFEST_NAME).is_file())


def _git(repo: Path, *args: str) -> str:
    proc = subprocess.run(
        ["git", "-C", str(repo), *args],
        capture_output=True,
        text=True,
        check=True,
    )
    return proc.stdout.strip()


def _commit_file(repo: Path, filename: str, content: str, message: str) -> str:
    path = repo / filename
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")
    _git(repo, "add", filename)
    _git(repo, "commit", "-m", message)
    return _git(repo, "rev-parse", "HEAD")


class GitAncestryRetentionAndInflightRepublish(unittest.TestCase):
    def _init_repo(self, root: Path) -> Path:
        repo = root / "repo"
        repo.mkdir()
        _git(repo, "init", "-b", "main")
        _git(repo, "config", "user.name", "Test User")
        _git(repo, "config", "user.email", "test@example.invalid")
        return repo

    def _build_merged_test_branches_history(self, repo: Path) -> dict[str, str]:
        """Recreates the v0.20.0 -> main -> test/sinowealth-zt98-610 & test/logitech-8071-timers-575 graph."""
        # Released branch before v0.20.0
        _commit_file(repo, "base.txt", "base\n", "Initial commit")
        _git(repo, "checkout", "-b", "test/already-released")
        released_sha = _commit_file(repo, "rel.txt", "rel\n", "Old fix\n\nTest: #100")
        _git(repo, "checkout", "main")
        _git(repo, "merge", "--no-ff", "test/already-released", "-m", "Merge old test branch")
        _git(repo, "branch", "-D", "test/already-released")
        _git(repo, "tag", "v0.20.0")

        # Unrelated main commit after v0.20.0 that happens to contain a Test: trailer
        unrelated_main = _commit_file(repo, "main.txt", "m1\n", "Unrelated main commit\n\nTest: #999")

        # Branch 1: test/sinowealth-zt98-610
        _git(repo, "checkout", "-b", "test/sinowealth-zt98-610", unrelated_main)
        _commit_file(repo, "zt98.txt", "zt98\n", "Accept 14-byte SinoWealth answer (#610)\n\nTest: #610")

        # Branch 2: test/logitech-8071-timers-575 (forked from same base before #610 merged)
        _git(repo, "checkout", "-b", "test/logitech-8071-timers-575", unrelated_main)
        _commit_file(repo, "timers.txt", "timers\n", "Logitech host mode timers (#575)\n\nTest: #575")

        # Merge #610 into main, then delete branch
        _git(repo, "checkout", "main")
        _commit_file(repo, "docs.txt", "docs\n", "Docs followup")
        _git(repo, "checkout", "test/sinowealth-zt98-610")
        _git(repo, "merge", "--no-ff", "main", "-m", "Merge origin/main into test/sinowealth-zt98-610")
        zt98_tip = _git(repo, "rev-parse", "HEAD")
        _git(repo, "checkout", "main")
        _git(repo, "merge", "--no-ff", "test/sinowealth-zt98-610", "-m", "Merge PR #612 from test/sinowealth-zt98-610")
        _git(repo, "branch", "-D", "test/sinowealth-zt98-610")

        # Update #575 with main (pulling in #610 on its second parent!), then merge #575 into main and delete branch
        _git(repo, "checkout", "test/logitech-8071-timers-575")
        _git(repo, "merge", "--no-ff", "main", "-m", "Merge origin/main into test/logitech-8071-timers-575")
        timers_tip = _git(repo, "rev-parse", "HEAD")
        _git(repo, "checkout", "main")
        _git(repo, "merge", "--no-ff", "test/logitech-8071-timers-575", "-m", "Merge PR #613 from test/logitech-8071-timers-575")
        _git(repo, "branch", "-D", "test/logitech-8071-timers-575")

        # Abandoned unmerged branch (commit exists in git or not on main)
        _git(repo, "checkout", "-b", "test/abandoned", unrelated_main)
        abandoned_sha = _commit_file(repo, "abandoned.txt", "nope\n", "Abandoned work\n\nTest: #777")
        _git(repo, "checkout", "main")
        _git(repo, "branch", "-D", "test/abandoned")

        # Active branch still open
        _git(repo, "checkout", "-b", "test/active-next", "main")
        active_sha = _commit_file(repo, "active.txt", "active\n", "Next device\n\nTest: #700")
        _git(repo, "checkout", "main")

        return {
            "released": released_sha,
            "zt98": zt98_tip,
            "timers": timers_tip,
            "abandoned": abandoned_sha,
            "active": active_sha,
        }

    def test_merged_deleted_branches_retained_until_latest_stable_includes_them(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            repo = self._init_repo(p)
            shas = self._build_merged_test_branches_history(repo)

            raw = p / "raw"
            out = p / "out"
            raw.mkdir()
            (raw / "app.exe").write_bytes(b"exe")

            prev_manifest = {
                "v": 1,
                "builds": [
                    {
                        "branch": "test/sinowealth-zt98-610",
                        "commit": shas["zt98"],
                        "built_at": "2026-12-29T18:00:00Z",
                        "issues": [610],
                        "usb_ids": ["258a:010c"],
                        "assets": [{"name": f"perihub-test-sinowealth-zt98-610-{shas['zt98'][:7]}-x64-setup.exe", "kind": "windows-nsis"}],
                    },
                    {
                        "branch": "test/logitech-8071-timers-575",
                        "commit": shas["timers"],
                        "built_at": "2026-12-29T18:30:00Z",
                        "issues": [575],
                        "usb_ids": [],
                        "assets": [{"name": f"perihub-test-logitech-8071-timers-575-{shas['timers'][:7]}-x64-setup.exe", "kind": "windows-nsis"}],
                    },
                    {
                        "branch": "test/abandoned",
                        "commit": shas["abandoned"],
                        "built_at": "2026-12-29T17:00:00Z",
                        "issues": [777],
                        "usb_ids": [],
                        "assets": [{"name": f"perihub-test-abandoned-{shas['abandoned'][:7]}-x64-setup.exe", "kind": "windows-nsis"}],
                    },
                    {
                        "branch": "test/already-released",
                        "commit": shas["released"],
                        "built_at": "2026-12-20T12:00:00Z",
                        "issues": [100],
                        "usb_ids": [],
                        "assets": [{"name": f"perihub-test-already-released-{shas['released'][:7]}-x64-setup.exe", "kind": "windows-nsis"}],
                    },
                ],
            }
            (p / "prev.json").write_text(json.dumps(prev_manifest), encoding="utf-8")
            (p / "active.txt").write_text("test/active-next\n", encoding="utf-8")
            (p / "msgs.txt").write_text("Test: #700\n", encoding="utf-8")
            del_file = p / "delete.txt"

            rc = tbm.main(
                [
                    "stage",
                    "--input", str(raw),
                    "--output", str(out),
                    "--branch", "test/active-next",
                    "--commit", shas["active"],
                    "--built-at", "2026-12-29T19:00:00Z",
                    "--messages-file", str(p / "msgs.txt"),
                    "--existing-manifest", str(p / "prev.json"),
                    "--active-branches-file", str(p / "active.txt"),
                    "--repo-dir", str(repo),
                    "--main-ref", "refs/heads/main",
                    "--latest-stable-ref", "refs/tags/v0.20.0",
                    "--write-delete-list", str(del_file),
                ]
            )
            self.assertEqual(rc, 0)
            manifest = json.loads((out / tbm.MANIFEST_NAME).read_text(encoding="utf-8"))
            by_branch = {b["branch"]: b for b in manifest["builds"]}
            self.assertEqual(
                set(by_branch.keys()),
                {"test/active-next", "test/logitech-8071-timers-575", "test/sinowealth-zt98-610"},
            )
            self.assertEqual(by_branch["test/sinowealth-zt98-610"]["issues"], [610])
            self.assertEqual(by_branch["test/logitech-8071-timers-575"]["issues"], [575])
            deleted = del_file.read_text(encoding="utf-8").splitlines()
            self.assertEqual(
                deleted,
                sorted(
                    [
                        f"perihub-test-abandoned-{shas['abandoned'][:7]}-x64-setup.exe",
                        f"perihub-test-already-released-{shas['released'][:7]}-x64-setup.exe",
                    ]
                ),
            )

            # Once v0.21.0 is tagged on main, the merged builds are included in stable and pruned.
            _git(repo, "tag", "v0.21.0", "main")
            (p / "prev2.json").write_text(json.dumps(manifest), encoding="utf-8")
            rc2 = tbm.main(
                [
                    "stage",
                    "--input", str(raw),
                    "--output", str(out),
                    "--branch", "test/active-next",
                    "--commit", shas["active"],
                    "--built-at", "2026-12-30T19:00:00Z",
                    "--messages-file", str(p / "msgs.txt"),
                    "--existing-manifest", str(p / "prev2.json"),
                    "--active-branches-file", str(p / "active.txt"),
                    "--repo-dir", str(repo),
                    "--main-ref", "refs/heads/main",
                    "--latest-stable-ref", "refs/tags/v0.21.0",
                    "--write-delete-list", str(del_file),
                ]
            )
            self.assertEqual(rc2, 0)
            manifest2 = json.loads((out / tbm.MANIFEST_NAME).read_text(encoding="utf-8"))
            self.assertEqual([b["branch"] for b in manifest2["builds"]], ["test/active-next"])
            deleted2 = del_file.read_text(encoding="utf-8").splitlines()
            self.assertEqual(
                deleted2,
                sorted(
                    [
                        f"perihub-test-logitech-8071-timers-575-{shas['timers'][:7]}-x64-setup.exe",
                        f"perihub-test-sinowealth-zt98-610-{shas['zt98'][:7]}-x64-setup.exe",
                    ]
                ),
            )

    def test_inflight_republish_after_branch_deletion_extracts_branch_only_issues_without_leaking_main(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            repo = self._init_repo(p)
            shas = self._build_merged_test_branches_history(repo)

            raw = p / "raw"
            out = p / "out"
            raw.mkdir()
            (raw / "app.exe").write_bytes(b"exe")
            # Empty messages file: `git log "$SHA" ^origin/main` is empty because SHA is already on main.
            (p / "empty-msgs.txt").write_text("", encoding="utf-8")
            # Branch already deleted from remote.
            (p / "active.txt").write_text("test/active-next\n", encoding="utf-8")

            rc = tbm.main(
                [
                    "stage",
                    "--input", str(raw),
                    "--output", str(out),
                    "--branch", "test/logitech-8071-timers-575",
                    "--commit", shas["timers"],
                    "--built-at", "2026-12-29T19:30:00Z",
                    "--messages-file", str(p / "empty-msgs.txt"),
                    "--active-branches-file", str(p / "active.txt"),
                    "--repo-dir", str(repo),
                    "--main-ref", "refs/heads/main",
                    "--latest-stable-ref", "refs/tags/v0.20.0",
                ]
            )
            self.assertEqual(rc, 0)
            manifest = json.loads((out / tbm.MANIFEST_NAME).read_text(encoding="utf-8"))
            self.assertEqual(len(manifest["builds"]), 1)
            # Must extract only #575, never leaking #610 (merged via main) or #999 (unrelated main commit).
            self.assertEqual(manifest["builds"][0]["issues"], [575])

    def test_inflight_republish_fast_forward_only_inspects_tip_commit(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            repo = self._init_repo(p)
            _commit_file(repo, "base.txt", "base\n", "Release v0.20.0")
            _git(repo, "tag", "v0.20.0")
            _commit_file(repo, "other.txt", "other\n", "Unrelated main commit\n\nTest: #999")
            ff_sha = _commit_file(repo, "ff.txt", "ff\n", "Fast-forward fix\n\nTest: #615")

            msgs = tbm.extract_branch_messages_from_git(
                repo,
                ff_sha,
                _git(repo, "rev-parse", "refs/heads/main"),
                _git(repo, "rev-parse", "refs/tags/v0.20.0"),
            )
            self.assertEqual(tbm.extract_issues(msgs), [615])

    def test_uncertain_ancestry_preserves_recent_linked_builds_and_prunes_unlinked_or_stale(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            repo = self._init_repo(p)
            shas = self._build_merged_test_branches_history(repo)

            raw = p / "raw"
            out = p / "out"
            raw.mkdir()
            (raw / "app.exe").write_bytes(b"exe")
            (p / "msgs.txt").write_text("Test: #700\n", encoding="utf-8")
            (p / "active.txt").write_text("test/active-next\n", encoding="utf-8")

            prev_manifest = {
                "v": 1,
                "builds": [
                    {
                        "branch": "test/recent-linked-on-main",
                        "commit": shas["zt98"],
                        "built_at": "2026-12-25T00:00:00Z",
                        "issues": [610],
                        "usb_ids": [],
                        "assets": [{"name": "perihub-test-recent-linked-1111111-x64-setup.exe", "kind": "windows-nsis"}],
                    },
                    {
                        "branch": "test/stale-linked-on-main",
                        "commit": shas["timers"],
                        "built_at": "2026-10-01T00:00:00Z",
                        "issues": [575],
                        "usb_ids": [],
                        "assets": [{"name": "perihub-test-stale-linked-2222222-x64-setup.exe", "kind": "windows-nsis"}],
                    },
                    {
                        "branch": "test/unlinked-on-main",
                        "commit": shas["timers"],
                        "built_at": "2026-12-28T00:00:00Z",
                        "issues": [],
                        "usb_ids": [],
                        "assets": [{"name": "perihub-test-unlinked-3333333-x64-setup.exe", "kind": "windows-nsis"}],
                    },
                    {
                        "branch": "test/not-on-main-linked",
                        "commit": shas["abandoned"],
                        "built_at": "2026-12-28T00:00:00Z",
                        "issues": [777],
                        "usb_ids": [],
                        "assets": [{"name": "perihub-test-not-on-main-4444444-x64-setup.exe", "kind": "windows-nsis"}],
                    },
                    {
                        "branch": "test/missing-object",
                        "commit": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                        "built_at": "2026-12-28T00:00:00Z",
                        "issues": [888],
                        "usb_ids": [],
                        "assets": [{"name": "perihub-test-missing-aaaaaaa-x64-setup.exe", "kind": "windows-nsis"}],
                    },
                ],
            }
            (p / "prev.json").write_text(json.dumps(prev_manifest), encoding="utf-8")

            # Omit --latest-stable-ref to simulate uncertain stable release resolution.
            rc = tbm.main(
                [
                    "stage",
                    "--input", str(raw),
                    "--output", str(out),
                    "--branch", "test/active-next",
                    "--commit", shas["active"],
                    "--built-at", "2026-12-29T19:00:00Z",
                    "--messages-file", str(p / "msgs.txt"),
                    "--existing-manifest", str(p / "prev.json"),
                    "--active-branches-file", str(p / "active.txt"),
                    "--repo-dir", str(repo),
                    "--main-ref", "refs/heads/main",
                ]
            )
            self.assertEqual(rc, 0)
            manifest = json.loads((out / tbm.MANIFEST_NAME).read_text(encoding="utf-8"))
            self.assertEqual(
                {b["branch"] for b in manifest["builds"]},
                {"test/active-next", "test/recent-linked-on-main"},
            )

    def test_recycled_branch_does_not_inherit_prior_metadata_while_descendant_does(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            repo = self._init_repo(p)
            base_sha = _commit_file(repo, "base.txt", "base\n", "Base commit")

            # Original branch commit and a descendant commit on the same branch.
            _git(repo, "checkout", "-b", "test/reuse", base_sha)
            prior_sha = _commit_file(repo, "old.txt", "v1\n", "Old fix\n\nTest: #111")
            descendant_sha = _commit_file(repo, "old.txt", "v2\n", "Follow-up fix")

            # Recycled branch with the same name forked fresh from base_sha (not a descendant of prior_sha).
            _git(repo, "checkout", "-B", "test/reuse", base_sha)
            recycled_sha = _commit_file(repo, "new.txt", "unrelated\n", "Unrelated fix\n\nTest: #222")

            raw = p / "raw"
            raw.mkdir()
            (raw / "app.exe").write_bytes(b"exe")
            (p / "active.txt").write_text("test/reuse\n", encoding="utf-8")
            prev_manifest = {
                "v": 1,
                "builds": [
                    {
                        "branch": "test/reuse",
                        "commit": prior_sha,
                        "built_at": "2026-12-28T00:00:00Z",
                        "issues": [111],
                        "usb_ids": ["046d:c358"],
                        "assets": [{"name": f"perihub-test-reuse-{prior_sha[:7]}-x64-setup.exe", "kind": "windows-nsis"}],
                    }
                ],
            }
            (p / "prev.json").write_text(json.dumps(prev_manifest), encoding="utf-8")
            (p / "empty-msgs.txt").write_text("", encoding="utf-8")
            (p / "new-msgs.txt").write_text("Test: #222\n", encoding="utf-8")

            # Descendant commit on the same branch retains prior metadata.
            out_desc = p / "out-desc"
            rc_desc = tbm.main(
                [
                    "stage",
                    "--input", str(raw),
                    "--output", str(out_desc),
                    "--branch", "test/reuse",
                    "--commit", descendant_sha,
                    "--built-at", "2026-12-29T12:00:00Z",
                    "--messages-file", str(p / "empty-msgs.txt"),
                    "--existing-manifest", str(p / "prev.json"),
                    "--active-branches-file", str(p / "active.txt"),
                    "--repo-dir", str(repo),
                    "--main-ref", "refs/heads/main",
                ]
            )
            self.assertEqual(rc_desc, 0)
            manifest_desc = json.loads((out_desc / tbm.MANIFEST_NAME).read_text(encoding="utf-8"))
            self.assertEqual(manifest_desc["builds"][0]["issues"], [111])
            self.assertEqual(manifest_desc["builds"][0]["usb_ids"], ["046d:c358"])

            # Recycled branch with an unrelated commit must NOT inherit #111 or 046d:c358.
            out_recycled = p / "out-recycled"
            rc_recycled = tbm.main(
                [
                    "stage",
                    "--input", str(raw),
                    "--output", str(out_recycled),
                    "--branch", "test/reuse",
                    "--commit", recycled_sha,
                    "--built-at", "2026-12-29T13:00:00Z",
                    "--messages-file", str(p / "new-msgs.txt"),
                    "--existing-manifest", str(p / "prev.json"),
                    "--active-branches-file", str(p / "active.txt"),
                    "--repo-dir", str(repo),
                    "--main-ref", "refs/heads/main",
                ]
            )
            self.assertEqual(rc_recycled, 0)
            manifest_recycled = json.loads((out_recycled / tbm.MANIFEST_NAME).read_text(encoding="utf-8"))
            self.assertEqual(manifest_recycled["builds"][0]["issues"], [222])
            self.assertEqual(manifest_recycled["builds"][0]["usb_ids"], [])

    def test_rejects_unvalidated_refs_and_inputs(self) -> None:
        for bad_ref in ("", "--all", "main", "HEAD~1", "refs/heads/../etc", "refs/tags/v1..v2", "refs/heads/a.lock"):
            with self.subTest(bad_ref=bad_ref):
                self.assertFalse(tbm.is_valid_git_ref(bad_ref))
        for good_ref in ("refs/remotes/origin/main", "refs/tags/v0.20.0", "refs/heads/main", SHA1):
            with self.subTest(good_ref=good_ref):
                self.assertTrue(tbm.is_valid_git_ref(good_ref))

        for bad_branch in ("", "-bad", "test/../evil", "test//a", "test/a.lock", "test/a@{1}", "test/a;id"):
            with self.subTest(bad_branch=bad_branch):
                self.assertFalse(tbm.is_valid_branch(bad_branch))

        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            raw = p / "raw"
            out = p / "out"
            raw.mkdir()
            (raw / "app.exe").write_bytes(b"exe")
            for bad_args in (
                ["--main-ref", "--all"],
                ["--latest-stable-ref", "v0.20.0..HEAD"],
                ["--repo", "../evil"],
                ["--tag", "-bad"],
                ["--built-at", "not-a-timestamp"],
                ["--run-url", "https://evil.example/runs/1"],
            ):
                with self.subTest(bad_args=bad_args):
                    with self.assertRaises(SystemExit):
                        tbm.main(
                            [
                                "stage",
                                "--input", str(raw),
                                "--output", str(out),
                                "--branch", "test/foo",
                                "--commit", SHA1,
                                *bad_args,
                            ]
                        )


if __name__ == "__main__":
    unittest.main()
