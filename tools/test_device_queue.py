#!/usr/bin/env python3
"""Offline tests of tools/device_queue.py: python3 -I -m unittest discover -s tools -p "test_*.py"
"""

import io
import json
import sys
import unittest
from contextlib import redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import device_queue  # noqa: E402


DEVICES = [
    {"brand": "Razer", "name": "Viper", "level": "experimental", "kind": "mouse", "usb_ids": ["1532:0078"]},
    {"brand": "Logitech", "name": "G502 HERO", "level": "supported", "kind": "mouse", "usb_ids": ["046d:c08b"]},
    {"brand": "EVision", "name": "RGB Keyboard", "level": "read_only", "kind": "keyboard", "usb_ids": ["320f:505b"]},
]

UPSTREAM = {
    "openrazer": ["1532:00c1", "1532:00c2", "1532:00c3", "1532:00c4"],
    "libratbag": ["046d:c099"],
}

EVISION_SAW = (
    "PeriHub 0.18.0 on windows x86_64\n"
    "Device: Redragon Test KB\n"
    "USB ID: 320f:5099 (USB)\n"
    "HID collections:\n"
    "  interface 1, usage page ff1c, usage 0092\n"
    "Report descriptors:\n"
    "  interface 1, 32 bytes: usage page ff1c, usage 0092: id 04 (in 64, out 64)\n"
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
    pull_request: dict | None = None,
    user: dict | None = None,
    author_association: str = "NONE",
    html_url: str | None = None,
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
        "html_url": html_url or f"https://github.com/hex-dump/perihub/issues/{number}",
        "author_association": author_association,
    }
    if user is not None:
        issue["user"] = user
    if pull_request is not None:
        issue["pull_request"] = pull_request
    return issue


def make_comment(
    comment_id: int,
    issue_number: int,
    body: str,
    *,
    login: str = "tester",
    user_type: str = "User",
    author_association: str = "NONE",
    is_pr: bool = False,
) -> dict:
    kind = "pull" if is_pr else "issues"
    return {
        "id": comment_id,
        "issue_url": f"https://api.github.com/repos/hex-dump/perihub/issues/{issue_number}",
        "html_url": f"https://github.com/hex-dump/perihub/{kind}/{issue_number}#issuecomment-{comment_id}",
        "user": {"login": login, "type": user_type},
        "author_association": author_association,
        "body": body,
    }


class DetectionTests(unittest.TestCase):
    def test_only_one_command_per_id(self):
        issues = [make_issue(n, "Device request: Mouse", "Mouse", "1532:00c1") for n in (12, 8)]
        items = device_queue.build_queue(issues, DEVICES, UPSTREAM)
        self.assertEqual([x.issue for x in items if x.command], [8])
        self.assertIn("#8", items[1].next_step)

    def test_identifies_by_label_template_and_block_and_ignores_prs(self):
        by_label = make_issue(1, "Device request: Mouse A", "Mouse A", "1532:00c1", labels=("device request",))
        by_template = make_issue(
            2,
            "New mouse",
            "Mouse B",
            "1532:00c2",
            labels=(),
            extra_body="### What the device can do in its official software\n\n- [x] DPI",
        )
        by_block = {
            "number": 3,
            "title": "From app",
            "state": "open",
            "labels": [],
            "body": '<!-- perihub:report {"v":1,"form":"request","usb":"1532:00c1","name":"App Mouse","answers":{},"checks":{}} -->',
        }
        pr_item = make_issue(4, "PR masquerading as issue", "Mouse C", "1532:00c1", pull_request={"url": "https://example/4"})
        test_report = make_issue(5, "Test report: Viper", "Viper", "1532:0078", labels=("test report",))
        bug_issue = {"number": 6, "title": "Crash on startup", "state": "open", "labels": [{"name": "bug"}], "body": "stack trace"}
        closed_req = make_issue(7, "Closed request", "Mouse D", "1532:00c1", state="closed")

        self.assertTrue(device_queue.is_device_request(by_label))
        self.assertTrue(device_queue.is_device_request(by_template))
        self.assertTrue(device_queue.is_device_request(by_block))
        self.assertFalse(device_queue.is_device_request(pr_item))
        self.assertFalse(device_queue.is_device_request(test_report))
        self.assertFalse(device_queue.is_device_request(bug_issue))
        self.assertFalse(device_queue.is_device_request(closed_req))


