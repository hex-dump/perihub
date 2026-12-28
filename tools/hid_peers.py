#!/usr/bin/env python3
"""Read-only maintainer investigation helper grouping device requests by exact vendor HID descriptors.

Provides ``peers(issues: list[dict]) -> dict[int, list[int]]``. Sharing an exact full set of vendor HID
descriptors is only a lead for maintainer investigation; it makes no claim of the same device and has
no effect on matching, triage, or eligibility.
"""

from __future__ import annotations

import sys
from pathlib import Path

_TOOLS_DIR = str(Path(__file__).resolve().parent)
if _TOOLS_DIR not in sys.path:
    sys.path.insert(0, _TOOLS_DIR)

import platforms  # noqa: E402
import triage  # noqa: E402

VENDOR_PAGE_MIN = 0xFF00
Fingerprint = frozenset[tuple[tuple[int, int, int], frozenset[tuple[int, int, int, int]]]]


def _label_names(issue: dict) -> set[str]:
    return {
        label["name"] if isinstance(label, dict) else label
        for label in (issue.get("labels") or ())
        if (isinstance(label, dict) and isinstance(label.get("name"), str)) or isinstance(label, str)
    }


def _request_saw(issue: dict) -> str:
    """Return 'What PeriHub saw' from an original PeriHub device request body, or ''."""
    body = issue.get("body")
    if not isinstance(body, str) or not body.strip():
        return ""
    labels = _label_names(issue)
    if "test report" in labels and "device request" not in labels:
        return ""
    block = triage.read_block(body)
    if block and block.get("form") != "request":
        return ""
    stripped = triage.without_block(body)
    answers = triage.fields(stripped)
    if "What PeriHub saw" in answers:
        return answers["What PeriHub saw"]
    if not answers:
        pasted = triage.pasted(stripped)
        if pasted and pasted[0] == "device request":
            return stripped
    return ""


def _vendor_fingerprint(saw: str) -> Fingerprint | None:
    """Build the exact full-set vendor HID descriptor fingerprint, or None if ineligible."""
    if not saw:
        return None
    vendor: dict[tuple[int, int, int], frozenset[tuple[int, int, int, int]]] = {}
    has_out_or_feat = False
    for (iface, page, usage), reports in platforms.descriptors_of(saw).items():
        if page < VENDOR_PAGE_MIN:
            continue
        valid = frozenset((r.id, r.input, r.output, r.feature) for r in reports if r.input or r.output or r.feature)
        if not valid:
            return None
        has_out_or_feat = has_out_or_feat or any(out or feat for _, _, out, feat in valid)
        vendor[(iface, page, usage)] = valid
    return frozenset(vendor.items()) if vendor and has_out_or_feat else None


def peers(issues: list[dict]) -> dict[int, list[int]]:
    """Map each eligible device request issue number to sorted other issue numbers with the exact
    same full set of vendor HID descriptors (page >= 0xff00, at least one output or feature report).
    """
    groups: dict[Fingerprint, set[int]] = {}
    seen: set[int] = set()
    for issue in issues:
        if not isinstance(issue, dict) or issue.get("pull_request") not in (None, False):
            continue
        number = issue.get("number")
        if type(number) is not int or number <= 0 or number in seen:
            continue
        seen.add(number)
        fp = _vendor_fingerprint(_request_saw(issue))
        if fp is not None:
            groups.setdefault(fp, set()).add(number)
    result: dict[int, list[int]] = {}
    for numbers in groups.values():
        if len(numbers) > 1:
            ordered = sorted(numbers)
            for num in ordered:
                result[num] = [other for other in ordered if other != num]
    return dict(sorted(result.items()))
