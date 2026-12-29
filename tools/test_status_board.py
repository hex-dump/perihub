#!/usr/bin/env python3
"""Tests of tools/status_board.py: python3 -I -m unittest discover -s tools -p "test_*.py"
"""

import sys
import unittest
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import status_board  # noqa: E402

NOW = datetime(2026, 11, 20, tzinfo=timezone.utc)
RELEASED = [{"brand": "Razer", "name": "Viper", "level": "experimental", "usb_ids": ["1532:0078"]},
            {"brand": "SteelSeries", "name": "Apex 3 TKL", "level": "supported", "usb_ids": ["1038:1622"]}]
MAIN = RELEASED + [{"brand": "EVision", "name": "RGB Keyboard", "level": "experimental", "usb_ids": ["320f:505b"]}]
BRANCHES = {"test/g213": [{"usb_ids": ["046d:c336"]}]}


def request(number, title, usb, labels=()):
    body = f"### Device model\n\n{title}\n\n### USB ID (vendor:product)\n\n{usb}\n"
    return {"number": number, "title": f"Device request: {title}", "body": body,
            "labels": [{"name": n} for n in ("device request", *labels)]}


class Board(unittest.TestCase):
    def test_each_request_lands_where_it_stands(self):
        issues = [
            request(1, "Razer Viper", "1532:0078"),
            request(2, "Evision RGB Keyboard", "320f:505b", ["ready to add"]),
            request(3, "Logitech G213", "046d:c336", ["ready to add", "waiting for reporter"]),
            request(4, "Some Mouse", "dead:beef", ["needs captures"]),
            request(5, "Logitech MX Master 3S", "1038:1622"),
            request(7, "Logitech PRO X", "046d:0aaa", ["wontfix"]),
            {"number": 6, "title": "Bug", "body": "", "labels": [{"name": "bug"}]},
        ]
        text = status_board.board(issues, RELEASED, MAIN, BRANCHES, NOW, {})
        sections = {s.split("\n", 1)[0]: s for s in text.split("### ")[1:]}
        def section(start):
            return next(v for k, v in sections.items() if start in k)
        self.assertIn("| #1 | Razer Viper | `1532:0078` | experimental |", section("latest release"))
        self.assertIn("#2", section("next release"))
        self.assertIn("`test/g213` · ⏳ waiting for an answer", section("Test build"))
        self.assertIn("#4", section("Needs a recording"))
        # The id of another device (an Apex for an MX Master): not called supported.
        self.assertIn("USB ID matches a catalogue entry, model unconfirmed", section("Being looked at"))
        self.assertNotIn("#6", text)
        self.assertNotIn("#7", text)
        self.assertIn("**5 open requests.**", text)
        self.assertTrue(text.endswith(status_board.MARK))

    def test_a_mouse_behind_its_receiver_and_perihub_s_own_report(self):
        # The id a Logitech mouse has behind its receiver (046d:4087, the G903 HERO's), and a request whose field is
        # empty but whose report has the id: both are found, as the triage finds them.
        g903 = {"brand": "Logitech", "name": "G903 HERO", "level": "by_memory_format", "usb_ids": ["046d:c091"], "wireless_id": "4087"}
        saw = "### What PeriHub saw\n\n```text\nPeriHub 0.9.7 on linux x86_64\nDevice: Razer Viper\nUSB ID: 1532:0078 (USB)\n```\n"
        no_field = dict(request(9, "Razer Viper", "_No response_"))
        no_field["body"] += saw
        issues = [request(8, "Logitech G903", "046d:4087"), no_field]
        text = status_board.board(issues, RELEASED + [g903], MAIN + [g903], BRANCHES, NOW, {})
        self.assertIn("| #8 | Logitech G903 | `046d:4087` | supported or experimental (by memory format) |", text)
        self.assertIn("| #9 | Razer Viper | `1532:0078` | experimental |", text)

    def test_ready_to_add_comes_off_once_the_device_is_written(self):
        # Released (#1) or on main (#2): written, the label goes. On a test branch only (#3), not known anywhere (#4),
        # the id of another device (#5) or without the label (#6): left as it is.
        issues = [
            request(1, "Razer Viper", "1532:0078", ["ready to add"]),
            request(2, "Evision RGB Keyboard", "320f:505b", ["ready to add", "waiting for reporter"]),
            request(3, "Logitech G213", "046d:c336", ["ready to add"]),
            request(4, "Some Mouse", "dead:beef", ["ready to add"]),
            request(5, "Logitech MX Master 3S", "1038:1622", ["ready to add"]),
            request(6, "Razer Viper", "1532:0078"),
        ]
        self.assertEqual(status_board.written(issues, RELEASED, MAIN, BRANCHES, {}), [1, 2])

    def test_direct_in_app_report_and_embedded_block_ids_are_recognized(self):
        # Case #601: report sent directly by PeriHub without ### headings.
        direct = {
            "number": 601,
            "title": "Device request: Corsair Gaming SCIMITAR PRO RGB Mouse",
            "body": (
                "PeriHub 0.19.0 on windows x86_64\n"
                "Device: Corsair Gaming SCIMITAR PRO RGB Mouse\n"
                "USB ID: 1b1c:1b3e (USB)\n"
                "Connection: USB\n"
            ),
            "labels": [{"name": "device request"}, {"name": "ready to add"}],
        }
        block_only = {
            "number": 602,
            "title": "Device request: Corsair Gaming SCIMITAR PRO RGB Mouse",
            "body": (
                "Requested from the app.\n"
                '<!-- perihub:report {"v":1,"form":"request","usb":"1b1c:1b3e","receiver":null,"slot":null,'
                '"kind":"mouse","brand":"Corsair","name":"SCIMITAR PRO RGB","connection":"usb",'
                '"version":"0.19.0","build":null,"os":"Windows","answers":{},"checks":{}} -->\n'
            ),
            "labels": [{"name": "device request"}, {"name": "ready to add"}],
        }
        scimitar = {"brand": "Corsair", "name": "SCIMITAR PRO RGB", "level": "read_only", "usb_ids": ["1b1c:1b3e"]}
        self.assertEqual(status_board.asked_ids(direct), ["1b1c:1b3e"])
        self.assertEqual(status_board.asked_ids(block_only), ["1b1c:1b3e"])
        text = status_board.board([direct], RELEASED + [scimitar], MAIN + [scimitar], BRANCHES, NOW, {})
        self.assertIn("| #601 | Corsair Gaming SCIMITAR PRO RGB Mouse | `1b1c:1b3e` | read-only |", text)
        self.assertEqual(status_board.written([direct, block_only], RELEASED + [scimitar], MAIN + [scimitar], BRANCHES, {}), [601, 602])
        # Also before it is written, the board shows its USB ID instead of "?".
        writing_text = status_board.board([direct], RELEASED, MAIN, BRANCHES, NOW, {})
        self.assertIn("| #601 | Corsair Gaming SCIMITAR PRO RGB Mouse | `1b1c:1b3e` |", writing_text)
        self.assertNotIn("`?`", writing_text)


