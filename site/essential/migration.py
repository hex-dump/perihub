"""Compatibility URL migration, link remapping, redirect stubs, and canonical sitemap."""

from __future__ import annotations

import html
import json
import posixpath
import re
from pathlib import Path, PurePosixPath
from typing import Any

BASE_URL = "https://perihub.eu"

FLAT_PAGES: tuple[str, ...] = (
    "index",
    "devices",
    "tools",
    "guides",
    "download",
    "changelog",
    "contribute",
    "support",
    "privacy",
    "press",
)

LANGS: tuple[str, ...] = ("en", "it")

TESTER_STEMS: tuple[str, ...] = (
    "keyboard-tester",
    "mouse-button-tester",
    "mouse-polling-rate-tester",
    "usb-id-lookup",
)

LOCALIZED_GUIDE_LANGS: tuple[str, ...] = (
    "de",
    "es",
    "fr",
    "it",
    "pl",
    "pt-br",
    "tr",
    "zh",
)

# Brand slugs from catalog -> legacy home hash #brand routes to devices.html#brand-<slug>
KNOWN_BRAND_SLUGS: tuple[str, ...] = (
    "artery",
    "asus",
    "attack-shark",
    "cooler-master",
    "corsair",
    "evga",
    "evision",
    "glorious",
    "lamzu",
    "logitech",
    "mchose",
    "pulsar",
    "razer",
    "redragon",
    "roccat",
    "sinowealth",
    "steelseries",
    "wraith",
    "yjx",
)

# Old homepage fragment -> (flat page stem, optional target fragment)
HOME_ANCHOR_ROUTES: dict[str, tuple[str, str]] = {
    "devices": ("devices", ""),
    "by-brand-title": ("devices", ""),
    "features": ("index", "features"),
    "download": ("download", ""),
    "get": ("download", ""),
    "windows": ("download", "windows"),
    "linux": ("download", "linux"),
    "desktop": ("download", "linux"),
    "support": ("support", ""),
    "test-report": ("contribute", ""),
    "limits": ("devices", ""),
    **{slug: ("devices", f"brand-{slug}") for slug in KNOWN_BRAND_SLUGS},
}

# Legacy field-reports pages whose fragment hashes map to nested anchors inside guides.html
FIELD_REPORT_SOURCES: frozenset[str] = frozenset(
    {
        "field-reports.html",
        "de/mausprofile-praxistests.html",
        "pl/testy-profili-myszy.html",
    }
)

FIELD_REPORT_ANCHORS: dict[str, str] = {
    "g305": "g305",
    "g604": "g604",
    "scimitar": "scimitar",
    "g502-x-plus": "g502-x-plus",
    "contribute": "contribute",
}

# Root EN legacy pages -> target site-root path (with optional #fragment)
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

# Non-guide pages in de/ and pl/ -> target site-root path
DE_PL_NON_GUIDE_REDIRECTS: dict[str, str] = {
    "de/werkzeuge.html": "tools.html",
    "de/tastatur-test.html": "keyboard-tester.html",
    "de/maustasten-test.html": "mouse-button-tester.html",
    "de/maus-polling-rate-test.html": "mouse-polling-rate-tester.html",
    "de/usb-id-suche.html": "usb-id-lookup.html",
    "de/mausprofile-praxistests.html": "guides.html#field-reports",
    "pl/narzedzia.html": "tools.html",
    "pl/test-klawiatury.html": "keyboard-tester.html",
    "pl/test-przyciskow-myszy.html": "mouse-button-tester.html",
    "pl/test-polling-rate-myszy.html": "mouse-polling-rate-tester.html",
    "pl/wyszukiwarka-id-usb.html": "usb-id-lookup.html",
    "pl/testy-profili-myszy.html": "guides.html#field-reports",
}

# Explicit fallback for known non-sitemap stub in devices/
KNOWN_DEVICE_STUB_FALLBACKS: dict[str, str] = {
    "devices/evision-rgb-keyboard-320f-511b.html": "devices.html#model-redragon-k708-pro-on-its-cable",
}

