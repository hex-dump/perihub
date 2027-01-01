#!/usr/bin/env python3
"""Comments on the issues a change is about, and the "waiting for reporter" label.

  notify.py testbuild SHA RUN_URL RUN_ID [--base origin/main] [--before OLD] [--branch NAME] [--apply]
      a test build of SHA is ready: the open issues named by a "Test: #N" or "Tests: #N, #M" line in
      a commit message new to this push (OLD..SHA, or BASE..SHA for a new branch) get a new comment,
      so they are notified; the earlier test build comments of the same branch are then deleted. Commits
      already on main or on another origin/test/* branch are not new. A plain "#N" does nothing.
  notify.py release VERSION RELEASE_URL [--notes FILE] [--previous-devices FILE] [--devices FILE] [--apply]
      VERSION is published: one comment on each open issue the CHANGELOG notes of that version name,
      quoting those lines (also when the maintainer said it would ship: that comment promised this
      one), plus open device request / test report issues matching devices added or upgraded since
      the previous release's site/devices.json (excluding shared receivers and mismatched models).
      Issues for devices that became supported in this release (or named in a "confirmed ... now
      supported" changelog line) have obsolete labels removed and are closed as completed; issues
      for newly added/upgraded read-only or experimental devices only have "ready to add" removed
      and stay open. The CHANGELOG names an issue as "issue #N" or as a link to it. It mentions
      switching from a test build only if an automatic test build comment was posted since the
      previous release.
  notify.py waiting EVENT.json [--apply]
      the issue_comment event: the maintainer asked something, so the issue is waiting for its
      reporter; the reporter answered, so it is not; a structured PeriHub report comment matching
      a device issue flags it for review (and reopens a closed non-locked, non-duplicate,
      non-wontfix report issue) without clearing unrelated waiting questions.

Without --apply it only says what it would do. Each comment carries a marker, so running twice
posts once. Issue text is only read for "#N" numbers and question marks, never run. Uses the gh
command line, with GH_TOKEN in the workflows.
"""

import json
import re
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

REPO = "hex-dump/perihub"
MAINTAINER = "hex-dump"
TEST_BUILDS_URL = f"https://github.com/{REPO}/releases/tag/test-builds"
WAITING = "waiting for reporter"
# The label tools/remind.py puts on an issue it closed because nobody answered.
NO_ANSWER = "no answer"
# The label used to bring an incoming matching report to a maintainer's attention.
NEEDS_MAINTAINER = "needs maintainer"
REPORT_LABELS = frozenset({"device request", "test report"})
EXCLUDED_LABELS = frozenset({"wontfix", "duplicate"})
READY_TO_ADD = "ready to add"
OBSOLETE_SUPPORTED_LABELS = (WAITING, READY_TO_ADD, NEEDS_MAINTAINER, "needs captures")
LEVEL_RANK = {
    "recognized": 0,
    "read_only": 1,
    "by_memory_format": 2,
    "experimental": 2,
    "supported": 3,
}
LEVEL_TEXT = {
    "read_only": "read-only",
    "experimental": "experimental",
    "supported": "supported",
}
# Shared multi-device receivers whose USB IDs never uniquely identify a single device.
SHARED_RECEIVERS = frozenset({
    "046d:c52b", "046d:c52f", "046d:c532", "046d:c534",
    "046d:c539", "046d:c53a", "046d:c53d", "046d:c53f",
    "046d:c541", "046d:c543", "046d:c545", "046d:c547",
    "046d:c548", "046d:c54d",
    "1b1c:1ba6", "1b1c:1bdc", "1b1c:2b00",
})
# Markers of the automatic comments: they never count as a question to the reporter.
MARKS = ("<!-- perihub-",)

_REPORT_BLOCK_RE = re.compile(r"<!--\s*perihub:report\s*(\{.*?\})\s*-->", re.S)
_USB_EXACT_RE = re.compile(r"^[0-9a-f]{4}:[0-9a-f]{4}$", re.I)
_VERSION_RE = re.compile(r"^\d+\.\d+\.\d+")
_REPORT_HEADER_RE = re.compile(
    r"^\s*PeriHub \d+\.\d+\.\d+(?: \(test build [A-Za-z0-9._/-]+@[0-9a-f]{4,40}\))? on \S+",
    re.M,
)
_REPORT_DETAIL_RE = re.compile(
    r"^\s*(?:Device|Mouse|Keyboard|Receiver|USB ID|Connection|Kind|Interface|Firmware|Battery|DPI|Polling|Buttons|Lighting|Profiles|What PeriHub saw)\b",
    re.I,
)
_WIRELESS_ID_RE = re.compile(
    r"\breceiver ([0-9a-f]{4}):([0-9a-f]{4}), slot \d+, wireless id ([0-9a-f]{4})\b",
    re.I,
)
_DEVICE_REPORT_ID_RE = re.compile(
    r"^\s*(?:USB ID: |Device: (?:.*?, )?USB ID )([0-9a-f]{4}:[0-9a-f]{4})\b",
    re.I | re.M,
)
_RECEIVER_REPORT_ID_RE = re.compile(
    r"^\s*Receiver: (?:.*?, )?USB ID ([0-9a-f]{4}:[0-9a-f]{4})\b",
    re.I | re.M,
)
_USB_FIND_RES = (
    re.compile(r"(?<![0-9a-z])(?:0x)?([0-9a-f]{4})\s*:\s*(?:0x)?([0-9a-f]{4})(?![0-9a-z])", re.I),
    re.compile(r"\bVID[\s_:=#-]*(?:0x)?([0-9a-f]{4})\b.{0,3}?\bPID[\s_:=#-]*(?:0x)?([0-9a-f]{4})\b", re.I),
)
_DEVICE_LINE_RE = re.compile(r"^\s*(?:Device|Mouse|Keyboard):\s*(.+?)\s*$", re.I | re.M)
_BLOCK_FORMS = frozenset({"test", "request"})
_BLOCK_KINDS = frozenset({"mouse", "keyboard", "receiver", "other"})
_BLOCK_CONNECTIONS = frozenset({"usb", "receiver", "bluetooth"})
_BLOCK_OS = frozenset({"Windows", "Linux", "Other"})
_BLOCK_ANSWERS = frozenset({"yes", "no", "unsure", "skipped"})
_BLOCK_CHECKS = frozenset({"passed", "failed", "skipped", "n/a"})
_GENERIC_MODEL_WORDS = frozenset({
    "mouse", "keyboard", "receiver", "dongle", "device", "gaming", "wireless", "wired",
    "usb", "bluetooth", "bt", "optical", "rgb", "hid", "unknown", "other", "request",
    "test", "report", "support", "for", "add", "perihub", "on", "with", "the", "a", "an",
    "and", "of", "issue", "bug", "protocol", "from", "slot", "id",
})
_IGNORED_BRANDS = frozenset({"", "other", "unknown"})

