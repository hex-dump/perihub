#!/usr/bin/env python3
"""Read-only maintainer intake digest built on tools/device_queue.py, triage.py, platforms.py, and hid_peers.py.

  python3 -I tools/device_intake.py [--repo OWNER/NAME] [--devices PATH] [--upstream PATH] [--issue N] [--json]

Produces a concise prioritized maintainer digest (default), a detailed single-issue view
(--issue N), or JSON (--json). Strictly read-only: never writes files, edits issues,
dispatches workflows, or auto-adds from comments.
"""

from __future__ import annotations

import argparse
import json
import sys
from dataclasses import asdict, dataclass, replace
from pathlib import Path
from typing import Iterable

# Support running with `python3 -I tools/device_intake.py`.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import device_queue  # noqa: E402
import hid_peers  # noqa: E402
import platforms  # noqa: E402
import triage  # noqa: E402

BUCKET_AUTO_ADD = "auto-add-ready"
BUCKET_LINKED_PR = "linked-pr"
BUCKET_NEEDS_MAINTAINER = "needs-maintainer"
BUCKET_READY_MANUAL = "ready-manual"
BUCKET_EVIDENCED = "evidenced"
BUCKET_ALREADY_KNOWN = "already-known"
BUCKET_MISSING_DATA = "missing-data"
BUCKET_TEST_REPORT = "test-report"
BUCKET_OUT_OF_SCOPE = "out-of-scope"

BUCKET_ORDER = (
    (1, BUCKET_AUTO_ADD, "Auto-add / preview ready"),
    (2, BUCKET_LINKED_PR, "Linked open PR / branch"),
    (3, BUCKET_NEEDS_MAINTAINER, "Needs maintainer (internal work)"),
    (4, BUCKET_READY_MANUAL, "Ready to add manually"),
    (5, BUCKET_EVIDENCED, "Evidenced requests"),
    (6, BUCKET_ALREADY_KNOWN, "Already known in catalogue"),
    (7, BUCKET_MISSING_DATA, "Genuinely missing data"),
    (8, BUCKET_TEST_REPORT, "Open test reports"),
    (9, BUCKET_OUT_OF_SCOPE, "Out of scope"),
)
BUCKET_PRIORITY = {key: prio for prio, key, _ in BUCKET_ORDER}
BUCKET_LABELS = {key: label for _, key, label in BUCKET_ORDER}
COMPACT_BUCKETS = frozenset({BUCKET_ALREADY_KNOWN, BUCKET_MISSING_DATA, BUCKET_TEST_REPORT, BUCKET_OUT_OF_SCOPE})


@dataclass(frozen=True)
class PRRecord:
    number: int
    head_ref: str
    url: str = ""
    title: str = ""
    body: str = ""


@dataclass(frozen=True)
class LinkedPR:
    number: int
    head_ref: str
    url: str
    match_kind: str  # "branch" | "title" | "body"


@dataclass(frozen=True)
class CommentHidEvidence:
    comment_id: int | None
    url: str
    usb: str
    platform_key: str | None = None
    platform_level: str | None = None
    new_collections: int = 0
    new_descriptors: int = 0
    summary: str = ""


@dataclass(frozen=True)
class IntakeItem:
    issue: int
    url: str
    kind: str  # "request" | "test-report"
    priority: int
    bucket: str
    queue_status: str
    model: str
    usb: str | None
    connection: str | None
    version: str | None
    catalogue_level: str | None
    platform_match: str | None
    upstream_projects: tuple[str, ...]
    needs_maintainer: bool
    branch: str | None
    linked_prs: tuple[LinkedPR, ...]
    auto_addable: bool
    preview_eligible: bool
    preview_block_reason: str | None
    command: str | None
    pending_labels: tuple[str, ...]
    related_issues: tuple[int, ...]
    hid_peers: tuple[int, ...]
    ambiguous_usb: bool
    ambiguity_note: str | None
    evidence_reliable: tuple[device_queue.EvidenceItem, ...]
    evidence_ambiguous: tuple[device_queue.EvidenceItem, ...]
    comment_hid: tuple[CommentHidEvidence, ...]
    missing_info: tuple[str, ...]
    next_action: str


def _coerce_prs(open_prs: Iterable[PRRecord | device_queue.OpenPR], repo: str) -> list[PRRecord]:
    return [
        PRRecord(
            number=pr.number,
            head_ref=pr.head_ref,
            url=pr.url or f"https://github.com/{repo}/pull/{pr.number}",
            title=str(getattr(pr, "title", "") or ""),
            body=str(getattr(pr, "body", "") or ""),
        )
        for pr in open_prs
    ]


