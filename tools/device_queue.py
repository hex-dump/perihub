#!/usr/bin/env python3
"""Read-only maintainer CLI that builds a compact prioritized queue of open device requests.

  python3 tools/device_queue.py [--repo OWNER/NAME] [--devices PATH] [--upstream PATH] [--json]

Fetches open issues (paginated), open pull request head refs, and remote test/auto-* branches
via `gh`, evaluates each device request using `tools/triage.py`, current `site/devices.json`,
and `tools/upstream-seen.json`, and prints a compact prioritized queue.

When a request is auto-addable with no existing branch/PR, not already in the catalogue, and
not labelled "needs maintainer", the exact safe `gh workflow run auto-add.yml` command is
printed as text only. This tool never writes files, edits issues, or dispatches workflows.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from dataclasses import asdict, dataclass, replace
from pathlib import Path
from typing import Callable, Iterable

# Support running with `python3 -I tools/device_queue.py`.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import platforms  # noqa: E402
import triage  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_REPO = "hex-dump/perihub"
DEFAULT_DEVICES = ROOT / "site/devices.json"
DEFAULT_UPSTREAM = ROOT / "tools/upstream-seen.json"

USB_RE = re.compile(r"^[0-9a-f]{4}:[0-9a-f]{4}$")
REPO_RE = re.compile(r"^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$")
ANSI_RE = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")
TITLE_PREFIX_RE = re.compile(r"^(?:\[device request\]|device request)\s*[:\-–—]?\s*", re.I)

AUTO_BRANCH_PREFIX = "test/auto-"
DEVICE_REQUEST_LABEL = "device request"
TEST_REPORT_LABEL = "test report"
NEEDS_MAINTAINER_LABEL = "needs maintainer"
WAITING_LABEL = "waiting for reporter"
READY_LABEL = "ready to add"
WONTFIX_LABEL = "wontfix"

# Priority tiers (lower number = higher priority in queue).
PRIORITY_AUTO_ADD = 1
PRIORITY_REVIEW_PR = 2
PRIORITY_BRANCH_NO_PR = 3
PRIORITY_NEEDS_MAINTAINER = 4
PRIORITY_READY_MANUAL = 5
PRIORITY_ALREADY_KNOWN = 6
PRIORITY_MISSING_USB = 7
PRIORITY_WAITING_REPORTER = 8
PRIORITY_NEEDS_CAPTURES = 9
PRIORITY_OUT_OF_SCOPE = 10


@dataclass(frozen=True)
class OpenPR:
    number: int
    head_ref: str
    url: str = ""


@dataclass(frozen=True)
class QueueItem:
    issue: int
    priority: int
    status: str
    model: str
    usb: str | None
    branch: str | None
    pr: int | None
    auto_addable: bool
    next_step: str
    command: str | None = None
    related_issues: tuple[int, ...] = ()
    pending_labels: tuple[str, ...] = ()


def _run_gh(args: list[str]) -> str:
    done = subprocess.run(["gh", *args], capture_output=True, text=True)
    if done.returncode != 0:
        detail = (done.stderr or done.stdout or "").strip()
        raise RuntimeError(f"gh {' '.join(args)} failed: {detail}")
    return done.stdout


def _parse_jsonl(output: str) -> list:
    items = []
    for line in (output or "").splitlines():
        line = line.strip()
        if line:
            items.append(json.loads(line))
    return items


class GitHubReader:
    """Read-only GitHub fetcher backed by `gh`. Accepts an injectable runner for offline tests."""

    def __init__(self, repo: str = DEFAULT_REPO, runner: Callable[[list[str]], str] | None = None):
        if not REPO_RE.fullmatch(repo):
            raise ValueError(f"Invalid repository name: {repo!r}")
        self.repo = repo
        self._runner = runner or _run_gh

    def fetch_open_issues(self) -> list[dict]:
        out = self._runner(
            ["api", "--paginate", f"repos/{self.repo}/issues?state=open&per_page=100", "--jq", ".[]"]
        )
        return [item for item in _parse_jsonl(out) if isinstance(item, dict) and "pull_request" not in item]

    def fetch_open_prs(self) -> list[OpenPR]:
        out = self._runner(
            ["api", "--paginate", f"repos/{self.repo}/pulls?state=open&per_page=100", "--jq", ".[]"]
        )
        prs: list[OpenPR] = []
        for item in _parse_jsonl(out):
            if not isinstance(item, dict):
                continue
            number = item.get("number")
            head = item.get("head") if isinstance(item.get("head"), dict) else {}
            head_ref = head.get("ref") or item.get("headRefName") or ""
            if type(number) is int and number > 0 and isinstance(head_ref, str) and head_ref:
                prs.append(OpenPR(number=number, head_ref=head_ref, url=str(item.get("html_url") or item.get("url") or "")))
        return prs

    def fetch_auto_branches(self) -> list[str]:
        out = self._runner(
            ["api", "--paginate", f"repos/{self.repo}/git/matching-refs/heads/{AUTO_BRANCH_PREFIX}", "--jq", ".[] | .ref"]
        )
        branches: list[str] = []
        for line in (out or "").splitlines():
            ref = line.strip().strip('"')
            if not ref:
                continue
            name = ref.removeprefix("refs/heads/")
            if name.startswith(AUTO_BRANCH_PREFIX) and name not in branches:
                branches.append(name)
        return sorted(branches)


def issue_labels(issue: dict) -> set[str]:
    out: set[str] = set()
    for label in issue.get("labels", []) or []:
        if isinstance(label, dict) and isinstance(label.get("name"), str):
            out.add(label["name"])
        elif isinstance(label, str):
            out.add(label)
    return out


def is_device_request(issue: dict) -> bool:
    """Identify an open non-PR device request by label or issue template/report structure."""
    if not isinstance(issue, dict) or "pull_request" in issue:
        return False
    if issue.get("state", "open") != "open":
        return False
    labels = issue_labels(issue)
    if DEVICE_REQUEST_LABEL in labels:
        return True
    if TEST_REPORT_LABEL in labels:
        return False
    body = issue.get("body") or ""
    block = triage.read_block(body)
    if block and block.get("form") == "request":
        return True
    stripped = triage.without_block(body)
    if triage.form_type(stripped) == DEVICE_REQUEST_LABEL:
        return True
    pasted = triage.pasted(stripped)
    if pasted and pasted[0] == DEVICE_REQUEST_LABEL:
        return True
    answers = triage.fields(stripped)
    if "Device model" in answers and "USB ID (vendor:product)" in answers:
        return True
    return False


def sanitize_model(text: str, max_len: int = 60) -> str:
    """Return a single-line, printable, compact model name without raw logs or formatting traps."""
    cleaned_raw = ANSI_RE.sub("", text or "")
    first_line = next((line.strip() for line in cleaned_raw.splitlines() if line.strip()), "")
    if not first_line:
        return "(unknown model)"
    printable = "".join(ch if ch.isprintable() else " " for ch in first_line)
    safe = printable.replace("|", "/").replace("`", "").replace("@", "").replace("<", "").replace(">", "")
    compact = " ".join(safe.split())
    if not compact:
        return "(unknown model)"
    if len(compact) > max_len:
        return compact[: max_len - 3].rstrip() + "..."
    return compact


def extract_model(issue: dict, answers: dict[str, str], block: dict | None) -> str:
    """Extract and sanitize the requested device model from structured fields, block, or title."""
    candidates = [
        answers.get("Device model", ""),
        str(block.get("name", "")) if block and block.get("form") == "request" else "",
        TITLE_PREFIX_RE.sub("", str(issue.get("title") or "")),
    ]
    for candidate in candidates:
        model = sanitize_model(candidate)
        if model != "(unknown model)":
            return model
    return "(unknown model)"


def auto_branch_for(usb: str) -> str:
    return f"{AUTO_BRANCH_PREFIX}{usb.replace(':', '-')}"


def format_auto_add_command(issue_number: int, usb: str, repo: str = DEFAULT_REPO) -> str:
    """Build the exact safe `gh workflow run auto-add.yml` command matching workflow_dispatch inputs."""
    if type(issue_number) is not int or issue_number <= 0:
        raise ValueError(f"Invalid issue number: {issue_number!r}")
    if not USB_RE.fullmatch(usb):
        raise ValueError(f"Invalid USB ID: {usb!r}")
    if not REPO_RE.fullmatch(repo):
        raise ValueError(f"Invalid repository name: {repo!r}")
    return f"gh workflow run auto-add.yml --repo {repo} -f issue={issue_number} -f usb={usb}"


def _match_branch_and_pr(
    usb: str | None,
    auto_branches: set[str],
    open_prs: list[OpenPR],
) -> tuple[str | None, int | None]:
    if not usb or not USB_RE.fullmatch(usb):
        return None, None
    expected = auto_branch_for(usb)
    pr_by_head = {pr.head_ref: pr for pr in open_prs}

    if expected in pr_by_head:
        return expected, pr_by_head[expected].number
    if expected in auto_branches:
        return expected, None

    usb_dash = usb.replace(":", "-")
    token_re = re.compile(rf"(?<![0-9a-f]){re.escape(usb_dash)}(?![0-9a-f])", re.I)
    for pr in sorted(open_prs, key=lambda p: p.number):
        if token_re.search(pr.head_ref):
            return pr.head_ref, pr.number
    return None, None


def evaluate_request(
    issue: dict,
    devices: list[dict],
    upstream: dict[str, list[str]],
    open_prs: list[OpenPR],
    auto_branches: set[str],
    repo: str = DEFAULT_REPO,
) -> QueueItem:
    """Evaluate one device request into a prioritized, sanitized QueueItem."""
    number = int(issue["number"])
    labels = issue_labels(issue)
    body = issue.get("body") or ""
    block = triage.read_block(body)
    stripped = triage.without_block(body)
    answers = triage.fields(stripped)
    answers = triage.from_block(answers, block, triage.app_report(answers))
    saw = answers.get("What PeriHub saw", "") or stripped
    model = extract_model(issue, answers, block)

    reported, typed = triage.request_ids(answers, saw)
    main_hit = triage.asked_device(reported, typed, devices)
    software = triage.requested_software(answers, block)

    if WONTFIX_LABEL in labels or triage.is_headset_request(issue, answers, stripped, block):
        usb = (reported or typed or [None])[0]
        return QueueItem(
            issue=number,
            priority=PRIORITY_OUT_OF_SCOPE,
            status="out-of-scope",
            model=model,
            usb=usb,
            branch=None,
            pr=None,
            auto_addable=False,
            next_step="Out of scope; close as not planned",
        )

    if not reported and not typed:
        return QueueItem(
            issue=number,
            priority=PRIORITY_MISSING_USB,
            status="missing-usb",
            model=model,
            usb=None,
            branch=None,
            pr=None,
            auto_addable=False,
            next_step="Ask reporter for USB ID (vvvv:pppp)",
        )

    if main_hit:
        device, usb, _ = main_hit
        branch, pr_num = _match_branch_and_pr(usb, auto_branches, open_prs)
        level = str(device.get("level", "known"))
        extra = " and remove 'ready to add' label" if READY_LABEL in labels else ""
        return QueueItem(
            issue=number,
            priority=PRIORITY_ALREADY_KNOWN,
            status="already-known",
            model=model,
            usb=usb,
            branch=branch,
            pr=pr_num,
            auto_addable=False,
            next_step=f"In local catalogue ({level}). Check version and test results{extra}",
        )

    ids = reported + [u for u in typed if u not in reported and not triage.find([u], devices)]
    if not ids:
        ids = reported or typed
    usb, (_, triage_label) = triage.best_next_steps(ids, "", devices, upstream, None, saw, software)
    from_report = not reported or usb in reported
    can_auto_add = (
        triage_label == READY_LABEL
        and from_report
        and triage.auto_addable(usb, upstream, devices, None, saw)
    )

    branch, pr_num = _match_branch_and_pr(usb, auto_branches, open_prs)
    has_existing_branch = branch is not None or pr_num is not None
    needs_maintainer = NEEDS_MAINTAINER_LABEL in labels or triage_label == NEEDS_MAINTAINER_LABEL

    if pr_num is not None:
        return QueueItem(
            issue=number,
            priority=PRIORITY_REVIEW_PR,
            status="pr-open",
            model=model,
            usb=usb,
            branch=branch,
            pr=pr_num,
            auto_addable=can_auto_add,
            next_step=f"Check the device and CI on PR #{pr_num}",
        )

    if branch is not None:
        return QueueItem(
            issue=number,
            priority=PRIORITY_BRANCH_NO_PR,
            status="branch-exists",
            model=model,
            usb=usb,
            branch=branch,
            pr=None,
            auto_addable=can_auto_add,
            next_step=f"Inspect branch {branch} and open PR",
        )

    if needs_maintainer:
        reason = "label 'needs maintainer'" if NEEDS_MAINTAINER_LABEL in labels else "triage flagged needs maintainer"
        return QueueItem(
            issue=number,
            priority=PRIORITY_NEEDS_MAINTAINER,
            status="needs-maintainer",
            model=model,
            usb=usb,
            branch=None,
            pr=None,
            auto_addable=False,
            next_step=f"Maintainer investigation required ({reason})",
        )

    if can_auto_add and not has_existing_branch:
        cmd = format_auto_add_command(number, usb, repo)
        return QueueItem(
            issue=number,
            priority=PRIORITY_AUTO_ADD,
            status="auto-add-ready",
            model=model,
            usb=usb,
            branch=None,
            pr=None,
            auto_addable=True,
            next_step="Dispatch auto-add workflow",
            command=cmd,
        )

    if triage_label == READY_LABEL or READY_LABEL in labels:
        match = platforms.recognize(usb, saw)
        projects = triage.listed_by(usb, upstream)
        if match and match.platform.found_by_collection:
            step = f"Check auto-detection for {match.platform.name}"
        elif match and match.platform.sibling:
            step = f"Verify collection match ({match.platform.key}); manual add or dispatch with family"
        elif match:
            step = f"Manual driver add ({match.platform.name})"
        elif triage.speaks_hidpp(usb, saw):
            step = "Manual Logitech HID++ add"
        elif projects:
            step = f"Manual add from upstream ({', '.join(projects[:3])})"
        else:
            step = "Manual add (ready to add)"
        return QueueItem(
            issue=number,
            priority=PRIORITY_READY_MANUAL,
            status="ready-manual",
            model=model,
            usb=usb,
            branch=None,
            pr=None,
            auto_addable=False,
            next_step=step,
        )

    if WAITING_LABEL in labels or triage_label == WAITING_LABEL:
        return QueueItem(
            issue=number,
            priority=PRIORITY_WAITING_REPORTER,
            status="waiting-reporter",
            model=model,
            usb=usb,
            branch=None,
            pr=None,
            auto_addable=False,
            next_step="Waiting on reporter reply",
        )

    return QueueItem(
        issue=number,
        priority=PRIORITY_NEEDS_CAPTURES,
        status="needs-captures",
        model=model,
        usb=usb,
        branch=None,
        pr=None,
        auto_addable=False,
        next_step="Check for a USB capture in the issue and replies",
    )


def build_queue(
    issues: Iterable[dict],
    devices: list[dict],
    upstream: dict[str, list[str]],
    open_prs: Iterable[OpenPR] = (),
    auto_branches: Iterable[str] = (),
    repo: str = DEFAULT_REPO,
) -> list[QueueItem]:
    """Filter device requests, evaluate each, and return a prioritized queue."""
    pr_list = list(open_prs)
    branch_set = {b.removeprefix("refs/heads/") for b in auto_branches if b}
    items = []
    by_usb: dict[str, set[int]] = {}
    for issue in issues:
        if is_device_request(issue):
            item = evaluate_request(issue, devices, upstream, pr_list, branch_set, repo=repo)
            pending = issue_labels(issue) & {WAITING_LABEL, "needs captures"}
            items.append(replace(item, pending_labels=tuple(sorted(pending))))
            if item.usb:
                by_usb.setdefault(item.usb, set()).add(item.issue)
        elif (isinstance(issue, dict) and "pull_request" not in issue and issue.get("state", "open") == "open"
              and type(issue.get("number")) is int and TEST_REPORT_LABEL in issue_labels(issue)):
            # Use only the tested device, never another USB ID from the diagnostic log.
            block = triage.read_block(issue.get("body") or "")
            if block and block.get("form") == "test":
                usb = str(block.get("usb", "")).lower()
                if USB_RE.fullmatch(usb):
                    by_usb.setdefault(usb, set()).add(issue["number"])
    # Several owners can request the same USB ID. Never offer two builds for it.
    first: dict[str, int] = {}
    queue = []
    for item in sorted(items, key=lambda item: (item.priority, item.issue)):
        if item.command and item.usb:
            original = first.setdefault(item.usb, item.issue)
            if original != item.issue:
                item = replace(item, status="related", command=None, auto_addable=False,
                               next_step=f"Compare the device with #{original} before adding it")
        related = by_usb.get(item.usb or "", set()) - {item.issue}
        queue.append(replace(item, related_issues=tuple(sorted(related))))
    return queue


def _format_ref(item: QueueItem) -> str:
    if item.branch and item.pr is not None:
        return f"{item.branch} (PR #{item.pr})"
    if item.pr is not None:
        return f"PR #{item.pr}"
    if item.branch:
        return item.branch
    return "none"


def format_queue(items: list[QueueItem]) -> str:
    """Format the prioritized queue as compact terminal text without raw bodies or logs."""
    if not items:
        return "Device request queue: 0 open requests."
    auto_count = sum(1 for i in items if i.status == "auto-add-ready")
    active_count = sum(1 for i in items if i.status in ("pr-open", "branch-exists"))
    manual_count = sum(1 for i in items if i.status in ("needs-maintainer", "ready-manual"))
    lines = [
        f"Device request queue: {len(items)} open requests "
        f"({auto_count} auto-add ready, {active_count} in progress, {manual_count} manual/maintainer)"
    ]
    for item in items:
        usb_text = item.usb or "-"
        ref_text = _format_ref(item)
        lines.append(
            f"#{item.issue} [P{item.priority} {item.status}] {item.model} | {usb_text} | {ref_text} | {item.next_step}"
        )
        if item.pending_labels:
            lines.append("    GitHub: " + ", ".join(item.pending_labels))
        if item.related_issues:
            refs = ", ".join(f"#{number}" for number in item.related_issues)
            lines.append(f"    Same USB ID: {refs}. Verify model and revision before reusing evidence.")
        if item.command:
            lines.append(f"    {item.command}")
    return "\n".join(lines)


def load_devices(path: Path) -> list[dict]:
    data = json.loads(path.read_text(encoding="utf-8"))
    return data["devices"] if isinstance(data, dict) and "devices" in data else data


def load_upstream(path: Path) -> dict[str, list[str]]:
    return json.loads(path.read_text(encoding="utf-8"))


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Read-only maintainer queue of open PeriHub device requests."
    )
    parser.add_argument("--repo", default=DEFAULT_REPO, help=f"GitHub repository (default: {DEFAULT_REPO})")
    parser.add_argument("--devices", type=Path, default=DEFAULT_DEVICES, help="Path to site/devices.json")
    parser.add_argument("--upstream", type=Path, default=DEFAULT_UPSTREAM, help="Path to tools/upstream-seen.json")
    parser.add_argument("--json", action="store_true", dest="as_json", help="Output queue as JSON")
    return parser.parse_args(argv)


def main(
    argv: list[str] | None = None,
    *,
    reader: GitHubReader | None = None,
    devices: list[dict] | None = None,
    upstream: dict[str, list[str]] | None = None,
) -> int:
    args = parse_args(argv)
    gh_reader = reader or GitHubReader(repo=args.repo)
    dev_list = load_devices(args.devices) if devices is None else devices
    up_map = load_upstream(args.upstream) if upstream is None else upstream

    issues = gh_reader.fetch_open_issues()
    open_prs = gh_reader.fetch_open_prs()
    auto_branches = gh_reader.fetch_auto_branches()

    queue = build_queue(
        issues,
        dev_list,
        up_map,
        open_prs=open_prs,
        auto_branches=auto_branches,
        repo=args.repo,
    )
    if args.as_json:
        print(json.dumps([asdict(item) for item in queue], indent=2))
    else:
        print(format_queue(queue))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
