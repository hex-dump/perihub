#!/usr/bin/env python3
"""Offline tests of tools/refresh_report_index.py:
  python3 -I -m unittest discover -s tools -p "test_*.py"
"""

from __future__ import annotations

import io
import json
import os
import stat
import subprocess
import sys
import tempfile
import unittest
from datetime import datetime, timezone
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import refresh_report_index as rri  # noqa: E402


def _completed(returncode: int = 0, stdout: str = "", stderr: str = "") -> subprocess.CompletedProcess:
    return subprocess.CompletedProcess(args=[], returncode=returncode, stdout=stdout, stderr=stderr)


class TimeAndSinceTests(unittest.TestCase):
    def test_parses_github_date_header_and_applies_overlap_margin(self):
        headers = (
            "HTTP/2.0 200 OK\r\n"
            "Content-Type: application/json; charset=utf-8\r\n"
            "Date: Wed, 30 Dec 2026 15:10:00 GMT\r\n"
            "\r\n"
        )
        server_time = rri.parse_http_date(headers)
        self.assertEqual(server_time, datetime(2026, 12, 30, 15, 10, 0, tzinfo=timezone.utc))
        self.assertEqual(rri.compute_since(server_time, overlap_seconds=300), "2026-12-30T15:05:00Z")

    def test_uses_last_date_header_across_redirects(self):
        headers = (
            "HTTP/1.1 301 Moved Permanently\r\n"
            "Date: Wed, 30 Dec 2026 15:09:58 GMT\r\n"
            "\r\n"
            "HTTP/2.0 200 OK\r\n"
            "date: Wed, 30 Dec 2026 15:10:00 GMT\r\n"
            "\r\n"
        )
        self.assertEqual(
            rri.parse_http_date(headers),
            datetime(2026, 12, 30, 15, 10, 0, tzinfo=timezone.utc),
        )

    def test_falls_back_to_local_utc_overlap_when_date_header_missing(self):
        fixed_now = datetime(2026, 12, 30, 16, 0, 0, tzinfo=timezone.utc)
        self.assertIsNone(rri.parse_http_date("HTTP/2.0 200 OK\r\nX-Test: 1\r\n\r\n"))
        self.assertEqual(
            rri.compute_since(None, overlap_seconds=600, now_fn=lambda: fixed_now),
            "2026-12-30T15:50:00Z",
        )

    def test_rejects_negative_overlap(self):
        with self.assertRaises(ValueError):
            rri.compute_since(None, overlap_seconds=-1)


class ValidatePaginatedIssuesTests(unittest.TestCase):
    def test_flattens_valid_multipage_slurp_and_allows_empty_trailing_page(self):
        pages = [
            [{"number": 1, "title": "first"}, {"number": 2, "title": "second"}],
            [{"number": 3, "title": "third"}],
            [],
        ]
        flat = rri.validate_paginated_issues(pages)
        self.assertEqual([item["number"] for item in flat], [1, 2, 3])

    def test_rejects_empty_or_non_list_payloads(self):
        for bad in ({}, [], [[]], [{"message": "API rate limit exceeded"}], [[], [{"number": 1}]]):
            with self.subTest(bad=bad):
                with self.assertRaises(rri.RefreshError):
                    rri.validate_paginated_issues(bad)

    def test_rejects_invalid_items_and_issue_numbers(self):
        for bad_item in ("not-a-dict", {}, {"number": 0}, {"number": -5}, {"number": True}, {"number": "1"}):
            with self.subTest(bad_item=bad_item):
                with self.assertRaises(rri.RefreshError):
                    rri.validate_paginated_issues([[bad_item]])

    def test_rejects_duplicate_issue_numbers_across_pages(self):
        pages = [[{"number": 10}, {"number": 11}], [{"number": 11}, {"number": 12}]]
        with self.assertRaisesRegex(rri.RefreshError, "#11"):
            rri.validate_paginated_issues(pages)


class CargoSummaryTests(unittest.TestCase):
    def test_sums_multiple_test_binaries(self):
        output = (
            "running 0 tests\n"
            "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s\n"
            "running 1 test\n"
            "test report_index::generate_github_candidate_index ... ok\n"
            "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 12 filtered out; finished in 0.05s\n"
        )
        self.assertEqual(rri.parse_cargo_test_summary(output), (1, 0))

    def test_fails_when_summary_missing(self):
        with self.assertRaisesRegex(rri.RefreshError, "no test result summary"):
            rri.parse_cargo_test_summary("compiling perihub-app...\n")


