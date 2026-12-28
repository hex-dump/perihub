#!/usr/bin/env python3
"""Read-only maintainer CLI that builds a compact prioritized queue of open device requests.

  python3 tools/device_queue.py [--repo OWNER/NAME] [--devices PATH] [--upstream PATH] [--json]

Fetches open & closed issues and issue comments (paginated), open pull request head refs,
and remote test/auto-* branches via `gh`, evaluates each open device request using
`tools/triage.py`, current `site/devices.json`, and `tools/upstream-seen.json`, attaches
read-only evidence matches (exact USB VID:PID in trusted reports and explicit maintainer/
author cross-references), and prints a compact prioritized queue.

When a request is auto-addable with no existing branch/PR, not already in the catalogue, and
not labelled "needs maintainer", the exact safe `gh workflow run auto-add.yml` command is
printed as text only. This tool never writes files, edits issues, transfers compatibility
automatically, or dispatches workflows.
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
TITLE_PREFIX_RE = re.compile(
    r"^(?:\[(?:device request|test report)\]|device request|test report)\s*[:\-–—]?\s*",
    re.I,
)
FENCED_CODE_RE = re.compile(r"```.*?```", re.S)
INLINE_CODE_RE = re.compile(r"`[^`\n]*`")
PROTOCOL_FROM_RE = re.compile(r"\bprotocol\s+from\b", re.I)
CONNECTION_LINE_RE = re.compile(r"^\s*Connection:\s*(.+?)\s*$", re.I | re.M)
USB_CONN_PAREN_RE = re.compile(r"^\s*USB ID:\s*[0-9a-f]{4}:[0-9a-f]{4}\s*\(([^)]+)\)", re.I | re.M)
DEVICE_RECEIVER_RE = re.compile(
    r"^\s*Device:\s*(?:.+?,\s*)?USB ID\s+[0-9a-f]{4}:[0-9a-f]{4},\s*(on its [^\n,]+?receiver)\b",
    re.I | re.M,
)
REPORT_MODEL_RE = re.compile(
    r"^\s*(?:Device:\s*(.+?)\s*\((?:mouse|keyboard)\),\s*USB ID\s+[0-9a-f]{4}:[0-9a-f]{4}(?:,.*)?|"
    r"Device:\s*(?!USB ID\b)(.+?)|"
    r"Mouse:\s*(.+?))\s*$",
    re.I | re.M,
)
ISSUE_URL_NUM_RE = re.compile(r"/issues/(\d+)(?:[#/?]|$)")
PR_REF_PREFIX_RE = re.compile(r"(?:\bpr|\bpull(?:\s+request)?)\s*$", re.I)
SHORTHAND_REF_RE = re.compile(r"(?<![A-Za-z0-9_&#/])#(\d+)\b")
MAINTAINER_ASSOCIATIONS = frozenset({"OWNER", "MEMBER", "COLLABORATOR"})
GENERIC_MODEL_TOKENS = frozenset(
    {"mouse", "keyboard", "receiver", "dongle", "gaming", "device", "request", "test", "report"}
)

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
class EvidenceItem:
    issue: int
    state: str
    url: str
    evidence_type: str
    match_kind: str
    usb: str | None = None
    comment_id: int | None = None
    model: str | None = None
    connection: str | None = None
    version: str | None = None
    ambiguous: bool = False
    ambiguity_reason: str | None = None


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
    evidence: tuple[EvidenceItem, ...] = ()
    ambiguous_usb: bool = False
    ambiguity_note: str | None = None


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

    def fetch_all_issues(self) -> list[dict]:
        out = self._runner(
            ["api", "--paginate", f"repos/{self.repo}/issues?state=all&per_page=100", "--jq", ".[]"]
        )
        return [item for item in _parse_jsonl(out) if isinstance(item, dict) and "pull_request" not in item]

    def fetch_issue_comments(self) -> list[dict]:
        out = self._runner(
            ["api", "--paginate", f"repos/{self.repo}/issues/comments?per_page=100", "--jq", ".[]"]
        )
        comments: list[dict] = []
        for item in _parse_jsonl(out):
            if not isinstance(item, dict):
                continue
            html_url = str(item.get("html_url") or "")
            if "/pull/" in html_url:
                continue
            comments.append(item)
        return comments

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


def _sanitize_text(text: str, max_len: int = 80) -> str | None:
    """Return a single-line, printable, sanitized string without raw logs or formatting traps."""
    cleaned_raw = ANSI_RE.sub("", text or "")
    first_line = next((line.strip() for line in cleaned_raw.splitlines() if line.strip()), "")
    if not first_line:
        return None
    printable = "".join(ch if ch.isprintable() else " " for ch in first_line)
    safe = printable.replace("|", "/").replace("`", "").replace("@", "").replace("<", "").replace(">", "")
    compact = " ".join(safe.split())
    if not compact:
        return None
    if len(compact) > max_len:
        return compact[: max_len - 3].rstrip() + "..."
    return compact


def sanitize_model(text: str, max_len: int = 60) -> str:
    """Return a single-line, printable, compact model name without raw logs or formatting traps."""
    return _sanitize_text(text, max_len=max_len) or "(unknown model)"


def _issue_url(issue: dict, repo: str) -> str:
    url = str(issue.get("html_url") or "").strip()
    if url:
        return url
    return f"https://github.com/{repo}/issues/{issue['number']}"


def _comment_issue_number(comment: dict) -> int | None:
    html_url = str(comment.get("html_url") or "")
    if "/pull/" in html_url:
        return None
    for candidate in (str(comment.get("issue_url") or ""), html_url):
        match = ISSUE_URL_NUM_RE.search(candidate)
        if match:
            return int(match.group(1))
    num = comment.get("issue_number")
    return num if type(num) is int and num > 0 else None


def _comment_url(comment: dict, issue_number: int, repo: str) -> str:
    url = str(comment.get("html_url") or "").strip()
    if url:
        return url
    cid = comment.get("id")
    if type(cid) is int and cid > 0:
        return f"https://github.com/{repo}/issues/{issue_number}#issuecomment-{cid}"
    return f"https://github.com/{repo}/issues/{issue_number}"


def _actor_role(actor: dict | None, association: str | None, issue: dict, repo: str) -> str | None:
    if triage.is_bot_user(actor):
        return None
    assoc = str(association or "").upper()
    login = str((actor or {}).get("login") or "").strip().lower()
    repo_owner = repo.split("/", 1)[0].lower()
    if assoc in MAINTAINER_ASSOCIATIONS or (login and login == repo_owner):
        return "maintainer"
    issue_author = str((issue.get("user") or {}).get("login") or "").strip().lower()
    if assoc == "AUTHOR" or (login and issue_author and login == issue_author):
        return "author"
    return None


def _extract_issue_refs(text: str, repo: str, valid_issues: set[int], self_issue: int) -> list[int]:
    """Extract explicit same-repo non-PR issue references (#N or issue URLs), ignoring PRs and code blocks."""
    cleaned = triage.without_block(text or "")
    cleaned = FENCED_CODE_RE.sub(" ", cleaned)
    cleaned = INLINE_CODE_RE.sub(" ", cleaned)
    issue_url_re = re.compile(
        rf"https?://github\.com/{re.escape(repo)}/issues/(\d+)(?:#[A-Za-z0-9_-]+)?(?=$|[\s,.;:!?)\]>])",
        re.I,
    )
    any_url_re = re.compile(r"https?://\S+", re.I)

    found: list[tuple[int, int]] = []
    for match in issue_url_re.finditer(cleaned):
        found.append((match.start(), int(match.group(1))))

    without_urls = any_url_re.sub(lambda m: " " * len(m.group(0)), cleaned)
    for match in SHORTHAND_REF_RE.finditer(without_urls):
        prefix = without_urls[max(0, match.start() - 20) : match.start()]
        if PR_REF_PREFIX_RE.search(prefix):
            continue
        found.append((match.start(), int(match.group(1))))

    refs: list[int] = []
    for _, num in sorted(found, key=lambda pair: pair[0]):
        if num != self_issue and num in valid_issues and num not in refs:
            refs.append(num)
    return refs


def _clean_connection(raw: str) -> str | None:
    cleaned = _sanitize_text(raw, max_len=60)
    if not cleaned or cleaned == "_No response_" or PROTOCOL_FROM_RE.search(cleaned):
        return None
    return cleaned


def _extract_connection(
    block: dict | None,
    answers: dict[str, str],
    report_lines: list[str] | None,
    report_text: str,
) -> str | None:
    if block:
        for key in ("connection", "transport"):
            val = block.get(key)
            if isinstance(val, str):
                cleaned = _clean_connection(val)
                if cleaned:
                    return cleaned
    text = "\n".join(report_lines) if report_lines else report_text
    for regex in (CONNECTION_LINE_RE, USB_CONN_PAREN_RE, DEVICE_RECEIVER_RE):
        match = regex.search(text or "")
        if match:
            cleaned = _clean_connection(match.group(1))
            if cleaned:
                return cleaned
    for key in ("Connection", "Connection type"):
        if key in answers:
            cleaned = _clean_connection(answers[key])
            if cleaned:
                return cleaned
    return None


def _format_version_value(raw: str) -> str | None:
    parsed = triage.version(raw)
    if not parsed:
        return None
    tb = triage.test_build(raw)
    ver = f"{parsed[0]}.{parsed[1]}.{parsed[2]}"
    if tb:
        ver = f"{ver} (test build {tb})"
    return ver


def _extract_version(
    block: dict | None,
    answers: dict[str, str],
    report_lines: list[str] | None,
    report_text: str,
) -> str | None:
    if block and isinstance(block.get("version"), str):
        formatted = _format_version_value(block["version"])
        if formatted:
            return formatted
    text = "\n".join(report_lines) if report_lines else report_text
    match = triage.REPORT_FIRST.search(text or "")
    if match:
        ver = f"{match.group(1)}.{match.group(2)}.{match.group(3)}"
        if match.group(4):
            ver = f"{ver} (test build {match.group(4)})"
        return ver
    raw_ver = answers.get("PeriHub version", "")
    if raw_ver:
        return _format_version_value(raw_ver)
    return None


def _extract_report_model(
    block: dict | None,
    answers: dict[str, str],
    report_lines: list[str] | None,
    report_text: str,
    issue: dict | None = None,
    *,
    is_comment: bool = False,
) -> str | None:
    candidates: list[str] = []
    if block and isinstance(block.get("name"), str) and block["name"].strip():
        candidates.append(block["name"])
    text = "\n".join(report_lines) if report_lines else report_text
    model_match = REPORT_MODEL_RE.search(text or "")
    if model_match:
        candidates.append(next(g for g in model_match.groups() if g))
    if answers.get("Device model"):
        candidates.append(answers["Device model"])
    if issue is not None and not is_comment:
        candidates.append(TITLE_PREFIX_RE.sub("", str(issue.get("title") or "")))
    for candidate in candidates:
        cleaned = _sanitize_text(candidate, max_len=60)
        if cleaned:
            return cleaned
    return None


def _pasted_report_lines(stripped: str) -> list[str] | None:
    raw_lines = [line.rstrip() for line in (stripped or "").splitlines() if not line.startswith("```")]
    start = next((i for i, line in enumerate(raw_lines) if triage.REPORT_FIRST.match(line.strip())), None)
    if start is None:
        return None
    return [line.strip() if i == 0 else line for i, line in enumerate(raw_lines[start:])]


def _extract_report_metadata(
    body: str,
    *,
    issue: dict | None = None,
    is_comment: bool = False,
    receivers: frozenset[str] = frozenset(),
) -> dict | None:
    """Extract trusted report metadata (preferring machine block) without leaking raw logs."""
    block = triage.read_block(body or "")
    stripped = triage.without_block(body or "")
    answers = triage.fields(stripped)
    lines = triage.app_report(answers) or _pasted_report_lines(stripped)

    evidence_type: str | None = None
    if block:
        evidence_type = "structured-test-report" if block.get("form") == "test" else "structured-request"
    elif lines:
        second = lines[1] if len(lines) > 1 else ""
        if (
            second.startswith(("Receiver: ", "Mouse: "))
            or (second.startswith("Device: ") and ", USB ID " in second)
            or (issue is not None and not is_comment and TEST_REPORT_LABEL in issue_labels(issue))
            or triage.form_type(stripped) == TEST_REPORT_LABEL
        ):
            evidence_type = "plain-test-report"
        else:
            evidence_type = "plain-request"
    elif issue is not None and not is_comment:
        labels = issue_labels(issue)
        ftype = triage.form_type(stripped)
        if TEST_REPORT_LABEL in labels or ftype == TEST_REPORT_LABEL:
            if answers.get("USB ID (vendor:product)") or triage.report_ids(stripped):
                evidence_type = "plain-test-report"
        elif (
            DEVICE_REQUEST_LABEL in labels
            or ftype == DEVICE_REQUEST_LABEL
            or ("Device model" in answers and "USB ID (vendor:product)" in answers)
        ):
            if answers.get("USB ID (vendor:product)") or triage.report_ids(answers.get("What PeriHub saw", "")):
                evidence_type = "plain-request"

    if evidence_type is None:
        return None

    report_text = "\n".join(lines) if lines else (answers.get("What PeriHub saw", "") if not is_comment else "")
    block_usb = triage.usb_id(str(block.get("usb", ""))) if block else None
    reported_ids = triage.report_ids(report_text)
    typed_ids = triage.usb_ids(answers.get("USB ID (vendor:product)", "")) if not is_comment else []

    if block_usb:
        candidate_ids = [block_usb]
    elif reported_ids:
        candidate_ids = reported_ids
    else:
        candidate_ids = typed_ids

    non_receiver = [u for u in candidate_ids if u not in receivers]
    is_receiver_report = bool(
        (block and block.get("kind") == "receiver")
        or (lines and len(lines) > 1 and lines[1].startswith("Receiver: "))
    )
    usb = non_receiver[0] if non_receiver else (candidate_ids[0] if is_receiver_report and candidate_ids else None)

    return {
        "evidence_type": evidence_type,
        "usb": usb,
        "model": _extract_report_model(block, answers, lines, report_text, issue=issue, is_comment=is_comment),
        "connection": _extract_connection(block, answers, lines, report_text),
        "version": _extract_version(block, answers, lines, report_text),
    }


def _model_tokens(model: str | None) -> set[str]:
    if not model or model == "(unknown model)":
        return set()
    return {tok for tok in re.findall(r"[a-z0-9]+", model.lower()) if tok not in GENERIC_MODEL_TOKENS}


def _models_distinct(model_a: str | None, model_b: str | None) -> bool:
    tokens_a = _model_tokens(model_a)
    tokens_b = _model_tokens(model_b)
    if not tokens_a or not tokens_b:
        return False
    return not (tokens_a <= tokens_b or tokens_b <= tokens_a)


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
    comments: Iterable[dict] = (),
) -> list[QueueItem]:
    """Filter device requests, evaluate each, attach read-only evidence, and return a prioritized queue."""
    issue_list = [i for i in issues if isinstance(i, dict) and "pull_request" not in i]
    pr_list = list(open_prs)
    branch_set = {b.removeprefix("refs/heads/") for b in auto_branches if b}
    receivers = triage.receiver_ids(devices)
    catalogue_index = triage.index(devices)

    issue_map: dict[int, dict] = {}
    items: list[QueueItem] = []
    by_usb: dict[str, set[int]] = {}
    issue_reports: dict[int, dict] = {}
    latest_comment_report: dict[int, dict] = {}
    reports_by_usb: dict[str, list[dict]] = {}
    explicit_links: list[dict] = []

    for issue in issue_list:
        num = issue.get("number")
        if type(num) is int and num > 0:
            issue_map[num] = issue

    valid_issue_nums = set(issue_map.keys())

    for num, issue in issue_map.items():
        if is_device_request(issue):
            item = evaluate_request(issue, devices, upstream, pr_list, branch_set, repo=repo)
            pending = issue_labels(issue) & {WAITING_LABEL, "needs captures"}
            items.append(replace(item, pending_labels=tuple(sorted(pending))))
            if item.usb:
                by_usb.setdefault(item.usb, set()).add(item.issue)
        elif issue.get("state", "open") == "open" and TEST_REPORT_LABEL in issue_labels(issue):
            # Use only the tested device, never another USB ID from the diagnostic log.
            block = triage.read_block(issue.get("body") or "")
            if block and block.get("form") == "test":
                usb = str(block.get("usb", "")).lower()
                if USB_RE.fullmatch(usb):
                    by_usb.setdefault(usb, set()).add(num)

        report = _extract_report_metadata(issue.get("body") or "", issue=issue, is_comment=False, receivers=receivers)
        if report:
            issue_reports[num] = report
            if report["usb"]:
                reports_by_usb.setdefault(report["usb"], []).append(
                    {
                        "issue": num,
                        "state": str(issue.get("state") or "open"),
                        "url": _issue_url(issue, repo),
                        "comment_id": None,
                        **report,
                    }
                )

        if not triage.is_bot_user(issue.get("user")):
            role = _actor_role(issue.get("user"), issue.get("author_association"), issue, repo) or "author"
            for target_num in _extract_issue_refs(issue.get("body") or "", repo, valid_issue_nums, num):
                explicit_links.append(
                    {
                        "source_issue": num,
                        "target_issue": target_num,
                        "url": _issue_url(issue, repo),
                        "comment_id": None,
                        "actor_role": role,
                        "report": report,
                    }
                )

    for comment in comments:
        if not isinstance(comment, dict):
            continue
        c_issue_num = _comment_issue_number(comment)
        if c_issue_num is None or c_issue_num not in issue_map:
            continue
        if triage.is_bot_user(comment.get("user")):
            continue
        c_issue = issue_map[c_issue_num]
        c_url = _comment_url(comment, c_issue_num, repo)
        raw_cid = comment.get("id")
        c_id = raw_cid if type(raw_cid) is int and raw_cid > 0 else None
        c_body = comment.get("body") or ""

        c_report = _extract_report_metadata(c_body, issue=c_issue, is_comment=True, receivers=receivers)
        if c_report:
            latest_comment_report[c_issue_num] = c_report
            if c_report["usb"]:
                reports_by_usb.setdefault(c_report["usb"], []).append(
                    {
                        "issue": c_issue_num,
                        "state": str(c_issue.get("state") or "open"),
                        "url": c_url,
                        "comment_id": c_id,
                        **c_report,
                    }
                )

        role = _actor_role(comment.get("user"), comment.get("author_association"), c_issue, repo)
        if role in ("maintainer", "author"):
            for target_num in _extract_issue_refs(c_body, repo, valid_issue_nums, c_issue_num):
                explicit_links.append(
                    {
                        "source_issue": c_issue_num,
                        "target_issue": target_num,
                        "url": c_url,
                        "comment_id": c_id,
                        "actor_role": role,
                        "report": c_report,
                    }
                )

    # Several owners can request the same USB ID. Never offer two builds for it.
    first: dict[str, int] = {}
    queue: list[QueueItem] = []
    for item in sorted(items, key=lambda item: (item.priority, item.issue)):
        if item.command and item.usb:
            original = first.setdefault(item.usb, item.issue)
            if original != item.issue:
                item = replace(
                    item,
                    status="related",
                    command=None,
                    auto_addable=False,
                    next_step=f"Compare the device with #{original} before adding it",
                )
        related = by_usb.get(item.usb or "", set()) - {item.issue}
        evidence, ambiguous_usb, ambiguity_note = _collect_evidence(
            item,
            issue_map,
            issue_reports,
            latest_comment_report,
            reports_by_usb,
            explicit_links,
            catalogue_index,
        )
        queue.append(
            replace(
                item,
                related_issues=tuple(sorted(related)),
                evidence=evidence,
                ambiguous_usb=ambiguous_usb,
                ambiguity_note=ambiguity_note,
            )
        )
    return queue


