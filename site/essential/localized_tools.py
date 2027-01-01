#!/usr/bin/env python3
"""Standalone post-processing CLI to restore localized DE/PL browser tester pages.

Restores the 8 original German and Polish tester translations inside an existing
essential site output directory, fixes the 4 English tester language switchers
and reciprocal hreflang metadata, preserves the new PeriHub header/footer with
rebased relative links/assets, remaps device/legacy links, and leaves sitemap.xml
(24 URLs) and EN/IT tools hubs untouched.

Usage:
    python site/essential/localized_tools.py /tmp/11src /path/to/essential/output
    python site/essential/localized_tools.py /tmp/11src /path/to/essential/output --report /path/to/report.json
"""

from __future__ import annotations

import argparse
import html
import json
import posixpath
import re
from pathlib import Path, PurePosixPath
from typing import Any

BASE_URL = "https://perihub.eu"

TOOL_GROUPS: tuple[dict[str, str], ...] = (
    {
        "stem": "keyboard-tester",
        "en": "keyboard-tester.html",
        "de": "de/tastatur-test.html",
        "pl": "pl/test-klawiatury.html",
    },
    {
        "stem": "mouse-button-tester",
        "en": "mouse-button-tester.html",
        "de": "de/maustasten-test.html",
        "pl": "pl/test-przyciskow-myszy.html",
    },
    {
        "stem": "mouse-polling-rate-tester",
        "en": "mouse-polling-rate-tester.html",
        "de": "de/maus-polling-rate-test.html",
        "pl": "pl/test-polling-rate-myszy.html",
    },
    {
        "stem": "usb-id-lookup",
        "en": "usb-id-lookup.html",
        "de": "de/usb-id-suche.html",
        "pl": "pl/wyszukiwarka-id-usb.html",
    },
)

LOCALIZED_TESTER_PATHS: frozenset[str] = frozenset(
    group[lang] for group in TOOL_GROUPS for lang in ("de", "pl")
)

HOME_ANCHOR_ROUTES: dict[str, tuple[str, str]] = {
    "devices": ("devices", ""),
    "by-brand-title": ("devices", ""),
    "download": ("download", ""),
    "get": ("download", ""),
    "windows": ("download", "windows"),
    "linux": ("download", "linux"),
    "desktop": ("download", "linux"),
    "support": ("support", ""),
    "test-report": ("contribute", ""),
    "limits": ("support", "limits"),
}

ROOT_REDIRECTS: dict[str, str] = {
    "corsair-icue-alternative.html": "guides.html#corsair-icue-alternative",
    "g-hub-alternative.html": "guides.html#g-hub-alternative",
    "logitech-gaming-software-alternative.html": "guides.html#logitech-gaming-software-alternative",
    "logitech-gaming-software-removed.html": "guides.html#logitech-gaming-software-removed",
    "logitech-mouse-linux.html": "guides.html#logitech-mouse-linux",
    "logitech-onboard-memory.html": "guides.html#logitech-onboard-memory",
    "razer-synapse-alternative.html": "guides.html#razer-synapse-alternative",
    "steelseries-gg-alternative.html": "guides.html#steelseries-gg-alternative",
    "field-reports.html": "guides.html#field-reports",
    "help-test.html": "contribute.html",
}

# Only non-tester DE/PL pages remain redirected (no standalone DE/PL hubs).
DE_PL_HUB_REDIRECTS: dict[str, str] = {
    "de/werkzeuge.html": "tools.html",
    "de/mausprofile-praxistests.html": "guides.html#field-reports",
    "pl/narzedzia.html": "tools.html",
    "pl/testy-profili-myszy.html": "guides.html#field-reports",
}

KNOWN_DEVICE_STUB_FALLBACKS: dict[str, str] = {
    "devices/evision-rgb-keyboard-320f-511b.html": "devices.html#model-redragon-k708-pro-on-its-cable",
}

_DATA_SCRIPT_IDS = frozenset({"tool-strings", "usb-strings", "usb-catalog-data"})

