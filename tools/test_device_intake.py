#!/usr/bin/env python3
"""Offline tests for tools/device_intake.py: python3 -I -m unittest discover -s tools -p "test_device_intake.py"
"""

import io
import json
import sys
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import device_intake  # noqa: E402
import device_queue  # noqa: E402


DEVICES = [
    {"brand": "Razer", "name": "Viper", "level": "experimental", "kind": "mouse", "usb_ids": ["1532:0078"]},
    {"brand": "Logitech", "name": "G502 HERO", "level": "supported", "kind": "mouse", "usb_ids": ["046d:c08b"]},
    {"brand": "Logitech", "name": "LIGHTSPEED Receiver", "level": "recognized", "kind": "receiver", "usb_ids": ["046d:c539"]},
    {"brand": "EVision", "name": "RGB Keyboard", "level": "read_only", "kind": "keyboard", "usb_ids": ["320f:505b"]},
]

UPSTREAM = {
    "openrazer": ["1532:00c1", "1532:00c2"],
    "libratbag": ["046d:c099"],
}

EVISION_FULL_SAW = (
    "PeriHub 0.18.0 on windows x86_64\n"
    "Device: Redragon K617\n"
    "USB ID: 320f:5099 (USB)\n"
    "HID collections:\n"
    "  interface 1, usage page ff1c, usage 0092\n"
    "Report descriptors:\n"
    "  interface 1, 32 bytes: usage page ff1c, usage 0092: id 04 (in 64, out 64)\n"
)

EVISION_COLLECTION_ONLY_SAW = (
    "PeriHub 0.9.5 on windows x86_64\n"
    "Device: Redragon K617\n"
    "USB ID: 320f:5099 (USB)\n"
    "HID collections:\n"
    "  interface 1, usage page ff1c, usage 0092\n"
)

PLAIN_NO_CHANNEL_SAW = (
    "PeriHub 0.18.0 on windows x86_64\n"
    "Device: Generic Office Mouse\n"
    "USB ID: 1234:5678 (USB)\n"
    "HID collections:\n"
    "  interface 0, usage page 0001, usage 0002\n"
    "Report descriptors:\n"
    "  interface 0, 48 bytes: usage page 0001, usage 0002: no id (in 8)\n"
)


VENDOR_PEER_SAW_TEMPLATE = (
    "PeriHub 0.18.0 on windows x86_64\n"
    "Device: {model}\n"
    "USB ID: {usb} (USB)\n"
    "HID collections:\n"
    "  interface 1, usage page ff99, usage 0001\n"
    "Report descriptors:\n"
    "  interface 1, 28 bytes: usage page ff99, usage 0001: id 07 (in 64, out 64)\n"
)


def make_issue(
    number: int,
    title: str,
    model: str = "",
    usb: str = "",
    *,
    labels: tuple[str, ...] = ("device request",),
    saw: str = "",
    extra_body: str = "",
    state: str = "open",
    user: dict | None = None,
    author_association: str = "NONE",
) -> dict:
    parts = []
    if model:
        parts.append(f"### Device model\n\n{model}")
    if usb:
        parts.append(f"### USB ID (vendor:product)\n\n{usb}")
    if saw:
        parts.append(f"### What PeriHub saw\n\n```text\n{saw}\n```")
    if extra_body:
        parts.append(extra_body)
    issue = {
        "number": number,
        "title": title,
        "state": state,
        "labels": [{"name": name} for name in labels],
        "body": "\n\n".join(parts),
        "html_url": f"https://github.com/hex-dump/perihub/issues/{number}",
        "author_association": author_association,
    }
    if user is not None:
        issue["user"] = user
    return issue