def fetch_open_prs_with_details(reader: device_queue.GitHubReader) -> list[PRRecord]:
    """Fetch open PRs including title and body via GitHubReader (single API call when runner is available)."""
    runner = getattr(reader, "_runner", None)
    repo = getattr(reader, "repo", device_queue.DEFAULT_REPO)
    if callable(runner):
        out = runner(["api", "--paginate", f"repos/{repo}/pulls?state=open&per_page=100", "--jq", ".[]"])
        prs: list[PRRecord] = []
        for item in device_queue._parse_jsonl(out):
            if not isinstance(item, dict):
                continue
            number = item.get("number")
            head = item.get("head") if isinstance(item.get("head"), dict) else {}
            head_ref = head.get("ref") or item.get("headRefName") or ""
            if type(number) is int and number > 0 and isinstance(head_ref, str) and head_ref:
                prs.append(
                    PRRecord(
                        number=number,
                        head_ref=head_ref,
                        url=str(item.get("html_url") or item.get("url") or f"https://github.com/{repo}/pull/{number}"),
                        title=str(item.get("title") or ""),
                        body=str(item.get("body") or ""),
                    )
                )
        return prs
    return _coerce_prs(reader.fetch_open_prs(), repo)


def _index_pr_issue_links(
    prs: list[PRRecord],
    repo: str,
    valid_issues: set[int],
) -> dict[int, list[LinkedPR]]:
    """Map issue numbers to open PRs that explicitly reference them in PR title or body."""
    by_issue: dict[int, dict[int, LinkedPR]] = {}
    for pr in sorted(prs, key=lambda p: p.number):
        title_refs = device_queue._extract_issue_refs(pr.title, repo, valid_issues, pr.number)
        for issue_num in title_refs:
            by_issue.setdefault(issue_num, {}).setdefault(
                pr.number,
                LinkedPR(number=pr.number, head_ref=pr.head_ref, url=pr.url, match_kind="title"),
            )
        body_refs = device_queue._extract_issue_refs(pr.body, repo, valid_issues, pr.number)
        for issue_num in body_refs:
            by_issue.setdefault(issue_num, {}).setdefault(
                pr.number,
                LinkedPR(number=pr.number, head_ref=pr.head_ref, url=pr.url, match_kind="body"),
            )
    return {num: sorted(pr_map.values(), key=lambda p: p.number) for num, pr_map in by_issue.items()}


def _find_comment_hid_evidence(
    issue_num: int,
    usb: str | None,
    body_saw: str,
    issue: dict,
    issue_comments: list[dict],
    receivers: frozenset[str],
    repo: str,
) -> tuple[CommentHidEvidence, ...]:
    """Check non-bot comments on the same issue for stronger HID evidence with a matching USB ID.

    Read-only evidence only: never used to mark an issue auto-addable or preview-eligible.
    """
    if not usb or not device_queue.USB_RE.fullmatch(usb):
        return ()

    body_collections = platforms.collections_of(body_saw)
    body_descriptors = platforms.descriptors_of(body_saw)
    body_match = platforms.recognize(usb, body_saw)
    body_rank = 0 if body_match is None else (2 if body_match.level == "full" else 1)
    body_hidpp = triage.speaks_hidpp(usb, body_saw)

    found: list[CommentHidEvidence] = []
    for comment in issue_comments:
        if triage.is_bot_user(comment.get("user")):
            continue
        c_body = comment.get("body") or ""
        c_stripped = triage.without_block(c_body)
        c_meta = device_queue._extract_report_metadata(c_body, issue=issue, is_comment=True, receivers=receivers)
        comment_ids = set(triage.report_ids(c_stripped))
        if c_meta and c_meta.get("usb"):
            comment_ids.add(c_meta["usb"])
        if usb not in comment_ids:
            continue

        c_collections = platforms.collections_of(c_stripped)
        c_descriptors = platforms.descriptors_of(c_stripped)
        if not c_collections and not c_descriptors:
            continue

        c_match = platforms.recognize(usb, c_stripped)
        c_rank = 0 if c_match is None else (2 if c_match.level == "full" else 1)
        c_hidpp = triage.speaks_hidpp(usb, c_stripped)
        new_cols = c_collections - body_collections
        new_desc_keys = {
            k for k, reps in c_descriptors.items() if k not in body_descriptors or not (reps <= body_descriptors[k])
        }
        stronger_match = c_rank > body_rank
        stronger_hidpp = c_hidpp and not body_hidpp

        if not (stronger_match or stronger_hidpp or new_desc_keys or new_cols):
            continue

        parts: list[str] = []
        if stronger_match and c_match is not None:
            parts.append(f"platform {c_match.platform.key} ({c_match.level})")
        elif stronger_hidpp:
            parts.append("Logitech HID++ collection")
        if new_desc_keys:
            parts.append(f"+{len(new_desc_keys)} report descriptor(s)")
        if new_cols:
            vendor_new = sum(1 for _, page, _ in new_cols if page >= 0xFF00)
            if vendor_new:
                parts.append(f"+{len(new_cols)} collection(s) ({vendor_new} vendor)")
            else:
                parts.append(f"+{len(new_cols)} collection(s)")

        raw_cid = comment.get("id")
        cid = raw_cid if type(raw_cid) is int and raw_cid > 0 else None
        found.append(
            CommentHidEvidence(
                comment_id=cid,
                url=device_queue._comment_url(comment, issue_num, repo),
                usb=usb,
                platform_key=c_match.platform.key if c_match else None,
                platform_level=c_match.level if c_match else None,
                new_collections=len(new_cols),
                new_descriptors=len(new_desc_keys),
                summary=", ".join(parts),
            )
        )
    return tuple(found)