def comment(login, when, *, kind="User", body="text"):
    return {"user": {"login": login, "type": kind}, "created_at": when, "body": body}


def thread(number, comments, labels=(), state="open", **extra):
    issue = {"number": number, "title": f"Issue {number}", "state": state, "labels": [{"name": n} for n in labels], **extra}
    return issue, comments


class Waiting(unittest.TestCase):
    def test_lists_the_issues_whose_last_person_is_not_the_maintainer_longest_wait_first(self):
        threads = [
            thread(1, [comment("hex-dump", "2026-11-01T00:00:00Z"), comment("alice", "2026-11-10T00:00:00Z")]),
            thread(2, [comment("alice", "2026-11-18T12:00:00Z"), comment("hex-dump", "2026-11-19T00:00:00Z")]),
            # Bots do not count: the last person is still alice, since the 5th (15 days).
            thread(3, [comment("alice", "2026-11-05T00:00:00Z"), comment("github-actions[bot]", "2026-11-19T00:00:00Z", kind="Bot")]),
            # Waiting for the reporter, closed, a pull request, no comments at all: not listed.
            thread(4, [comment("alice", "2026-11-01T00:00:00Z")], labels=["waiting for reporter"]),
            thread(5, [comment("alice", "2026-11-01T00:00:00Z")], state="closed"),
            thread(6, [comment("alice", "2026-11-01T00:00:00Z")], pull_request={}),
            thread(7, []),
            # Only a bot has commented.
            thread(8, [comment("some-app", "2026-11-01T00:00:00Z", kind="Bot")]),
        ]
        rows = status_board.waiting_on_maintainer(threads, NOW)
        self.assertEqual([(r[0], r[3]) for r in rows], [(3, 15), (1, 10)])

    def test_days_and_order(self):
        threads = [
            thread(10, [comment("bob", "2026-11-18T00:00:00Z")]),
            thread(11, [comment("alice", "2026-11-05T00:00:00Z"), comment("github-actions[bot]", "2026-11-19T00:00:00Z", kind="Bot")]),
        ]
        self.assertEqual(
            status_board.waiting_on_maintainer(threads, NOW), [(11, "Issue 11", "alice", 15), (10, "Issue 10", "bob", 2)]
        )

    def test_the_section_is_in_the_board_and_absent_when_nobody_waits(self):
        threads = [thread(10, [comment("bob", "2026-11-18T00:00:00Z")])]
        text = status_board.board([], RELEASED, MAIN, BRANCHES, NOW, {}, [], threads)
        self.assertIn("### ⌛ Waiting on the maintainer (1)", text)
        self.assertIn("| #10 | Issue 10 | @bob | 2 |", text)
        self.assertNotIn("Waiting on the maintainer", status_board.board([], RELEASED, MAIN, BRANCHES, NOW, {}, [], []))
        self.assertNotIn("Needs maintainer", text)
        self.assertNotIn("Third-party replies on waiting threads", text)
        self.assertNotIn("Waiting on tester / reporter", text)

    def test_separates_tester_waits_from_maintainer_waits_and_counts_open_reports(self):
        threads = [
            thread(10, [comment("bob", "2026-11-18T00:00:00Z")], labels=["device request"]),
            thread(12, [comment("hex-dump", "2026-11-10T00:00:00Z")], labels=["test report", "waiting for reporter"]),
            thread(13, [comment("github-actions[bot]", "2026-11-15T00:00:00Z", kind="Bot")], labels=["device request", "waiting for reporter"]),
            thread(14, [comment("alice", "2026-11-01T00:00:00Z")], labels=["test report", "waiting for reporter"], state="closed"),
        ]
        reports = [
            {"number": 12, "title": "Test report: Razer Viper", "labels": [{"name": "test report"}, {"name": "waiting for reporter"}], "body": ""},
            {"number": 15, "title": "Test report: G502", "labels": [{"name": "test report"}], "body": ""},
        ]
        self.assertEqual(
            status_board.waiting_on_maintainer(threads, NOW),
            [(10, "Issue 10", "bob", 2)],
        )
        self.assertEqual(
            status_board.waiting_on_reporter(threads, NOW),
            [(12, "Issue 12", "test report", 10), (13, "Issue 13", "device request", 5)],
        )
        text = status_board.board([request(1, "Razer Viper", "1532:0078")], RELEASED, MAIN, BRANCHES, NOW, {}, reports, threads)
        self.assertIn("**1 open requests.** **2 open test reports** (tracked separately).", text)
        sections = {s.split("\n", 1)[0]: s for s in text.split("### ")[1:]}
        maintainer_sec = next(v for k, v in sections.items() if "Waiting on the maintainer" in k)
        reporter_sec = next(v for k, v in sections.items() if "Waiting on tester / reporter" in k)
        self.assertIn("#10", maintainer_sec)
        self.assertNotIn("#12", maintainer_sec)
        self.assertNotIn("#13", maintainer_sec)
        self.assertIn("| #12 | Issue 12 | test report | 10 |", reporter_sec)
        self.assertIn("| #13 | Issue 13 | device request | 5 |", reporter_sec)
        self.assertNotIn("#10", reporter_sec)
        self.assertNotIn("#14", reporter_sec)

    def test_distinguishes_needs_maintainer_label_queue_from_waiting_on_maintainer(self):
        threads = [
            # Labelled "needs maintainer" with no comments yet: in label queue only.
            thread(20, [], labels=["device request", "needs maintainer"], created_at="2026-11-12T00:00:00Z"),
            # Labelled "needs maintainer" with a human reply: stays in label queue, not duplicated in waiting_on_maintainer.
            thread(21, [comment("alice", "2026-11-16T00:00:00Z")], labels=["test report", "needs maintainer"]),
            # Labelled both "needs maintainer" and "waiting for reporter": in label queue (and reporter wait), not waiting_on_maintainer.
            thread(
                22,
                [comment("hex-dump", "2026-11-10T00:00:00Z"), comment("bob", "2026-11-18T00:00:00Z")],
                labels=["device request", "needs maintainer", "waiting for reporter"],
                user={"login": "alice"},
            ),
            # Not labelled "needs maintainer", latest human reply is non-maintainer: in waiting_on_maintainer only.
            thread(23, [comment("hex-dump", "2026-11-10T00:00:00Z"), comment("carol", "2026-11-17T00:00:00Z")], labels=["device request"]),
            # Closed "needs maintainer" and PR "needs maintainer": excluded.
            thread(24, [], labels=["device request", "needs maintainer"], state="closed", created_at="2026-11-01T00:00:00Z"),
            thread(25, [], labels=["needs maintainer"], pull_request={}, created_at="2026-11-01T00:00:00Z"),
        ]
        self.assertEqual(
            status_board.needs_maintainer_queue(threads, NOW),
            [
                (20, "Issue 20", "device request", 8),
                (21, "Issue 21", "test report", 4),
                (22, "Issue 22", "device request", 2),
            ],
        )
        self.assertEqual(
            status_board.waiting_on_maintainer(threads, NOW),
            [(23, "Issue 23", "carol", 3)],
        )
        self.assertEqual(status_board.third_party_on_waiting(threads, NOW), [])

        text = status_board.board([], RELEASED, MAIN, BRANCHES, NOW, {}, [], threads)
        sections = {s.split("\n", 1)[0]: s for s in text.split("### ")[1:]}
        needs_sec = next(v for k, v in sections.items() if "Needs maintainer" in k)
        waiting_sec = next(v for k, v in sections.items() if "Waiting on the maintainer" in k)
        self.assertIn("| #20 | Issue 20 | device request | 8 |", needs_sec)
        self.assertIn("| #21 | Issue 21 | test report | 4 |", needs_sec)
        self.assertIn("| #22 | Issue 22 | device request | 2 |", needs_sec)
        self.assertNotIn("#23", needs_sec)
        self.assertNotIn("#24", needs_sec)
        self.assertNotIn("#25", needs_sec)
        self.assertIn("| #23 | Issue 23 | @carol | 3 |", waiting_sec)
        self.assertNotIn("#20", waiting_sec)
        self.assertNotIn("#21", waiting_sec)
        self.assertNotIn("#22", waiting_sec)

    def test_surfaces_third_party_human_comments_on_waiting_threads_separately(self):
        threads = [
            # Waiting on reporter "alice", third-party "charlie" commented (followed by a bot reminder): surfaced.
            thread(
                30,
                [
                    comment("hex-dump", "2026-11-10T00:00:00Z"),
                    comment("charlie", "2026-11-15T00:00:00Z"),
                    comment("github-actions[bot]", "2026-11-19T00:00:00Z", kind="Bot"),
                ],
                labels=["device request", "waiting for reporter"],
                user={"login": "alice"},
            ),
            # Maintainer already replied after third-party "charlie": not surfaced.
            thread(
                31,
                [
                    comment("charlie", "2026-11-14T00:00:00Z"),
                    comment("hex-dump", "2026-11-16T00:00:00Z"),
                ],
                labels=["device request", "waiting for reporter"],
                user={"login": "alice"},
            ),
            # Latest human comment is from the reporter themselves: not a third-party comment.
            thread(
                32,
                [comment("hex-dump", "2026-11-10T00:00:00Z"), comment("alice", "2026-11-18T00:00:00Z")],
                labels=["device request", "waiting for reporter"],
                user={"login": "alice"},
            ),
            # Already labelled "needs maintainer": handled in needs_maintainer_queue, not duplicated here.
            thread(
                33,
                [comment("hex-dump", "2026-11-10T00:00:00Z"), comment("dave", "2026-11-17T00:00:00Z")],
                labels=["test report", "waiting for reporter", "needs maintainer"],
                user={"login": "alice"},
            ),
            # Closed thread: excluded.
            thread(
                34,
                [comment("charlie", "2026-11-15T00:00:00Z")],
                labels=["device request", "waiting for reporter"],
                state="closed",
                user={"login": "alice"},
            ),
        ]
        self.assertEqual(
            status_board.third_party_on_waiting(threads, NOW),
            [(30, "Issue 30", "charlie", 5)],
        )
        self.assertEqual(status_board.waiting_on_maintainer(threads, NOW), [])

        text = status_board.board([], RELEASED, MAIN, BRANCHES, NOW, {}, [], threads)
        sections = {s.split("\n", 1)[0]: s for s in text.split("### ")[1:]}
        third_sec = next(v for k, v in sections.items() if "Third-party replies on waiting threads" in k)
        needs_sec = next(v for k, v in sections.items() if "Needs maintainer" in k)
        self.assertIn("| #30 | Issue 30 | @charlie | 5 |", third_sec)
        self.assertNotIn("#31", third_sec)
        self.assertNotIn("#32", third_sec)
        self.assertNotIn("#33", third_sec)
        self.assertNotIn("#34", third_sec)
        self.assertIn("#33", needs_sec)
        self.assertNotIn("Waiting on the maintainer", text)