# Request formulas the maintainer really writes (found in the comments on the open issues): the first are polite
# forms, then "if you can / if you'd like / if you have a minute", "it would help", "tell me", "is still what I
# need", and an action asked for with the place to put it ("paste the report here", "send a new report", "reply
# with ..."). A note that only thanks or says what was released matches none of them.
_APOS = "['\u2019]"
REQUEST = re.compile(
    r"\b("
    r"could you|can you|would you|will you|please|let me know|let us know|(?<!will )(?<!would )(?<!to )tell (?:me|us)"
    r"|if you (?:can|could|would|want to|have (?:a|some|the) (?:minute|moment|time))"
    rf"|if you(?:{_APOS}d| would) (?:like|prefer|want) to (?:help|send|share|test|record|capture|check|confirm|add)"
    r"|(?:it|that|this|which) (?:would|will) (?:help|be (?:great|perfect|useful|welcome))|would (?:also )?help"
    r"|(?:is|are) (?:still )?(?:what|all) I need|what I need|we (?:still )?need|I(?:'d| would) need"
    r"|feel free to (?:attach|send|paste|reply|post|write|add)"
    r"|(?<!I'll )(?<!I'd )(?<!will )(?:send|paste|post|attach|write|add)\b[^.\n]{0,60}\b(?:here|in (?:a|your) (?:reply|comment))"
    r"|reply (?:here|with)|a (?:new|fresh|clean) (?:\*\*)?(?:test my device|test|device test)\b[^.\n]{0,20}\breport"
    r")\b",
    re.I,
)


def asks(body: str) -> bool:
    """Whether a comment asks the reader something: a question mark that ends a sentence, or a
    request word. Code, quotes and links do not count (a "?" in a URL is not a question), and nor do
    the automatic comments."""
    if any(m in body for m in MARKS):
        return False
    text = re.sub(r"```.*?```", " ", body, flags=re.S)
    text = re.sub(r"`[^`\n]*`", " ", text)
    text = re.sub(r"https?://\S+", " ", text)
    text = "\n".join(line for line in text.splitlines() if not line.lstrip().startswith(">"))
    return bool(re.search(r"\?(\s|$|[)\"'*_])", text) or REQUEST.search(text))


def gh(*args: str) -> str:
    return subprocess.run(["gh", *args], capture_output=True, text=True, check=True).stdout


def api(path: str) -> list[dict]:
    out = gh("api", "--paginate", path, "--jq", ".[]")
    return [json.loads(line) for line in out.splitlines() if line.strip()]


def git(*args: str) -> str:
    return subprocess.run(["git", *args], capture_output=True, text=True, check=True).stdout


# Only commit subjects are read: bodies often name other issues as examples ("as in #30"), and an
# issue named there is not one the change is about.
def refs(text: str) -> list[int]:
    """The issue numbers "#30", "issue #30" or "issues #24, #26" name, in order, once each."""
    found = []
    for n in re.findall(r"(?<![\w&/#])#(\d{1,6})\b", text):
        if int(n) not in found:
            found.append(int(n))
    return found


def when(stamp: str) -> datetime:
    return datetime.fromisoformat(stamp.replace("Z", "+00:00"))


def post(number: int, body: str, apply: bool) -> None:
    if apply:
        gh("issue", "comment", str(number), "--repo", REPO, "--body", body)


def bot(comment: dict) -> bool:
    return comment["user"]["login"].endswith("[bot]")


def fetch_issue(number: int) -> dict | None:
    """An issue (not a pull request) with that number, or None when missing or a PR."""
    try:
        issue = json.loads(gh("api", f"repos/{REPO}/issues/{number}"))
    except subprocess.CalledProcessError:
        return None
    return issue if "pull_request" not in issue else None


def open_issue(number: int) -> bool:
    """An open issue, not a pull request, with that number."""
    issue = fetch_issue(number)
    return bool(issue and issue.get("state") == "open")


def open_device_issues() -> dict[int, dict]:
    """All open non-PR device request / test report issues, keyed by issue number."""
    found: dict[int, dict] = {}
    for label in ("device%20request", "test%20report"):
        for issue in api(f"repos/{REPO}/issues?state=open&labels={label}&per_page=100"):
            if "pull_request" not in issue and issue.get("state") == "open":
                found[int(issue["number"])] = issue
    return found


def is_ancestor(old: str, new: str) -> bool:
    if not old or set(old) == {"0"}:
        return False
    return subprocess.run(["git", "merge-base", "--is-ancestor", old, new], capture_output=True).returncode == 0


def trailers(log: str) -> list[int]:
    """The issues named in "Test: #N" or "Tests: #N, #M" lines of commit messages, once each. A plain
    "#N" in a message does not count: it is often only a reference."""
    found = []
    for line in log.splitlines():
        m = re.fullmatch(r"\s*Tests?:\s*(#\d{1,6}(?:\s*,\s*#\d{1,6})*)\s*", line, re.I)
        if m:
            for n in refs(m.group(1)):
                if n not in found:
                    found.append(n)
    return found


TESTBUILD_MARK = "<!-- perihub-testbuild"
# <!-- perihub-testbuild:BRANCH:SHA -->, or the older <!-- perihub-testbuild:SHA --> without a branch.
TESTBUILD = re.compile(r"<!-- perihub-testbuild:(?:([^\s:]+):)?[0-9a-f]{7,40} -->")


