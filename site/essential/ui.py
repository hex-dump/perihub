"""Essential UI renderer and page shell for PeriHub."""

from __future__ import annotations

import html
import json
import re
from pathlib import Path

SITE_ORIGIN = "https://perihub.eu"
GITHUB_REPO = "https://github.com/hex-dump/perihub"

MAIN_PAGES = (
    "index",
    "devices",
    "tools",
    "guides",
    "download",
    "changelog",
    "contribute",
    "support",
    "press",
    "privacy",
)

TOOL_PAGES = frozenset(
    {
        "keyboard-tester",
        "mouse-button-tester",
        "mouse-polling-rate-tester",
        "usb-id-lookup",
    }
)

LEGACY_GUIDE_EN_TO_IT = {
    "corsair-icue-alternative": "alternativa-corsair-icue",
    "g-hub-alternative": "alternativa-g-hub",
    "logitech-gaming-software-alternative": "alternativa-logitech-gaming-software",
    "razer-synapse-alternative": "alternativa-razer-synapse",
    "steelseries-gg-alternative": "alternativa-steelseries-gg",
}
LEGACY_GUIDE_IT_TO_EN = {v: k for k, v in LEGACY_GUIDE_EN_TO_IT.items()}

PAGE_META = {
    "en": {
        "index": (
            "PeriHub — One app for your peripherals",
            "Set DPI, remap buttons and adjust lighting on mice and keyboards from different brands. Free and open source.",
            "",
            "",
        ),
        "devices": (
            "Devices — PeriHub",
            "Find your model and check which settings you can change.",
            "Devices",
            "Find your model and check which settings you can change.",
        ),
        "tools": (
            "Tools — PeriHub",
            "Browser diagnostics for keys, mouse buttons, polling rate and USB IDs.",
            "Tools",
            "Browser diagnostics for keys, mouse buttons, polling rate and USB IDs.",
        ),
        "guides": (
            "Guides — PeriHub",
            "Practical notes on onboard memory, Linux setup and switching from vendor software.",
            "Guides",
            "Practical notes on onboard memory, Linux setup and switching from vendor software.",
        ),
        "download": (
            "Download — PeriHub",
            "Installers and packages for Windows and Linux, built directly from source.",
            "Download",
            "Installers and packages for Windows and Linux, built directly from source.",
        ),
        "changelog": (
            "Changelog — PeriHub",
            "Release history, newly supported hardware and protocol fixes.",
            "Changelog",
            "Release history, newly supported hardware and protocol fixes.",
        ),
        "contribute": (
            "Contribute — PeriHub",
            "Help confirm device behaviour, share USB captures or submit a patch.",
            "Contribute",
            "Help confirm device behaviour, share USB captures or submit a patch.",
        ),
        "support": (
            "Support — PeriHub",
            "Support PeriHub development with an optional donation or by helping test devices.",
            "Support",
            "",
        ),
        "press": (
            "Press — PeriHub",
            "Project overview, screenshots and reference links for articles and reviews.",
            "Press",
            "Project overview, screenshots and reference links for articles and reviews.",
        ),
        "privacy": (
            "Privacy — PeriHub",
            "How PeriHub handles settings, updates and reports you choose to share.",
            "Privacy",
            "How PeriHub handles settings, updates and reports you choose to share.",
        ),
    },
    "it": {
        "index": (
            "PeriHub — Una sola app per le tue periferiche",
            "Configura mouse e tastiere di marche diverse. Regola DPI, tasti e luci con PeriHub, gratis e open source.",
            "",
            "",
        ),
        "devices": (
            "Dispositivi — PeriHub",
            "Cerca il tuo modello e verifica quali impostazioni puoi modificare.",
            "Dispositivi",
            "Cerca il tuo modello e verifica quali impostazioni puoi modificare.",
        ),
        "tools": (
            "Strumenti — PeriHub",
            "Strumenti nel browser per testare tasti, pulsanti del mouse, polling rate e ID USB.",
            "Strumenti",
            "Strumenti nel browser per testare tasti, pulsanti del mouse, polling rate e ID USB.",
        ),
        "guides": (
            "Guide — PeriHub",
            "Note pratiche su memoria interna, configurazione Linux e alternative ai software ufficiali.",
            "Guide",
            "Note pratiche su memoria interna, configurazione Linux e alternative ai software ufficiali.",
        ),
        "download": (
            "Scarica — PeriHub",
            "Installer e pacchetti per Windows e Linux, compilati direttamente dal codice sorgente.",
            "Scarica",
            "Installer e pacchetti per Windows e Linux, compilati direttamente dal codice sorgente.",
        ),
        "changelog": (
            "Novità — PeriHub",
            "Cronologia delle versioni, nuovo hardware supportato e correzioni ai protocolli.",
            "Novità",
            "Cronologia delle versioni, nuovo hardware supportato e correzioni ai protocolli.",
        ),
        "contribute": (
            "Contribuisci — PeriHub",
            "Aiuta a verificare il comportamento dei dispositivi, condividi catture USB o invia una modifica.",
            "Contribuisci",
            "Aiuta a verificare il comportamento dei dispositivi, condividi catture USB o invia una modifica.",
        ),
        "support": (
            "Sostieni — PeriHub",
            "Sostieni lo sviluppo di PeriHub con una donazione facoltativa o aiutando a testare i dispositivi.",
            "Sostieni",
            "",
        ),
        "press": (
            "Stampa — PeriHub",
            "Panoramica del progetto, schermate e riferimenti per articoli e recensioni.",
            "Stampa",
            "Panoramica del progetto, schermate e riferimenti per articoli e recensioni.",
        ),
        "privacy": (
            "Privacy — PeriHub",
            "Come PeriHub gestisce le impostazioni, gli aggiornamenti e i report che scegli di condividere.",
            "Privacy",
            "Come PeriHub gestisce le impostazioni, gli aggiornamenti e i report che scegli di condividere.",
        ),
    },
}