class QueueAndAutoAddTests(unittest.TestCase):
    def test_known_device_shows_pending_labels_and_independent_evidence(self):
        requests = [
            make_issue(1, "Viper", "Viper", "1532:0078", labels=("device request", "needs captures", "waiting for reporter")),
            make_issue(2, "Other revision", "Other revision", "1532:0078"),
        ]
        block = '<!-- perihub:report\n{"v":1,"form":"test","usb":"1532:0078"}\n-->'
        reports = [
            make_issue(3, "Test", labels=("test report",), extra_body=block),
            make_issue(4, "Closed", labels=("test report",), extra_body=block, state="closed"),
            make_issue(5, "Other", labels=("test report",), extra_body="log 1532:0078"),
        ]
        items = device_queue.build_queue(iter(requests + reports), DEVICES, UPSTREAM)
        self.assertEqual(len(items), 2)
        self.assertEqual(items[0].related_issues, (2, 3))
        self.assertEqual(items[0].pending_labels, ("needs captures", "waiting for reporter"))
        self.assertIn("Same USB ID: #2, #3", device_queue.format_queue(items))
        self.assertIsNone(items[0].command)

    def test_auto_addable_openrazer_and_platform_sibling_emit_exact_safe_command(self):
        razer_req = make_issue(10, "Device request: Razer Viper V3", "Razer Viper V3", "1532:00c1")
        evision_req = make_issue(11, "Device request: Redragon Test KB", "Redragon Test KB", "320f:5099", saw=EVISION_SAW)

        items = device_queue.build_queue([evision_req, razer_req], DEVICES, UPSTREAM)
        self.assertEqual([i.issue for i in items], [10, 11])
        self.assertEqual(items[0].status, "auto-add-ready")
        self.assertTrue(items[0].auto_addable)
        self.assertEqual(
            items[0].command,
            "gh workflow run auto-add.yml --repo hex-dump/perihub -f issue=10 -f usb=1532:00c1",
        )
        self.assertEqual(items[1].status, "auto-add-ready")
        self.assertTrue(items[1].auto_addable)
        self.assertEqual(
            items[1].command,
            "gh workflow run auto-add.yml --repo hex-dump/perihub -f issue=11 -f usb=320f:5099",
        )

    def test_no_command_when_branch_exists_pr_exists_known_or_needs_maintainer(self):
        has_pr = make_issue(20, "Device request: Razer A", "Razer A", "1532:00c1")
        has_branch = make_issue(21, "Device request: Razer B", "Razer B", "1532:00c2")
        needs_maint = make_issue(
            22,
            "Device request: Razer C",
            "Razer C",
            "1532:00c3",
            labels=("device request", "needs maintainer"),
        )
        already_known = make_issue(23, "Device request: Razer Viper", "Razer Viper", "1532:0078")
        ready_auto = make_issue(24, "Device request: Razer D", "Razer D", "1532:00c4")

        prs = [device_queue.OpenPR(number=301, head_ref="test/auto-1532-00c1")]
        branches = ["test/auto-1532-00c1", "test/auto-1532-00c2"]

        items = device_queue.build_queue(
            [already_known, needs_maint, has_branch, has_pr, ready_auto],
            DEVICES,
            UPSTREAM,
            open_prs=prs,
            auto_branches=branches,
        )
        by_num = {item.issue: item for item in items}

        # Priority order: P1 auto-add -> P2 pr-open -> P3 branch-exists -> P4 needs-maintainer -> P6 already-known
        self.assertEqual([item.issue for item in items], [24, 20, 21, 22, 23])

        self.assertIsNotNone(by_num[24].command)
        self.assertIsNone(by_num[20].command)
        self.assertEqual(by_num[20].pr, 301)
        self.assertEqual(by_num[20].branch, "test/auto-1532-00c1")

        self.assertIsNone(by_num[21].command)
        self.assertEqual(by_num[21].branch, "test/auto-1532-00c2")
        self.assertIsNone(by_num[21].pr)

        self.assertIsNone(by_num[22].command)
        self.assertEqual(by_num[22].status, "needs-maintainer")

        self.assertIsNone(by_num[23].command)
        self.assertEqual(by_num[23].status, "already-known")

    def test_sanitizes_model_and_never_leaks_raw_body_or_logs(self):
        raw_secret_log = "RAW_HID_DESCRIPTOR_DUMP_DO_NOT_PRINT_987654"
        nasty_model = "\x1b[31mEvil `@user` | Mouse <script>\n" + raw_secret_log + "\nmore log lines"
        issue = make_issue(
            30,
            "Device request: messy",
            nasty_model,
            "dead:beef",
            saw=f"PeriHub 0.18.0 on linux x86_64\nUSB ID: dead:beef (USB)\n{raw_secret_log}",
        )
        items = device_queue.build_queue([issue], DEVICES, UPSTREAM)
        text = device_queue.format_queue(items)

        self.assertEqual(len(items), 1)
        self.assertEqual(items[0].model, "Evil user / Mouse script")
        self.assertNotIn("\x1b", text)
        self.assertNotIn("`", text)
        self.assertNotIn("@", text)
        self.assertNotIn(raw_secret_log, text)

    def test_command_builder_rejects_unsafe_inputs(self):
        with self.assertRaises(ValueError):
            device_queue.format_auto_add_command(0, "1532:00c1")
        with self.assertRaises(ValueError):
            device_queue.format_auto_add_command(12, "1532:00c1; rm -rf /")
        with self.assertRaises(ValueError):
            device_queue.format_auto_add_command(12, "1532:00c1", repo="bad repo/name")


