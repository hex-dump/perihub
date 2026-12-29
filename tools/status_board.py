#!/usr/bin/env python3
"""The pinned "Device support status" issue: every open device request and where it stands.

  status_board.py RELEASED.json BRANCHES.json [--apply]

RELEASED.json is site/devices.json of the latest release, BRANCHES.json the devices of each test/* branch
(tools/test-branch-devices.sh); main's site/devices.json is read from the checkout. Without --apply the board is
printed (with sections for issues that share a USB ID, the "Needs maintainer" label queue, "Waiting on the maintainer"
for open issues whose latest human comment is not the maintainer's, third-party human replies on waiting threads, and
"Waiting on tester / reporter"); with it, the issue with the marker is edited (made, pinned and locked the first time),
only when its text changes, and a request whose device is written (in the latest release or on main) loses its "ready to add" label. Issue text is only parsed (tools/triage.py), never run. Uses gh, with GH_TOKEN in the workflow.
"""

import json
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from notify import MAINTAINER, bot, when  # noqa: E402
from triage import (  # noqa: E402
    app_report,
    fields,
    find,
    from_block,
    knows,
    next_steps,
    primary_id,
    read_block,
    receiver_ids,
    request_ids,
    without_block,
)

ROOT = Path(__file__).resolve().parent.parent
REPO = "hex-dump/perihub"
MARK = "<!-- perihub-status-board -->"
TITLE = "Device support: where every request stands"
LEVEL_WORDS = {
    "supported": "supported (tested)",
    "experimental": "experimental",
    "read_only": "read-only",
    "by_memory_format": "supported or experimental (by memory format)",
    "recognized": "recognized",
}
# The groups, in the order they are shown: (key, heading, what it means for the reader).
GROUPS = [
    ("released", "✅ In the latest release", "Install the latest version and run **Test my device**: one clean report moves the device to supported for everyone."),
    ("next", "📦 Coming in the next release", "Written and merged; it ships as experimental with the next version."),
    ("branch", "🧪 Test build available", "Written on a test branch: the link to its test build is on the issue."),
    ("writing", "🛠️ Being written", "Another project documents its protocol: a maintainer is adding it."),
    ("recording", "🎙️ Needs a recording", "No public documentation: a recording of its official software (**Send a report** → **Record the official software**) is what lets it be added."),
    ("other", "💬 Being looked at", "A maintainer is looking into it."),
]


WAITING_LABEL = "waiting for reporter"
NEEDS_MAINTAINER_LABEL = "needs maintainer"


def human(comment: dict) -> bool:
    """A comment by a person: bots (the triage, the reminders, github-actions) never count."""
    return not bot(comment) and comment["user"].get("type") != "Bot"


def needs_maintainer_queue(threads: list[tuple[dict, list[dict]]], now: datetime) -> list[tuple[int, str, str, int]]:
    """Open issues labelled "needs maintainer" (explicit label queue, kept separate from latest-reply maintainer
    waits): (number, title, kind, days), longest wait first."""
    out = []
    for issue, comments in threads:
        labels = {label["name"] for label in issue["labels"]}
        if "pull_request" in issue or issue["state"] != "open" or NEEDS_MAINTAINER_LABEL not in labels:
            continue
        kind = "test report" if "test report" in labels else ("device request" if "device request" in labels else "issue")
        ts = comments[-1]["created_at"] if comments else (issue.get("updated_at") or issue.get("created_at"))
        days = (now - when(ts)).days if ts else 0
        out.append((issue["number"], issue["title"].replace("|", "/").strip(), kind, days))
    return sorted(out, key=lambda r: (-r[3], r[0]))


