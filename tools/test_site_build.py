#!/usr/bin/env python3
"""Unit tests for site/build.py phase 5 additions (tools registry, isolation, evidence, checks)."""

from __future__ import annotations

import importlib.util
import json
import re
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BUILD_PY = ROOT / "site" / "build.py"


def load_build_module():
    spec = importlib.util.spec_from_file_location("perihub_site_build", BUILD_PY)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod
    spec.loader.exec_module(mod)
    return mod


class SiteBuildPhase5Test(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.build = load_build_module()
        cls.catalog = json.loads((ROOT / "site" / "catalog-index.json").read_text())
        cls.devices = json.loads((ROOT / "site" / "devices.json").read_text())["devices"]
        cls.all_models = cls.build.models(cls.devices)

    def test_logitech_search_snippets_match_connection_and_guide(self):
        pages = self.build.load_device_pages(self.all_models)["models"]
        for slug, evidence in [
            ("g305", "Windows tester"),
            ("g502-x-plus", "Receiver writes remain experimental"),
            ("g502-hero", "five profiles"),
        ]:
            model = next(m for m in self.all_models if m["page"] == f"devices/logitech-{slug}.html")
            title = self.build.model_title(model)
            self.assertIn("DPI", title)
            self.assertIn("Linux", title)
            self.assertLessEqual(len(title), self.build.TITLE_MAX)
            snippet = self.build.description(model, None)
            self.assertIn(evidence, snippet)
            self.assertLessEqual(len(snippet), self.build.DESCRIPTION_MAX)
            guide = self.build.setup_guide(model, pages[self.build.full_name(model)])
            self.assertIn('id="setup"', guide)
            self.assertIn('href="#get"', guide)
            self.assertNotIn("DPI", self.build.model_title(dict(model, level="read_only")))

    def test_model_guides_distinguish_connection_and_persistence(self):
        pages = self.build.load_device_pages(self.all_models)["models"]
        for slug, limit in [
            ("steelseries-apex-3-tkl", "reconnect"),
            ("logitech-g604", "Bluetooth"),
            ("corsair-harpoon-rgb", "read-only"),
            ("corsair-scimitar-rgb", "after reconnecting was not tested"),
            ("corsair-scimitar-elite-wireless-se", "does not save"),
        ]:
            model = next(m for m in self.all_models if m["page"] == f"devices/{slug}.html")
            guide = self.build.setup_guide(model, pages[self.build.full_name(model)])
            self.assertIn(limit, guide)
            self.assertIn('href="#get"', guide)
            self.assertLessEqual(len(self.build.model_title(model)), self.build.TITLE_MAX)
            self.assertLessEqual(len(self.build.description(model, None)), self.build.DESCRIPTION_MAX)

    def test_field_reports_link_back_to_the_correct_device_and_issue(self):
        site = ROOT / "site"
        article = (site / "field-reports.html").read_text()
        pages = self.build.load_device_pages(self.all_models)["models"]
        for entry in ("help-test.html", "press.html"):
            self.assertIn('href="field-reports.html"', (site / entry).read_text())
        for slug, anchor, issue in [
            ("logitech-g305", "g305", 363),
            ("logitech-g604", "g604", 43),
            ("corsair-scimitar-rgb", "scimitar", 320),
        ]:
            section = article.split(f'<section id="{anchor}">')[1].split("</section>")[0]
            self.assertIn(f"issues/{issue}", section)
            self.assertIn(f"devices/{slug}.html#setup", section)
            model = next(m for m in self.all_models if m["page"] == f"devices/{slug}.html")
            reports = pages[self.build.full_name(model)]["reports"]
            report = next(r for r in reports if r.get("issue") == issue)
            self.assertIn(f'field-reports.html#{anchor}"', report["text"])

    def test_field_report_translation_coverage_and_sources(self):
        page = "field-reports.html"
        self.assertEqual(self.build.languages_of(page), ("de", "pl"))
        self.assertNotIn(page, self.build.TRANSLATED_TOOLS)
        for code in self.build.LANGS:
            self.assertEqual(page in self.build.translated_into(code), code in ("de", "pl"))
        source = (ROOT / "site" / page).read_text()
        for code in self.build.languages_of(page):
            tr = self.build.load_language(code)
            output, missing, _ = self.build.translate_page(source, tr, set(), "")
            self.assertFalse(missing)
            for url in re.findall(r'href="([^"]+)"', source):
                self.assertIn(f'href="{url}"', output)
            # Translations may repeat a number in prose. Compare each case independently.
            for anchor in ("g305", "g604", "scimitar"):
                def measurements(text):
                    block = text.split(f'<section id="{anchor}">')[1].split("</section>")[0]
                    return set(re.findall(r"\b(?:[0-9]+ (?:DPI|Hz|ms)|72|0\.\d+\.\d+)\b", self.build.visible(block)))

                self.assertEqual(measurements(output), measurements(source))

    def test_brand_boards_cover_each_model_once_at_its_catalog_level(self):
        for page, brand in [
            ("g-hub-alternative.html", "Logitech"),
            ("steelseries-gg-alternative.html", "SteelSeries"),
            ("corsair-icue-alternative.html", "Corsair"),
        ]:
            models = self.catalog["models"]
            board = self.build.brand_board(page, models, "../", self.build.load_language("it"))
            template = (ROOT / "site" / page).read_text()
            self.assertEqual(board["FIND_MODEL"], "Cerca il tuo modello")
            for level in self.build.LEVELS:
                items = [m for m in models if m["brand"] == brand and m["level"] == level]
                key = "LIST_" + level.upper()
                if items:
                    self.assertEqual(template.count("%%" + key + "%%"), 1)
                self.assertEqual(board["TOTAL_" + level.upper()], str(len(items)))
                self.assertEqual(board[key].count("<li "), len(items))
                for model in items:
                    self.assertEqual(board[key].count('href="../' + model["page"]), 1)

    def test_tool_snippets_within_limits_and_unique(self) -> None:
        titles = set()
        descs = set()
        for t in self.build.TOOLS:
            problems = self.build.check_snippet(t["page"], t["title"], t["description"])
            self.assertEqual(problems, [], f"Snippet limit exceeded: {problems}")
            self.assertNotIn(t["title"], titles, f"Duplicate tool title: {t['title']}")
            self.assertNotIn(t["description"], descs, f"Duplicate tool description: {t['description']}")
            titles.add(t["title"])
            descs.add(t["description"])

    def test_lookup_data_matches_catalog_index_exactly(self) -> None:
        raw = self.build.lookup_data(self.catalog["models"])
        self.assertNotIn("</", raw)
        parsed = json.loads(raw)
        self.assertEqual(len(parsed["models"]), self.catalog["counts"]["models"])
        g502 = next(m for m in parsed["models"] if m["f"] == "Logitech G502 HERO")
        self.assertEqual(g502["l"], "supported")
        self.assertEqual(g502["v"][0]["u"], ["046d:c08b"])
        apex = next(m for m in parsed["models"] if m["f"] == "SteelSeries Apex 3 TKL")
        self.assertEqual(apex["v"][0]["u"], ["1038:1622"])

    def test_evidence_section_excludes_untested_variants(self) -> None:
        by_page = {m["page"]: m for m in self.all_models}
        cat_by_page = {m["page"]: m for m in self.catalog["models"]}
        page = "devices/razer-deathadder-v3-pro-wired.html"
        html_out = self.build.evidence_section(by_page[page], cat_by_page[page], None)
        self.assertIn("1532:00b6", html_out)
        self.assertIn("issue #299".lower(), html_out.lower())
        self.assertNotIn("1532:00c2", html_out)

    def test_device_request_url_uses_only_public_fields(self) -> None:
        rec = next(m for m in self.all_models if m["usb_ids"])
        url = self.build.device_request_url(rec)
        self.assertTrue(url.startswith("https://github.com/hex-dump/perihub/issues/new?"))
        self.assertIn("template=device_request.yml", url)
        self.assertIn("model=", url)
        self.assertIn("device-type=", url)
        self.assertIn("usb-id=", url)
        self.assertNotIn("serial", url.lower())

    def test_polling_tool_is_cleanly_isolatable(self) -> None:
        orig = set(self.build.DISABLED_TOOLS)
        try:
            self.build.DISABLED_TOOLS.add("mouse-polling-rate-tester.html")
            active = self.build.enabled_tools()
            self.assertNotIn("mouse-polling-rate-tester.html", [t["page"] for t in active])
            self.assertNotIn("mouse-polling-rate-tester.html", self.build.tool_cards())
            g502 = next(m for m in self.all_models if m["page"] == "devices/logitech-g502-hero.html")
            tools_html = self.build.device_tools(g502)
            self.assertIn("mouse-button-tester.html", tools_html)
            self.assertNotIn("mouse-polling-rate-tester.html", tools_html)
        finally:
            self.build.DISABLED_TOOLS.clear()
            self.build.DISABLED_TOOLS.update(orig)

    def test_script_texts_are_found_and_translated(self) -> None:
        texts = self.build.script_texts()
        for expected in (
            "Not found in the current catalog",  # t("…") in usb-id-lookup.js
            "{0} matches for {1}",
            "LIGHTSPEED receiver",  # a table of labels
            "Read-only",  # a level of usb-id.js
            "This hardware ID matches more than one catalog entry.",  # an answer of usb-id.js
        ):
            self.assertIn(expected, texts)
        for page, codes in self.build.TRANSLATED_TOOLS.items():
            for code in codes:
                missing: list = []
                strings = self.build.tool_strings(self.build.load_language(code), missing, set())
                self.assertEqual(missing, [], f"{page} in {code}")
                self.assertNotIn("</script", strings.removesuffix("</script>\n"))

    def test_a_translation_that_loses_a_placeholder_is_refused(self) -> None:
        tr = {self.build.key_of(t): t for t in self.build.script_texts()}
        tr[self.build.key_of("{0} matches for {1}")] = "{0} Treffer"
        missing: list = []
        self.build.tool_strings(tr, missing, set())
        self.assertEqual(len(missing), 1)
        self.assertIn("{0} matches for {1}", missing[0])

    def test_the_disclaimer_is_translated(self) -> None:
        source = '<p class="small disclaimer">%%DISCLAIMER%%</p>'
        text, missing, _ = self.build.translate_page(source, {}, set(), "Nicht verbunden.")
        self.assertEqual((text, missing), ('<p class="small disclaimer">Nicht verbunden.</p>', []))

    def test_tools_are_listed_only_in_their_languages(self) -> None:
        slugs = {c: {p: f"{c}-{p}" for p in self.build.translated_into(c)} for c in self.build.LANGS}
        self.assertEqual(set(self.build.alternates("usb-id-lookup.html", slugs)), {"en", "de", "pl"})
        self.assertEqual(set(self.build.alternates("g-hub-alternative.html", slugs)), {"en", *self.build.LANGS})

    def test_check_rejects_duplicate_title_and_missing_local_asset(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            (out / "main.js").write_text("// ok\n")
            (out / "usb-id.js").write_text("// ok\n")
            (out / "style.css").write_text("body{}\n")
            (out / "press").mkdir()
            for p in self.build.PRESS_FILES:
                (out / p).write_text("x")
            head = (
                '<meta name="description" content="d1">'
                '<link rel="stylesheet" href="style.css">'
                '<script src="usb-id.js"></script><script src="main.js"></script>'
            )
            (out / "index.html").write_text(
                f'<!DOCTYPE html><html><head><title>Same</title><meta name="google-site-verification" content="x">{head}</head>'
                '<body><div id="devices"></div><div id="download"></div><a href="missing.png">x</a></body></html>'
            )
            (out / "help-test.html").write_text(
                f'<!DOCTYPE html><html><head><title>Same</title><meta name="description" content="d2">'
                '<script src="usb-id.js"></script><script src="main.js"></script></head>'
                '<body><img src="absent.webp"></body></html>'
            )
            (out / "tools.html").write_text(
                '<!DOCTYPE html><html><head><title>Tools</title><meta name="description" content="d3">'
                '<script src="main.js"></script></head><body><a href="./#devices">d</a><a href="./#download">dl</a></body></html>'
            )
            (out / "sitemap.xml").write_text(
                "<urlset>"
                f"<url><loc>{self.build.BASE_URL}</loc></url>"
                f"<url><loc>{self.build.BASE_URL}help-test.html</loc></url>"
                f"<url><loc>{self.build.BASE_URL}tools.html</loc></url>"
                "</urlset>"
            )
            with self.assertRaises(SystemExit) as ctx:
                self.build.check(out, [], [], [], {}, active_tools=[self.build.TOOLS[0]])
            msg = str(ctx.exception)
            self.assertIn("duplicate <title>", msg)
            self.assertIn("absent.webp", msg)
            self.assertIn("missing.png", msg)


if __name__ == "__main__":
    unittest.main()