_LOC_RE = re.compile(r"<loc>\s*([^<\s]+)\s*</loc>")
_CANONICAL_RE = re.compile(r'<link\b[^>]*\brel=["\']canonical["\'][^>]*\bhref=["\']([^"\']+)["\']', re.I)
_REFRESH_RE = re.compile(
    r'<meta\b[^>]*\bhttp-equiv=["\']refresh["\'][^>]*\bcontent=["\'][^"\']*url=([^"\';\s]+)',
    re.I,
)
_HREF_ATTR_RE = re.compile(r'(\bhref\s*=\s*)(["\'])([^"\']*)\2', re.I)


def slugify_brand(name: str) -> str:
    slug = re.sub(r"[^a-z0-9]+", "-", name.strip().lower()).strip("-")
    return slug


def parse_sitemap_paths(src: Path) -> list[str]:
    """Return sorted relative HTML paths extracted from src/sitemap.xml."""
    sitemap_file = src / "sitemap.xml"
    if not sitemap_file.is_file():
        return []
    text = sitemap_file.read_text(encoding="utf-8")
    paths: list[str] = []
    for url in _LOC_RE.findall(text):
        # Strip scheme + host
        if "://" in url:
            after_host = url.split("://", 1)[1]
            rel = after_host.split("/", 1)[1] if "/" in after_host else ""
        else:
            rel = url.lstrip("/")
        if not rel or rel.endswith("/"):
            rel = f"{rel}index.html"
        paths.append(rel)
    return sorted(set(paths))


def _resolve_device_stub_target(
    stub_path: Path, model_page_to_id: dict[str, str], rel_path: str
) -> str | None:
    """Inspect a non-sitemap stub in devices/ and resolve its final devices.html#model-... target."""
    if stub_path.is_file():
        text = stub_path.read_text(encoding="utf-8", errors="replace")
        for pat in (_CANONICAL_RE, _REFRESH_RE):
            m = pat.search(text)
            if not m:
                continue
            raw_target = m.group(1).strip()
            if "://" in raw_target:
                after_host = raw_target.split("://", 1)[1]
                target_rel = after_host.split("/", 1)[1] if "/" in after_host else ""
            else:
                target_rel = posixpath.normpath(
                    posixpath.join(posixpath.dirname(rel_path), raw_target)
                )
            if target_rel in model_page_to_id:
                return f"devices.html#model-{model_page_to_id[target_rel]}"
    return KNOWN_DEVICE_STUB_FALLBACKS.get(rel_path)


