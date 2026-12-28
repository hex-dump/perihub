#!/usr/bin/env python3
"""Read-only maintainer CLI that builds a compact prioritized queue of open device requests.

  python3 tools/device_queue.py [--repo OWNER/NAME] [--devices PATH] [--upstream PATH] [--include-tests] [--json]

Fetches open & closed issues and issue comments (paginated), open pull request head refs,
and remote test/auto-* branches via `gh`, evaluates each open device request (and, when
`--include-tests` is passed, open test reports as read-only rows) using `tools/triage.py`,
current `site/devices.json`, and `tools/upstream-seen.json`, attaches read-only evidence
matches (exact USB VID:PID in trusted reports, exact retail model across transport/aliases,
and explicit maintainer/author cross-references), and prints a compact prioritized queue.

When a request is auto-addable with no existing branch/PR, not already in the catalogue, and
not labelled "needs maintainer", the exact safe `gh workflow run auto-add.yml` command is
printed as text only. Test-only rows are never auto-added. This tool never writes files,
edits issues, transfers compatibility automatically, or dispatches workflows.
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
TITLE_SUFFIX_RE = re.compile(
    r"\s*(?:[:\-–—]\s*)?(?:[\(\[](?:device request|test report)[\)\]]|(?:device request|test report))\s*$",
    re.I,
)
REPORTS_ITSELF_AS_RE = re.compile(
    r"\s*(?:\(\s*reports\s+itself\s+as\b[^)]*(?:\)|$)|reports\s+itself\s+as\b.*$)",
    re.I,
)
TRAILING_USB_ID_CLAUSE_RE = re.compile(
    r",\s*USB\s*ID\s+[0-9a-f]{4}:[0-9a-f]{4}\b.*$",
    re.I,
)
INVALID_MODEL_RE = re.compile(
    r"^(?:_no\s+response_|usb\s*id\b.*|[0-9a-f]{4}:[0-9a-f]{4})$",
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
    r"^\s*(?:Device:[ \t]*(?!\s*USB\s*ID\b)(.+?)\s*\((?:mouse|keyboard)\),\s*USB\s+ID\s+[0-9a-f]{4}:[0-9a-f]{4}(?:,.*)?|"
    r"Device:[ \t]*(?!\s*USB\s*ID\b)(.+?)(?:,\s*USB\s+ID\s+[0-9a-f]{4}:[0-9a-f]{4}(?:,.*)?)?|"
    r"Mouse:[ \t]*(?!\s*USB\s*ID\b)(.+?)(?:,\s*USB\s+ID\s+[0-9a-f]{4}:[0-9a-f]{4}(?:,.*)?)?|"
    r"Keyboard:[ \t]*(?!\s*USB\s*ID\b)(.+?)(?:,\s*USB\s+ID\s+[0-9a-f]{4}:[0-9a-f]{4}(?:,.*)?)?)\s*$",
    re.I | re.M,
)
ISSUE_URL_NUM_RE = re.compile(r"/issues/(\d+)(?:[#/?]|$)")
PR_REF_PREFIX_RE = re.compile(r"(?:\bpr|\bpull(?:\s+request)?)\s*$", re.I)
SHORTHAND_REF_RE = re.compile(r"(?<![A-Za-z0-9_&#/])#(\d+)\b")
MAINTAINER_ASSOCIATIONS = frozenset({"OWNER", "MEMBER", "COLLABORATOR"})
GENERIC_MODEL_TOKENS = frozenset(
    {
        "mouse",
        "keyboard",
        "kb",
        "receiver",
        "dongle",
        "gaming",
        "device",
        "request",
        "test",
        "report",
        "rgb",
        "optical",
        "mechanical",
        "other",
        "revision",
        "unknown",
        "default",
        "new",
        "hid",
        "composite",
        "controller",
    }
)
TRANSPORT_TOKENS = frozenset(
    {
        "wired",
        "wireless",
        "usb",
        "usbc",
        "usba",
        "cable",
        "cabled",
        "corded",
        "bluetooth",
        "bt",
        "ble",
        "2g",
        "24g",
        "24ghz",
        "4g",
        "4ghz",
        "ghz",
        "rf",
        "dongle",
        "receiver",
        "mode",
        "via",
        "on",
        "only",
        "id",
        "pid",
        "vid",
        "and",
        "or",
    }
)
RECEIVER_TOKENS = frozenset(
    {
        "receiver",
        "dongle",
        "lightspeed",
        "unifying",
        "bolt",
        "hyperspeed",
        "slipstream",
        "nano",
    }
)
OEM_TOKENS = frozenset(
    {
        "sino",
        "wealth",
        "sinowealth",
        "evision",
        "compx",
        "microdia",
        "sonix",
        "holtek",
        "mosart",
        "pixart",
        "telink",
        "nordic",
        "beken",
        "realtek",
        "cypress",
        "elan",
        "chicony",
        "primax",
        "liteon",
        "sunplus",
        "instant",
        "yichip",
        "generic",
        "oem",
        "standard",
        "custom",
        "noname",
    }
)
BRAND_VENDOR_NAMES = {
    "046d": "Logitech",
    "0b05": "ASUS",
    "1038": "SteelSeries",
    "1532": "Razer",
    "1b1c": "Corsair",
    "1e7d": "ROCCAT",
    "2516": "Cooler Master",
}
KNOWN_BRAND_TOKENS = frozenset(
    {
        "razer",
        "logitech",
        "corsair",
        "steelseries",
        "asus",
        "rog",
        "roccat",
        "coolermaster",
        "glorious",
        "pulsar",
        "lamzu",
        "hyperx",
        "redragon",
        "keychron",
        "wooting",
        "zowie",
        "benq",
        "finalmouse",
        "evga",
        "mchose",
        "wraith",
        "ajazz",
        "akko",
        "nuphy",
        "aula",
        "rapoo",
        "fantech",
        "delux",
        "darmoshark",
        "kysona",
        "incott",
        "zaopin",
        "ninjutso",
        "waizowl",
        "scyrox",
        "vxe",
        "vgn",
        "atk",
    }
)
EMBEDDED_USB_RE = re.compile(
    r"(?:(?<![0-9a-z])(?:usb\s*id\s*[:=]?\s*)?(?:0x)?[0-9a-f]{4}\s*:\s*(?:0x)?[0-9a-f]{4}(?![0-9a-z])|"
    r"\bVID[\s_:=#-]*(?:0x)?[0-9a-f]{4}\b.{0,3}?\bPID[\s_:=#-]*(?:0x)?[0-9a-f]{4}\b)",
    re.I,
)
PAREN_GROUP_RE = re.compile(r"[\(\[]([^\)\]]*)[\)\]]")
TRAILING_SEP_RE = re.compile(r"^(.*?)\s*[-–—/,]\s*([^-–—/,]+)$")
BRAND_ALIAS_PATTERNS = (
    (re.compile(r"\bsteel\s+series\b", re.I), "steelseries"),
    (re.compile(r"\bcooler\s+master\b", re.I), "coolermaster"),
    (re.compile(r"\bcorsair\s+gaming\b", re.I), "corsair"),
    (re.compile(r"\bglorious\s+pc\s+gaming\s+race\b", re.I), "glorious"),
    (re.compile(r"\bhp\s+hyperx\b", re.I), "hyperx"),
    (re.compile(r"\brazer\s+inc\.?\b", re.I), "razer"),
    (re.compile(r"^\s*rog\b", re.I), "asus rog"),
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
PRIORITY_TEST_REPORT = 11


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


def is_test_report(issue: dict) -> bool:
    """Identify an open non-PR test report by label or issue template/report structure."""
    if not isinstance(issue, dict) or "pull_request" in issue:
        return False
    if issue.get("state", "open") != "open":
        return False
    labels = issue_labels(issue)
    if DEVICE_REQUEST_LABEL in labels:
        return False
    if TEST_REPORT_LABEL in labels:
        return True
    body = issue.get("body") or ""
    block = triage.read_block(body)
    if block:
        return block.get("form") == "test"
    stripped = triage.without_block(body)
    if triage.form_type(stripped) == TEST_REPORT_LABEL:
        return True
    pasted = triage.pasted(stripped)
    if pasted and pasted[0] == TEST_REPORT_LABEL:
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


def _normalize_model_candidate(raw: str | None, *, max_len: int = 60) -> str | None:
    """Safely normalize a model candidate, rejecting USB ID placeholders and stripping boilerplate."""
    cleaned = _sanitize_text(raw or "", max_len=200)
    if not cleaned:
        return None
    while True:
        updated = TITLE_PREFIX_RE.sub("", cleaned).strip()
        updated = TITLE_SUFFIX_RE.sub("", updated).strip()
        updated = TRAILING_USB_ID_CLAUSE_RE.sub("", updated).strip()
        updated = REPORTS_ITSELF_AS_RE.sub("", updated).strip()
        updated = updated.strip(" -–—:;,")
        if updated == cleaned:
            break
        cleaned = updated
    if not cleaned or INVALID_MODEL_RE.fullmatch(cleaned):
        return None
    return _sanitize_text(cleaned, max_len=max_len)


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
    if answers.get("Device model"):
        candidates.append(answers["Device model"])
    if block and isinstance(block.get("name"), str) and block["name"].strip():
        candidates.append(block["name"])
    text = "\n".join(report_lines) if report_lines else report_text
    model_match = REPORT_MODEL_RE.search(text or "")
    if model_match:
        candidates.append(next(g for g in model_match.groups() if g))
    if issue is not None and not is_comment:
        candidates.append(str(issue.get("title") or ""))
    for candidate in candidates:
        cleaned = _normalize_model_candidate(candidate, max_len=60)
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
            evidence_type = "plain-test-report"
        elif (
            DEVICE_REQUEST_LABEL in labels
            or ftype == DEVICE_REQUEST_LABEL
            or "Device model" in answers
        ):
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

    raw_brand = ""
    if block and isinstance(block.get("brand"), str) and block["brand"].strip():
        raw_brand = block["brand"].strip()
    elif answers.get("Brand"):
        raw_brand = answers["Brand"].strip()
    brand = _sanitize_text(raw_brand, max_len=40) if raw_brand and raw_brand.lower() != "other" else None

    return {
        "evidence_type": evidence_type,
        "usb": usb,
        "model": _extract_report_model(block, answers, lines, report_text, issue=issue, is_comment=is_comment),
        "brand": brand,
        "is_receiver": is_receiver_report or bool(usb and usb in receivers),
        "connection": _extract_connection(block, answers, lines, report_text),
        "version": _extract_version(block, answers, lines, report_text),
    }


def _normalize_brand_text(text: str) -> str:
    out = text.lower()
    out = re.sub(r"\b2\.4(?:\s*g(?:hz)?)?\b", "24ghz", out, flags=re.I)
    out = re.sub(r"\busb\s*-\s*([ca])\b", r"usb\1", out, flags=re.I)
    out = re.sub(r"(?<=[a-z0-9])[ \t]+\+(?=$|\s*[\(\[/,\-–—])", "+", out)
    for pattern, repl in BRAND_ALIAS_PATTERNS:
        out = pattern.sub(repl, out)
    out = re.sub(r"\blogitech\s+g\s+(g\d+[a-z0-9]*)\b", r"logitech \1", out)
    return out


def _infer_brand(
    brand: str | None,
    usb: str | None,
    devices: list[dict] | None,
) -> str | None:
    if brand and brand.lower() != "other":
        brand_tokens = re.findall(r"[a-z0-9]+", _normalize_brand_text(brand))
        if brand_tokens and not all(tok in OEM_TOKENS | GENERIC_MODEL_TOKENS for tok in brand_tokens):
            return " ".join(brand_tokens)
    if usb and USB_RE.fullmatch(usb):
        vendor = usb.split(":", 1)[0]
        if vendor in triage.BRAND_VENDORS:
            if devices is not None:
                known = [d for d, _ in triage.index(devices).get(usb, []) if d.get("kind") != "receiver"]
                brands = sorted({str(d.get("brand") or "").strip() for d in known if d.get("brand")})
                if len(brands) == 1:
                    b_tokens = re.findall(r"[a-z0-9]+", _normalize_brand_text(brands[0]))
                    if b_tokens and not all(tok in OEM_TOKENS | GENERIC_MODEL_TOKENS for tok in b_tokens):
                        return " ".join(b_tokens)
            if vendor in BRAND_VENDOR_NAMES:
                b_tokens = re.findall(r"[a-z0-9]+", _normalize_brand_text(BRAND_VENDOR_NAMES[vendor]))
                if b_tokens:
                    return " ".join(b_tokens)
    return None


def _is_transport_or_generic_segment(segment: str) -> bool:
    tokens = re.findall(r"[a-z0-9]+", _normalize_brand_text(segment))
    if not tokens:
        return True
    allowed = TRANSPORT_TOKENS | {"mouse", "keyboard", "kb", "gaming"}
    return all(tok in allowed for tok in tokens)


def canonical_retail_model(
    model: str | None,
    *,
    brand: str | None = None,
    usb: str | None = None,
    devices: list[dict] | None = None,
    is_receiver: bool = False,
) -> str | None:
    """Normalize an exact retail model name across transport qualifiers and aliases.

    Returns None for generic, OEM-only, receiver-only, or underspecified names so the
    ambiguity guard on generic OEM and receiver IDs is preserved.
    """
    if is_receiver or not model or model == "(unknown model)":
        return None
    if usb and devices is not None and usb in triage.receiver_ids(devices):
        return None

    text = _normalize_model_candidate(model, max_len=120)
    if not text:
        return None

    # Strip embedded USB IDs (e.g. "Razer Viper V3 Pro 1532:00c1", "(1532:00c1)", "VID_1532&PID_00C1").
    text = EMBEDDED_USB_RE.sub(" ", text)

    # Strip parenthetical/bracketed transport, kind, or now-empty USB annotations.
    def _strip_paren(match: re.Match) -> str:
        inner = match.group(1)
        return " " if _is_transport_or_generic_segment(inner) else f" {inner} "

    text = PAREN_GROUP_RE.sub(_strip_paren, text)
    text = " ".join(text.split()).strip(" -–—/,")

    # Strip trailing separator-prefixed transport/kind qualifiers (e.g. "- Wireless", "/ Wired").
    while True:
        sep_match = TRAILING_SEP_RE.match(text)
        if not sep_match or not _is_transport_or_generic_segment(sep_match.group(2)):
            break
        text = sep_match.group(1).strip()

    normalized = _normalize_brand_text(text)
    tokens = re.findall(r"[a-z0-9]+\+*", normalized)
    if not tokens:
        return None

    # Block receiver/dongle-only names before stripping trailing transport tokens.
    if tokens[-1] in ("receiver", "dongle") or all(
        tok in RECEIVER_TOKENS | GENERIC_MODEL_TOKENS | TRANSPORT_TOKENS | KNOWN_BRAND_TOKENS | OEM_TOKENS
        for tok in tokens
    ) and any(tok in RECEIVER_TOKENS for tok in tokens):
        return None

    # Strip trailing standalone transport/kind tokens (e.g. "Wireless", "Wired", "USB", "2.4GHz", "Mouse").
    trailing_strip = TRANSPORT_TOKENS | {"mouse", "keyboard", "kb", "gaming"}
    while tokens and tokens[-1] in trailing_strip:
        tokens.pop()
    if not tokens:
        return None

    # Attach known brand prefix if missing (e.g. "Viper V3 Pro" + brand "Razer" -> "razer viper v3 pro").
    inferred_brand = _infer_brand(brand, usb, devices)
    brand_tokens = inferred_brand.split() if inferred_brand else []
    if brand_tokens and tokens[: len(brand_tokens)] != brand_tokens:
        # Avoid duplicating if the model starts with a sub-brand like "asus rog" when brand is "asus".
        if not (brand_tokens == ["asus"] and tokens[0] == "asus"):
            tokens = brand_tokens + tokens

    # Reject OEM/chip-maker names that do not carry a distinct retail model token.
    non_oem_or_generic = [
        tok
        for tok in tokens
        if tok not in OEM_TOKENS | GENERIC_MODEL_TOKENS | TRANSPORT_TOKENS | RECEIVER_TOKENS
    ]
    if not non_oem_or_generic:
        return None
    if tokens[0] in OEM_TOKENS:
        return None

    # Require at least 2 tokens and at least 1 specific non-brand model token.
    leading_brand_len = 0
    if brand_tokens and tokens[: len(brand_tokens)] == brand_tokens:
        leading_brand_len = len(brand_tokens)
    elif tokens[0] in KNOWN_BRAND_TOKENS:
        leading_brand_len = 1
        if len(tokens) > 1 and tokens[0] == "asus" and tokens[1] == "rog":
            leading_brand_len = 2

    model_part = tokens[leading_brand_len:]
    specific_model_tokens = [
        tok
        for tok in model_part
        if tok not in GENERIC_MODEL_TOKENS | TRANSPORT_TOKENS | RECEIVER_TOKENS | OEM_TOKENS
    ]
    if len(tokens) < 2 or not specific_model_tokens:
        return None

    return " ".join(tokens)


def _model_tokens(model: str | None) -> set[str]:
    if not model or model == "(unknown model)":
        return set()
    cleaned = _normalize_model_candidate(model, max_len=120)
    if not cleaned:
        return set()
    cleaned = EMBEDDED_USB_RE.sub(" ", cleaned)
    return {tok for tok in re.findall(r"[a-z0-9]+\+*", _normalize_brand_text(cleaned)) if tok not in GENERIC_MODEL_TOKENS}


def _strip_leading_brand(canon: str) -> tuple[str | None, str]:
    tokens = canon.split()
    if len(tokens) >= 3 and tokens[0] == "asus" and tokens[1] == "rog":
        return "asus rog", " ".join(tokens[2:])
    if len(tokens) >= 2 and tokens[0] in KNOWN_BRAND_TOKENS:
        return tokens[0], " ".join(tokens[1:])
    return None, canon


def _models_distinct(model_a: str | None, model_b: str | None) -> bool:
    canon_a = canonical_retail_model(model_a)
    canon_b = canonical_retail_model(model_b)
    if canon_a and canon_b:
        if canon_a == canon_b:
            return False
        brand_a, rest_a = _strip_leading_brand(canon_a)
        brand_b, rest_b = _strip_leading_brand(canon_b)
        if rest_a == rest_b and (brand_a is None or brand_b is None or brand_a == brand_b):
            return False
        return True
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
        str(issue.get("title") or ""),
    ]
    for candidate in candidates:
        model = _normalize_model_candidate(candidate, max_len=60)
        if model:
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


def evaluate_test_report(
    issue: dict,
    devices: list[dict],
    open_prs: list[OpenPR],
    auto_branches: set[str],
    receivers: frozenset[str],
) -> QueueItem:
    """Evaluate one open test report into a read-only QueueItem (never auto-added)."""
    number = int(issue["number"])
    labels = issue_labels(issue)
    body = issue.get("body") or ""
    block = triage.read_block(body)
    stripped = triage.without_block(body)
    answers = triage.fields(stripped)
    report = _extract_report_metadata(body, issue=issue, is_comment=False, receivers=receivers)
    usb = report["usb"] if report else None
    model = (report["model"] if report and report.get("model") else None) or extract_model(issue, answers, block)
    branch, pr_num = _match_branch_and_pr(usb, auto_branches, open_prs)

    if pr_num is not None:
        next_step = f"Review test report against PR #{pr_num}"
    elif branch is not None:
        next_step = f"Review test report against branch {branch}"
    elif NEEDS_MAINTAINER_LABEL in labels:
        next_step = "Review test report (needs maintainer)"
    elif WAITING_LABEL in labels:
        next_step = "Test report waiting on reporter reply"
    elif not usb:
        next_step = "Review test report (no USB ID extracted)"
    elif usb in receivers:
        next_step = "Review receiver test report (verify device behind receiver)"
    elif triage.find([usb], devices):
        next_step = "Review test report for known device"
    else:
        next_step = "Review open test report"

    return QueueItem(
        issue=number,
        priority=PRIORITY_TEST_REPORT,
        status="test-report",
        model=model,
        usb=usb,
        branch=branch,
        pr=pr_num,
        auto_addable=False,
        next_step=next_step,
        command=None,
    )


def build_queue(
    issues: Iterable[dict],
    devices: list[dict],
    upstream: dict[str, list[str]],
    open_prs: Iterable[OpenPR] = (),
    auto_branches: Iterable[str] = (),
    repo: str = DEFAULT_REPO,
    comments: Iterable[dict] = (),
    include_tests: bool = False,
) -> list[QueueItem]:
    """Filter device requests (and optionally open test reports), attach read-only evidence, and return a prioritized queue."""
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
    reports_by_model: dict[str, list[dict]] = {}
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
        elif is_test_report(issue):
            if include_tests:
                item = evaluate_test_report(issue, devices, pr_list, branch_set, receivers)
                pending = issue_labels(issue) & {WAITING_LABEL, "needs captures"}
                items.append(replace(item, pending_labels=tuple(sorted(pending))))
            # Use only the tested device, never another USB ID from the diagnostic log.
            block = triage.read_block(issue.get("body") or "")
            if block and block.get("form") == "test":
                usb = str(block.get("usb", "")).lower()
                if USB_RE.fullmatch(usb):
                    by_usb.setdefault(usb, set()).add(num)

        report = _extract_report_metadata(issue.get("body") or "", issue=issue, is_comment=False, receivers=receivers)
        if report:
            issue_reports[num] = report
            entry = {
                "issue": num,
                "state": str(issue.get("state") or "open"),
                "url": _issue_url(issue, repo),
                "comment_id": None,
                **report,
            }
            if report["usb"]:
                reports_by_usb.setdefault(report["usb"], []).append(entry)
            model_key = canonical_retail_model(
                report.get("model"),
                brand=report.get("brand"),
                usb=report.get("usb"),
                devices=devices,
                is_receiver=bool(report.get("is_receiver")),
            )
            if model_key:
                reports_by_model.setdefault(model_key, []).append(entry)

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
            c_entry = {
                "issue": c_issue_num,
                "state": str(c_issue.get("state") or "open"),
                "url": c_url,
                "comment_id": c_id,
                **c_report,
            }
            if c_report["usb"]:
                reports_by_usb.setdefault(c_report["usb"], []).append(c_entry)
            c_model_key = canonical_retail_model(
                c_report.get("model"),
                brand=c_report.get("brand"),
                usb=c_report.get("usb"),
                devices=devices,
                is_receiver=bool(c_report.get("is_receiver")),
            )
            if c_model_key:
                reports_by_model.setdefault(c_model_key, []).append(c_entry)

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
            reports_by_model,
            explicit_links,
            catalogue_index,
            devices,
            receivers,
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


_EVIDENCE_TYPE_RANK = {
    "maintainer-reference": 0,
    "author-reference": 1,
    "structured-test-report": 2,
    "plain-test-report": 3,
    "structured-request": 4,
    "plain-request": 5,
}


def _evidence_sort_key(ev: EvidenceItem) -> tuple:
    reason_lower = (ev.ambiguity_reason or "").lower()
    if ev.match_kind == "explicit-link":
        tier = 0
    elif ev.match_kind == "usb-id" and not ev.ambiguous:
        tier = 1
    elif ev.match_kind == "retail-model":
        tier = 3 if "generic oem" in reason_lower else 2
    else:
        tier = 5 if "receiver" in reason_lower else 4
    type_rank = _EVIDENCE_TYPE_RANK.get(ev.evidence_type, 9)
    state_rank = 0 if ev.state == "open" else 1
    return (
        tier,
        type_rank,
        1 if ev.ambiguous else 0,
        state_rank,
        ev.issue,
        ev.comment_id or 0,
        ev.match_kind,
        ev.evidence_type,
    )


def _collect_evidence(
    item: QueueItem,
    issue_map: dict[int, dict],
    issue_reports: dict[int, dict],
    latest_comment_report: dict[int, dict],
    reports_by_usb: dict[str, list[dict]],
    reports_by_model: dict[str, list[dict]],
    explicit_links: list[dict],
    catalogue_index: dict[str, list[tuple[dict, str]]],
    devices: list[dict],
    receivers: frozenset[str],
) -> tuple[tuple[EvidenceItem, ...], bool, str | None]:
    req_num = item.issue
    req_usb = item.usb
    req_model = item.model
    req_report = issue_reports.get(req_num) or {}
    is_receiver_usb = bool(req_usb and req_usb in receivers)
    catalogue_shared = bool(req_usb and len(catalogue_index.get(req_usb, [])) > 1)
    shared_vendor = bool(req_usb and req_usb.split(":")[0] not in triage.BRAND_VENDORS)

    candidates: dict[tuple[int, int | None, str, str], EvidenceItem] = {}
    usb_matched_sources: set[tuple[int, int | None]] = set()
    shared_usb_issues: set[int] = set()

    if req_usb:
        for entry in reports_by_usb.get(req_usb, []):
            other_num = entry["issue"]
            if other_num == req_num and entry["comment_id"] is None:
                continue
            if other_num == req_num and "test-report" not in entry["evidence_type"]:
                continue
            # A bare transcript in another issue can omit the retail name (#40 vs #393).
            # A conflicting parent is a reason for caution, never proof of a match.
            parent = issue_reports.get(other_num) or {}
            parent_conflict = (
                other_num != req_num
                and not entry.get("model")
                and parent.get("usb") == req_usb
                and _models_distinct(req_model, parent.get("model"))
            )
            distinct_model = _models_distinct(req_model, entry.get("model")) or parent_conflict
            ambiguous = False
            reason: str | None = None
            if is_receiver_usb:
                ambiguous = True
                reason = "shared receiver USB ID"
            elif distinct_model:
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
            usb_matched_sources.add((ev.issue, ev.comment_id))

    req_model_key = canonical_retail_model(
        req_model,
        brand=req_report.get("brand"),
        usb=req_usb,
        devices=devices,
        is_receiver=bool(req_report.get("is_receiver")) or is_receiver_usb,
    )
    if req_model_key:
        for entry in reports_by_model.get(req_model_key, []):
            other_num = entry["issue"]
            if other_num == req_num and entry["comment_id"] is None:
                continue
            if other_num == req_num and "test-report" not in entry["evidence_type"]:
                continue
            if (other_num, entry["comment_id"]) in usb_matched_sources:
                continue
            ev_usb = entry.get("usb")
            ev_is_receiver = bool(entry.get("is_receiver")) or bool(ev_usb and ev_usb in receivers)
            if ev_is_receiver:
                continue
            ev_shared_vendor = bool(ev_usb and ev_usb.split(":")[0] not in triage.BRAND_VENDORS)
            ambiguous = False
            reason = None
            if shared_vendor or ev_shared_vendor:
                ambiguous = True
                if req_usb and ev_usb and req_usb != ev_usb:
                    reason = f"generic OEM USB ID ({ev_usb}); verify hardware revision"
                else:
                    reason = "generic OEM USB ID; verify hardware revision"
            elif req_usb and ev_usb and req_usb != ev_usb:
                ambiguous = True
                reason = f"same retail model with different USB ID ({ev_usb})"
            elif not req_usb or not ev_usb:
                ambiguous = True
                reason = "matched by retail model without matching USB ID"

            ev = EvidenceItem(
                issue=other_num,
                state=entry["state"],
                url=entry["url"],
                evidence_type=entry["evidence_type"],
                match_kind="retail-model",
                usb=ev_usb,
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
        ev_model = other_report.get("model") or _normalize_model_candidate(
            str(other_issue.get("title") or ""), max_len=60
        )
        ambiguous = False
        reason = None
        if is_receiver_usb or (ev_usb and ev_usb in receivers):
            ambiguous = True
            reason = "receiver USB ID involved; verify device ID"
        elif req_usb and ev_usb and req_usb != ev_usb:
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

    evidence = tuple(sorted(candidates.values(), key=_evidence_sort_key))
    ambiguous_usb = bool(is_receiver_usb or shared_usb_issues or catalogue_shared)
    ambiguity_note: str | None = None
    if is_receiver_usb and req_usb:
        ambiguity_note = f"Receiver USB ID {req_usb} is shared across paired devices; verify the device ID behind the receiver"
    elif shared_usb_issues and req_usb:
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
    test_count = sum(1 for i in items if i.status == "test-report")
    request_count = len(items) - test_count
    auto_count = sum(1 for i in items if i.status == "auto-add-ready")
    active_count = sum(1 for i in items if i.status in ("pr-open", "branch-exists"))
    manual_count = sum(1 for i in items if i.status in ("needs-maintainer", "ready-manual"))
    if test_count:
        header = (
            f"Device request queue: {request_count} open requests, {test_count} open test reports "
            f"({auto_count} auto-add ready, {active_count} in progress, {manual_count} manual/maintainer)"
        )
    else:
        header = (
            f"Device request queue: {len(items)} open requests "
            f"({auto_count} auto-add ready, {active_count} in progress, {manual_count} manual/maintainer)"
        )
    lines = [header]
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
                if ev.usb and ev.usb != item.usb:
                    details.append(f"usb: {ev.usb}")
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
    parser.add_argument(
        "--include-tests",
        action="store_true",
        help="Also include open test reports in the queue (read-only; never auto-added)",
    )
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
        include_tests=args.include_tests,
    )
    if args.as_json:
        print(json.dumps([asdict(item) for item in queue], indent=2))
    else:
        print(format_queue(queue))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