class SharedUsbIds(unittest.TestCase):
    def test_issues_with_a_shared_usb_id_use_neutral_labels_and_warn(self):
        report = {"number": 20, "title": "Test report: totally different", "labels": [{"name": "test report"}],
                  "body": "### USB ID (vendor:product)\n\n1532:0078\n"}
        issues = [request(1, "Razer Viper", "1532:0078"), request(2, "Another name", "1532:0078"), request(3, "Evision RGB Keyboard", "320f:505b")]
        text = status_board.board(issues, RELEASED, MAIN, BRANCHES, NOW, {}, [report])
        self.assertIn("shared USB ID with #2, #20", text)
        self.assertIn("shared USB ID with #1, #20", text)
        self.assertNotIn("| #3 | Evision RGB Keyboard | `320f:505b` | experimental · shared", text)
        self.assertIn("### 🔗 Shared USB IDs (1)", text)
        self.assertIn("| `1532:0078` | #1, #2, #20 |", text)
        self.assertIn("never means the same physical model", text)
        self.assertIn("check model, revision, and connection", text)
        self.assertNotIn("Same device", text)
        self.assertNotIn("same device", text)
        self.assertNotIn("one device, so one answer is enough", text)

    def test_regression_610_vs_558_shared_258a_010c_never_claims_same_device(self):
        # Regression for #105: #558 (BY Tech Gaming Keyboard) and #610 (ZIFRIEND ZT98) share SinoWealth 258a:010c
        # but are different physical keyboards.
        issue_558 = request(558, "BY Tech Gaming Keyboard", "258a:010c", ["needs captures"])
        report_610 = {
            "number": 610,
            "title": "Test report: ZIFRIEND ZT98",
            "labels": [{"name": "test report"}],
            "body": (
                "PeriHub 0.20.0 on windows x86_64\n"
                "Device: ZIFRIEND ZT98\n"
                "USB ID: 258a:010c (USB)\n"
                "Connection: USB\n"
            ),
        }
        shared = status_board.shared_usb_ids([issue_558, report_610])
        self.assertEqual(shared, {"258a:010c": [558, 610]})

        text = status_board.board([issue_558], RELEASED, MAIN, BRANCHES, NOW, {}, [report_610])
        self.assertIn("| #558 | BY Tech Gaming Keyboard | `258a:010c` | shared USB ID with #610 |", text)
        self.assertIn("### 🔗 Shared USB IDs (1)", text)
        self.assertIn("| `258a:010c` | #558, #610 |", text)
        self.assertIn("never means the same physical model", text)
        self.assertIn("check model, revision, and connection", text)
        self.assertNotIn("Same device", text)
        self.assertNotIn("same device", text)
        self.assertNotIn("one device, so one answer is enough", text)

    def test_issues_behind_one_receiver_are_not_grouped(self):
        receiver = {"brand": "Logitech", "name": "LIGHTSPEED receiver", "kind": "receiver", "level": "read_only", "usb_ids": ["046d:c547"]}
        issues = [request(1, "Logitech G915 X", "046d:c547"), request(2, "Logitech G305 X", "046d:c547")]
        text = status_board.board(issues, RELEASED + [receiver], MAIN + [receiver], BRANCHES, NOW, {})
        self.assertNotIn("Shared USB IDs", text)
        self.assertNotIn("shared USB ID with", text)
        self.assertNotIn("Same device", text)

    def test_no_section_when_every_usb_id_has_one_issue(self):
        text = status_board.board([request(1, "Razer Viper", "1532:0078")], RELEASED, MAIN, BRANCHES, NOW, {})
        self.assertNotIn("Shared USB IDs", text)
        self.assertNotIn("Same device", text)


if __name__ == "__main__":
    unittest.main()
