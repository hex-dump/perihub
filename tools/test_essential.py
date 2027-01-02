#!/usr/bin/env python3
"""Integration and unit tests for the essential PeriHub production build.

Usage:
    python3 tools/test_essential.py /path/to/built/_site
    python3 tools/test_essential.py --build
    PERIHUB_SITE_DIR=/path/to/built/_site python3 -I -m unittest discover -s tools -p "test_*.py"
    python3 -I -m unittest discover -s tools -p "test_*.py"   # skips built-site checks when no output
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import posixpath
import re
import sys
import tempfile
import types
import unittest
import xml.etree.ElementTree as ET
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parent.parent
SITE_DIR = ROOT / "site"
ESSENTIAL_DIR = SITE_DIR / "essential"
BASE_URL = "https://perihub.eu"

_CLI_SITE_DIR: Path | None = None

_EXTERNAL_PREFIXES = (
    "http://",
    "https://",
    "mailto:",
    "tel:",
    "javascript:",
    "data:",
    "//",
)


def _load_module(name: str, path: Path) -> types.ModuleType:
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


def _get_site_dir() -> Path | None:
    if _CLI_SITE_DIR is not None:
        return _CLI_SITE_DIR
    env_val = os.environ.get("PERIHUB_SITE_DIR", "").strip()
    if env_val:
        return Path(env_val)
    return None


class _PageInspector(HTMLParser):
    """Collect IDs, canonical/alternate links, meta tags, language switches, and local refs."""

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.html_lang: str = ""
        self.ids: set[str] = set()
        self.option_values: set[str] = set()
        self.canonicals: list[str] = []
        self.hreflangs: dict[str, str] = {}
        self.robots: list[str] = []
        self.refreshes: list[str] = []
        self.lang_cur: list[str] = []
        self.lang_links: list[tuple[str, str]] = []
        self.lang_switch_cur: list[str] = []
        self.lang_switch_links: list[tuple[str, str, str]] = []  # (href, hreflang, text)
        self.a_hrefs: list[str] = []
        self.local_refs: list[tuple[str, str]] = []  # (attr, value)
        self._in_lang_cur = False
        self._in_lang_link_href: str | None = None
        self._in_lang_switch = False
        self._in_lang_switch_cur = False
        self._in_lang_switch_link: tuple[str, str] | None = None
        self._buf: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        d = {k.lower(): (v or "") for k, v in attrs}
        if tag == "html" and not self.html_lang:
            self.html_lang = d.get("lang", "").strip().lower()
        el_id = d.get("id", "").strip()
        if el_id:
            self.ids.add(el_id)
        if tag == "a" and d.get("name", "").strip():
            self.ids.add(d["name"].strip())
        if tag == "option" and d.get("value", "").strip():
            self.option_values.add(d["value"].strip().lower())

        if tag == "link":
            rel = {tok.lower() for tok in d.get("rel", "").split()}
            href = d.get("href", "").strip()
            if "canonical" in rel and href:
                self.canonicals.append(href)
            if "alternate" in rel and d.get("hreflang") and href:
                self.hreflangs[d["hreflang"].strip()] = href
            if href and "canonical" not in rel and "alternate" not in rel:
                self.local_refs.append(("href", href))

        if tag == "meta":
            name = d.get("name", "").strip().lower()
            http_equiv = d.get("http-equiv", "").strip().lower()
            content = d.get("content", "").strip()
            if name == "robots" and content:
                self.robots.append(content.lower())
            if http_equiv == "refresh" and content:
                self.refreshes.append(content)

        if tag == "nav":
            classes = set(d.get("class", "").split())
            if "lang-switch" in classes:
                self._in_lang_switch = True

        if tag == "a":
            href = d.get("href", "").strip()
            if href:
                self.a_hrefs.append(href)
                self.local_refs.append(("href", href))
            classes = set(d.get("class", "").split())
            if "eh-lang-link" in classes:
                self._in_lang_link_href = href
                self._buf = []
            elif self._in_lang_switch and href:
                self._in_lang_switch_link = (href, d.get("hreflang", "").strip().lower())
                self._buf = []

        if tag == "span":
            classes = set(d.get("class", "").split())
            if "eh-lang-cur" in classes:
                self._in_lang_cur = True
                self._buf = []
            elif self._in_lang_switch and d.get("aria-current", "").strip().lower() == "page":
                self._in_lang_switch_cur = True
                self._buf = []

        for attr in ("src", "data-webp", "data-png"):
            val = d.get(attr, "").strip()
            if val:
                self.local_refs.append((attr, val))

        srcset = d.get("srcset", "").strip()
        if srcset:
            for item in srcset.split(","):
                url = item.strip().split()[0] if item.strip() else ""
                if url:
                    self.local_refs.append(("srcset", url))

    def handle_data(self, data: str) -> None:
        if (
            self._in_lang_cur
            or self._in_lang_link_href is not None
            or self._in_lang_switch_cur
            or self._in_lang_switch_link is not None
        ):
            self._buf.append(data)

    def handle_endtag(self, tag: str) -> None:
        if tag == "nav" and self._in_lang_switch:
            self._in_lang_switch = False
        if tag == "span" and self._in_lang_cur:
            self.lang_cur.append("".join(self._buf).strip())
            self._in_lang_cur = False
            self._buf = []
        if tag == "span" and self._in_lang_switch_cur:
            self.lang_switch_cur.append("".join(self._buf).strip())
            self._in_lang_switch_cur = False
            self._buf = []
        if tag == "a" and self._in_lang_link_href is not None:
            self.lang_links.append((self._in_lang_link_href, "".join(self._buf).strip()))
            self._in_lang_link_href = None
            self._buf = []
        if tag == "a" and self._in_lang_switch_link is not None:
            href, hreflang = self._in_lang_switch_link
            self.lang_switch_links.append((href, hreflang, "".join(self._buf).strip()))
            self._in_lang_switch_link = None
            self._buf = []


def _parse_refresh_url(content: str) -> str | None:
    m = re.search(r"url\s*=\s*([^\s;\"']+)", content, re.I)
    return m.group(1).strip() if m else None


def _resolve_local(page_rel: str, ref: str) -> tuple[str, str] | None:
    """Resolve a local HTML ref to (site_rel_path, fragment) or None if external."""
    raw = ref.strip()
    if not raw or raw.lower().startswith(_EXTERNAL_PREFIXES):
        return None
    if "#" in raw:
        path_part, frag = raw.split("#", 1)
    else:
        path_part, frag = raw, ""
    path_part = path_part.split("?", 1)[0]
    frag = unquote(frag)
    page_dir = posixpath.dirname(page_rel) or "."
    if not path_part:
        return page_rel, frag
    if path_part.startswith("/"):
        norm = posixpath.normpath(path_part.lstrip("/"))
    else:
        norm = posixpath.normpath(posixpath.join(page_dir, path_part))
    if path_part.endswith("/") or norm in ("", "."):
        norm = "index.html" if norm in ("", ".") else f"{norm}/index.html"
    return norm, frag


def _expected_legacy_sitemap_paths() -> set[str]:
    """Compute all legacy sitemap HTML paths dynamically from repo data (site/build.py)."""
    legacy = _load_module("perihub_legacy_build_check", SITE_DIR / "build.py")
    devices = json.loads((SITE_DIR / "devices.json").read_text(encoding="utf-8"))["devices"]
    all_models = legacy.models(devices)

    paths: set[str] = set()
    for html_file in SITE_DIR.glob("*.html"):
        if html_file.name in legacy.TOOL_PAGES and html_file.name in legacy.DISABLED_TOOLS:
            continue
        paths.add(html_file.name)

    for m in all_models:
        paths.add(m["page"])
        paths.add(legacy.brand_page(m["brand"]))

    for code in legacy.LANGS:
        tr = legacy.load_language(code)
        for page in legacy.translated_into(code):
            slug = tr[f"slug {page}"]
            paths.add(f"{code.lower()}/{slug}")

    # Renamed device legacy redirect stub
    paths.add("devices/evision-rgb-keyboard-320f-511b.html")
    return paths


def _build_dummy_release_json(dest: Path) -> Path:
    legacy = _load_module("perihub_legacy_build_dummy", SITE_DIR / "build.py")
    tag = "v0.17.0"
    assets = []
    for idx, suffixes in enumerate(legacy.ASSETS.values()):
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
    dest.write_text(json.dumps(release), encoding="utf-8")
    return dest


class PublishWrapperUnitTests(unittest.TestCase):
    """Fast unit tests for site/essential/publish.py (no built site required)."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.publish_mod = _load_module("perihub_essential_publish", ESSENTIAL_DIR / "publish.py")

    def test_cli_requires_two_arguments(self) -> None:
        self.assertEqual(self.publish_mod.main([]), 2)
        self.assertEqual(self.publish_mod.main(["only-one"]), 2)
        self.assertEqual(self.publish_mod.main(["a", "b", "c"]), 2)

    def test_validate_out_dir_rejects_unsafe_paths(self) -> None:
        for bad in (Path("/"), Path("/tmp"), Path.home(), ROOT, SITE_DIR, ESSENTIAL_DIR):
            with self.subTest(path=str(bad)):
                with self.assertRaises(ValueError):
                    self.publish_mod._validate_out_dir(bad)

    def test_mandatory_italian_import(self) -> None:
        self.assertTrue(hasattr(self.publish_mod, "italian"))
        self.assertTrue(callable(getattr(self.publish_mod.italian, "apply", None)))
        self.assertFalse(hasattr(self.publish_mod, "_apply_optional_italian"))

        orig = sys.modules.pop("italian", None)
        tmp_name = "perihub_essential_publish_missing_italian"
        try:
            sys.modules["italian"] = None  # type: ignore[assignment]
            with self.assertRaises(ModuleNotFoundError):
                _load_module(tmp_name, ESSENTIAL_DIR / "publish.py")
        finally:
            sys.modules.pop(tmp_name, None)
            sys.modules.pop("italian", None)
            if orig is not None:
                sys.modules["italian"] = orig

    def test_rejects_existing_output_directory_without_deleting(self) -> None:
        with tempfile.TemporaryDirectory(prefix="perihub-publish-existing-") as tmp:
            tmp_p = Path(tmp)
            existing = tmp_p / "existing-site"
            existing.mkdir()
            sentinel = existing / "keep.txt"
            sentinel.write_text("keep", encoding="utf-8")
            rel_json = tmp_p / "release.json"
            rel_json.write_text("{}", encoding="utf-8")

            with self.assertRaises((FileExistsError, ValueError)):
                self.publish_mod._validate_out_dir(existing)
            with self.assertRaises((FileExistsError, ValueError)):
                self.publish_mod.publish(rel_json, existing)

            self.assertTrue(existing.is_dir())
            self.assertTrue(sentinel.is_file())
            self.assertEqual(sentinel.read_text(encoding="utf-8"), "keep")


