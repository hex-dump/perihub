#!/usr/bin/env python3
"""Diff consecutive steps of a PeriHub USB recording (or pasted transfer lines).

Usage:
  python3 tools/diff_capture.py capture.txt
  python3 tools/diff_capture.py - < capture.txt
  python3 tools/diff_capture.py --issue 123
  python3 tools/diff_capture.py capture.txt --json

Safety: reads text only with regular expressions (Python stdlib). Never executes or evaluates input.
When --issue is given, `gh issue view` is called with an argument list (no shell).
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from dataclasses import dataclass, field
from typing import Any

REPO = "hex-dump/perihub"
RECORDING_HEADING = "USB recording of the official software"
MAX_ZERO_RUN = 4096

# Matches lines from crates/perihub-core/src/usbcap/summary.rs:
#   Step 1: DPI 800 to 1600 (at 0.0 s)
STEP_RE = re.compile(r"^Step\s+(\d+):\s*(.+?)(?:\s+\(at\s+[0-9.]+\s*s\))?\s*$")
SPECIAL_STEP_RE = re.compile(r"^(Before the first step|Recording)\s*$")
# Matches docs/captures.md WebHID recorder marks:
#   === lighting effect: Wave ===
WEB_MARK_RE = re.compile(r"^===\s*(.+?)\s*===\s*$")

# Matches transfer lines produced by usbcap/summary.rs:
#   +0.123 → SET_REPORT output id 10 if1: 10ff001a00005a ×2
#   +0.000 ← in ep82 if1: 11ff001a04025a(00×13)
# Also tolerates optional timestamp, spaced hex, and redacted `xx` bytes.
TRANSFER_RE = re.compile(
    r"^\s*(?:\+[0-9.]+\s+)?([→←])\s*(.+?)(?:\s*\((no answer|failed)\))?:\s*([0-9a-fA-FxX\s()×x]+?)"
    r"(?:\s+\(USBPcap's copy[^)]*\))?(?:\s+[×x](\d+))?\s*$"
)
# Matches WebHID recorder lines from docs/captures.md:
#   1.234  SEND  id=4  04 aa bb 06
WEB_TRANSFER_RE = re.compile(
    r"^\s*[0-9.]+\s+(SENDFEATURE|SEND|RECVFEATURE|RECV)\s+id=(\d+)\s+([0-9a-fA-F\s]+?)\s*$"
)
TOKEN_RE = re.compile(r"\(00[×x](\d+)\)|([0-9a-fA-F]{2}|xx)", re.I)


@dataclass
class Transfer:
    direction: str  # "→" or "←"
    channel: str  # e.g. "SET_REPORT output id 10 if1" or "out ep02 if1"
    data: list[int | None]  # None represents redacted `xx`
    repeat: int = 1
    status: str | None = None  # "no answer" or "failed"
    raw_line: str = ""

    @property
    def prefix_byte(self) -> str:
        if not self.data:
            return "empty"
        b0 = self.data[0]
        return "xx" if b0 is None else f"{b0:02x}"

    @property
    def group_key(self) -> tuple[str, int, str, str]:
        return (self.direction, len(self.data), self.channel, self.prefix_byte)

    def hex_str(self) -> str:
        return " ".join("xx" if b is None else f"{b:02x}" for b in self.data)


@dataclass
class Step:
    name: str
    transfers: list[Transfer] = field(default_factory=list)


def parse_hex_payload(text: str) -> list[int | None] | None:
    """Parse compact or spaced hex with optional `(00×N)` runs and `xx` redactions."""
    cleaned = text.strip()
    if not cleaned:
        return None
    out: list[int | None] = []
    pos = 0
    while pos < len(cleaned):
        if cleaned[pos].isspace():
            pos += 1
            continue
        m = TOKEN_RE.match(cleaned, pos)
        if not m:
            return None
        if m.group(1) is not None:
            count = int(m.group(1))
            if count > MAX_ZERO_RUN:
                count = MAX_ZERO_RUN
            out.extend([0] * count)
        else:
            tok = m.group(2).lower()
            out.append(None if tok == "xx" else int(tok, 16))
        pos = m.end()
    return out if out else None


def extract_recording_block(text: str) -> str:
    """Return the USB recording section from an issue body, or the full text if pasted directly."""
    idx = text.find(RECORDING_HEADING)
    if idx < 0:
        return text
    sub = text[idx:]
    lines = sub.splitlines()
    # Skip the heading line itself.
    collected: list[str] = []
    for line in lines[1:]:
        if line.startswith("### ") or line.startswith("<!-- perihub:report"):
            break
        collected.append(line)
    return "\n".join(collected)


def parse_steps(text: str) -> list[Step]:
    """Parse steps and their transfers from a PeriHub USB recording or WebHID capture."""
    block = extract_recording_block(text)
    steps: list[Step] = []
    current: Step | None = None

    def ensure_step() -> Step:
        nonlocal current
        if current is None:
            current = Step(name="Recording")
            steps.append(current)
        return current

    for line in block.splitlines():
        m_step = STEP_RE.match(line)
        if m_step:
            current = Step(name=f"Step {m_step.group(1)}: {m_step.group(2).strip()}")
            steps.append(current)
            continue
        m_spec = SPECIAL_STEP_RE.match(line)
        if m_spec:
            current = Step(name=m_spec.group(1))
            steps.append(current)
            continue
        m_mark = WEB_MARK_RE.match(line.strip())
        if m_mark:
            current = Step(name=m_mark.group(1).strip())
            steps.append(current)
            continue

        m_tr = TRANSFER_RE.match(line)
        if m_tr:
            payload = parse_hex_payload(m_tr.group(4))
            if payload is not None:
                step = ensure_step()
                channel = " ".join(m_tr.group(2).split())
                repeat = int(m_tr.group(5)) if m_tr.group(5) else 1
                step.transfers.append(
                    Transfer(
                        direction=m_tr.group(1),
                        channel=channel,
                        data=payload,
                        repeat=repeat,
                        status=m_tr.group(3),
                        raw_line=line.strip(),
                    )
                )
            continue

        m_web = WEB_TRANSFER_RE.match(line)
        if m_web:
            kind, rid, hex_part = m_web.group(1), int(m_web.group(2)), m_web.group(3)
            payload = parse_hex_payload(hex_part)
            if payload is not None:
                step = ensure_step()
                direction = "→" if kind.startswith("SEND") else "←"
                rtype = "feature" if "FEATURE" in kind else ("output" if direction == "→" else "input")
                channel = f"{'SET_REPORT' if direction == '→' else 'REPORT'} {rtype} id {rid:02x}"
                step.transfers.append(
                    Transfer(
                        direction=direction,
                        channel=channel,
                        data=[rid, *payload] if rid != 0 else payload,
                        repeat=1,
                        raw_line=line.strip(),
                    )
                )

    return steps


def _check_sum8_checksums(packets: list[list[int]], changed: list[int], length: int) -> list[dict[str, Any]]:
    candidates: list[dict[str, Any]] = []
    if len(packets) < 2:
        return candidates
    confidence = "low (only 2 packets)" if len(packets) == 2 else f"high ({len(packets)} packets)"

    for c in changed:
        for start in (0, 1):
            if start >= length or c < start:
                continue
            scope = f"bytes {start}..{length - 1}"
            sum_offsets: set[int] = set()
            inv_sum_offsets: set[int] = set()
            xor_offsets: set[int] = set()
            for pkt in packets:
                others = [pkt[i] for i in range(start, length) if i != c]
                if not others:
                    break
                s = sum(others) & 0xFF
                x = 0
                for b in others:
                    x ^= b
                sum_offsets.add((pkt[c] - s) & 0xFF)
                inv_sum_offsets.add((pkt[c] + s) & 0xFF)
                xor_offsets.add(pkt[c] ^ x)
            if len(sum_offsets) == 1:
                k = next(iter(sum_offsets))
                formula = f"sum({scope} != {c})" if k == 0 else f"(sum({scope} != {c}) + 0x{k:02x}) & 0xff"
                candidates.append(
                    {"offsets": [c], "kind": "sum8", "constant": k, "formula": formula, "confidence": confidence}
                )
            elif len(inv_sum_offsets) == 1:
                k = next(iter(inv_sum_offsets))
                formula = f"(0x{k:02x} - sum({scope} != {c})) & 0xff"
                candidates.append(
                    {"offsets": [c], "kind": "neg_sum8", "constant": k, "formula": formula, "confidence": confidence}
                )
            if len(xor_offsets) == 1:
                k = next(iter(xor_offsets))
                formula = f"xor({scope} != {c})" if k == 0 else f"xor({scope} != {c}) ^ 0x{k:02x}"
                candidates.append(
                    {"offsets": [c], "kind": "xor8", "constant": k, "formula": formula, "confidence": confidence}
                )
    return candidates


def _check_sum16_checksums(packets: list[list[int]], changed: list[int], length: int) -> list[dict[str, Any]]:
    candidates: list[dict[str, Any]] = []
    if len(packets) < 2:
        return candidates
    confidence = "low (only 2 packets)" if len(packets) == 2 else f"high ({len(packets)} packets)"
    changed_set = set(changed)
    for c in changed:
        if c + 1 not in changed_set or c + 1 >= length:
            continue
        for start in (0, 1):
            if c < start:
                continue
            scope = f"bytes {start}..{length - 1}"
            le_offsets: set[int] = set()
            be_offsets: set[int] = set()
            for pkt in packets:
                others_sum = sum(pkt[i] for i in range(start, length) if i not in (c, c + 1)) & 0xFFFF
                le_val = pkt[c] | (pkt[c + 1] << 8)
                be_val = (pkt[c] << 8) | pkt[c + 1]
                le_offsets.add((le_val - others_sum) & 0xFFFF)
                be_offsets.add((be_val - others_sum) & 0xFFFF)
            if len(le_offsets) == 1:
                k = next(iter(le_offsets))
                formula = f"sum({scope}) u16 LE" if k == 0 else f"(sum({scope}) + 0x{k:04x}) u16 LE"
                candidates.append(
                    {"offsets": [c, c + 1], "kind": "sum16_le", "constant": k, "formula": formula, "confidence": confidence}
                )
            if len(be_offsets) == 1:
                k = next(iter(be_offsets))
                formula = f"sum({scope}) u16 BE" if k == 0 else f"(sum({scope}) + 0x{k:04x}) u16 BE"
                candidates.append(
                    {"offsets": [c, c + 1], "kind": "sum16_be", "constant": k, "formula": formula, "confidence": confidence}
                )
    return candidates


def detect_checksums(packets: list[list[int | None]], changed: list[int]) -> list[dict[str, Any]]:
    """Detect potential sum8, neg-sum8, xor8, sum16 LE/BE checksum bytes across distinct packets."""
    # Only analyze complete (non-redacted) distinct packets.
    concrete: list[list[int]] = []
    seen: set[tuple[int, ...]] = set()
    for p in packets:
        if any(b is None for b in p):
            continue
        t = tuple(int(b) for b in p)  # type: ignore[arg-type]
        if t not in seen:
            seen.add(t)
            concrete.append(list(t))
    if len(concrete) < 2 or not changed:
        return []
    length = len(concrete[0])
    # Require at least one other byte to change besides the single candidate byte.
    # For sum16, require at least 3 changed bytes so we don't report trivial pairs.
    out = []
    if len(changed) >= 2:
        out.extend(_check_sum8_checksums(concrete, changed, length))
    if len(changed) >= 3:
        out.extend(_check_sum16_checksums(concrete, changed, length))
    # Prefer k == 0 and start == 0 matches, and avoid reporting both start=0 and start=1 for identical k if byte 0 is 0.
    dedup: list[dict[str, Any]] = []
    seen_keys: set[tuple[Any, ...]] = set()
    for cand in out:
        key = (tuple(cand["offsets"]), cand["kind"], cand["constant"])
        if key not in seen_keys:
            seen_keys.add(key)
            dedup.append(cand)
    # Sort zero-constant checksums first, then highest offsets (common trailer position).
    dedup.sort(key=lambda d: (0 if d["constant"] == 0 else 1, -max(d["offsets"]), d["kind"]))
    return dedup


def _unique_packets(transfers: list[Transfer]) -> list[list[int | None]]:
    out: list[list[int | None]] = []
    seen: set[tuple[int | None, ...]] = set()
    for t in transfers:
        key = tuple(t.data)
        if key not in seen:
            seen.add(key)
            out.append(t.data)
    return out


def _format_byte(b: int | None) -> str:
    return "xx" if b is None else f"0x{b:02x} ({b})"


def _describe_pair_diff(before: list[int | None], after: list[int | None]) -> list[dict[str, Any]]:
    changed = [i for i in range(len(before)) if before[i] != after[i]]
    diffs: list[dict[str, Any]] = []
    for i in changed:
        b, a = before[i], after[i]
        entry: dict[str, Any] = {
            "offset": i,
            "before_hex": "xx" if b is None else f"{b:02x}",
            "after_hex": "xx" if a is None else f"{a:02x}",
            "before_dec": b,
            "after_dec": a,
        }
        if b is not None and a is not None:
            entry["delta"] = a - b
        diffs.append(entry)

    # Contiguous 2-byte windows for u16 LE / u16 BE interpretation.
    pairs: list[dict[str, Any]] = []
    changed_set = set(changed)
    for i in changed:
        if i + 1 in changed_set:
            b0, b1 = before[i], before[i + 1]
            a0, a1 = after[i], after[i + 1]
            if b0 is not None and b1 is not None and a0 is not None and a1 is not None:
                pairs.append(
                    {
                        "offsets": [i, i + 1],
                        "u16_le_before": b0 | (b1 << 8),
                        "u16_le_after": a0 | (a1 << 8),
                        "u16_be_before": (b0 << 8) | b1,
                        "u16_be_after": (a0 << 8) | a1,
                    }
                )
    return [{"bytes": diffs, "u16_pairs": pairs}] if diffs else []


def analyze(steps: list[Step]) -> dict[str, Any]:
    """Group transfers across steps and compute constant/changed offsets and checksum hints."""
    # Map group_key -> list of (step_index, unique_packets)
    groups: dict[tuple[str, int, str, str], dict[int, list[list[int | None]]]] = {}
    for si, step in enumerate(steps):
        for tr in step.transfers:
            by_step = groups.setdefault(tr.group_key, {})
            pkts = by_step.setdefault(si, [])
            if tr.data not in pkts:
                pkts.append(tr.data)

    report_groups: list[dict[str, Any]] = []
    for (direction, length, channel, prefix_byte), by_step in groups.items():
        all_packets: list[list[int | None]] = []
        for si in sorted(by_step):
            all_packets.extend(by_step[si])
        if len(_unique_packets_raw(all_packets)) < 2:
            continue

        constant_offsets = [i for i in range(length) if len({p[i] for p in all_packets}) == 1]
        changed_offsets = [i for i in range(length) if i not in constant_offsets]

        step_diffs: list[dict[str, Any]] = []
        present_steps = sorted(by_step)
        for idx in range(len(present_steps) - 1):
            sa, sb = present_steps[idx], present_steps[idx + 1]
            # Compare last unique packet of step A with first unique packet of step B that differs.
            pa = by_step[sa][-1]
            pb = by_step[sb][0]
            if pa == pb and len(by_step[sb]) > 1:
                pb = next((p for p in by_step[sb] if p != pa), pb)
            if pa != pb:
                detail = _describe_pair_diff(pa, pb)[0]
                step_diffs.append(
                    {
                        "from_step": steps[sa].name,
                        "to_step": steps[sb].name,
                        "before": " ".join("xx" if b is None else f"{b:02x}" for b in pa),
                        "after": " ".join("xx" if b is None else f"{b:02x}" for b in pb),
                        **detail,
                    }
                )

        # Also note intra-step differences if only one step had multiple distinct packets.
        if not step_diffs and len(present_steps) == 1:
            pkts = by_step[present_steps[0]]
            for idx in range(len(pkts) - 1):
                pa, pb = pkts[idx], pkts[idx + 1]
                if pa != pb:
                    detail = _describe_pair_diff(pa, pb)[0]
                    step_diffs.append(
                        {
                            "from_step": steps[present_steps[0]].name,
                            "to_step": steps[present_steps[0]].name,
                            "before": " ".join("xx" if b is None else f"{b:02x}" for b in pa),
                            "after": " ".join("xx" if b is None else f"{b:02x}" for b in pb),
                            **detail,
                        }
                    )

        report_groups.append(
            {
                "direction": direction,
                "length": length,
                "channel": channel,
                "prefix": prefix_byte,
                "steps": [steps[i].name for i in present_steps],
                "packet_count": len(_unique_packets_raw(all_packets)),
                "constant_offsets": constant_offsets,
                "changed_offsets": changed_offsets,
                "step_diffs": step_diffs,
                "checksum_candidates": detect_checksums(all_packets, changed_offsets),
            }
        )

    return {
        "steps": [s.name for s in steps],
        "transfer_count": sum(len(s.transfers) for s in steps),
        "groups": report_groups,
    }


def _unique_packets_raw(packets: list[list[int | None]]) -> list[list[int | None]]:
    out: list[list[int | None]] = []
    seen: set[tuple[int | None, ...]] = set()
    for p in packets:
        key = tuple(p)
        if key not in seen:
            seen.add(key)
            out.append(p)
    return out


def _compress_ranges(offsets: list[int]) -> str:
    if not offsets:
        return "none"
    ranges: list[str] = []
    start = prev = offsets[0]
    for o in offsets[1:]:
        if o == prev + 1:
            prev = o
        else:
            ranges.append(f"{start}" if start == prev else f"{start}..{prev}")
            start = prev = o
    ranges.append(f"{start}" if start == prev else f"{start}..{prev}")
    return ", ".join(ranges)


def format_text(result: dict[str, Any]) -> str:
    lines: list[str] = []
    lines.append(
        f"Parsed {len(result['steps'])} step(s), {result['transfer_count']} transfer(s), "
        f"{len(result['groups'])} changing packet group(s)."
    )
    if not result["groups"]:
        lines.append("No changing packet groups found across steps.")
        return "\n".join(lines)

    for g in result["groups"]:
        lines.append("")
        lines.append(
            f"=== {g['direction']} {g['channel']} (prefix 0x{g['prefix']}, {g['length']} bytes, "
            f"{g['packet_count']} distinct packets) ==="
        )
        lines.append(f"  Constant offsets: {_compress_ranges(g['constant_offsets'])}")
        lines.append(f"  Changed offsets:  {_compress_ranges(g['changed_offsets'])}")

        for d in g["step_diffs"]:
            lines.append(f"  [{d['from_step']}] -> [{d['to_step']}]")
            for b in d["bytes"]:
                before = "xx" if b["before_dec"] is None else f"0x{b['before_hex']} ({b['before_dec']})"
                after = "xx" if b["after_dec"] is None else f"0x{b['after_hex']} ({b['after_dec']})"
                delta = f" [delta {b['delta']:+d}]" if "delta" in b else ""
                lines.append(f"    byte[{b['offset']:2d}]: {before} -> {after}{delta}")
            for p in d["u16_pairs"]:
                o0, o1 = p["offsets"]
                lines.append(
                    f"    u16[{o0:2d}..{o1:2d}]: "
                    f"LE {p['u16_le_before']} -> {p['u16_le_after']} | "
                    f"BE {p['u16_be_before']} -> {p['u16_be_after']}"
                )

        if g["checksum_candidates"]:
            lines.append("  Possible checksum(s):")
            for c in g["checksum_candidates"][:4]:
                offs = ", ".join(str(o) for o in c["offsets"])
                lines.append(f"    offset [{offs}] ({c['kind']}): {c['formula']} [{c['confidence']}]")
    return "\n".join(lines)


def read_issue_body(issue: int) -> str:
    if issue <= 0:
        raise ValueError(f"--issue must be positive, got {issue}")
    proc = subprocess.run(
        ["gh", "issue", "view", str(issue), "--repo", REPO, "--json", "body", "--jq", ".body"],
        check=False,
        capture_output=True,
        text=True,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"gh issue view #{issue} failed: {proc.stderr.strip()}")
    return proc.stdout


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Diff consecutive steps of a PeriHub USB recording.")
    parser.add_argument("path", nargs="?", default="-", help="Capture file path, or '-' for stdin (default: -).")
    parser.add_argument("--issue", type=int, help="Read the body of a GitHub issue via gh CLI.")
    parser.add_argument("--json", action="store_true", help="Emit JSON instead of formatted text.")
    args = parser.parse_args(argv)

    try:
        if args.issue is not None:
            text = read_issue_body(args.issue)
        elif args.path == "-":
            text = sys.stdin.read()
        else:
            with open(args.path, encoding="utf-8", errors="replace") as fh:
                text = fh.read()
        result = analyze(parse_steps(text))
    except (OSError, ValueError, RuntimeError) as exc:
        print(f"diff_capture.py: {exc}", file=sys.stderr)
        return 1

    if args.json:
        print(json.dumps(result, indent=2, ensure_ascii=False))
    else:
        print(format_text(result))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