def waiting_on_maintainer(threads: list[tuple[dict, list[dict]]], now: datetime) -> list[tuple[int, str, str, int]]:
    """The open issues whose last comment by a person is not the maintainer's (the same login tools/notify.py and
    tools/remind.py use), and that are not "waiting for reporter" or "needs maintainer": the ball is with us.
    (number, title, who, days), the longest wait first. An issue nobody has commented on is not listed: it is new,
    the triage has just seen it."""
    out = []
    for issue, comments in threads:
        labels = {label["name"] for label in issue["labels"]}
        if (
            "pull_request" in issue
            or issue["state"] != "open"
            or WAITING_LABEL in labels
            or NEEDS_MAINTAINER_LABEL in labels
        ):
            continue
        people = [c for c in comments if human(c)]
        if not people or people[-1]["user"]["login"] == MAINTAINER:
            continue
        last = people[-1]
        out.append((issue["number"], issue["title"].replace("|", "/").strip(), last["user"]["login"], (now - when(last["created_at"])).days))
    return sorted(out, key=lambda r: (-r[3], r[0]))


def third_party_on_waiting(threads: list[tuple[dict, list[dict]]], now: datetime) -> list[tuple[int, str, str, int]]:
    """Open issues labelled "waiting for reporter" (and not "needs maintainer") whose latest human comment is from
    a third-party user (neither the maintainer nor the issue's reporter): (number, title, who, days), longest wait
    first."""
    out = []
    for issue, comments in threads:
        labels = {label["name"] for label in issue["labels"]}
        if (
            "pull_request" in issue
            or issue["state"] != "open"
            or WAITING_LABEL not in labels
            or NEEDS_MAINTAINER_LABEL in labels
        ):
            continue
        reporter = (issue.get("user") or {}).get("login")
        people = [c for c in comments if human(c)]
        if not reporter or not people:
            continue
        last = people[-1]
        who = last["user"]["login"]
        if who == MAINTAINER or who == reporter:
            continue
        out.append((issue["number"], issue["title"].replace("|", "/").strip(), who, (now - when(last["created_at"])).days))
    return sorted(out, key=lambda r: (-r[3], r[0]))


def waiting_on_reporter(threads: list[tuple[dict, list[dict]]], now: datetime) -> list[tuple[int, str, str, int]]:
    """Open issues labelled "waiting for reporter" (tester/reporter waits, kept separate from maintainer waits):
    (number, title, kind, days), longest wait first."""
    out = []
    for issue, comments in threads:
        labels = {label["name"] for label in issue["labels"]}
        if "pull_request" in issue or issue["state"] != "open" or WAITING_LABEL not in labels:
            continue
        kind = "test report" if "test report" in labels else ("device request" if "device request" in labels else "issue")
        ts = comments[-1]["created_at"] if comments else (issue.get("updated_at") or issue.get("created_at"))
        days = (now - when(ts)).days if ts else 0
        out.append((issue["number"], issue["title"].replace("|", "/").strip(), kind, days))
    return sorted(out, key=lambda r: (-r[3], r[0]))


def shared_usb_ids(issues: list[dict], receivers: frozenset[str] = frozenset()) -> dict[str, list[int]]:
    """The USB IDs shared by more than one issue (primary_id: the ID, never the title; a receiver's ID is excluded,
    so issues behind one receiver are not grouped), with their issue numbers. Sharing a USB ID never means the same
    physical model."""
    by_id: dict[str, list[int]] = {}
    for issue in sorted(issues, key=lambda i: i["number"]):
        labels = {label["name"] for label in issue["labels"]}
        usb = primary_id(issue, receivers)
        if usb and "pull_request" not in issue and "wontfix" not in labels:
            by_id.setdefault(usb, []).append(issue["number"])
    return {usb: numbers for usb, numbers in by_id.items() if len(numbers) > 1}


# Backwards-compatible alias.
same_device = shared_usb_ids


def name_of(issue: dict) -> str:
    title = issue["title"]
    for prefix in ("Device request: ", "Device request:"):
        if title.startswith(prefix):
            title = title[len(prefix):]
    return title.strip().replace("|", "/") or f"#{issue['number']}"


