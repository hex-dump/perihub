#!/usr/bin/env python3
"""Postprocess an existing built PeriHub site into a separate new essential output folder.

Usage:
    python site/essential/build.py /tmp/ph10after /tmp/ph11out
    python site/essential/build.py /tmp/ph10after /tmp/ph11out --report /tmp/ph11out-migration-report.json
"""

from __future__ import annotations

import argparse
import html as html_lib
import posixpath
import re
import shutil
import sys
from html.parser import HTMLParser
from pathlib import Path

ESSENTIAL_DIR = Path(__file__).resolve().parent
if str(ESSENTIAL_DIR) not in sys.path:
    sys.path.insert(0, str(ESSENTIAL_DIR))

import migration  # noqa: E402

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
_SVG_SPRITE_RE = re.compile(
    r'<svg\b[^>]*\bclass=["\'][^"\']*\bsprite\b[^"\']*["\'][^>]*>.*?</svg>',
    re.S | re.I,
)
_SCRIPT_TAG_RE = re.compile(r"<script\b[^>]*>.*?</script>", re.S | re.I)
_STYLE_TAG_RE = re.compile(r"<style\b[^>]*>.*?</style>", re.S | re.I)
_HTML_LANG_RE = re.compile(r'(<html\b[^>]*\blang=["\'])([^"\']*)(["\'])', re.I)
_ATTR_URL_RE = re.compile(r'(\b(?:href|src)\s*=\s*)(["\'])([^"\']+)\2', re.I)

_ROOT_RAW_DIRS = ("press", "screenshots", "assets")
_TESTER_DATA_SCRIPT_IDS = {"usb-catalog-data", "tool-strings", "usb-strings"}

_LOCALIZED_LANG_NAMES: dict[str, str] = {
    "de": "Deutsch",
    "es": "Español",
    "fr": "Français",
    "it": "Italiano",
    "pl": "Polski",
    "pt-br": "Português (Brasil)",
    "tr": "Türkçe",
    "zh": "简体中文",
}

_LOCALIZED_HREFLANG: dict[str, str] = {
    "de": "de",
    "es": "es",
    "fr": "fr",
    "it": "it",
    "pl": "pl",
    "pt-br": "pt-BR",
    "tr": "tr",
    "zh": "zh",
}

_CONTENT_LOCALIZED_SECTION_RE = re.compile(
    r"<h2>(?:Guides in other languages|Guide in altre lingue)</h2>\s*"
    r'<div class="directory">.*?</div>',
    re.S,
)


def _is_within(child: Path, parent: Path) -> bool:
    try:
        child.relative_to(parent)
        return True
    except ValueError:
        return False


def validate_paths(src: Path, dst: Path, report: Path) -> tuple[Path, Path, Path]:
    """Strictly validate src (read-only), dst (safe separate output), and report (outside dst/src)."""
    src_r = src.resolve()
    dst_r = dst.resolve()
    report_r = report.resolve()

    if not src_r.is_dir():
        raise ValueError(f"Input directory does not exist or is not a directory: {src_r}")
    for required in ("index.html", "sitemap.xml", "catalog-index.json"):
        if not (src_r / required).is_file():
            raise ValueError(f"Input directory missing required built-site file: {src_r / required}")

    repo_root = ESSENTIAL_DIR.parent.parent.resolve()
    cwd = Path.cwd().resolve()
    forbidden_exact = {
        Path("/"),
        Path("/tmp").resolve(),
        Path.home().resolve(),
        src_r,
        repo_root,
        cwd,
    }
    if dst_r in forbidden_exact:
        raise ValueError(f"Refusing unsafe output directory: {dst_r}")
    if _is_within(dst_r, src_r) or _is_within(src_r, dst_r):
        raise ValueError(f"Output directory must be separate from input: src={src_r}, dst={dst_r}")
    if _is_within(repo_root, dst_r) or _is_within(cwd, dst_r):
        raise ValueError(f"Refusing output directory that contains repo/cwd: {dst_r}")
    if dst_r.exists():
        if not dst_r.is_dir():
            raise ValueError(f"Output path exists and is not a directory: {dst_r}")
        if any(dst_r.iterdir()):
            raise ValueError(
                f"Refusing preexisting non-empty output directory: {dst_r}. "
                "Build into a fresh directory."
            )

    if _is_within(report_r, dst_r) or report_r == dst_r:
        raise ValueError(f"Migration report must be written OUTSIDE output directory: {report_r}")
    if _is_within(report_r, src_r) or report_r == src_r:
        raise ValueError(f"Migration report must not be written inside input directory: {report_r}")

    return src_r, dst_r, report_r