class GitHubReaderAndCliTests(unittest.TestCase):
    def test_github_reader_uses_paginated_gh_api_and_filters_prs(self):
        calls: list[list[str]] = []

        def fake_runner(args: list[str]) -> str:
            calls.append(args)
            endpoint = args[2]
            if endpoint.startswith("repos/hex-dump/perihub/issues/comments?"):
                return "\n".join(
                    [
                        json.dumps(make_comment(701, 40, "Maintainer note", login="hex-dump", author_association="OWNER")),
                        json.dumps(make_comment(702, 41, "PR comment", login="hex-dump", author_association="OWNER", is_pr=True)),
                    ]
                )
            if endpoint.startswith("repos/hex-dump/perihub/issues?"):
                return "\n".join(
                    [
                        json.dumps(make_issue(40, "Device request: Razer New", "Razer New", "1532:00c1")),
                        json.dumps(make_issue(41, "PR item", "Ignored", "1532:00c2", pull_request={"url": "u"})),
                    ]
                )
            if endpoint.startswith("repos/hex-dump/perihub/pulls?"):
                return json.dumps({"number": 500, "head": {"ref": "test/auto-1532-00c2"}, "html_url": "https://example/500"})
            if endpoint.startswith("repos/hex-dump/perihub/git/matching-refs/heads/test/auto-"):
                return "refs/heads/test/auto-1532-00c2\nrefs/heads/test/auto-320f-5099\n"
            raise AssertionError(f"Unexpected gh args: {args}")

        reader = device_queue.GitHubReader(repo="hex-dump/perihub", runner=fake_runner)
        issues = reader.fetch_open_issues()
        all_issues = reader.fetch_all_issues()
        comments = reader.fetch_issue_comments()
        prs = reader.fetch_open_prs()
        branches = reader.fetch_auto_branches()

        self.assertEqual([i["number"] for i in issues], [40])
        self.assertEqual([i["number"] for i in all_issues], [40])
        self.assertEqual([c["id"] for c in comments], [701])
        self.assertEqual(prs, [device_queue.OpenPR(number=500, head_ref="test/auto-1532-00c2", url="https://example/500")])
        self.assertEqual(branches, ["test/auto-1532-00c2", "test/auto-320f-5099"])
        self.assertTrue(all(call[0] == "api" and "--paginate" in call for call in calls))

    def test_cli_main_offline_text_and_json_modes(self):
        def fake_runner(args: list[str]) -> str:
            endpoint = args[2]
            if "issues/comments?" in endpoint:
                return ""
            if "issues?" in endpoint:
                return "\n".join(
                    [
                        json.dumps(make_issue(50, "Device request: Razer Ready", "Razer Ready", "1532:00c1")),
                        json.dumps(make_issue(51, "Device request: Logitech Doc", "Logitech Doc", "046d:c099")),
                        json.dumps(make_issue(52, "Device request: Missing ID", "Unknown Mouse", "")),
                    ]
                )
            if "pulls?" in endpoint:
                return ""
            if "matching-refs/heads/test/auto-" in endpoint:
                return ""
            raise AssertionError(f"Unexpected gh call: {args}")

        reader = device_queue.GitHubReader(repo="hex-dump/perihub", runner=fake_runner)

        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = device_queue.main([], reader=reader, devices=DEVICES, upstream=UPSTREAM)
        self.assertEqual(rc, 0)
        out = buf.getvalue()
        self.assertIn("Device request queue: 3 open requests", out)
        self.assertIn("#50 [P1 auto-add-ready] Razer Ready | 1532:00c1 | none | Dispatch auto-add workflow", out)
        self.assertIn("gh workflow run auto-add.yml --repo hex-dump/perihub -f issue=50 -f usb=1532:00c1", out)
        self.assertIn("#51 [P5 ready-manual] Logitech Doc | 046d:c099", out)
        self.assertIn("#52 [P7 missing-usb] Unknown Mouse | -", out)

        json_buf = io.StringIO()
        with redirect_stdout(json_buf):
            rc = device_queue.main(["--json"], reader=reader, devices=DEVICES, upstream=UPSTREAM)
        self.assertEqual(rc, 0)
        parsed = json.loads(json_buf.getvalue())
        self.assertEqual([entry["issue"] for entry in parsed], [50, 51, 52])
        self.assertEqual(
            parsed[0]["command"],
            "gh workflow run auto-add.yml --repo hex-dump/perihub -f issue=50 -f usb=1532:00c1",
        )
        self.assertIsNone(parsed[1]["command"])
        self.assertIsNone(parsed[2]["command"])