def make_comment(
    comment_id: int,
    issue_number: int,
    body: str,
    *,
    login: str = "reporter",
    user_type: str = "User",
    author_association: str = "AUTHOR",
) -> dict:
    return {
        "id": comment_id,
        "issue_url": f"https://api.github.com/repos/hex-dump/perihub/issues/{issue_number}",
        "html_url": f"https://github.com/hex-dump/perihub/issues/{issue_number}#issuecomment-{comment_id}",
        "user": {"login": login, "type": user_type},
        "author_association": author_association,
        "body": body,
    }


def make_test_report(
    number: int,
    title: str,
    usb: str,
    *,
    model: str = "Razer Viper",
    labels: tuple[str, ...] = ("test report",),
    extra: str = "",
) -> dict:
    body = (
        f"PeriHub 0.18.0 on windows x86_64\n"
        f"Device: {model} (mouse), USB ID {usb}\n"
        f"Connection: USB\n"
    )
    if extra:
        body += "\n" + extra
    return {
        "number": number,
        "title": title,
        "state": "open",
        "labels": [{"name": name} for name in labels],
        "body": body,
        "html_url": f"https://github.com/hex-dump/perihub/issues/{number}",
        "author_association": "NONE",
    }


class InternalWorkAndBacklogTests(unittest.TestCase):
    def test_needs_maintainer_promoted_even_on_known_and_test_reports(self):
        issues = [
            make_issue(10, "Razer Viper", "Razer Viper", "1532:0078", labels=("device request", "needs maintainer")),
            make_issue(11, "Razer Viper", "Razer Viper", "1532:0078", labels=("device request",)),
            make_test_report(12, "Test: Viper", "1532:0078", labels=("test report", "needs maintainer")),
            make_test_report(13, "Test: Viper", "1532:0078", labels=("test report",)),
        ]
        items = {it.issue: it for it in device_intake.build_intake(issues, DEVICES, UPSTREAM)}

        self.assertEqual(items[10].bucket, device_intake.BUCKET_NEEDS_MAINTAINER)
        self.assertTrue(items[10].needs_maintainer)
        self.assertEqual(items[10].catalogue_level, "experimental")
        self.assertFalse(device_intake.eligible_for_preview(items[10]))

        self.assertEqual(items[11].bucket, device_intake.BUCKET_ALREADY_KNOWN)
        self.assertFalse(items[11].needs_maintainer)

        self.assertEqual(items[12].bucket, device_intake.BUCKET_NEEDS_MAINTAINER)
        self.assertEqual(items[12].kind, "test-report")
        self.assertTrue(items[12].needs_maintainer)
        self.assertFalse(device_intake.eligible_for_preview(items[12]))

        self.assertEqual(items[13].bucket, device_intake.BUCKET_TEST_REPORT)
        self.assertFalse(items[13].needs_maintainer)

    def test_evidenced_vs_genuinely_missing_data(self):
        issues = [
            make_issue(
                20,
                "Unknown Mouse A",
                "Razer Mystery",
                "1532:9999",
                labels=("device request", "waiting for reporter"),
                saw=PLAIN_NO_CHANNEL_SAW.replace("1234:5678", "1532:9999"),
            ),
            make_test_report(21, "Closed test", "1532:9999", model="Razer Mystery"),
            make_issue(
                22,
                "Office Mouse",
                "Office Mouse",
                "1234:5678",
                labels=("device request", "waiting for reporter"),
                saw=PLAIN_NO_CHANNEL_SAW,
            ),
            make_issue(23, "No USB Mouse", "Some Mouse", ""),
        ]
        issues[1]["state"] = "closed"
        items = {it.issue: it for it in device_intake.build_intake(issues, DEVICES, UPSTREAM)}

        self.assertEqual(items[20].bucket, device_intake.BUCKET_EVIDENCED)
        self.assertEqual(len(items[20].evidence_reliable), 1)
        self.assertEqual(items[20].evidence_reliable[0].issue, 21)
        self.assertIn("/issues/21", items[20].evidence_reliable[0].url)
        self.assertIn("review existing evidence", items[20].next_action.lower())
        self.assertNotIn("ask", items[20].next_action.lower())
        self.assertNotIn("ping", items[20].next_action.lower())

        self.assertEqual(items[22].bucket, device_intake.BUCKET_MISSING_DATA)
        self.assertIn("Official software name and configurable settings", items[22].missing_info)
        self.assertIn("review existing evidence", items[22].next_action.lower())
        self.assertNotIn("request", items[22].next_action.lower())
        self.assertNotIn("ping", items[22].next_action.lower())

        self.assertEqual(items[23].bucket, device_intake.BUCKET_MISSING_DATA)
        self.assertIn("USB ID (vendor:product)", items[23].missing_info)