def _catalogue_level(usb: str | None, devices: list[dict], catalogue_index: dict[str, list[tuple[dict, str]]]) -> str | None:
    if not usb:
        return None
    hit = triage.find([usb], devices)
    if not hit:
        return None
    entries = catalogue_index.get(usb.lower(), [])
    levels = sorted({str(d.get("level") or "") for d, _ in entries if d.get("level")})
    if len(levels) > 1:
        return "/".join(levels)
    return str(hit[0].get("level") or "known")


def _missing_info(
    q_item: device_queue.QueueItem,
    *,
    kind: str,
    usb: str | None,
    version: str | None,
    body_saw: str,
    software: str,
    verdict: str,
    platform_match: platforms.Match | None,
    upstream_projects: tuple[str, ...],
    receivers: frozenset[str],
    linked_prs: tuple[LinkedPR, ...],
    evidence_reliable: tuple[device_queue.EvidenceItem, ...],
) -> tuple[str, ...]:
    missing: list[str] = []
    if q_item.status == "out-of-scope":
        return ()

    if not usb:
        missing.append("USB ID (vendor:product)")
    elif usb in receivers:
        missing.append("Device USB ID behind receiver (only receiver ID reported)")

    if kind == "test-report":
        if not version:
            missing.append("PeriHub version")
        if q_item.ambiguous_usb:
            missing.append("Model/revision confirmation (shared USB ID)")
        return tuple(missing)

    if q_item.status == "already-known":
        if not version:
            missing.append("PeriHub version and Test my device report")
        elif not any("test-report" in ev.evidence_type for ev in evidence_reliable):
            missing.append("Clean Test my device report on current release")
        if q_item.ambiguous_usb:
            missing.append("Model/revision confirmation (shared USB ID)")
        return tuple(missing)

    if q_item.status in ("auto-add-ready", "pr-open", "branch-exists") or linked_prs:
        if q_item.ambiguous_usb:
            missing.append("Model/revision confirmation (shared USB ID)")
        return tuple(missing)

    cols = platforms.collections_of(body_saw)
    descs = platforms.descriptors_of(body_saw)
    if usb and not cols:
        missing.append("HID collections and report descriptors (Send a report -> Request support)")
    elif usb and (not descs or not triage.seen_whole(body_saw)):
        if not (platform_match and platform_match.level == "full") and not upstream_projects:
            missing.append("Complete HID report descriptors (missing or unreadable)")

    if verdict == "no-channel" and not software:
        missing.append("Official software name and configurable settings")
    elif (
        (q_item.status == "needs-captures" or "needs captures" in q_item.pending_labels)
        and not platform_match
        and not upstream_projects
    ):
        missing.append("USB capture of official software changing settings")
    elif q_item.status == "waiting-reporter" and not missing:
        missing.append("Reporter reply to triage question")

    if q_item.ambiguous_usb:
        missing.append("Model/revision confirmation (shared USB ID)")
    return tuple(missing)


