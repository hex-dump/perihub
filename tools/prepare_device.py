#!/usr/bin/env python3
"""Build a verified local patch for a single open, unambiguous, auto-add-ready device request.

  python3 -I tools/prepare_device.py ISSUE --patch PATH

Read-only against GitHub (never edits issues, branches, PRs, or workflows) and leaves the
working checkout untouched by delegating to `tools/auto_add.py --dry-run --patch ABS_PATH`.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Callable

# Support running with `python3 -I tools/prepare_device.py`.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import auto_add  # noqa: E402
import device_queue  # noqa: E402
import triage  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
EXPECTED_REPO = "hex-dump/perihub"
ISSUE_RE = re.compile(r"^[1-9][0-9]{0,5}$")
SHA_RE = re.compile(r"^[0-9a-f]{40}$")
TEST_BRANCH_PREFIX = "test/"
DUPLICATE_LABEL = "duplicate"
BLOCKED_LABELS = (DUPLICATE_LABEL, device_queue.WAITING_LABEL)
GITHUB_REMOTE_RE = re.compile(
    r"^(?:(?:https?|ssh|git)://(?:[^@/\s]+@)?github\.com/|git@github\.com:)"
    r"([A-Za-z0-9._-]+/[A-Za-z0-9._-]+?)(?:\.git)?/?$",
    re.I,
)


class Blocked(Exception):
    """Raised when the request or checkout is not eligible for local patch preparation."""


def parse_github_remote(url: str) -> str | None:
    """Return owner/repo for a GitHub remote URL, or None for non-GitHub/invalid URLs."""
    match = GITHUB_REMOTE_RE.fullmatch((url or "").strip())
    return match.group(1) if match else None


def validate_issue_arg(raw: str) -> int:
    """Validate a strict positive numeric issue number."""
    if not isinstance(raw, str) or not ISSUE_RE.fullmatch(raw):
        raise Blocked(f"invalid issue number {raw!r}: expected a positive integer (1-6 digits)")
    return int(raw)


def validate_patch_path(raw: str | Path) -> Path:
    """Validate --patch without resolving a symlink leaf, reusing auto_add.validate_patch_path."""
    if not str(raw).strip():
        raise Blocked("--patch path must not be empty")
    try:
        return auto_add.validate_patch_path(Path(raw).expanduser())
    except auto_add.Fail as exc:
        raise Blocked(str(exc)) from exc


def _run_subprocess(cmd: list[str], cwd: Path) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)


def check_local_repo(
    repo: Path,
    *,
    runner: Callable[[list[str], Path], subprocess.CompletedProcess] = _run_subprocess,
) -> str:
    """Verify repo is a clean checkout of hex-dump/perihub based on local origin/main.

    Returns the local `refs/remotes/origin/main` SHA.
    """
    top = runner(["git", "rev-parse", "--show-toplevel"], repo)
    if top.returncode != 0 or not top.stdout.strip():
        raise Blocked(f"not a git repository: {repo}")

    remote = runner(["git", "remote", "get-url", "origin"], repo)
    if remote.returncode != 0:
        raise Blocked("git remote 'origin' is not configured")
    slug = parse_github_remote(remote.stdout.strip())
    if not slug or slug.lower() != EXPECTED_REPO:
        found = f" ({slug})" if slug else ""
        raise Blocked(f"git remote 'origin' does not point to {EXPECTED_REPO}{found}")

    status = runner(["git", "status", "--porcelain", "--untracked-files=no"], repo)
    if status.returncode != 0:
        raise Blocked("failed to inspect git status")
    if status.stdout.strip():
        raise Blocked("checkout has uncommitted tracked changes; start from a clean checkout")

    head = runner(["git", "rev-parse", "--verify", "HEAD"], repo)
    if head.returncode != 0 or not SHA_RE.fullmatch(head.stdout.strip()):
        raise Blocked("failed to resolve HEAD commit")

    origin_main = runner(["git", "rev-parse", "--verify", "refs/remotes/origin/main"], repo)
    origin_main_sha = origin_main.stdout.strip()
    if origin_main.returncode != 0 or not SHA_RE.fullmatch(origin_main_sha):
        raise Blocked("refs/remotes/origin/main not found; fetch origin/main first")

    anc = runner(["git", "merge-base", "--is-ancestor", "refs/remotes/origin/main", "HEAD"], repo)
    if anc.returncode != 0:
        raise Blocked("HEAD is not based on origin/main; rebase or checkout origin/main first")

    return origin_main_sha


def _fetch_open_prs_raw(reader: device_queue.GitHubReader) -> tuple[list[device_queue.OpenPR], list[dict]]:
    out = reader._runner(
        ["api", "--paginate", f"repos/{reader.repo}/pulls?state=open&per_page=100", "--jq", ".[]"]
    )
    open_prs: list[device_queue.OpenPR] = []
    raw_prs: list[dict] = []
    for item in device_queue._parse_jsonl(out):
        if not isinstance(item, dict):
            continue
        number = item.get("number")
        head = item.get("head") if isinstance(item.get("head"), dict) else {}
        head_ref = head.get("ref") or item.get("headRefName") or ""
        if type(number) is int and number > 0 and isinstance(head_ref, str) and head_ref:
            url = str(item.get("html_url") or item.get("url") or "")
            open_prs.append(device_queue.OpenPR(number=number, head_ref=head_ref, url=url))
            raw_prs.append(
                {
                    "number": number,
                    "head_ref": head_ref,
                    "title": str(item.get("title") or ""),
                    "body": str(item.get("body") or ""),
                    "url": url,
                }
            )
    return open_prs, raw_prs


def _fetch_test_branches(reader: device_queue.GitHubReader) -> list[str]:
    out = reader._runner(
        ["api", "--paginate", f"repos/{reader.repo}/git/matching-refs/heads/{TEST_BRANCH_PREFIX}", "--jq", ".[] | .ref"]
    )
    branches: list[str] = []
    for line in (out or "").splitlines():
        ref = line.strip().strip('"')
        if not ref:
            continue
        name = ref.removeprefix("refs/heads/")
        if name.startswith(TEST_BRANCH_PREFIX) and name not in branches:
            branches.append(name)
    return sorted(branches)


def _fetch_remote_main_sha(reader: device_queue.GitHubReader) -> str:
    out = reader._runner(["api", f"repos/{reader.repo}/git/ref/heads/main", "--jq", ".object.sha"])
    sha = (out or "").strip().strip('"')
    if not SHA_RE.fullmatch(sha):
        raise Blocked(f"could not resolve current GitHub main commit for {reader.repo}")
    return sha


def _text_mentions_issue(text: str, issue_num: int, repo: str) -> bool:
    if not text:
        return False
    refs = device_queue._extract_issue_refs(text, repo, {issue_num}, self_issue=-1)
    return issue_num in refs


def _text_mentions_usb(text: str, usb: str) -> bool:
    if not text:
        return False
    vendor, product = usb.split(":", 1)
    pattern = re.compile(
        rf"(?<![0-9a-f]){re.escape(vendor)}[:\-]{re.escape(product)}(?![0-9a-f])",
        re.I,
    )
    return bool(pattern.search(text))


def _pid_pattern(usb: str) -> tuple[str, re.Pattern[str]]:
    _, product = usb.split(":", 1)
    return product, re.compile(rf"(?<![0-9a-f]){re.escape(product)}(?![0-9a-f])", re.I)


def _find_conflicting_pr(raw_prs: list[dict], issue_num: int, usb: str, repo: str) -> str | None:
    product, pid_re = _pid_pattern(usb)
    for pr in sorted(raw_prs, key=lambda p: p["number"]):
        num = pr["number"]
        head_ref = pr["head_ref"]
        title = pr["title"]
        body = pr["body"]
        if _text_mentions_usb(head_ref, usb):
            return f"open PR #{num} already targets {usb} (branch {head_ref})"
        if head_ref.startswith(TEST_BRANCH_PREFIX) and pid_re.search(head_ref):
            return f"open PR #{num} has test branch {head_ref} containing product ID {product}"
        if _text_mentions_issue(title, issue_num, repo) or _text_mentions_issue(body, issue_num, repo):
            return f"open PR #{num} ({head_ref}) already references issue #{issue_num}"
        if _text_mentions_usb(title, usb) or _text_mentions_usb(body, usb):
            return f"open PR #{num} ({head_ref}) already references {usb}"
    return None


def _find_conflicting_branch(test_branches: list[str], usb: str) -> str | None:
    product, pid_re = _pid_pattern(usb)
    expected = device_queue.auto_branch_for(usb)
    if expected in test_branches:
        return f"remote branch {expected} already exists"
    for branch in test_branches:
        if _text_mentions_usb(branch, usb):
            return f"remote test branch {branch} already matches {usb}"
        if pid_re.search(branch):
            return f"remote test branch {branch} already contains product ID {product}"
    return None


def _extract_unambiguous_usb(issue: dict) -> tuple[str, dict | None]:
    """Return the single unambiguous USB ID from the issue, rejecting conflicting typed/reported IDs."""
    body = issue.get("body") or ""
    block = triage.read_block(body)
    stripped = triage.without_block(body)
    answers = triage.fields(stripped)
    answers_with_block = triage.from_block(answers, block, triage.app_report(answers))
    saw = answers_with_block.get("What PeriHub saw", "") or stripped

    reported, typed = triage.request_ids(answers_with_block, saw)
    block_usb = triage.usb_id(str(block.get("usb", ""))) if block else None

    reported_unique = list(dict.fromkeys(reported))
    typed_unique = list(dict.fromkeys(typed))

    if len(reported_unique) > 1:
        raise Blocked(
            f"issue #{issue['number']} reports multiple USB IDs ({', '.join(reported_unique)})"
        )
    if len(typed_unique) > 1:
        raise Blocked(
            f"issue #{issue['number']} has multiple typed USB IDs ({', '.join(typed_unique)})"
        )

    sources = [
        (kind, value)
        for kind, value in (
            ("reported", reported_unique[0] if reported_unique else None),
            ("typed", typed_unique[0] if typed_unique else None),
            ("block", block_usb),
        )
        if value
    ]
    distinct = list(dict.fromkeys(value for _, value in sources))
    if len(distinct) > 1:
        detail = ", ".join(f"{kind}={value}" for kind, value in sources)
        raise Blocked(f"issue #{issue['number']} has conflicting USB IDs ({detail})")

    chosen = distinct[0] if distinct else None
    if not chosen or not auto_add.valid_usb(chosen):
        raise Blocked(f"issue #{issue['number']} does not have a valid USB ID")
    return chosen, block


def _validate_target_issue(target: dict | None, issue_num: int, dev_list: list[dict]) -> tuple[dict, str]:
    """Run fast local checks on the target issue before fetching comments, PRs, or branches."""
    if target is None:
        raise Blocked(f"issue #{issue_num} not found in {EXPECTED_REPO}")
    if "pull_request" in target:
        raise Blocked(f"#{issue_num} is a pull request, not a device request")
    if target.get("state") != "open":
        raise Blocked(f"issue #{issue_num} is not open (state: {target.get('state')!r})")
    if bool(target.get("locked")):
        raise Blocked(f"issue #{issue_num} is locked")
    lower_labels = {label.lower() for label in device_queue.issue_labels(target)}
    for label in BLOCKED_LABELS:
        if label.lower() in lower_labels:
            raise Blocked(f"issue #{issue_num} is labelled {label!r}")
    if device_queue.is_test_report(target):
        raise Blocked(f"issue #{issue_num} is a test report, not a device request")
    if not device_queue.is_device_request(target):
        raise Blocked(f"issue #{issue_num} is not a device request")

    usb, block = _extract_unambiguous_usb(target)
    receivers = triage.receiver_ids(dev_list)
    if usb in receivers or (block and block.get("kind") == "receiver"):
        raise Blocked(f"issue #{issue_num} targets receiver USB ID {usb}")
    return target, usb


def _parse_auto_add_result(stdout: str, usb: str) -> dict:
    """Parse and verify the final non-empty JSON line emitted by tools/auto_add.py."""
    lines = [line.strip() for line in (stdout or "").splitlines() if line.strip()]
    if not lines:
        raise Blocked("auto_add.py produced no result (device may already be known or skipped)")
    try:
        result = json.loads(lines[-1])
    except json.JSONDecodeError as exc:
        raise Blocked(f"auto_add.py final stdout line is not valid JSON: {exc}") from exc
    if not isinstance(result, dict):
        raise Blocked("auto_add.py final stdout line must be a JSON object")
    if result.get("usb") != usb:
        raise Blocked(f"auto_add.py returned unexpected USB ID {result.get('usb')!r} for {usb}")
    if not isinstance(result.get("branch"), str) or not result["branch"].strip():
        raise Blocked("auto_add.py result is missing a valid branch name")
    if not isinstance(result.get("name"), str) or not result["name"].strip():
        raise Blocked("auto_add.py result is missing a valid device name")
    if not isinstance(result.get("commit"), str) or not SHA_RE.fullmatch(result["commit"]):
        raise Blocked("auto_add.py result is missing a valid commit SHA")
    return result


def _is_generator_usb(usb: str) -> bool:
    vendor = usb.split(":", 1)[0]
    return any(v == vendor for _, v in auto_add.GENERATORS)


def _write_private_json(path: Path, payload: dict) -> None:
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w", encoding="utf-8") as fh:
        json.dump(payload, fh)


def prepare_device(
    issue_raw: str,
    patch_raw: str | Path,
    *,
    repo: Path = ROOT,
    reader: device_queue.GitHubReader | None = None,
    devices: list[dict] | None = None,
    upstream: dict[str, list[str]] | None = None,
    git_runner: Callable[[list[str], Path], subprocess.CompletedProcess] = _run_subprocess,
    auto_add_runner: Callable[[list[str], Path], subprocess.CompletedProcess] = _run_subprocess,
) -> dict:
    """Validate eligibility and build a verified local patch via tools/auto_add.py --dry-run --patch."""
    issue_num = validate_issue_arg(issue_raw)
    patch_abs = validate_patch_path(patch_raw)

    if reader is not None and reader.repo.lower() != EXPECTED_REPO:
        raise Blocked(f"unsupported repository {reader.repo!r}; only {EXPECTED_REPO} is allowed")

    origin_main_sha = check_local_repo(repo, runner=git_runner)

    gh_reader = reader or device_queue.GitHubReader(repo=EXPECTED_REPO)
    remote_main_sha = _fetch_remote_main_sha(gh_reader)
    if origin_main_sha != remote_main_sha:
        raise Blocked(
            f"local origin/main ({origin_main_sha[:12]}) is not at current GitHub main "
            f"({remote_main_sha[:12]}); fetch and rebase first"
        )

    dev_list = device_queue.load_devices(repo / "site/devices.json") if devices is None else devices
    up_map = device_queue.load_upstream(repo / "tools/upstream-seen.json") if upstream is None else upstream

    issues = gh_reader.fetch_all_issues()
    issue_map = {
        i["number"]: i
        for i in issues
        if isinstance(i, dict) and type(i.get("number")) is int and i["number"] > 0
    }
    target, usb = _validate_target_issue(issue_map.get(issue_num), issue_num, dev_list)

    comments = gh_reader.fetch_issue_comments()
    open_prs, raw_prs = _fetch_open_prs_raw(gh_reader)
    test_branches = _fetch_test_branches(gh_reader)
    auto_branches = [b for b in test_branches if b.startswith(device_queue.AUTO_BRANCH_PREFIX)]

    queue = device_queue.build_queue(
        issues,
        dev_list,
        up_map,
        open_prs=open_prs,
        auto_branches=auto_branches,
        repo=EXPECTED_REPO,
        comments=comments,
        include_tests=True,
    )
    item = next((q for q in queue if q.issue == issue_num), None)
    if item is None:
        raise Blocked(f"issue #{issue_num} was not classified as an eligible request")

    if item.status != "auto-add-ready" or not item.auto_addable:
        raise Blocked(f"issue #{issue_num} is not auto-add-ready (status: {item.status}; {item.next_step})")
    if item.pending_labels:
        raise Blocked(f"issue #{issue_num} has pending labels: {', '.join(item.pending_labels)}")
    if item.usb != usb:
        raise Blocked(f"issue #{issue_num} USB ID mismatch (queue={item.usb!r}, request={usb!r})")
    if item.ambiguous_usb:
        raise Blocked(f"issue #{issue_num} has an ambiguous/shared USB ID: {item.ambiguity_note or usb}")

    duplicate_issues = sorted(
        set(item.related_issues) | {q.issue for q in queue if q.issue != issue_num and q.usb == usb}
    )
    if duplicate_issues:
        refs = ", ".join(f"#{n}" for n in duplicate_issues)
        raise Blocked(f"issue #{issue_num} is not unique for {usb}; related open issues: {refs}")

    pr_conflict = _find_conflicting_pr(raw_prs, issue_num, usb, EXPECTED_REPO)
    if pr_conflict:
        raise Blocked(pr_conflict)

    branch_conflict = _find_conflicting_branch(test_branches, usb)
    if branch_conflict:
        raise Blocked(branch_conflict)

    auto_add_script = repo / "tools" / "auto_add.py"
    if not auto_add_script.is_file():
        raise Blocked(f"missing {auto_add_script}")

    is_gen = _is_generator_usb(usb)
    mode = "generator" if is_gen else "sibling"

    with tempfile.TemporaryDirectory(prefix="prepare-device-") as tmp:
        tmp_path = Path(tmp)
        cmd = [
            sys.executable,
            "-I",
            str(auto_add_script),
            usb,
            str(issue_num),
            "--dry-run",
            "--patch",
            str(patch_abs),
        ]
        if is_gen:
            cmd.extend(["--src", str(tmp_path / "src")])
        else:
            req_path = tmp_path / f"issue-{issue_num}.json"
            _write_private_json(req_path, target)
            cmd.extend(["--request", str(req_path)])

        done = auto_add_runner(cmd, repo)

    if done.returncode != 0:
        detail = (done.stderr or done.stdout or "").strip()
        raise Blocked(
            f"auto_add.py failed (exit {done.returncode})" + (f": {detail[-400:]}" if detail else "")
        )

    auto_result = _parse_auto_add_result(done.stdout, usb)

    if patch_abs.is_symlink() or not patch_abs.is_file() or patch_abs.stat().st_size == 0:
        raise Blocked(f"auto_add.py did not write a non-empty patch file at {patch_abs}")

    return {
        "issue": issue_num,
        "usb": usb,
        "model": item.model,
        "mode": mode,
        "patch": str(patch_abs),
        "name": auto_result["name"],
    }


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Build a verified local patch from an open, unambiguous, auto-add-ready device request."
    )
    parser.add_argument("issue", help="Numeric GitHub issue number in hex-dump/perihub")
    parser.add_argument("--patch", required=True, help="Output path for the verified local patch")
    return parser.parse_args(argv)


def main(
    argv: list[str] | None = None,
    *,
    repo: Path = ROOT,
    reader: device_queue.GitHubReader | None = None,
    devices: list[dict] | None = None,
    upstream: dict[str, list[str]] | None = None,
    git_runner: Callable[[list[str], Path], subprocess.CompletedProcess] = _run_subprocess,
    auto_add_runner: Callable[[list[str], Path], subprocess.CompletedProcess] = _run_subprocess,
) -> int:
    args = parse_args(argv)
    try:
        result = prepare_device(
            args.issue,
            args.patch,
            repo=repo,
            reader=reader,
            devices=devices,
            upstream=upstream,
            git_runner=git_runner,
            auto_add_runner=auto_add_runner,
        )
    except (Blocked, RuntimeError, ValueError) as exc:
        print(f"prepare-device: {exc}", file=sys.stderr)
        return 1
    print(json.dumps(result))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