class EssentialSiteIntegrationTests(unittest.TestCase):
    """Integration validation of a built essential site directory."""

    site_dir: Path
    migration: types.ModuleType
    localized_tools: types.ModuleType
    pages: dict[str, _PageInspector]
    live_pages: set[str]
    redirect_pages: set[str]

    @classmethod
    def setUpClass(cls) -> None:
        site_dir = _get_site_dir()
        if site_dir is None:
            raise unittest.SkipTest(
                "No built site directory provided; run `python3 tools/test_essential.py <site_dir>` "
                "or set PERIHUB_SITE_DIR"
            )
        cls.site_dir = site_dir.resolve()
        if not cls.site_dir.is_dir():
            raise AssertionError(f"Built site directory does not exist: {cls.site_dir}")

        if str(ESSENTIAL_DIR) not in sys.path:
            sys.path.insert(0, str(ESSENTIAL_DIR))
        cls.migration = _load_module("perihub_essential_migration", ESSENTIAL_DIR / "migration.py")
        cls.localized_tools = _load_module(
            "perihub_essential_localized_tools", ESSENTIAL_DIR / "localized_tools.py"
        )

        cls.en_flat = {f"{stem}.html" for stem in cls.migration.FLAT_PAGES}
        cls.it_flat = {f"it/{stem}.html" for stem in cls.migration.FLAT_PAGES}
        cls.en_testers = {f"{stem}.html" for stem in cls.migration.TESTER_STEMS}
        cls.it_testers = {f"it/{stem}.html" for stem in cls.migration.TESTER_STEMS}
        cls.loc_testers = set(cls.localized_tools.LOCALIZED_TESTER_PATHS)
        cls.live_pages = (
            cls.en_flat | cls.it_flat | cls.en_testers | cls.it_testers | cls.loc_testers
        )

        cls.pages = {}
        for html_file in sorted(cls.site_dir.rglob("*.html")):
            rel = html_file.relative_to(cls.site_dir).as_posix()
            inspector = _PageInspector()
            inspector.feed(html_file.read_text(encoding="utf-8"))
            inspector.close()
            cls.pages[rel] = inspector

        cls.redirect_pages = set(cls.pages) - cls.live_pages

    def test_no_report_leaked_and_only_public_files(self) -> None:
        leaked: list[str] = []
        for path in self.site_dir.rglob("*"):
            rel = path.relative_to(self.site_dir).as_posix()
            name = path.name
            if name.startswith(".") or "__pycache__" in path.parts:
                leaked.append(rel)
            elif path.is_file() and (
                name.endswith(".py")
                or "migration-report" in name
                or (name.endswith(".json") and "report" in name.lower())
            ):
                leaked.append(rel)
        self.assertEqual(leaked, [], f"Non-public or report files leaked into output: {leaked}")

    def test_no_lost_legacy_sitemap_urls(self) -> None:
        expected_legacy = _expected_legacy_sitemap_paths()
        missing = sorted(expected_legacy - set(self.pages))
        self.assertEqual(missing, [], f"Legacy sitemap URLs lost in new output: {missing[:20]}")

    def test_live_pages_self_canonical_and_no_refresh(self) -> None:
        missing_live = sorted(self.live_pages - set(self.pages))
        self.assertEqual(missing_live, [], f"Missing live pages: {missing_live}")

        for rel in sorted(self.live_pages):
            info = self.pages[rel]
            with self.subTest(page=rel):
                self.assertEqual(info.refreshes, [], f"Live page has meta refresh: {rel}")
                self.assertFalse(
                    any("noindex" in r for r in info.robots),
                    f"Live page marked noindex: {rel}",
                )
                if rel == "index.html":
                    expected_canonical = f"{BASE_URL}/"
                elif rel == "it/index.html":
                    expected_canonical = f"{BASE_URL}/it/"
                else:
                    expected_canonical = f"{BASE_URL}/{rel}"
                self.assertEqual(
                    info.canonicals,
                    [expected_canonical],
                    f"Unexpected canonical on {rel}: {info.canonicals}",
                )

    def _has_fragment(self, target_path: str, frag: str) -> bool:
        info = self.pages[target_path]
        if frag in info.ids:
            return True
        if target_path in ("devices.html", "it/devices.html") and frag.startswith("brand-"):
            return frag[len("brand-") :].lower() in info.option_values
        return False

    def test_html_redirect_stubs_valid_and_canonical(self) -> None:
        self.assertTrue(self.redirect_pages, "Expected HTML redirect stubs to exist")
        expected_targets: dict[str, str] = {}
        expected_targets.update(self.migration.ROOT_REDIRECTS)
        expected_targets.update(self.localized_tools.DE_PL_HUB_REDIRECTS)
        expected_targets.update(self.migration.KNOWN_DEVICE_STUB_FALLBACKS)

        for rel in sorted(self.redirect_pages):
            info = self.pages[rel]
            with self.subTest(redirect=rel):
                self.assertEqual(len(info.refreshes), 1, f"Redirect missing meta refresh: {rel}")
                refresh_target = _parse_refresh_url(info.refreshes[0])
                self.assertIsNotNone(refresh_target, f"Unparseable refresh on {rel}: {info.refreshes}")
                assert refresh_target is not None
                self.assertIn(refresh_target, info.a_hrefs, f"Fallback <a> mismatch on {rel}")

                resolved = _resolve_local(rel, refresh_target)
                self.assertIsNotNone(resolved, f"Non-local redirect target on {rel}: {refresh_target}")
                assert resolved is not None
                target_path, target_frag = resolved
                self.assertIn(
                    target_path,
                    self.live_pages,
                    f"Redirect {rel} targets non-live page {target_path}",
                )
                if rel in expected_targets:
                    expected_refresh = self.migration.site_root_to_relative(rel, expected_targets[rel])
                    self.assertEqual(
                        refresh_target,
                        expected_refresh,
                        f"Redirect {rel} refresh mismatch: {refresh_target} != {expected_refresh}",
                    )
                if target_frag:
                    self.assertTrue(
                        refresh_target.endswith(f"#{target_frag}"),
                        f"Redirect {rel} refresh missing exact fragment #{target_frag}: {refresh_target}",
                    )
                    self.assertTrue(
                        self._has_fragment(target_path, target_frag),
                        f"Redirect {rel} targets missing fragment #{target_frag} in {target_path}",
                    )
                if target_path == "index.html":
                    expected_canon = f"{BASE_URL}/"
                elif target_path == "it/index.html":
                    expected_canon = f"{BASE_URL}/it/"
                else:
                    expected_canon = f"{BASE_URL}/{target_path}"
                self.assertEqual(info.canonicals, [expected_canon], f"Bad redirect canonical on {rel}")
                self.assertNotIn("#", info.canonicals[0], f"Redirect canonical contains fragment on {rel}")

    def test_local_links_assets_and_fragments(self) -> None:
        broken: list[str] = []
        for rel, info in sorted(self.pages.items()):
            for attr, val in info.local_refs:
                resolved = _resolve_local(rel, val)
                if resolved is None:
                    continue
                target_path, target_frag = resolved
                if target_path.startswith(".."):
                    broken.append(f"{rel} [{attr}={val!r}] escapes site root -> {target_path}")
                    continue
                target_file = self.site_dir / target_path
                if not target_file.is_file():
                    broken.append(f"{rel} [{attr}={val!r}] missing target file -> {target_path}")
                    continue
                if target_frag:
                    if target_path not in self.pages:
                        broken.append(f"{rel} [{attr}={val!r}] fragment on non-HTML {target_path}")
                    elif not self._has_fragment(target_path, target_frag):
                        broken.append(
                            f"{rel} [{attr}={val!r}] missing fragment #{target_frag} in {target_path}"
                        )
        self.assertEqual(broken, [], "Broken local links/assets/fragments:\n" + "\n".join(broken[:30]))

    def test_en_it_language_switch_and_localized_testers(self) -> None:
        for stem in self.migration.FLAT_PAGES:
            en_rel = f"{stem}.html"
            it_rel = f"it/{stem}.html"
            en_info = self.pages[en_rel]
            it_info = self.pages[it_rel]
            en_url = f"{BASE_URL}/" if stem == "index" else f"{BASE_URL}/{en_rel}"
            it_url = f"{BASE_URL}/it/" if stem == "index" else f"{BASE_URL}/{it_rel}"
            expected_flat_hreflangs = {
                "en": en_url,
                "it": it_url,
                "x-default": en_url,
            }
            with self.subTest(stem=stem):
                self.assertEqual(en_info.html_lang, "en")
                self.assertEqual(it_info.html_lang, "it")
                self.assertEqual(en_info.hreflangs, expected_flat_hreflangs)
                self.assertEqual(it_info.hreflangs, expected_flat_hreflangs)
                self.assertIn("EN", en_info.lang_cur, f"{en_rel} missing EN current indicator")
                self.assertIn((it_rel, "IT"), en_info.lang_links, f"{en_rel} missing IT switch link")
                self.assertIn("IT", it_info.lang_cur, f"{it_rel} missing IT current indicator")
                self.assertIn((f"../{en_rel}", "EN"), it_info.lang_links, f"{it_rel} missing EN switch link")

        for group in self.localized_tools.TOOL_GROUPS:
            it_rel = f"it/{group['en']}"
            paths = {
                "en": group["en"],
                "it": it_rel,
                "de": group["de"],
                "pl": group["pl"],
            }
            expected_hreflangs = {
                "en": f"{BASE_URL}/{paths['en']}",
                "it": f"{BASE_URL}/{paths['it']}",
                "de": f"{BASE_URL}/{paths['de']}",
                "pl": f"{BASE_URL}/{paths['pl']}",
                "x-default": f"{BASE_URL}/{paths['en']}",
            }
            for lang in ("en", "it", "de", "pl"):
                rel = paths[lang]
                info = self.pages[rel]
                with self.subTest(tester=rel):
                    self.assertEqual(info.html_lang, lang, f"Unexpected <html lang> on {rel}")
                    self.assertEqual(info.hreflangs, expected_hreflangs)
                    if lang == "en":
                        self.assertIn("EN", info.lang_cur)
                        self.assertIn((it_rel, "IT"), info.lang_links)
                    elif lang == "it":
                        self.assertIn("IT", info.lang_cur)
                        self.assertIn((f"../{group['en']}", "EN"), info.lang_links)
                        self.assertIn("Italiano", info.lang_switch_cur)
                        self.assertIn((f"../{group['en']}", "en", "English"), info.lang_switch_links)
                        self.assertIn((f"../{group['de']}", "de", "Deutsch"), info.lang_switch_links)
                        self.assertIn((f"../{group['pl']}", "pl", "Polski"), info.lang_switch_links)
                    else:
                        self.assertIn((f"../{group['en']}", "EN"), info.lang_links)
                        self.assertIn((f"../{it_rel}", "IT"), info.lang_links)

    def test_store_campaigns_and_readme_models(self) -> None:
        store = "https://apps.microsoft.com/detail/9PP9VPW4F327?cid=ph_"
        readme = (ROOT / "README.md").read_text("utf-8")
        self.assertIn(store + "readme", readme)
        for prefix in ("", "it"):
            for page, source in (("index", "home"), ("download", "download"), ("guides", "mixed"), ("guides", "g305")):
                html = (self.site_dir / prefix / (page + ".html")).read_text("utf-8")
                self.assertIn(store + source + '"', html)
            catalog = (self.site_dir / prefix / "devices.html").read_text("utf-8")
            for model in ("logitech-g502-hero", "steelseries-apex-3-tkl", "logitech-g305"):
                self.assertIn("https://perihub.eu/devices.html#model-" + model, readme)
                self.assertIn(f'id="model-{model}"', catalog)

    def test_dynamic_model_destinations(self) -> None:
        catalog_path = self.site_dir / "catalog-index.json"
        self.assertTrue(catalog_path.is_file(), "catalog-index.json missing from built site")
        models = json.loads(catalog_path.read_text(encoding="utf-8")).get("models", [])
        self.assertGreater(len(models), 0, "Expected non-empty models list in catalog-index.json")

        en_devices_ids = self.pages["devices.html"].ids
        it_devices_ids = self.pages["it/devices.html"].ids
        missing_stubs: list[str] = []
        missing_anchors: list[str] = []

        for model in models:
            page = model["page"]
            anchor = f"model-{model['id']}"
            if page not in self.redirect_pages:
                missing_stubs.append(page)
                continue
            info = self.pages[page]
            expected_refresh = f"../devices.html#{anchor}"
            refresh_target = _parse_refresh_url(info.refreshes[0]) if info.refreshes else None
            if info.canonicals != [f"{BASE_URL}/devices.html"] or refresh_target != expected_refresh:
                missing_stubs.append(
                    f"{page} (canonical={info.canonicals}, refresh={refresh_target})"
                )
            if anchor not in en_devices_ids:
                missing_anchors.append(f"devices.html#{anchor}")
            if anchor not in it_devices_ids:
                missing_anchors.append(f"it/devices.html#{anchor}")

        self.assertEqual(missing_stubs, [], f"Model redirect issues: {missing_stubs[:20]}")
        self.assertEqual(missing_anchors, [], f"Missing model anchors: {missing_anchors[:20]}")

    def test_robots_and_sitemap(self) -> None:
        robots_path = self.site_dir / "robots.txt"
        self.assertTrue(robots_path.is_file(), "robots.txt missing")
        robots_text = robots_path.read_text(encoding="utf-8")
        self.assertIn("User-agent: *", robots_text)
        self.assertIn("Disallow:", robots_text)
        self.assertIn(f"Sitemap: {BASE_URL}/sitemap.xml", robots_text)

        sitemap_path = self.site_dir / "sitemap.xml"
        self.assertTrue(sitemap_path.is_file(), "sitemap.xml missing")
        tree = ET.fromstring(sitemap_path.read_text(encoding="utf-8"))
        ns = {"sm": "http://www.sitemaps.org/schemas/sitemap/0.9"}
        locs = [el.text.strip() for el in tree.findall("sm:url/sm:loc", ns) if el.text]

        expected_locs = [
            f"{BASE_URL}/" if stem == "index" else f"{BASE_URL}/{stem}.html"
            for stem in self.migration.FLAT_PAGES
        ] + [
            f"{BASE_URL}/it/" if stem == "index" else f"{BASE_URL}/it/{stem}.html"
            for stem in self.migration.FLAT_PAGES
        ] + [
            f"{BASE_URL}/{stem}.html" for stem in self.migration.TESTER_STEMS
        ]
        self.assertEqual(len(locs), 24)
        self.assertEqual(locs, expected_locs)
        self.assertFalse(any("/devices/" in loc for loc in locs))