def _preview_block_reason(
    item: IntakeItem,
    *,
    is_duplicate: bool = False,
    is_receiver: bool = False,
) -> str | None:
    if item.kind == "test-report" or item.queue_status == "test-report":
        return "test reports are never auto-added"
    if item.needs_maintainer or item.queue_status == "needs-maintainer":
        return "marked needs maintainer"
    if is_duplicate:
        return "marked duplicate"
    if item.linked_prs:
        return "open PR already linked"
    if item.branch:
        return "branch already exists"
    if item.queue_status == "out-of-scope":
        return "out of scope"
    if is_receiver:
        return "receiver USB ID"
    if item.catalogue_level or item.queue_status == "already-known":
        return "already in local catalogue"
    if not item.usb or not device_queue.USB_RE.fullmatch(item.usb):
        return "missing valid USB ID"
    if item.pending_labels:
        return f"pending labels ({', '.join(item.pending_labels)})"
    if item.related_issues:
        refs = ", ".join(f"#{n}" for n in item.related_issues)
        return f"related open issue(s) with same USB ID ({refs})"
    if item.ambiguous_usb:
        return "ambiguous USB ID"
    if not item.auto_addable or item.queue_status != "auto-add-ready":
        return "not auto-add ready from issue body"
    return None


def eligible_for_preview(item: IntakeItem) -> bool:
    """Return True only when an open device request passes all guards for local patch preparation."""
    return item.preview_block_reason is None and _preview_block_reason(item) is None


def _classify_bucket(
    q_item: device_queue.QueueItem,
    *,
    kind: str,
    needs_maintainer: bool,
    linked_prs: tuple[LinkedPR, ...],
    branch: str | None,
    has_actionable_evidence: bool,
    preview_ok: bool,
) -> str:
    if q_item.status == "out-of-scope":
        return BUCKET_OUT_OF_SCOPE
    if preview_ok:
        return BUCKET_AUTO_ADD
    if linked_prs or branch:
        return BUCKET_LINKED_PR
    if needs_maintainer:
        return BUCKET_NEEDS_MAINTAINER
    if kind == "test-report":
        return BUCKET_TEST_REPORT
    if q_item.status == "already-known":
        return BUCKET_ALREADY_KNOWN
    if q_item.status == "ready-manual":
        return BUCKET_READY_MANUAL
    if has_actionable_evidence:
        return BUCKET_EVIDENCED
    return BUCKET_MISSING_DATA


def _build_next_action(
    bucket: str,
    q_item: device_queue.QueueItem,
    *,
    kind: str,
    linked_prs: tuple[LinkedPR, ...],
    branch: str | None,
    catalogue_level: str | None,
    comment_hid: tuple[CommentHidEvidence, ...],
    evidence_reliable: tuple[device_queue.EvidenceItem, ...],
    missing_info: tuple[str, ...],
    preview_block_reason: str | None,
) -> str:
    waiting = q_item.status == "waiting-reporter" or device_queue.WAITING_LABEL in q_item.pending_labels
    if bucket == BUCKET_AUTO_ADD:
        return "Eligible for local patch prep (final checks at preparation)"
    if bucket == BUCKET_LINKED_PR:
        if linked_prs:
            refs = ", ".join(f"PR #{p.number} ({p.match_kind})" for p in linked_prs)
            return f"Review linked {refs}"
        return f"Inspect branch {branch} and open PR"
    if bucket == BUCKET_NEEDS_MAINTAINER:
        if kind == "test-report":
            return "Maintainer review of test report (needs maintainer)"
        if catalogue_level:
            return f"Maintainer review on known {catalogue_level} device (needs maintainer)"
        return q_item.next_step
    if bucket == BUCKET_READY_MANUAL:
        return q_item.next_step
    if bucket == BUCKET_EVIDENCED:
        if comment_hid:
            return f"Review existing evidence & comment HID ({comment_hid[0].summary}); never auto-add from comments"
        if evidence_reliable:
            return f"Review existing evidence (#{evidence_reliable[0].issue}) first"
        return q_item.next_step
    if bucket == BUCKET_ALREADY_KNOWN:
        if comment_hid:
            return f"Known ({catalogue_level}); review comment HID and test status"
        return q_item.next_step
    if bucket == BUCKET_MISSING_DATA:
        if waiting:
            if q_item.status == "auto-add-ready" and preview_block_reason:
                return f"Blocked from preview ({preview_block_reason}); review existing evidence first"
            return "Waiting on reporter; review existing evidence first"
        if q_item.status == "auto-add-ready" and preview_block_reason:
            return f"Blocked from preview ({preview_block_reason}); verify manually"
        if missing_info:
            return f"Missing: {missing_info[0]}"
        return q_item.next_step
    return q_item.next_step


