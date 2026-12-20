#!/usr/bin/env python3
"""Tests of the unified generated catalog index (cargo xtask index).

Run: python3 -I -m unittest discover -s tools -p "test_*.py"
"""

import json
import re
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEVICES_JSON = ROOT / "site/devices.json"


def normalize(text: str) -> str:
    return " ".join(re.sub(r"[^a-z0-9:]+", " ", text.lower()).split())


def search_models(index: dict, query: str) -> list[dict]:
    """Reference search matcher over catalog-index.json: matches IDs (vvvv:pppp or 4-hex),
    exact/substring model names, full names, and aliases."""
    q = query.strip().lower()
    if not q:
        return []
    q_norm = normalize(q)
    hex4 = bool(re.fullmatch(r"[0-9a-f]{4}", q))
    hex_pair = bool(re.fullmatch(r"[0-9a-f]{4}:[0-9a-f]{4}", q))

    matches = []
    for m in index["models"]:
        ids = [i.lower() for i in m["ids"]]
        if hex_pair:
            if q in ids:
                matches.append(m)
            continue
        if hex4:
            if any(i == q or i.endswith(":" + q) for i in ids):
                matches.append(m)
            continue
        haystacks = [m["name"], m["full_name"], *m["aliases"]]
        if any(q in h.lower() or (q_norm and q_norm in normalize(h)) for h in haystacks):
            matches.append(m)
    return matches