STRINGS = {
    "en": {
        "skip": "Skip to content",
        "nav_label": "Primary navigation",
        "footer_nav_label": "Site directory",
        "lang_label": "Language",
        "menu": "Menu",
        "nav": {
            "index": "Home",
            "devices": "Devices",
            "tools": "Tools",
            "guides": "Guides",
            "download": "Download",
            "changelog": "Changelog",
            "contribute": "Contribute",
            "support": "Support",
            "press": "Press",
            "privacy": "Privacy",
        },
        "platforms": "Windows & Linux",
        "hero_l1": "Your peripherals.",
        "hero_l2": "One app",
        "hero_lead": "Set DPI, remap buttons and adjust lighting on mice and keyboards from different brands. Free and open source.",
        "dl_win": "Download .exe",
        "dl_linux": "Download for Linux",
        "dl_mobile": "Download",
        "github": "View on GitHub",
        "desk_alt": "Mechanical keyboard and wireless gaming mouse on a dark desk",
        "lookup_region": "Device compatibility lookup",
        "lookup_label": "Check your device",
        "lookup_placeholder": "Model or USB ID",
        "lookup_btn": "Check",
        "lookup_examples": "Examples",
        "showcase_region": "Application interface preview",
        "tabs_label": "Application views",
        "tabs": [
            (
                "dpi",
                "DPI",
                "screenshots/mouse-dpi.webp",
                "screenshots/mouse-dpi.png",
                "PeriHub DPI and polling rate controls for the Logitech G502 HERO",
                "Logitech G502 HERO — Saved DPI settings stay on the mouse after you close PeriHub.",
            ),
            (
                "buttons",
                "Buttons",
                "screenshots/mouse-buttons.webp",
                "screenshots/mouse-buttons.png",
                "PeriHub button remapping view for the Logitech G502 HERO",
                "Logitech G502 HERO — Button remapping",
            ),
            (
                "lighting",
                "Lighting",
                "screenshots/keyboard-lighting.webp",
                "screenshots/keyboard-lighting.png",
                "PeriHub lighting controls for the SteelSeries Apex 3 TKL",
                "SteelSeries Apex 3 TKL — Static colours last until power is cut. Animated effects need PeriHub running.",
            ),
        ],
        "col1_h": "Local profiles.",
        "col1_p": "Configure your peripherals with no account and no telemetry. On compatible models you can save profiles directly to the device.",
        "col2_h": "Tried PeriHub?",
        "col2_p": "A test on your mouse or keyboard helps us see which features we can confirm.",
        "col2_link": "Send a report",
        "footer_note": "Free and open source for Windows and Linux.",
    },
    "it": {
        "skip": "Vai al contenuto",
        "nav_label": "Navigazione principale",
        "footer_nav_label": "Mappa del sito",
        "lang_label": "Lingua",
        "menu": "Menu",
        "nav": {
            "index": "Home",
            "devices": "Dispositivi",
            "tools": "Strumenti",
            "guides": "Guide",
            "download": "Scarica",
            "changelog": "Novità",
            "contribute": "Contribuisci",
            "support": "Sostieni",
            "press": "Stampa",
            "privacy": "Privacy",
        },
        "platforms": "Windows e Linux",
        "hero_l1": "Le tue periferiche.",
        "hero_l2": "Una sola app",
        "hero_lead": "Configura mouse e tastiere di marche diverse. Regola DPI, tasti e luci con PeriHub, gratis e open source.",
        "dl_win": "Scarica .exe",
        "dl_linux": "Scarica per Linux",
        "dl_mobile": "Scarica",
        "github": "Vedi su GitHub",
        "desk_alt": "Tastiera meccanica e mouse wireless da gioco su sfondo nero",
        "lookup_region": "Verifica compatibilità dispositivo",
        "lookup_label": "Verifica il tuo dispositivo",
        "lookup_placeholder": "Modello o ID USB",
        "lookup_btn": "Cerca",
        "lookup_examples": "Esempi",
        "showcase_region": "Anteprima dell'interfaccia dell'app",
        "tabs_label": "Schermate dell'applicazione",
        "tabs": [
            (
                "dpi",
                "DPI",
                "screenshots/mouse-dpi.webp",
                "screenshots/mouse-dpi.png",
                "Controlli DPI e polling rate di PeriHub per Logitech G502 HERO",
                "Logitech G502 HERO — I DPI salvati restano nel mouse anche quando chiudi PeriHub.",
            ),
            (
                "buttons",
                "Tasti",
                "screenshots/mouse-buttons.webp",
                "screenshots/mouse-buttons.png",
                "Rimappatura dei tasti in PeriHub per Logitech G502 HERO",
                "Logitech G502 HERO — Rimappatura dei tasti",
            ),
            (
                "lighting",
                "Illuminazione",
                "screenshots/keyboard-lighting.webp",
                "screenshots/keyboard-lighting.png",
                "Controlli illuminazione di PeriHub per SteelSeries Apex 3 TKL",
                "SteelSeries Apex 3 TKL — I colori fissi restano fino a quando togli alimentazione. Per gli effetti animati serve PeriHub aperto.",
            ),
        ],
        "col1_h": "Profili locali.",
        "col1_p": "Configura le periferiche senza account e senza telemetria. Sui modelli compatibili puoi salvare il profilo direttamente nel dispositivo.",
        "col2_h": "Hai provato PeriHub?",
        "col2_p": "Un test sul tuo mouse o sulla tua tastiera ci aiuta a capire quali funzioni possiamo confermare.",
        "col2_link": "Invia un report",
        "footer_note": "Gratis e open source per Windows e Linux.",
    },
}