def new_commits(sha: str, base: str, before: str, branch: str) -> str:
    """The messages of the commits this push brings: before..sha (base..sha for a new branch or when
    before is unknown), without what is on main or on any other test/* branch. A branch merged into a
    stacked one, or main merged into a branch, does not bring its commits again."""
    start = before if before and set(before) != {"0"} and subprocess.run(
        ["git", "cat-file", "-e", before + "^{commit}"], capture_output=True).returncode == 0 else base
    others = [r for r in git("for-each-ref", "--format=%(refname)", "refs/remotes/origin/test/").split()
              if r != f"refs/remotes/origin/{branch}"]
    exclude = [f"^{r}" for r in [base, *others]]
    return git("log", "--format=%B", f"{start}..{sha}", *exclude)


def testbuild(sha: str, url: str, run_id: str, base: str, apply: bool, before: str = "", branch: str = "") -> None:
    sha = git("rev-parse", sha).strip()
    branch = branch.removeprefix("refs/heads/")
    built = when(git("show", "-s", "--format=%cI", sha).strip()).astimezone(timezone.utc)
    mark = f"{TESTBUILD_MARK}:{branch}:{sha} -->"
    for number in trailers(new_commits(sha, base, before, branch)):
        if not open_issue(number):
            continue
        comments = api(f"repos/{REPO}/issues/{number}/comments?per_page=100")
        body = (
            f"New test build of {branch or 'this branch'} for this, from {built:%Y-%m-%d %H:%M} UTC.\n\n"
            f"To try it without signing in to GitHub, open PeriHub (**Settings -> Try a test build**) and search for `#{number}`, "
            f"or download it directly from the [test builds page]({TEST_BUILDS_URL}). "
            f"The workflow run (needs a GitHub sign-in) is also available as a fallback: {url}\n\n"
            "It shows the version number of the last release, that's expected. Install it, connect the device and run "
            "**Test my device**: the report it makes says which test build it is from.\n\n"
            f"{mark}"
        )
        # Only our own test build comments of this branch, or from before the marker had a branch, are
        # replaced; a comment of another branch, or anyone else's, is never touched.
        ours = [
            c for c in comments
            if bot(c) and (m := TESTBUILD.search(c["body"])) and m.group(1) in (None, branch)
        ]
        if any(url in c["body"] or f"actions/runs/{run_id}" in c["body"] for c in comments):
            print(f"#{number}: a comment already has the link of this run")
        # The maintainer posted a test build by hand after this commit, with the steps to try.
        elif not ours and any(
            c["user"]["login"] == MAINTAINER and when(c["created_at"]) > built and "/actions/runs/" in c["body"]
            for c in comments
        ):
            print(f"#{number}: the maintainer already posted a test build for this")
        else:
            # A new comment, so the reporter is notified (an edit would not be); then the old ones go.
            print(f"#{number}: comment with {url}" + (f", delete {len(ours)} old" if ours else ""))
            post(number, body, apply)
            for c in ours if apply else []:
                gh("api", "-X", "DELETE", f"repos/{REPO}/issues/comments/{c['id']}")


def previous_tag(version: str) -> str | None:
    def key(tag: str) -> tuple:
        return tuple(int(n) for n in tag[1:].split("."))

    tags = [t for t in git("tag", "--list", "v*.*.*").split() if re.fullmatch(r"v\d+\.\d+\.\d+", t)]
    older = [t for t in tags if key(t) < key(f"v{version}")]
    return max(older, key=key) if older else None


MAX_LINE = 160
_REPO_ISSUE_LINK_PART = rf"\[(?:issue\s+)?#(\d{{1,6}})\]\(https://github\.com/{re.escape(REPO)}/issues/(\d{{1,6}})\)"
_DETAILS_ISSUE_GROUP = re.compile(
    rf"\(\s*\[(?:issue\s+)?#\d{{1,6}}\]\(https://github\.com/{re.escape(REPO)}/issues/\d{{1,6}}\)"
    rf"(?:\s*(?:,|and|, and)\s*\[(?:issue\s+)?#\d{{1,6}}\]\(https://github\.com/{re.escape(REPO)}/issues/\d{{1,6}}\))*\s*\)",
    re.I,
)
_REPO_ISSUE_LINK_RE = re.compile(_REPO_ISSUE_LINK_PART, re.I)
_CONFIRMED_SUPPORTED_RE = re.compile(r"\bconfirmed\b.*\bnow supported\b", re.I)


def _plain_text(text: str) -> str:
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", text.strip())
    text = re.sub(r"[*`]", "", text)
    return re.sub(r"(?<!\w)_+|_+(?!\w)", "", text)


def _truncate_line(text: str) -> str:
    if len(text) <= MAX_LINE:
        return text
    cut = text[:MAX_LINE]
    # End at a sentence if there is one in the second half, else at a word.
    end = max(cut.rfind(". "), cut.rfind("; "))
    return cut[:end] + "." if end > MAX_LINE // 2 else cut.rsplit(" ", 1)[0] + "..."


def _iter_changelog_bullets(notes: str) -> list[tuple[str, list[str]]]:
    """Split CHANGELOG / release notes into (top_level_line, details_body_lines) pairs."""
    bullets: list[tuple[str, list[str]]] = []
    cur_head: str | None = None
    cur_details: list[str] = []
    in_details = False
    for line in notes.splitlines():
        if line.startswith(("- ", "* ")):
            if cur_head is not None:
                bullets.append((cur_head, cur_details))
            cur_head = line
            cur_details = []
            in_details = False
            continue
        if cur_head is None:
            continue
        if line.startswith("## ") or (line.strip() and not line.startswith((" ", "\t"))):
            bullets.append((cur_head, cur_details))
            cur_head = None
            cur_details = []
            in_details = False
            continue
        stripped = line.strip()
        if stripped.startswith("<details"):
            in_details = True
            after = re.sub(r"^<details[^>]*>\s*(?:<summary>.*?</summary>)?", "", stripped, flags=re.I).strip()
            if after and not after.startswith("</details"):
                cur_details.append(after)
            continue
        if stripped.startswith("</details"):
            in_details = False
            continue
        if in_details and stripped:
            cur_details.append(stripped)
    if cur_head is not None:
        bullets.append((cur_head, cur_details))
    return bullets