def matches(device: dict, issue: dict) -> bool:
    """The catalogue's device is the one asked for: its brand is in the title (a reporter sometimes gives the id of
    another device they have, issue #17)."""
    return device["brand"].lower() in issue["title"].lower() or device["name"].lower() in issue["title"].lower()


def asked_ids(issue: dict) -> list[str]:
    """The ids a request gives, PeriHub's own report first (tools/triage.py request_ids): reads the issue form,
    the embedded perihub:report block, and direct in-app reports without ### headings."""
    body = issue.get("body") or ""
    stripped = without_block(body)
    block = read_block(body)
    raw_answers = fields(stripped)
    answers = from_block(raw_answers, block, app_report(raw_answers))
    saw = answers.get("What PeriHub saw", "") or "\n".join(app_report(answers) or []) or stripped
    reported, typed = request_ids(answers, saw)
    return reported or typed


def place(
    issue: dict, released: list[dict], main: list[dict], branches: dict[str, list[dict]], upstream: dict[str, list[str]]
) -> tuple[str, str]:
    """The group of a device request, and a short note (level, branch...)."""
    labels = {label["name"] for label in issue["labels"]}
    answers = fields(issue.get("body") or "")
    ids = asked_ids(issue)
    usb = ids[0] if ids else None
    if usb:
        for group, devices in (("released", released), ("next", main)):
            # Every id the catalogue gives a device (behind a receiver, over Bluetooth), as the triage reads them.
            hit = find(ids, devices)
            if hit and not matches(hit[0], issue):
                return "other", "USB ID matches a catalogue entry, model unconfirmed"
            if hit:
                return group, LEVEL_WORDS.get(hit[0]["level"], hit[0]["level"])
        having = sorted(b for b, ds in branches.items() if any(knows(usb, d) for d in ds))
        if having:
            return "branch", f"`{having[0]}`"
    if "ready to add" in labels:
        return "writing", ""
    if "needs captures" in labels:
        return "recording", ""
    if usb:
        # Older requests, from before the labels: what the triage would say today.
        saw = answers.get("What PeriHub saw", "") or without_block(issue.get("body") or "")
        _, label = next_steps(usb, "", main, upstream, branches, saw)
        return {"ready to add": "writing", "needs captures": "recording"}.get(label, "other"), ""
    return "other", "no USB ID yet"


def written(
    issues: list[dict],
    released: list[dict],
    main: list[dict],
    branches: dict[str, list[dict]],
    upstream: dict[str, list[str]] | None = None,
) -> list[int]:
    """The requests still labelled "ready to add" whose device is written: in the latest release or on main. The label
    says a maintainer still has work to do (tools/remind.py reads it so too), and the triage only puts it on a new
    issue, so nothing else takes it off."""
    out = []
    for issue in sorted(issues, key=lambda i: i["number"]):
        labels = {label["name"] for label in issue["labels"]}
        if "pull_request" in issue or "device request" not in labels or "ready to add" not in labels:
            continue
        if place(issue, released, main, branches, upstream or {})[0] in ("released", "next"):
            out.append(issue["number"])
    return out