_DOWN_ARROW_SVG = (
    '<svg class="eh-ico eh-ico-down" width="13" height="13" viewBox="0 0 16 16" '
    'fill="none" aria-hidden="true" focusable="false">'
    '<path d="M8 2.5v9M4 8l4 4 4-4" stroke="currentColor" stroke-width="1.75" '
    'stroke-linecap="square" stroke-linejoin="miter"/></svg>'
)

_EXT_ARROW_SVG = (
    '<svg class="eh-ico eh-ico-ext" width="13" height="13" viewBox="0 0 16 16" '
    'fill="none" aria-hidden="true" focusable="false">'
    '<path d="M4.5 11.5 11.5 4.5M6 4.5h5.5V10" stroke="currentColor" stroke-width="1.6" '
    'stroke-linecap="square" stroke-linejoin="miter"/></svg>'
)


def _norm_lang(lang: str) -> str:
    return "it" if (lang or "").lower().startswith("it") else "en"


def _norm_stem(page: str) -> str:
    stem = (page or "index").strip().lstrip("./")
    if stem.startswith("it/"):
        stem = stem[3:]
    if stem.endswith(".html"):
        stem = stem[:-5]
    return stem or "index"


def _extract_release_info(src: Path) -> tuple[str, str]:
    """Read version string (e.g. 'v0.20.0') and direct Windows .exe URL from src/index.html."""
    version = "v0.20.0"
    exe_url = f"{GITHUB_REPO}/releases/latest"
    index_path = Path(src) / "index.html"
    if not index_path.is_file():
        return version, exe_url
    try:
        text = index_path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return version, exe_url

    m_exe = re.search(
        r'href="(https://github\.com/hex-dump/perihub/releases/download/[^"\s]+\.exe)"',
        text,
    )
    if m_exe:
        exe_url = m_exe.group(1)

    m_ver = re.search(r'"softwareVersion"\s*:\s*"([^"]+)"', text)
    if m_ver:
        raw_v = m_ver.group(1).strip()
        version = raw_v if raw_v.startswith("v") else f"v{raw_v}"
    else:
        m_tag = re.search(r"/releases/download/(v[0-9][0-9A-Za-z._-]*)/", text)
        if m_tag:
            version = m_tag.group(1)
    return version, exe_url