class LinkedPRTests(unittest.TestCase):
    def test_explicit_pr_refs_in_title_and_body_without_prefix_collision(self):
        issues = [
            make_issue(49, "Razer New A", "Razer New A", "1532:00c1"),
            make_issue(490, "Razer New B", "Razer New B", "1532:00c2"),
            make_test_report(55, "Test report 55", "1532:0078"),
        ]
        prs = [
            device_intake.PRRecord(
                number=701,
                head_ref="feat/razer-490",
                url="https://github.com/hex-dump/perihub/pull/701",
                title="Add Razer New B (#490)",
                body="Fixes #490 and mentions PR #49 and `#49` in code.",
            ),
            device_intake.PRRecord(
                number=702,
                head_ref="fix/viper-test",
                url="https://github.com/hex-dump/perihub/pull/702",
                title="Fix Viper handling",
                body="Addresses https://github.com/hex-dump/perihub/issues/55",
            ),
        ]
        items = {it.issue: it for it in device_intake.build_intake(issues, DEVICES, UPSTREAM, open_prs=prs)}

        # #49 must NOT match #490, PR #49, or `#49` in inline code.
        self.assertEqual(items[49].linked_prs, ())
        self.assertEqual(items[49].bucket, device_intake.BUCKET_AUTO_ADD)
        self.assertTrue(device_intake.eligible_for_preview(items[49]))
        self.assertEqual(
            items[49].command,
            "python3 -I tools/prepare_device.py 49 --patch device-49.patch",
        )

        # #490 matches PR #701 via title and is blocked from preview.
        self.assertEqual([(p.number, p.match_kind) for p in items[490].linked_prs], [(701, "title")])
        self.assertEqual(items[490].bucket, device_intake.BUCKET_LINKED_PR)
        self.assertFalse(device_intake.eligible_for_preview(items[490]))
        self.assertIsNone(items[490].command)

        # Test report #55 matches PR #702 via body URL.
        self.assertEqual([(p.number, p.match_kind) for p in items[55].linked_prs], [(702, "body")])
        self.assertEqual(items[55].bucket, device_intake.BUCKET_LINKED_PR)