def build_intake(
    issues: Iterable[dict],
    devices: list[dict],
    upstream: dict[str, list[str]],
    open_prs: Iterable[PRRecord | device_queue.OpenPR] = (),
    auto_branches: Iterable[str] = (),
    repo: str = device_queue.DEFAULT_REPO,
    comments: Iterable[dict] = (),
) -> list[IntakeItem]:
    """Build a prioritized, read-only maintainer intake list reusing device_queue/triage/platforms."""
    issue_list = [i for i in issues if isinstance(i, dict) and "pull_request" not in i]
    comment_list = [c for c in comments if isinstance(c, dict)]
    pr_records = _coerce_prs(open_prs, repo)
    queue_prs = [device_queue.OpenPR(number=p.number, head_ref=p.head_ref, url=p.url) for p in pr_records]
    pr_by_num = {p.number: p for p in pr_records}

    queue_items = device_queue.build_queue(
        issue_list,
        devices,
        upstream,
        open_prs=queue_prs,
        auto_branches=auto_branches,
        repo=repo,
        comments=comment_list,
        include_tests=True,
    )

    issue_map = {
        i["number"]: i for i in issue_list if type(i.get("number")) is int and i["number"] > 0
    }
    comments_by_issue: dict[int, list[dict]] = {}
    for c in comment_list:
        c_num = device_queue._comment_issue_number(c)
        if c_num is not None and c_num in issue_map:
            comments_by_issue.setdefault(c_num, []).append(c)

    explicit_pr_links = _index_pr_issue_links(pr_records, repo, set(issue_map.keys()))
    peers_by_issue = hid_peers.peers(issue_list)
    receivers = triage.receiver_ids(devices)
    catalogue_index = triage.index(devices)

    intake: list[IntakeItem] = []
    for q_item in queue_items:
        issue = issue_map[q_item.issue]
        labels = device_queue.issue_labels(issue)
        kind = "test-report" if q_item.status == "test-report" else "request"
        body = issue.get("body") or ""
        block = triage.read_block(body)
        stripped = triage.without_block(body)
        answers = triage.fields(stripped)
        answers = triage.from_block(answers, block, triage.app_report(answers))
        body_saw = answers.get("What PeriHub saw", "") or stripped
        meta = device_queue._extract_report_metadata(body, issue=issue, is_comment=False, receivers=receivers) or {}

        linked_map: dict[int, LinkedPR] = {}
        if q_item.pr is not None:
            pr_rec = pr_by_num.get(q_item.pr)
            linked_map[q_item.pr] = LinkedPR(
                number=q_item.pr,
                head_ref=q_item.branch or (pr_rec.head_ref if pr_rec else ""),
                url=pr_rec.url if pr_rec else f"https://github.com/{repo}/pull/{q_item.pr}",
                match_kind="branch",
            )
        for pr_link in explicit_pr_links.get(q_item.issue, ()):
            linked_map.setdefault(pr_link.number, pr_link)
        linked_prs = tuple(sorted(linked_map.values(), key=lambda p: p.number))
        branch = q_item.branch or (linked_prs[0].head_ref if linked_prs else None)

        needs_maintainer = device_queue.NEEDS_MAINTAINER_LABEL in labels or q_item.status == "needs-maintainer"
        cat_level = _catalogue_level(q_item.usb, devices, catalogue_index)
        up_projects = tuple(triage.listed_by(q_item.usb, upstream)) if q_item.usb else ()
        p_match = platforms.recognize(q_item.usb, body_saw) if q_item.usb else None
        p_match_str = f"{p_match.platform.key} ({p_match.level})" if p_match else None

        ev_reliable = tuple(ev for ev in q_item.evidence if not ev.ambiguous)
        ev_ambiguous = tuple(ev for ev in q_item.evidence if ev.ambiguous)
        comment_hid = _find_comment_hid_evidence(
            q_item.issue,
            q_item.usb,
            body_saw,
            issue,
            comments_by_issue.get(q_item.issue, []),
            receivers,
            repo,
        )

        software = triage.requested_software(answers, block)
        verdict = (
            triage.request_verdict(q_item.usb, body_saw, q_item.model, upstream)[0]
            if q_item.usb
            else "ask"
        )
        missing = _missing_info(
            q_item,
            kind=kind,
            usb=q_item.usb,
            version=meta.get("version"),
            body_saw=body_saw,
            software=software,
            verdict=verdict,
            platform_match=p_match,
            upstream_projects=up_projects,
            receivers=receivers,
            linked_prs=linked_prs,
            evidence_reliable=ev_reliable,
        )

        is_duplicate = "duplicate" in labels
        is_receiver = bool((q_item.usb and q_item.usb in receivers) or (block and block.get("kind") == "receiver"))

        prelim = IntakeItem(
            issue=q_item.issue,
            url=device_queue._issue_url(issue, repo),
            kind=kind,
            priority=99,
            bucket="",
            queue_status=q_item.status,
            model=q_item.model,
            usb=q_item.usb,
            connection=meta.get("connection"),
            version=meta.get("version"),
            catalogue_level=cat_level,
            platform_match=p_match_str,
            upstream_projects=up_projects,
            needs_maintainer=needs_maintainer,
            branch=branch,
            linked_prs=linked_prs,
            auto_addable=q_item.auto_addable,
            preview_eligible=False,
            preview_block_reason=None,
            command=None,
            pending_labels=q_item.pending_labels,
            related_issues=q_item.related_issues,
            hid_peers=tuple(peers_by_issue.get(q_item.issue, ())),
            ambiguous_usb=q_item.ambiguous_usb,
            ambiguity_note=q_item.ambiguity_note,
            evidence_reliable=ev_reliable,
            evidence_ambiguous=ev_ambiguous,
            comment_hid=comment_hid,
            missing_info=missing,
            next_action="",
        )
        block_reason = _preview_block_reason(prelim, is_duplicate=is_duplicate, is_receiver=is_receiver)
        preview_ok = block_reason is None
        prepare_cmd = (
            f"python3 -I tools/prepare_device.py {q_item.issue} --patch device-{q_item.issue}.patch"
            if preview_ok
            else None
        )
        has_actionable_evidence = bool(ev_reliable or comment_hid)
        bucket = _classify_bucket(
            q_item,
            kind=kind,
            needs_maintainer=needs_maintainer,
            linked_prs=linked_prs,
            branch=branch,
            has_actionable_evidence=has_actionable_evidence,
            preview_ok=preview_ok,
        )
        next_action = _build_next_action(
            bucket,
            q_item,
            kind=kind,
            linked_prs=linked_prs,
            branch=branch,
            catalogue_level=cat_level,
            comment_hid=comment_hid,
            evidence_reliable=ev_reliable,
            missing_info=missing,
            preview_block_reason=block_reason,
        )

        intake.append(
            replace(
                prelim,
                priority=BUCKET_PRIORITY[bucket],
                bucket=bucket,
                preview_eligible=preview_ok,
                preview_block_reason=block_reason,
                command=prepare_cmd,
                next_action=next_action,
            )
        )

    intake.sort(key=lambda it: (it.priority, it.issue))
    return intake