def _details_issue_numbers(detail_text: str) -> list[int]:
    """Explicit parenthesized links to this repository's issues inside <details>.
    Incidental mentions like '(as [#80](...) was)', '(#253)' or 'issue #580' are ignored."""
    found: list[int] = []
    for group in _DETAILS_ISSUE_GROUP.findall(detail_text):
        for label_num, url_num in _REPO_ISSUE_LINK_RE.findall(group):
            if label_num == url_num:
                n = int(url_num)
                if n not in found:
                    found.append(n)
    return found


def changelog_lines(notes: str) -> dict[int, list[str]]:
    """For each issue number, the CHANGELOG bullets of the notes that name it, as plain short text.
    Inside <details>, only standalone parenthesized links to this repo's issues (e.g. '([#597](.../issues/597))')
    count, so incidental examples ('as #80 was', '(#253)', 'issue #580') do not notify other issues."""
    out: dict[int, list[str]] = {}
    for head_line, detail_lines in _iter_changelog_bullets(notes):
        # Only "issue #N", "issues #N and #M" and links to this repository's issues ("[#N](…/issues/N)"):
        # other "#N" are pull requests of other projects.
        named = re.findall(r"issues? #\d{1,6}(?:(?:,| and|, and) #\d{1,6})*", head_line, re.I)
        named += [f"#{n}" for n in re.findall(rf"github\.com/{re.escape(REPO)}/issues/(\d{{1,6}})\b", head_line)]
        head_nums = refs(" ".join(named))
        head_plain = _plain_text(head_line.strip().lstrip("-* ").strip())
        head_quote = _truncate_line(head_plain)
        for number in head_nums:
            out.setdefault(number, []).append(head_quote)
        if not detail_lines:
            continue
        detail_text = " ".join(detail_lines)
        detail_nums = [n for n in _details_issue_numbers(detail_text) if n not in head_nums]
        if not detail_nums:
            continue
        details_plain = _plain_text(detail_text)
        sentences = re.split(r"(?<=[.!?])\s+", details_plain)
        head_title = head_plain.rstrip(":").strip()
        for number in detail_nums:
            needle = f"#{number}"
            chosen = next((s for s in sentences if re.search(rf"(?<!\d){re.escape(needle)}(?!\d)", s)), details_plain)
            combined = f"{head_title}: {chosen}" if head_title and chosen else (chosen or head_title)
            out.setdefault(number, []).append(_truncate_line(combined))
    return out


def _catalogue_ids(device: dict) -> list[str]:
    """Every ID the catalogue gives a device (usb_ids, plus bluetooth_id/wireless_id with the device's vendor)."""
    out: list[str] = []
    for uid in device.get("usb_ids", []):
        low = uid.lower()
        if low not in out:
            out.append(low)
    vendors = sorted({uid.split(":")[0].lower() for uid in device.get("usb_ids", []) if ":" in uid})
    if not vendors and device.get("brand") == "Logitech":
        vendors = ["046d"]
    for key in ("bluetooth_id", "wireless_id"):
        product = (device.get(key) or "").lower()
        if re.fullmatch(r"[0-9a-f]{4}", product):
            for vendor in vendors:
                full = f"{vendor}:{product}"
                if full not in out:
                    out.append(full)
    return out


def _catalogue_receivers(*device_lists: list[dict]) -> frozenset[str]:
    rx = set(SHARED_RECEIVERS)
    for devices in device_lists:
        for d in devices:
            if d.get("kind") == "receiver":
                for uid in d.get("usb_ids", []):
                    rx.add(uid.lower())
    return frozenset(rx)


def device_changes(previous_devices: list[dict], current_devices: list[dict]) -> dict[str, dict]:
    """Map each non-receiver USB ID added or upgraded to read_only/experimental/supported in this release
    to {"device": dict, "old_level": str | None, "new_level": str}."""
    receivers = _catalogue_receivers(previous_devices, current_devices)
    old_by_id: dict[str, list[dict]] = {}
    for d in previous_devices:
        if d.get("kind") == "receiver":
            continue
        for uid in _catalogue_ids(d):
            if uid not in receivers:
                old_by_id.setdefault(uid, []).append(d)

    changed: dict[str, dict] = {}
    for d in current_devices:
        if d.get("kind") == "receiver":
            continue
        level = str(d.get("level") or "")
        if level not in LEVEL_TEXT:
            continue
        new_rank = LEVEL_RANK.get(level, -1)
        for uid in _catalogue_ids(d):
            if uid in receivers:
                continue
            prev_list = old_by_id.get(uid, [])
            if not prev_list:
                old_level = None
                advanced = True
            else:
                best_prev = max(prev_list, key=lambda p: LEVEL_RANK.get(str(p.get("level") or ""), -1))
                old_level = str(best_prev.get("level") or "")
                advanced = new_rank > LEVEL_RANK.get(old_level, -1)
            if not advanced:
                continue
            existing = changed.get(uid)
            if existing is None or new_rank > LEVEL_RANK.get(existing["new_level"], -1):
                changed[uid] = {"device": d, "old_level": old_level, "new_level": level}
    return changed


def _issue_primary_id(issue: dict, receivers: frozenset[str] = SHARED_RECEIVERS) -> str | None:
    """Return the single unambiguous non-receiver USB ID an issue is about, or None."""
    title = str(issue.get("title") or "")
    body = str(issue.get("body") or "")
    parent_block = parse_report_block(body)
    stripped = _REPORT_BLOCK_RE.sub("", body)
    fields = _form_fields(stripped)

    extra_rx = set(receivers)
    if parent_block and parent_block.get("receiver"):
        extra_rx.add(parent_block["receiver"])
    report_ids, all_receivers = _extract_report_usb_ids(stripped, extra_rx)
    field_ids = _extract_any_usb_ids(fields.get("usb id (vendor:product)", ""), all_receivers)
    block_ids = {parent_block["usb"]} if parent_block and parent_block["usb"] not in all_receivers else set()

    if report_ids and block_ids and report_ids != block_ids:
        return None
    if report_ids:
        ids = report_ids
    elif block_ids:
        ids = block_ids
    elif field_ids:
        ids = field_ids
    else:
        ids = _extract_any_usb_ids(f"{title}\n{stripped}", all_receivers)
    return next(iter(ids)) if len(ids) == 1 else None