def main(argv: list[str] | None = None) -> int:
    global _CLI_SITE_DIR
    parser = argparse.ArgumentParser(
        description="Validate a built essential PeriHub site directory."
    )
    parser.add_argument(
        "site_dir",
        nargs="?",
        type=Path,
        help="Path to the built essential site directory.",
    )
    parser.add_argument(
        "--build",
        action="store_true",
        help="Build the essential site into a temporary directory with a dummy release.json and test it.",
    )
    args, unittest_args = parser.parse_known_args(argv)

    if args.build and args.site_dir is not None:
        parser.error("Specify either site_dir or --build, not both.")

    if args.build:
        publish_mod = _load_module("perihub_essential_publish_cli", ESSENTIAL_DIR / "publish.py")
        with tempfile.TemporaryDirectory(prefix="perihub-test-essential-") as tmp:
            tmp_p = Path(tmp)
            rel_json = _build_dummy_release_json(tmp_p / "release.json")
            out_dir = tmp_p / "site"
            publish_mod.publish(rel_json, out_dir)
            _CLI_SITE_DIR = out_dir
            suite = unittest.defaultTestLoader.loadTestsFromModule(sys.modules[__name__])
            result = unittest.TextTestRunner(verbosity=2).run(suite)
            return 0 if result.wasSuccessful() else 1

    if args.site_dir is not None:
        _CLI_SITE_DIR = args.site_dir

    suite = unittest.defaultTestLoader.loadTestsFromModule(sys.modules[__name__])
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    return 0 if result.wasSuccessful() else 1


if __name__ == "__main__":
    raise SystemExit(main())