def summarize_intake(items: list[IntakeItem]) -> dict:
    counts = {key: 0 for _, key, _ in BUCKET_ORDER}
    for item in items:
        counts[item.bucket] = counts.get(item.bucket, 0) + 1
    return {
        "total": len(items),
        "requests": sum(1 for i in items if i.kind == "request"),
        "test_reports": sum(1 for i in items if i.kind == "test-report"),
        "preview_eligible": sum(1 for i in items if i.preview_eligible),
        "buckets": counts,
    }


def _meta_parts(item: IntakeItem) -> list[str]:
    parts = [item.usb or "-"]
    if item.connection:
        parts.append(f"conn: {item.connection}")
    if item.catalogue_level:
        parts.append(f"cat: {item.catalogue_level}")
    if item.platform_match:
        parts.append(f"platform: {item.platform_match}")
    if item.upstream_projects:
        parts.append(f"upstream: {', '.join(item.upstream_projects[:3])}")
    return parts


def _format_peers(peers: tuple[int, ...], *, limit: int | None = None) -> str:
    shown = peers if limit is None else peers[:limit]
    text = ", ".join(f"#{n}" for n in shown)
    if limit is not None and len(peers) > limit:
        text += f" (+{len(peers) - limit} more)"
    return text


def format_digest(items: list[IntakeItem]) -> str:
    """Format a concise, prioritized maintainer digest without raw bodies."""
    if not items:
        return "Device intake digest: 0 open items."
    summary = summarize_intake(items)
    buckets = summary["buckets"]
    bucket_summary = " | ".join(
        f"{buckets[key]} {key}" for _, key, _ in BUCKET_ORDER if buckets.get(key)
    )
    lines = [
        f"Device intake digest: {summary['total']} open items "
        f"({summary['requests']} requests, {summary['test_reports']} test reports, "
        f"{summary['preview_eligible']} preview-eligible)",
        f"Buckets: {bucket_summary}",
    ]

    by_bucket: dict[str, list[IntakeItem]] = {}
    for item in items:
        by_bucket.setdefault(item.bucket, []).append(item)

    for prio, key, label in BUCKET_ORDER:
        group = by_bucket.get(key)
        if not group:
            continue
        lines.append("")
        lines.append(f"[P{prio}] {label} ({len(group)})")
        compact = key in COMPACT_BUCKETS
        for item in group:
            tag = "test" if item.kind == "test-report" else "req"
            meta = " | ".join(_meta_parts(item))
            if compact:
                extra = f" | missing: {item.missing_info[0]}" if item.missing_info else ""
                lines.append(f"  #{item.issue} [{tag}] {item.model} | {meta}{extra} | Next: {item.next_action} | {item.url}")
                if item.comment_hid:
                    ch = item.comment_hid[0]
                    lines.append(f"    Comment HID (no auto-add): {ch.summary} ({ch.url})")
                if item.evidence_reliable:
                    refs = ", ".join(f"#{e.issue} ({e.url})" for e in item.evidence_reliable[:2])
                    lines.append(f"    Reliable evidence: {refs}")
                if item.hid_peers:
                    lines.append(f"    HID peers (comparison lead only): {_format_peers(item.hid_peers, limit=5)}")
                continue

            preview_tag = " [preview-eligible]" if item.preview_eligible else ""
            lines.append(f"  #{item.issue} [{tag}] {item.model} | {meta}{preview_tag}")
            lines.append(f"    Next: {item.next_action} | {item.url}")
            if item.command:
                lines.append(f"    Prepare (final checks at preparation): {item.command}")
            if item.linked_prs:
                prs = ", ".join(f"#{p.number} via {p.match_kind} ({p.url})" for p in item.linked_prs)
                lines.append(f"    Linked PR: {prs}")
            elif item.branch:
                lines.append(f"    Branch: {item.branch}")
            if item.missing_info:
                lines.append("    Missing: " + "; ".join(item.missing_info))
            if item.comment_hid:
                for ch in item.comment_hid[:2]:
                    lines.append(f"    Comment HID (no auto-add): {ch.summary} | {ch.url}")
            if item.evidence_reliable:
                refs = "; ".join(f"#{e.issue} [{e.evidence_type}] {e.url}" for e in item.evidence_reliable[:3])
                lines.append(f"    Reliable evidence: {refs}")
            if item.evidence_ambiguous:
                refs = "; ".join(
                    f"#{e.issue} ({e.ambiguity_reason or 'ambiguous'}) {e.url}" for e in item.evidence_ambiguous[:2]
                )
                lines.append(f"    Ambiguous evidence: {refs}")
            if item.hid_peers:
                lines.append(f"    HID peers (comparison lead only): {_format_peers(item.hid_peers, limit=5)}")
    return "\n".join(lines)