def _extract_brand_count(src: Path) -> int:
    """Read counts.brands from src/catalog-index.json (returns 0 if unavailable)."""
    ci_path = Path(src) / "catalog-index.json"
    if not ci_path.is_file():
        return 0
    try:
        data = json.loads(ci_path.read_text(encoding="utf-8"))
        return int(data.get("counts", {}).get("brands", 0))
    except (OSError, ValueError, TypeError, AttributeError):
        return 0


def _format_brands_line(lang: str, brand_count: int) -> str:
    featured = "Logitech, SteelSeries, Razer, Corsair"
    others = brand_count - 4
    if others <= 0:
        return featured
    if lang == "it":
        noun = "altro marchio" if others == 1 else "altri marchi"
        return f"{featured} e {others} {noun}"
    noun = "other brand" if others == 1 else "other brands"
    return f"{featured} and {others} {noun}"


def _escape(text: str) -> str:
    return html.escape(text, quote=True)


def _page_href(stem: str) -> str:
    return "index.html" if stem == "index" else f"{stem}.html"


def _lang_switch_hrefs(lang: str, stem: str) -> tuple[str, str, str | None, str | None]:
    """Return (en_href, it_href, en_canonical, it_canonical) for a given page."""
    if stem in MAIN_PAGES:
        en_file = _page_href(stem)
        it_file = _page_href(stem)
        en_can = f"{SITE_ORIGIN}/" if stem == "index" else f"{SITE_ORIGIN}/{en_file}"
        it_can = f"{SITE_ORIGIN}/it/" if stem == "index" else f"{SITE_ORIGIN}/it/{it_file}"
        if lang == "it":
            return f"../{en_file}", it_file, en_can, it_can
        return en_file, f"it/{it_file}", en_can, it_can

    if lang == "it":
        en_stem = LEGACY_GUIDE_IT_TO_EN.get(stem)
        if en_stem:
            return (
                f"../{en_stem}.html",
                f"{stem}.html",
                f"{SITE_ORIGIN}/{en_stem}.html",
                f"{SITE_ORIGIN}/it/{stem}.html",
            )
        return "../guides.html", f"{stem}.html", None, f"{SITE_ORIGIN}/it/{stem}.html"

    # lang == "en", non-main page
    if stem in LEGACY_GUIDE_EN_TO_IT:
        it_stem = LEGACY_GUIDE_EN_TO_IT[stem]
        return (
            f"{stem}.html",
            f"it/{it_stem}.html",
            f"{SITE_ORIGIN}/{stem}.html",
            f"{SITE_ORIGIN}/it/{it_stem}.html",
        )
    if stem in TOOL_PAGES:
        return f"{stem}.html", "it/tools.html", f"{SITE_ORIGIN}/{stem}.html", None
    return f"{stem}.html", "it/guides.html", f"{SITE_ORIGIN}/{stem}.html", None


def _active_nav_key(stem: str) -> str:
    if stem in ("devices", "tools", "guides", "support", "download", "index"):
        return stem
    if stem in TOOL_PAGES:
        return "tools"
    if stem not in MAIN_PAGES:
        return "guides"
    return ""