def copy_assets(src: Path, dst: Path) -> dict[str, int]:
    """Copy all needed assets from src and site/essential/ into dst root."""
    copied_src_files = 0
    copied_dir_files = 0
    copied_essential_files = 0

    # Copy all non-HTML root files from src except sitemap.xml (which we regenerate)
    for item in sorted(src.iterdir()):
        if not item.is_file():
            continue
        if item.suffix.lower() == ".html" or item.name == "sitemap.xml":
            continue
        shutil.copy2(item, dst / item.name)
        copied_src_files += 1

    # Copy original raw logo/press/screenshots (and assets if present)
    for dirname in _ROOT_RAW_DIRS:
        src_dir = src / dirname
        if src_dir.is_dir():
            dst_dir = dst / dirname
            shutil.copytree(src_dir, dst_dir, dirs_exist_ok=True)
            copied_dir_files += sum(1 for p in dst_dir.rglob("*") if p.is_file())

    # Copy essential/*.js and essential/*.css to output root
    for item in sorted(ESSENTIAL_DIR.iterdir()):
        if not item.is_file():
            continue
        if item.suffix.lower() in (".js", ".css"):
            shutil.copy2(item, dst / item.name)
            copied_essential_files += 1

    return {
        "copied_src_root_assets": copied_src_files,
        "copied_raw_dir_files": copied_dir_files,
        "copied_essential_assets": copied_essential_files,
    }


def _inject_before(html_doc: str, closing_tag: str, snippet: str) -> str:
    idx = html_doc.lower().rfind(closing_tag.lower())
    if idx == -1:
        return html_doc + "\n" + snippet
    return html_doc[:idx] + snippet + "\n" + html_doc[idx:]


def _inject_after_body_open(html_doc: str, snippet: str) -> str:
    m = re.search(r"<body\b[^>]*>", html_doc, re.I)
    if not m:
        return snippet + "\n" + html_doc
    pos = m.end()
    return html_doc[:pos] + "\n" + snippet + html_doc[pos:]


def _inject_stylesheet_first(html_doc: str, href: str) -> str:
    """Insert a <link rel='stylesheet'> before the first existing stylesheet (or before </head>)."""
    link_tag = f'  <link rel="stylesheet" href="{href}">'
    m = re.search(r'<link\b[^>]*\brel=["\']stylesheet["\'][^>]*>', html_doc, re.I)
    if m:
        return html_doc[: m.start()] + link_tag + "\n  " + html_doc[m.start() :]
    return _inject_before(html_doc, "</head>", link_tag)


def ensure_redirect_js(html_doc: str, depth: int) -> str:
    """Ensure shared redirect.js is included on the page without duplicating it."""
    if "redirect.js" in html_doc:
        return html_doc
    prefix = "../" * depth if depth > 0 else "./"
    tag = f'  <script src="{prefix}redirect.js" defer></script>'
    return _inject_before(html_doc, "</head>", tag)


def _rebase_depth0_to_depth1(fragment: str) -> str:
    """Rebase relative href/src attributes in wrapper HTML from depth 0 (root) to depth 1 (subdir)."""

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


def _rebase_wrapper_outside_main(html_doc: str) -> str:
    """Rebase depth-0 wrapper links/assets outside <main>...</main> to depth 1."""
    m = _MAIN_RE.search(html_doc)
    if not m:
        return _rebase_depth0_to_depth1(html_doc)
    before = _rebase_depth0_to_depth1(html_doc[: m.start()])
    inner = m.group(0)
    after = _rebase_depth0_to_depth1(html_doc[m.end() :])
    return before + inner + after