_MAIN_RE = re.compile(r"<main\b[^>]*>.*?</main>", re.S | re.I)
_TITLE_RE = re.compile(r"<title\b[^>]*>.*?</title>", re.S | re.I)
_META_DESC_RE = re.compile(
    r'<meta\b[^>]*\bname=["\']description["\'][^>]*>',
    re.S | re.I,
)
_CANONICAL_RE = re.compile(
    r'<link\b[^>]*\brel=["\']canonical["\'][^>]*>',
    re.S | re.I,
)
_HREFLANG_LINE_RE = re.compile(
    r'[ \t]*<link\b[^>]*\brel=["\']alternate["\'][^>]*\bhreflang=["\'][^"\']+["\'][^>]*>[ \t]*\r?\n?',
    re.I,
)
_HTML_LANG_RE = re.compile(r'(<html\b[^>]*\blang=["\'])([^"\']*)(["\'])', re.I)
_ATTR_URL_RE = re.compile(r'(\b(?:href|src)\s*=\s*)(["\'])([^"\']+)\2', re.I)
_HREF_ATTR_RE = re.compile(r'(\bhref\s*=\s*)(["\'])([^"\']*)\2', re.I)
_SCRIPT_TAG_RE = re.compile(r"<script\b[^>]*>.*?</script>", re.S | re.I)
_JSONLD_SCRIPT_RE = re.compile(
    r'[ \t]*<script\b[^>]*\btype=["\']application/ld\+json["\'][^>]*>.*?</script>[ \t]*\r?\n?',
    re.S | re.I,
)
_DATA_SCRIPT_RE = re.compile(
    r'[ \t]*<script\b[^>]*\bid=["\'](?:tool-strings|usb-strings|usb-catalog-data)["\'][^>]*>.*?</script>[ \t]*\r?\n?',
    re.S | re.I,
)
_EN_CUR_SPAN_RE = re.compile(
    r'<span\s+class="eh-lang-cur"[^>]*>EN</span>',
    re.I,
)


def _is_within(child: Path, parent: Path) -> bool:
    try:
        child.relative_to(parent)
        return True
    except ValueError:
        return False