def _device_matches_issue(device: dict, issue: dict) -> bool:
    """Match status_board.matches: brand or model name appears in the issue title so an unrelated
    pasted USB ID (issue #17) does not trigger a false positive."""
    title = str(issue.get("title") or "").lower()
    brand = str(device.get("brand") or "").lower()
    name = str(device.get("name") or "").lower()
    return bool((brand and brand in title) or (name and name in title))


def _load_devices_from_git(ref: str) -> list[dict] | None:
    try:
        out = git("show", f"{ref}:site/devices.json")
    except subprocess.CalledProcessError:
        return None
    try:
        data = json.loads(out)
    except json.JSONDecodeError:
        return None
    devices = data.get("devices") if isinstance(data, dict) else None
    return devices if isinstance(devices, list) else None


def _load_devices_file(path: str) -> list[dict]:
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    return data["devices"]


def _issue_is_eligible(issue: dict) -> bool:
    if "pull_request" in issue or issue.get("state") != "open" or issue.get("locked"):
        return False
    lower_labels = {str(label["name"]).lower() for label in issue.get("labels", [])}
    if not (lower_labels & REPORT_LABELS):
        return False
    if lower_labels & EXCLUDED_LABELS or str(issue.get("state_reason") or "").lower() == "duplicate":
        return False
    return True


def active_test_issues(base: str = "origin/main") -> set[int]:
    """Issues that still have an unmerged test/* branch waiting on them (with non-CHANGELOG changes over base)."""
    found: set[int] = set()
    try:
        refs_out = git("for-each-ref", "--format=%(refname)", "refs/remotes/origin/test/")
    except subprocess.CalledProcessError:
        return found
    for ref in refs_out.split():
        # Skip branches whose non-CHANGELOG tree is already identical to base.
        if subprocess.run(["git", "diff", "--quiet", base, ref, "--", ".", ":!CHANGELOG.md"], capture_output=True).returncode == 0:
            continue
        try:
            log = git("log", "--format=%B", f"{base}..{ref}")
        except subprocess.CalledProcessError:
            continue
        found.update(trailers(log))
    return found


def release(
    version: str,
    url: str,
    notes: str,
    apply: bool,
    *,
    previous_devices: list[dict] | None = None,
    current_devices: list[dict] | None = None,
) -> None:
    mark = f"<!-- perihub-release:{version} -->"
    previous = previous_tag(version)
    since = when(git("log", "-1", "--format=%cI", previous).strip()) if previous else None
    still_testing = active_test_issues()

    if previous_devices is None and previous is not None:
        previous_devices = _load_devices_from_git(previous)
    if current_devices is None and previous_devices is not None:
        current_devices = _load_devices_from_git(f"v{version}")
        if current_devices is None:
            local_devices = Path(__file__).resolve().parent.parent / "site" / "devices.json"
            if local_devices.is_file():
                current_devices = _load_devices_file(str(local_devices))

    changed = (
        device_changes(previous_devices, current_devices)
        if previous_devices is not None and current_devices is not None
        else {}
    )
    receivers = _catalogue_receivers(previous_devices or [], current_devices or [])
    by_changelog = changelog_lines(notes)
    device_issues = open_device_issues() if changed else {}

    # Planned actions per issue number:
    # {number: {"lines": [...], "change": dict | None, "usb": str | None, "confirmed_line": bool, "issue": dict | None}}
    plan: dict[int, dict] = {}
    for number, lines in by_changelog.items():
        confirmed_line = any(_CONFIRMED_SUPPORTED_RE.search(line) for line in lines)
        plan[number] = {
            "lines": list(dict.fromkeys(lines)),
            "change": None,
            "usb": None,
            "confirmed_line": confirmed_line,
            "issue": device_issues.get(number),
        }

    if changed:
        for number, issue in sorted(device_issues.items()):
            if not _issue_is_eligible(issue):
                continue
            uid = _issue_primary_id(issue, receivers)
            if not uid or uid not in changed:
                continue
            change = changed[uid]
            if not _device_matches_issue(change["device"], issue):
                continue
            entry = plan.setdefault(
                number,
                {"lines": [], "change": None, "usb": None, "confirmed_line": False, "issue": issue},
            )
            entry["change"] = change
            entry["usb"] = uid
            entry["issue"] = issue

    said = (mark, f"releases/tag/v{version}", f"{version} is out")
    for number in sorted(plan):
        entry = plan[number]
        lines = entry["lines"]
        change = entry["change"]
        uid = entry["usb"]
        confirmed_line = entry["confirmed_line"]
        issue = entry["issue"]

        # Resolve issue metadata: preserve fast open_issue() check for changelog-only issues when not closing.
        if issue is None:
            if confirmed_line:
                issue = fetch_issue(number)
                if not issue or issue.get("state") != "open":
                    continue
            else:
                if not open_issue(number):
                    continue
        elif issue.get("state") != "open":
            continue

        label_names = {str(label["name"]) for label in issue.get("labels", [])} if issue else set()
        lower_labels = {n.lower() for n in label_names}
        locked = bool(issue.get("locked")) if issue else False
        excluded = bool(lower_labels & EXCLUDED_LABELS) or str((issue or {}).get("state_reason") or "").lower() == "duplicate"
        if locked:
            print(f"#{number}: locked, skipping")
            continue

        become_supported = bool(
            (change and change["new_level"] == "supported" and _issue_is_eligible(issue))
            or (confirmed_line and issue and not excluded and bool(lower_labels & REPORT_LABELS))
        )
        upgraded_not_supported = bool(
            change and change["new_level"] in ("read_only", "experimental") and _issue_is_eligible(issue)
        )

        labels_to_remove: list[str] = []
        if become_supported:
            labels_to_remove = [lbl for lbl in OBSOLETE_SUPPORTED_LABELS if lbl in label_names]
        elif upgraded_not_supported and READY_TO_ADD in label_names:
            labels_to_remove = [READY_TO_ADD]

        comments = api(f"repos/{REPO}/issues/{number}/comments?per_page=100")
        already_told = any(s in c["body"] for c in comments for s in said)
        actions: list[str] = []

        if not already_told:
            recent = [c for c in comments if since is None or when(c["created_at"]) > since]
            switch_hint = number not in still_testing and any(TESTBUILD_MARK in c["body"] for c in recent)
            if lines:
                quoted = "\n".join(f"> {t}" for t in lines)
                body = f"{version} has this: {url}\n\n{quoted}"
                if become_supported:
                    body += (
                        f"\n\nThe device is now confirmed and supported in {version}, so I am closing this issue. "
                        "If anything is still missing or broken, please reply here or open a new report."
                    )
            else:
                dev = change["device"]
                dev_name = f"**{dev['brand']} {dev['name']}** (`{uid}`)"
                if become_supported:
                    body = (
                        f"{version} is out: {url}\n\n"
                        f"The {dev_name} is now confirmed and supported in {version}, so I am closing this issue. "
                        "If anything is still missing or broken, please reply here or open a new report."
                    )
                else:
                    level_word = LEVEL_TEXT[change["new_level"]]
                    body = f"{version} is out: {url}\n\nThe {dev_name} is now in {version} as **{level_word}**."
            if switch_hint:
                body += "\n\nIf you were using the test build, you can switch to the release."
            body += f"\n\n{mark}"
            actions.append(f"comment about {version}")
        else:
            body = ""

        if labels_to_remove:
            actions.append(f"remove labels [{', '.join(labels_to_remove)}]")
        if become_supported:
            actions.append("close (completed)")

        if not actions:
            if already_told:
                print(f"#{number}: already told about {version}")
            continue

        suffix = f" ({uid} {change['old_level'] or 'new'} -> {change['new_level']})" if change else ""
        print(f"#{number}: {', '.join(actions)}{suffix}")
        if body:
            post(number, body, apply)
        if apply and labels_to_remove:
            edit_args: list[str] = []
            for lbl in labels_to_remove:
                edit_args += ["--remove-label", lbl]
            gh("issue", "edit", str(number), "--repo", REPO, *edit_args)
        if apply and become_supported:
            gh("issue", "close", str(number), "--repo", REPO, "--reason", "completed")