class CatalogIndexTest(unittest.TestCase):
    index: dict
    legacy_devices: list[dict]

    @classmethod
    def setUpClass(cls) -> None:
        proc = subprocess.run(
            ["cargo", "xtask", "index", "-"],
            cwd=ROOT,
            stdout=subprocess.PIPE,
            text=True,
            check=True,
        )
        cls.index = json.loads(proc.stdout)
        cls.legacy_devices = json.loads(DEVICES_JSON.read_text())["devices"]

    def test_counts_match_devices_json_and_snapshot(self) -> None:
        self.assertEqual(self.index["schema_version"], 1)
        expected_pages = {d["page"] for d in self.legacy_devices}
        expected_usb_ids = {u.lower() for d in self.legacy_devices for u in d["usb_ids"]}
        expected_brands = {d["brand"] for d in self.legacy_devices}

        counts = self.index["counts"]
        self.assertEqual(counts["models"], len(expected_pages))
        self.assertEqual(counts["records"], len(self.legacy_devices))
        self.assertEqual(counts["usb_ids"], len(expected_usb_ids))
        self.assertEqual(counts["brands"], len(expected_brands))
        self.assertEqual(len(self.index["models"]), counts["models"])

        # Sanity lower bounds so a broken generator cannot pass with an empty catalog.
        self.assertGreaterEqual(counts["models"], 354)
        self.assertGreaterEqual(counts["usb_ids"], 433)

    def test_all_models_and_usb_ids_are_searchable(self) -> None:
        page_by_model: dict[tuple[str, str], str] = {}
        pages_by_usb: dict[str, set[str]] = {}
        for d in self.legacy_devices:
            page_by_model[(d["brand"], d["name"])] = d["page"]
            for u in d["usb_ids"]:
                pages_by_usb.setdefault(u.lower(), set()).add(d["page"])

        self.assertEqual(len(page_by_model), self.index["counts"]["models"])
        self.assertEqual(len(pages_by_usb), self.index["counts"]["usb_ids"])

        # Every model name and every "brand + name" matches its exact expected page.
        for (brand, name), expected_page in page_by_model.items():
            by_name = {m["page"] for m in search_models(self.index, name)}
            self.assertIn(expected_page, by_name, f"name query {name!r} missed {expected_page}")

            full_query = f"{brand} {name}"
            by_full = {m["page"] for m in search_models(self.index, full_query)}
            self.assertIn(expected_page, by_full, f"full query {full_query!r} missed {expected_page}")

        # Every USB ID (full vvvv:pppp and last-4-hex) matches its expected page(s).
        for usb, expected_pages in pages_by_usb.items():
            by_full_id = {m["page"] for m in search_models(self.index, usb)}
            self.assertEqual(by_full_id, expected_pages, f"full USB ID {usb} mismatch")

            pid4 = usb.split(":")[1]
            by_pid4 = {m["page"] for m in search_models(self.index, pid4)}
            self.assertTrue(
                expected_pages <= by_pid4,
                f"4-hex PID {pid4} for {usb} missed {expected_pages - by_pid4}",
            )

    def test_negative_queries_return_empty(self) -> None:
        self.assertEqual(search_models(self.index, "ffff:ffff"), [])
        self.assertEqual(search_models(self.index, "nonexistent-mouse-xyz-9999"), [])

    def test_five_reference_models_structure(self) -> None:
        by_id = {m["id"]: m for m in self.index["models"]}

        # 1. Logitech G502 HERO
        g502 = by_id["logitech-g502-hero"]
        self.assertEqual(g502["full_name"], "Logitech G502 HERO")
        self.assertEqual(g502["level"], "supported")
        self.assertEqual(len(g502["variants"]), 1)
        self.assertEqual(g502["variants"][0]["usb_ids"], ["046d:c08b"])
        self.assertEqual(g502["variants"][0]["transports"], ["usb"])
        self.assertTrue(g502["variants"][0]["linux"]["open_by_default"])
        self.assertEqual(
            g502["variants"][0]["confirmed_by"],
            {"maintainer": True, "confirmed_ids": ["046d:c08b"]},
        )
        self.assertEqual(g502["variants"][0]["feature_evidence"]["persistence_after_replug"], "confirmed")

        # 2. Logitech G213 Prodigy
        g213 = by_id["logitech-g213-prodigy"]
        self.assertEqual(g213["level"], "supported")
        self.assertEqual(g213["variants"][0]["linux"], {"kind": "closed", "open_by_default": False})
        self.assertEqual(
            g213["variants"][0]["confirmed_by"],
            {"login": "4lexjm", "issue": 232, "confirmed_ids": ["046d:c336"]},
        )
        self.assertEqual(g213["variants"][0]["feature_evidence"]["read"], "not_applicable")
        self.assertEqual(g213["variants"][0]["feature_evidence"]["write_observed"], "confirmed")

        # 3. Logitech G604 (Bluetooth + LIGHTSPEED receiver)
        g604 = by_id["logitech-g604"]
        self.assertEqual(g604["level"], "by_memory_format")
        self.assertIn("G604 LIGHTSPEED", g604["aliases"])
        self.assertIn("devices/logitech-g604.html", {m["page"] for m in search_models(self.index, "G604 LIGHTSPEED")})
        self.assertEqual(g604["variants"][0]["usb_ids"], [])
        self.assertEqual(g604["variants"][0]["wireless_id"], "4085")
        self.assertEqual(g604["variants"][0]["bluetooth_id"], "046d:b024")
        self.assertEqual(g604["variants"][0]["transports"], ["bluetooth", "lightspeed_receiver"])
        self.assertFalse(g604["variants"][0]["linux"]["open_by_default"])
        self.assertEqual(
            g604["variants"][0]["confirmed_by"],
            {"login": "ilyonfly", "issue": 43, "confirmed_ids": ["046d:b024"]},
        )

        # 4. Razer DeathAdder V3 Pro (Wired): 00b6 supported vs 00c2 experimental
        da_wired = by_id["razer-deathadder-v3-pro-wired"]
        self.assertEqual(da_wired["level"], "supported")
        self.assertEqual(len(da_wired["variants"]), 2)
        self.assertEqual(da_wired["variants"][0]["usb_ids"], ["1532:00b6"])
        self.assertEqual(da_wired["variants"][0]["level"], "supported")
        self.assertEqual(
            da_wired["variants"][0]["confirmed_by"],
            {"login": "radulescubg", "issue": 299, "confirmed_ids": ["1532:00b6"]},
        )
        self.assertEqual(da_wired["variants"][1]["usb_ids"], ["1532:00c2"])
        self.assertEqual(da_wired["variants"][1]["level"], "experimental")
        self.assertNotIn("confirmed_by", da_wired["variants"][1])

        # 5. Razer DeathAdder V3 Pro (Wireless): 00b7 supported vs 00c3 experimental
        da_wireless = by_id["razer-deathadder-v3-pro-wireless"]
        self.assertEqual(da_wireless["level"], "supported")
        self.assertEqual(len(da_wireless["variants"]), 2)
        self.assertEqual(da_wireless["variants"][0]["usb_ids"], ["1532:00b7"])
        self.assertEqual(da_wireless["variants"][0]["level"], "supported")
        self.assertEqual(
            da_wireless["variants"][0]["confirmed_by"],
            {"login": "radulescubg", "issue": 327, "confirmed_ids": ["1532:00b7"]},
        )
        self.assertEqual(da_wireless["variants"][1]["usb_ids"], ["1532:00c3"])
        self.assertEqual(da_wireless["variants"][1]["level"], "experimental")
        self.assertNotIn("confirmed_by", da_wireless["variants"][1])


if __name__ == "__main__":
    unittest.main()