class CommentHidAndGuardsTests(unittest.TestCase):
    def test_stronger_hid_in_comment_with_matching_id_never_enables_autoadd(self):
        issues = [
            make_issue(
                60,
                "Redragon K617",
                "Redragon K617",
                "320f:5099",
                saw=EVISION_COLLECTION_ONLY_SAW,
            ),
            make_issue(
                61,
                "Other KB",
                "Other KB",
                "320f:50aa",
                saw=EVISION_COLLECTION_ONLY_SAW.replace("320f:5099", "320f:50aa"),
            ),
        ]
        comments = [
            make_comment(9001, 60, f"Here is the newer report:\n```text\n{EVISION_FULL_SAW}\n```"),
            # Mismatched USB ID on issue #61 must be ignored.
            make_comment(9002, 61, f"Wrong device:\n```text\n{EVISION_FULL_SAW}\n```"),
        ]
        items = {it.issue: it for it in device_intake.build_intake(issues, DEVICES, UPSTREAM, comments=comments)}

        self.assertEqual(len(items[60].comment_hid), 1)
        ch = items[60].comment_hid[0]
        self.assertEqual(ch.platform_key, "evision")
        self.assertEqual(ch.platform_level, "full")
        self.assertIn("#issuecomment-9001", ch.url)
        # Never used to auto-add or enable preview!
        self.assertFalse(items[60].auto_addable)
        self.assertFalse(items[60].preview_eligible)
        self.assertFalse(device_intake.eligible_for_preview(items[60]))

        # Mismatched ID comment ignored on #61.
        self.assertEqual(items[61].comment_hid, ())

    def test_eligible_for_preview_guards_ambiguous_pending_related_duplicate_receiver_and_branches(self):
        # Single EVision full match is preview-eligible and suggests prepare_device.py.
        clean = make_issue(70, "Redragon K617", "Redragon K617", "320f:5099", saw=EVISION_FULL_SAW)
        items_clean = device_intake.build_intake([clean], DEVICES, UPSTREAM)
        self.assertTrue(device_intake.eligible_for_preview(items_clean[0]))
        self.assertEqual(
            items_clean[0].command,
            "python3 -I tools/prepare_device.py 70 --patch device-70.patch",
        )

        # Same USB ID on a different model makes USB ambiguous -> always blocked (no allow_ambiguous override).
        other = make_issue(
            71,
            "Different OEM KB",
            "Royal Kludge RK61",
            "320f:5099",
            saw=EVISION_FULL_SAW.replace("Redragon K617", "Royal Kludge RK61"),
        )
        items_ambig = {it.issue: it for it in device_intake.build_intake([clean, other], DEVICES, UPSTREAM)}
        self.assertTrue(items_ambig[70].ambiguous_usb)
        self.assertEqual(len(items_ambig[70].evidence_ambiguous), 1)
        self.assertFalse(device_intake.eligible_for_preview(items_ambig[70]))
        self.assertIsNone(items_ambig[70].command)
        with self.assertRaises(TypeError):
            device_intake.eligible_for_preview(items_ambig[70], allow_ambiguous=True)  # type: ignore[call-arg]

        # Another open issue with the same USB ID and identical model still blocks preview.
        same_model_twin = make_issue(72, "Redragon K617", "Redragon K617", "320f:5099", saw=EVISION_FULL_SAW)
        items_related = {it.issue: it for it in device_intake.build_intake([clean, same_model_twin], DEVICES, UPSTREAM)}
        self.assertEqual(items_related[70].related_issues, (72,))
        self.assertFalse(items_related[70].preview_eligible)
        self.assertIn("related open", items_related[70].preview_block_reason or "")
        self.assertIsNone(items_related[70].command)
        self.assertFalse(items_related[72].preview_eligible)
        self.assertIsNone(items_related[72].command)

        # Pending labels block preview.
        for pending_label in ("waiting for reporter", "needs captures"):
            pending_issue = make_issue(
                73,
                "Redragon K617",
                "Redragon K617",
                "320f:5099",
                labels=("device request", pending_label),
                saw=EVISION_FULL_SAW,
            )
            pending_item = device_intake.build_intake([pending_issue], DEVICES, UPSTREAM)[0]
            self.assertFalse(pending_item.preview_eligible)
            self.assertFalse(device_intake.eligible_for_preview(pending_item))
            self.assertIn("pending labels", pending_item.preview_block_reason or "")
            self.assertIsNone(pending_item.command)
            if pending_label == "waiting for reporter":
                self.assertIn("review existing evidence", pending_item.next_action.lower())
                self.assertNotIn("request", pending_item.next_action.lower())

        # Duplicate label blocks preview.
        dup_issue = make_issue(
            74,
            "Redragon K617",
            "Redragon K617",
            "320f:5099",
            labels=("device request", "duplicate"),
            saw=EVISION_FULL_SAW,
        )
        dup_item = device_intake.build_intake([dup_issue], DEVICES, UPSTREAM)[0]
        self.assertFalse(dup_item.preview_eligible)
        self.assertFalse(device_intake.eligible_for_preview(dup_item))
        self.assertEqual(dup_item.preview_block_reason, "marked duplicate")
        self.assertIsNone(dup_item.command)

        # Receiver USB ID or receiver-kind block blocks preview.
        receiver_issue = make_issue(
            75,
            "Logitech Receiver",
            "LIGHTSPEED Receiver",
            "046d:c539",
        )
        receiver_item = device_intake.build_intake([receiver_issue], DEVICES, UPSTREAM)[0]
        self.assertFalse(receiver_item.preview_eligible)
        self.assertFalse(device_intake.eligible_for_preview(receiver_item))
        self.assertEqual(receiver_item.preview_block_reason, "receiver USB ID")
        self.assertIsNone(receiver_item.command)

        receiver_block_issue = make_issue(
            76,
            "Razer Receiver",
            "Razer HyperPolling Dongle",
            "1532:00c1",
            extra_body='<!-- perihub:report {"v": 1, "form": "request", "usb": "1532:00c1", "kind": "receiver"} -->',
        )
        receiver_block_item = device_intake.build_intake([receiver_block_issue], DEVICES, UPSTREAM)[0]
        self.assertFalse(receiver_block_item.preview_eligible)
        self.assertFalse(device_intake.eligible_for_preview(receiver_block_item))
        self.assertEqual(receiver_block_item.preview_block_reason, "receiver USB ID")
        self.assertIsNone(receiver_block_item.command)

        # Existing auto branch blocks preview.
        items_branch = device_intake.build_intake([clean], DEVICES, UPSTREAM, auto_branches=["test/auto-320f-5099"])
        self.assertEqual(items_branch[0].bucket, device_intake.BUCKET_LINKED_PR)
        self.assertFalse(device_intake.eligible_for_preview(items_branch[0]))
        self.assertIsNone(items_branch[0].command)

    def test_hid_peers_shown_in_compact_digest_and_detail_without_promoting_eligibility(self):
        issues = [
            make_issue(
                90,
                "Mystery Pad A",
                "Mystery Pad A",
                "aaaa:0001",
                saw=VENDOR_PEER_SAW_TEMPLATE.format(model="Mystery Pad A", usb="aaaa:0001"),
            ),
            make_issue(
                91,
                "Mystery Pad B",
                "Mystery Pad B",
                "bbbb:0002",
                saw=VENDOR_PEER_SAW_TEMPLATE.format(model="Mystery Pad B", usb="bbbb:0002"),
            ),
        ]
        items = device_intake.build_intake(issues, DEVICES, UPSTREAM)
        by_num = {it.issue: it for it in items}

        self.assertEqual(by_num[90].hid_peers, (91,))
        self.assertEqual(by_num[91].hid_peers, (90,))
        # Compact bucket (missing-data), never promoted to evidenced or preview-eligible.
        self.assertEqual(by_num[90].bucket, device_intake.BUCKET_MISSING_DATA)
        self.assertFalse(by_num[90].preview_eligible)
        self.assertFalse(by_num[90].auto_addable)
        self.assertIsNone(by_num[90].command)

        digest = device_intake.format_digest(items)
        self.assertIn("HID peers (comparison lead only): #91", digest)
        self.assertIn("HID peers (comparison lead only): #90", digest)

        detail = device_intake.format_issue_detail(by_num[90])
        self.assertIn("HID peers (comparison lead only): #91", detail)