def build_migration_plan(src: Path, base_url: str = BASE_URL) -> dict[str, Any]:
    """Compute the complete compatibility mapping, retained pages, and canonical sitemap."""
    src = Path(src)
    sitemap_paths = parse_sitemap_paths(src)
    all_disk_html = sorted(
        p.relative_to(src).as_posix() for p in src.rglob("*.html") if p.is_file()
    )
    all_original_paths = sorted(set(sitemap_paths) | set(all_disk_html))

    catalog_data = json.loads((src / "catalog-index.json").read_text(encoding="utf-8"))
    models = catalog_data.get("models", [])
    model_page_to_id: dict[str, str] = {}
    brand_slugs: set[str] = set()
    for m in models:
        page = m.get("page", "")
        mid = m.get("id", "")
        if page and mid:
            model_page_to_id[page] = mid
        brand = m.get("brand", "")
        if brand:
            brand_slugs.add(slugify_brand(brand))

    flat_page_paths_en = [f"{stem}.html" for stem in FLAT_PAGES]
    flat_page_paths_it = [f"it/{stem}.html" for stem in FLAT_PAGES]
    flat_page_set = set(flat_page_paths_en) | set(flat_page_paths_it)
    tester_paths = [f"{stem}.html" for stem in TESTER_STEMS]
    tester_set = set(tester_paths)

    redirects: dict[str, str] = {}
    localized_guides: list[dict[str, str]] = []
    replaced_by_flat: list[str] = []
    unmapped: list[str] = []

    for rel in all_original_paths:
        if rel in flat_page_set:
            replaced_by_flat.append(rel)
            continue
        if rel in tester_set:
            continue
        if rel in ROOT_REDIRECTS:
            redirects[rel] = ROOT_REDIRECTS[rel]
            continue
        if rel in DE_PL_NON_GUIDE_REDIRECTS:
            redirects[rel] = DE_PL_NON_GUIDE_REDIRECTS[rel]
            continue
        if rel.startswith("devices/"):
            if rel in model_page_to_id:
                redirects[rel] = f"devices.html#model-{model_page_to_id[rel]}"
                continue
            stem = PurePosixPath(rel).stem
            if stem in brand_slugs:
                redirects[rel] = f"devices.html#brand-{stem}"
                continue
            stub_target = _resolve_device_stub_target(src / rel, model_page_to_id, rel)
            if stub_target:
                redirects[rel] = stub_target
                continue
            # Fallback for any unrecognized device page -> devices catalog
            redirects[rel] = "devices.html"
            continue

        parts = PurePosixPath(rel).parts
        if len(parts) == 2 and parts[0] in LOCALIZED_GUIDE_LANGS and parts[1].endswith(".html"):
            guide_lang = parts[0]
            guide_stem = PurePosixPath(rel).stem
            anchor_id = f"loc-{guide_lang}-{guide_stem}"
            target = (
                f"it/guides.html#{anchor_id}"
                if guide_lang == "it"
                else f"guides.html#{anchor_id}"
            )
            localized_guides.append(
                {
                    "path": rel,
                    "lang": guide_lang,
                    "stem": guide_stem,
                    "anchor_id": anchor_id,
                    "target": target,
                }
            )
            redirects[rel] = target
            continue

        unmapped.append(rel)

    localized_guides.sort(key=lambda item: item["path"])

    # Canonical sitemap: 10 EN + 10 IT + 4 testers only (no standalone translated SEO pages)
    canonical_paths: list[str] = (
        flat_page_paths_en
        + flat_page_paths_it
        + tester_paths
    )

    home_anchor_routes: dict[str, str] = {
        f"#{k}": (f"{stem}.html#{frag}" if frag else f"{stem}.html")
        for k, (stem, frag) in HOME_ANCHOR_ROUTES.items()
    }
    for slug in sorted(brand_slugs):
        home_anchor_routes.setdefault(f"#{slug}", f"devices.html#brand-{slug}")

    return {
        "base_url": base_url.rstrip("/"),
        "original_sitemap_count": len(sitemap_paths),
        "original_disk_html_count": len(all_disk_html),
        "flat_pages": {
            "en": flat_page_paths_en,
            "it": flat_page_paths_it,
        },
        "replaced_by_flat": sorted(replaced_by_flat),
        "preserved_testers": tester_paths,
        "preserved_localized_guides": [],
        "embedded_localized_guides": localized_guides,
        "redirects": dict(sorted(redirects.items())),
        "home_anchor_routes": home_anchor_routes,
        "canonical_sitemap_paths": canonical_paths,
        "unmapped": unmapped,
    }


def site_root_to_relative(from_rel_path: str, target_site_root: str) -> str:
    """Compute relative href from a page path to a site-root target (preserving #fragment)."""
    if "#" in target_site_root:
        target_path, frag = target_site_root.split("#", 1)
    else:
        target_path, frag = target_site_root, ""

    from_dir = posixpath.dirname(from_rel_path) or "."
    rel = posixpath.relpath(target_path, start=from_dir)
    if frag:
        return f"{rel}#{frag}"
    return rel


def _canonical_destination_url(target_site_root: str, base_url: str = BASE_URL) -> str:
    """Build an absolute canonical URL for a redirect destination (no fragment, index.html -> dir)."""
    root = base_url.rstrip("/")
    target_path = target_site_root.split("#", 1)[0].lstrip("/")
    if not target_path or target_path == "index.html":
        return f"{root}/"
    if target_path.endswith("/index.html"):
        return f"{root}/{target_path[:-len('index.html')]}"
    return f"{root}/{target_path}"