def _render_header(lang: str, stem: str, prefix: str) -> str:
    s = STRINGS[lang]
    nav = s["nav"]
    active = _active_nav_key(stem)
    en_href, it_href, _, _ = _lang_switch_hrefs(lang, stem)

    def nav_link(key: str) -> str:
        cur = ' aria-current="page"' if active == key else ""
        return f'<a class="eh-nav-link" href="{_page_href(key)}"{cur}>{_escape(nav[key])}</a>'

    center_links = "".join(nav_link(k) for k in ("devices", "tools", "guides", "support"))
    logo_cur = ' aria-current="page"' if active == "index" else ""
    dl_cur = ' aria-current="page"' if active == "download" else ""

    en_switch = (
        '<span class="eh-lang-cur" aria-current="true">EN</span>'
        if lang == "en"
        else f'<a class="eh-lang-link" href="{_escape(en_href)}" hreflang="en" lang="en">EN</a>'
    )
    it_switch = (
        '<span class="eh-lang-cur" aria-current="true">IT</span>'
        if lang == "it"
        else f'<a class="eh-lang-link" href="{_escape(it_href)}" hreflang="it" lang="it">IT</a>'
    )

    mobile_links = "".join(
        f'<li><a href="{_page_href(k)}"{" aria-current=\"page\"" if active == k else ""}>{_escape(nav[k])}</a></li>'
        for k in ("devices", "tools", "guides", "support", "download")
    )

    return (
        f'<a class="eh-skip" href="#main">{_escape(s["skip"])}</a>\n'
        f'<header class="eh-header">\n'
        f'  <div class="eh-wrap eh-header-bar">\n'
        f'    <a class="eh-brand" href="index.html"{logo_cur}>'
        f'<img src="{prefix}icon.png" width="32" height="32" alt="">'
        f'<span>PeriHub</span></a>\n'
        f'    <nav class="eh-nav" aria-label="{_escape(s["nav_label"])}">{center_links}</nav>\n'
        f'    <div class="eh-header-right">\n'
        f'      <div class="eh-lang" role="group" aria-label="{_escape(s["lang_label"])}">'
        f'{en_switch}<span class="eh-lang-sep" aria-hidden="true">/</span>{it_switch}</div>\n'
        f'      <a class="eh-dl-link" href="download.html"{dl_cur}>'
        f'<span>{_escape(nav["download"])}</span>{_DOWN_ARROW_SVG}</a>\n'
        f'      <details class="eh-mobile">\n'
        f'        <summary class="eh-mobile-btn">{_escape(s["menu"])}</summary>\n'
        f'        <nav class="eh-mobile-panel" aria-label="{_escape(s["nav_label"])}">\n'
        f'          <ul>{mobile_links}</ul>\n'
        f'          <div class="eh-mobile-lang" role="group" aria-label="{_escape(s["lang_label"])}">{en_switch}<span class="eh-lang-sep" aria-hidden="true">/</span>{it_switch}</div>\n'
        f'        </nav>\n'
        f'      </details>\n'
        f'    </div>\n'
        f'  </div>\n'
        f'</header>\n'
    )


def _render_footer(lang: str, stem: str, prefix: str) -> str:
    s = STRINGS[lang]
    nav = s["nav"]
    items = "".join(
        f'<li><a href="{_page_href(k)}"{" aria-current=\"page\"" if stem == k else ""}>{_escape(nav[k])}</a></li>'
        for k in MAIN_PAGES
    )
    return (
        f'<footer class="eh-footer">\n'
        f'  <div class="eh-wrap eh-footer-inner">\n'
        f'    <div class="eh-footer-brand">\n'
        f'      <a class="eh-brand" href="index.html">'
        f'<img src="{prefix}icon.png" width="24" height="24" alt="">'
        f'<span>PeriHub</span></a>\n'
        f'      <p class="eh-footer-note">{_escape(s["footer_note"])}</p>\n'
        f'    </div>\n'
        f'    <nav class="eh-footer-nav" aria-label="{_escape(s["footer_nav_label"])}">\n'
        f'      <ul>{items}<li><a href="{GITHUB_REPO}">GitHub{_EXT_ARROW_SVG}</a></li></ul>\n'
        f'    </nav>\n'
        f'  </div>\n'
        f'</footer>\n'
    )


