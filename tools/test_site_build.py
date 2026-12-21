#!/usr/bin/env python3
"""Unit tests for site/build.py phase 5 additions (tools registry, isolation, evidence, checks)."""

from __future__ import annotations

import importlib.util
import json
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
