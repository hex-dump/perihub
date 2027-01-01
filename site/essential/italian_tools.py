#!/usr/bin/env python3
"""Standalone post-processing module & CLI to add Italian browser tester pages.

Builds 4 fully functional Italian browser tester pages inside an existing
essential PeriHub site output directory:
  - it/usb-id-lookup.html
  - it/mouse-button-tester.html
  - it/keyboard-tester.html
  - it/mouse-polling-rate-tester.html

Translates interface HTML and runtime JS messages (#tool-strings / #usb-strings),
wires direct links from it/tools.html and the EN/DE/PL language selectors,
maintains reciprocal hreflang metadata across EN/IT/DE/PL without breaking JS
paths or existing DE/PL URLs, and leaves sitemap.xml untouched (24 URLs).

Usage:
    python site/essential/italian_tools.py /path/to/legacy/base /path/to/essential/output
"""

from __future__ import annotations

import argparse
import html
import json
import posixpath
import re
import sys
from pathlib import Path
from typing import Any

ESSENTIAL_DIR = Path(__file__).resolve().parent
if str(ESSENTIAL_DIR) not in sys.path:
    sys.path.insert(0, str(ESSENTIAL_DIR))

from italian_tools_data import (  # noqa: E402
    HTML_MAIN_TEMPLATES,
    RUNTIME_STRINGS,
    TOOL_GROUPS,
)

BASE_URL = "https://perihub.eu"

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
_SCRIPT_TAG_RE = re.compile(r"<script\b[^>]*>.*?</script>", re.S | re.I)
_JSONLD_SCRIPT_RE = re.compile(
    r'[ \t]*<script\b[^>]*\btype=["\']application/ld\+json["\'][^>]*>.*?</script>[ \t]*\r?\n?',
    re.S | re.I,
)
_DATA_SCRIPT_RE = re.compile(
    r'[ \t]*<script\b[^>]*\bid=["\'](?:tool-strings|usb-strings)["\'][^>]*>.*?</script>[ \t]*\r?\n?',
    re.S | re.I,
)
_SKIP_LINK_RE = re.compile(r'<a\b[^>]*\bclass=["\']eh-skip["\'][^>]*>.*?</a>', re.S | re.I)
_HEADER_RE = re.compile(r'<header\b[^>]*\bclass=["\']eh-header["\'][^>]*>.*?</header>', re.S | re.I)
_FOOTER_RE = re.compile(r'<footer\b[^>]*\bclass=["\']eh-footer["\'][^>]*>.*?</footer>', re.S | re.I)
_LANG_SWITCH_RE = re.compile(
    r'<nav\b[^>]*\bclass=["\']lang-switch["\'][^>]*>.*?</nav>',
    re.S | re.I,
)

_LANG_LABELS: dict[str, str] = {
    "en": "English",
    "it": "Italiano",
    "de": "Deutsch",
    "pl": "Polski",
}

_LANG_ARIA: dict[str, str] = {
    "en": "Language",
    "it": "Lingua",
    "de": "Sprache",
    "pl": "Język",
}


def _is_within(child: Path, parent: Path) -> bool:
    try:
        child.relative_to(parent)
        return True
    except ValueError:
        return False


def validate_paths(src: Path, dst: Path) -> tuple[Path, Path]:
    """Validate src (read-only legacy site) and dst (existing essential output)."""
    src_r = Path(src).resolve()
    dst_r = Path(dst).resolve()

    if not src_r.is_dir():
        raise ValueError(f"Source directory does not exist: {src_r}")

    repo_root = ESSENTIAL_DIR.parent.parent.resolve()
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
        en_file = dst_r / group["en"]
        if not en_file.is_file():
            raise ValueError(f"Essential output missing English tester page: {en_file}")

    it_tools = dst_r / "it" / "tools.html"
    if not it_tools.is_file():
        raise ValueError(f"Essential output missing Italian tools hub: {it_tools}")

    return src_r, dst_r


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


def _available_langs(dst: Path, group: dict[str, str]) -> list[str]:
    """Return ordered list of languages present for this tool group (always en + it, plus de/pl if present)."""
    langs = ["en", "it"]
    for lang in ("de", "pl"):
        if (dst / group[lang]).is_file():
            langs.append(lang)
    return langs


def _rel_href(from_rel_path: str, to_rel_path: str) -> str:
    from_dir = posixpath.dirname(from_rel_path) or "."
    return posixpath.relpath(to_rel_path, start=from_dir)