def format_issue_detail(item: IntakeItem) -> str:
    """Format a detailed, sanitized view of one issue without dumping raw bodies."""
    preview_line = (
        "yes (final checks at preparation)" if item.preview_eligible else f"no ({item.preview_block_reason})"
    )
    lines = [
        f"Issue #{item.issue} [{item.kind}] — P{item.priority} {item.bucket} ({BUCKET_LABELS.get(item.bucket, item.bucket)})",
        f"URL: {item.url}",
        f"Queue status: {item.queue_status}",
        f"Model: {item.model}",
        f"USB ID: {item.usb or '-'}",
        f"Connection: {item.connection or '-'}",
        f"PeriHub version: {item.version or '-'}",
        f"Catalogue level: {item.catalogue_level or 'not in catalogue'}",
        f"Platform match: {item.platform_match or 'none'}",
        f"Upstream projects: {', '.join(item.upstream_projects) if item.upstream_projects else 'none'}",
        f"Needs maintainer: {'yes' if item.needs_maintainer else 'no'}",
        f"Preview eligible: {preview_line}",
    ]
    if item.pending_labels:
        lines.append(f"Pending labels: {', '.join(item.pending_labels)}")
    if item.branch:
        lines.append(f"Branch: {item.branch}")
    if item.linked_prs:
        lines.append("Linked open PRs:")
        for pr in item.linked_prs:
            lines.append(f"  - PR #{pr.number} (matched via {pr.match_kind}, branch {pr.head_ref}) {pr.url}")
    if item.ambiguous_usb:
        lines.append(f"Ambiguous USB: {item.ambiguity_note or 'yes'}")
    if item.related_issues:
        lines.append("Same USB ID issues: " + ", ".join(f"#{n}" for n in item.related_issues))
    if item.hid_peers:
        lines.append(f"HID peers (comparison lead only): {_format_peers(item.hid_peers)}")
    lines.append("Comment HID (matching USB ID, never auto-add):")
    if item.comment_hid:
        for ch in item.comment_hid:
            lines.append(f"  - {ch.summary} | {ch.url}")
    else:
        lines.append("  - none")
    lines.append("Reliable evidence:")
    if item.evidence_reliable:
        for ev in item.evidence_reliable:
            parts = [f"#{ev.issue} ({ev.state})", f"[{ev.evidence_type} via {ev.match_kind}]"]
            if ev.model:
                parts.append(f"model: {ev.model}")
            if ev.connection:
                parts.append(f"conn: {ev.connection}")
            if ev.version:
                parts.append(f"ver: {ev.version}")
            parts.append(ev.url)
            lines.append("  - " + " | ".join(parts))
    else:
        lines.append("  - none")
    lines.append("Ambiguous evidence:")
    if item.evidence_ambiguous:
        for ev in item.evidence_ambiguous:
            lines.append(
                f"  - #{ev.issue} ({ev.state}) [{ev.evidence_type} via {ev.match_kind}] | "
                f"{ev.ambiguity_reason or 'ambiguous'} | {ev.url}"
            )
    else:
        lines.append("  - none")
    lines.append("Missing information:")
    if item.missing_info:
        for m in item.missing_info:
            lines.append(f"  - {m}")
    else:
        lines.append("  - none")
    lines.append(f"Next action: {item.next_action}")
    if item.command:
        lines.append(f"Prepare command (final checks at preparation): {item.command}")
    return "\n".join(lines)


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Read-only prioritized maintainer digest for PeriHub device requests and test reports."
    )
    parser.add_argument("--repo", default=device_queue.DEFAULT_REPO, help=f"GitHub repository (default: {device_queue.DEFAULT_REPO})")
    parser.add_argument("--devices", type=Path, default=device_queue.DEFAULT_DEVICES, help="Path to site/devices.json")
    parser.add_argument("--upstream", type=Path, default=device_queue.DEFAULT_UPSTREAM, help="Path to tools/upstream-seen.json")
    parser.add_argument("--issue", type=int, default=None, help="Show detailed view for one open issue number")
    parser.add_argument("--json", action="store_true", dest="as_json", help="Output as JSON")
    return parser.parse_args(argv)