def _collect_evidence(
    item: QueueItem,
    issue_map: dict[int, dict],
    issue_reports: dict[int, dict],
    latest_comment_report: dict[int, dict],
    reports_by_usb: dict[str, list[dict]],
    explicit_links: list[dict],
    catalogue_index: dict[str, list[tuple[dict, str]]],
) -> tuple[tuple[EvidenceItem, ...], bool, str | None]:
    req_num = item.issue
    req_usb = item.usb
    req_model = item.model
    catalogue_shared = bool(req_usb and len(catalogue_index.get(req_usb, [])) > 1)
    shared_vendor = bool(req_usb and req_usb.split(":")[0] not in triage.BRAND_VENDORS)

    candidates: dict[tuple[int, int | None, str, str], EvidenceItem] = {}
    shared_usb_issues: set[int] = set()

    if req_usb:
        for entry in reports_by_usb.get(req_usb, []):
            other_num = entry["issue"]
            if other_num == req_num and entry["comment_id"] is None:
                continue
            if other_num == req_num and "test-report" not in entry["evidence_type"]:
                continue
            distinct_model = _models_distinct(req_model, entry.get("model"))
            ambiguous = False
            reason: str | None = None
            if distinct_model:
                ambiguous = True
                reason = "shared USB ID with different model"
            elif catalogue_shared:
                ambiguous = True
                reason = "USB ID shared by multiple catalogue devices"
            elif shared_vendor and other_num != req_num:
                ambiguous = True
                reason = "shared chip-maker USB ID"
            if ambiguous and other_num != req_num:
                shared_usb_issues.add(other_num)
            ev = EvidenceItem(
                issue=other_num,
                state=entry["state"],
                url=entry["url"],
                evidence_type=entry["evidence_type"],
                match_kind="usb-id",
                usb=req_usb,
                comment_id=entry["comment_id"],
                model=entry.get("model"),
                connection=entry.get("connection"),
                version=entry.get("version"),
                ambiguous=ambiguous,
                ambiguity_reason=reason,
            )
            candidates[(ev.issue, ev.comment_id, ev.match_kind, ev.evidence_type)] = ev

    for link in explicit_links:
        if link["source_issue"] == req_num:
            other_num = link["target_issue"]
        elif link["target_issue"] == req_num:
            other_num = link["source_issue"]
        else:
            continue
        if other_num == req_num or other_num not in issue_map:
            continue
        other_issue = issue_map[other_num]
        other_report = issue_reports.get(other_num) or latest_comment_report.get(other_num) or {}
        if link["source_issue"] == other_num and link.get("report"):
            other_report = {**other_report, **{k: v for k, v in link["report"].items() if v}}
        ev_usb = other_report.get("usb")
        ev_model = other_report.get("model") or _sanitize_text(
            TITLE_PREFIX_RE.sub("", str(other_issue.get("title") or "")), max_len=60
        )
        ambiguous = False
        reason = None
        if req_usb and ev_usb and req_usb != ev_usb:
            ambiguous = True
            reason = f"linked issue has different USB ID ({ev_usb})"
        elif req_usb and ev_usb and req_usb == ev_usb and (_models_distinct(req_model, ev_model) or shared_vendor):
            ambiguous = True
            reason = "shared USB ID; verify model/revision"
            shared_usb_issues.add(other_num)
        elif req_usb and not ev_usb:
            ambiguous = True
            reason = "linked without matching USB ID"

        ev_type = f"{link['actor_role']}-reference"
        ev = EvidenceItem(
            issue=other_num,
            state=str(other_issue.get("state") or "open"),
            url=link["url"],
            evidence_type=ev_type,
            match_kind="explicit-link",
            usb=ev_usb,
            comment_id=link["comment_id"],
            model=ev_model,
            connection=other_report.get("connection"),
            version=other_report.get("version"),
            ambiguous=ambiguous,
            ambiguity_reason=reason,
        )
        candidates[(ev.issue, ev.comment_id, ev.match_kind, ev.evidence_type)] = ev

    evidence = tuple(
        sorted(
            candidates.values(),
            key=lambda e: (e.issue, e.comment_id or 0, e.match_kind, e.evidence_type),
        )
    )
    ambiguous_usb = bool(shared_usb_issues or catalogue_shared)
    ambiguity_note: str | None = None
    if shared_usb_issues and req_usb:
        refs = ", ".join(f"#{n}" for n in sorted(shared_usb_issues))
        ambiguity_note = f"Shared ambiguous USB ID {req_usb} ({refs}); verify model/revision before reusing evidence"
    elif catalogue_shared and req_usb:
        ambiguity_note = f"USB ID {req_usb} is shared by multiple catalogue devices; verify model/revision"
    return evidence, ambiguous_usb, ambiguity_note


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
        if item.ambiguous_usb and item.ambiguity_note:
            lines.append(f"    Ambiguous USB ID: {item.ambiguity_note}")
        if item.evidence:
            lines.append("    Evidence:")
            for ev in item.evidence:
                meta = [f"#{ev.issue} ({ev.state})", f"[{ev.evidence_type} via {ev.match_kind}]"]
                details = []
                if ev.model:
                    details.append(f"model: {ev.model}")
                if ev.connection:
                    details.append(f"conn: {ev.connection}")
                if ev.version:
                    details.append(f"ver: {ev.version}")
                if ev.ambiguous:
                    details.append(f"ambiguous: {ev.ambiguity_reason or 'yes'}")
                details.append(ev.url)
                lines.append("      - " + " ".join(meta) + " | " + " | ".join(details))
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

    issues = gh_reader.fetch_all_issues()
    comments = gh_reader.fetch_issue_comments()
    open_prs = gh_reader.fetch_open_prs()
    auto_branches = gh_reader.fetch_auto_branches()

    queue = build_queue(
        issues,
        dev_list,
        up_map,
        open_prs=open_prs,
        auto_branches=auto_branches,
        repo=args.repo,
        comments=comments,
    )
    if args.as_json:
        print(json.dumps([asdict(item) for item in queue], indent=2))
    else:
        print(format_queue(queue))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
