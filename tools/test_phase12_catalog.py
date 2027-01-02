#!/usr/bin/env python3
"""Focused Phase 12 tests for curated catalog evidence and read-only download labels."""

from __future__ import annotations

import importlib.util
import json
import sys
import tempfile
import types
import unittest
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SITE_DIR = ROOT / "site"
ESSENTIAL_DIR = SITE_DIR / "essential"

CURATED_CASES: tuple[tuple[str, int, str, str, str, str], ...] = (
    ("artery-w669-keyboard-2e3c-c365", 301, "0.13.0", "brightness", "100%", "75%"),
    ("corsair-scimitar-rgb", 320, "0.14.0", "dpi", "800", "900"),
    ("evision-rgb-keyboard-320f-5000", 520, "0.18.1", "brightness", "100%", "75%"),
    ("razer-blackwidow-v4-x", 528, "0.18.1", "brightness", "100%", "99%"),
    ("razer-deathadder-chroma", 285, "0.13.0", "dpi", "1800", "1850"),
    ("razer-deathadder-essential-2021", 323, "0.14.0", "dpi", "500", "550"),
    ("razer-deathadder-v3-pro-wired", 299, "0.13.0", "dpi", "1600", "1650"),
    ("razer-deathadder-v3-pro-wireless", 327, "0.14.0", "dpi", "1600", "1650"),
    ("razer-huntsman-v2-tenkeyless", 479, "0.17.0", "brightness", "100%", "99%"),
    ("razer-tartarus-v2", 436, "0.17.0", "brightness", "100%", "99%"),
)


def _load_module(name: str, path: Path) -> types.ModuleType:
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


class _CatalogCardParser(HTMLParser):
    """Parse rendered <details class='cat-item'> cards into structured records."""

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.cards: dict[str, dict[str, object]] = {}
        self._card: dict[str, object] | None = None
        self._details_depth = 0

        self._in_dt = False
        self._in_dd = False
        self._dt_buf: list[str] = []
        self._dd_buf: list[str] = []
        self._dd_tags: list[str] = []
        self._dd_links: list[str] = []
        self._current_dt = ""

        self._in_download_a = False
        self._download_href = ""
        self._download_buf: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        d = {k.lower(): (v or "") for k, v in attrs}
        classes = set(d.get("class", "").split())

        if tag == "details":
            if self._card is None and "cat-item" in classes:
                el_id = d.get("id", "")
                self._card = {
                    "id": el_id,
                    "status": d.get("data-status", ""),
                    "specs": {},
                    "spec_tags": {},
                    "spec_links": {},
                    "downloads": [],
                }
                self._details_depth = 1
                return
            if self._card is not None:
                self._details_depth += 1

        if self._card is None:
            return

        if tag == "dt":
            self._in_dt = True
            self._dt_buf = []
        elif tag == "dd":
            self._in_dd = True
            self._dd_buf = []
            self._dd_tags = []
            self._dd_links = []
        elif self._in_dd:
            self._dd_tags.append(tag)
            if tag == "a" and d.get("href"):
                self._dd_links.append(d["href"])

        if tag == "a" and "cat-action--download" in classes:
            self._in_download_a = True
            self._download_href = d.get("href", "")
            self._download_buf = []

    def handle_data(self, data: str) -> None:
        if self._card is None:
            return
        if self._in_dt:
            self._dt_buf.append(data)
        elif self._in_dd:
            self._dd_buf.append(data)
        if self._in_download_a:
            self._download_buf.append(data)

    def handle_endtag(self, tag: str) -> None:
        if self._card is None:
            return
        if tag == "dt" and self._in_dt:
            self._in_dt = False
            self._current_dt = "".join(self._dt_buf).strip()
        elif tag == "dd" and self._in_dd:
            self._in_dd = False
            specs = self._card["specs"]
            spec_tags = self._card["spec_tags"]
            spec_links = self._card["spec_links"]
            assert isinstance(specs, dict)
            assert isinstance(spec_tags, dict)
            assert isinstance(spec_links, dict)
            specs[self._current_dt] = "".join(self._dd_buf).strip()
            spec_tags[self._current_dt] = list(self._dd_tags)
            spec_links[self._current_dt] = list(self._dd_links)
            self._current_dt = ""
        elif tag == "a" and self._in_download_a:
            self._in_download_a = False
            downloads = self._card["downloads"]
            assert isinstance(downloads, list)
            downloads.append((self._download_href, "".join(self._download_buf).strip()))
        elif tag == "details":
            self._details_depth -= 1
            if self._details_depth == 0:
                card_id = str(self._card["id"])
                self.cards[card_id] = self._card
                self._card = None


