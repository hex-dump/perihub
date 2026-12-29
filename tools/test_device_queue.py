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


class IncludeTestsAndRetailModelTests(unittest.TestCase):
    def test_include_tests_opt_in_indexes_open_test_reports_without_auto_add_or_raw_logs(self):
        raw_log = "RAW_TEST_TRANSCRIPT_SECRET_888"
        open_req = make_issue(801, "Device request: Razer Ready", "Razer Ready", "1532:00c1")
        open_test_block = (
            '<!-- perihub:report {"v":1,"form":"test","usb":"1532:00c2","brand":"Razer",'
            '"name":"Viper V3 Pro (Wireless)","version":"0.18.1","connection":"2.4 GHz dongle",'
            '"answers":{"name":"yes"},"checks":{}} -->'
        )
        open_test = make_issue(
            802,
            "Test report: Razer Viper V3 Pro (Wireless)",
            labels=("test report",),
            extra_body=(
                "PeriHub 0.18.1 on windows x86_64\n"
                "Device: Viper V3 Pro (Wireless) (mouse), USB ID 1532:00c2\n"
                f"Transcript (every request and answer):\n{raw_log}\n"
                + open_test_block
            ),
        )
        closed_test = make_issue(
            803,
            "Test report: Razer Viper V3 Pro 1532:00c0",
            labels=("test report",),
            state="closed",
            extra_body=(
                "PeriHub 0.18.0 on linux x86_64\n"
                "Device: Razer Viper V3 Pro 1532:00c0 (mouse), USB ID 1532:00c0\n"
                "Connection: USB cable\n"
            ),
        )

        # Default (include_tests=False): only open device requests are queued.
        default_items = device_queue.build_queue([open_req, open_test, closed_test], DEVICES, UPSTREAM)
        self.assertEqual([i.issue for i in default_items], [801])

        # Opt-in (include_tests=True): open test reports are included, closed are not.
        all_items = device_queue.build_queue(
            [open_req, open_test, closed_test], DEVICES, UPSTREAM, include_tests=True
        )
        self.assertEqual([i.issue for i in all_items], [801, 802])

        test_item = all_items[1]
        self.assertEqual(test_item.status, "test-report")
        self.assertEqual(test_item.priority, device_queue.PRIORITY_TEST_REPORT)
        # Never auto-add test-only rows even when USB ID is in UPSTREAM["openrazer"].
        self.assertFalse(test_item.auto_addable)
        self.assertIsNone(test_item.command)

        # Open test report links to closed report for the same exact retail model across transport/USB.
        self.assertEqual(len(test_item.evidence), 1)
        ev = test_item.evidence[0]
        self.assertEqual(ev.issue, 803)
        self.assertEqual(ev.state, "closed")
        self.assertEqual(ev.match_kind, "retail-model")
        self.assertEqual(ev.usb, "1532:00c0")
        self.assertTrue(ev.ambiguous)
        self.assertIn("different USB ID", ev.ambiguity_reason or "")

        text = device_queue.format_queue(all_items)
        self.assertIn("1 open requests, 1 open test reports", text)
        self.assertIn("#802 [P11 test-report]", text)
        self.assertIn("via retail-model", text)
        self.assertIn("usb: 1532:00c0", text)
        self.assertNotIn(raw_log, text)
        self.assertNotIn("-f issue=802", text)

    def test_cli_include_tests_flag_works_in_text_and_json(self):
        open_req = make_issue(810, "Device request: Razer A", "Razer A", "1532:00c1")
        open_test = make_issue(
            811,
            "Test report: Logitech G502 HERO",
            labels=("test report",),
            extra_body="PeriHub 0.18.0 on linux x86_64\nDevice: Logitech G502 HERO (mouse), USB ID 046d:c08b\n",
        )

        def fake_runner(args: list[str]) -> str:
            endpoint = args[2]
            if "issues/comments?" in endpoint:
                return ""
            if "issues?" in endpoint:
                return "\n".join(json.dumps(i) for i in (open_req, open_test))
            return ""

        reader = device_queue.GitHubReader(repo="hex-dump/perihub", runner=fake_runner)

        buf_default = io.StringIO()
        with redirect_stdout(buf_default):
            rc = device_queue.main(["--json"], reader=reader, devices=DEVICES, upstream=UPSTREAM)
        self.assertEqual(rc, 0)
        self.assertEqual([e["issue"] for e in json.loads(buf_default.getvalue())], [810])

        buf_tests = io.StringIO()
        with redirect_stdout(buf_tests):
            rc = device_queue.main(["--include-tests", "--json"], reader=reader, devices=DEVICES, upstream=UPSTREAM)
        self.assertEqual(rc, 0)
        parsed = json.loads(buf_tests.getvalue())
        self.assertEqual([e["issue"] for e in parsed], [810, 811])
        self.assertEqual(parsed[1]["status"], "test-report")
        self.assertFalse(parsed[1]["auto_addable"])
        self.assertIsNone(parsed[1]["command"])

    def test_exact_retail_model_matches_across_transport_aliases_missing_usb_and_comments(self):
        # Missing USB on the request, exact retail model with transport qualifier.
        req_missing_usb = make_issue(
            820,
            "Device request: Razer Viper V3 Pro (Wireless)",
            "Razer Viper V3 Pro (Wireless)",
            "",
        )
        # Closed issue with USB embedded in model alias.
        closed_alias_issue = make_issue(
            821,
            "Test report: Razer Viper V3 Pro 1532:00c1",
            labels=("test report",),
            state="closed",
            extra_body=(
                "PeriHub 0.18.0 on windows x86_64\n"
                "Device: Razer Viper V3 Pro 1532:00c1 (mouse), USB ID 1532:00c1\n"
                "Connection: 2.4 GHz wireless dongle\n"
            ),
        )
        # Open discussion issue with a comment pasting a wired report (different USB ID).
        other_issue = make_issue(822, "General thread", labels=("bug",), state="open", extra_body="Thread")
        comments = [
            make_comment(
                8221,
                822,
                "PeriHub 0.18.1 on linux x86_64\n"
                "Device: Viper V3 Pro (Wired) (mouse), USB ID 1532:00c0\n"
                "Connection: USB cable\n",
                login="reporter",
            )
        ]
        # Distinct model must NOT match.
        other_model = make_issue(
            823,
            "Test report: Razer Viper V3 HyperSpeed",
            labels=("test report",),
            state="closed",
            extra_body=(
                "PeriHub 0.18.0 on linux x86_64\n"
                "Device: Razer Viper V3 HyperSpeed (mouse), USB ID 1532:00b8\n"
            ),
        )

        items = device_queue.build_queue(
            [req_missing_usb, closed_alias_issue, other_issue, other_model],
            DEVICES,
            UPSTREAM,
            comments=comments,
        )
        self.assertEqual([i.issue for i in items], [820])
        ev_by_issue = {e.issue: e for e in items[0].evidence}
        self.assertEqual(set(ev_by_issue.keys()), {821, 822})
        self.assertEqual(ev_by_issue[821].match_kind, "retail-model")
        self.assertEqual(ev_by_issue[821].usb, "1532:00c1")
        self.assertEqual(ev_by_issue[822].match_kind, "retail-model")
        self.assertEqual(ev_by_issue[822].comment_id, 8221)
        self.assertEqual(ev_by_issue[822].usb, "1532:00c0")
        self.assertNotIn(823, ev_by_issue)

    def test_same_usb_and_alias_model_not_duplicated_and_not_falsely_distinct(self):
        req = make_issue(830, "Device request: Razer Viper V3 Pro (Wireless)", "Razer Viper V3 Pro (Wireless)", "1532:00c1")
        rep = make_issue(
            831,
            "Test report: Razer Viper V3 Pro 1532:00c1",
            labels=("test report",),
            state="closed",
            extra_body=(
                "PeriHub 0.18.0 on windows x86_64\n"
                "Device: Razer Viper V3 Pro 1532:00c1 (mouse), USB ID 1532:00c1\n"
            ),
        )
        items = device_queue.build_queue([req, rep], DEVICES, UPSTREAM)
        self.assertEqual(len(items), 1)
        self.assertEqual(len(items[0].evidence), 1)
        ev = items[0].evidence[0]
        self.assertEqual(ev.match_kind, "usb-id")
        self.assertFalse(ev.ambiguous)
        self.assertFalse(items[0].ambiguous_usb)

    def test_preserves_ambiguity_guard_on_generic_oem_and_receiver_ids(self):
        devices_with_receiver = DEVICES + [
            {"brand": "Logitech", "name": "LIGHTSPEED Receiver", "level": "supported", "kind": "receiver", "usb_ids": ["046d:c539"]},
        ]
        # Generic OEM names must NOT match each other by retail-model when USB differs.
        oem_a = make_issue(840, "Device request: SINO WEALTH Mouse", "SINO WEALTH Mouse", "258a:002f")
        oem_b = make_issue(
            841,
            "Test report: SINO WEALTH Mouse",
            labels=("test report",),
            state="closed",
            extra_body="PeriHub 0.18.0 on windows x86_64\nDevice: SINO WEALTH Mouse (mouse), USB ID 258a:0036\n",
        )
        # Specific retail model on generic OEM vendor IDs still marks retail-model match as ambiguous OEM.
        pulsar_req = make_issue(842, "Device request: Pulsar X2 (Wireless)", "Pulsar X2 (Wireless)", "25a7:fa7c")
        pulsar_wired = make_issue(
            843,
            "Test report: Pulsar X2 (Wired)",
            labels=("test report",),
            state="closed",
            extra_body="PeriHub 0.18.0 on linux x86_64\nDevice: Pulsar X2 (Wired) (mouse), USB ID 25a7:fa7d\n",
        )
        # Receiver IDs must always preserve ambiguity guard and never link via retail-model.
        rx_req = make_issue(844, "Device request: Logitech LIGHTSPEED Receiver", "Logitech LIGHTSPEED Receiver", "046d:c539")
        rx_rep = make_issue(
            845,
            "Test report: LIGHTSPEED Receiver",
            labels=("test report",),
            state="closed",
            extra_body="PeriHub 0.18.0 on windows x86_64\nReceiver: LIGHTSPEED receiver, USB ID 046d:c539\n",
        )

        items = device_queue.build_queue(
            [oem_a, oem_b, pulsar_req, pulsar_wired, rx_req, rx_rep],
            devices_with_receiver,
            UPSTREAM,
        )
        by_num = {i.issue: i for i in items}

        self.assertEqual(by_num[840].evidence, ())
        self.assertEqual([e.issue for e in by_num[842].evidence], [843])
        self.assertEqual(by_num[842].evidence[0].match_kind, "retail-model")
        self.assertTrue(by_num[842].evidence[0].ambiguous)
        self.assertIn("generic OEM USB ID", by_num[842].evidence[0].ambiguity_reason or "")

        self.assertTrue(by_num[844].ambiguous_usb)
        self.assertIn("Receiver USB ID 046d:c539", by_num[844].ambiguity_note or "")
        self.assertEqual([e.issue for e in by_num[844].evidence], [845])
        self.assertTrue(by_num[844].evidence[0].ambiguous)
        self.assertEqual(by_num[844].evidence[0].ambiguity_reason, "shared receiver USB ID")

        # Direct canonical_retail_model sanity checks.
        self.assertEqual(
            device_queue.canonical_retail_model("Razer Viper V3 Pro (Wireless)"),
            device_queue.canonical_retail_model("Razer Viper V3 Pro 1532:00c1"),
        )
        self.assertIsNone(device_queue.canonical_retail_model("SINO WEALTH Mouse"))
        self.assertIsNone(device_queue.canonical_retail_model("EVision RGB Keyboard"))
        self.assertIsNone(
            device_queue.canonical_retail_model("Logitech LIGHTSPEED Receiver", usb="046d:c539", devices=devices_with_receiver)
        )

    def test_extract_report_model_fixes_393_253_490_and_prefers_explicit_device_model(self):
        # #393: Device line starts with "USB ID ...", must never become the model; prefer explicit ### Device model.
        issue_393_explicit = make_issue(
            393,
            "Test report: Fallback Title",
            model="Logitech G Pro Keyboard",
            labels=("test report",),
            extra_body=(
                "PeriHub 0.18.1 on windows x86_64\n"
                "Device: USB ID 046d:c339, on its USB cable\n"
            ),
        )
        # Without explicit ### Device model, skip "USB ID ..." line and fall back to cleaned title.
        issue_393_fallback = make_issue(
            394,
            "Logitech G Pro Keyboard test report",
            labels=("test report",),
            extra_body=(
                "PeriHub 0.18.1 on windows x86_64\n"
                "Device:  USB ID 046d:c339, on its USB cable\n"
            ),
        )
        # #253: trailing "test report" stripped from title fallback.
        issue_253 = make_issue(
            253,
            "Logitech G515 LS TKL test report",
            labels=("test report",),
            extra_body=(
                "PeriHub 0.18.1 on linux x86_64\n"
                "Device: USB ID 046d:c354, on its USB cable\n"
            ),
        )
        # #490: strip '(reports itself as "...")' from Device line and block name.
        issue_490 = make_issue(
            490,
            'Test report: G502 X PLUS (reports itself as "G502 X PLUS")',
            labels=("test report",),
            extra_body=(
                "PeriHub 0.18.1 on windows x86_64\n"
                'Device: G502 X PLUS (reports itself as "G502 X PLUS Gaming Mouse") (mouse), USB ID 046d:c095\n'
            ),
        )
        # Two different unnamed "USB ID ..., on its USB cable" reports must never match via retail-model.
        unnamed_a = make_issue(
            395,
            "USB ID 046d:c33a, on its USB cable",
            labels=("test report",),
            extra_body="PeriHub 0.18.1 on linux x86_64\nDevice: USB ID 046d:c33a, on its USB cable\n",
        )
        unnamed_b = make_issue(
            396,
            "USB ID 046d:c094, on its USB cable",
            labels=("test report",),
            state="closed",
            extra_body="PeriHub 0.18.1 on linux x86_64\nDevice: USB ID 046d:c094, on its USB cable\n",
        )

        items = device_queue.build_queue(
            [issue_393_explicit, issue_393_fallback, issue_253, issue_490, unnamed_a, unnamed_b],
            DEVICES,
            UPSTREAM,
            include_tests=True,
        )
        by_num = {i.issue: i for i in items}

        self.assertEqual(by_num[393].model, "Logitech G Pro Keyboard")
        self.assertEqual(by_num[394].model, "Logitech G Pro Keyboard")
        self.assertEqual(by_num[253].model, "Logitech G515 LS TKL")
        self.assertEqual(by_num[490].model, "G502 X PLUS")
        self.assertEqual(by_num[395].model, "(unknown model)")
        self.assertEqual(by_num[395].evidence, ())
        self.assertIsNone(device_queue.canonical_retail_model("USB ID 046d:c339, on its USB cable", usb="046d:c339"))
        self.assertEqual(
            device_queue.canonical_retail_model("Logitech G515 LS TKL test report"),
            device_queue.canonical_retail_model("Logitech G515 LS TKL"),
        )
        self.assertEqual(
            device_queue.canonical_retail_model('G502 X PLUS (reports itself as "...")', usb="046d:c095"),
            device_queue.canonical_retail_model("Logitech G502 X PLUS"),
        )

    def test_canonical_retail_model_preserves_plus_variant_and_numeric_suffixes_2_and_4(self):
        # Preserve + variant (e.g. A7 V2 Ultra+ vs A7 V2 Ultra).
        ultra_plus = device_queue.canonical_retail_model("MCHOSE A7 V2 Ultra+ (Wireless)")
        ultra_plus_usb = device_queue.canonical_retail_model("MCHOSE A7 V2 Ultra+ 3554:f58e")
        ultra_plain = device_queue.canonical_retail_model("MCHOSE A7 V2 Ultra (Wireless)")
        self.assertEqual(ultra_plus, "mchose a7 v2 ultra+")
        self.assertEqual(ultra_plus, ultra_plus_usb)
        self.assertEqual(ultra_plain, "mchose a7 v2 ultra")
        self.assertNotEqual(ultra_plus, ultra_plain)
        self.assertNotEqual(
            device_queue.canonical_retail_model("A7 V2 Ultra+"),
            device_queue.canonical_retail_model("A7 V2 Ultra"),
        )

        # Preserve numeric suffixes 2 and 4 while still stripping 2.4 GHz transport qualifiers.
        sl2 = device_queue.canonical_retail_model("Logitech PRO X SUPERLIGHT 2 (Wireless)")
        sl1 = device_queue.canonical_retail_model("Logitech PRO X SUPERLIGHT (Wireless)")
        self.assertEqual(sl2, "logitech pro x superlight 2")
        self.assertEqual(sl1, "logitech pro x superlight")
        self.assertNotEqual(sl2, sl1)

        mo2 = device_queue.canonical_retail_model("Glorious Model O 2 (2.4 GHz wireless dongle)")
        mo1 = device_queue.canonical_retail_model("Glorious Model O (2.4 GHz wireless dongle)")
        self.assertEqual(mo2, "glorious model o 2")
        self.assertEqual(mo1, "glorious model o")
        self.assertNotEqual(mo2, mo1)

        v4 = device_queue.canonical_retail_model("Razer Basilisk V3 Pro 4 (2.4)")
        v_plain = device_queue.canonical_retail_model("Razer Basilisk V3 Pro (2.4)")
        self.assertEqual(v4, "razer basilisk v3 pro 4")
        self.assertEqual(v_plain, "razer basilisk v3 pro")
        self.assertNotEqual(v4, v_plain)

    def test_prevents_accidental_matches_via_shared_ids_and_variants(self):
        devices_with_oem = DEVICES + [
            {"brand": "Royal Kludge", "name": "RK61", "level": "read_only", "kind": "keyboard", "usb_ids": ["258a:0049"]},
        ]
        # Shared OEM USB ID must NOT infer "Royal Kludge" onto an unrelated model sharing 258a:0049.
        self.assertEqual(
            device_queue.canonical_retail_model("AK820 Pro", usb="258a:0049", devices=devices_with_oem),
            "ak820 pro",
        )

        # A7 V2 Ultra+ and A7 V2 Ultra on different USB IDs must NOT match via retail-model.
        req_plus = make_issue(901, "Device request: MCHOSE A7 V2 Ultra+", "MCHOSE A7 V2 Ultra+", "3554:f58e")
        rep_plain = make_issue(
            902,
            "Test report: MCHOSE A7 V2 Ultra",
            labels=("test report",),
            state="closed",
            extra_body="PeriHub 0.18.1 on windows x86_64\nDevice: MCHOSE A7 V2 Ultra (mouse), USB ID 3554:f58f\n",
        )
        # Same shared OEM USB ID with Ultra+ vs Ultra must be flagged distinct & ambiguous.
        rep_shared_id = make_issue(
            903,
            "Test report: MCHOSE A7 V2 Ultra",
            labels=("test report",),
            state="closed",
            extra_body="PeriHub 0.18.1 on windows x86_64\nDevice: MCHOSE A7 V2 Ultra (mouse), USB ID 3554:f58e\n",
        )
        # PRO X SUPERLIGHT 2 vs PRO X SUPERLIGHT must NOT match via retail-model.
        req_sl2 = make_issue(904, "Device request: Logitech PRO X SUPERLIGHT 2", "Logitech PRO X SUPERLIGHT 2", "046d:c094")
        rep_sl1 = make_issue(
            905,
            "Test report: Logitech PRO X SUPERLIGHT",
            labels=("test report",),
            state="closed",
            extra_body="PeriHub 0.18.1 on linux x86_64\nDevice: Logitech PRO X SUPERLIGHT (mouse), USB ID 046d:c093\n",
        )

        items = device_queue.build_queue(
            [req_plus, rep_plain, rep_shared_id, req_sl2, rep_sl1],
            devices_with_oem,
            UPSTREAM,
        )
        by_num = {i.issue: i for i in items}

        self.assertEqual([e.issue for e in by_num[901].evidence], [903])
        self.assertTrue(by_num[901].evidence[0].ambiguous)
        self.assertEqual(by_num[901].evidence[0].ambiguity_reason, "shared USB ID with different model")
        self.assertEqual(by_num[904].evidence, ())

    def test_evidence_orders_explicit_links_and_strong_retail_before_ambiguous_usb_and_receiver(self):
        devices_with_receiver = DEVICES + [
            {"brand": "Logitech", "name": "LIGHTSPEED Receiver", "level": "supported", "kind": "receiver", "usb_ids": ["046d:c539"]},
        ]
        # Target request on a shared OEM USB ID with multiple evidence sources having lower & higher issue numbers.
        target = make_issue(
            950,
            "Device request: Pulsar X2 (Wireless)",
            "Pulsar X2 (Wireless)",
            "25a7:fa7c",
            user={"login": "alice", "type": "User"},
        )
        # Lower issue number (#100): ambiguous shared USB ID with different model.
        ambig_usb = make_issue(
            100,
            "Test report: Unrelated OEM Mouse",
            labels=("test report",),
            state="closed",
            extra_body="PeriHub 0.18.1 on windows x86_64\nDevice: Unrelated OEM Mouse (mouse), USB ID 25a7:fa7c\n",
        )
        # Higher issue number (#960): same exact retail model (structured test report).
        retail_block = (
            '<!-- perihub:report {"v":1,"form":"test","usb":"25a7:fa7d","brand":"Pulsar",'
            '"name":"Pulsar X2 (Wired)","version":"0.18.1","connection":"USB cable",'
            '"answers":{"name":"yes"},"checks":{}} -->'
        )
        retail_rep = make_issue(
            960,
            "Test report: Pulsar X2 (Wired)",
            labels=("test report",),
            state="closed",
            extra_body="PeriHub 0.18.1 on linux x86_64\nDevice: Pulsar X2 (Wired) (mouse), USB ID 25a7:fa7d\n" + retail_block,
        )
        # Highest issue number (#970): explicit maintainer link.
        linked_issue = make_issue(970, "Related thread", labels=("bug",), state="closed", extra_body="Details")
        comments = [
            make_comment(9501, 950, "See #970", login="hex-dump", author_association="OWNER"),
        ]

        items = device_queue.build_queue(
            [target, ambig_usb, retail_rep, linked_issue],
            devices_with_receiver,
            UPSTREAM,
            comments=comments,
        )
        self.assertEqual([e.issue for e in items[0].evidence], [970, 960, 100])
        self.assertEqual([e.match_kind for e in items[0].evidence], ["explicit-link", "retail-model", "usb-id"])

        # Receiver USB match (#110) must also sort AFTER explicit link (#980).
        rx_target = make_issue(951, "Device request: Logitech LIGHTSPEED Receiver", "Logitech LIGHTSPEED Receiver", "046d:c539")
        rx_other = make_issue(
            110,
            "Test report: LIGHTSPEED Receiver",
            labels=("test report",),
            state="closed",
            extra_body="PeriHub 0.18.1 on windows x86_64\nReceiver: LIGHTSPEED receiver, USB ID 046d:c539\n",
        )
        rx_linked = make_issue(980, "Receiver notes", labels=("bug",), state="closed", extra_body="Notes")
        rx_comments = [
            make_comment(9511, 951, "Tracked in #980", login="hex-dump", author_association="OWNER"),
        ]
        rx_items = device_queue.build_queue(
            [rx_target, rx_other, rx_linked],
            devices_with_receiver,
            UPSTREAM,
            comments=rx_comments,
        )
        self.assertEqual([e.issue for e in rx_items[0].evidence], [980, 110])
        self.assertEqual([e.match_kind for e in rx_items[0].evidence], ["explicit-link", "usb-id"])


if __name__ == "__main__":
    unittest.main()