def _extract_head_metadata(orig_html: str) -> dict[str, str]:
    title_m = _TITLE_RE.search(orig_html)
    desc_m = _META_DESC_RE.search(orig_html)
    canon_m = _CANONICAL_RE.search(orig_html)
    return {
        "title": title_m.group(0) if title_m else "",
        "description": desc_m.group(0) if desc_m else "",
        "canonical": canon_m.group(0) if canon_m else "",
    }


def _apply_page_metadata(
    wrapped_doc: str,
    meta: dict[str, str],
    canonical_url: str,
    html_lang: str | None = None,
) -> str:
    doc = wrapped_doc
    if html_lang:
        doc = _HTML_LANG_RE.sub(rf"\g<1>{html_lang}\g<3>", doc, count=1)
    if meta["title"]:
        if _TITLE_RE.search(doc):
            doc = _TITLE_RE.sub(lambda _: meta["title"], doc, count=1)
        else:
            doc = _inject_before(doc, "</head>", f"  {meta['title']}")
    if meta["description"]:
        if _META_DESC_RE.search(doc):
            doc = _META_DESC_RE.sub(lambda _: meta["description"], doc, count=1)
        else:
            doc = _inject_before(doc, "</head>", f"  {meta['description']}")
    canon_tag = f'<link rel="canonical" href="{canonical_url}">'
    if _CANONICAL_RE.search(doc):
        doc = _CANONICAL_RE.sub(lambda _: canon_tag, doc, count=1)
    else:
        doc = _inject_before(doc, "</head>", f"  {canon_tag}")
    return doc


def _extract_extra_dependencies(
    orig_html: str,
    redirect_map: dict[str, str],
    include_tester_scripts: bool,
) -> dict[str, list[str]]:
    """Extract SVG sprite, inline styles, tester scripts, data scripts, and JSON-LD."""
    sprite_m = _SVG_SPRITE_RE.search(orig_html)
    sprite = [sprite_m.group(0)] if sprite_m else []
    styles = _STYLE_TAG_RE.findall(orig_html)

    head_scripts: list[str] = []
    body_scripts: list[str] = []

    for script in _SCRIPT_TAG_RE.findall(orig_html):
        open_tag = script.split(">", 1)[0]
        src_m = re.search(r'\bsrc=["\']([^"\']+)["\']', open_tag, re.I)
        type_m = re.search(r'\btype=["\']([^"\']+)["\']', open_tag, re.I)
        id_m = re.search(r'\bid=["\']([^"\']+)["\']', open_tag, re.I)

        script_type = (type_m.group(1).lower() if type_m else "").strip()
        script_id = (id_m.group(1) if id_m else "").strip()

        if script_type == "application/ld+json":
            head_scripts.append(script)
        elif script_id in _TESTER_DATA_SCRIPT_IDS:
            if script_id == "usb-catalog-data":
                body_scripts.append(migration.remap_usb_catalog_script(script, redirect_map))
            else:
                body_scripts.append(script)
        elif src_m and include_tester_scripts:
            src_val = src_m.group(1)
            base_name = posixpath.basename(src_val.split("?", 1)[0])
            # Skip old homepage/nav main.js; keep all tester JS modules
            if base_name != "main.js":
                head_scripts.append(script)

    return {
        "sprite": sprite,
        "styles": styles,
        "head_scripts": head_scripts,
        "body_scripts": body_scripts,
    }


def _merge_dependencies(
    wrapped_doc: str,
    deps: dict[str, list[str]],
    depth: int,
) -> str:
    doc = wrapped_doc
    prefix = "../" * depth if depth > 0 else "./"

    # Ensure legacy style.css is available for tester/guide components without overriding essential CSS
    if "style.css" not in doc:
        doc = _inject_stylesheet_first(doc, f"{prefix}style.css")

    for style_block in deps["styles"]:
        if style_block not in doc:
            doc = _inject_before(doc, "</head>", style_block)

    for sprite in deps["sprite"]:
        if 'class="sprite"' not in doc and "class='sprite'" not in doc:
            doc = _inject_after_body_open(doc, sprite)

    for script in deps["head_scripts"]:
        # Avoid duplicate external scripts
        src_m = re.search(r'\bsrc=["\']([^"\'?]+)', script, re.I)
        if src_m and posixpath.basename(src_m.group(1)) in doc:
            continue
        doc = _inject_before(doc, "</head>", f"  {script}")

    for script in deps["body_scripts"]:
        id_m = re.search(r'\bid=["\']([^"\']+)["\']', script, re.I)
        if id_m and f'id="{id_m.group(1)}"' in doc:
            continue
        doc = _inject_before(doc, "</body>", f"  {script}")

    return ensure_redirect_js(doc, depth=depth)


