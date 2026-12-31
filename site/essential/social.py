"""Postprocessor that adds per-page social cards and homepage SoftwareApplication JSON-LD."""

from __future__ import annotations

import html
import json
import re
from html.parser import HTMLParser
from pathlib import Path

SITE_ORIGIN = "https://perihub.eu"
SITE_NAME = "PeriHub"
SOCIAL_IMAGE_URL = f"{SITE_ORIGIN}/social-preview.png?v=3"
DOWNLOAD_URL = "https://github.com/hex-dump/perihub/releases/latest"
LICENSE_URL = "https://opensource.org/licenses/MIT"

OG_LOCALES: dict[str, str] = {
    "en": "en_US",
    "it": "it_IT",
    "de": "de_DE",
    "pl": "pl_PL",
    "es": "es_ES",
    "fr": "fr_FR",
    "pt-br": "pt_BR",
    "tr": "tr_TR",
    "zh": "zh_CN",
}

_HEAD_CLOSE_RE = re.compile(r"</head>", re.I)
_RELEASE_URL_RE = re.compile(
    r"https://github\.com/hex-dump/perihub/releases/download/(v?[0-9][0-9A-Za-z._-]*)/"
)
_EH_VER_RE = re.compile(
    r'<a\b[^>]*\bclass=["\'][^"\']*\beh-ver\b[^"\']*["\'][^>]*>\s*(v?[0-9][0-9A-Za-z._-]*)\s*</a>',
    re.I,
)

_HOME_FALLBACK_DESC = {
    "en": "Free and open-source app to configure gaming mice and keyboards on Windows and Linux.",
    "it": "App gratuita e open source per configurare mouse e tastiere su Windows e Linux.",
}


class _HeadParser(HTMLParser):
    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.in_head = False
        self.in_title = False
        self.in_ld_json = False
        self.lang = "en"
        self.title_parts: list[str] = []
        self.description = ""
        self.canonical = ""
        self.is_redirect = False
        self.existing_og: set[str] = set()
        self.has_twitter_card = False
        self.has_software_app = False
        self.alternates: list[str] = []
        self._ld_parts: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        t = tag.lower()
        attr_map = {k.lower(): (v or "") for k, v in attrs}
        if t == "html":
            lang = attr_map.get("lang", "").strip()
            if lang:
                self.lang = lang
        elif t == "head":
            self.in_head = True
        elif not self.in_head:
            return
        elif t == "title":
            self.in_title = True
        elif t == "meta":
            http_equiv = attr_map.get("http-equiv", "").strip().lower()
            if http_equiv == "refresh":
                self.is_redirect = True
            name = attr_map.get("name", "").strip().lower()
            prop = attr_map.get("property", "").strip().lower()
            content = attr_map.get("content", "").strip()
            if name == "description" and content and not self.description:
                self.description = content
            elif name == "twitter:card":
                self.has_twitter_card = True
            if prop.startswith("og:"):
                self.existing_og.add(prop)
        elif t == "link":
            rel = {part.lower() for part in attr_map.get("rel", "").split()}
            href = attr_map.get("href", "").strip()
            if "canonical" in rel and href and not self.canonical:
                self.canonical = href
            elif "alternate" in rel:
                hreflang = attr_map.get("hreflang", "").strip()
                if hreflang and hreflang.lower() != "x-default":
                    self.alternates.append(hreflang)
        elif t == "script":
            if attr_map.get("type", "").strip().lower() == "application/ld+json":
                self.in_ld_json = True
                self._ld_parts = []

    def handle_endtag(self, tag: str) -> None:
        t = tag.lower()
        if t == "head":
            self.in_head = False
        elif t == "title":
            self.in_title = False
        elif t == "script" and self.in_ld_json:
            self.in_ld_json = False
            raw = "".join(self._ld_parts).strip()
            try:
                data = json.loads(raw)
            except (ValueError, TypeError):
                return
            items = data if isinstance(data, list) else [data]
            if any(isinstance(x, dict) and x.get("@type") == "SoftwareApplication" for x in items):
                self.has_software_app = True

    def handle_data(self, data: str) -> None:
        if self.in_title:
            self.title_parts.append(data)
        elif self.in_ld_json:
            self._ld_parts.append(data)

    @property
    def title(self) -> str:
        return "".join(self.title_parts).strip()


def _og_locale(lang: str) -> str:
    norm = lang.strip().lower()
    if norm in OG_LOCALES:
        return OG_LOCALES[norm]
    base = norm.split("-", 1)[0]
    if base in OG_LOCALES:
        return OG_LOCALES[base]
    return "en_US"