def home(src: Path, lang: str) -> str:
    """Return the inner HTML for the PeriHub home page."""
    lang = _norm_lang(lang)
    prefix = "../" if lang == "it" else ""
    s = STRINGS[lang]
    src_path = Path(src)
    version, exe_url = _extract_release_info(src_path)
    brands_line = _format_brands_line(lang, _extract_brand_count(src_path))

    tabs = s["tabs"]
    tab_buttons = []
    for idx, (tid, label, webp, png, alt, caption) in enumerate(tabs):
        selected = "true" if idx == 0 else "false"
        tabindex = "0" if idx == 0 else "-1"
        tab_buttons.append(
            f'<button type="button" role="tab" id="eh-tab-{tid}" '
            f'class="eh-tab" aria-selected="{selected}" aria-controls="eh-screen-panel" '
            f'tabindex="{tabindex}" '
            f'data-webp="{prefix}{webp}" data-png="{prefix}{png}" '
            f'data-alt="{_escape(alt)}" data-caption="{_escape(caption)}">'
            f'{_escape(label)}</button>'
        )

    first_id, _, first_webp, first_png, first_alt, first_caption = tabs[0]

    return (
        f'<section class="eh-hero">\n'
        f'  <div class="eh-wrap eh-hero-grid">\n'
        f'    <div class="eh-hero-copy">\n'
        f'      <p class="eh-hero-meta">'
        f'<a class="eh-ver" href="changelog.html">{_escape(version)}</a>'
        f'<span class="eh-meta-sep" aria-hidden="true">/</span>'
        f'<span>{_escape(s["platforms"])}</span>'
        f'<span class="eh-meta-sep" aria-hidden="true">/</span>'
        f'<a class="eh-ver" href="{GITHUB_REPO}" aria-label="{_escape(s["github"])}">GitHub</a></p>\n'
        f'      <h1 class="eh-hero-title">{_escape(s["hero_l1"])}<br>'
        f'{_escape(s["hero_l2"])}<span class="eh-dot">.</span></h1>\n'
        f'      <p class="eh-hero-lead">{_escape(s["hero_lead"])}</p>\n'
        f'      <div class="eh-hero-actions">\n'
        f'        <a class="action eh-hero-dl" href="{_escape(exe_url)}" '
        f'data-os-download '
        f'data-linux-href="download.html" data-linux-label="{_escape(s["dl_linux"])}" '
        f'data-mobile-href="download.html" data-mobile-label="{_escape(s["dl_mobile"])}">'
        f'{_escape(s["dl_win"])}</a>\n'
        f'        <a class="eh-hero-store" href="https://apps.microsoft.com/detail/9PP9VPW4F327?cid=ph_home">'
        f'<span>Microsoft Store</span>{_EXT_ARROW_SVG}</a>\n'
        f'      </div>\n'
        f'    </div>\n'
        f'    <div class="eh-hero-media">\n'
        f'      <img src="{prefix}desk.webp" width="1536" height="1024" '
        f'fetchpriority="high" alt="{_escape(s["desk_alt"])}">\n'
        f'    </div>\n'
        f'  </div>\n'
        f'</section>\n'
        f'<div class="eh-home-lower">\n'
        f'  <section class="eh-lookup" aria-label="{_escape(s["lookup_region"])}">\n'
        f'    <div class="eh-wrap eh-lookup-row">\n'
        f'      <label class="eh-lookup-label" for="eh-device-q">{_escape(s["lookup_label"])}</label>\n'
        f'      <form class="eh-lookup-form" action="devices.html" method="get">\n'
        f'        <input id="eh-device-q" name="q" type="search" '
        f'placeholder="{_escape(s["lookup_placeholder"])}" autocomplete="off">\n'
        f'        <button type="submit">{_escape(s["lookup_btn"])}</button>\n'
        f'      </form>\n'
        f'      <div class="eh-lookup-examples">\n'
        f'        <span class="eh-examples-label">{_escape(s["lookup_examples"])}:</span>\n'
        f'        <a href="devices.html#model-logitech-g502-hero">G502 HERO</a>\n'
        f'        <a href="devices.html#model-steelseries-apex-3-tkl">Apex 3 TKL</a>\n'
        f'      </div>\n'
        f'    </div>\n'
        f'    <p class="eh-wrap eh-lookup-brands">{_escape(brands_line)}</p>\n'
        f'  </section>\n'
        f'  <section id="features" class="eh-showcase" aria-label="{_escape(s["showcase_region"])}">\n'
        f'    <div class="eh-wrap">\n'
        f'      <div class="eh-tabs" role="tablist" aria-label="{_escape(s["tabs_label"])}" data-eh-tabs>\n'
        f'        {"".join(tab_buttons)}\n'
        f'      </div>\n'
        f'      <div id="eh-screen-panel" class="eh-screen-panel" role="tabpanel" aria-labelledby="eh-tab-{first_id}">\n'
        f'        <figure class="eh-screen">\n'
        f'          <picture>\n'
        f'            <source srcset="{prefix}{first_webp}" type="image/webp" data-eh-screen-webp>\n'
        f'            <img src="{prefix}{first_png}" width="1160" height="780" '
        f'alt="{_escape(first_alt)}" data-eh-screen-img>\n'
        f'          </picture>\n'
        f'          <figcaption data-eh-screen-cap>{_escape(first_caption)}</figcaption>\n'
        f'        </figure>\n'
        f'      </div>\n'
        f'    </div>\n'
        f'  </section>\n'
        f'  <section class="eh-principles">\n'
        f'    <div class="eh-wrap eh-two-col">\n'
        f'      <div class="eh-col">\n'
        f'        <h2>{_escape(s["col1_h"])}</h2>\n'
        f'        <p>{_escape(s["col1_p"])}</p>\n'
        f'        <a class="eh-text-link" href="guides.html#mixed-setup">G502 HERO + Apex 3 TKL</a>\n'
        f'      </div>\n'
        f'      <div class="eh-col">\n'
        f'        <h2>{_escape(s["col2_h"])}</h2>\n'
        f'        <p>{_escape(s["col2_p"])}</p>\n'
        f'        <a class="eh-text-link" href="contribute.html">{_escape(s["col2_link"])}</a>\n'
        f'      </div>\n'
        f'    </div>\n'
        f'  </section>\n'
        f'</div>\n'
    )