class EvidenceLookupTests(unittest.TestCase):
    def test_matches_332_to_568_via_maintainer_comment_and_ignores_untrusted_refs(self):
        issue_332 = make_issue(
            332,
            "Device request: SINO WEALTH Mouse",
            "SINO WEALTH Mouse",
            "258a:002f",
            user={"login": "reporter332", "type": "User"},
        )
        issue_568 = make_issue(
            568,
            "Test report: Glorious Model O",
            labels=("test report",),
            state="closed",
            extra_body=(
                "PeriHub 0.18.0 on windows x86_64\n"
                "Device: Glorious Model O (mouse), USB ID 258a:0036\n"
                "Connection: USB cable\n"
            ),
        )
        pr_900 = make_issue(900, "PR 900", "PR Mouse", "1532:00c1", pull_request={"url": "https://example/pull/900"})

        comments = [
            make_comment(
                1001,
                332,
                "Check #568 and PR #900 and #999999 and https://github.com/hex-dump/perihub/pull/900",
                login="hex-dump",
                author_association="OWNER",
            ),
            # Random non-author, non-maintainer comment should NOT create an explicit link.
            make_comment(1002, 332, "Maybe #568?", login="bystander", author_association="NONE"),
            # Bot comment should be ignored.
            make_comment(1003, 332, "Same device as #568", login="github-actions[bot]", user_type="Bot"),
        ]

        items = device_queue.build_queue([issue_332, issue_568, pr_900], DEVICES, UPSTREAM, comments=comments)
        self.assertEqual([i.issue for i in items], [332])
        item = items[0]
        # Never transfer compatibility automatically.
        self.assertEqual(item.status, "needs-captures")
        self.assertFalse(item.auto_addable)
        self.assertIsNone(item.command)

        self.assertEqual(len(item.evidence), 1)
        ev = item.evidence[0]
        self.assertEqual(ev.issue, 568)
        self.assertEqual(ev.state, "closed")
        self.assertEqual(ev.evidence_type, "maintainer-reference")
        self.assertEqual(ev.match_kind, "explicit-link")
        self.assertEqual(ev.comment_id, 1001)
        self.assertEqual(ev.url, "https://github.com/hex-dump/perihub/issues/332#issuecomment-1001")
        self.assertEqual(ev.model, "Glorious Model O")
        self.assertEqual(ev.connection, "USB cable")
        self.assertEqual(ev.version, "0.18.0")
        self.assertTrue(ev.ambiguous)

        text = device_queue.format_queue(items)
        self.assertIn("#568 (closed) [maintainer-reference via explicit-link]", text)
        self.assertIn("https://github.com/hex-dump/perihub/issues/332#issuecomment-1001", text)
        self.assertNotIn("#900", text)
        self.assertNotIn("#999999", text)

    def test_matches_491_to_503_plain_report_without_machine_block(self):
        raw_log = "RAW_DESCRIPTOR_BYTES_DO_NOT_LEAK_491"
        issue_491 = make_issue(491, "Device request: Pulsar X2", "Pulsar X2", "25a7:fa7c")
        issue_503 = make_issue(
            503,
            "Test report: Pulsar X2",
            labels=("test report",),
            state="closed",
            extra_body=(
                "PeriHub 0.17.4 on linux x86_64\n"
                "Device: Pulsar X2 (mouse), USB ID 25a7:fa7c\n"
                "Connection: 2.4 GHz wireless dongle\n"
                f"Transcript (every request and answer):\n{raw_log}\n"
            ),
        )

        items = device_queue.build_queue([issue_491, issue_503], DEVICES, UPSTREAM)
        self.assertEqual(len(items), 1)
        item = items[0]
        self.assertEqual([e.issue for e in item.evidence], [503])
        ev = item.evidence[0]
        self.assertEqual(ev.evidence_type, "plain-test-report")
        self.assertEqual(ev.match_kind, "usb-id")
        self.assertEqual(ev.state, "closed")
        self.assertEqual(ev.model, "Pulsar X2")
        self.assertEqual(ev.connection, "2.4 GHz wireless dongle")
        self.assertEqual(ev.version, "0.17.4")
        self.assertEqual(ev.url, "https://github.com/hex-dump/perihub/issues/503")

        text = device_queue.format_queue(items)
        self.assertNotIn(raw_log, text)
        self.assertIn("conn: 2.4 GHz wireless dongle", text)
        self.assertIn("ver: 0.17.4", text)

    def test_matches_412_to_430_structured_report_prefers_machine_block(self):
        issue_412 = make_issue(412, "Device request: Razer Viper V3", "Razer Viper V3", "1532:00c1")
        issue_430 = make_issue(
            430,
            "Test report: Wrong Title Name",
            labels=("test report",),
            state="closed",
            extra_body="Discussion only",
        )
        block = (
            '<!-- perihub:report {"v":1,"form":"test","usb":"1532:00c1","name":"Razer Viper V3",'
            '"version":"0.18.1 (test build test/auto-1532-00c1@abc1234)","connection":"USB cable",'
            '"answers":{"name":"yes"},"checks":{}} -->'
        )
        comments = [
            make_comment(
                2002,
                430,
                "PeriHub 0.17.0 on windows x86_64\n"
                "Device: Conflicting Name (mouse), USB ID 9999:8888\n"
                "Connection: Bluetooth\n"
                + block,
                login="tester430",
            )
        ]

        items = device_queue.build_queue([issue_412, issue_430], DEVICES, UPSTREAM, comments=comments)
        self.assertEqual(len(items), 1)
        item = items[0]
        # Auto-add behavior is preserved unchanged.
        self.assertEqual(item.status, "auto-add-ready")
        self.assertTrue(item.auto_addable)
        self.assertEqual(
            item.command,
            "gh workflow run auto-add.yml --repo hex-dump/perihub -f issue=412 -f usb=1532:00c1",
        )

        self.assertEqual(len(item.evidence), 1)
        ev = item.evidence[0]
        self.assertEqual(ev.issue, 430)
        self.assertEqual(ev.comment_id, 2002)
        self.assertEqual(ev.evidence_type, "structured-test-report")
        self.assertEqual(ev.match_kind, "usb-id")
        self.assertEqual(ev.url, "https://github.com/hex-dump/perihub/issues/430#issuecomment-2002")
        # Machine block values win over conflicting text lines.
        self.assertEqual(ev.usb, "1532:00c1")
        self.assertEqual(ev.model, "Razer Viper V3")
        self.assertEqual(ev.connection, "USB cable")
        self.assertEqual(ev.version, "0.18.1 (test build test/auto-1532-00c1@abc1234)")
        self.assertFalse(ev.ambiguous)

    def test_flags_361_and_495_shared_ambiguous_usb_id(self):
        issue_361 = make_issue(361, "Device request: Royal Kludge RK61", "Royal Kludge RK61", "258a:0049")
        issue_495 = make_issue(495, "Device request: Ajazz AK820", "Ajazz AK820", "258a:0049")

        items = device_queue.build_queue([issue_361, issue_495], DEVICES, UPSTREAM)
        by_num = {item.issue: item for item in items}

        self.assertTrue(by_num[361].ambiguous_usb)
        self.assertIn("#495", by_num[361].ambiguity_note or "")
        self.assertEqual([e.issue for e in by_num[361].evidence], [495])
        self.assertTrue(by_num[361].evidence[0].ambiguous)

        self.assertTrue(by_num[495].ambiguous_usb)
        self.assertIn("#361", by_num[495].ambiguity_note or "")
        self.assertEqual([e.issue for e in by_num[495].evidence], [361])
        self.assertTrue(by_num[495].evidence[0].ambiguous)

        text = device_queue.format_queue(items)
        self.assertIn("Ambiguous USB ID:", text)
        self.assertIn("shared USB ID with different model", text)

    def test_does_not_confuse_protocol_from_with_connection(self):
        issue_req = make_issue(601, "Device request: Proto Mouse", "Proto Mouse", "1532:00c2")
        issue_rep = make_issue(
            602,
            "Test report: Proto Mouse",
            labels=("test report",),
            state="closed",
            extra_body=(
                "PeriHub 0.18.0 on linux x86_64\n"
                "Device: Proto Mouse (mouse), USB ID 1532:00c2\n"
                "USB ID: 1532:00c2 (protocol from wired USB model)\n"
                "Connection: protocol from Razer Viper\n"
                "Uses protocol from Bluetooth dongle\n"
            ),
        )

        items = device_queue.build_queue([issue_req, issue_rep], DEVICES, UPSTREAM)
        self.assertEqual(len(items[0].evidence), 1)
        self.assertIsNone(items[0].evidence[0].connection)

    def test_ignores_code_block_refs_and_json_exposes_evidence(self):
        issue_a = make_issue(
            701,
            "Device request: Author Linked",
            "Author Linked",
            "dead:beef",
            user={"login": "alice", "type": "User"},
        )
        issue_b = make_issue(702, "Related Bug", labels=("bug",), state="closed", extra_body="Details")
        issue_c = make_issue(703, "Code Ref Target", labels=("bug",), state="closed", extra_body="Details")
        comments = [
            make_comment(
                3001,
                701,
                "See #702\n```\n#703\n```\n`#703`",
                login="alice",
                author_association="AUTHOR",
            )
        ]

        def fake_runner(args: list[str]) -> str:
            endpoint = args[2]
            if "issues/comments?" in endpoint:
                return "\n".join(json.dumps(c) for c in comments)
            if "issues?" in endpoint:
                return "\n".join(json.dumps(i) for i in (issue_a, issue_b, issue_c))
            return ""

        reader = device_queue.GitHubReader(repo="hex-dump/perihub", runner=fake_runner)
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = device_queue.main(["--json"], reader=reader, devices=DEVICES, upstream=UPSTREAM)
        self.assertEqual(rc, 0)
        parsed = json.loads(buf.getvalue())
        self.assertEqual(len(parsed), 1)
        ev_list = parsed[0]["evidence"]
        self.assertEqual([e["issue"] for e in ev_list], [702])
        self.assertEqual(ev_list[0]["evidence_type"], "author-reference")
        self.assertEqual(ev_list[0]["url"], "https://github.com/hex-dump/perihub/issues/701#issuecomment-3001")


if __name__ == "__main__":
    unittest.main()