def _fallback_url(rel_posix: str) -> str:
    if rel_posix == "index.html":
        return f"{SITE_ORIGIN}/"
    if rel_posix.endswith("/index.html"):
        return f"{SITE_ORIGIN}/{rel_posix[:-10]}"
    return f"{SITE_ORIGIN}/{rel_posix}"


def _detect_release_tag(site_dir: Path) -> str | None:
    candidates = ("index.html", "it/index.html", "download.html", "it/download.html")
    texts: list[str] = []
    for rel in candidates:
        path = site_dir / rel
        if path.is_file():
            text = path.read_text("utf-8")
            m = _RELEASE_URL_RE.search(text)
            if m:
                return m.group(1)
            texts.append(text)
    for text in texts:
        m = _EH_VER_RE.search(text)
        if m:
            return m.group(1)
    return None


def _software_app_ld_json(
    lang: str,
    url: str,
    description: str,
    release_tag: str | None,
) -> str:
    short_lang = "it" if lang.lower().startswith("it") else "en"
    payload: dict[str, object] = {
        "@context": "https://schema.org",
        "@type": "SoftwareApplication",
        "name": SITE_NAME,
        "description": description or _HOME_FALLBACK_DESC[short_lang],
        "url": url,
        "image": SOCIAL_IMAGE_URL,
        "inLanguage": short_lang,
        "applicationCategory": "UtilitiesApplication",
        "operatingSystem": "Windows, Linux",
        "downloadUrl": DOWNLOAD_URL,
        "license": LICENSE_URL,
        "isAccessibleForFree": True,
        "offers": {
            "@type": "Offer",
            "price": "0",
            "priceCurrency": "USD",
        },
    }
    if release_tag:
        payload["softwareVersion"] = release_tag
    rendered = json.dumps(payload, ensure_ascii=False, indent=2).replace("</", "<\\/")
    indented = "\n".join(f"  {line}" for line in rendered.splitlines())
    return f'  <script type="application/ld+json">\n{indented}\n  </script>\n'


def _build_social_tags(info: _HeadParser, rel_posix: str) -> str:
    url = info.canonical or _fallback_url(rel_posix)
    locale = _og_locale(info.lang)
    lines: list[str] = []

    def add_og(prop: str, value: str) -> None:
        if prop not in info.existing_og and value:
            lines.append(f'  <meta property="{prop}" content="{html.escape(value, quote=True)}">\n')

    add_og("og:type", "website")
    add_og("og:site_name", SITE_NAME)
    add_og("og:locale", locale)
    if "og:locale:alternate" not in info.existing_og:
        seen_locales = {locale}
        for alt in info.alternates:
            alt_loc = _og_locale(alt)
            if alt_loc not in seen_locales:
                seen_locales.add(alt_loc)
                lines.append(
                    f'  <meta property="og:locale:alternate" content="{html.escape(alt_loc, quote=True)}">\n'
                )
    add_og("og:title", info.title)
    add_og("og:description", info.description)
    add_og("og:url", url)
    add_og("og:image", SOCIAL_IMAGE_URL)

    if not info.has_twitter_card:
        lines.append('  <meta name="twitter:card" content="summary_large_image">\n')

    return "".join(lines)


def apply(stage_dir: Path) -> int:
    """Add social card meta tags to all non-redirect HTML pages and homepage JSON-LD."""
    root = Path(stage_dir)
    release_tag = _detect_release_tag(root)
    updated = 0

    for html_path in sorted(root.rglob("*.html")):
        if not html_path.is_file() or html_path.is_symlink():
            continue
        text = html_path.read_text("utf-8")
        if not _HEAD_CLOSE_RE.search(text):
            continue

        parser = _HeadParser()
        parser.feed(text)
        parser.close()

        if parser.is_redirect:
            continue

        rel_posix = html_path.relative_to(root).as_posix()
        inject = _build_social_tags(parser, rel_posix)

        if rel_posix in {"index.html", "it/index.html"} and not parser.has_software_app:
            url = parser.canonical or _fallback_url(rel_posix)
            inject += _software_app_ld_json(parser.lang, url, parser.description, release_tag)

        if not inject:
            continue

        new_text = _HEAD_CLOSE_RE.sub(lambda m: inject + m.group(0), text, count=1)
        if new_text != text:
            html_path.write_text(new_text, "utf-8")
            updated += 1

    return updated
