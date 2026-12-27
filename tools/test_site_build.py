#!/usr/bin/env python3
"""Unit tests for site/build.py phase 5 additions (tools registry, isolation, evidence, checks)."""

from __future__ import annotations

import importlib.util
import json
import re
import subprocess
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


def ld_payload(tag: str) -> dict:
    """The JSON inside one JSON-LD script element, as json_ld writes it."""
    start, end = '<script type="application/ld+json">', "</script>"
    tag = tag.strip()
    assert tag.startswith(start) and tag.endswith(end), tag[:80]
    return json.loads(tag[len(start) : -len(end)])


class SiteBuildPhase5Test(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.build = load_build_module()
        cls.catalog = json.loads((ROOT / "site" / "catalog-index.json").read_text())
        cls.devices = json.loads((ROOT / "site" / "devices.json").read_text())["devices"]
        cls.all_models = cls.build.models(cls.devices)

    def test_renamed_device_has_a_legacy_redirect(self):
        old = "devices/evision-rgb-keyboard-320f-511b.html"
        new = "devices/redragon-k708-pro-on-its-cable.html"
        model = next(m for m in self.all_models if m["page"] == new)
        self.assertIn("320f:511b", model["usb_ids"])
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            (out / new).parent.mkdir()
            (out / new).write_text("current page")
            self.build.write_device_redirects(out, [new])
            text = (out / old).read_text()
            target = self.build.BASE_URL + new
            self.assertIn(f'<link rel="canonical" href="{target}">', text)
            self.assertIn(f'<meta http-equiv="refresh" content="0; url={target}">', text)
            self.assertIn(f'<a href="{target}">', text)
            self.assertEqual((out / new).read_text(), "current page")
            with self.assertRaises(AssertionError):
                self.build.write_device_redirects(out, [old, new])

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

    def test_an_identified_only_model_does_not_claim_its_settings_or_linux(self):
        for page in self.build.IDENTIFIED_ONLY:
            model = next(m for m in self.all_models if m["page"] == page)
            self.assertEqual(model["level"], "read_only")
            for text in (self.build.lead_text(model), self.build.description(model, None)):
                self.assertNotIn("shows its settings", text)
                self.assertNotIn("on Linux", text)
                self.assertIn("on Windows only", text)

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
        help_test = (site / "help-test.html").read_text()
        self.assertNotIn("See what three mouse owners tested", help_test)
        self.assertIn("Reviewed 26 December 2026", article)
        self.assertNotIn("Three Windows reports", article)
        en_title, en_desc = self.build.ARTICLES["field-reports.html"]
        self.assertNotIn("three", en_title.lower())
        self.assertNotIn("three", en_desc.lower())
        self.assertLessEqual(len(en_title), self.build.TITLE_MAX)
        self.assertLessEqual(len(en_desc), self.build.DESCRIPTION_MAX)
        for slug, anchor, issue in [
            ("logitech-g305", "g305", 363),
            ("logitech-g604", "g604", 43),
            ("corsair-scimitar-rgb", "scimitar", 320),
            ("logitech-g502-x-plus", "g502-x-plus", 490),
        ]:
            section = article.split(f'<section id="{anchor}">')[1].split("</section>")[0]
            self.assertIn(f"issues/{issue}", section)
            self.assertIn(f"devices/{slug}.html#setup", section)
            model = next(m for m in self.all_models if m["page"] == f"devices/{slug}.html")
            reports = pages[self.build.full_name(model)]["reports"]
            report = next(r for r in reports if r.get("issue") == issue)
            self.assertIn(f'field-reports.html#{anchor}"', report["text"])
        g502xp = article.split('<section id="g502-x-plus">')[1].split("</section>")[0]
        for token in (
            "G502 X PLUS · All seven lighting effects worked",
            "27.01.0022",
            "profile format 10",
            "https://github.com/hex-dump/perihub/pull/526",
            "https://github.com/hex-dump/perihub/issues/490#issuecomment-8095771969",
            "https://github.com/hex-dump/perihub/issues/149",
            "4386f16",
            "0.18.1",
            "reading only",
        ):
            self.assertIn(token, g502xp)
        g502xp_reports = pages["Logitech G502 X PLUS"]["reports"]
        r149 = next(r for r in g502xp_reports if r.get("issue") == 149)
        self.assertEqual(r149["where"], "PeriHub 0.11.1 test build on Linux, USB cable")
        self.assertEqual(
            r149["text"],
            "A DPI level added over USB stayed in onboard memory after switching back to the receiver.",
        )
        r490 = next(r for r in g502xp_reports if r.get("issue") == 490)
        self.assertEqual(r490["where"], "Windows, USB cable · Test build 4386f16")
        self.assertIn("All seven lighting effects, idle lighting and undo worked on format 10.", r490["text"])
        self.assertIn('<a href="../field-reports.html#g502-x-plus">Read the lighting report</a>', r490["text"])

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
            for anchor in ("g305", "g604", "scimitar", "g502-x-plus"):
                def measurements(text):
                    block = text.split(f'<section id="{anchor}">')[1].split("</section>")[0]
                    return set(
                        re.findall(
                            r"\b(?:[0-9]+ (?:DPI|Hz|ms)|72|0\.\d+\.\d+|27\.01\.0022|4386f16)\b",
                            self.build.visible(block),
                        )
                    )

                self.assertEqual(measurements(output), measurements(source))
            self.assertNotIn("Drei", tr["description field-reports.html"])
            self.assertNotIn("Trzy", tr["description field-reports.html"])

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

    def test_script_texts_and_tool_strings_for_non_usb_tool(self) -> None:
        self.assertEqual(self.build.script_texts("tools.html"), [])
        self.assertEqual(self.build.tool_strings({}, [], set(), "tools.html"), "")

        orig_site = self.build.SITE
        orig_pages = dict(self.build.TOOL_PAGES)
        try:
            with tempfile.TemporaryDirectory() as tmp:
                tmp_site = Path(tmp)
                (tmp_site / "synthetic-tool.js").write_text(
                    'const a = t("Ready");\n'
                    'const b = t("Click {0} of {1}", 1, 2);\n'
                    'const c = t("Ready");\n'
                    'const d = t("Say \\"hi\\"");\n'
                    'const e = t("Close </script> tag");\n'
                    "const ignored = t('single-quoted');\n"
                )
                self.build.SITE = tmp_site
                self.build.TOOL_PAGES["synthetic-tool.html"] = {
                    "page": "synthetic-tool.html",
                    "name": "Synthetic tool",
                    "scripts": ["synthetic-tool.js"],
                }
                texts = self.build.script_texts("synthetic-tool.html")
                self.assertEqual(
                    texts,
                    ["Ready", "Click {0} of {1}", 'Say "hi"', "Close </script> tag"],
                )
                tr = {
                    self.build.key_of("Ready"): "Bereit",
                    self.build.key_of("Click {0} of {1}"): "Klick {1} von {0}",
                    self.build.key_of('Say "hi"'): 'Sag "hallo"',
                    self.build.key_of("Close </script> tag"): "Schließen </script> Ende",
                }
                missing: list = []
                used: set = set()
                out = self.build.tool_strings(tr, missing, used, "synthetic-tool.html")
                self.assertEqual(missing, [])
                self.assertEqual(used, set(tr))
                self.assertIn('id="tool-strings"', out)
                self.assertNotIn("id=\"usb-strings\"", out)
                self.assertNotIn("</script>", out.removesuffix("</script>\n"))
                payload = json.loads(re.search(r'id="tool-strings">(.*)</script>', out, re.S).group(1))
                self.assertEqual(payload["Ready"], "Bereit")
                self.assertEqual(payload["Close </script> tag"], "Schließen </script> Ende")

                bad_tr = dict(tr)
                bad_tr[self.build.key_of("Click {0} of {1}")] = "Klick {0}"
                bad_missing: list = []
                self.build.tool_strings(bad_tr, bad_missing, set(), "synthetic-tool.html")
                self.assertEqual(len(bad_missing), 1)
                self.assertIn("Click {0} of {1}", bad_missing[0])
        finally:
            self.build.SITE = orig_site
            self.build.TOOL_PAGES.clear()
            self.build.TOOL_PAGES.update(orig_pages)

    def test_tool_cards_localized_and_rewrites_links(self) -> None:
        usb = next(t for t in self.build.TOOLS if t["page"] == "usb-id-lookup.html")
        btn = next(t for t in self.build.TOOLS if t["page"] == "mouse-button-tester.html")
        tr = {
            self.build.key_of(usb["name"]): "USB-ID-Suche",
            self.build.key_of(usb["summary"]): "Modell & Anschluss prüfen.",
            self.build.key_of(usb["meta"]): "Windows-Hardware-ID einfügen.",
            self.build.key_of(usb["cta"]): "USB-ID-Suche öffnen",
            self.build.key_of(btn["name"]): "Maustasten-Tester",
            self.build.key_of(btn["summary"]): "Klicks im Browser testen.",
            self.build.key_of(btn["meta"]): "Alle Tasten prüfen.",
            self.build.key_of(btn["cta"]): "Maustasten-Tester öffnen",
        }
        slugs = {"de": {"usb-id-lookup.html": "usb-id-suche.html"}}
        missing: list = []
        used: set = set()
        html_out = self.build.tool_cards(tr, "de", slugs, missing, used)
        self.assertIn('href="usb-id-suche.html"', html_out)
        self.assertIn('href="%%ROOT%%mouse-button-tester.html"', html_out)
        self.assertIn("<h2>USB-ID-Suche</h2>", html_out)
        self.assertIn("Modell &amp; Anschluss prüfen.", html_out)
        self.assertIn("Maustasten-Tester öffnen", html_out)
        self.assertTrue(set(tr).issubset(used))
        self.assertTrue(any("Keyboard tester" in m for m in missing))

    def test_og_locale_and_alternates(self) -> None:
        def make_page(lang: str, alts: list[tuple[str, str]], has_og_image: bool = True) -> str:
            links = "".join(f'  <link rel="alternate" hreflang="{c}" href="{self.build.BASE_URL}{p}">\n' for c, p in alts)
            og = (
                '  <meta property="og:type" content="website">\n'
                '  <meta property="og:title" content="T">\n'
                '  <meta property="og:description" content="D">\n'
                f'  <meta property="og:url" content="{self.build.BASE_URL}">\n'
                f'  <meta property="og:image" content="{self.build.BASE_URL}social-preview.png?v=3">\n'
                if has_og_image
                else ""
            )
            return (
                f'<!DOCTYPE html><html lang="{lang}"><head><title>T</title>'
                f'<meta name="description" content="D">'
                f'  <link rel="canonical" href="{self.build.BASE_URL}">\n{links}{og}</head><body></body></html>'
            )

        alts = [
            ("en", "field-reports.html"),
            ("de", "de/mausprofile-praxistests.html"),
            ("pl", "pl/testy-profili-myszy.html"),
            ("x-default", "field-reports.html"),
        ]
        for lang, expected_loc, expected_alts in [
            ("en", "en_US", ["de_DE", "pl_PL"]),
            ("de", "de_DE", ["en_US", "pl_PL"]),
            ("pl", "pl_PL", ["en_US", "de_DE"]),
        ]:
            out = self.build.with_social_tags(make_page(lang, alts), "field-reports.html")
            self.assertEqual(re.findall(r'property="og:locale" content="([^"]+)"', out), [expected_loc])
            self.assertEqual(re.findall(r'property="og:locale:alternate" content="([^"]+)"', out), expected_alts)
            out_twice = self.build.with_social_tags(out, "field-reports.html")
            self.assertEqual(out_twice, out)

        privacy = self.build.with_social_tags(make_page("en", [], has_og_image=False), "privacy.html")
        self.assertIn('property="og:image"', privacy)
        self.assertEqual(re.findall(r'property="og:locale" content="([^"]+)"', privacy), ["en_US"])
        self.assertEqual(re.findall(r'property="og:locale:alternate"', privacy), [])

    def test_razer_examples_match_catalog(self) -> None:
        source = (ROOT / "site" / "razer-synapse-alternative.html").read_text()
        models = json.loads((ROOT / "site" / "catalog-index.json").read_text())["models"]
        levels = {m["page"]: m["level"] for m in models if m["brand"] == "Razer"}
        for label, level in (("ok", "supported"), ("test", "experimental"), ("ro", "read_only")):
            group = source.split(f'class="level lv-{label}"')[1].split("</ul>")[0]
            pages = set(re.findall(r'href="%%ROOT%%(devices/[^"]+)"', group))
            self.assertTrue(pages)
            for page in pages:
                self.assertEqual(levels[page], level, page)
            if level == "supported":
                self.assertEqual(pages, {p for p, status in levels.items() if status == level})

    def test_field_reports_json_ld_localized(self) -> None:
        source = (ROOT / "site" / "field-reports.html").read_text()
        en_h1 = re.search(r"<h1>(.*?)</h1>", source, re.S).group(1)
        counts = self.build.article_counts(self.all_models)
        en_desc = self.build.ARTICLES["field-reports.html"][1].format_map(counts)
        en_ld_raw = self.build.field_reports_json_ld(source, en_desc, "field-reports.html", "en")
        en_ld = ld_payload(en_ld_raw)
        en_trail, en_article = en_ld["@graph"]
        self.assertEqual(en_trail["@type"], "BreadcrumbList")
        self.assertEqual(en_article["@type"], "TechArticle")
        self.assertEqual(en_article["inLanguage"], "en")
        self.assertEqual(en_article["headline"], en_h1)
        self.assertEqual(en_article["description"], en_desc)
        self.assertEqual(en_article["url"], self.build.BASE_URL + "field-reports.html")
        self.assertEqual(en_article["mainEntityOfPage"], self.build.BASE_URL + "field-reports.html")
        self.assertEqual(en_article["datePublished"], "2026-12-22")
        self.assertEqual(en_article["dateModified"], "2026-12-26")

        for code in ("de", "pl"):
            tr = self.build.load_language(code)
            rendered, missing, _ = self.build.translate_page(source, tr, set(), "")
            self.assertEqual(missing, [])
            rel = f"{code}/{tr['slug field-reports.html']}"
            desc = tr["description field-reports.html"].format_map(counts)
            ld_raw = self.build.field_reports_json_ld(rendered, desc, rel, code)
            ld = ld_payload(ld_raw)
            trail, article = ld["@graph"]
            self.assertEqual(trail["@type"], "BreadcrumbList")
            self.assertEqual(trail["itemListElement"][1]["item"], self.build.BASE_URL + "help-test.html")
            self.assertIn("(EN)", trail["itemListElement"][1]["name"])
            self.assertEqual(article["@type"], "TechArticle")
            self.assertNotIn("datePublished", article)
            self.assertEqual(article["dateModified"], "2026-12-26")
            self.assertEqual(article["inLanguage"], code)
            self.assertNotIn(en_h1, article["headline"])
            self.assertEqual(article["description"], desc)
            self.assertEqual(article["url"], self.build.BASE_URL + rel)
            self.assertEqual(article["mainEntityOfPage"], self.build.BASE_URL + rel)
            self.assertEqual(trail["itemListElement"][2]["name"], article["headline"])

    def test_a_family_row_speaks_of_its_own_model(self) -> None:
        def row(name: str, does: str) -> str:
            return (f'<tr class="dev" data-models="A|B"><th><span class="dev-name">{name}</span></th>'
                    f'<td><span class="dev-does">{does}</span></td></tr>')

        rows = load_build_module().rows_of(row("A", "a, cable") + row("A", "a, Bluetooth") + row("B", "b"))
        self.assertEqual([(rows[n]["does"], rows[n]["count"]) for n in ("A", "B")], [("a, cable", 1), ("b", 1)])

    def test_support_section_and_footer_links(self) -> None:
        index_html = (ROOT / "site" / "index.html").read_text()
        support = index_html.split('<section id="support"')[1].split("</section>")[0]
        self.assertIn('<p class="lead">If PeriHub helps you, you can support my work.</p>', support)
        self.assertNotIn("Claude", support)
        self.assertNotIn("€", support)
        self.assertNotIn("support-card", support)
        self.assertNotIn("<progress", support)
        self.assertNotIn('role="progressbar"', support)
        primary_links = re.findall(r'<a class="btn primary" href="([^"]+)">(.*?)</a>', support, re.S)
        self.assertEqual(len(primary_links), 1)
        self.assertEqual(primary_links[0][0], "https://buymeacoffee.com/hexdump1")
        self.assertEqual(self.build.visible(primary_links[0][1]), "Support PeriHub")
        self.assertIn('<a href="help-test.html">Test a device</a>', support)
        self.assertIn('<a href="https://github.com/hex-dump/perihub">Star on GitHub</a>', support)

        index_footer = index_html.split('<footer class="site-foot">')[1].split("</footer>")[0]
        self.assertIn('<a href="https://buymeacoffee.com/hexdump1">Support PeriHub</a>', index_footer)

        shared_footer = (ROOT / "site" / "partials" / "footer.html").read_text()
        self.assertIn('<a href="%%ROOT%%#support">Support</a>', shared_footer)
        for code in self.build.LANGS:
            tr = self.build.load_language(code)
            rendered, missing, _ = self.build.translate_page(shared_footer, tr, {"GitHub", "PeriHub"}, "Disclaimer.")
            self.assertEqual(missing, [], f"footer.html missing translation in {code}")
            self.assertIn('href="%%ROOT%%#support"', rendered, f"footer.html lost #support link in {code}")

    def test_field_reports_support_note_and_locales(self) -> None:
        source = (ROOT / "site" / "field-reports.html").read_text()
        contribute = source.split('<section id="contribute">')[1].split("</section>")[0]
        self.assertIn(
            'If PeriHub helps you, you can <a href="https://buymeacoffee.com/hexdump1">support my work</a>.',
            contribute,
        )
        self.assertNotIn("Claude", contribute)
        self.assertNotIn("€", contribute)
        for code, expected_prefix, expected_link in (
            ("de", "Wenn dir PeriHub hilft, kannst du ", "meine Arbeit unterstützen"),
            ("pl", "Jeśli PeriHub Ci pomaga, możesz ", "wesprzeć moją pracę"),
        ):
            tr = self.build.load_language(code)
            rendered, missing, _ = self.build.translate_page(source, tr, set(), "")
            self.assertEqual(missing, [], f"field-reports.html missing translation in {code}")
            loc_contribute = rendered.split('<section id="contribute">')[1].split("</section>")[0]
            self.assertIn(
                f'{expected_prefix}<a href="https://buymeacoffee.com/hexdump1">{expected_link}</a>.',
                loc_contribute,
                f"field-reports.html missing localized support note in {code}",
            )
            self.assertNotIn("support my work", loc_contribute)
            self.assertNotIn("Claude", loc_contribute)
            self.assertNotIn("€", loc_contribute)

    def test_full_site_build(self) -> None:
        if not (ROOT / "docs" / "social-preview.png").is_file() or not (ROOT / "docs" / "screenshots").is_dir():
            self.skipTest("docs/ assets (from assets branch) are not present in this checkout")
        tag = "v0.17.0"
        assets = []
        for idx, suffixes in enumerate(self.build.ASSETS.values()):
            suffix = suffixes[0] if isinstance(suffixes, tuple) else suffixes
            name = suffix if suffix.startswith("SHA256SUMS") else f"PeriHub_0.17.0{suffix}"
            assets.append(
                {
                    "name": name,
                    "size": 10_000_000 + idx * 1_000_000,
                    "url": f"https://github.com/hex-dump/perihub/releases/download/{tag}/{name}",
                }
            )
        release = {"tagName": tag, "publishedAt": "2026-12-21T17:56:14Z", "assets": assets}
        with tempfile.TemporaryDirectory() as tmp:
            release_json = Path(tmp) / "release.json"
            release_json.write_text(json.dumps(release))
            out = Path(tmp) / "site"
            proc = subprocess.run(
                [sys.executable, str(BUILD_PY), str(release_json), str(out)],
                cwd=ROOT,
                capture_output=True,
                text=True,
            )
            self.assertEqual(proc.returncode, 0, msg=proc.stderr + proc.stdout)
            for rel, lang, expected_alts in [
                ("field-reports.html", "en", ["de_DE", "pl_PL"]),
                ("de/mausprofile-praxistests.html", "de", ["en_US", "pl_PL"]),
                ("pl/testy-profili-myszy.html", "pl", ["en_US", "de_DE"]),
            ]:
                text = (out / rel).read_text()
                self.assertEqual(
                    re.findall(r'property="og:locale" content="([^"]+)"', text),
                    [self.build.OG_LOCALES[lang]],
                )
                self.assertEqual(
                    re.findall(r'property="og:locale:alternate" content="([^"]+)"', text),
                    expected_alts,
                )
                ld_blocks = [
                    json.loads(b)
                    for b in re.findall(r'<script type="application/ld\+json">(.*?)</script>', text, re.S)
                ]
                self.assertTrue(ld_blocks, msg=f"{rel} missing JSON-LD")
                article = next(n for n in ld_blocks[0]["@graph"] if n["@type"] == "TechArticle")
                self.assertEqual(article["inLanguage"], lang)
                if lang != "en":
                    self.assertNotIn("What happens after you save a mouse profile?", article["headline"])
            for rel in ("privacy.html", "press.html"):
                text = (out / rel).read_text()
                self.assertEqual(re.findall(r'property="og:locale" content="([^"]+)"', text), ["en_US"])
                self.assertEqual(re.findall(r'property="og:locale:alternate"', text), [])
            for rel, lang, alts in (
                ("tools.html", "en", ["de_DE", "pl_PL"]),
                ("de/werkzeuge.html", "de", ["en_US", "pl_PL"]),
                ("pl/narzedzia.html", "pl", ["en_US", "de_DE"]),
                ("de/maus-polling-rate-test.html", "de", ["en_US", "pl_PL"]),
                ("pl/test-polling-rate-myszy.html", "pl", ["en_US", "de_DE"]),
            ):
                text = (out / rel).read_text()
                self.assertEqual(
                    re.findall(r'property="og:locale" content="([^"]+)"', text),
                    [self.build.OG_LOCALES[lang]],
                )
                self.assertEqual(
                    re.findall(r'property="og:locale:alternate" content="([^"]+)"', text),
                    alts,
                )
            g305_html = (out / "devices" / "logitech-g305.html").read_text()
            g305_main = g305_html.split("<main", 1)[1].split("</main>", 1)[0]
            self.assertLess(g305_main.index('id="setup"'), g305_main.index("Available features"))
            self.assertLess(
                g305_main.index("850 DPI after reconnecting"),
                g305_main.index("Available features"),
            )
            self.assertIn('href="../field-reports.html#g305"', g305_main)
            self.assertEqual(g305_main.count("logitech-onboard-memory.html"), 1)

    def test_g305_setup_evidence_and_meta_description(self) -> None:
        pages = self.build.load_device_pages(self.all_models)["models"]
        g305 = next(m for m in self.all_models if m["page"] == "devices/logitech-g305.html")
        guide_html = self.build.setup_guide(g305, pages["Logitech G305"])
        self.assertIn('class="setup-proof"', guide_html)
        self.assertNotIn('class="note"', guide_html)
        self.assertIn("<b>850 DPI after reconnecting</b>", guide_html)
        self.assertIn(
            "A G305 on Windows kept the change over LIGHTSPEED. Manual restore and timed undo both returned it to 800 DPI.",
            guide_html,
        )
        self.assertIn('<a href="%%ROOT%%field-reports.html#g305">View all five checks</a>', guide_html)
        self.assertIn("Format 3 · PeriHub 0.17.0", guide_html)
        self.assertNotIn("Linux", guide_html.split('class="setup-proof"', 1)[1].split("</div>", 1)[0])
        self.assertNotIn("logitech-onboard-memory.html", guide_html)
        desc = self.build.description(g305, None)
        self.assertLessEqual(len(desc), self.build.DESCRIPTION_MAX)
        self.assertIn("850 DPI", desc)
        self.assertIn("800 DPI", desc)
        self.assertIn("format-3", desc)
        self.assertIn("Linux", desc)
        for name, more in pages.items():
            if name != "Logitech G305":
                self.assertNotIn("evidence", more.get("guide", {}), f"unexpected guide.evidence on {name}")

    def test_logitech_mouse_linux_model_levels(self) -> None:
        source = (ROOT / "site" / "logitech-mouse-linux.html").read_text()
        models_sec = source.split('<section class="alt-sec board" id="models">', 1)[1].split("</section>", 1)[0]
        self.assertIn('<h3><span class="led ok" aria-hidden="true"></span>Tested on hardware</h3>', models_sec)
        self.assertIn("Check which operating system the owner used.", models_sec)
        self.assertIn("Check the profile format and connection before saving.", models_sec)
        self.assertIn("We have no Linux save report for the G300 or G502 X Wireless yet.", models_sec)
        self.assertIn("For the wired G402, look for USB ID <code>046d:c07e</code>.", models_sec)
        ok_models = models_sec.split('class="level lv-ok"', 1)[1].split("</ul>", 1)[0]
        self.assertIn('href="%%ROOT%%devices/logitech-g502-hero.html">G502 HERO <span>Linux</span></a>', ok_models)
        self.assertIn('href="%%ROOT%%devices/logitech-g502-x-wireless.html">G502 X Wireless <span>Windows</span></a>', ok_models)
        self.assertIn('href="%%ROOT%%devices/logitech-g300.html">G300 <span>Windows</span></a>', ok_models)
        dep_models = models_sec.split('class="level lv-dep"', 1)[1].split("</ul>", 1)[0]
        dep_names = re.findall(r'<a href="%%ROOT%%devices/[^"]+">([^<]+)</a>', dep_models)
        self.assertEqual(dep_names, ["G Pro", "G305", "G402", "G403", "G604", "G703", "G903"])
        self.assertIn('href="%%ROOT%%devices/logitech-g402.html"', dep_models)
        self.assertEqual(models_sec.count('<details class="level-details">'), 2)
        self.assertNotIn('<details class="level-details" open', models_sec)
        self.assertIn("<summary>Tests by model</summary>", models_sec)
        self.assertIn("<summary>Formats and wireless limits</summary>", models_sec)
        for fact in ("issue #149", "issue #326", "issue #15", "issue #21", "issue #43", "15% battery", "format 10", "Unifying"):
            self.assertIn(fact, models_sec)

    def test_polling_tester_interpretation_and_locales(self) -> None:
        source = (ROOT / "site" / "mouse-polling-rate-tester.html").read_text()
        metrics_pos = source.index('id="polling-metrics"')
        interp_pos = source.index('id="polling-interpretation"')
        method_pos = source.index('id="method"')
        self.assertLess(metrics_pos, interp_pos)
        self.assertLess(interp_pos, method_pos)
        interp_line = source[interp_pos:method_pos].splitlines()[0]
        self.assertIn("hidden", interp_line.split(">", 1)[0])
        self.assertNotIn('class="note"', interp_line)
        self.assertIn("The <b>median</b> shows your typical event rate. Brief slowdowns can lower the <b>average</b>.", interp_line)
        self.assertIn('href="#below-1000-hz"', interp_line)
        self.assertNotIn("logitech-g604.html#setup", interp_line)
        self.assertIn('<h3 id="below-1000-hz">Why is my reading below 1000 Hz?</h3>', source)
        below_block = source.split('<h3 id="below-1000-hz">', 1)[1].split("Related links", 1)[0]
        self.assertIn('href="%%ROOT%%devices/logitech-g604.html#setup"', below_block)
        self.assertIn("133 Hz", below_block)
        self.assertIn("1000 Hz", below_block)
        for code in ("de", "pl"):
            tr = self.build.load_language(code)
            rendered, missing, _ = self.build.translate_page(source, tr, set(), "")
            self.assertEqual(missing, [], f"missing polling tester translations in {code}")
            self.assertIn('href="#below-1000-hz"', rendered)
            self.assertIn('id="below-1000-hz"', rendered)
            self.assertIn('href="%%ROOT%%devices/logitech-g604.html#setup"', rendered)
            self.assertNotIn("3e716b4e", tr)
            self.assertNotIn("f8ac555d", tr)
            self.assertNotIn("b3a0a77e", tr)
            self.assertNotIn("324f33c8", tr)


if __name__ == "__main__":
    unittest.main()
