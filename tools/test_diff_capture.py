#!/usr/bin/env python3
"""Tests of tools/diff_capture.py: python3 -I -m unittest discover -s tools -p 'test_*.py'"""

import io
import json
import sys
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import diff_capture  # noqa: E402

SAMPLE_ISSUE = """### Device model
Example Mouse

### What PeriHub saw
Device: Example Mouse, USB ID 1234:5678

USB recording of the official software (made by PeriHub; key presses, other devices and the serial number left out):
USB recording of 1234:5678 (USBPcap 1.5.4.0, bus 1 address 4)
Interface 1 (HID): ep82; its reports kept
→ goes to the device, ← comes from it; (00×N): N zero bytes; ×N: N times in a row; +s: seconds into the step

Step 1: DPI 800 (at 0.0 s)
   +0.010 → SET_REPORT output id 05 if1: 05010320(00×4)
   +0.015 ← in ep82 if1: 05010320(00×4) ×2

Step 2: DPI 1600 (at 3.0 s)
   +0.020 → SET_REPORT output id 05 if1: 05010640(00×4)
   +0.025 ← in ep82 if1: 05010640(00×4)

Step 3: DPI 3200 (at 6.0 s)
   +0.030 → SET_REPORT output id 05 if1: 05010c80(00×4)
   +0.035 ← in ep82 if1: 05010c80(00×4)

### Operating system
Windows 11
"""


class ParseTests(unittest.TestCase):
    def test_parses_issue_block_steps_zero_runs_and_repeats(self):
        steps = diff_capture.parse_steps(SAMPLE_ISSUE)
        self.assertEqual(len(steps), 3)
        self.assertEqual(steps[0].name, "Step 1: DPI 800")
        tr = steps[0].transfers[0]
        self.assertEqual(tr.direction, "→")
        self.assertEqual(tr.channel, "SET_REPORT output id 05 if1")
        self.assertEqual(tr.data, [0x05, 0x01, 0x03, 0x20, 0x00, 0x00, 0x00, 0x00])
        self.assertEqual(steps[0].transfers[1].repeat, 2)

    def test_handles_redacted_serial_bytes_and_caps_huge_zero_runs(self):
        payload = diff_capture.parse_hex_payload("11ffxx01(00×999999999)")
        self.assertIsNotNone(payload)
        self.assertEqual(payload[:4], [0x11, 0xFF, None, 0x01])
        self.assertEqual(len(payload), 4 + diff_capture.MAX_ZERO_RUN)

    def test_parses_webhid_capture_format(self):
        web = (
            "PeriHub HID recording, 2026-12-25T10:00:00Z\n"
            "\n=== RGB red ===\n"
            "    1.000  SEND  id=4  06 ff 00 00\n"
            "\n=== RGB blue ===\n"
            "    2.000  SEND  id=4  06 00 00 ff\n"
        )
        steps = diff_capture.parse_steps(web)
        self.assertEqual([s.name for s in steps], ["RGB red", "RGB blue"])
        res = diff_capture.analyze(steps)
        self.assertEqual(len(res["groups"]), 1)
        self.assertEqual(res["groups"][0]["changed_offsets"], [2, 4])


class DiffAndChecksumTests(unittest.TestCase):
    def test_dpi_diff_reports_u16_be_and_le(self):
        res = diff_capture.analyze(diff_capture.parse_steps(SAMPLE_ISSUE))
        self.assertEqual(len(res["groups"]), 2)
        out_group = res["groups"][0]
        self.assertEqual(out_group["constant_offsets"], [0, 1, 4, 5, 6, 7])
        self.assertEqual(out_group["changed_offsets"], [2, 3])
        first_diff = out_group["step_diffs"][0]
        self.assertEqual(first_diff["u16_pairs"][0]["u16_be_before"], 800)
        self.assertEqual(first_diff["u16_pairs"][0]["u16_be_after"], 1600)
        text = diff_capture.format_text(res)
        self.assertIn("BE 800 -> 1600", text)
        self.assertIn("Constant offsets: 0..1, 4..7", text)

    def test_detects_sum8_and_xor8_checksums(self):
        sum_lines = []
        xor_lines = []
        for idx, val in enumerate((10, 20, 45), start=1):
            body = [0x01, 0x07, val, 0x02]
            sum_lines.append(f"Step {idx}: sum {val}")
            sum_lines.append(f"  +0.000 → out ep02 if1: " + bytes([*body, sum(body) & 0xFF]).hex())
            x = 0
            for b in body:
                x ^= b
            xor_lines.append(f"Step {idx}: xor {val}")
            xor_lines.append(f"  +0.000 → out ep02 if1: " + bytes([*body, x]).hex())

        sum_res = diff_capture.analyze(diff_capture.parse_steps("\n".join(sum_lines)))
        sum_cands = sum_res["groups"][0]["checksum_candidates"]
        self.assertTrue(any(c["offsets"] == [4] and c["kind"] == "sum8" and c["constant"] == 0 for c in sum_cands))

        xor_res = diff_capture.analyze(diff_capture.parse_steps("\n".join(xor_lines)))
        xor_cands = xor_res["groups"][0]["checksum_candidates"]
        self.assertTrue(any(c["offsets"] == [4] and c["kind"] == "xor8" and c["constant"] == 0 for c in xor_cands))

    def test_detects_evision_style_u16_le_checksum(self):
        lines = []
        for idx, value in enumerate((0x10, 0x80, 0xFA), start=1):
            pkt = [0x04, 0x00, 0x00, 0x06, 0x01, 0x00, value, 0x05]
            cs = sum(pkt[3:]) & 0xFFFF
            pkt[1] = cs & 0xFF
            pkt[2] = (cs >> 8) & 0xFF
            lines.append(f"Step {idx}: value {value}")
            lines.append("  +0.000 → SET_REPORT output id 04 if1: " + bytes(pkt).hex())

        res = diff_capture.analyze(diff_capture.parse_steps("\n".join(lines)))
        cands = res["groups"][0]["checksum_candidates"]
        self.assertTrue(
            any(c["offsets"] == [1, 2] and c["kind"] == "sum16_le" and c["constant"] == 0 for c in cands),
            cands,
        )

    def test_json_output_and_issue_flag_use_arg_list(self):
        buf = io.StringIO()
        fake = mock.Mock(returncode=0, stdout=SAMPLE_ISSUE, stderr="")
        with mock.patch.object(diff_capture.subprocess, "run", return_value=fake) as run_mock:
            with redirect_stdout(buf):
                rc = diff_capture.main(["--issue", "42", "--json"])
        self.assertEqual(rc, 0)
        args_called = run_mock.call_args[0][0]
        self.assertIsInstance(args_called, list)
        self.assertNotIn("shell", run_mock.call_args.kwargs)
        parsed = json.loads(buf.getvalue())
        self.assertEqual(len(parsed["steps"]), 3)
        self.assertEqual(len(parsed["groups"]), 2)


if __name__ == "__main__":
    unittest.main()