def render_redirect_html(
    old_rel_path: str, target_site_root: str, base_url: str = BASE_URL
) -> str:
    """Render a GitHub Pages compatible HTML redirect stub (also works on local preview)."""
    rel_target = site_root_to_relative(old_rel_path, target_site_root)
    canonical_url = _canonical_destination_url(target_site_root, base_url=base_url)
    rel_escaped = html.escape(rel_target, quote=True)
    canonical_escaped = html.escape(canonical_url, quote=True)
    js_target = json.dumps(rel_target)

    if old_rel_path in FIELD_REPORT_SOURCES:
        base_guides_rel = site_root_to_relative(old_rel_path, "guides.html")
        js_base = json.dumps(base_guides_rel)
        js_nested = json.dumps(FIELD_REPORT_ANCHORS, separators=(",", ":"))
        script_body = (
            "(function(){"
            f"var t={js_target};"
            f"var b={js_base};"
            f"var m={js_nested};"
            "var h=window.location.hash?window.location.hash.slice(1):'';"
            "if(h){try{h=decodeURIComponent(h);}catch(e){}}"
            "if(h&&Object.prototype.hasOwnProperty.call(m,h)){t=b+'#'+m[h];}"
            "window.location.replace(t);"
            "})();"
        )
    else:
        script_body = f"window.location.replace({js_target});"

    return (
        "<!doctype html>\n"
        '<html lang="en">\n'
        "<head>\n"
        '  <meta charset="UTF-8">\n'
        "  <title>Page moved | PeriHub</title>\n"
        f'  <link rel="canonical" href="{canonical_escaped}">\n'
        f'  <meta http-equiv="refresh" content="0; url={rel_escaped}">\n'
        f"  <script>{script_body}</script>\n"
        "</head>\n"
        "<body>\n"
        f'  <p>This page moved. <a href="{rel_escaped}">Continue to the new location</a>.</p>\n'
        "</body>\n"
        "</html>\n"
    )


def _localize_target_for_lang(target_site_root: str, localized_lang: str | None) -> str:
    """Adjust a site-root target to the localized IT section when appropriate."""
    if localized_lang != "it":
        return target_site_root
    if "#" in target_site_root:
        path_part, frag = target_site_root.split("#", 1)
    else:
        path_part, frag = target_site_root, ""
    if path_part.startswith("it/"):
        return target_site_root
    if path_part in {f"{stem}.html" for stem in FLAT_PAGES}:
        localized = f"it/{path_part}"
        return f"{localized}#{frag}" if frag else localized
    return target_site_root


def _relative_or_same_page(page_rel_path: str, target_site_root: str) -> str:
    """Return a clean #fragment if targeting the current page, else relative href."""
    if "#" in target_site_root:
        target_path, frag = target_site_root.split("#", 1)
    else:
        target_path, frag = target_site_root, ""
    if target_path == page_rel_path and frag:
        return f"#{frag}"
    return site_root_to_relative(page_rel_path, target_site_root)


def _remap_single_href(
    href: str,
    page_rel_path: str,
    redirect_map: dict[str, str],
    localized_lang: str | None = None,
    source_rel_path: str | None = None,
) -> str:
    """Remap a single internal href to its new destination if redirected or an old home anchor."""
    raw = href.strip()
    if not raw:
        return href
    if raw.startswith("#"):
        frag_only = raw[1:]
        if frag_only in ("get", "get-perihub"):
            target_site_root = _localize_target_for_lang("download.html", localized_lang)
            return _relative_or_same_page(page_rel_path, target_site_root)
        return href
    lower = raw.lower()
    if lower.startswith(("http://", "https://", "mailto:", "tel:", "javascript:", "data:", "//")):
        return href

    if "#" in raw:
        path_part, frag = raw.split("#", 1)
    else:
        path_part, frag = raw, ""

    resolve_base = source_rel_path if source_rel_path is not None else page_rel_path
    page_dir = posixpath.dirname(resolve_base) or "."
    if path_part in ("", ".", "./"):
        resolved_dir = page_dir
        resolved_path = (
            "index.html" if resolved_dir in ("", ".") else f"{resolved_dir}/index.html"
        )
    elif path_part.endswith("/"):
        joined = posixpath.normpath(posixpath.join(page_dir, path_part))
        resolved_path = "index.html" if joined in ("", ".") else f"{joined}/index.html"
    else:
        joined = posixpath.normpath(posixpath.join(page_dir, path_part))
        resolved_path = joined.lstrip("/")

    # 1. Old home anchor links like ./#devices, ../#download, ../#linux, ../#logitech
    if resolved_path == "index.html" and frag in HOME_ANCHOR_ROUTES:
        target_stem, target_frag = HOME_ANCHOR_ROUTES[frag]
        target_site_root = f"{target_stem}.html"
        if target_frag:
            target_site_root = f"{target_site_root}#{target_frag}"
        target_site_root = _localize_target_for_lang(target_site_root, localized_lang)
        return _relative_or_same_page(page_rel_path, target_site_root)

    # 2. Legacy field-reports links with nested anchors (e.g. field-reports.html#g305)
    if resolved_path in FIELD_REPORT_SOURCES and frag:
        mapped_frag = FIELD_REPORT_ANCHORS.get(frag, frag)
        target_site_root = _localize_target_for_lang(f"guides.html#{mapped_frag}", localized_lang)
        return _relative_or_same_page(page_rel_path, target_site_root)

    # 3. Any path covered by redirect_map
    if resolved_path in redirect_map:
        target_site_root = _localize_target_for_lang(redirect_map[resolved_path], localized_lang)
        return _relative_or_same_page(page_rel_path, target_site_root)

    # 4. If remapping from a different source_rel_path (e.g. embedded de/ guide -> guides.html),
    # rebase remaining relative internal paths to page_rel_path
    if source_rel_path is not None and source_rel_path != page_rel_path:
        target_site_root = f"{resolved_path}#{frag}" if frag else resolved_path
        target_site_root = _localize_target_for_lang(target_site_root, localized_lang)
        return _relative_or_same_page(page_rel_path, target_site_root)

    return href