def _validate_report_block(raw: object) -> dict | None:
    """Validate one parsed perihub:report v1 JSON object against the app's schema."""
    if not isinstance(raw, dict):
        return None
    if type(raw.get("v")) is not int or raw["v"] != 1:
        return None
    if not isinstance(raw.get("form"), str) or raw.get("form") not in _BLOCK_FORMS:
        return None
    usb = raw.get("usb")
    if not isinstance(usb, str) or not _USB_EXACT_RE.fullmatch(usb):
        return None
    receiver = raw.get("receiver")
    if receiver is not None and (not isinstance(receiver, str) or not _USB_EXACT_RE.fullmatch(receiver)):
        return None
    slot = raw.get("slot")
    if slot is not None and (type(slot) is not int or slot < 0):
        return None
    if not isinstance(raw.get("kind"), str) or raw.get("kind") not in _BLOCK_KINDS:
        return None
    brand = raw.get("brand")
    name = raw.get("name")
    if not isinstance(brand, str) or not isinstance(name, str) or not name.strip():
        return None
    if not isinstance(raw.get("connection"), str) or raw.get("connection") not in _BLOCK_CONNECTIONS:
        return None
    version = raw.get("version")
    if not isinstance(version, str) or not _VERSION_RE.match(version):
        return None
    build = raw.get("build")
    if build is not None and (not isinstance(build, str) or not build.strip()):
        return None
    if not isinstance(raw.get("os"), str) or raw.get("os") not in _BLOCK_OS:
        return None
    answers = raw.get("answers")
    checks = raw.get("checks")
    if not isinstance(answers, dict) or not isinstance(checks, dict):
        return None
    if not all(isinstance(k, str) and isinstance(v, str) and v in _BLOCK_ANSWERS for k, v in answers.items()):
        return None
    if not all(isinstance(k, str) and isinstance(v, str) and v in _BLOCK_CHECKS for k, v in checks.items()):
        return None
    for opt in ("family", "software"):
        if opt in raw and raw[opt] is not None and not isinstance(raw[opt], str):
            return None
    usb_norm = usb.lower()
    receiver_norm = receiver.lower() if receiver else None
    # Conservative: receiver-only or shared-receiver IDs are ambiguous and never uniquely identify a device.
    if raw["kind"] == "receiver" or usb_norm in SHARED_RECEIVERS or (receiver_norm and receiver_norm == usb_norm):
        return None
    return {
        "v": 1,
        "form": raw["form"],
        "usb": usb_norm,
        "receiver": receiver_norm,
        "slot": slot,
        "kind": raw["kind"],
        "brand": brand.strip(),
        "name": name.strip(),
        "connection": raw["connection"],
        "version": version.strip(),
        "build": build.strip() if build else None,
        "os": raw["os"],
        "answers": answers,
        "checks": checks,
    }


def parse_report_block(body: str) -> dict | None:
    """Return the validated perihub:report block if every block in body is valid and consistent."""
    matches = _REPORT_BLOCK_RE.findall(body or "")
    if not matches:
        return None
    parsed: list[dict] = []
    for text in matches:
        try:
            obj = json.loads(text)
        except (ValueError, RecursionError):
            return None
        valid = _validate_report_block(obj)
        if valid is None:
            return None
        parsed.append(valid)
    # Multiple blocks must agree on device USB ID and model name.
    first = parsed[0]
    if any(b["usb"] != first["usb"] or b["name"].lower() != first["name"].lower() for b in parsed[1:]):
        return None
    return first