def _parse_cards(html_text: str) -> dict[str, dict[str, object]]:
    parser = _CatalogCardParser()
    parser.feed(html_text)
    parser.close()
    return parser.cards


class Phase12CatalogTests(unittest.TestCase):
    catalog: types.ModuleType
    italian_catalog: types.ModuleType
    real_models: dict[str, dict[str, object]]
    en_cards: dict[str, dict[str, object]]
    it_cards: dict[str, dict[str, object]]
    it_post_cards: dict[str, dict[str, object]]

    @classmethod
    def setUpClass(cls) -> None:
        cls.catalog = _load_module("perihub_essential_catalog_p12", ESSENTIAL_DIR / "catalog.py")
        cls.italian_catalog = _load_module(
            "perihub_essential_italian_catalog_p12", ESSENTIAL_DIR / "italian_catalog.py"
        )
        raw_index = json.loads((SITE_DIR / "catalog-index.json").read_text(encoding="utf-8"))
        cls.real_models = {str(m["id"]): m for m in raw_index["models"]}

        en_html = cls.catalog.render(SITE_DIR, "en")
        it_html = cls.catalog.render(SITE_DIR, "it")
        it_post_html, _ = cls.italian_catalog.translate_catalog_html(it_html)

        cls.en_cards = _parse_cards(en_html)
        cls.it_cards = _parse_cards(it_html)
        cls.it_post_cards = _parse_cards(it_post_html)

    def test_curated_cases_on_real_en_and_it_data(self) -> None:
        self.assertEqual(len(self.catalog._CURATED_SESSION_EVIDENCE), len(CURATED_CASES))

        for slug, issue, version, kind, original, changed in CURATED_CASES:
            card_id = f"model-{slug}"
            issue_url = f"https://github.com/hex-dump/perihub/issues/{issue}"
            raw_model = self.real_models[slug]

            with self.subTest(slug=slug, issue=issue):
                # Raw catalog level & feature_evidence stay untouched.
                self.assertEqual(raw_model["level"], "supported")
                matched_variants = [
                    v
                    for v in raw_model["variants"]  # type: ignore[index]
                    if (v.get("confirmed_by") or {}).get("issue") == issue
                ]
                self.assertEqual(len(matched_variants), 1)
                raw_fe = matched_variants[0]["feature_evidence"]
                self.assertEqual(raw_fe["write_observed"], "unknown")
                self.assertEqual(raw_fe["readback"], "unknown")
                self.assertEqual(raw_fe["persistence_after_replug"], "unknown")
                self.assertEqual(raw_fe["restore"], "unknown")

                # EN card
                en_card = self.en_cards[card_id]
                self.assertEqual(en_card["status"], raw_model["level"])
                en_ev = en_card["specs"]["Test evidence"]  # type: ignore[index]
                self.assertEqual(en_card["spec_links"]["Test evidence"], [issue_url])  # type: ignore[index]
                self.assertEqual(en_card["spec_tags"]["Test evidence"], ["a"])  # type: ignore[index]
                self.assertIn(f"Issue #{issue}", en_ev)
                self.assertIn("Windows (session-only)", en_ev)
                self.assertIn(f"PeriHub {version}", en_ev)
                setting_en = "brightness" if kind == "brightness" else "DPI"
                self.assertIn(
                    f"{setting_en} changed from {original} to {changed}, "
                    f"read back as {changed}, restored to {original}. Persistence after reconnecting was not tested.",
                    en_ev,
                )
                for forbidden in ("Write: unrecorded", "Read-back: unrecorded", "Restore: unrecorded"):
                    self.assertNotIn(forbidden, en_ev)

                # IT card (direct render and after italian_catalog postprocessing)
                for label, cards, expected_prefix in (
                    ("it_raw", self.it_cards, f"Issue #{issue}"),
                    ("it_post", self.it_post_cards, f"Segnalazione #{issue}"),
                ):
                    it_card = cards[card_id]
                    self.assertEqual(it_card["status"], raw_model["level"], label)
                    it_ev = it_card["specs"]["Prove di test"]  # type: ignore[index]
                    self.assertEqual(it_card["spec_links"]["Prove di test"], [issue_url], label)  # type: ignore[index]
                    self.assertEqual(it_card["spec_tags"]["Prove di test"], ["a"], label)  # type: ignore[index]
                    self.assertIn(expected_prefix, it_ev, label)
                    self.assertIn("Windows (solo sessione)", it_ev, label)
                    self.assertIn(f"PeriHub {version}", it_ev, label)
                    if kind == "brightness":
                        expected_it = (
                            f"luminosità cambiata da {original} a {changed}, "
                            f"riletta come {changed}, ripristinata a {original}. "
                            "Nessuna prova dopo la riconnessione."
                        )
                    else:
                        expected_it = (
                            f"DPI cambiati da {original} a {changed}, "
                            f"riletti come {changed}, ripristinati a {original}. "
                            "Nessuna prova dopo la riconnessione."
                        )
                    self.assertIn(expected_it, it_ev, label)
                    for forbidden in (
                        "Scrittura: non registrata",
                        "Rilettura: non registrata",
                        "Ripristino: non registrata",
                    ):
                        self.assertNotIn(forbidden, it_ev, label)

    def test_issue_505_is_never_promoted(self) -> None:
        self.assertFalse(
            any(issue == 505 for _, issue in self.catalog._CURATED_SESSION_EVIDENCE),
            "Issue #505 must never be in _CURATED_SESSION_EVIDENCE",
        )

        en_ev = self.en_cards["model-razer-basilisk-v3"]["specs"]["Test evidence"]  # type: ignore[index]
        self.assertIn("Issue #505", en_ev)
        self.assertIn("Read: confirmed", en_ev)
        self.assertIn("Write: unrecorded", en_ev)
        self.assertIn("Read-back: unrecorded", en_ev)
        self.assertIn("Persistence: unrecorded", en_ev)
        self.assertIn("Restore: unrecorded", en_ev)
        self.assertNotIn("session-only", en_ev)

        it_ev = self.it_cards["model-razer-basilisk-v3"]["specs"]["Prove di test"]  # type: ignore[index]
        self.assertIn("Issue #505", it_ev)
        self.assertIn("Lettura: confermata", it_ev)
        self.assertIn("Scrittura: non registrata", it_ev)
        self.assertIn("Rilettura: non registrata", it_ev)
        self.assertIn("Persistenza: non registrata", it_ev)
        self.assertIn("Ripristino: non registrata", it_ev)
        self.assertNotIn("solo sessione", it_ev)

    def test_curated_lookup_requires_exact_model_and_issue(self) -> None:
        fixture = {
            "models": [
                {
                    "id": "artery-w669-keyboard-2e3c-c365",
                    "brand": "Artery",
                    "name": "W669 wrong issue",
                    "full_name": "Artery W669 wrong issue",
                    "kind": "keyboard",
                    "level": "supported",
                    "variants": [
                        {
                            "usb_ids": ["2e3c:c365"],
                            "transports": ["usb"],
                            "linux": {"kind": "closed", "open_by_default": False},
                            "level": "supported",
                            "confirmed_by": {"login": "tester", "issue": 999},
                            "feature_evidence": {
                                "read": "confirmed",
                                "write_observed": "unknown",
                                "readback": "unknown",
                                "persistence_after_replug": "unknown",
                                "restore": "unknown",
                            },
                        }
                    ],
                },
                {
                    "id": "other-keyboard-same-issue",
                    "brand": "Other",
                    "name": "Same issue",
                    "full_name": "Other Same issue",
                    "kind": "keyboard",
                    "level": "supported",
                    "variants": [
                        {
                            "usb_ids": ["1234:5678"],
                            "transports": ["usb"],
                            "linux": {"kind": "closed", "open_by_default": False},
                            "level": "supported",
                            "confirmed_by": {"login": "tester", "issue": 301},
                            "feature_evidence": {
                                "read": "confirmed",
                                "write_observed": "unknown",
                                "readback": "unknown",
                                "persistence_after_replug": "unknown",
                                "restore": "unknown",
                            },
                        }
                    ],
                },
            ]
        }
        with tempfile.TemporaryDirectory(prefix="perihub-p12-keying-") as tmp:
            tmp_dir = Path(tmp)
            (tmp_dir / "catalog-index.json").write_text(json.dumps(fixture), encoding="utf-8")
            for lang, dt_key, expected_write, forbidden_phrase in (
                ("en", "Test evidence", "Write: unrecorded", "session-only"),
                ("it", "Prove di test", "Scrittura: non registrata", "solo sessione"),
            ):
                cards = _parse_cards(self.catalog.render(tmp_dir, lang))
                for card_id in ("model-artery-w669-keyboard-2e3c-c365", "model-other-keyboard-same-issue"):
                    ev = cards[card_id]["specs"][dt_key]  # type: ignore[index]
                    self.assertIn(expected_write, ev, (lang, card_id))
                    self.assertNotIn(forbidden_phrase, ev, (lang, card_id))

    def test_read_only_download_label_on_real_en_and_it_data(self) -> None:
        read_only_checked = 0
        non_read_only_checked = 0
        recognized_checked = 0

        for card_id, en_card in self.en_cards.items():
            it_card = self.it_cards[card_id]
            status = en_card["status"]
            self.assertEqual(it_card["status"], status, card_id)
            en_downloads = en_card["downloads"]
            it_downloads = it_card["downloads"]
            assert isinstance(en_downloads, list)
            assert isinstance(it_downloads, list)

            if status == "recognized":
                recognized_checked += 1
                self.assertEqual(en_downloads, [], card_id)
                self.assertEqual(it_downloads, [], card_id)
            elif status == "read_only":
                if card_id == "model-logitech-pro-x2-superstrike" and not en_downloads:
                    self.assertEqual(it_downloads, [], card_id)
                    continue
                read_only_checked += 1
                self.assertEqual(
                    en_downloads, [("download.html", "Download for diagnostics")], card_id
                )
                self.assertEqual(
                    it_downloads, [("download.html", "Scarica per la diagnosi")], card_id
                )
            else:
                non_read_only_checked += 1
                self.assertEqual(en_downloads, [("download.html", "Download")], card_id)
                self.assertEqual(it_downloads, [("download.html", "Scarica")], card_id)

        self.assertGreater(read_only_checked, 50)
        self.assertGreater(non_read_only_checked, 50)
        self.assertGreater(recognized_checked, 0)

        # Spot-check a representative native read_only model and a supported model.
        self.assertEqual(
            self.en_cards["model-corsair-k95-rgb"]["downloads"],
            [("download.html", "Download for diagnostics")],
        )
        self.assertEqual(
            self.it_cards["model-corsair-k95-rgb"]["downloads"],
            [("download.html", "Scarica per la diagnosi")],
        )
        self.assertEqual(
            self.en_cards["model-corsair-scimitar-rgb"]["downloads"],
            [("download.html", "Download")],
        )
        self.assertEqual(
            self.it_cards["model-corsair-scimitar-rgb"]["downloads"],
            [("download.html", "Scarica")],
        )


if __name__ == "__main__":
    unittest.main()