def board(
    issues: list[dict],
    released: list[dict],
    main: list[dict],
    branches: dict[str, list[dict]],
    now: datetime,
    upstream: dict[str, list[str]] | None = None,
    reports: list[dict] | None = None,
    threads: list[tuple[dict, list[dict]]] | None = None,
) -> str:
    """reports: the open test reports, only to tell which issues share a USB ID with a request. threads: every open
    issue with its comments, for the maintainer and waiting queues."""
    shared = shared_usb_ids(
        [i for i in [*issues, *(reports or [])] if {"device request", "test report"} & {l["name"] for l in i["labels"]}],
        receiver_ids(released + main),
    )
    rows: dict[str, list[str]] = {key: [] for key, _, _ in GROUPS}
    for issue in sorted(issues, key=lambda i: i["number"]):
        labels = {label["name"] for label in issue["labels"]}
        if "pull_request" in issue or "device request" not in labels or "wontfix" in labels:
            continue
        group, note = place(issue, released, main, branches, upstream or {})
        usb = (asked_ids(issue) or ["?"])[0]
        twins = next((n for n in shared.values() if issue["number"] in n), [])
        also = "shared USB ID with " + ", ".join(f"#{n}" for n in twins if n != issue["number"]) if twins else ""
        notes = [
            n
            for n in (
                note,
                "⏳ waiting for an answer" if WAITING_LABEL in labels else "",
                "🚩 needs maintainer" if NEEDS_MAINTAINER_LABEL in labels else "",
                also,
            )
            if n
        ]
        rows[group].append(f"| #{issue['number']} | {name_of(issue)} | `{usb}` | {' · '.join(notes)} |")
    total = sum(len(r) for r in rows.values())
    open_reports = sum(
        1
        for r in (reports or [])
        if "pull_request" not in r and "wontfix" not in {l["name"] for l in r.get("labels", [])}
    )
    reports_note = (
        f" **{open_reports} open test {'report' if open_reports == 1 else 'reports'}** (tracked separately)."
        if open_reports
        else ""
    )
    out = [
        "Every open device request and where it stands, updated automatically when an issue or a release changes. "
        "To ask for a device, open **Send a report** in PeriHub (or the [device request form]"
        "(https://github.com/hex-dump/perihub/issues/new?template=device_request.yml)).",
        "",
        f"**{total} open requests.**{reports_note} A new device ships as **experimental** as soon as it is written; a clean "
        "report from **Test my device** makes it **supported**.",
    ]
    for key, heading, meaning in GROUPS:
        if not rows[key]:
            continue
        out += ["", f"### {heading} ({len(rows[key])})", "", meaning, "", "| Issue | Device | USB ID | Notes |", "|---|---|---|---|", *rows[key]]
    if shared:
        out += ["", f"### 🔗 Shared USB IDs ({len(shared)})", "",
                "Requests and test reports that share a USB ID. The same USB ID never means the same physical model: "
                "check model, revision, and connection before combining issues or assuming one answer covers all of them.", "",
                "| USB ID | Issues |", "|---|---|",
                *(f"| `{usb}` | {', '.join(f'#{n}' for n in numbers)} |" for usb, numbers in sorted(shared.items()))]
    needs_maint = needs_maintainer_queue(threads or [], now)
    if needs_maint:
        out += ["", f"### 🚩 Needs maintainer ({len(needs_maint)})", "",
                "Open issues labelled `needs maintainer` (label queue, separated from latest-reply waits), longest wait first.", "",
                "| Issue | Title | Type | Days |", "|---|---|---|---|",
                *(f"| #{n} | {title} | {kind} | {days} |" for n, title, kind, days in needs_maint)]
    waiting = waiting_on_maintainer(threads or [], now)
    if waiting:
        out += ["", f"### ⌛ Waiting on the maintainer ({len(waiting)})", "",
                "Open issues whose latest human comment is not from the maintainer (excluding `waiting for reporter` "
                "and `needs maintainer`), longest wait first.", "",
                "| Issue | Title | Last comment by | Days |", "|---|---|---|---|",
                *(f"| #{n} | {title} | @{who} | {days} |" for n, title, who, days in waiting)]
    third_party = third_party_on_waiting(threads or [], now)
    if third_party:
        out += ["", f"### 💬 Third-party replies on waiting threads ({len(third_party)})", "",
                "Open issues labelled `waiting for reporter` whose latest human comment is from someone other than "
                "the reporter or the maintainer, longest wait first.", "",
                "| Issue | Title | Last comment by | Days |", "|---|---|---|---|",
                *(f"| #{n} | {title} | @{who} | {days} |" for n, title, who, days in third_party)]
    reporter_waiting = waiting_on_reporter(threads or [], now)
    if reporter_waiting:
        out += ["", f"### ⏳ Waiting on tester / reporter ({len(reporter_waiting)})", "",
                "Open issues labelled `waiting for reporter`, separated from maintainer waits, longest wait first.", "",
                "| Issue | Title | Type | Days |", "|---|---|---|---|",
                *(f"| #{n} | {title} | {kind} | {days} |" for n, title, kind, days in reporter_waiting)]
    out += ["", f"<sub>Updated {now:%Y-%m-%d %H:%M} UTC by the Status board workflow.</sub>", MARK]
    return "\n".join(out)