def remap_html_links(
    html_fragment: str,
    page_rel_path: str,
    redirect_map: dict[str, str],
    localized_lang: str | None = None,
    source_rel_path: str | None = None,
) -> str:
    """Remap all internal href attributes in an HTML fragment to avoid stale links."""

    def _replace(match: re.Match[str]) -> str:
        prefix, quote, value = match.group(1), match.group(2), match.group(3)
        new_val = _remap_single_href(
            value,
            page_rel_path,
            redirect_map,
            localized_lang=localized_lang,
            source_rel_path=source_rel_path,
        )
        return f"{prefix}{quote}{new_val}{quote}"

    return _HREF_ATTR_RE.sub(_replace, html_fragment)


def remap_usb_catalog_script(script_html: str, redirect_map: dict[str, str]) -> str:
    """Remap model page paths ('p') inside <script id='usb-catalog-data'> JSON."""
    m = re.match(
        r"^(<script\b[^>]*>)(.*)(</script>)$",
        script_html.strip(),
        flags=re.S | re.I,
    )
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


def render_sitemap_xml(canonical_paths: list[str], base_url: str = BASE_URL) -> str:
    """Emit canonical sitemap.xml for main pages, translations, and retained detail pages only."""
    root = base_url.rstrip("/")
    lines = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">',
    ]
    for rel in canonical_paths:
        if rel == "index.html":
            loc = f"{root}/"
        elif rel.endswith("/index.html"):
            loc = f"{root}/{rel[:-len('index.html')]}"
        else:
            loc = f"{root}/{rel}"
        lines.append(f"  <url><loc>{html.escape(loc)}</loc></url>")
    lines.append("</urlset>")
    return "\n".join(lines) + "\n"


def write_report(report_path: Path, plan: dict[str, Any], stats: dict[str, Any]) -> None:
    """Write the migration mapping report JSON outside the output directory."""
    report_path.parent.mkdir(parents=True, exist_ok=True)
    payload = {
        "summary": {
            "original_sitemap_urls": plan["original_sitemap_count"],
            "original_disk_html_files": plan["original_disk_html_count"],
            "flat_pages_emitted": len(plan["flat_pages"]["en"]) + len(plan["flat_pages"]["it"]),
            "preserved_testers": len(plan["preserved_testers"]),
            "preserved_localized_guides": len(plan["preserved_localized_guides"]),
            "embedded_localized_guides": len(plan.get("embedded_localized_guides", [])),
            "redirect_stubs_emitted": len(plan["redirects"]),
            "canonical_sitemap_urls": len(plan["canonical_sitemap_paths"]),
            "unmapped_count": len(plan["unmapped"]),
            **stats,
        },
        "flat_pages": plan["flat_pages"],
        "replaced_by_flat": plan["replaced_by_flat"],
        "preserved_testers": plan["preserved_testers"],
        "preserved_localized_guides": plan["preserved_localized_guides"],
        "embedded_localized_guides": plan.get("embedded_localized_guides", []),
        "home_anchor_routes": plan["home_anchor_routes"],
        "canonical_sitemap_paths": plan["canonical_sitemap_paths"],
        "redirects": plan["redirects"],
        "unmapped": plan["unmapped"],
    }
    report_path.write_text(
        json.dumps(payload, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