def main(
    argv: list[str] | None = None,
    *,
    reader: device_queue.GitHubReader | None = None,
    devices: list[dict] | None = None,
    upstream: dict[str, list[str]] | None = None,
) -> int:
    args = parse_args(argv)
    gh_reader = reader or device_queue.GitHubReader(repo=args.repo)
    dev_list = device_queue.load_devices(args.devices) if devices is None else devices
    up_map = device_queue.load_upstream(args.upstream) if upstream is None else upstream

    issues = gh_reader.fetch_all_issues()
    comments = gh_reader.fetch_issue_comments()
    open_prs = fetch_open_prs_with_details(gh_reader)
    auto_branches = gh_reader.fetch_auto_branches()

    items = build_intake(
        issues,
        dev_list,
        up_map,
        open_prs=open_prs,
        auto_branches=auto_branches,
        repo=args.repo,
        comments=comments,
    )

    if args.issue is not None:
        match = next((it for it in items if it.issue == args.issue), None)
        if match is None:
            print(f"Issue #{args.issue} not found in open device intake.", file=sys.stderr)
            return 1
        if args.as_json:
            print(json.dumps(asdict(match), indent=2))
        else:
            print(format_issue_detail(match))
        return 0

    if args.as_json:
        payload = {"summary": summarize_intake(items), "items": [asdict(it) for it in items]}
        print(json.dumps(payload, indent=2))
    else:
        print(format_digest(items))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