def rewrap_original_page(
    ui_mod: object,
    src: Path,
    rel_path: str,
    wrap_lang: str,
    nav_page: str,
    actual_lang: str,
    redirect_map: dict[str, str],
    base_url: str,
    include_tester_scripts: bool,
    rebase_wrapper: bool,
) -> str:
    """Rewrap an existing page's <main>...</main> using ui.wrap while preserving its dependencies."""
    orig_html = (src / rel_path).read_text(encoding="utf-8")
    main_m = _MAIN_RE.search(orig_html)
    if not main_m:
        raise ValueError(f"Original page missing <main> element: {src / rel_path}")

    inner = migration.remap_html_links(
        main_m.group(0),
        page_rel_path=rel_path,
        redirect_map=redirect_map,
        localized_lang=actual_lang if actual_lang == "it" else None,
    )

    wrapped = ui_mod.wrap(src, wrap_lang, nav_page, inner)
    if rebase_wrapper:
        wrapped = _rebase_wrapper_outside_main(wrapped)

    meta = _extract_head_metadata(orig_html)
    canonical_url = f"{base_url.rstrip('/')}/{rel_path}"
    wrapped = _apply_page_metadata(wrapped, meta, canonical_url, html_lang=actual_lang)

    deps = _extract_extra_dependencies(
        orig_html,
        redirect_map=redirect_map,
        include_tester_scripts=include_tester_scripts,
    )
    depth = len(Path(rel_path).parts) - 1
    return _merge_dependencies(wrapped, deps, depth=depth)