def _extract_report_usb_ids(text: str, extra_receivers: set[str] | None = None) -> tuple[set[str], set[str]]:
    """Extract (device_ids, receiver_ids) from structured PeriHub report lines."""
    receivers = set(SHARED_RECEIVERS) | (extra_receivers or set())
    devices: set[str] = set()
    for vendor, rpid, wpid in _WIRELESS_ID_RE.findall(text or ""):
        receivers.add(f"{vendor}:{rpid}".lower())
        wid = f"{vendor}:{wpid}".lower()
        if wid not in receivers:
            devices.add(wid)
    for rid in _RECEIVER_REPORT_ID_RE.findall(text or ""):
        receivers.add(rid.lower())
    for did in _DEVICE_REPORT_ID_RE.findall(text or ""):
        low = did.lower()
        if low not in receivers:
            devices.add(low)
    return devices, receivers


def _extract_any_usb_ids(text: str, receivers: set[str]) -> set[str]:
    found: set[str] = set()
    for pat in _USB_FIND_RES:
        for vid, pid in pat.findall(text or ""):
            uid = f"{vid}:{pid}".lower()
            if uid not in receivers:
                found.add(uid)
    return found


def _form_fields(body: str) -> dict[str, str]:
    out: dict[str, str] = {}
    label: str | None = None
    for line in (body or "").splitlines():
        if line.startswith("### "):
            label = line[4:].strip().lower()
            out[label] = ""
        elif label is not None:
            out[label] += line + "\n"
    return {k: v.strip() for k, v in out.items() if v.strip() and v.strip() != "_No response_"}


def _clean_device_line(raw: str) -> str:
    text = re.split(r",\s*(?:USB ID|on its|protocol)\b", raw, maxsplit=1, flags=re.I)[0]
    return re.sub(r"\((?:mouse|keyboard|receiver|other)\)", "", text, flags=re.I).strip()


def _model_tokens(text: str, brand: str = "") -> set[str]:
    cleaned = re.sub(r"(?:0x)?[0-9a-f]{4}\s*:\s*(?:0x)?[0-9a-f]{4}", " ", text or "", flags=re.I)
    cleaned = re.sub(r"\b0x[0-9a-f]{4}\b", " ", cleaned, flags=re.I)
    brand_words = set(re.findall(r"[a-z0-9]+", (brand or "").lower()))
    return {
        tok
        for tok in re.findall(r"[a-z0-9]+", cleaned.lower())
        if tok not in _GENERIC_MODEL_WORDS and tok not in brand_words
    }


def _substantive_report_text(stripped: str, block: dict) -> bool:
    """Verify the comment body has a real PeriHub report header, detail lines, and consistent USB ID."""
    lines = stripped.splitlines()
    start = next((i for i, line in enumerate(lines) if _REPORT_HEADER_RE.match(line)), None)
    if start is None:
        return False
    detail_lines = [
        line.strip()
        for line in lines[start + 1:]
        if line.strip() and not line.strip().startswith("```")
    ]
    if len(detail_lines) < 2 or not any(_REPORT_DETAIL_RE.match(line) for line in detail_lines):
        return False
    extra_rx = {block["receiver"]} if block.get("receiver") else set()
    device_ids, _ = _extract_report_usb_ids(stripped, extra_rx)
    # Require the report text to corroborate block["usb"] with no conflicting device USB IDs.
    return device_ids == {block["usb"]}


def _parent_device_evidence(issue: dict) -> tuple[str, str, list[str], str] | None:
    """Return (usb_id, brand, structured_names, title) for the parent issue, or None if missing/ambiguous."""
    title = str(issue.get("title") or "")
    body = str(issue.get("body") or "")
    parent_block = parse_report_block(body)
    stripped = _REPORT_BLOCK_RE.sub("", body)
    fields = _form_fields(stripped)

    extra_rx = {parent_block["receiver"]} if parent_block and parent_block.get("receiver") else set()
    report_ids, receivers = _extract_report_usb_ids(stripped, extra_rx)
    field_ids = _extract_any_usb_ids(fields.get("usb id (vendor:product)", ""), receivers)

    candidate_ids: set[str] = set()
    if parent_block:
        candidate_ids.add(parent_block["usb"])
    candidate_ids |= report_ids | field_ids
    if not candidate_ids:
        candidate_ids = _extract_any_usb_ids(f"{title}\n{stripped}", receivers)
    # Conservative: require exactly one unambiguous non-receiver USB ID.
    if len(candidate_ids) != 1:
        return None
    parent_usb = next(iter(candidate_ids))

    brand = ""
    if parent_block and parent_block["brand"].lower() not in _IGNORED_BRANDS:
        brand = parent_block["brand"]
    elif fields.get("brand", "").lower() not in _IGNORED_BRANDS:
        brand = fields["brand"]
    else:
        for label in issue.get("labels", []):
            lname = str(label.get("name") or "")
            if lname.startswith("brand: "):
                b = lname[7:].strip()
                if b.lower() not in _IGNORED_BRANDS:
                    brand = b
                    break

    structured_names: list[str] = []
    if parent_block and parent_block["name"]:
        structured_names.append(parent_block["name"])
    for key in ("device", "device name", "model", "device model"):
        if fields.get(key):
            structured_names.append(fields[key])
    for m in _DEVICE_LINE_RE.findall(stripped):
        cleaned = _clean_device_line(m)
        if cleaned:
            structured_names.append(cleaned)
    return parent_usb, brand, structured_names, title


def _models_match(block: dict, parent_brand: str, parent_names: list[str], parent_title: str) -> bool:
    """Conservatively check that comment model/brand evidence matches the parent issue."""
    c_brand = block["brand"].strip().lower()
    p_brand = parent_brand.strip().lower()
    if c_brand not in _IGNORED_BRANDS and p_brand not in _IGNORED_BRANDS and c_brand != p_brand:
        return False

    brand_ctx = f"{block['brand']} {parent_brand}"
    c_tokens = _model_tokens(block["name"], brand_ctx)
    if not c_tokens:
        return False

    parent_token_sets = [_model_tokens(n, brand_ctx) for n in parent_names]
    title_tokens = _model_tokens(parent_title, brand_ctx)
    parent_all = set().union(*parent_token_sets, title_tokens) if (parent_token_sets or title_tokens) else set()
    if not parent_all:
        return False

    c_digits = {t for t in c_tokens if any(ch.isdigit() for ch in t)}
    if not c_digits <= parent_all:
        return False
    for p_toks in parent_token_sets:
        p_digits = {t for t in p_toks if any(ch.isdigit() for ch in t)}
        if p_digits and not p_digits <= c_tokens:
            return False

    if c_tokens <= parent_all:
        return True
    non_empty_parent_sets = [p for p in (*parent_token_sets, title_tokens) if p]
    return any(p <= c_tokens for p in non_empty_parent_sets)


