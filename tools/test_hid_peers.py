"""Tests of tools/hid_peers.py: python3 -I -m unittest discover -s tools -p 'test_hid_peers.py'"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import hid_peers  # noqa: E402


def _req(
    number: int,
    saw: str | None,
    *,
    state: str = "open",
    labels: list[dict] | None = None,
    extra: dict | None = None,
) -> dict:
    body = None
    if saw is not None:
        body = (
            "### Device model\n\nExample Device\n\n"
            "### USB ID (vendor:product)\n\n1234:5678\n\n"
            f"### What PeriHub saw\n\n```text\n{saw}\n```\n"
        )
    issue: dict = {
        "number": number,
        "state": state,
        "labels": labels if labels is not None else [{"name": "device request"}],
        "body": body,
    }
    if extra:
        issue.update(extra)
    return issue


WRAITH_SAW = (
    "PeriHub 0.18.0 on windows x86_64\n"
    "Device: Example Keyboard\n"
    "USB ID: 2e3c:c365 (USB)\n"
    "HID collections:\n"
    "  interface 0, usage page 0001, usage 0006\n"
    "  interface 2, usage page ff1b, usage 0091\n"
    "Report descriptors (lengths in bytes, with the id byte):\n"
    "  interface 0, 66 bytes: usage page 0001, usage 0006: no id (in 8, out 1)\n"
    "  interface 2, 40 bytes: usage page ff1b, usage 0091: id 01 (in 64, out 64)"
)

FEATURE_ONLY_SAW = (
    "PeriHub 0.18.0 on windows x86_64\n"
    "Report descriptors (lengths in bytes, with the id byte):\n"
    "  interface 1, 25 bytes: usage page ff00, usage 0001: id 0a (feature 42)"
)

INPUT_ONLY_SAW = (
    "PeriHub 0.18.0 on windows x86_64\n"
    "Report descriptors (lengths in bytes, with the id byte):\n"
    "  interface 2, 40 bytes: usage page ff00, usage 0001: id 01 (in 64)"
)


class HidPeersTest(unittest.TestCase):
    def test_exact_match_across_open_and_closed_sorted_no_self(self):
        issues = [
            _req(30, WRAITH_SAW, state="open"),
            _req(10, WRAITH_SAW, state="closed"),
            _req(20, WRAITH_SAW, state="open"),
        ]
        self.assertEqual(
            hid_peers.peers(issues),
            {
                10: [20, 30],
                20: [10, 30],
                30: [10, 20],
            },
        )

    def test_ignores_standard_non_vendor_descriptors(self):
        saw_mouse = (
            "Report descriptors (lengths in bytes, with the id byte):\n"
            "  interface 0, 66 bytes: usage page 0001, usage 0002: no id (in 8)\n"
            "  interface 2, 40 bytes: usage page ff1b, usage 0091: id 01 (in 64, out 64)"
        )
        saw_kbd = (
            "Report descriptors (lengths in bytes, with the id byte):\n"
            "  interface 0, 66 bytes: usage page 0001, usage 0006: no id (in 8, out 1)\n"
            "  interface 1, 30 bytes: usage page 000c, usage 0001: id 02 (in 3)\n"
            "  interface 2, 40 bytes: usage page ff1b, usage 0091: id 01 (in 64, out 64)"
        )
        self.assertEqual(hid_peers.peers([_req(1, saw_mouse), _req(2, saw_kbd)]), {1: [2], 2: [1]})

    def test_feature_report_alone_is_eligible(self):
        self.assertEqual(
            hid_peers.peers([_req(5, FEATURE_ONLY_SAW), _req(9, FEATURE_ONLY_SAW, state="closed")]),
            {5: [9], 9: [5]},
        )

    def test_no_grouping_input_only_vendor_descriptors(self):
        self.assertEqual(hid_peers.peers([_req(1, INPUT_ONLY_SAW), _req(2, INPUT_ONLY_SAW)]), {})

    def test_no_partial_match_extra_vendor_collection(self):
        one = (
            "Report descriptors (lengths in bytes, with the id byte):\n"
            "  interface 1, 25 bytes: usage page ff00, usage 0001: id 05 (feature 8)"
        )
        two = (
            "Report descriptors (lengths in bytes, with the id byte):\n"
            "  interface 1, 25 bytes: usage page ff00, usage 0001: id 05 (feature 8)\n"
            "  interface 2, 25 bytes: usage page ff01, usage 0002: id 01 (in 16)"
        )
        self.assertEqual(hid_peers.peers([_req(1, one), _req(2, two)]), {})

    def test_no_partial_match_extra_report_in_same_collection(self):
        one = (
            "Report descriptors (lengths in bytes, with the id byte):\n"
            "  interface 1, 25 bytes: usage page ff00, usage 0001: id 05 (feature 8)"
        )
        two = (
            "Report descriptors (lengths in bytes, with the id byte):\n"
            "  interface 1, 25 bytes: usage page ff00, usage 0001: id 05 (feature 8), id 08 (feature 520)"
        )
        self.assertEqual(hid_peers.peers([_req(1, one), _req(2, two)]), {})

    def test_order_independent_for_collections_and_reports(self):
        a = (
            "Report descriptors (lengths in bytes, with the id byte):\n"
            "  interface 1, 25 bytes: usage page ff00, usage 0001: id 05 (feature 8), id 08 (feature 520)\n"
            "  interface 2, 20 bytes: usage page ff01, usage 0002: id 01 (in 16)"
        )
        b = (
            "Report descriptors (lengths in bytes, with the id byte):\n"
            "  interface 2, 20 bytes: usage page ff01, usage 0002: id 01 (in 16)\n"
            "  interface 1, 25 bytes: usage page ff00, usage 0001: id 08 (feature 520)\n"
            "  interface 1, 26 bytes: usage page ff00, usage 0001: id 05 (feature 8)"
        )
        self.assertEqual(hid_peers.peers([_req(11, a), _req(22, b)]), {11: [22], 22: [11]})

    def test_differs_by_interface_page_usage_report_id_type_or_length(self):
        base = "  interface 2, 40 bytes: usage page ff1b, usage 0091: id 01 (in 64, out 64)"
        variants = [
            "  interface 3, 40 bytes: usage page ff1b, usage 0091: id 01 (in 64, out 64)",
            "  no interface number, 40 bytes: usage page ff1b, usage 0091: id 01 (in 64, out 64)",
            "  interface 2, 40 bytes: usage page ff1c, usage 0091: id 01 (in 64, out 64)",
            "  interface 2, 40 bytes: usage page ff1b, usage 0092: id 01 (in 64, out 64)",
            "  interface 2, 40 bytes: usage page ff1b, usage 0091: no id (in 64, out 64)",
            "  interface 2, 40 bytes: usage page ff1b, usage 0091: id 02 (in 64, out 64)",
            "  interface 2, 40 bytes: usage page ff1b, usage 0091: id 01 (in 64, feature 64)",
            "  interface 2, 40 bytes: usage page ff1b, usage 0091: id 01 (in 64, out 32)",
        ]
        issues = [_req(1, base)] + [_req(i + 2, v) for i, v in enumerate(variants)]
        self.assertEqual(hid_peers.peers(issues), {})

    def test_skips_prs_missing_bodies_test_reports_and_empty_descriptors(self):
        test_report_issue = {
            "number": 4,
            "state": "open",
            "labels": [{"name": "test report"}],
            "body": f"### What PeriHub saw\n\n{WRAITH_SAW}",
        }
        other_field_only = {
            "number": 5,
            "state": "open",
            "labels": [{"name": "device request"}],
            "body": (
                "### What PeriHub saw\n\n_No response_\n\n"
                f"### Anything else it can do, and its official software\n\n{WRAITH_SAW}"
            ),
        }
        empty_reports = _req(6, "  interface 2, 40 bytes: usage page ff1b, usage 0091: ")
        collections_only = _req(7, "HID collections:\n  interface 2, usage page ff1b, usage 0091")
        issues = [
            _req(1, WRAITH_SAW),
            _req(2, WRAITH_SAW, extra={"pull_request": {"url": "https://example.invalid/pr/2"}}),
            _req(3, None),
            test_report_issue,
            other_field_only,
            empty_reports,
            collections_only,
            {"number": "not-an-int", "body": _req(99, WRAITH_SAW)["body"]},
            {"body": _req(98, WRAITH_SAW)["body"]},
        ]
        self.assertEqual(hid_peers.peers(issues), {})

    def test_supports_pasted_plain_device_request_and_strips_machine_block(self):
        pasted = {
            "number": 7,
            "state": "open",
            "labels": [],
            "body": WRAITH_SAW + '\n<!-- perihub:report {"v":1,"form":"request","answers":{},"checks":{}} -->',
        }
        form_issue = _req(8, WRAITH_SAW)
        self.assertEqual(hid_peers.peers([pasted, form_issue]), {7: [8], 8: [7]})

    def test_no_interface_number_matches_no_interface_number(self):
        bt = "  no interface number, 40 bytes: usage page ff43, usage 0202: id 11 (in 20, out 20)"
        self.assertEqual(hid_peers.peers([_req(41, bt), _req(42, bt)]), {41: [42], 42: [41]})

    def test_implementation_stays_compact(self):
        lines = (Path(__file__).resolve().parent / "hid_peers.py").read_text(encoding="utf-8").splitlines()
        self.assertLess(len(lines), 100)


if __name__ == "__main__":
    unittest.main()