class _LocalizedGuideExtractor(HTMLParser):
    """Extract concise localized intro, how-to steps, capabilities, and limits without page shells."""

    SKIP_TAGS = {"script", "style", "svg", "nav", "header", "footer", "button", "figure", "picture"}
    SKIP_CLASSES = {
        "page-bar",
        "crumbs",
        "lang-switch",
        "lang-note",
        "get",
        "guide-get",
        "guide-toc",
        "brand-next",
        "copy-row",
        "visually-hidden",
        "mobile-note",
        "mac-note",
        "linux-choices",
        "store-option",
        "support-note",
        "board",
        "faq-col",
        "faq",
        "hero-aside",
        "shot",
    }
    VOID_TAGS = {
        "area",
        "base",
        "br",
        "col",
        "embed",
        "hr",
        "img",
        "input",
        "link",
        "meta",
        "param",
        "source",
        "track",
        "wbr",
    }
    ALLOWED_TAGS = {
        "p",
        "h2",
        "h3",
        "h4",
        "ul",
        "ol",
        "li",
        "dl",
        "dt",
        "dd",
        "a",
        "strong",
        "b",
        "em",
        "i",
        "code",
        "pre",
        "blockquote",
        "br",
        "hr",
    }

    def __init__(self) -> None:
        super().__init__(convert_charrefs=False)
        self.in_main = False
        self.skip_depth = 0
        self.in_h1 = False
        self.h1_parts: list[str] = []
        self.in_hero = False
        self.hero_depth = 0
        self.parts: list[str] = []
        self.tag_stack: list[str | None] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        attr_dict = {k: (v or "") for k, v in attrs}
        if tag == "main":
            self.in_main = True
            return
        if not self.in_main:
            return

        if self.skip_depth > 0:
            if tag not in self.VOID_TAGS:
                self.skip_depth += 1
            return

        classes = set(attr_dict.get("class", "").split())

        if tag == "section" and "alt-hero" in classes:
            self.in_hero = True
            self.hero_depth = 1
            self.tag_stack.append(None)
            return

        if self.in_hero:
            if tag == "h1":
                self.in_h1 = True
                return
            if tag not in self.VOID_TAGS:
                self.hero_depth += 1
            if tag in self.SKIP_TAGS or (classes & self.SKIP_CLASSES):
                if tag not in self.VOID_TAGS:
                    self.skip_depth = 1
                    self.hero_depth -= 1
                return
            # Inside alt-hero, only keep the short lead paragraph (and its inline children)
            if tag == "p" and "lead" in classes:
                self.parts.append("<p>")
                self.tag_stack.append("p")
                return
            if self.tag_stack and self.tag_stack[-1] is not None and tag in self.ALLOWED_TAGS:
                self._emit_allowed_start(tag, attr_dict)
                return
            if tag not in self.VOID_TAGS:
                self.tag_stack.append(None)
            return

        if tag in self.SKIP_TAGS or (classes & self.SKIP_CLASSES):
            if tag not in self.VOID_TAGS:
                self.skip_depth = 1
            return

        if tag not in self.ALLOWED_TAGS:
            if tag not in self.VOID_TAGS:
                self.tag_stack.append(None)
            return

        self._emit_allowed_start(tag, attr_dict)

    def _emit_allowed_start(self, tag: str, attr_dict: dict[str, str]) -> None:
        out_tag = tag
        if tag == "h2":
            out_tag = "h4"
        elif tag == "h3":
            out_tag = "h5"
        elif tag == "h4":
            out_tag = "h6"

        out_attrs: list[str] = []
        if out_tag == "a":
            href = attr_dict.get("href", "").strip()
            if href:
                out_attrs.append(f'href="{html_lib.escape(href, quote=True)}"')
        attr_str = (" " + " ".join(out_attrs)) if out_attrs else ""
        self.parts.append(f"<{out_tag}{attr_str}>")
        if out_tag not in self.VOID_TAGS:
            self.tag_stack.append(out_tag)

    def handle_endtag(self, tag: str) -> None:
        if tag == "main":
            self.in_main = False
            return
        if not self.in_main:
            return
        if self.skip_depth > 0:
            self.skip_depth -= 1
            return
        if tag == "h1" and self.in_h1:
            self.in_h1 = False
            return
        if tag in self.VOID_TAGS:
            return
        if self.in_hero:
            self.hero_depth -= 1
            if self.hero_depth <= 0:
                self.in_hero = False
                self.hero_depth = 0
        if self.tag_stack:
            out_tag = self.tag_stack.pop()
            if out_tag:
                self.parts.append(f"</{out_tag}>")

    def handle_data(self, data: str) -> None:
        if not self.in_main or self.skip_depth > 0:
            return
        if self.in_h1:
            self.h1_parts.append(data)
            return
        if self.in_hero and not (self.tag_stack and self.tag_stack[-1] is not None):
            return
        self.parts.append(data)

    def handle_entityref(self, name: str) -> None:
        if not self.in_main or self.skip_depth > 0:
            return
        if self.in_h1:
            self.h1_parts.append(f"&{name};")
            return
        if self.in_hero and not (self.tag_stack and self.tag_stack[-1] is not None):
            return
        self.parts.append(f"&{name};")

    def handle_charref(self, name: str) -> None:
        if not self.in_main or self.skip_depth > 0:
            return
        if self.in_h1:
            self.h1_parts.append(f"&#{name};")
            return
        if self.in_hero and not (self.tag_stack and self.tag_stack[-1] is not None):
            return
        self.parts.append(f"&#{name};")

    def title(self, fallback: str) -> str:
        raw = html_lib.unescape("".join(self.h1_parts))
        clean = re.sub(r"\s+", " ", raw).strip()
        return clean or fallback

    def prose(self) -> str:
        raw = "".join(self.parts)
        raw = re.sub(r"\n{3,}", "\n\n", raw).strip()
        return raw