def _slugify_brand(name: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", name.strip().lower()).strip("-")


def validate_paths(
    src: Path, dst: Path, report: Path | None
) -> tuple[Path, Path, Path | None]:
    """Validate src (read-only), dst (existing essential output), and optional report path."""
    src_r = src.resolve()
    dst_r = dst.resolve()

    if not src_r.is_dir():
        raise ValueError(f"Source directory does not exist: {src_r}")
    if not (src_r / "catalog-index.json").is_file():
        raise ValueError(f"Source directory missing catalog-index.json: {src_r}")
    for group in TOOL_GROUPS:
        for lang in ("en", "de", "pl"):
            p = src_r / group[lang]
            if not p.is_file():
                raise ValueError(f"Source directory missing expected tester page: {p}")

    repo_root = Path(__file__).resolve().parent.parent.parent
    cwd = Path.cwd().resolve()
    forbidden = {Path("/"), Path("/tmp").resolve(), Path.home().resolve(), src_r, repo_root, cwd}
    if dst_r in forbidden:
        raise ValueError(f"Refusing unsafe output directory: {dst_r}")
    if _is_within(dst_r, src_r) or _is_within(src_r, dst_r):
        raise ValueError(f"Output directory must be separate from source: src={src_r}, dst={dst_r}")
    if _is_within(repo_root, dst_r) or _is_within(cwd, dst_r):
        raise ValueError(f"Refusing output directory that contains repo/cwd: {dst_r}")
    if not dst_r.is_dir():
        raise ValueError(f"Essential output directory does not exist: {dst_r}")
    for group in TOOL_GROUPS:
        p = dst_r / group["en"]
        if not p.is_file():
            raise ValueError(f"Essential output missing English tester page: {p}")

    report_r: Path | None = None
    if report is not None:
        report_r = report.resolve()
        if _is_within(report_r, dst_r) or report_r == dst_r:
            raise ValueError(f"Report path must be outside output directory: {report_r}")
        if _is_within(report_r, src_r) or report_r == src_r:
            raise ValueError(f"Report path must be outside source directory: {report_r}")

    return src_r, dst_r, report_r


def build_redirect_map(src: Path) -> dict[str, str]:
    """Build internal link remap table excluding the 8 restored DE/PL tester URLs."""
    redirect_map: dict[str, str] = {}
    redirect_map.update(ROOT_REDIRECTS)
    redirect_map.update(DE_PL_HUB_REDIRECTS)
    redirect_map.update(KNOWN_DEVICE_STUB_FALLBACKS)

    catalog = json.loads((src / "catalog-index.json").read_text(encoding="utf-8"))
    brand_slugs: set[str] = set()
    for item in catalog.get("models", []):
        page = item.get("page", "")
        mid = item.get("id", "")
        if page and mid:
            redirect_map[page] = f"devices.html#model-{mid}"
        brand = item.get("brand", "")
        if brand:
            brand_slugs.add(_slugify_brand(brand))

    devices_dir = src / "devices"
    if devices_dir.is_dir():
        for html_file in sorted(devices_dir.glob("*.html")):
            rel = f"devices/{html_file.name}"
            if rel in redirect_map:
                continue
            stem = PurePosixPath(rel).stem
            if stem in brand_slugs:
                redirect_map[rel] = f"devices.html#brand-{stem}"
            else:
                redirect_map[rel] = "devices.html"

    # Guarantee the 8 restored localized testers are never redirected.
    for rel in LOCALIZED_TESTER_PATHS:
        redirect_map.pop(rel, None)

    return redirect_map


def site_root_to_relative(from_rel_path: str, target_site_root: str) -> str:
    """Compute relative href from a page path to a site-root target (preserving #fragment)."""
    if "#" in target_site_root:
        target_path, frag = target_site_root.split("#", 1)
    else:
        target_path, frag = target_site_root, ""

    from_dir = posixpath.dirname(from_rel_path) or "."
    rel = posixpath.relpath(target_path, start=from_dir)
    return f"{rel}#{frag}" if frag else rel


def _remap_single_href(
    href: str,
    page_rel_path: str,
    redirect_map: dict[str, str],
) -> str:
    raw = href.strip()
    if not raw or raw.startswith("#"):
        return href
    lower = raw.lower()
    if lower.startswith(("http://", "https://", "mailto:", "tel:", "javascript:", "data:", "//")):
        return href

    if "#" in raw:
        path_part, frag = raw.split("#", 1)
    else:
        path_part, frag = raw, ""

    page_dir = posixpath.dirname(page_rel_path) or "."
    if path_part in ("", ".", "./"):
        resolved_path = "index.html" if page_dir in ("", ".") else f"{page_dir}/index.html"
    elif path_part.endswith("/"):
        joined = posixpath.normpath(posixpath.join(page_dir, path_part))
        resolved_path = "index.html" if joined in ("", ".") else f"{joined}/index.html"
    else:
        joined = posixpath.normpath(posixpath.join(page_dir, path_part))
        resolved_path = joined.lstrip("/")

    if resolved_path == "index.html" and frag in HOME_ANCHOR_ROUTES:
        target_stem, target_frag = HOME_ANCHOR_ROUTES[frag]
        target = f"{target_stem}.html#{target_frag}" if target_frag else f"{target_stem}.html"
        return site_root_to_relative(page_rel_path, target)

    if resolved_path in redirect_map:
        return site_root_to_relative(page_rel_path, redirect_map[resolved_path])

    return href


def remap_html_links(
    html_fragment: str,
    page_rel_path: str,
    redirect_map: dict[str, str],
) -> str:
    """Remap internal href attributes in an HTML fragment."""

    def _replace(match: re.Match[str]) -> str:
        prefix, quote, value = match.group(1), match.group(2), match.group(3)
        new_val = _remap_single_href(value, page_rel_path, redirect_map)
        return f"{prefix}{quote}{new_val}{quote}"

    return _HREF_ATTR_RE.sub(_replace, html_fragment)


def remap_usb_catalog_script(script_html: str, redirect_map: dict[str, str]) -> str:
    """Remap model page paths ('p') inside <script id='usb-catalog-data'> JSON."""
    m = re.match(r"^(<script\b[^>]*>)(.*)(</script>)$", script_html.strip(), re.S | re.I)
    if not m:
        return script_html
    open_tag, payload, close_tag = m.group(1), m.group(2), m.group(3)
    try:
        data = json.loads(payload)
    except json.JSONDecodeError:
        return script_html
    models = data.get("models")
    if isinstance(models, list):
        for item in models:
            if isinstance(item, dict) and isinstance(item.get("p"), str):
                old_p = item["p"]
                if old_p in redirect_map:
                    item["p"] = redirect_map[old_p]
    compact = json.dumps(data, ensure_ascii=False, separators=(",", ":"))
    return f"{open_tag}{compact}{close_tag}"


def _inject_before(doc: str, closing_tag: str, snippet: str) -> str:
    idx = doc.lower().rfind(closing_tag.lower())
    if idx == -1:
        return doc + "\n" + snippet
    return doc[:idx] + snippet + "\n" + doc[idx:]


def _rebase_depth0_to_depth1(fragment: str) -> str:
    """Rebase relative href/src attributes in depth-0 wrapper HTML to depth-1 subdir."""

    def _replace(match: re.Match[str]) -> str:
        prefix, quote, val = match.group(1), match.group(2), match.group(3)
        raw = val.strip()
        lower = raw.lower()
        if (
            not raw
            or raw.startswith(("#", "/", "../"))
            or lower.startswith(("http://", "https://", "mailto:", "tel:", "javascript:", "data:"))
        ):
            return match.group(0)
        if raw in (".", "./"):
            return f"{prefix}{quote}../{quote}"
        if raw.startswith("./"):
            return f"{prefix}{quote}../{raw[2:]}{quote}"
        return f"{prefix}{quote}../{raw}{quote}"

    return _ATTR_URL_RE.sub(_replace, fragment)


def _rebase_wrapper_outside_main(doc: str) -> str:
    m = _MAIN_RE.search(doc)
    if not m:
        return _rebase_depth0_to_depth1(doc)
    return (
        _rebase_depth0_to_depth1(doc[: m.start()])
        + m.group(0)
        + _rebase_depth0_to_depth1(doc[m.end() :])
    )


def _render_hreflang_block(group: dict[str, str], base_url: str) -> str:
    root = base_url.rstrip("/")
    en_url = html.escape(f"{root}/{group['en']}", quote=True)
    de_url = html.escape(f"{root}/{group['de']}", quote=True)
    pl_url = html.escape(f"{root}/{group['pl']}", quote=True)
    return (
        f'  <link rel="alternate" hreflang="en" href="{en_url}">\n'
        f'  <link rel="alternate" hreflang="de" href="{de_url}">\n'
        f'  <link rel="alternate" hreflang="pl" href="{pl_url}">\n'
        f'  <link rel="alternate" hreflang="x-default" href="{en_url}">\n'
    )


def _apply_hreflang(doc: str, group: dict[str, str], base_url: str) -> str:
    """Replace existing hreflang alternate links with the reciprocal EN/DE/PL/x-default set."""
    block = _render_hreflang_block(group, base_url)
    cleaned = _HREFLANG_LINE_RE.sub("", doc)
    canon_m = _CANONICAL_RE.search(cleaned)
    if canon_m:
        end = canon_m.end()
        if end < len(cleaned) and cleaned[end : end + 1] == "\n":
            end += 1
        elif end < len(cleaned) and cleaned[end : end + 2] == "\r\n":
            end += 2
        else:
            block = "\n" + block
        return cleaned[:end] + block + cleaned[end:]
    return _inject_before(cleaned, "</head>", block.rstrip("\n"))


def _extract_orig_scripts(
    orig_html: str,
    redirect_map: dict[str, str],
    base_url: str,
) -> tuple[list[str], list[str], list[str]]:
    """Return (external_tester_scripts, jsonld_scripts, data_scripts) from orig_html."""
    ext_scripts: list[str] = []
    jsonld_scripts: list[str] = []
    data_scripts: list[str] = []
    root = base_url.rstrip("/")

    for script in _SCRIPT_TAG_RE.findall(orig_html):
        open_tag = script.split(">", 1)[0]
        src_m = re.search(r'\bsrc=["\']([^"\']+)["\']', open_tag, re.I)
        type_m = re.search(r'\btype=["\']([^"\']+)["\']', open_tag, re.I)
        id_m = re.search(r'\bid=["\']([^"\']+)["\']', open_tag, re.I)

        script_type = (type_m.group(1).lower() if type_m else "").strip()
        script_id = (id_m.group(1) if id_m else "").strip()

        if script_type == "application/ld+json":
            # Point removed DE/PL hub URLs in BreadcrumbList to the live tools hub.
            patched = script.replace(f"{root}/de/werkzeuge.html", f"{root}/tools.html")
            patched = patched.replace(f"{root}/pl/narzedzia.html", f"{root}/tools.html")
            jsonld_scripts.append(patched)
        elif script_id in _DATA_SCRIPT_IDS:
            if script_id == "usb-catalog-data":
                data_scripts.append(remap_usb_catalog_script(script, redirect_map))
            else:
                data_scripts.append(script)
        elif src_m:
            base_name = posixpath.basename(src_m.group(1).split("?", 1)[0])
            if base_name != "main.js":
                ext_scripts.append(script)

    return ext_scripts, jsonld_scripts, data_scripts


def _existing_script_basenames(doc: str) -> set[str]:
    names: set[str] = set()
    for script in _SCRIPT_TAG_RE.findall(doc):
        open_tag = script.split(">", 1)[0]
        src_m = re.search(r'\bsrc=["\']([^"\']+)["\']', open_tag, re.I)
        if src_m:
            names.add(posixpath.basename(src_m.group(1).split("?", 1)[0]))
    return names


def _update_en_tester(
    en_template: str,
    orig_en_html: str,
    group: dict[str, str],
    redirect_map: dict[str, str],
    base_url: str,
) -> str:
    """Restore DE/PL language-switcher links and reciprocal hreflang on an EN tester page."""
    orig_main_m = _MAIN_RE.search(orig_en_html)
    if not orig_main_m:
        raise ValueError(f"Original EN tester missing <main>: {group['en']}")
    if not _MAIN_RE.search(en_template):
        raise ValueError(f"Built EN tester missing <main>: {group['en']}")

    remapped_main = remap_html_links(orig_main_m.group(0), group["en"], redirect_map)
    doc = _MAIN_RE.sub(lambda _: remapped_main, en_template, count=1)
    doc = _apply_hreflang(doc, group, base_url)
    return doc


def _build_localized_tester(
    en_template: str,
    orig_loc_html: str,
    group: dict[str, str],
    lang: str,
    redirect_map: dict[str, str],
    base_url: str,
) -> str:
    """Build a depth-1 localized DE/PL tester page from the built EN shell + original localized page."""
    rel_path = group[lang]
    orig_main_m = _MAIN_RE.search(orig_loc_html)
    if not orig_main_m:
        raise ValueError(f"Original localized tester missing <main>: {rel_path}")
    if not _MAIN_RE.search(en_template):
        raise ValueError(f"Built EN tester template missing <main>: {group['en']}")

    # 1. Rebase depth-0 header/footer/head assets outside <main> to depth 1 (../).
    doc = _rebase_wrapper_outside_main(en_template)

    # 2. On DE/PL pages, make the header's EN switcher link to the English tester instead of aria-current.
    en_link = (
        f'<a class="eh-lang-link" href="../{html.escape(group["en"], quote=True)}" '
        f'hreflang="en" lang="en">EN</a>'
    )
    doc = _EN_CUR_SPAN_RE.sub(lambda _: en_link, doc)

    # 3. Replace <main> with the remapped localized <main>.
    remapped_main = remap_html_links(orig_main_m.group(0), rel_path, redirect_map)
    doc = _MAIN_RE.sub(lambda _: remapped_main, doc, count=1)

    # 4. Apply localized <html lang>, <title>, <meta description>, <link canonical>, and reciprocal hreflang.
    doc = _HTML_LANG_RE.sub(rf"\g<1>{lang}\g<3>", doc, count=1)

    title_m = _TITLE_RE.search(orig_loc_html)
    if title_m:
        if _TITLE_RE.search(doc):
            doc = _TITLE_RE.sub(lambda _: title_m.group(0), doc, count=1)
        else:
            doc = _inject_before(doc, "</head>", f"  {title_m.group(0)}")

    desc_m = _META_DESC_RE.search(orig_loc_html)
    if desc_m:
        if _META_DESC_RE.search(doc):
            doc = _META_DESC_RE.sub(lambda _: desc_m.group(0), doc, count=1)
        else:
            doc = _inject_before(doc, "</head>", f"  {desc_m.group(0)}")

    canonical_url = html.escape(f"{base_url.rstrip('/')}/{rel_path}", quote=True)
    canon_tag = f'<link rel="canonical" href="{canonical_url}">'
    if _CANONICAL_RE.search(doc):
        doc = _CANONICAL_RE.sub(lambda _: canon_tag, doc, count=1)
    else:
        doc = _inject_before(doc, "</head>", f"  {canon_tag}")

    doc = _apply_hreflang(doc, group, base_url)

    # 5. Replace JSON-LD and embedded tester data scripts (#tool-strings, #usb-strings, #usb-catalog-data).
    ext_scripts, jsonld_scripts, data_scripts = _extract_orig_scripts(
        orig_loc_html, redirect_map, base_url
    )

    doc = _JSONLD_SCRIPT_RE.sub("", doc)
    for ld in jsonld_scripts:
        doc = _inject_before(doc, "</head>", f"  {ld}")

    existing_js = _existing_script_basenames(doc)
    for ext in ext_scripts:
        src_m = re.search(r'\bsrc=["\']([^"\']+)["\']', ext.split(">", 1)[0], re.I)
        if not src_m:
            continue
        base_name = posixpath.basename(src_m.group(1).split("?", 1)[0])
        if base_name in existing_js:
            continue
        doc = _inject_before(doc, "</head>", f"  {ext}")
        existing_js.add(base_name)

    if "redirect.js" not in existing_js:
        doc = _inject_before(doc, "</head>", '  <script src="../redirect.js" defer></script>')

    doc = _DATA_SCRIPT_RE.sub("", doc)
    for data_script in data_scripts:
        doc = _inject_before(doc, "</body>", f"  {data_script}")

    return doc


def update_migration_report(report_path: Path) -> bool:
    """Update an existing migration report JSON to reflect the 8 restored localized testers."""
    if not report_path.is_file():
        return False

    data: dict[str, Any] = json.loads(report_path.read_text(encoding="utf-8"))
    redirects = data.get("redirects")
    if isinstance(redirects, dict):
        for rel in LOCALIZED_TESTER_PATHS:
            redirects.pop(rel, None)

    restored_list = sorted(LOCALIZED_TESTER_PATHS)
    data["preserved_localized_testers"] = restored_list

    summary = data.get("summary")
    if isinstance(summary, dict):
        summary["preserved_localized_testers"] = len(restored_list)
        if isinstance(redirects, dict):
            summary["redirect_stubs_emitted"] = len(redirects)

    report_path.write_text(
        json.dumps(data, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    return True


def apply_localized_tools(
    src: Path,
    dst: Path,
    report_path: Path | None = None,
    base_url: str = BASE_URL,
) -> dict[str, Any]:
    """Post-process an essential output directory to restore the 8 DE/PL tester pages."""
    src_r, dst_r, report_r = validate_paths(src, dst, report_path)
    redirect_map = build_redirect_map(src_r)

    updated_en: list[str] = []
    restored_localized: list[str] = []

    for group in TOOL_GROUPS:
        en_rel = group["en"]
        en_dst_file = dst_r / en_rel
        en_template = en_dst_file.read_text(encoding="utf-8")
        orig_en_html = (src_r / en_rel).read_text(encoding="utf-8")

        # Update the English tester page (restore DE/PL dropdown links + reciprocal hreflang).
        en_updated = _update_en_tester(en_template, orig_en_html, group, redirect_map, base_url)
        en_dst_file.write_text(en_updated, encoding="utf-8")
        updated_en.append(en_rel)

        # Restore DE and PL localized tester pages using the built EN shell.
        for lang in ("de", "pl"):
            loc_rel = group[lang]
            orig_loc_html = (src_r / loc_rel).read_text(encoding="utf-8")
            loc_doc = _build_localized_tester(
                en_template=en_template,
                orig_loc_html=orig_loc_html,
                group=group,
                lang=lang,
                redirect_map=redirect_map,
                base_url=base_url,
            )
            loc_out = dst_r / loc_rel
            loc_out.parent.mkdir(parents=True, exist_ok=True)
            loc_out.write_text(loc_doc, encoding="utf-8")
            restored_localized.append(loc_rel)

    report_updated = False
    resolved_report = report_r
    if resolved_report is None:
        default_report = dst_r.parent / f"{dst_r.name}-migration-report.json"
        if default_report.is_file():
            resolved_report = default_report
    if resolved_report is not None:
        report_updated = update_migration_report(resolved_report)

    return {
        "src": str(src_r),
        "dst": str(dst_r),
        "updated_en_testers": updated_en,
        "restored_localized_testers": sorted(restored_localized),
        "report": str(resolved_report) if resolved_report else None,
        "report_updated": report_updated,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Restore localized DE/PL browser tester pages in an essential PeriHub output."
    )
    parser.add_argument("src", type=Path, help="Original built site directory (read-only).")
    parser.add_argument("dst", type=Path, help="Existing essential output directory to post-process.")
    parser.add_argument(
        "--report",
        type=Path,
        default=None,
        help="Optional migration report JSON to update (defaults to <dst>-migration-report.json if present).",
    )
    parser.add_argument(
        "--base-url",
        default=BASE_URL,
        help=f"Canonical site base URL (default: {BASE_URL}).",
    )
    args = parser.parse_args(argv)
    result = apply_localized_tools(
        args.src,
        args.dst,
        report_path=args.report,
        base_url=args.base_url,
    )
    report_note = f", updated report {result['report']}" if result["report_updated"] else ""
    print(
        f"Updated {len(result['updated_en_testers'])} EN testers and restored "
        f"{len(result['restored_localized_testers'])} localized DE/PL testers in {result['dst']}"
        f"{report_note}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