def gh(*args: str) -> str:
    return subprocess.run(["gh", *args], capture_output=True, text=True, check=True).stdout


def gh_issues(label: str) -> list[dict]:
    """The open issues with a label, as the API gives them."""
    out = gh("api", "--paginate", f"repos/{REPO}/issues?state=open&labels={label}&per_page=100", "--jq", ".[]")
    return [json.loads(line) for line in out.splitlines() if line.strip()]


def main() -> None:
    args = [a for a in sys.argv[1:] if a != "--apply"]
    if len(args) != 2:
        sys.exit(__doc__)
    apply = "--apply" in sys.argv[1:]
    released = json.loads(Path(args[0]).read_text())["devices"]
    branches = json.loads(Path(args[1]).read_text())
    main_devices = json.loads((ROOT / "site/devices.json").read_text())["devices"]
    issues = gh_issues("device%20request")
    upstream = json.loads((ROOT / "tools/upstream-seen.json").read_text())
    now = datetime.now(timezone.utc)
    reports = gh_issues("test%20report")
    # Every open issue with its comments (the ones that have any), for "Waiting on the maintainer".
    everything = [json.loads(l) for l in gh("api", "--paginate", f"repos/{REPO}/issues?state=open&per_page=100", "--jq", ".[]").splitlines() if l.strip()]
    threads = []
    for issue in everything:
        if "pull_request" in issue:
            continue
        found = gh("api", "--paginate", f"repos/{REPO}/issues/{issue['number']}/comments?per_page=100", "--jq", ".[]") if issue.get("comments") else ""
        threads.append((issue, [json.loads(l) for l in found.splitlines() if l.strip()]))
    text = board(issues, released, main_devices, branches, now, upstream, reports, threads)
    done = written(issues, released, main_devices, branches, upstream)
    if not apply:
        print(text)
        if done:
            print("\n\"ready to add\" to take off: " + ", ".join(f"#{n}" for n in done))
        return
    # Before the board: its group does not hang on this label once the device is written, so the text stays the same.
    for number in done:
        gh("issue", "edit", str(number), "--repo", REPO, "--remove-label", "ready to add")
        print(f"#{number}: \"ready to add\" taken off, the device is written")
    found = gh("issue", "list", "--repo", REPO, "--state", "open", "--search", f"in:title {TITLE}", "--json", "number,body,title")
    mine = [i for i in json.loads(found) if MARK in (i["body"] or "") and i["title"] == TITLE]
    # The time line changes every run: compare without it, so the issue is only edited when something moved.
    def same(a: str, b: str) -> bool:
        strip = lambda t: "\n".join(l for l in t.splitlines() if not l.startswith("<sub>Updated "))
        return strip(a) == strip(b)
    if mine:
        if same(mine[0]["body"], text):
            print(f"#{mine[0]['number']}: nothing changed")
            return
        gh("issue", "edit", str(mine[0]["number"]), "--repo", REPO, "--body", text)
        print(f"#{mine[0]['number']}: updated")
    else:
        url = gh("issue", "create", "--repo", REPO, "--title", TITLE, "--body", text).strip()
        number = url.rsplit("/", 1)[-1]
        gh("issue", "pin", number, "--repo", REPO)
        gh("issue", "lock", number, "--repo", REPO)
        print(f"#{number}: made, pinned and locked")


if __name__ == "__main__":
    main()