class EndToEndOfflineTests(unittest.TestCase):
    def test_refresh_fetches_validates_passes_private_temp_file_and_cleans_up(self):
        calls: list[dict] = []
        observed: dict = {}

        def fake_runner(cmd, cwd=None, env=None, capture_output=True, text=True, check=False):
            calls.append({"cmd": cmd, "cwd": cwd, "env": env})
            if cmd[:4] == ["gh", "api", "--include", "--method"]:
                return _completed(0, stdout="HTTP/2.0 200 OK\r\nDate: Wed, 30 Dec 2026 15:10:00 GMT\r\n\r\n")
            if cmd[:4] == ["gh", "api", "--paginate", "--slurp"]:
                payload = [[{"number": 1, "state": "open"}], [{"number": 2, "state": "closed"}]]
                return _completed(0, stdout=json.dumps(payload))
            if cmd[0] == "cargo":
                issues_path = Path(env["PH_ISSUES"])
                observed["issues_path"] = issues_path
                observed["is_abs"] = issues_path.is_absolute()
                observed["exists_during_run"] = issues_path.exists()
                observed["data"] = json.loads(issues_path.read_text(encoding="utf-8"))
                observed["since"] = env["PH_SINCE"]
                if os.name == "posix":
                    observed["dir_mode"] = stat.S_IMODE(issues_path.parent.stat().st_mode)
                    observed["file_mode"] = stat.S_IMODE(issues_path.stat().st_mode)
                return _completed(
                    0,
                    stdout="running 1 test\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n",
                )
            raise AssertionError(f"unexpected command: {cmd}")

        with tempfile.TemporaryDirectory() as worktree:
            root = Path(worktree)
            out, err = io.StringIO(), io.StringIO()
            count, since, passed = rri.refresh(root=root, runner=fake_runner, stdout=out, stderr=err)
            self.assertEqual((count, since, passed), (2, "2026-12-30T15:05:00Z", 1))
            self.assertEqual(list(root.iterdir()), [])

        self.assertEqual(
            [c["cmd"] for c in calls],
            [
                ["gh", "api", "--include", "--method", "HEAD", "repos/hex-dump/perihub"],
                [
                    "gh",
                    "api",
                    "--paginate",
                    "--slurp",
                    "repos/hex-dump/perihub/issues?state=all&sort=created&direction=asc&per_page=100",
                ],
                [
                    "cargo",
                    "test",
                    "-p",
                    "perihub-app",
                    "generate_github_candidate_index",
                    "--",
                    "--ignored",
                    "--nocapture",
                ],
            ],
        )
        self.assertEqual(calls[2]["cwd"], root)
        self.assertTrue(observed["is_abs"])
        self.assertTrue(observed["exists_during_run"])
        self.assertEqual(observed["data"], [{"number": 1, "state": "open"}, {"number": 2, "state": "closed"}])
        self.assertEqual(observed["since"], "2026-12-30T15:05:00Z")
        self.assertFalse(observed["issues_path"].exists())
        self.assertFalse(observed["issues_path"].parent.exists())
        if os.name == "posix":
            self.assertEqual(observed["dir_mode"], 0o700)
            self.assertEqual(observed["file_mode"], 0o600)

    def test_fails_when_cargo_runs_zero_tests_and_cleans_up_temp_file(self):
        seen_paths: list[Path] = []

        def fake_runner(cmd, cwd=None, env=None, capture_output=True, text=True, check=False):
            seen_paths.append(Path(env["PH_ISSUES"]))
            return _completed(
                0,
                stdout="running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out\n",
            )

        with self.assertRaisesRegex(rri.RefreshError, "ran 0 tests"):
            rri.run_generator(
                [{"number": 1}],
                "2026-12-30T15:05:00Z",
                runner=fake_runner,
                stdout=io.StringIO(),
                stderr=io.StringIO(),
            )
        self.assertEqual(len(seen_paths), 1)
        self.assertFalse(seen_paths[0].exists())
        self.assertFalse(seen_paths[0].parent.exists())

    def test_fails_on_cargo_nonzero_exit(self):
        def fake_runner(cmd, cwd=None, env=None, capture_output=True, text=True, check=False):
            return _completed(101, stderr="error: test failed\n")

        with self.assertRaisesRegex(rri.RefreshError, "exit code 101"):
            rri.run_generator(
                [{"number": 1}],
                "2026-12-30T15:05:00Z",
                runner=fake_runner,
                stdout=io.StringIO(),
                stderr=io.StringIO(),
            )

    def test_fails_on_gh_error_or_invalid_json(self):
        with self.assertRaisesRegex(rri.RefreshError, "exit 1"):
            rri.fetch_issues_pages(runner=lambda *a, **kw: _completed(1, stderr="HTTP 403"))
        with self.assertRaisesRegex(rri.RefreshError, "invalid JSON"):
            rri.fetch_issues_pages(runner=lambda *a, **kw: _completed(0, stdout="{truncated"))

    def test_main_returns_nonzero_on_refresh_error(self):
        stderr = io.StringIO()
        with mock.patch.object(rri, "refresh", side_effect=rri.RefreshError("boom")):
            with mock.patch.object(sys, "stderr", stderr):
                rc = rri.main([])
        self.assertEqual(rc, 1)
        self.assertIn("boom", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