def _rebase_rel(url: str, prefix: str) -> str:
    """Rebase a relative asset URL (./foo or ../foo or foo) to prefix."""
    if not url or url.startswith(("http://", "https://", "//", "/", "#", "data:")):
        return url
    clean = url
    while clean.startswith("../"):
        clean = clean[3:]
    if clean.startswith("./"):
        clean = clean[2:]
    return f"{prefix}{clean}"


def _extract_legacy_parts(src: Path, lang: str, stem: str, prefix: str, body: str) -> dict[str, str]:
    """Extract head assets, title, description, sprite, and embedded JSON from a legacy src page."""
    candidates = []
    if lang == "it":
        candidates.append(src / "it" / f"{stem}.html")
    candidates.append(src / f"{stem}.html")

    raw = ""
    for path in candidates:
        if path.is_file():
            try:
                raw = path.read_text(encoding="utf-8", errors="replace")
                break
            except OSError:
                pass

    title = f"{stem.replace('-', ' ').title()} — PeriHub"
    description = ""
    stylesheets: list[str] = []
    sprite = ""

    if raw:
        m_title = re.search(r"<title>(.*?)</title>", raw, re.S | re.I)
        if m_title:
            title = html.unescape(m_title.group(1).strip())

        m_desc = re.search(
            r'<meta\s+name="description"\s+content="([^"]*)"', raw, re.I
        )
        if m_desc:
            description = html.unescape(m_desc.group(1).strip())

        for m_css in re.finditer(
            r'<link\s+[^>]*rel="stylesheet"[^>]*href="([^"]+)"[^>]*>', raw, re.I
        ):
            href = _rebase_rel(m_css.group(1), prefix)
            stylesheets.append(f'  <link rel="stylesheet" href="{_escape(href)}">')

        m_sprite = re.search(r'<svg\s+class="sprite"[^>]*>.*?</svg>', raw, re.S | re.I)
        if m_sprite and 'class="sprite"' not in body:
            sprite = m_sprite.group(0) + "\n"

    if not stylesheets:
        stylesheets.append(f'  <link rel="stylesheet" href="{prefix}style.css">')

    return {
        "title": title,
        "description": description,
        "stylesheets": "\n".join(stylesheets),
        "sprite": sprite,
    }


def _render_hreflang(en_can: str | None, it_can: str | None) -> str:
    lines = []
    if en_can:
        lines.append(f'  <link rel="alternate" hreflang="en" href="{_escape(en_can)}">')
    if it_can:
        lines.append(f'  <link rel="alternate" hreflang="it" href="{_escape(it_can)}">')
    if en_can:
        lines.append(f'  <link rel="alternate" hreflang="x-default" href="{_escape(en_can)}">')
    return "\n".join(lines)