def render_localized_guides_directory(
    src: Path,
    page_lang: str,
    page_rel_path: str,
    localized_guides: list[dict[str, str]],
    redirect_map: dict[str, str],
) -> str:
    """Render all 40 localized legacy landing pages inside a single collapsed language directory."""
    if not localized_guides:
        return ""

    lang_count = len({g["lang"] for g in localized_guides})
    guide_count = len(localized_guides)
    if page_lang == "it":
        summary_title = "Guide in altre lingue"
        summary_meta = f"{guide_count} guide · {lang_count} lingue"
    else:
        summary_title = "Guides in other languages"
        summary_meta = f"{guide_count} guides · {lang_count} languages"

    items: list[str] = []
    for guide in localized_guides:
        rel_path = guide["path"]
        g_lang = guide["lang"]
        g_stem = guide["stem"]
        anchor_id = guide["anchor_id"]
        src_file = src / rel_path
        if not src_file.is_file():
            continue

        raw_html = src_file.read_text(encoding="utf-8")
        extractor = _LocalizedGuideExtractor()
        extractor.feed(raw_html)
        extractor.close()

        title = extractor.title(fallback=g_stem.replace("-", " "))
        prose = extractor.prose()
        prose = migration.remap_html_links(
            prose,
            page_rel_path=page_rel_path,
            redirect_map=redirect_map,
            localized_lang="it" if page_lang == "it" else None,
            source_rel_path=rel_path,
        )

        hreflang = _LOCALIZED_HREFLANG.get(g_lang, g_lang)
        lang_name = _LOCALIZED_LANG_NAMES.get(g_lang, g_lang)
        items.append(
            f'<details id="{html_lib.escape(anchor_id, quote=True)}" '
            f'lang="{html_lib.escape(hreflang, quote=True)}">'
            f"<summary><strong>{html_lib.escape(title, quote=True)}</strong>"
            f"<span>{html_lib.escape(lang_name, quote=True)}</span></summary>"
            f'<div class="prose" lang="{html_lib.escape(hreflang, quote=True)}">{prose}</div>'
            "</details>"
        )

    inner_directory = '<div class="directory">\n' + "\n".join(items) + "\n</div>"
    return (
        '<div class="directory">\n'
        '<details id="localized-guides">\n'
        f"<summary><strong>{html_lib.escape(summary_title, quote=True)}</strong>"
        f"<span>{html_lib.escape(summary_meta, quote=True)}</span></summary>\n"
        f'<div class="prose">\n{inner_directory}\n</div>\n'
        "</details>\n"
        "</div>"
    )


def postprocess_guides_body(
    body: str,
    src: Path,
    page_lang: str,
    page_rel_path: str,
    localized_guides: list[dict[str, str]],
    redirect_map: dict[str, str],
) -> str:
    """Embed collapsed localized guides without duplicating content.py links, and remap internal links."""
    out = body
    if 'id="localized-guides"' not in out and localized_guides:
        loc_block = render_localized_guides_directory(
            src=src,
            page_lang=page_lang,
            page_rel_path=page_rel_path,
            localized_guides=localized_guides,
            redirect_map=redirect_map,
        )
        if _CONTENT_LOCALIZED_SECTION_RE.search(out):
            out = _CONTENT_LOCALIZED_SECTION_RE.sub(lambda _: loc_block, out, count=1)
        else:
            out = out.rstrip() + "\n" + loc_block

    return migration.remap_html_links(
        out,
        page_rel_path=page_rel_path,
        redirect_map=redirect_map,
        localized_lang="it" if page_lang == "it" else None,
    )