def _render_hreflang_block(
    group: dict[str, str],
    langs: list[str],
    base_url: str,
) -> str:
    root = base_url.rstrip("/")
    lines = []
    for lang in langs:
        url = html.escape(f"{root}/{group[lang]}", quote=True)
        lines.append(f'  <link rel="alternate" hreflang="{lang}" href="{url}">')
    en_url = html.escape(f"{root}/{group['en']}", quote=True)
    lines.append(f'  <link rel="alternate" hreflang="x-default" href="{en_url}">')
    return "\n".join(lines) + "\n"


def _apply_hreflang(
    doc: str,
    group: dict[str, str],
    langs: list[str],
    base_url: str,
) -> str:
    block = _render_hreflang_block(group, langs, base_url)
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


def _render_lang_switch(
    group: dict[str, str],
    current_lang: str,
    langs: list[str],
) -> str:
    from_path = group[current_lang]
    aria = html.escape(_LANG_ARIA.get(current_lang, "Language"), quote=True)
    cur_label = html.escape(_LANG_LABELS[current_lang])
    items: list[str] = []
    for lang in langs:
        label = html.escape(_LANG_LABELS[lang])
        if lang == current_lang:
            items.append(f'<li><span aria-current="page">{label}</span></li>')
        else:
            href = html.escape(_rel_href(from_path, group[lang]), quote=True)
            items.append(f'<li><a href="{href}" hreflang="{lang}" lang="{lang}">{label}</a></li>')
    return (
        f'<nav class="lang-switch" aria-label="{aria}">'
        f"<details><summary>{cur_label}</summary>"
        f"<ul>{''.join(items)}</ul>"
        f"</details></nav>"
    )


def _render_it_jsonld(group: dict[str, str], base_url: str) -> str:
    root = base_url.rstrip("/")
    page_url = f"{root}/{group['it']}"
    payload = {
        "@context": "https://schema.org",
        "@graph": [
            {
                "@type": "BreadcrumbList",
                "itemListElement": [
                    {
                        "@type": "ListItem",
                        "position": 1,
                        "name": "PeriHub",
                        "item": f"{root}/it/",
                    },
                    {
                        "@type": "ListItem",
                        "position": 2,
                        "name": "Strumenti",
                        "item": f"{root}/it/tools.html",
                    },
                    {
                        "@type": "ListItem",
                        "position": 3,
                        "name": group["it_name"],
                        "item": page_url,
                    },
                ],
            },
            {
                "@type": "WebApplication",
                "name": f"PeriHub {group['it_name']}",
                "description": group["it_description"],
                "url": page_url,
                "applicationCategory": "UtilitiesApplication",
                "operatingSystem": "Any (modern browser)",
                "inLanguage": "it",
                "isAccessibleForFree": True,
                "offers": {
                    "@type": "Offer",
                    "price": "0",
                    "priceCurrency": "USD",
                },
            },
        ],
    }
    formatted = json.dumps(payload, indent=2, ensure_ascii=False)
    indented = "\n".join(f"  {line}" for line in formatted.splitlines())
    return f'  <script type="application/ld+json">\n{indented}\n  </script>'


def _extract_it_chrome(it_tools_html: str) -> tuple[str, str, str]:
    """Extract Italian skip-link, header, and footer from dst/it/tools.html."""
    skip_m = _SKIP_LINK_RE.search(it_tools_html)
    header_m = _HEADER_RE.search(it_tools_html)
    footer_m = _FOOTER_RE.search(it_tools_html)
    if not (skip_m and header_m and footer_m):
        raise ValueError("Italian tools.html missing expected eh-skip/eh-header/eh-footer chrome.")
    footer_html = footer_m.group(0).replace(
        '<a href="tools.html" aria-current="page">Strumenti</a>',
        '<a href="tools.html">Strumenti</a>',
    )
    return skip_m.group(0), header_m.group(0), footer_html


def _existing_script_basenames(doc: str) -> set[str]:
    names: set[str] = set()
    for script in _SCRIPT_TAG_RE.findall(doc):
        open_tag = script.split(">", 1)[0]
        src_m = re.search(r'\bsrc=["\']([^"\']+)["\']', open_tag, re.I)
        if src_m:
            names.add(posixpath.basename(src_m.group(1).split("?", 1)[0]))
    return names


