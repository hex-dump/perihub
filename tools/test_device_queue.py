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
    }
    if pull_request is not None:
        issue["pull_request"] = pull_request
    return issue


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
        prs = reader.fetch_open_prs()
        branches = reader.fetch_auto_branches()

        self.assertEqual([i["number"] for i in issues], [40])
        self.assertEqual(prs, [device_queue.OpenPR(number=500, head_ref="test/auto-1532-00c2", url="https://example/500")])
        self.assertEqual(branches, ["test/auto-1532-00c2", "test/auto-320f-5099"])
        self.assertTrue(all(call[0] == "api" and "--paginate" in call for call in calls))

    def test_cli_main_offline_text_and_json_modes(self):
        def fake_runner(args: list[str]) -> str:
            endpoint = args[2]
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


if __name__ == "__main__":
    unittest.main()