class CliAndSanitizationTests(unittest.TestCase):
    def _make_reader(self, issues, comments, prs, branches):
        def fake_runner(args):
            endpoint = next((a for a in args if a.startswith("repos/")), "")
            if "/issues/comments" in endpoint:
                return "\n".join(json.dumps(c) for c in comments)
            if "/issues?" in endpoint:
                return "\n".join(json.dumps(i) for i in issues)
            if "/pulls?" in endpoint:
                return "\n".join(json.dumps(p) for p in prs)
            if "/git/matching-refs/" in endpoint:
                return "\n".join(f"refs/heads/{b}" for b in branches)
            raise AssertionError(f"Unexpected gh args: {args}")

        return device_queue.GitHubReader(repo="hex-dump/perihub", runner=fake_runner)

    def test_cli_digest_detail_json_and_never_dumps_raw_bodies(self):
        raw_secret = "RAW_BODY_SENTINEL_DO_NOT_DUMP_999"
        issues = [
            make_issue(
                80,
                "Razer New A",
                "Razer New A",
                "1532:00c1",
                extra_body=f"### Extra\n\n{raw_secret}",
            ),
            make_issue(
                81,
                "Logitech G502",
                "Logitech G502 HERO",
                "046d:c08b",
                extra_body=f"### Extra\n\n{raw_secret}",
            ),
        ]
        comments = [make_comment(101, 80, f"Comment text {raw_secret}")]
        prs = [
            {
                "number": 900,
                "head": {"ref": "fix-g502"},
                "html_url": "https://github.com/hex-dump/perihub/pull/900",
                "title": "Fix #81",
                "body": f"PR body {raw_secret}",
            }
        ]
        reader = self._make_reader(issues, comments, prs, [])

        # Default digest
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = device_intake.main([], reader=reader, devices=DEVICES, upstream=UPSTREAM)
        self.assertEqual(rc, 0)
        digest = buf.getvalue()
        self.assertIn("Device intake digest: 2 open items", digest)
        self.assertIn("#80", digest)
        self.assertIn("[preview-eligible]", digest)
        self.assertIn("python3 -I tools/prepare_device.py 80 --patch device-80.patch", digest)
        self.assertIn("final checks at preparation", digest)
        self.assertIn("PR #900", digest)
        self.assertNotIn("gh workflow run", digest)
        self.assertNotIn(raw_secret, digest)

        # --issue 80 detailed
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = device_intake.main(["--issue", "80"], reader=reader, devices=DEVICES, upstream=UPSTREAM)
        self.assertEqual(rc, 0)
        detail = buf.getvalue()
        self.assertIn("Issue #80 [request]", detail)
        self.assertIn("Upstream projects: openrazer", detail)
        self.assertIn("Preview eligible: yes (final checks at preparation)", detail)
        self.assertIn("python3 -I tools/prepare_device.py 80 --patch device-80.patch", detail)
        self.assertNotIn("gh workflow run", detail)
        self.assertNotIn(raw_secret, detail)

        # --json
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = device_intake.main(["--json"], reader=reader, devices=DEVICES, upstream=UPSTREAM)
        self.assertEqual(rc, 0)
        raw_json = buf.getvalue()
        payload = json.loads(raw_json)
        self.assertEqual(payload["summary"]["total"], 2)
        self.assertEqual(payload["summary"]["preview_eligible"], 1)
        self.assertNotIn("gh workflow run", raw_json)
        self.assertNotIn(raw_secret, raw_json)

        # --issue 80 --json
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = device_intake.main(["--issue", "80", "--json"], reader=reader, devices=DEVICES, upstream=UPSTREAM)
        self.assertEqual(rc, 0)
        one_raw = buf.getvalue()
        one = json.loads(one_raw)
        self.assertEqual(one["issue"], 80)
        self.assertTrue(one["preview_eligible"])
        self.assertEqual(one["command"], "python3 -I tools/prepare_device.py 80 --patch device-80.patch")
        self.assertEqual(one["hid_peers"], [])
        self.assertNotIn("gh workflow run", one_raw)
        self.assertNotIn(raw_secret, one_raw)

        # --issue 999999 missing
        err = io.StringIO()
        with redirect_stderr(err):
            rc = device_intake.main(["--issue", "999999"], reader=reader, devices=DEVICES, upstream=UPSTREAM)
        self.assertEqual(rc, 1)
        self.assertIn("#999999", err.getvalue())


if __name__ == "__main__":
    unittest.main()