def _serialize_json_script(script_id: str, data: dict[str, str]) -> str:
    raw = json.dumps(data, ensure_ascii=False)
    # Prevent accidental </script> termination inside JSON text.
    safe = raw.replace("</", "<\\/")
    return f'  <script type="application/json" id="{script_id}">{safe}</script>'


def _build_italian_tester(
    en_template: str,
    it_chrome: tuple[str, str, str],
    group: dict[str, str],
    langs: list[str],
    base_url: str,
) -> str:
    """Build a depth-1 Italian browser tester page from the built EN tester shell."""
    stem = group["stem"]
    skip_html, header_template, footer_html = it_chrome

    if not _MAIN_RE.search(en_template):
        raise ValueError(f"Built EN tester template missing <main>: {group['en']}")

    # 1. Rebase depth-0 head assets & scripts outside <main> to depth 1 (../).
    doc = _rebase_wrapper_outside_main(en_template)

    # 2. Swap in Italian skip-link, header (with EN switcher pointing to ../<en>), and footer.
    en_href = html.escape(f"../{group['en']}", quote=True)
    it_header = header_template.replace('href="../tools.html"', f'href="{en_href}"')
    doc = _SKIP_LINK_RE.sub(lambda _: skip_html, doc, count=1)
    doc = _HEADER_RE.sub(lambda _: it_header, doc, count=1)
    doc = _FOOTER_RE.sub(lambda _: footer_html, doc, count=1)

    # 3. Replace <main> with the translated Italian <main> template + dynamic lang switcher.
    lang_switch_html = _render_lang_switch(group, "it", langs)
    it_main = HTML_MAIN_TEMPLATES[stem].format(lang_switch=lang_switch_html)
    doc = _MAIN_RE.sub(lambda _: it_main, doc, count=1)

    # 4. Update <html lang="it">, <title>, <meta description>, <link canonical>, and reciprocal hreflang.
    doc = _HTML_LANG_RE.sub(r"\g<1>it\g<3>", doc, count=1)

    title_tag = f"<title>{html.escape(group['it_title'])}</title>"
    if _TITLE_RE.search(doc):
        doc = _TITLE_RE.sub(lambda _: title_tag, doc, count=1)
    else:
        doc = _inject_before(doc, "</head>", f"  {title_tag}")

    desc_tag = (
        f'<meta name="description" '
        f'content="{html.escape(group["it_description"], quote=True)}">'
    )
    if _META_DESC_RE.search(doc):
        doc = _META_DESC_RE.sub(lambda _: desc_tag, doc, count=1)
    else:
        doc = _inject_before(doc, "</head>", f"  {desc_tag}")

    canonical_url = html.escape(f"{base_url.rstrip('/')}/{group['it']}", quote=True)
    canon_tag = f'<link rel="canonical" href="{canonical_url}">'
    if _CANONICAL_RE.search(doc):
        doc = _CANONICAL_RE.sub(lambda _: canon_tag, doc, count=1)
    else:
        doc = _inject_before(doc, "</head>", f"  {canon_tag}")

    doc = _apply_hreflang(doc, group, langs, base_url)

    # 5. Replace JSON-LD with Italian BreadcrumbList & WebApplication metadata.
    doc = _JSONLD_SCRIPT_RE.sub("", doc)
    doc = _inject_before(doc, "</head>", _render_it_jsonld(group, base_url))

    # 6. Ensure redirect.js is present.
    if "redirect.js" not in _existing_script_basenames(doc):
        doc = _inject_before(doc, "</head>", '  <script src="../redirect.js" defer></script>')

    # 7. Inject translated runtime JS strings (#tool-strings or #usb-strings) before </body>
    #    while preserving any existing #usb-catalog-data script.
    doc = _DATA_SCRIPT_RE.sub("", doc)
    strings_script = _serialize_json_script(group["script_id"], RUNTIME_STRINGS[stem])
    if 'id="usb-catalog-data"' in doc:
        doc = doc.replace(
            '<script type="application/json" id="usb-catalog-data">',
            f'{strings_script.lstrip()}\n  <script type="application/json" id="usb-catalog-data">',
            1,
        )
    else:
        doc = _inject_before(doc, "</body>", strings_script)

    return doc