def matching_report_comment(issue: dict, comment_body: str) -> bool:
    """Whether comment_body is a substantive, schema-valid PeriHub report matching issue's USB ID and model."""
    block = parse_report_block(comment_body)
    if block is None:
        return False
    stripped = _REPORT_BLOCK_RE.sub("", comment_body or "")
    if not _substantive_report_text(stripped, block):
        return False
    parent = _parent_device_evidence(issue)
    if parent is None:
        return False
    parent_usb, parent_brand, parent_names, parent_title = parent
    if block["usb"] != parent_usb:
        return False
    return _models_match(block, parent_brand, parent_names, parent_title)


def waiting(event_path: str, apply: bool) -> None:
    event = json.loads(Path(event_path).read_text(encoding="utf-8"))
    issue, comment = event["issue"], event["comment"]
    who = comment.get("user") or {}
    login = str(who.get("login") or "")
    if "pull_request" in issue or who.get("type") == "Bot" or login.endswith("[bot]") or not login:
        return
    names = {label["name"] for label in issue.get("labels", [])}
    lower_names = {n.lower() for n in names}
    has = WAITING in names
    reporter = str((issue.get("user") or {}).get("login") or "")
    number = str(int(issue["number"]))
    state = issue.get("state")
    locked = bool(issue.get("locked"))
    is_report_issue = bool(lower_names & REPORT_LABELS)
    excluded = bool(lower_names & EXCLUDED_LABELS) or str(issue.get("state_reason") or "").lower() == "duplicate"
    body = str(comment.get("body") or "")

    # Closed by tools/remind.py for want of an answer: the answer opens it again, as that comment promised.
    if login == reporter and state == "closed" and NO_ANSWER in names and not locked and not excluded:
        print(f"#{number}: {reporter} answered after it was closed for no answer, reopened")
        if apply:
            gh("issue", "reopen", number, "--repo", REPO)
            gh("issue", "edit", number, "--repo", REPO, "--remove-label", NO_ANSWER, *(["--remove-label", WAITING] if has else []))
        return

    matching_report = (
        login != MAINTAINER
        and is_report_issue
        and not locked
        and not excluded
        and matching_report_comment(issue, body)
    )

    if state == "closed":
        if matching_report:
            print(f"#{number}: matching PeriHub report from {login} on closed issue, reopened for review")
            if apply:
                gh("issue", "reopen", number, "--repo", REPO)
                edits: list[str] = []
                if NEEDS_MAINTAINER not in names:
                    gh("label", "create", NEEDS_MAINTAINER, "--repo", REPO, "--color", "d93f0b", "--force",
                       "--description", "Automation could not finish: a person takes over")
                    edits += ["--add-label", NEEDS_MAINTAINER]
                if NO_ANSWER in names:
                    edits += ["--remove-label", NO_ANSWER]
                if login == reporter and has:
                    edits += ["--remove-label", WAITING]
                if edits:
                    gh("issue", "edit", number, "--repo", REPO, *edits)
        return

    if login == reporter:
        edits = []
        if has:
            edits += ["--remove-label", WAITING]
        if matching_report and NEEDS_MAINTAINER not in names:
            edits += ["--add-label", NEEDS_MAINTAINER]
        if edits:
            if has and matching_report and NEEDS_MAINTAINER not in names:
                print(f"#{number}: {reporter} answered with a matching report, waiting off and flagged for review")
            elif has:
                print(f"#{number}: {reporter} answered, label off")
            else:
                print(f"#{number}: matching PeriHub report from {reporter}, flagged for review")
            if apply:
                if NEEDS_MAINTAINER in edits:
                    gh("label", "create", NEEDS_MAINTAINER, "--repo", REPO, "--color", "d93f0b", "--force",
                       "--description", "Automation could not finish: a person takes over")
                gh("issue", "edit", number, "--repo", REPO, *edits)
    elif login == MAINTAINER and asks(body) and not has:
        print(f"#{number}: the maintainer asked, label on")
        if apply:
            gh("label", "create", WAITING, "--repo", REPO, "--color", "fbca04", "--force",
               "--description", "The maintainer asked the reporter something")
            gh("issue", "edit", number, "--repo", REPO, "--add-label", WAITING)
    elif matching_report and NEEDS_MAINTAINER not in names:
        print(f"#{number}: matching PeriHub report from {login}, flagged for review")
        if apply:
            gh("label", "create", NEEDS_MAINTAINER, "--repo", REPO, "--color", "d93f0b", "--force",
               "--description", "Automation could not finish: a person takes over")
            gh("issue", "edit", number, "--repo", REPO, "--add-label", NEEDS_MAINTAINER)


def main() -> None:
    args = sys.argv[1:]
    apply = "--apply" in args
    args = [a for a in args if a != "--apply"]

    def option(name: str, default: str) -> str:
        if name in args:
            i = args.index(name)
            value = args[i + 1]
            del args[i : i + 2]
            return value
        return default

    base, notes_file = option("--base", "origin/main"), option("--notes", "")
    before, branch = option("--before", ""), option("--branch", "")
    previous_devices_file = option("--previous-devices", "")
    devices_file = option("--devices", "")
    if args[:1] == ["testbuild"] and len(args) == 4:
        testbuild(args[1], args[2], args[3], base, apply, before, branch)
    elif args[:1] == ["release"] and len(args) == 3:
        prev_devs = _load_devices_file(previous_devices_file) if previous_devices_file else None
        curr_devs = _load_devices_file(devices_file) if devices_file else None
        release(
            args[1],
            args[2],
            Path(notes_file).read_text() if notes_file else "",
            apply,
            previous_devices=prev_devs,
            current_devices=curr_devs,
        )
    elif args[:1] == ["waiting"] and len(args) == 2:
        waiting(args[1], apply)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