def wrap(src: Path, lang: str, page: str, body: str) -> str:
    """Wrap page body HTML into a complete PeriHub HTML document."""
    src_path = Path(src)
    lang = _norm_lang(lang)
    stem = _norm_stem(page)
    prefix = "../" if lang == "it" else ""

    _, _, en_can, it_can = _lang_switch_hrefs(lang, stem)
    canonical = it_can if lang == "it" else en_can
    if not canonical:
        canonical = (
            f"{SITE_ORIGIN}/it/{stem}.html"
            if lang == "it"
            else f"{SITE_ORIGIN}/{stem}.html"
        )
    hreflang_html = _render_hreflang(en_can, it_can)

    header_html = _render_header(lang, stem, prefix)
    footer_html = _render_footer(lang, stem, prefix)

    body_has_main = bool(re.match(r"^\s*<main\b", body, re.I))
    if stem in MAIN_PAGES and not body_has_main:
        title, desc, h1, lead = PAGE_META[lang][stem]
        extra_scripts = (
            f'\n  <script src="{prefix}catalog.js" defer></script>'
            if stem == "devices"
            else ""
        )
        head = (
            f'<!DOCTYPE html>\n'
            f'<html lang="{lang}">\n'
            f'<head>\n'
            f'  <meta charset="utf-8">\n'
            f'  <meta name="viewport" content="width=device-width, initial-scale=1">\n'
            f'  <title>{_escape(title)}</title>\n'
            f'  <meta name="description" content="{_escape(desc)}">\n'
            f'  <link rel="canonical" href="{_escape(canonical)}">\n'
            f'{hreflang_html}\n'
            f'  <meta name="color-scheme" content="dark">\n'
            f'  <meta name="theme-color" content="#000000">\n'
            f'  <link rel="icon" type="image/png" href="{prefix}icon.png">\n'
            f'  <link rel="stylesheet" href="{prefix}essential.css">\n'
            f'  <script src="{prefix}essential.js" defer></script>{extra_scripts}\n'
            f'</head>\n'
        )

        if stem == "index":
            body_cls = "eh-new eh-page-index"
            if body.lstrip().startswith("<main"):
                main_html = body
            else:
                main_html = f'<main id="main" class="eh-main eh-main-home" tabindex="-1">\n{body}\n</main>\n'
        else:
            wide_cls = " eh-main-devices" if stem == "devices" else ""
            body_cls = f"eh-new eh-page-inner eh-page-{_escape(stem)}"
            lead_html = (
                f'\n      <p class="eh-masthead-lead">{_escape(lead)}</p>'
                if lead
                else ""
            )
            main_html = (
                f'<main id="main" class="eh-main eh-main-inner{wide_cls}" tabindex="-1">\n'
                f'  <div class="eh-inner-wrap">\n'
                f'    <header class="eh-masthead">\n'
                f'      <h1>{_escape(h1)}</h1>{lead_html}\n'
                f'    </header>\n'
                f'    <div class="eh-content">\n'
                f'{body}\n'
                f'    </div>\n'
                f'  </div>\n'
                f'</main>\n'
            )

        return (
            f"{head}"
            f'<body class="{body_cls}">\n'
            f"{header_html}"
            f"{main_html}"
            f"{footer_html}"
            f"</body>\n"
            f"</html>\n"
        )

    # Legacy guides and 4 browser tools: body already includes <main> and its own H1.
    # Tester scripts and JSON data blocks are merged by build.py without duplication.
    legacy = _extract_legacy_parts(src_path, lang, stem, prefix, body)
    desc_tag = (
        f'  <meta name="description" content="{_escape(legacy["description"])}">\n'
        if legacy["description"]
        else ""
    )

    return (
        f'<!DOCTYPE html>\n'
        f'<html lang="{lang}">\n'
        f'<head>\n'
        f'  <meta charset="utf-8">\n'
        f'  <meta name="viewport" content="width=device-width, initial-scale=1">\n'
        f'  <title>{_escape(legacy["title"])}</title>\n'
        f'{desc_tag}'
        f'  <link rel="canonical" href="{_escape(canonical)}">\n'
        f'{hreflang_html}\n'
        f'  <meta name="color-scheme" content="dark">\n'
        f'  <meta name="theme-color" content="#000000">\n'
        f'  <link rel="icon" type="image/png" href="{prefix}icon.png">\n'
        f'{legacy["stylesheets"]}\n'
        f'  <link rel="stylesheet" href="{prefix}essential.css">\n'
        f'  <script src="{prefix}essential.js" defer></script>\n'
        f'</head>\n'
        f'<body class="eh-legacy eh-page-{_escape(stem)}">\n'
        f'{legacy["sprite"]}'
        f'{header_html}'
        f'{body}\n'
        f'{footer_html}'
        f'</body>\n'
        f'</html>\n'
    )