def _update_existing_tester(
    doc: str,
    group: dict[str, str],
    lang: str,
    langs: list[str],
    base_url: str,
) -> str:
    """Update an existing EN/DE/PL tester with direct IT links and reciprocal hreflang."""
    it_rel_href = html.escape(_rel_href(group[lang], group["it"]), quote=True)
    old_it_hub = html.escape(_rel_href(group[lang], "it/tools.html"), quote=True)

    # 1. Update header & mobile EN/IT selector links to point directly to the Italian tester.
    updated = doc.replace(
        f'href="{old_it_hub}" hreflang="it" lang="it"',
        f'href="{it_rel_href}" hreflang="it" lang="it"',
    )

    # 2. Update in-page language dropdown to include Italiano alongside EN/DE/PL.
    lang_switch_html = _render_lang_switch(group, lang, langs)
    if _LANG_SWITCH_RE.search(updated):
        updated = _LANG_SWITCH_RE.sub(lambda _: lang_switch_html, updated, count=1)

    # 3. Update reciprocal hreflang links in <head>.
    updated = _apply_hreflang(updated, group, langs, base_url)
    return updated


def _update_it_tools_hub(it_tools_html: str) -> str:
    """Point it/tools.html directly to the 4 Italian tester pages and remove stale EN notes."""
    updated = it_tools_html
    updated = updated.replace(
        "Gli strumenti girano localmente nel browser in inglese e non inviano dati.",
        "Gli strumenti girano localmente nel browser e non inviano dati.",
    )
    for group in TOOL_GROUPS:
        stem = group["stem"]
        updated = updated.replace(f'href="../{stem}.html"', f'href="{stem}.html"')
    updated = re.sub(r" \(EN\)\.(</span></a>)", r".\1", updated)
    return updated


def apply(src: Path, dst: Path, *, base_url: str = BASE_URL) -> dict[str, Any]:
    """Post-process an essential output directory to add 4 Italian browser tester pages."""
    src_r, dst_r = validate_paths(src, dst)

    it_tools_path = dst_r / "it" / "tools.html"
    it_tools_html = it_tools_path.read_text(encoding="utf-8")
    it_chrome = _extract_it_chrome(it_tools_html)

    created_it: list[str] = []
    updated_existing: list[str] = []

    for group in TOOL_GROUPS:
        langs = _available_langs(dst_r, group)
        en_rel = group["en"]
        en_file = dst_r / en_rel
        en_template = en_file.read_text(encoding="utf-8")

        # 1. Build and write the Italian tester page.
        it_doc = _build_italian_tester(
            en_template=en_template,
            it_chrome=it_chrome,
            group=group,
            langs=langs,
            base_url=base_url,
        )
        it_out = dst_r / group["it"]
        it_out.parent.mkdir(parents=True, exist_ok=True)
        it_out.write_text(it_doc, encoding="utf-8")
        created_it.append(group["it"])

        # 2. Update EN, DE, and PL tester pages with direct IT links & reciprocal hreflang.
        for lang in langs:
            if lang == "it":
                continue
            rel = group[lang]
            page_file = dst_r / rel
            orig_doc = en_template if lang == "en" else page_file.read_text(encoding="utf-8")
            patched = _update_existing_tester(orig_doc, group, lang, langs, base_url)
            page_file.write_text(patched, encoding="utf-8")
            updated_existing.append(rel)

    # 3. Update it/tools.html to link directly to the 4 Italian testers.
    it_tools_path.write_text(_update_it_tools_hub(it_tools_html), encoding="utf-8")

    return {
        "src": str(src_r),
        "dst": str(dst_r),
        "created_it_testers": sorted(created_it),
        "updated_existing_testers": sorted(updated_existing),
        "updated_it_tools_hub": "it/tools.html",
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Add 4 Italian browser tester pages to an essential PeriHub output."
    )
    parser.add_argument("src", type=Path, help="Original legacy built site directory (read-only).")
    parser.add_argument("dst", type=Path, help="Existing essential output directory to post-process.")
    parser.add_argument(
        "--base-url",
        default=BASE_URL,
        help=f"Canonical site base URL (default: {BASE_URL}).",
    )
    args = parser.parse_args(argv)
    result = apply(args.src, args.dst, base_url=args.base_url)
    print(
        f"Created {len(result['created_it_testers'])} IT testers, updated "
        f"{len(result['updated_existing_testers'])} existing testers and "
        f"{result['updated_it_tools_hub']} in {result['dst']}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
