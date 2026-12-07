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
        self.assertIn("the USB ID given is of another device", section("Being looked at"))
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


if __name__ == "__main__":
    unittest.main()