def build_site(
    src: Path,
    dst: Path,
    report_path: Path,
    base_url: str = migration.BASE_URL,
) -> dict[str, object]:
    """Run the complete essential site postprocess build."""
    src_r, dst_r, report_r = validate_paths(src, dst, report_path)

    # Coordinate contract: import ui, catalog, content from same essential/ dir
    import catalog  # noqa: E402
    import content  # noqa: E402
    import ui  # noqa: E402

    plan = migration.build_migration_plan(src_r, base_url=base_url)
    if plan["unmapped"]:
        raise RuntimeError(f"Unmapped original HTML pages found: {plan['unmapped']}")

    # Create fresh output directory (never delete preexisting files or touch src_r)
    dst_r.mkdir(parents=True, exist_ok=True)

    asset_stats = copy_assets(src_r, dst_r)
    redirect_map: dict[str, str] = plan["redirects"]
    embedded_localized_guides: list[dict[str, str]] = plan["embedded_localized_guides"]

    # 1. Emit 10 flat pages for EN (root) and IT (it/)
    for lang in migration.LANGS:
        out_dir = dst_r if lang == "en" else dst_r / "it"
        out_dir.mkdir(parents=True, exist_ok=True)
        depth = 0 if lang == "en" else 1
        for page in migration.FLAT_PAGES:
            page_rel = f"{page}.html" if lang == "en" else f"it/{page}.html"
            if page == "index":
                body = ui.home(src_r, lang)
            elif page == "devices":
                body = catalog.render(src_r, lang)
            else:
                body = content.render(src_r, lang, page)
                if page == "guides":
                    body = postprocess_guides_body(
                        body=body,
                        src=src_r,
                        page_lang=lang,
                        page_rel_path=page_rel,
                        localized_guides=embedded_localized_guides,
                        redirect_map=redirect_map,
                    )
                else:
                    body = migration.remap_html_links(
                        body,
                        page_rel_path=page_rel,
                        redirect_map=redirect_map,
                        localized_lang="it" if lang == "it" else None,
                    )
            doc = ui.wrap(src_r, lang, page, body)
            doc = ensure_redirect_js(doc, depth=depth)
            (out_dir / f"{page}.html").write_text(doc, encoding="utf-8")

    # 2. Preserve 4 existing browser tester/lookup pages at root
    for stem in migration.TESTER_STEMS:
        rel_path = f"{stem}.html"
        doc = rewrap_original_page(
            ui_mod=ui,
            src=src_r,
            rel_path=rel_path,
            wrap_lang="en",
            nav_page=stem,
            actual_lang="en",
            redirect_map=redirect_map,
            base_url=base_url,
            include_tester_scripts=True,
            rebase_wrapper=False,
        )
        (dst_r / rel_path).write_text(doc, encoding="utf-8")

    # 3. Emit HTML compatibility redirect stubs (includes the 40 localized guide paths)
    for old_rel_path, target_site_root in redirect_map.items():
        stub_html = migration.render_redirect_html(old_rel_path, target_site_root, base_url=base_url)
        out_file = dst_r / old_rel_path
        out_file.parent.mkdir(parents=True, exist_ok=True)
        out_file.write_text(stub_html, encoding="utf-8")

    # 4. Emit canonical sitemap.xml (10 EN + 10 IT + 4 testers; no redirect stubs)
    sitemap_xml = migration.render_sitemap_xml(plan["canonical_sitemap_paths"], base_url=base_url)
    (dst_r / "sitemap.xml").write_text(sitemap_xml, encoding="utf-8")

    # 5. Write migration report OUTSIDE output
    migration.write_report(report_r, plan, asset_stats)

    return {
        "src": str(src_r),
        "dst": str(dst_r),
        "report": str(report_r),
        "flat_pages": len(migration.FLAT_PAGES) * len(migration.LANGS),
        "testers": len(migration.TESTER_STEMS),
        "localized_guides": 0,
        "embedded_localized_guides": len(embedded_localized_guides),
        "redirects": len(redirect_map),
        "canonical_sitemap_urls": len(plan["canonical_sitemap_paths"]),
        **asset_stats,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Postprocess a built PeriHub site into the essential flat-page layout."
    )
    parser.add_argument("src", type=Path, help="Existing built site directory (read-only).")
    parser.add_argument("dst", type=Path, help="Separate new output directory.")
    parser.add_argument(
        "--report",
        type=Path,
        default=None,
        help="Path for migration report JSON (must be outside dst; defaults to <dst>-migration-report.json).",
    )
    parser.add_argument(
        "--base-url",
        default=migration.BASE_URL,
        help=f"Canonical site base URL (default: {migration.BASE_URL}).",
    )
    args = parser.parse_args(argv)
    report_path = args.report or (args.dst.resolve().parent / f"{args.dst.resolve().name}-migration-report.json")
    summary = build_site(args.src, args.dst, report_path, base_url=args.base_url)
    print(
        "Built essential site: "
        f"{summary['flat_pages']} flat pages, "
        f"{summary['testers']} testers, "
        f"{summary['embedded_localized_guides']} embedded localized guides, "
        f"{summary['redirects']} redirects, "
        f"{summary['canonical_sitemap_urls']} canonical sitemap URLs -> {summary['dst']} "
        f"(report: {summary['report']})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
