#!/usr/bin/env python3
"""Refresh the bundled report index from public GitHub issues before a release.

  python3 tools/refresh_report_index.py

Fetches all issues from the public REST API via `gh api --paginate --slurp`,
writes the validated JSON array only to a private temporary directory, and
invokes the ignored Rust generator test with `PH_ISSUES` and `PH_SINCE`.
Makes no git mutations and leaves no raw issue data on disk.
"""

from __future__ import annotations

import argparse
import email.utils
import json
import os
import re
import subprocess
import sys
import tempfile
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Callable, TextIO

ROOT = Path(__file__).resolve().parent.parent
REPO = "hex-dump/perihub"
ISSUES_QUERY = "state=all&sort=created&direction=asc&per_page=100"
DEFAULT_OVERLAP_SECONDS = 300
DEFAULT_TEST_FILTER = "generate_github_candidate_index"

_TEST_RESULT_RE = re.compile(
    r"test result:\s+(ok|FAILED)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+"
    r"(\d+)\s+ignored;\s+(\d+)\s+measured;\s+(\d+)\s+filtered out"
)


class RefreshError(RuntimeError):
    """Raised when fetching, validating, or running the report index generator fails."""


def utc_now() -> datetime:
    return datetime.now(timezone.utc)


def format_rfc3339_utc(dt: datetime) -> str:
    return dt.astimezone(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def parse_http_date(header_text: str) -> datetime | None:
    """Extract the last HTTP `Date` header from `gh api --include` output as UTC."""
    blocks = re.split(r"\r?\n\r?\n", header_text.strip())
    found: datetime | None = None
    for block in blocks:
        for line in block.splitlines():
            if ":" not in line:
                continue
            name, value = line.split(":", 1)
            if name.strip().lower() == "date":
                try:
                    dt = email.utils.parsedate_to_datetime(value.strip())
                except (TypeError, ValueError):
                    continue
                if dt is None:
                    continue
                if dt.tzinfo is None:
                    dt = dt.replace(tzinfo=timezone.utc)
                found = dt.astimezone(timezone.utc)
    return found


def compute_since(
    server_time: datetime | None,
    overlap_seconds: int = DEFAULT_OVERLAP_SECONDS,
    now_fn: Callable[[], datetime] = utc_now,
) -> str:
    """Return a conservative UTC RFC3339 watermark prior to the scan."""
    if overlap_seconds < 0:
        raise ValueError("overlap_seconds must be non-negative")
    anchor = server_time if server_time is not None else now_fn()
    if anchor.tzinfo is None:
        anchor = anchor.replace(tzinfo=timezone.utc)
    return format_rfc3339_utc(anchor.astimezone(timezone.utc) - timedelta(seconds=overlap_seconds))


def _run_cmd(
    cmd: list[str],
    *,
    runner: Callable = subprocess.run,
    cwd: Path | None = None,
    env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess:
    try:
        return runner(cmd, cwd=cwd, env=env, capture_output=True, text=True, check=False)
    except FileNotFoundError as exc:
        raise RefreshError(f"command not found: {cmd[0]}") from exc
    except OSError as exc:
        raise RefreshError(f"failed to run {cmd[0]}: {exc}") from exc


def fetch_server_time(repo: str = REPO, runner: Callable = subprocess.run) -> datetime | None:
    """Query GitHub's HTTP Date header prior to scanning issues."""
    cmd = ["gh", "api", "--include", "--method", "HEAD", f"repos/{repo}"]
    result = _run_cmd(cmd, runner=runner)
    if result.returncode != 0:
        detail = (result.stderr or result.stdout or "").strip()
        raise RefreshError(f"gh api HEAD repos/{repo} failed (exit {result.returncode}): {detail}")
    return parse_http_date(result.stdout or "")


def fetch_issues_pages(repo: str = REPO, runner: Callable = subprocess.run) -> object:
    """Fetch all paginated issue pages from GitHub's public REST API."""
    endpoint = f"repos/{repo}/issues?{ISSUES_QUERY}"
    cmd = ["gh", "api", "--paginate", "--slurp", endpoint]
    result = _run_cmd(cmd, runner=runner)
    if result.returncode != 0:
        detail = (result.stderr or "").strip()
        raise RefreshError(f"gh api --paginate --slurp failed (exit {result.returncode}): {detail}")
    try:
        return json.loads(result.stdout)
    except json.JSONDecodeError as exc:
        raise RefreshError(f"gh api returned invalid JSON: {exc}") from exc


def validate_paginated_issues(pages: object) -> list[dict]:
    """Validate slurped paginated REST output and return a flat, duplicate-free issue list."""
    if not isinstance(pages, list) or not pages:
        raise RefreshError("paginated response must be a non-empty JSON array of pages")

    issues: list[dict] = []
    seen_numbers: set[int] = set()
    last_page_idx = len(pages) - 1

    for page_idx, page in enumerate(pages):
        if not isinstance(page, list):
            raise RefreshError(f"page {page_idx + 1} is not a JSON array")
        if not page and page_idx < last_page_idx:
            raise RefreshError(f"page {page_idx + 1} is unexpectedly empty before the final page")
        for item_idx, item in enumerate(page):
            if not isinstance(item, dict):
                raise RefreshError(f"page {page_idx + 1} item {item_idx + 1} is not a JSON object")
            number = item.get("number")
            if isinstance(number, bool) or not isinstance(number, int) or number <= 0:
                raise RefreshError(
                    f"page {page_idx + 1} item {item_idx + 1} has invalid issue number: {number!r}"
                )
            if number in seen_numbers:
                raise RefreshError(f"duplicate issue number in paginated response: #{number}")
            seen_numbers.add(number)
            issues.append(item)

    if not issues:
        raise RefreshError("paginated response contained zero issues")
    return issues


def parse_cargo_test_summary(output: str) -> tuple[int, int]:
    """Return total (passed, failed) across cargo test result lines, or raise if missing."""
    matches = _TEST_RESULT_RE.findall(output)
    if not matches:
        raise RefreshError("cargo test output contained no test result summary")
    total_passed = sum(int(passed) for _, passed, *_ in matches)
    total_failed = sum(int(failed) for _, _, failed, *_ in matches)
    any_failed_status = any(status != "ok" for status, *_ in matches)
    if any_failed_status and total_failed == 0:
        total_failed = 1
    return total_passed, total_failed


def _write_private_json(directory: Path, filename: str, payload: object) -> Path:
    if os.name == "posix":
        os.chmod(directory, 0o700)
    path = (directory / filename).resolve()
    encoded = json.dumps(payload, separators=(",", ":")).encode("utf-8")
    if os.name == "posix":
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        with os.fdopen(fd, "wb") as handle:
            handle.write(encoded)
    else:
        path.write_bytes(encoded)
    return path


def run_generator(
    issues: list[dict],
    since: str,
    *,
    root: Path = ROOT,
    test_filter: str = DEFAULT_TEST_FILTER,
    runner: Callable = subprocess.run,
    stdout: TextIO | None = None,
    stderr: TextIO | None = None,
) -> int:
    """Write issues to a private temp file and run the ignored Rust generator test."""
    out_stream = sys.stdout if stdout is None else stdout
    err_stream = sys.stderr if stderr is None else stderr

    with tempfile.TemporaryDirectory(prefix="perihub-report-index-") as tmp_dir:
        issues_path = _write_private_json(Path(tmp_dir), "issues.json", issues)
        env = os.environ.copy()
        env["PH_ISSUES"] = str(issues_path)
        env["PH_SINCE"] = since
        cmd = [
            "cargo",
            "test",
            "-p",
            "perihub-app",
            test_filter,
            "--",
            "--ignored",
            "--nocapture",
        ]
        result = _run_cmd(cmd, runner=runner, cwd=root, env=env)

    if result.stdout:
        out_stream.write(result.stdout)
    if result.stderr:
        err_stream.write(result.stderr)

    if result.returncode != 0:
        raise RefreshError(f"cargo test failed with exit code {result.returncode}")

    passed, failed = parse_cargo_test_summary(f"{result.stdout or ''}\n{result.stderr or ''}")
    if failed > 0:
        raise RefreshError(f"cargo test reported {failed} failed test(s)")
    if passed == 0:
        raise RefreshError(f"cargo test ran 0 tests for filter {test_filter!r}")
    return passed


def refresh(
    *,
    repo: str = REPO,
    overlap_seconds: int = DEFAULT_OVERLAP_SECONDS,
    test_filter: str = DEFAULT_TEST_FILTER,
    root: Path = ROOT,
    runner: Callable = subprocess.run,
    now_fn: Callable[[], datetime] = utc_now,
    stdout: TextIO | None = None,
    stderr: TextIO | None = None,
) -> tuple[int, str, int]:
    """Fetch, validate, and run the Rust report index generator."""
    if overlap_seconds < 0:
        raise RefreshError("overlap-seconds must be non-negative")
    server_time = fetch_server_time(repo=repo, runner=runner)
    since = compute_since(server_time, overlap_seconds=overlap_seconds, now_fn=now_fn)
    pages = fetch_issues_pages(repo=repo, runner=runner)
    issues = validate_paginated_issues(pages)
    passed = run_generator(
        issues,
        since,
        root=root,
        test_filter=test_filter,
        runner=runner,
        stdout=stdout,
        stderr=stderr,
    )
    return len(issues), since, passed


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Refresh the bundled report index from public GitHub issues."
    )
    parser.add_argument("--repo", default=REPO, help=f"GitHub repository (default: {REPO})")
    parser.add_argument(
        "--overlap-seconds",
        type=int,
        default=DEFAULT_OVERLAP_SECONDS,
        help=f"Seconds subtracted from scan start for PH_SINCE (default: {DEFAULT_OVERLAP_SECONDS})",
    )
    parser.add_argument(
        "--test-filter",
        default=DEFAULT_TEST_FILTER,
        help=f"Ignored cargo test name to run (default: {DEFAULT_TEST_FILTER})",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        issue_count, since, passed = refresh(
            repo=args.repo,
            overlap_seconds=args.overlap_seconds,
            test_filter=args.test_filter,
        )
    except RefreshError as exc:
        print(f"refresh_report_index.py: {exc}", file=sys.stderr)
        return 1
    print(f"Refreshed report index from {issue_count} issues (PH_SINCE={since}, {passed} test passed).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
