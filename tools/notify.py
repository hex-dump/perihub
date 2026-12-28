#!/usr/bin/env python3
"""Comments on the issues a change is about, and the "waiting for reporter" label.

  notify.py testbuild SHA RUN_URL RUN_ID [--base origin/main] [--before OLD] [--branch NAME] [--apply]
      a test build of SHA is ready: the open issues named by a "Test: #N" or "Tests: #N, #M" line in
      a commit message new to this push (OLD..SHA, or BASE..SHA for a new branch) get a new comment,
      so they are notified; the earlier test build comments of the same branch are then deleted. Commits
      already on main or on another origin/test/* branch are not new. A plain "#N" does nothing.
  notify.py release VERSION RELEASE_URL [--notes FILE] [--apply]
      VERSION is published: one comment on each open issue the CHANGELOG notes of that version name,
      quoting those lines (also when the maintainer said it would ship: that comment promised this
      one). The CHANGELOG names an issue as "issue #N" or as a link to it. It mentions switching from a test build only if
      an automatic test build comment was posted since the previous release.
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


def open_issue(number: int) -> bool:
    """An open issue, not a pull request, with that number."""
    try:
        issue = json.loads(gh("api", f"repos/{REPO}/issues/{number}"))
    except subprocess.CalledProcessError:
        return False
    return issue["state"] == "open" and "pull_request" not in issue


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


def changelog_lines(notes: str) -> dict[int, list[str]]:
    """For each issue number, the top-level CHANGELOG bullets of the notes that name it, as plain short text.
    Indented <details> paragraphs are skipped so incidental examples ("as #80 was") do not notify other issues."""
    out: dict[int, list[str]] = {}
    for line in notes.splitlines():
        if not line.startswith(("- ", "* ")):
            continue
        # Only "issue #N", "issues #N and #M" and links to this repository's issues ("[#N](…/issues/N)"):
        # other "#N" are pull requests of other projects.
        named = re.findall(r"issues? #\d{1,6}(?:(?:,| and|, and) #\d{1,6})*", line, re.I)
        named += [f"#{n}" for n in re.findall(rf"github\.com/{REPO}/issues/(\d{{1,6}})\b", line)]
        for number in refs(" ".join(named)):
            text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", line.strip().lstrip("-* ").strip())
            text = re.sub(r"[*_`]", "", text)
            if len(text) > MAX_LINE:
                cut = text[:MAX_LINE]
                # End at a sentence if there is one in the second half, else at a word.
                end = max(cut.rfind(". "), cut.rfind("; "))
                text = cut[:end] + "." if end > MAX_LINE // 2 else cut.rsplit(" ", 1)[0] + "..."
            out.setdefault(number, []).append(text)
    return out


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


def release(version: str, url: str, notes: str, apply: bool) -> None:
    mark = f"<!-- perihub-release:{version} -->"
    previous = previous_tag(version)
    since = when(git("log", "-1", "--format=%cI", previous).strip()) if previous else None
    still_testing = active_test_issues()
    # Only the issues the CHANGELOG of this version names: there is a line to quote for them.
    for number, lines in changelog_lines(notes).items():
        if not open_issue(number):
            continue
        comments = api(f"repos/{REPO}/issues/{number}/comments?per_page=100")
        said = (mark, f"releases/tag/v{version}", f"{version} is out")
        if any(s in c["body"] for c in comments for s in said):
            print(f"#{number}: already told about {version}")
            continue
        recent = [c for c in comments if since is None or when(c["created_at"]) > since]
        quoted = "\n".join(f"> {t}" for t in dict.fromkeys(lines))
        body = f"{version} has this: {url}\n\n{quoted}"
        if number not in still_testing and any(TESTBUILD_MARK in c["body"] for c in recent):
            body += "\n\nIf you were using the test build, you can switch to the release."
        body += f"\n\n{mark}"
        print(f"#{number}: comment about {version}")
        post(number, body, apply)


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
    if args[:1] == ["testbuild"] and len(args) == 4:
        testbuild(args[1], args[2], args[3], base, apply, before, branch)
    elif args[:1] == ["release"] and len(args) == 3:
        release(args[1], args[2], Path(notes_file).read_text() if notes_file else "", apply)
    elif args[:1] == ["waiting"] and len(args) == 2:
        waiting(args[1], apply)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
