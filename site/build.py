#!/usr/bin/env python3
"""Builds the website into OUT_DIR with the links and sizes of the latest release.

Usage: gh release view --json tagName,assets,publishedAt > release.json
       python3 site/build.py release.json OUT_DIR

Besides the pages in site/, it writes one page per model (devices/<brand>-<model>.html, from
site/devices.json and site/templates/device.html), turns the screenshots into WebP (needs cwebp, Pillow or ffmpeg;
the Website workflow installs the `webp` package, and PERIHUB_REQUIRE_WEBP=1 makes a missing encoder an error), and checks the result: every internal link and
fragment resolves, every tag is closed, no placeholder is left, and the sitemap lists every page.
"""

import hashlib
import html
import json
import os
import posixpath
import re
import shutil
import subprocess
import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urlencode

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "site"
BASE_URL = "https://perihub.eu/"

# Recognized devices can get a retail name after a report. Keep their old public URLs.
DEVICE_REDIRECTS = {
    "devices/evision-rgb-keyboard-320f-511b.html": "devices/redragon-k708-pro-on-its-cable.html",
}


def write_device_redirects(out: Path, pages: list[str]) -> None:
    """GitHub Pages is static: an immediate meta refresh plus canonical and a normal link."""
    for old, new in DEVICE_REDIRECTS.items():
        assert old not in pages and not (out / old).exists(), f"redirect would replace a page: {old}"
        assert new in pages and (out / new).is_file(), f"redirect target missing: {new}"
        target = BASE_URL + new
        (out / old).write_text(
            '<!doctype html>\n<html lang="en"><head><meta charset="UTF-8">\n'
            '<title>Device page moved | PeriHub</title>\n'
            f'<link rel="canonical" href="{target}">\n'
            f'<meta http-equiv="refresh" content="0; url={target}">\n'
            f'</head><body><p>This device page moved. <a href="{target}">Continue to the current page</a>.'
            '</p></body></html>\n'
        )

# Placeholder → end of the asset name. File names contain the version, so the
# releases/latest/download/<name> links cannot be written by hand.
ASSETS = {
    "EXE": "_x64-setup.exe",
    "MSI": "_x64_en-US.msi",
    "APPIMAGE": "_amd64.AppImage",
    "DEB": "_amd64.deb",
    "RPM": ".x86_64.rpm",
    "FLATPAK": "_x86_64.flatpak",
    # 0.8.4 has it without the extension.
    "SUMS": ("SHA256SUMS.txt", "SHA256SUMS"),
}
# Releases before 0.6.8 have no Flatpak. When the latest release lacks one of these, the page drops
# what is written between <!--if KEY--> and <!--end KEY-->.
OPTIONAL = {"FLATPAK"}

# What the level headings of the device list say (site/index.html), for the pages of the models.
# The texts are checked against index.html, so the two cannot drift apart.
LEVELS = {
    "experimental": (
        "Experimental",
        "test",
        "Recognized, but nobody has tried it with PeriHub yet. Changes are at your own risk, with a warning on screen. "
        "Saving to the device's memory asks you to tick a <b>No warranty</b> box first, and each save is backed up "
        "and undone after 15 seconds unless you keep it.",
    ),
    "read_only": ("Read-only", "ro", "Recognized: PeriHub shows its settings and changes nothing."),
    "by_memory_format": (
        "Depends on the memory format",
        "dep",
        "Supported, experimental or read-only, by the memory each mouse reports.",
    ),
    "supported": ("Supported", "ok", "Tested on real hardware: see the device page for what was confirmed."),
    "recognized": ("Recognized", "ro", "Recognized, but PeriHub sends nothing to it yet."),
}
# Read-only models whose settings are not shown either, by page: what PeriHub shows instead, and where.
IDENTIFIED_ONLY = {
    "devices/mchose-mouse-receiver-100b.html": "on Windows only for now. It shows which mouse is behind it, not its settings, and changes nothing",
}
# The apps the main page names as the ones PeriHub replaces.
REPLACES = {"SteelSeries": "SteelSeries GG", "Logitech": "Logitech G HUB", "Corsair": "Corsair iCUE", "Razer": "Razer Synapse"}
# The maker's own app that owners of a brand search to get rid of, for the titles of the model pages. A brand missing here
# has no app PeriHub names: its page says "the <brand> app".
VENDOR_APPS = {"Logitech": "G HUB", "Razer": "Synapse", "SteelSeries": "GG", "Corsair": "iCUE", "ASUS": "Armoury Crate"}
# The old Logitech mice with HID++ 1.0 were made for Logitech Gaming Software, which Logitech no longer offers; the Bolt and
# Unifying receivers were never G HUB's (Logi Options+ pairs them).
LGS_MICE = {"G9", "G9x", "G9x (Call of Duty MW3 Edition)", "G500", "G500s", "G700", "G700s"}
OPTIONS_PLUS = {"Logi Bolt receiver", "Unifying receiver"}
KINDS = {"mouse": "Mouse", "keyboard": "Keyboard", "receiver": "Receiver"}
DEVICE_REQUEST = "https://github.com/hex-dump/perihub/issues/new?template=device_request.yml"
# Where the supported models were tested, from their test reports: the page of a model says so instead of
# claiming both systems. A model confirmed later and not listed here says only "tested on real hardware".
TESTED_ON = {
    "devices/steelseries-apex-3-tkl.html": "on Windows and on Linux",
    "devices/logitech-g502-hero.html": "on Windows and on Linux",
    # Issues #15 and #39. On Linux, #125 read one whose firmware moved to format 10, which nobody has saved to on this model yet.
    "devices/logitech-g502-x-wireless.html": "on Windows (nobody has saved to one on Linux yet)",
    "devices/corsair-scimitar-rgb.html": "on Windows (DPI write, restore and timed undo; no reconnect test)",
    "devices/corsair-scimitar-elite-wireless-se.html": "on Windows through its wireless receiver",
    "devices/razer-deathadder-chroma.html": "on Windows over USB",
    "devices/razer-deathadder-essential-2021.html": "on Windows over USB",
    "devices/razer-deathadder-v3-pro-wired.html": "on Windows over USB, ID 1532:00b6",
    "devices/razer-deathadder-v3-pro-wireless.html": "on Windows through its own dongle, ID 1532:00b7",
    "devices/logitech-g213-prodigy.html": "on Windows",
    "devices/evision-rgb-keyboard-320f-5064.html": "on Windows on a Glorious GMMK TKL RGB",
    "devices/artery-w669-keyboard-2e3c-c365.html": "on Windows",
    "devices/logitech-g300.html": "on Windows (nobody has tried one on Linux yet)",  # issue #21
    # Issue #97: the report read it; nobody has reported a change yet, so the page does not say everything works.
    "devices/steelseries-rival-700-rival-710.html": "on Windows, where a user's report found and read it without errors. Nobody has reported a DPI or polling rate change on it yet, nor tried one on Linux",
}
# Pages written by hand for a search (G HUB alternative, Logitech mouse on Linux…): their title and description. The name
# people search goes first; {razer_mice} and the like are counted from devices.json (article_counts), here and in the
# translations. Search results cut a title after about 65 characters and a description after about 160: the build stops
# past that (check_snippet).
ARTICLES = {
    "field-reports.html": (
        "Mouse profile saves, lighting and undo on Windows | PeriHub",
        "See what Windows owners verified on a G305, G604, SCIMITAR RGB and G502 X PLUS: "
        "DPI after reconnecting, Bluetooth writes, timed undo and lighting.",
    ),
    "g-hub-alternative.html": (
        "G HUB Alternative for Windows and Linux | PeriHub",
        "Set DPI and remap buttons on a Logitech G502 HERO without G HUB. PeriHub saves the profile on the mouse. Free and open source for Windows and Linux.",
    ),
    "logitech-gaming-software-alternative.html": (
        "Logitech Gaming Software Alternative for Old G Mice | PeriHub",
        "Lost Logitech Gaming Software? PeriHub reads old G9, G500 and G700 mice, changes DPI on the G500s and G700s, and handles newer G mice. Free, no account.",
    ),
    "logitech-mouse-linux.html": (
        "Logitech Mouse on Linux: DPI, Buttons, Lighting | PeriHub",
        "Set DPI, buttons and lighting on a Logitech G mouse on Linux with PeriHub, and see how it compares with Solaar and Piper. Free and open source.",
    ),
    "razer-synapse-alternative.html": (
        "Razer Synapse Alternative for Windows and Linux | PeriHub",
        "Change and restore DeathAdder V3 Pro DPI without Razer Synapse on Windows, wired or wireless. Whether DPI survives a reconnect is unverified.",
    ),
    "corsair-icue-alternative.html": (
        "Corsair iCUE Alternative for Windows and Linux | PeriHub",
        "Find your Corsair mouse or keyboard. Compare SCIMITAR RGB DPI editing, HARPOON RGB read-only access and wireless lighting before replacing iCUE.",
    ),
    "steelseries-gg-alternative.html": (
        "SteelSeries GG Alternative for Windows and Linux | PeriHub",
        "Remap keys and set lighting on a SteelSeries Apex 3 TKL without GG. Key mappings stay on the keyboard. PeriHub reapplies colours when you reconnect.",
    ),
    # The guides: one question each, in English only, with TechArticle data and no FAQ.
    "logitech-gaming-software-removed.html": (
        "Logitech Gaming Software Is Gone: G500s, G700s, G9x | PeriHub",
        "Logitech removed Logitech Gaming Software on 31 October 2026. What PeriHub still reads and changes on the G500s, G700s, G9x, G500, G700 and G300.",
    ),
    "logitech-onboard-memory.html": (
        "Logitech Onboard Memory Without G HUB: What Stays | PeriHub",
        "What a Logitech G mouse keeps after you remove G HUB, and how PeriHub saves its profiles, DPI, buttons and macros in the mouse, with a backup first.",
    ),
}
TITLE_MAX, DESCRIPTION_MAX = 65, 160

# What the guide to the removal of Logitech Gaming Software says of each mouse: the build stops when devices.json moves one,
# so that the guide is rewritten with it.
LGS_GUIDE_LEVELS = {
    "G500s": "experimental",
    "G700s": "experimental",
    "G9": "read_only",
    "G9x": "read_only",
    "G9x (Call of Duty MW3 Edition)": "read_only",
    "G500": "read_only",
    "G700": "read_only",
    "G300": "supported",
    "G600": "experimental",
}
# A mouse that showed each Logitech memory format (profile format, sector size) to PeriHub, for the table of formats
# (docs/devices.md and docs/protocols/logitech-onboard-profiles.md).
MEMORY_SEEN = {
    (1, 256): "G502 Proteus Core",
    (2, 256): "G502 HERO",
    (3, 255): "G502 X Wireless",
    (4, 255): "G502 X",
    (5, 255): "G502 X PLUS",
    (10, 255): "G502 X PLUS with newer firmware",
}
# Formats a tester saved to in part: still experimental in the table, with what was confirmed (mouse::support in mouse.rs).
MEMORY_PARTLY = {(10, 255): "DPI and polling rate confirmed there with the cable"}


# The press kit (press.html): its numbers come from the same tables as the device list, and its logo files from the app.
PRESS_FILES = {"press/perihub-logo.svg": "app/icon.svg", "press/perihub-logo.png": "app/src-tauri/icons/icon.png"}

# Browser-based tools (Blocks A to D). Add a filename to DISABLED_TOOLS (for example
# "mouse-polling-rate-tester.html") to isolate it cleanly from the index, footer, sitemap and checks.
TOOLS = [
    {
        "page": "tools.html",
        "name": "Tools",
        "title": "Browser Tools for Mice and Keyboards | PeriHub",
        "description": (
            "Look up a USB hardware ID, test mouse buttons and try keyboard combinations "
            "in your browser before configuring a device with PeriHub."
        ),
        "scripts": [],
        "is_index": True,
    },
    {
        "page": "usb-id-lookup.html",
        "name": "USB ID lookup",
        "cta": "Open USB ID lookup",
        "title": "USB ID Lookup: Check Mouse & Keyboard Support | PeriHub",
        "description": (
            "Paste a VID:PID, 8-digit hex ID or Windows hardware ID to check PeriHub support, connection type "
            "and known caveats. Runs locally with no data sent."
        ),
        "summary": "Find the model, connection and available controls for a mouse, keyboard or receiver.",
        "meta": "Try a model ID or paste a Windows hardware ID.",
        "scripts": ["usb-id.js", "usb-id-lookup.js"],
    },
    {
        "page": "mouse-button-tester.html",
        "name": "Mouse button tester",
        "cta": "Open mouse button tester",
        "title": "Mouse Button Tester: Left, Middle, Right, Side | PeriHub",
        "description": (
            "Test left, middle, right, back and forward mouse buttons plus scroll wheel events separately in your browser. "
            "Nothing is stored or sent."
        ),
        "summary": "See which clicks reach the browser and whether each button releases.",
        "meta": "Check left, right, wheel and side buttons.",
        "scripts": ["mouse-button-tester.js"],
    },
    {
        "page": "keyboard-tester.html",
        "name": "Keyboard tester",
        "cta": "Open keyboard tester",
        "title": "Keyboard Tester: Keys, Modifiers & Repeat | PeriHub",
        "description": (
            "Test pressed keys, left and right modifiers, repeat and keyup events locally in your browser. "
            "Distinguishes physical key code from character."
        ),
        "summary": "Try a key combination or check why a key types a different character.",
        "meta": "Press Escape to finish. Reset counters clears the last key.",
        "scripts": ["keyboard-tester.js"],
    },
    {
        "page": "mouse-polling-rate-tester.html",
        "name": "Mouse polling rate tester",
        "cta": "Open polling rate tester",
        "title": "Mouse Polling Rate Tester (Browser Estimate) | PeriHub",
        "description": (
            "Measure browser mouse event rate with duration, variability and caveats. Estimates browser events only, "
            "not raw USB hardware polling rate."
        ),
        "summary": "See how many mouse events per second reach the browser.",
        "meta": "Keep the mouse moving for three seconds.",
        "scripts": ["polling-rate-tester.js"],
        "flag": "TOOL_POLLING",
    },
]
DISABLED_TOOLS: set[str] = set()
TOOL_PAGES = {t["page"]: t for t in TOOLS}
SITE_SCRIPTS = (
    "main.js",
    "usb-id.js",
    "usb-id-lookup.js",
    "mouse-button-tester.js",
    "keyboard-tester.js",
    "polling-rate-tester.js",
)


def enabled_tools() -> list[dict]:
    return [t for t in TOOLS if t["page"] not in DISABLED_TOOLS]


def tool_cards(
    tr: dict | None = None,
    code: str = "en",
    slugs: dict | None = None,
    missing: list | None = None,
    used: set | None = None,
) -> str:
    def tx(english: str) -> str:
        if tr is None:
            return english
        key = key_of(english)
        if used is not None:
            used.add(key)
        if key not in tr:
            if missing is not None:
                missing.append(f"@{key} {squash(english)}")
            return english
        return tr[key]

    code_slugs = slugs.get(code, {}) if (tr is not None and slugs) else {}
    cards = []
    for t in enabled_tools():
        if t.get("is_index"):
            continue
        href = code_slugs[t["page"]] if t["page"] in code_slugs else f"%%ROOT%%{t['page']}"
        cards.append(
            '          <article class="tool-card">\n'
            f'            <h2>{esc(tx(t["name"]))}</h2>\n'
            f'            <p>{esc(tx(t["summary"]))}</p>\n'
            f'            <p class="tool-meta">{esc(tx(t["meta"]))}</p>\n'
            f'            <a class="btn primary" href="{href}"><span class="btn-text"><span class="btn-title">{esc(tx(t.get("cta", "Open " + t["name"])))}</span></span></a>\n'
            "          </article>"
        )
    return "\n".join(cards)


def lookup_data(search_models: list[dict]) -> str:
    """Compact projection of site/catalog-index.json for usb-id-lookup.html (single generated source)."""
    payload = [
        {
            "n": m["name"],
            "b": m["brand"],
            "f": m["full_name"],
            "k": m["kind"],
            "p": m["page"],
            "l": m["level"],
            "a": m["aliases"],
            "v": [
                {
                    "u": v.get("usb_ids", []),
                    "w": v.get("wireless_id"),
                    "bt": v.get("bluetooth_id"),
                    "t": v.get("transports", []),
                    "l": v["level"],
                    "lx": v.get("linux"),
                    "c": v.get("confirmed_by"),
                    "nt": v.get("note"),
                }
                for v in m["variants"]
            ],
        }
        for m in search_models
    ]
    labels = {key: value[0] for key, value in LEVELS.items()}
    return json.dumps({"models": payload, "labels": labels}, separators=(",", ":"), ensure_ascii=False).replace("</", "<\\/")


def web_application(name: str, description: str, path: str, language: str) -> dict:
    return {
        "@type": "WebApplication",
        "name": f"PeriHub {name}",
        "description": description,
        "url": BASE_URL + path,
        "applicationCategory": "UtilitiesApplication",
        "operatingSystem": "Any (modern browser)",
        "inLanguage": language,
        "isAccessibleForFree": True,
        "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"},
    }


def field_reports_json_ld(rendered_html: str, description_text: str, rel: str, code: str) -> str:
    """Localized BreadcrumbList + TechArticle JSON-LD derived directly from the rendered page."""
    m_h1 = re.search(r"<h1\b[^>]*>(.*?)</h1>", rendered_html, re.S)
    assert m_h1, f"{rel}: missing <h1> for TechArticle JSON-LD"
    headline = visible(m_h1.group(1))
    m_crumb = re.search(r'<p class="crumbs">.*?<a href="[^"]*help-test\.html">(.*?)</a>', rendered_html, re.S)
    assert m_crumb, f"{rel}: missing help-test.html breadcrumb link for BreadcrumbList JSON-LD"
    parent_label = visible(m_crumb.group(1))
    _, trail_ld = crumbs([("PeriHub", ""), (parent_label, "help-test.html"), (headline, rel)])
    article_ld = {
        "@type": "TechArticle",
        "headline": headline,
        "description": description_text,
        "url": BASE_URL + rel,
        "mainEntityOfPage": BASE_URL + rel,
        "image": f"{BASE_URL}social-preview.png",
        "inLanguage": code,
        # Only the English publication date is documented (PR #448).
        **({"datePublished": "2026-12-22"} if code == "en" else {}),
        "dateModified": "2026-12-26",
        "author": {"@type": "Organization", "name": "PeriHub", "url": BASE_URL},
        "publisher": {
            "@type": "Organization",
            "name": "PeriHub",
            "url": BASE_URL,
            "logo": {"@type": "ImageObject", "url": f"{BASE_URL}icon.png"},
        },
    }
    return json_ld({"@context": "https://schema.org", "@graph": [trail_ld, article_ld]})


def device_tools(m: dict) -> str:
    """Contextual links from a device page to the relevant browser tool(s)."""
    links = []
    if (m["usb_ids"] or m["wireless_ids"] or m["bluetooth_ids"]) and "usb-id-lookup.html" not in DISABLED_TOOLS:
        label = "Verify receiver ID" if m["kind"] == "receiver" else "Look up this USB ID"
        links.append(f'<a href="%%ROOT%%usb-id-lookup.html">{label}</a>')
    if m["kind"] == "mouse":
        if "mouse-button-tester.html" not in DISABLED_TOOLS:
            links.append('<a href="%%ROOT%%mouse-button-tester.html">Mouse button tester</a>')
        if "mouse-polling-rate-tester.html" not in DISABLED_TOOLS:
            links.append('<a href="%%ROOT%%mouse-polling-rate-tester.html">Mouse polling rate tester</a>')
    elif m["kind"] == "keyboard":
        if "keyboard-tester.html" not in DISABLED_TOOLS:
            links.append('<a href="%%ROOT%%keyboard-tester.html">Keyboard tester</a>')
    if not links:
        return ""
    return f'          <p class="device-tools"><b>Browser checks:</b> {" · ".join(links)}.</p>'


EVIDENCE_LABELS = {
    "confirmed": "Confirmed",
    "supported_by_driver": "Driver code only (untested)",
    "not_applicable": "Not applicable",
    "unknown": "Not documented in a report",
}
TRANSPORT_LABELS = {
    "usb": "USB cable",
    "lightspeed_receiver": "LIGHTSPEED receiver",
    "bluetooth": "Bluetooth",
}


def evidence_section(m: dict, catalog_entry: dict | None, more: dict | None) -> str:
    """Documented per-variant confirmation and feature evidence from site/catalog-index.json.
    Skips duplicate prose already shown in device-pages.json reports."""
    if not catalog_entry:
        return ""
    variants = catalog_entry.get("variants", [])
    interesting = [v for v in variants if v.get("confirmed_by") or any(val == "confirmed" for val in (v.get("feature_evidence") or {}).values())]
    if not interesting:
        return ""
    listed_issues = {r["issue"] for r in (more or {}).get("reports", []) if "issue" in r}
    rows = []
    for v in interesting:
        ids = [*v.get("usb_ids", [])]
        if v.get("wireless_id"):
            ids.append(f"wireless {v['wireless_id']}")
        if v.get("bluetooth_id"):
            ids.append(f"Bluetooth {v['bluetooth_id']}")
        id_html = ", ".join(f"<code>{esc(i)}</code>" for i in ids) if ids else "Unknown"
        transports = ", ".join(TRANSPORT_LABELS.get(t, esc(t)) for t in v.get("transports", [])) or "Not listed"
        level_label = LEVELS.get(v["level"], (v["level"], "ro", ""))[0]
        by = v.get("confirmed_by")
        if by:
            if by.get("maintainer"):
                ref = "Maintainer hardware check"
            else:
                issue = by["issue"]
                login = by["login"]
                assert re.fullmatch(r"[A-Za-z0-9-]{1,39}", login), f"{m['name']}: {login!r} is not a GitHub login"
                suffix = " (details below)" if issue in listed_issues else ""
                ref = f'<a href="https://github.com/hex-dump/perihub/issues/{issue}">Issue #{issue}</a> by {esc(login)}{suffix}'
        else:
            ref = "No public report recorded"
        ev = v.get("feature_evidence") or {}
        ev_bits = [
            f"Read: {EVIDENCE_LABELS.get(ev.get('read', 'unknown'), 'Not documented')}",
            f"Write: {EVIDENCE_LABELS.get(ev.get('write_observed', 'unknown'), 'Not documented')}",
            f"Read-back: {EVIDENCE_LABELS.get(ev.get('readback', 'unknown'), 'Not documented')}",
            f"Persistence: {EVIDENCE_LABELS.get(ev.get('persistence_after_replug', 'unknown'), 'Not documented')}",
            f"Restore: {EVIDENCE_LABELS.get(ev.get('restore', 'unknown'), 'Not documented')}",
        ]
        rows.append(
            f"<tr><td>{id_html}</td><td>{esc(transports)}</td><td>{esc(level_label)}</td>"
            f"<td>{ref}</td><td>{esc(' · '.join(ev_bits))}</td></tr>"
        )
    return (
        '    <section class="section" id="evidence">\n'
        '      <div class="wrap">\n'
        '        <h2>Documented test evidence</h2>\n'
        '        <p class="small">Each entry reflects only the recorded ID and connection from the source catalog. '
        'A single report does not verify untested variants or firmware revisions.</p>\n'
        '        <div class="evidence-table-wrap">\n'
        '          <table class="evidence-table">\n'
        '            <thead><tr><th scope="col">ID</th><th scope="col">Connection</th><th scope="col">Status</th><th scope="col">Reference</th><th scope="col">Recorded checks</th></tr></thead>\n'
        f'            <tbody>{"".join(rows)}</tbody>\n'
        '          </table>\n'
        '        </div>\n'
        '      </div>\n'
        '    </section>'
    )


def device_request_url(m: dict) -> str:
    """Prefill only public fields supported by .github/ISSUE_TEMPLATE/device_request.yml."""
    params = {"template": "device_request.yml", "model": full_name(m), "device-type": KINDS[m["kind"]]}
    first_id = (m["usb_ids"] or m["bluetooth_ids"] or [None])[0]
    if first_id:
        params["usb-id"] = first_id
    return "https://github.com/hex-dump/perihub/issues/new?" + urlencode(params)


def size(n: int) -> str:
    return f"{n / 1_000_000:.1f} MB"


def esc(text: str) -> str:
    return html.escape(text, quote=True)


def plural(n: int, one: str, many: str) -> str:
    return f"{n} {one if n == 1 else many}"


# ---------------------------------------------------------------- pages from templates


def render(text: str, values: dict, missing: set, root: str, transform=None) -> str:
    """Includes, the optional blocks, the placeholders and the fingerprints of the stylesheet and script.
    `transform`, when given, changes the text after the includes and before the optional blocks (the translations)."""
    for _ in range(2):  # a partial may include another
        text = re.sub(r"<!--include (\w[\w-]*)-->", lambda m: (SITE / "partials" / f"{m.group(1)}.html").read_text().strip("\n"), text)
    if transform:  # before the optional blocks go: the text of "<!--if FLATPAK-->, Flatpak<!--end FLATPAK-->" is one text
        text = transform(text)
    text = re.sub(
        r"<!--if (\w+)-->(.*?)<!--end \1-->",
        lambda m: "" if m.group(1) in missing else m.group(2),
        text,
        flags=re.S,
    )
    text = re.sub(r"%%(\w+)%%", lambda m: values[m.group(1)], text)
    # A fingerprint of each stylesheet and script in the link: after a change, browsers fetch the new files
    # instead of mixing the new page with old ones from their cache.
    for name in ("style.css", *SITE_SCRIPTS):
        asset = SITE / name
        if not asset.is_file():
            continue
        stamp = hashlib.sha256(asset.read_bytes()).hexdigest()[:10]
        text = text.replace(f'"{root}{name}"', f'"{root}{name}?v={stamp}"')
    return text


# ---------------------------------------------------------------- the models


LEVEL_RANK = {"read_only": 1, "experimental": 2, "supported": 3}


def models(devices: list) -> list:
    """One entry per model: devices with the same brand and name (a wireless mouse, or a receiver with
    several ids) share a page, and their USB ids are put together."""
    pages: dict = {}
    for d in devices:
        m = pages.setdefault(d["page"], {**d, "usb_ids": [], "linux": [], "wireless_ids": [], "bluetooth_ids": [], "levels": {}})
        # The Bluetooth id is the last of the entry's usb_ids (the requests and test reports give it as a USB id), but it
        # is not one: the page names it apart.
        bluetooth = d.get("bluetooth_id")
        usb = [i for i in d["usb_ids"] if i.split(":")[1] != bluetooth]
        m["levels"].update(dict.fromkeys(d["usb_ids"], d["level"]))
        m["usb_ids"] += [i for i in usb if i not in m["usb_ids"]]
        if bluetooth and bluetooth not in m["bluetooth_ids"]:
            m["bluetooth_ids"].append(bluetooth)
        if d.get("wireless_id") and d["wireless_id"] not in m["wireless_ids"]:
            m["wireless_ids"].append(d["wireless_id"])
        if d["linux"] not in m["linux"]:
            m["linux"].append(d["linux"])
        assert m["kind"] == d["kind"], f"{d['name']}: its entries disagree"
        # Two ids of one model (the DeathAdder V3 Pro (Wired) has 00b6 and 00c2) can stand at different
        # levels once a tester confirms one of them: the page shows the model at the best of them.
        if LEVEL_RANK.get(d["level"], 0) > LEVEL_RANK.get(m["level"], 0):
            m["level"] = d["level"]
    return list(pages.values())


def full_name(m: dict) -> str:
    return m["name"] if m["name"].lower().startswith(m["brand"].lower()) else f"{m['brand']} {m['name']}"


def rows_of(index_html: str) -> dict:
    """What the main page says about each model: its row of the device list, by the names in data-models."""
    rows = {}
    own = set()  # models that have a row under their own name
    strip = lambda s: re.sub(r"<!--.*?-->", "", s, flags=re.S)
    for attrs, body in re.findall(r'<tr class="dev"([^>]*)>(.*?)</tr>', index_html, re.S):
        names = [html.unescape(n) for n in re.search(r'data-models="([^"]*)"', attrs).group(1).split("|") if n]
        field = lambda cls: strip(m.group(1)) if (m := re.search(rf'class="{cls}">(.*?)</span>', body, re.S)) else ""
        row = {"name": re.sub(r"<[^>]+>", "", field("dev-name")), "sub": field("dev-sub"), "does": field("dev-does"), "count": len(names)}
        for n in names:
            # A family's rows all carry every model of the family in data-models, for the search: the row named after
            # the model speaks of it, the first one when it has two (cable, then Bluetooth).
            if html.unescape(row["name"]) == n:
                if n not in own:
                    own.add(n)
                    rows[n] = {**row, "count": 1}
            elif n not in own:
                rows[n] = row
    return rows


def misplaced_supported(index_html: str, all_models: list) -> list:
    """Supported models that the catalogue on the main page does not list as supported: a model with no row of its own
    in the Supported group, a row of its own outside that group or more than one, or still named by a row of another
    level (a row with data-catalog and no `supported`)."""
    starts = [(m.start(), m.group(1)) for m in re.finditer(r'<div class="level-group" data-group="([^"]*)"', index_html)]
    group_at = lambda pos: next((g for start, g in reversed(starts) if start < pos), None)
    own, shared = {}, {}
    for row in re.finditer(r'<tr class="dev"([^>]*)>', index_html):
        attrs = row.group(1)
        catalog = re.search(r'data-catalog="([^"]*)"', attrs)
        names = [html.unescape(n) for n in re.search(r'data-models="([^"]*)"', attrs).group(1).split("|") if n]
        if not catalog or "supported" in catalog.group(1).split(":"):
            for n in names:
                own.setdefault(n, []).append(group_at(row.start()))
        else:
            for n in names:
                shared.setdefault(n, []).append(catalog.group(1))
    problems = []
    for m in all_models:
        if m["level"] != "supported":
            continue
        groups = own.get(m["name"], [])
        if "ok" not in groups:
            problems.append(f"{m['name']} is supported but has no row in the Supported group of index.html")
        if len(groups) > 1:
            problems.append(f"{m['name']} has {len(groups)} rows of its own in index.html (groups {groups}), not one in the Supported group")
        if m["name"] in shared:
            problems.append(f"{m['name']} is supported but the row {shared[m['name']]} of index.html, which is not a supported one, still names it")
    return problems


def connection(m: dict) -> str:
    if m["kind"] == "receiver":
        return "A USB receiver: wireless devices connect through it."
    if not m["usb_ids"] and m["bluetooth_ids"] and m["wireless_ids"]:
        return "Through a LIGHTSPEED receiver, or over Bluetooth (saving there is experimental)."
    if not m["usb_ids"] and m["bluetooth_ids"]:
        return "Over Bluetooth."
    if not m["usb_ids"]:
        return "Through a LIGHTSPEED receiver only."
    if m["wireless_ids"]:
        return "With its USB cable, or wirelessly through a LIGHTSPEED receiver."
    return "USB."


def opened(m: dict) -> str:
    out = []
    for access in m["linux"]:
        kind = access["kind"]
        if kind == "interface":
            text = f"Interface {access['interface']} of the device."
        elif kind == "whole":
            text = "Every interface of the device."
        elif kind == "receiver_hidpp":
            text = "The receiver's own HID++ interface."
        elif m["usb_ids"]:
            text = "Not opened yet: PeriHub's USB rule on Linux leaves it alone."
        elif m["bluetooth_ids"] and not m["wireless_ids"]:
            text = "Its Bluetooth node (whole mouse)."
        else:
            text = "Through a receiver."
        if text not in out:
            out.append(text)
    return " ".join(out)


def spec(m: dict) -> str:
    rows = [("Type", KINDS[m["kind"]]), ("How it connects", connection(m))]
    if m["usb_ids"]:
        mixed = len(set(m["levels"].values())) > 1
        ids = ", ".join(
            f"<code>{i}</code>" + (f" ({LEVELS[m['levels'][i]][0]})" if mixed else "")
            for i in m["usb_ids"]
        )
        rows.append(("USB id" if len(m["usb_ids"]) == 1 else "USB ids", ids))
    if m["wireless_ids"]:
        ids = ", ".join(f"<code>{i}</code>" for i in m["wireless_ids"])
        rows.append(("Id through a LIGHTSPEED receiver", ids))
    if m["bluetooth_ids"]:
        ids = ", ".join(f"<code>{i}</code>" for i in m["bluetooth_ids"])
        rows.append(("Id over Bluetooth", ids))
    rows.append(("Opened on Linux", opened(m)))
    rows.append(("Windows", "No driver needed."))
    body = "".join(f"<div><dt>{k}</dt><dd>{v if v.startswith('<code>') else esc(v)}</dd></div>" for k, v in rows)
    return f'          <dl class="spec">{body}</dl>'


def does(m: dict, row: dict | None) -> str:
    out = []
    if row and m["level"] != "by_memory_format":  # its row only says "by the memory each mouse reports"
        # A row that holds several models says what PeriHub does with all of them.
        subject = f"<b>{row['name']}:</b> " if row["count"] > 1 else ""
        out.append(f"          <p>{subject}{row['does']}</p>")
    if m.get("note"):
        out.append(f"          <p><b>Particular to this model:</b> {esc(m['note'])}.</p>")
    if m["level"] == "by_memory_format":
        out.append(
            "          <p>For a Logitech G mouse with onboard memory, what counts is the format of the memory the mouse "
            "reports, not the model. PeriHub reads it every time the mouse is plugged in, and the mouse page shows the level. "
            '<a href="%%ROOT%%#logitech">Which Logitech G mice are supported?</a></p>'
        )
    if m["family"] == "logitech-onboard":
        out.append(
            '          <p class="small">What this mouse keeps in its memory once G HUB is gone, and how PeriHub saves to it: '
            '<a href="%%ROOT%%logitech-onboard-memory.html">Logitech onboard memory without G HUB</a>.</p>'
        )
    if m["brand"] == "Logitech" and (m["name"] in LGS_MICE or m["family"] in ("g300", "g600")):
        out.append(
            '          <p class="small">Logitech removed Logitech Gaming Software on 31 October 2026: '
            '<a href="%%ROOT%%logitech-gaming-software-removed.html">what still works on each of its mice</a>.</p>'
        )
    if m["level"] == "experimental":
        text = LEVELS["experimental"][2].removeprefix("Recognized, but nobody has tried it with PeriHub yet. ")
        out.append(f'          <p class="small">{text}</p>')
    return "\n".join(out)


def credit(m: dict) -> str:
    """Who tested a supported model, from devices.json (cargo xtask gen, from perihub-core's confirmed.rs): a tester's
    GitHub login and the issue of the report, or the maintainer. Empty when nobody is recorded."""
    by = m.get("confirmed_by")
    if not by:
        return ""
    if by.get("maintainer"):
        return "Tested by the maintainer"
    login, issue = by["login"], by["issue"]
    assert re.fullmatch(r"[A-Za-z0-9-]{1,39}", login), f"{m['name']}: {login!r} is not a GitHub login"
    return (
        f'Confirmed by <a href="https://github.com/{login}">{login}</a> in '
        f'<a href="https://github.com/hex-dump/perihub/issues/{issue}">issue #{issue}</a>'
    )


def lead(m: dict) -> str:
    return lead_text(m) + (f" {credit(m)}." if credit(m) else "")


def systems(m: dict) -> str:
    """Where PeriHub opens the model: a page of a model closed on Linux must not promise it there."""
    closed = bool(m["linux"]) and all(item["kind"] == "closed" for item in m["linux"])
    return "on Windows only for now" if closed else "on Windows and on Linux"


def lead_text(m: dict) -> str:
    full, kind = esc(full_name(m)), m["kind"]
    if m["level"] == "supported":
        where = TESTED_ON.get(m["page"])
        if where:
            return f"PeriHub supports the {full}: it was tested on real hardware {where}."
        return f"PeriHub supports the {full}: it was tested on real hardware."
    if m["level"] == "by_memory_format":
        if m["page"] == "devices/logitech-g604.html":
            return ("Lost your LIGHTSPEED receiver? A Windows tester saved settings over Bluetooth. "
                    "Saving is experimental and depends on your mouse’s memory format.")
        return (
            f"PeriHub recognizes the {full}, a Logitech G mouse with onboard memory. Whether it is supported, experimental or "
            "read-only depends on the memory format it reports."
        )
    if m["level"] == "read_only" and m["page"] in IDENTIFIED_ONLY:
        return f"PeriHub recognizes the {full}, {IDENTIFIED_ONLY[m['page']]}. Nobody has tried it with PeriHub yet."
    if m["level"] == "read_only":
        return f"PeriHub recognizes the {full}, a {kind}, {systems(m)}. It shows its settings and changes nothing."
    if m["level"] == "recognized":
        return f"PeriHub recognizes the {full}, a {kind}, but sends nothing to it yet."
    return f"PeriHub recognizes the {full}, a {kind}, {systems(m)}. Nobody has tried it with PeriHub yet."


def vendor_app(m: dict) -> str | None:
    """The name of the maker's app for the model, or None when PeriHub does not name one for the brand."""
    if m["brand"] == "Logitech":
        if m["name"] in LGS_MICE:
            return "Logitech Gaming Software"
        if m["name"] in OPTIONS_PLUS:
            return "Logi Options+"
    return VENDOR_APPS.get(m["brand"])


# Specific searches with model-level evidence. Fall back to the catalog copy if support changes.
MODEL_SEARCH_TITLES = {
    ("devices/steelseries-apex-3-tkl.html", "supported"): "SteelSeries Apex 3 TKL lighting and keys without GG | PeriHub",
    ("devices/corsair-harpoon-rgb.html", "supported"): "Corsair HARPOON RGB: read DPI without iCUE | PeriHub",
    ("devices/corsair-scimitar-rgb.html", "supported"): "Corsair SCIMITAR RGB: change DPI without iCUE | PeriHub",
    ("devices/corsair-scimitar-elite-wireless-se.html", "supported"): "Corsair SCIMITAR ELITE WIRELESS SE lighting | PeriHub",
    ("devices/logitech-g502-hero.html", "supported"): "Logitech G502 HERO DPI on Windows & Linux without G HUB | PeriHub",
    ("devices/logitech-g305.html", "by_memory_format"): "Logitech G305 DPI via LIGHTSPEED on Windows and Linux | PeriHub",
    ("devices/logitech-g502-x-plus.html", "by_memory_format"): "Logitech G502 X PLUS on Linux: save DPI over USB | PeriHub",
    ("devices/logitech-g604.html", "by_memory_format"): "Logitech G604 without a receiver: remap over Bluetooth | PeriHub",
}


def model_title(m: dict) -> str:
    """What an owner searches: the model, and the software they want to do without. Around 60 characters: the
    ending "for Windows & Linux" goes first when the title is long, the model and the brand never."""
    if title := MODEL_SEARCH_TITLES.get((m["page"], m["level"])):
        return title
    full, app = full_name(m), vendor_app(m)
    without = f"Software Without {app}" if app else f"Software Without the {m['brand']} App"
    for ending in (" for Windows & Linux", ""):
        text = f"{full}: {without}{ending} | PeriHub"
        if len(text) <= 70:
            break
    return text


MEMORY_MODEL_DESCRIPTIONS = {
    "devices/logitech-g305.html": (
        "On one format-3 G305 over LIGHTSPEED, a Windows tester saved 850 DPI, kept it after reconnecting, "
        "and restored 800 DPI. Check your format and Linux access."
    ),
    "devices/logitech-g502-x-plus.html": (
        "Save G502 X PLUS DPI over USB on Linux with a tested memory format. "
        "Switch back to wireless to play. Receiver writes remain experimental."
    ),
    "devices/logitech-g604.html": (
        "Lost your G604 receiver? Remap side buttons over Bluetooth on Windows with PeriHub. "
        "Saving is experimental. Bluetooth polling tops out at about 133 Hz."
    ),
}

# The state of a supported model in a description: what its page says it was tested on.
TESTED_SHORT = {
    "devices/steelseries-rival-700-rival-710.html": "a user's report read it on Windows; no DPI or polling rate change is confirmed yet",
}
# Hand-written summaries for supported models whose settings have different storage rules.
MODEL_DESCRIPTIONS = {
    "devices/corsair-harpoon-rgb.html": (
        "Read firmware, polling rate and stored DPI levels on the wired Corsair HARPOON RGB without iCUE. "
        "Tested on Windows. Settings are read-only."
    ),
    "devices/corsair-scimitar-rgb.html": (
        "Change Corsair SCIMITAR RGB DPI on Windows without iCUE. A tester verified read-back, restore and timed undo. "
        "Reconnect persistence is untested."
    ),
    "devices/corsair-scimitar-elite-wireless-se.html": (
        "Check battery and DPI on the Corsair SCIMITAR ELITE WIRELESS SE. Try one colour via the receiver on Windows "
        "and return to hardware lighting."
    ),
    "devices/logitech-g502-hero.html": (
        "Set DPI and remap buttons on the Logitech G502 HERO without G HUB. "
        "Save up to five profiles on the mouse with PeriHub for Windows and Linux."
    ),
    "devices/steelseries-apex-3-tkl.html": (
        "Remap SteelSeries Apex 3 TKL keys and set RGB lighting on Windows and Linux. "
        "The keyboard saves key mappings. PeriHub restores colours when you reconnect."
    ),
}
# Search engines cut a description at about 160 characters: the build stops if one is longer.
DESCRIPTION_MAX = 160
# The words that open a sentence about one model's own data: a sentence cut short keeps them.
LABELS = ("On this model PeriHub offers: ", "Particular to this model: ")


def clip(sentence: str, room: int) -> str:
    """The sentence cut at its last comma, semicolon or colon (outside brackets) that leaves at most `room` characters,
    ending with a full stop; empty when no cut fits. A label such as "Particular to this model: " is never left alone."""
    label = next((l for l in LABELS if sentence.startswith(l)), "")
    body = sentence[len(label):].rstrip(".")
    cuts, depth = [], 0
    for i, ch in enumerate(body):
        depth += ch == "(" or -(ch == ")")
        if depth == 0 and ch in ",;:" and body[i + 1 : i + 2] == " ":
            cuts.append(i)
            if ch == ":":  # what follows a colon explains what comes before it: no cut inside it
                break
    for at in reversed(cuts):
        text = f"{label}{body[:at]}."
        if len(text) <= room and len(body[:at].split()) >= 2:
            return text
    return ""


def description(m: dict, row: dict | None) -> str:
    """The level said honestly, then what PeriHub does with the model (the sentences of its row on the main page, and
    what is particular to the model), in at most DESCRIPTION_MAX characters. The first sentence, which says what PeriHub
    does, comes whole or cut at a comma; then, when there is room, the sentences that limit what the model can do, then
    the others, all in their order. The closing words come last, if they fit."""
    level = m["level"]
    if level == "by_memory_format" and m["page"] in MEMORY_MODEL_DESCRIPTIONS:
        return MEMORY_MODEL_DESCRIPTIONS[m["page"]]
    if level == "supported":
        if m["page"] in MODEL_DESCRIPTIONS:
            return MODEL_DESCRIPTIONS[m["page"]]
        where = TESTED_ON.get(m["page"])
        if m["page"] in TESTED_SHORT:
            state = f"supported, {TESTED_SHORT[m['page']]}."
        elif where:
            state = f"supported, tested {where}."
        else:
            state = "supported, tested on real hardware."
    else:
        state = {
            "experimental": "experimental, nobody has tried it yet.",
            "read_only": "read-only, on Windows only, without its settings yet."
            if m["page"] in IDENTIFIED_ONLY
            else "read-only, PeriHub shows its settings and changes nothing.",
            "by_memory_format": "supported, experimental or read-only, by the memory format it reports.",
            "recognized": "not supported yet, PeriHub sends nothing to it.",
        }[level]
    sentences = []
    if m["brand"] == "Razer" and m.get("note"):
        # The row of the main page counts the whole family ("76 mice", "on 27 of them"): the note says what this model has.
        sentences = [f"On this model PeriHub offers: {m['note']}."]
    else:
        if row and level not in ("by_memory_format", "recognized"):
            text = re.sub(r"<[^>]+>", "", html.unescape(row["does"])).strip()
            if row["count"] > 1 and not row["name"].startswith("Devices on"):
                # A row shared by several models speaks of them together: on one model's page it speaks of that model.
                text = re.sub(r"\b(They|they|Their|their|them)\b", lambda w: {"They": "It", "they": "it", "Their": "Its", "their": "its", "them": "it"}[w.group(0)], text)
            text = text.replace("; battery on the wireless ones", "; the battery if it is wireless")
            sentences = [s if s.endswith(".") else s + "." for s in re.split(r"(?<=\.) ", text)]
        if m.get("note"):
            sentences.append(f"Particular to this model: {m['note']}.")
    head = f"{full_name(m)}: {state}"
    assert len(head) <= DESCRIPTION_MAX, f"{full_name(m)}: the name and level alone are longer than {DESCRIPTION_MAX} characters"
    limits = re.compile(r"\b(only|not|never|nothing|cannot|until|read-only|without|wait)\b", re.I)
    if sentences and len(f"{head} {sentences[0]}") > DESCRIPTION_MAX:
        sentences[0] = clip(sentences[0], DESCRIPTION_MAX - len(head) - 1)
    kept = {0} if sentences and sentences[0] else set()
    length = lambda chosen: len(" ".join([head, *(sentences[i] for i in sorted(chosen))]))
    for i in sorted(range(1, len(sentences)), key=lambda i: not limits.search(sentences[i])):
        if length(kept | {i}) <= DESCRIPTION_MAX:
            kept.add(i)
    text = " ".join([head, *(sentences[i] for i in sorted(kept))])
    app = vendor_app(m)
    for closing in (f"Free, open source, no {app} needed." if app else "Free and open source, no account needed.", "Free and open source."):
        if len(f"{text} {closing}") <= DESCRIPTION_MAX:
            return f"{text} {closing}"
    return text


def setup_guide(m: dict, more: dict) -> str:
    guide = more.get("guide")
    if not guide or m["level"] not in ("supported", "by_memory_format"):
        return ""
    items = "".join(f"<li>{esc(step)}</li>" for step in guide["steps"])
    ev = guide.get("evidence")
    evidence = ""
    if ev:
        evidence = (
            '\n      <div class="setup-proof">'
            f'\n        <p class="setup-proof-title"><b>{esc(ev["title"])}</b></p>'
            f'\n        <p>{esc(ev["text"])}</p>'
            f'\n        <p class="setup-proof-meta"><a href="{esc(ev["link_href"])}">{esc(ev["link_text"])}</a> · <span class="small">{esc(ev["meta"])}</span></p>'
            "\n      </div>"
        )
    return (
        '    <section class="section" id="setup"><div class="wrap capabilities">\n'
        f'      <h2>{esc(guide["title"])}</h2>\n'
        f'      <div><ol class="steps">{items}</ol>{evidence}\n'
        '      <a href="#get">Get PeriHub</a> · <a href="%%ROOT%%#devices">Check another device</a></div>\n'
        '    </div></section>'
    )


def help_box(m: dict, full: str) -> str:
    if m["level"] == "supported":
        return (
            '    <section class="section">\n      <div class="wrap">\n        <h2>Get PeriHub</h2>\n'
            f"        <p class=\"lead\">It is free, with no account and no telemetry. If something does not work on your {esc(full)}, "
            '<a href="https://github.com/hex-dump/perihub/issues">report a problem</a>.</p>\n'
            "        <!--include get-->\n      </div>\n    </section>"
        )
    if m["level"] == "recognized":
        return (
            '    <section class="section" id="help-test">\n      <div class="wrap">\n        <div class="help">\n'
            "          <h2>Not supported yet</h2>\n"
            f"          <p>PeriHub sends nothing to the {esc(full)} yet, so a test report cannot confirm it. If you own one, "
            "tell us what it does and which software it uses: a device request is how support starts.</p>\n"
            f'          <a class="btn primary" href="{esc(device_request_url(m))}"><span class="btn-text"><span class="btn-title">Request support</span></span></a>\n'
            "        </div>\n      </div>\n    </section>"
        )
    return (
        '    <section class="section" id="help-test">\n      <div class="wrap">\n        <div class="help">\n'
        "          <h2>Own one? Help confirm it</h2>\n"
        f"          <p>A report from your {esc(full)} helps check support for your hardware and firmware. "
        "You can skip optional changes and report just what PeriHub reads.</p>\n"
        '          <ol class="steps">\n'
        "            <li><b>Install PeriHub</b>, quit the maker's app (G HUB, GG, iCUE, Synapse…) and connect the device.</li>\n"
        "            <li>Open <b>Test my device</b> in the sidebar, pick the device and follow the steps.</li>\n"
        "            <li>Press <b>Open the form</b> and send the report. You need a free GitHub account.</li>\n"
        "          </ol>\n"
        "          <!--include get-->\n"
        '          <p class="small">Other models that need a test are on <a href="%%ROOT%%help-test.html">Wanted: testers</a>.</p>\n'
        "        </div>\n      </div>\n    </section>"
    )


def related(m: dict, all_models: list) -> str:
    """Up to eight neighbours in the same family, in the order of the device list."""
    same = [x for x in all_models if x["family"] == m["family"] and x["brand"] == m["brand"]]
    at = same.index(m)
    nearest = sorted((i for i in range(len(same)) if i != at), key=lambda i: abs(i - at))[:8]
    near = [same[i] for i in sorted(nearest)]
    if not near:
        return ""
    items = "\n".join(f'            <li><a href="%%ROOT%%{x["page"]}">{esc(x["name"])}</a></li>' for x in near)
    return (
        '    <section class="section">\n      <div class="wrap">\n'
        f"        <h2>Other {esc(m['brand'])} models handled the same way</h2>\n"
        f'        <ul class="models">\n{items}\n        </ul>\n'
        '        <div class="buttons">\n'
        f'          <a class="btn" href="%%ROOT%%{brand_page(m["brand"])}"><span class="btn-text"><span class="btn-title">All {esc(m["brand"])} models</span></span></a>\n'
        '          <a class="btn" href="%%ROOT%%#devices"><span class="btn-text"><span class="btn-title">The full device list</span></span></a>\n'
        '          <a class="btn" href="%%ROOT%%help-test.html"><span class="btn-text"><span class="btn-title">Wanted: testers</span></span></a>\n'
        "        </div>\n      </div>\n    </section>"
    )


# ---------------------------------------------------------------- brand pages, breadcrumbs and the richer model pages

# site/device-pages.json: the text of each brand page, and the facts some model pages add (settings, notes, test reports).
DEVICE_PAGES = SITE / "device-pages.json"
# The order of the levels on a brand page.
LEVEL_ORDER = ["supported", "by_memory_format", "experimental", "read_only", "recognized"]
KIND_PLURALS = {"mouse": "Mice", "keyboard": "Keyboards", "receiver": "Receivers"}
ISSUES = "https://github.com/hex-dump/perihub/issues/"


def slug(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")


def brand_page(brand: str) -> str:
    return f"devices/{slug(brand)}.html"


def load_device_pages(all_models: list) -> dict:
    """site/device-pages.json, checked against devices.json: a brand or model it names must exist, every brand needs its
    text, and each block has the fields the pages use."""
    data = json.loads(DEVICE_PAGES.read_text())
    brands = {m["brand"] for m in all_models}
    names = {full_name(m) for m in all_models}
    problems = [f"brand {b!r} is not in devices.json" for b in data["brands"] if b not in brands]
    problems += [f"brand {b!r} has no text" for b in sorted(brands) if not data["brands"].get(b, {}).get("intro")]
    for brand, info in data["brands"].items():
        for article in info.get("articles", []):
            if not (SITE / article).is_file():
                problems.append(f"{brand}: {article} is not a page of site/")
    for name, more in data["models"].items():
        if name not in names:
            problems.append(f"model {name!r} is not in devices.json (the name is the brand and the model, as on its page)")
            continue
        unknown = set(more) - {"settings", "after_quit", "notes", "reports", "guide"}
        if "guide" in more:
            guide = more["guide"]
            if not guide.get("title") or not guide.get("steps") or not all(guide["steps"]):
                problems.append(f"{name}: a guide needs a title and steps")
        if unknown:
            problems.append(f"{name}: unknown blocks {sorted(unknown)}")
        for row in more.get("settings", {}).get("rows", []):
            if len(row) != 2:
                problems.append(f"{name}: a settings row needs two cells: {row}")
        for note in more.get("notes", []):
            if not note.get("title") or not note.get("text"):
                problems.append(f"{name}: a note needs a title and its text")
        for report in more.get("reports", []):
            if "issue" in report and not isinstance(report["issue"], int):
                problems.append(f"{name}: issue {report['issue']!r} is not a number")
            if not report.get("where") or not report.get("text"):
                problems.append(f"{name}: a report needs where and text")
    pages = {m["page"] for m in all_models}
    problems += [f"{brand_page(b)} would replace a model page" for b in brands if brand_page(b) in pages]
    if problems:
        sys.exit("site/device-pages.json is wrong:\n  " + "\n  ".join(problems))
    return data


def json_ld(data: dict) -> str:
    text = json.dumps(data, indent=2, ensure_ascii=False).replace("</", "<\\/")
    return '  <script type="application/ld+json">\n' + "\n".join("  " + line for line in text.splitlines()) + "\n  </script>"


def software_application(index_html: str, version: str) -> dict:
    """The SoftwareApplication of the main page, the one description of PeriHub as an app, for the other pages."""
    for block in re.findall(r'<script type="application/ld\+json">(.*?)</script>', index_html, re.S):
        data = json.loads(block)
        if data.get("@type") == "SoftwareApplication":
            data.pop("@context")
            assert "aggregateRating" not in data and "review" not in data, "PeriHub has no ratings to show"
            return {**data, "softwareVersion": version}
    sys.exit("index.html has no SoftwareApplication data")


def crumbs(trail: list) -> tuple:
    """(the visible breadcrumb, its BreadcrumbList): trail is [(name, site path)], the last one the page itself."""
    items = []
    for i, (name, path) in enumerate(trail):
        if i == len(trail) - 1:
            items.append(f'<li><span aria-current="page">{esc(name)}</span></li>')
        else:
            items.append(f'<li><a href="%%ROOT%%{path}">{esc(name)}</a></li>')
    visible = f'        <nav class="crumbs" aria-label="Breadcrumb"><ol>{"".join(items)}</ol></nav>'
    data = {
        "@type": "BreadcrumbList",
        "itemListElement": [
            {"@type": "ListItem", "position": i + 1, "name": name, "item": BASE_URL + path} for i, (name, path) in enumerate(trail)
        ],
    }
    return visible, data


def more_about(m: dict, more: dict | None) -> str:
    """The richer part of a model page, from site/device-pages.json: what PeriHub changes, notes, test reports."""
    if not more:
        return ""
    out = ['    <section class="section device-more">\n      <div class="wrap">']
    tables = [(more.get("settings"), ["Setting", "What you can set"]), (more.get("after_quit"), ["Setting", "After you quit PeriHub"])]
    for settings, head in tables:
        if not settings:
            continue
        head = settings.get("head", head)
        rows = "".join(f'<tr><th scope="row">{k}</th><td>{v}</td></tr>' for k, v in settings["rows"])
        out.append(
            f'        <div class="more-block">\n          <h2>{settings["title"]}</h2>\n'
            f'          <table class="set-table"><thead><tr><th scope="col">{head[0]}</th><th scope="col">{head[1]}</th></tr></thead>'
            f"<tbody>{rows}</tbody></table>"
            + (f'\n          <p class="set-after">{settings["after"]}</p>' if settings.get("after") else "")
            + "\n        </div>"
        )
    notes = more.get("notes", [])
    if notes:
        cols = "\n".join(
            "          <div>\n            <h2>" + n["title"] + "</h2>\n" + "".join(f"            <p>{p}</p>\n" for p in n["text"]) + "          </div>"
            for n in notes
        )
        out.append(f'        <div class="more-block notes">\n{cols}\n        </div>')
    reports = more.get("reports", [])
    if reports:
        items = []
        for r in reports:
            source = f'<a href="{ISSUES}{r["issue"]}">Issue #{r["issue"]}</a> · ' if "issue" in r else ""
            items.append(f'            <li><p class="report-where">{source}{r["where"]}</p><p>{r["text"]}</p></li>')
        out.append(
            '        <div class="more-block">\n          <h2>Test reports</h2>\n          <ol class="reports" role="list">\n'
            + "\n".join(items)
            + "\n          </ol>\n        </div>"
        )
    out.append("      </div>\n    </section>")
    return "\n".join(out)


def kinds_of(models: list) -> str:
    """"mice and keyboards", "mice" or "keyboards": what a brand makes, receivers aside."""
    kinds = [w for k, w in (("mouse", "mice"), ("keyboard", "keyboards")) if any(m["kind"] == k for m in models)]
    return " and ".join(kinds) or "receivers"


def brand_values(brand: str, models: list, info: dict, rows: dict, others: list) -> dict:
    """What the brand template (site/templates/brand.html) needs, for one brand."""
    by_level = {level: [m for m in models if m["level"] == level] for level in LEVEL_ORDER}
    kinds = kinds_of(models)
    count_words = {
        "supported": "supported",
        "by_memory_format": "by memory format",
        "experimental": "experimental",
        "read_only": "read-only",
        "recognized": "recognized only",
    }
    tally = "".join(
        f'<li><a href="#{slug(level)}"><span class="led {LEVELS[level][1]}" aria-hidden="true"></span><b>{len(found)}</b> {count_words[level]}</a></li>'
        for level, found in by_level.items()
        if found
    )
    sections = []
    for level, found in by_level.items():
        if not found:
            continue
        label, led, means = LEVELS[level]
        if level == "by_memory_format":
            means += ' <a href="%%ROOT%%#logitech">How the memory format decides</a>.'
        parts = [
            f'        <section class="brand-level" id="{slug(level)}" aria-labelledby="{slug(level)}-title">',
            f'          <div class="level-head"><h2 id="{slug(level)}-title"><span class="led {led}" aria-hidden="true"></span>{label}<span class="count">{len(found)}</span></h2><p>{means}</p></div>',
        ]
        if level == "supported":
            trs = []
            for m in found:
                row = rows.get(m["name"])
                what = row["does"] if row else ""
                who = f'<span class="dev-credit">{credit(m)}</span>' if credit(m) else ""
                trs.append(
                    f'<tr><th scope="row"><span class="dev-name"><a href="%%ROOT%%{m["page"]}">{esc(m["name"])}</a></span>'
                    f'<span class="dev-sub">{KINDS[m["kind"]]}</span></th><td><span class="dev-does">{what}</span>{who}</td></tr>'
                )
            parts.append(f'          <table class="dev-table"><caption class="visually-hidden">{esc(brand)}, supported</caption><tbody>{"".join(trs)}</tbody></table>')
        else:
            for kind in ("mouse", "keyboard", "receiver"):
                of = [m for m in found if m["kind"] == kind]
                if not of:
                    continue
                chips = "".join(f'<li><a href="%%ROOT%%{m["page"]}">{esc(m["name"])}</a></li>' for m in of)
                parts.append(f'          <h3 class="kind-head">{KIND_PLURALS[kind]}<span class="count">{len(of)}</span></h3>')
                parts.append(f'          <ul class="models">{chips}</ul>')
        parts.append("        </section>")
        sections.append("\n".join(parts))
    titles = {"g-hub-alternative.html": "G HUB alternative", "logitech-mouse-linux.html": "Logitech mouse on Linux",
              "logitech-gaming-software-alternative.html": "Logitech Gaming Software alternative",
              "steelseries-gg-alternative.html": "SteelSeries GG alternative", "razer-synapse-alternative.html": "Razer Synapse alternative",
              "corsair-icue-alternative.html": "Corsair iCUE alternative"}
    reads = "".join(f'<li><a href="%%ROOT%%{a}">{titles[a]}</a></li>' for a in info.get("articles", []))
    chips = "".join(f'<li><a href="%%ROOT%%{brand_page(b)}">{esc(b)}</a></li>' for b in others)
    more = (f'            <h2>More about {esc(brand)}</h2>\n            <ul class="read-more" role="list">{reads}</ul>\n' if reads else "")
    counts = ", ".join(f"{len(found)} {count_words[level]}" for level, found in by_level.items() if found)
    title = f"{brand} {kinds}: support on Windows and Linux | PeriHub"
    if len(title) > 70:
        title = f"{brand} {kinds} | PeriHub"
    if len(models) == 1:
        text = f"{brand}: the one {KINDS[models[0]['kind']].lower()} PeriHub recognizes is {counts.split(' ', 1)[1]}. What it can do on Windows and Linux."
    else:
        text = f"The {len(models)} {brand} models PeriHub recognizes, by level: {counts}. What each one can do on Windows and Linux."
    if len(text) > DESCRIPTION_MAX:
        text = f"The {len(models)} {brand} models PeriHub recognizes, by level: {counts}."
    assert len(text) <= DESCRIPTION_MAX, f"{brand}: the description is too long"
    trail, ld = crumbs([("PeriHub", ""), (brand, brand_page(brand))])
    return {
        "TITLE": esc(title),
        "DESCRIPTION": esc(text),
        "CRUMBS": trail,
        "JSON_LD": json_ld({"@context": "https://schema.org", **ld}),
        "EYEBROW": esc(plural(len(models), "model", "models")),
        "H1": esc(f"{brand} {kinds}"),
        "LEAD": info["intro"],
        "TALLY": f'        <ul class="tally" role="list" aria-label="Models by level">{tally}</ul>',
        "LEVEL_SECTIONS": "\n".join(sections),
        "MORE": more,
        "OTHER_BRANDS": f'<ul class="models">{chips}</ul>',
    }


def link_brands(index_html: str, all_models: list) -> str:
    """The main page's device list with a link to the brand's page at the end of each brand, and the list of brand pages
    after it (%%BRAND_PAGES%%)."""
    brands = sorted({m["brand"] for m in all_models}, key=str.lower)
    count = {b: sum(m["brand"] == b for m in all_models) for b in brands}
    end = index_html.index('class="finder-empty"')
    starts = [m.start() for m in re.finditer(r'<details class="brand-row">', index_html[:end])]
    for i in reversed(range(len(starts))):
        segment = index_html[starts[i] : starts[i + 1] if i + 1 < len(starts) else end]
        brand = html.unescape(re.search(r'<span class="brand-name">([^<]+)</span>', segment).group(1))
        if brand not in count:
            continue
        close = segment.rfind("</details>")
        body_end = starts[i] + segment.rfind("</div>", 0, close)
        link = f'<p class="brand-all"><a href="{brand_page(brand)}">All {count[brand]} {esc(brand)} models, by level</a></p>\n                '
        index_html = index_html[:body_end] + link + index_html[body_end:]
    chips = "".join(f'<li><a href="{brand_page(b)}">{esc(b)}<span class="count">{count[b]}</span></a></li>' for b in brands)
    nav = (
        '<nav class="by-brand" aria-labelledby="by-brand-title">\n'
        '          <h3 id="by-brand-title">Every model of one brand, on one page</h3>\n'
        f'          <ul class="models">{chips}</ul>\n'
        "        </nav>"
    )
    assert "%%BRAND_PAGES%%" in index_html, "index.html lacks %%BRAND_PAGES%% after the device list"
    return index_html.replace("%%BRAND_PAGES%%", nav)


def wanted(all_models: list) -> str:
    """The models a test report would confirm, by level and brand, in the markup of the main page's list
    so that the same search finds them."""
    out = []
    groups = [("experimental", "test", "Experimental"), ("read_only", "ro", "Read-only"), ("by_memory_format", "dep", "Depends on the mouse")]
    for level, led, title in groups:
        found = [m for m in all_models if m["level"] == level]
        if not found:
            continue
        out.append(f'          <div class="level-group" data-group="{led}">')
        out.append(
            f'            <div class="level-head">\n              <h3><span class="led {led}" aria-hidden="true"></span>{title}</h3>\n'
            f"              <p>{LEVELS[level][2]}</p>\n            </div>"
        )
        out.append('            <div class="brand-rows">')
        for brand in sorted({m["brand"] for m in found}, key=str.lower):
            of = [m for m in found if m["brand"] == brand]
            counts = [plural(n, one, many) for kind, one, many in (("mouse", "mouse", "mice"), ("keyboard", "keyboard", "keyboards"), ("receiver", "receiver", "receivers")) if (n := sum(m["kind"] == kind for m in of))]
            items = "\n".join(
                f'                    <li class="dev" data-models="{esc(m["name"])}" data-keys=""><a href="{m["page"]}">{esc(m["name"])}</a><span class="dev-match" hidden></span></li>'
                for m in of
            )
            out.append(
                f'              <details class="brand-row">\n'
                f'                <summary><span class="brand-name">{esc(brand)}</span><span class="brand-peek">{", ".join(counts[:-1]) + " and " + counts[-1] if len(counts) > 1 else counts[0]}</span></summary>\n'
                f'                <div class="brand-body">\n                  <ul class="models">\n{items}\n                  </ul>\n                </div>\n'
                "              </details>"
            )
        out.append("            </div>\n          </div>")
    return "\n".join(out)


def press(all_models: list, index_html: str) -> dict:
    """The values of the press kit. Receivers are counted apart: the one number a writer copies is mice and keyboards,
    the same one the top of the main page gives, and the build stops if the two disagree."""
    devices = [m for m in all_models if m["kind"] != "receiver"]
    count = lambda level: sum(m["level"] == level for m in devices)
    shown = re.search(r"<!-- generated: count mouse\+keyboard -->(\d+)<!-- end generated -->", index_html)
    assert shown and int(shown.group(1)) == len(devices), (
        f"index.html says {shown and shown.group(1)} mice and keyboards, devices.json has {len(devices)}: run cargo xtask gen"
    )
    assert sum(count(level) for level in LEVELS) == len(devices), "a level of devices.json is missing from LEVELS"
    supported = sorted((m for m in devices if m["level"] == "supported"), key=lambda m: full_name(m).lower())
    items = "\n".join(f'              <li><a href="{m["page"]}">{esc(full_name(m))}</a></li>' for m in supported)
    return {
        "TITLE": "Press kit: facts, screenshots and logo | PeriHub",
        "DESCRIPTION": (
            "Descriptions ready to copy, the facts, what is tested and what is experimental, full-size screenshots and the logo "
            "of PeriHub, a free, open-source app for gaming mice and keyboards."
        ),
        "P_DEVICES": str(len(devices)),
        "P_MICE": str(sum(m["kind"] == "mouse" for m in devices)),
        "P_KEYBOARDS": str(sum(m["kind"] == "keyboard" for m in devices)),
        "P_RECEIVERS": str(sum(m["kind"] == "receiver" for m in all_models)),
        "P_BRANDS": str(len({m["brand"] for m in devices})),
        "P_SUPPORTED": str(count("supported")),
        "P_BY_FORMAT": str(count("by_memory_format")),
        "P_EXPERIMENTAL": str(count("experimental")),
        "P_READ_ONLY": str(count("read_only")),
        "P_RECOGNIZED": {0: "", 1: "One more model is recognized, but PeriHub sends nothing to it yet. "}.get(
            count("recognized"), f"{count('recognized')} more models are recognized, but PeriHub sends nothing to them yet. "
        ),
        "P_SUPPORTED_LIST": items,
    }


# ---------------------------------------------------------------- titles, counts and the guides


def article_counts(all_models: list) -> dict:
    """The numbers the titles and descriptions of ARTICLES (and of their translations) give as {razer_mice} and the like."""
    count = lambda brand, kind: str(sum(m["brand"] == brand and m["kind"] == kind for m in all_models))
    return {
        "razer_mice": count("Razer", "mouse"),
        "razer_keyboards": count("Razer", "keyboard"),
        "corsair_mice": count("Corsair", "mouse"),
        "corsair_keyboards": count("Corsair", "keyboard"),
    }


def check_snippet(where: str, title: str, description: str) -> list:
    """A title or description longer than search results show (TITLE_MAX, DESCRIPTION_MAX), as text."""
    problems = []
    for what, text, limit in (("title", title, TITLE_MAX), ("description", description, DESCRIPTION_MAX)):
        if len(html.unescape(text)) > limit:
            problems.append(f"{where}: the {what} has {len(html.unescape(text))} characters, more than {limit}: {html.unescape(text)}")
    return problems


def tested_memories() -> list:
    """The Logitech memory formats testers saved to, as (profile format, sector size, issue, login): the MEMORY table of
    perihub-core's confirmed.rs, which cargo xtask confirm edits. Issue 0 and no login is the maintainer's own mouse."""
    source = (ROOT / "crates" / "perihub-core" / "src" / "confirmed.rs").read_text()
    table = re.search(r"pub const MEMORY: &\[MemoryConfirmation\] = &\[(.*?)\];", source, re.S)
    assert table, "confirmed.rs has no MEMORY table: update tested_memories in build.py"
    found = [(int(f), int(s), int(i), login) for f, s, i, login in re.findall(r'memory\((\d+), (\d+), (\d+), "([^"]*)"\)', table.group(1))]
    assert found, "the MEMORY table of confirmed.rs is empty or written another way: update tested_memories in build.py"
    return found


def writable_formats() -> list:
    """The profile formats PeriHub can write (WRITABLE_PROFILE_FORMATS in perihub-core's mouse.rs)."""
    source = (ROOT / "crates" / "perihub-core" / "src" / "mouse.rs").read_text()
    m = re.search(r"pub const WRITABLE_PROFILE_FORMATS: &\[u8\] = &\[([\d, ]+)\];", source)
    assert m, "mouse.rs has no WRITABLE_PROFILE_FORMATS: update writable_formats in build.py"
    return [int(x) for x in m.group(1).split(",")]


def confirmed_by(issue: int, login: str) -> str:
    if not issue:
        return "the maintainer's own mouse"
    return f'<a href="https://github.com/hex-dump/perihub/issues/{issue}">issue #{issue}</a>'


def memory_matrix(tested: list) -> str:
    """The level of a Logitech mouse by its memory format and sector size, as a table (the main page and the guide to
    onboard memory): supported where a tester saved to that format, experimental where PeriHub can write it."""
    done = {(f, s) for f, s, _, _ in tested}
    rows = []
    for fmt in writable_formats():
        cells = []
        for size in (255, 256):
            # Format 10 is written in 255-byte sectors only (writable_memory in mouse.rs).
            if fmt == 10 and size != 255:
                cells.append(f'<td class="ro" data-label="{size}-byte sectors"><span class="led ro" aria-hidden="true"></span>Read-only</td>')
                continue
            seen = MEMORY_SEEN.get((fmt, size))
            note = f"<small>as on the {seen}</small>" if seen else ""
            if (fmt, size) in MEMORY_PARTLY and (fmt, size) in done:
                note = f"<small>as on the {seen}; {MEMORY_PARTLY[(fmt, size)]}</small>"
            if (fmt, size) in done and (fmt, size) not in MEMORY_PARTLY:
                cells.append(f'<td class="ok" data-label="{size}-byte sectors"><span class="led ok" aria-hidden="true"></span>Supported{note}</td>')
            else:
                cells.append(f'<td class="test" data-label="{size}-byte sectors"><span class="led test" aria-hidden="true"></span>Experimental{note}</td>')
        rows.append(f'<tr><th scope="row">Profile format {fmt}</th>{"".join(cells)}</tr>')
    rows.append(
        '<tr><th scope="row">Any other format</th>'
        '<td class="ro" colspan="2" data-label="Any sector size"><span class="led ro" aria-hidden="true"></span>Read-only</td></tr>'
    )
    body = "\n".join(f"              {r}" for r in rows)
    return (
        '<div class="matrix-wrap">\n'
        '          <table class="matrix">\n'
        '            <caption class="visually-hidden">Level by memory format and sector size</caption>\n'
        '            <thead><tr><td></td><th scope="col">255-byte sectors</th><th scope="col">256-byte sectors</th></tr></thead>\n'
        f"            <tbody>\n{body}\n            </tbody>\n"
        "          </table>\n"
        "        </div>"
    )


def chips(found: list) -> str:
    return "\n".join(f'            <li><a href="{m["page"]}">{esc(m["name"])}</a></li>' for m in found)


def brand_board(page: str, models: list, root: str, tr: dict | None = None) -> dict:
    """Build the comparison pages from the same variants and names as the device finder."""
    brand = {
        "g-hub-alternative.html": "Logitech",
        "steelseries-gg-alternative.html": "SteelSeries",
        "corsair-icue-alternative.html": "Corsair",
    }.get(page)
    if not brand:
        return {}
    values = {
        "FREE_LABEL": esc(tr["free-label"] if tr else "Free and open source"),
        "FIND_MODEL": esc(tr["find-model"] if tr else "Find your model"),
        "NO_MODEL": esc(tr["no-model"] if tr else "No matching model"),
    }
    for level in LEVELS:
        items = []
        for model in models:
            if model["brand"] != brand or model["level"] != level:
                continue
            url = root + model["page"] + ("#setup" if model["id"] == "logitech-g604" else "")
            names = "|".join([model["full_name"], *model["aliases"]])
            items.append(f'<li data-names="{esc(names)}"><a href="{esc(url)}">{esc(model["name"])}</a></li>')
        values["LIST_" + level.upper()] = "\n              ".join(items)
        values["TOTAL_" + level.upper()] = str(len(items))
    return values


def onboard_guide(all_models: list, tested: list) -> dict:
    """The values of the guide to Logitech onboard memory: the mice with onboard profiles, and the formats tested."""
    onboard = [m for m in all_models if m["family"] == "logitech-onboard"]
    whole = [m for m in onboard if m["level"] == "supported"]
    assert whole and all(m["level"] in ("supported", "by_memory_format") for m in onboard), (
        "a Logitech mouse with onboard memory has a level the guide does not explain: update logitech-onboard-memory.html"
    )
    formats = [
        f"format {f} in {s}-byte sectors"
        + (f" (the {MEMORY_SEEN[(f, s)]}'s, " if (f, s) in MEMORY_SEEN else " (")
        + f"{confirmed_by(i, login)})"
        for f, s, i, login in sorted(tested)
        if (f, s) not in MEMORY_PARTLY
    ]
    return {
        "OB_COUNT": str(len(onboard)),
        "OB_BY_FORMAT": str(sum(m["level"] == "by_memory_format" for m in onboard)),
        "OB_WHOLE": join_names([f"the {esc(m['name'])}" for m in whole], "and"),
        "OB_TESTED": join_names(formats, "and"),
        "OB_CABLE": chips([m for m in onboard if m["usb_ids"]]),
        "OB_RADIO": chips([m for m in onboard if not m["usb_ids"]]),
    }


def check_lgs_guide(all_models: list) -> None:
    by_name = {m["name"]: m["level"] for m in all_models if m["brand"] == "Logitech"}
    for name, level in LGS_GUIDE_LEVELS.items():
        assert by_name.get(name) == level, (
            f"Logitech {name} is {by_name.get(name)} in devices.json, {level} in logitech-gaming-software-removed.html: "
            "update the guide and LGS_GUIDE_LEVELS"
        )


# ---------------------------------------------------------------- the pages in other languages

# The five pages written for a search (the alternatives to the makers' apps) exist in these languages, as site/<code>/<slug>.html.
# The English page is the one source of facts: a translation is a file of site/i18n (<code>.txt) that gives, for each text of
# the English page, the text in the language, so a fact changed in English fails the build until its translation follows.
# Translated pages link back to the original English page.
LANGS = {
    "it": "Italiano",
    "de": "Deutsch",
    "es": "Español",
    "pt-BR": "Português (Brasil)",
    "fr": "Français",
    "pl": "Polski",
    "tr": "Türkçe",
    "zh": "简体中文",
}
OG_LOCALES = {
    "en": "en_US",
    "de": "de_DE",
    "pl": "pl_PL",
    "it": "it_IT",
    "es": "es_ES",
    "pt-BR": "pt_BR",
    "fr": "fr_FR",
    "tr": "tr_TR",
    "zh": "zh_CN",
}
TRANSLATED = [
    "g-hub-alternative.html",
    "razer-synapse-alternative.html",
    "steelseries-gg-alternative.html",
    "corsair-icue-alternative.html",
    "logitech-gaming-software-alternative.html",
]
# The browser tools exist in English, and these also in the languages where people already look for them. A translated tool
# has one more thing to give: the texts its script writes (script_texts).
TRANSLATED_TOOLS = {
    page: codes
    for page, codes in {
        "tools.html": ("de", "pl"),
        "usb-id-lookup.html": ("de", "pl"),
        "mouse-button-tester.html": ("de", "pl"),
        "keyboard-tester.html": ("de", "pl"),
        "mouse-polling-rate-tester.html": ("de", "pl"),
    }.items()
    if page not in DISABLED_TOOLS
}


# Editorial pages with partial language coverage use the usual article renderer, not the USB tool scripts.
SELECTIVE_TRANSLATIONS = {**TRANSLATED_TOOLS, "field-reports.html": ("de", "pl")}


def languages_of(page: str) -> tuple:
    return SELECTIVE_TRANSLATIONS.get(page, tuple(LANGS))


def translated_into(code: str) -> list:
    """The pages that exist in this language."""
    return TRANSLATED + [page for page, codes in SELECTIVE_TRANSLATIONS.items() if code in codes]


BLOCK_TAGS = "p|li|ul|ol|div|section|h[1-6]|details|summary|figure|figcaption|article|header|footer|nav|main|table|tr|td|th"
# The pieces of text a translation replaces, each as (before, text, after): the text of a heading, paragraph, list item,
# caption or button, and the attributes read aloud (alt, aria-label).
SEGMENTS = re.compile(
    "|".join(
        f"(?:{p})"
        for p in (
            rf"(<(h1|h2|h3|p|li|summary|figcaption)\b[^>]*>)((?:(?!<(?:{BLOCK_TAGS})\b).)*?)(</\2>)",
            r'(<span class="btn-(?:title|sub)">)(.*?)(</span>)',
            r'(<a class="(?:skip|star)-link"[^>]*>)(.*?)(</a>)',
            r'(<button class="menu-button"[^>]*>.*?</svg>)([^<]+)(</button>)',
            r'(<button [^>]*class="copy"[^>]*>)(.*?)(</button>)',
            r'(<label\b[^>]*>)([^<]+)(</label>)',
            r'(<label\b[^>]*>)([^<]+?)(\s*<select\b[^>]*>)',
            r'(<button type="(?:submit|button)" class="(?:btn|chip-btn)\b[^>]*>)([^<]+)(</button>)',
            r'(<span class="small(?:\s+[^"]*)?"[^>]*>)([^<]+)(</span>)',
            r'(<dt\b[^>]*>)([^<]+)(</dt>)',
            r'(<dd\b[^>]*>)([^<]+)(</dd>)',
            r'(<strong class="tester-button-name">)([^<]+)(</strong>)',
            r'(<span class="state-badge[^"]*"[^>]*>)([^<]+)(</span>)',
            r'(<div class="btn-tile-counts[^"]*">)([^<]+)(</div>)',
            r'(<span class="tester-empty">)([^<]+)(</span>)',
            r'(<div class="mod-tile"[^>]*><span>)([^<]+)(</span>)',
            r'(<div class="tool-back-links">)(.*?)(</div>)',
            r'( placeholder=")([^"]+)(")',
            r'( alt=")([^"]+)(")',
            r'( aria-label=")([^"]+)(")',
        )
    ),
    re.S,
)


def squash(text: str) -> str:
    return re.sub(r"\s+", " ", text).strip()


def key_of(text: str) -> str:
    return hashlib.sha1(squash(text).encode()).hexdigest()[:8]


def split_segment(m: re.Match) -> tuple:
    """(before, text, after) of a match of SEGMENTS."""
    groups = [g for g in m.groups() if g is not None]
    # The paragraph pattern has an inner group for its tag name: (open, tag, text, close).
    return (groups[0], groups[2], groups[3]) if len(groups) == 4 else tuple(groups)


def visible(text: str) -> str:
    return squash(html.unescape(re.sub(r"<[^>]+>", "", text)))


def load_language(code: str) -> dict:
    """site/i18n/<code>.txt: lines starting with @ open an entry (`@<key> <comment>`, or `@slug <page>`, `@title <page>`,
    `@description <page>`), the lines after it are its text."""
    path = SITE / "i18n" / f"{code.lower()}.txt"
    entries: dict = {}
    current = None
    for line in path.read_text().splitlines():
        if line.startswith("@"):
            head = line[1:].split(None, 1)
            current = head[0] if head[0] not in ("slug", "title", "description") else f"{head[0]} {head[1].strip()}"
            assert current not in entries, f"{path.name}: {current} twice"
            entries[current] = []
        elif current is not None and line.strip():
            entries[current].append(line.strip())
    return {k: " ".join(v) for k, v in entries.items()}


def translate_page(text: str, tr: dict, keep: set, disclaimer: str) -> tuple:
    """The English page with each of its texts in the language of `tr`: (text, the texts that have no translation, the keys used)."""
    missing, used = [], set()

    def one(m: re.Match) -> str:
        before, inner, after = split_segment(m)
        plain = visible(inner)
        if inner.strip() == "%%DISCLAIMER%%":  # before the next test, which takes a lone placeholder for nothing to translate
            return before + disclaimer + after
        if plain in keep or not re.search(r"[^\W\d_]{2}", re.sub(r"%%\w+%%", "", plain)):
            return m.group(0)
        key = key_of(inner)
        used.add(key)
        if key not in tr:
            missing.append(f"@{key} {squash(inner)}")
            return m.group(0)
        return before + tr[key] + after

    return SEGMENTS.sub(one, text), missing, used


def english_left(text: str) -> str:
    """The visible text of a page outside its segments and its head: it should be nothing, or a translation missed a text."""
    text = re.sub(r"<head>.*?</head>", "", text, flags=re.S)
    text = SEGMENTS.sub("", text)
    text = re.sub(r"<[^>]+>", " ", text)
    return squash(re.sub(r"%%\w+%%|PeriHub|\b\d+\s+s\b", "", squash(html.unescape(text))))


def alternates(page: str, slugs: dict) -> dict:
    """hreflang → site path, for the English page and its translations."""
    out = {"en": page}
    for code in languages_of(page):
        out[code] = f"{code.lower()}/{slugs[code][page]}"
    return out


def language_switch(current: str, page: str, slugs: dict, label: str) -> str:
    alts = alternates(page, slugs)
    here = posixpath.dirname(alts[current]) or "."
    names = {"en": "English", **LANGS}
    items = []
    for code, path in alts.items():
        if code == current:
            items.append(f'<li><span aria-current="page">{names[code]}</span></li>')
        else:
            items.append(f'<li><a href="{posixpath.relpath(path, here)}" hreflang="{code}" lang="{code}">{names[code]}</a></li>')
    return f'        <nav class="lang-switch" aria-label="{esc(label)}"><details><summary>{names[current]}</summary><ul>{"".join(items)}</ul></details></nav>\n'


def translate_json_ld(text: str, tr: dict, missing: list, used: set) -> str:
    """The questions and answers of the page's FAQ data, which repeat texts of the page."""

    def one(m: re.Match) -> str:
        english = json.loads(f'"{m.group(2)}"')
        key = key_of(english)
        used.add(key)
        if key not in tr:
            missing.append(f"@{key} {english}")
            return m.group(0)
        return f'{m.group(1)}{json.dumps(visible(tr[key]), ensure_ascii=False)}'

    return re.sub(r'("(?:name|text)": )"((?:[^"\\]|\\.)*)"', one, text)


def add_languages(text: str, code: str, page: str, slugs: dict, switch_label: str, tr: dict | None = None) -> str:
    """The language of the page, its hreflang alternates, the language switcher and, on a translation, a link to the original page."""
    if tr:
        text = text.replace('<html lang="en">', f'<html lang="{code}">', 1)
        text = text.replace('class="copy" data-copy=', f'class="copy" data-copied="{esc(tr["copied"])}" data-selected="{esc(tr["selected"])}" data-copy=')
    text = re.sub(r'(<link rel="canonical" href="[^"]*">\n)', lambda m: m.group(1) + hreflang_links(page, slugs), text, count=1)
    switch = language_switch(code, page, slugs, switch_label)
    if page in TRANSLATED_TOOLS:  # its breadcrumb is a list, and stands alone
        text = re.sub(
            r'( *<nav class="crumbs".*?</nav>\n)',
            lambda m: f'        <div class="page-bar">\n{m.group(1)}{switch}        </div>\n',
            text,
            count=1,
            flags=re.S,
        )
    else:
        text = re.sub(r'(<p class="crumbs">.*?</p>\n)', lambda m: m.group(1) + switch, text, count=1, flags=re.S)
    if tr:
        english = posixpath.relpath(page, f"{code.lower()}")
        note = tr["note"].replace("%%EN%%", english)
        text = re.sub(r'(<p class="lead">.*?</p>\n)', lambda m: m.group(1) + f'        <div class="lang-note"><p>{note}</p></div>\n', text, count=1, flags=re.S)
    return text


def script_texts(page: str = "usb-id-lookup.html") -> list:
    """The English texts a tool's script(s) can write on the page: usb-id-lookup.js and usb-id.js for
    usb-id-lookup.html, or every double-quoted t("...") literal for any other page in TOOL_PAGES."""
    text = r'"((?:[^"\\]|\\.)*)"'
    if page == "usb-id-lookup.html":
        lookup, parser = ((SITE / name).read_text() for name in ("usb-id-lookup.js", "usb-id.js"))
        found = re.findall(rf"\bt\(\s*{text}", lookup)
        for table in re.findall(r"const \w+_LABELS = \{(.*?)\n  \};", lookup, flags=re.S):
            found += re.findall(rf"\w+: {text}", table)
        found += re.findall(rf"(?:\blabel: |\breason: |[sS]haredReason = ){text}", parser)
        return list(dict.fromkeys(json.loads(f'"{t}"') for t in found if t))
    found = []
    for name in TOOL_PAGES[page]["scripts"]:
        script = (SITE / name).read_text()
        found += re.findall(rf"\bt\(\s*{text}", script)
    return list(dict.fromkeys(json.loads(f'"{t}"') for t in found if t))


def tool_strings(tr: dict, missing: list, used: set, page: str = "usb-id-lookup.html") -> str:
    """The texts of the script(s) in the language of `tr`, for the page."""
    texts = script_texts(page)
    if not texts and page != "usb-id-lookup.html" and not TOOL_PAGES[page]["scripts"]:
        return ""
    out = {}
    for english in texts:
        key = key_of(english)
        used.add(key)
        if key not in tr:
            missing.append(f"@{key} {english}")
        elif sorted(re.findall(r"\{\d+\}", tr[key])) != sorted(re.findall(r"\{\d+\}", english)):
            missing.append(f"@{key} its {{0}} {{1}} are not those of: {english}")
        elif tr[key] != english:
            out[english] = tr[key]
    data = json.dumps(out, ensure_ascii=False).replace("</", "<\\/")
    script_id = "usb-strings" if page == "usb-id-lookup.html" else "tool-strings"
    return f'  <script type="application/json" id="{script_id}">{data}</script>\n'


def hreflang_links(page: str, slugs: dict) -> str:
    alts = alternates(page, slugs)
    links = [(code, BASE_URL + path) for code, path in alts.items()] + [("x-default", BASE_URL + page)]
    return "".join(f'  <link rel="alternate" hreflang="{code}" href="{url}">\n' for code, url in links)


# ---------------------------------------------------------------- images, language links, sitemap dates


def webp_encoder():
    """A function (source png, target webp) from whatever the machine has, or None. The Website workflow installs
    cwebp (the `webp` package of Ubuntu); Pillow or ffmpeg do on a developer's machine."""
    if shutil.which("cwebp"):
        return lambda src, dst: subprocess.run(
            ["cwebp", "-quiet", "-q", "82", "-m", "6", "-alpha_q", "100", str(src), "-o", str(dst)], check=True
        )
    try:
        from PIL import Image

        return lambda src, dst: Image.open(src).save(dst, "WEBP", quality=82, method=6)
    except ImportError:
        pass
    if shutil.which("ffmpeg"):
        return lambda src, dst: subprocess.run(
            ["ffmpeg", "-v", "error", "-y", "-i", str(src), "-c:v", "libwebp", "-quality", "82", "-compression_level", "6", str(dst)],
            check=True,
        )
    return None


def make_webp(shots: Path) -> set:
    """Writes a .webp beside each screenshot of the output. The PNG stays: it is the fallback of the page and what the press kit offers."""
    encode = webp_encoder()
    if encode is None:
        if os.environ.get("PERIHUB_REQUIRE_WEBP"):
            sys.exit("no WebP encoder: install cwebp (Ubuntu: apt-get install webp) or Pillow")
        print("note: no WebP encoder (cwebp, Pillow or ffmpeg) found: the pages keep their PNG screenshots", file=sys.stderr)
        return set()
    done = set()
    for png in sorted(shots.glob("*.png")):
        target = png.with_suffix(".webp")
        encode(png, target)
        if target.stat().st_size >= png.stat().st_size:
            target.unlink()  # not smaller: keep the PNG only
            continue
        done.add(png.name)
    return done


def with_pictures(text: str, webp: set) -> str:
    """<picture> with the WebP and, as the <img> inside, the PNG that browsers without WebP (and the width and height) keep."""

    def one(m: re.Match) -> str:
        if posixpath.basename(m.group(1)) not in webp:
            return m.group(0)
        return f'<picture><source srcset="{m.group(1)[:-4]}.webp" type="image/webp">{m.group(0)}</picture>'

    return re.sub(r'<img src="((?:\.\./)?screenshots/[\w-]+\.png)"[^>]*>', one, text)


def with_social_tags(text: str, page: str) -> str:
    """og:image and the Twitter card on a page that has neither (privacy.html writes its own head),
    plus og:site_name, og:locale and og:locale:alternate on every page."""
    if 'property="og:image"' not in text:
        title = re.search(r"<title>(.*?)</title>", text, re.S).group(1)
        description = re.search(r'<meta name="description" content="([^"]*)">', text).group(1)
        url = BASE_URL + ("" if page == "index.html" else page)
        tags = (
            '  <meta property="og:type" content="website">\n'
            f'  <meta property="og:title" content="{title}">\n'
            f'  <meta property="og:description" content="{description}">\n'
            f'  <meta property="og:url" content="{url}">\n'
            f'  <meta property="og:image" content="{BASE_URL}social-preview.png?v=3">\n'
            '  <meta name="twitter:card" content="summary_large_image">\n'
        )
        text = re.sub(r'(  <link rel="canonical"[^\n]*\n)', lambda m: m.group(1) + tags, text, count=1)
    if 'property="og:site_name"' not in text:
        site_name = '  <meta property="og:site_name" content="PeriHub">\n'
        text = re.sub(r'([ \t]*<meta property="og:type"[^>]*>\n)', lambda m: m.group(1) + site_name, text, count=1)
    if 'property="og:locale"' not in text:
        m_lang = re.search(r'<html lang="([^"]+)"', text)
        lang = m_lang.group(1) if m_lang else "en"
        assert lang in OG_LOCALES, f"{page}: no OG locale configured for {lang!r}"
        locale_lines = [f'  <meta property="og:locale" content="{OG_LOCALES[lang]}">\n']
        seen = {lang}
        for alt in re.findall(r'<link rel="alternate" hreflang="([^"]+)" href="[^"]+">', text):
            if alt == "x-default" or alt in seen:
                continue
            assert alt in OG_LOCALES, f"{page}: no OG locale configured for alternate {alt!r}"
            seen.add(alt)
            locale_lines.append(f'  <meta property="og:locale:alternate" content="{OG_LOCALES[alt]}">\n')
        locale_tags = "".join(locale_lines)
        text = re.sub(r'([ \t]*<meta property="og:type"[^>]*>\n)', lambda m: m.group(1) + locale_tags, text, count=1)
    return text


def with_footer_languages(text: str, rel: str, group: dict, slugs: dict, labels: dict) -> str:
    """Language links in the footer of every page, which work without JavaScript. A page with translations links to its own
    versions. Another page links to the translated versions of the G HUB alternative page, the way into each language."""
    here = posixpath.dirname(rel) or "."
    names = {"en": "English", **LANGS}
    if rel in group:
        code, page = group[rel]
        title, targets = labels[code], alternates(page, slugs)
    else:
        hub = TRANSLATED[0]
        title, targets = "G HUB alternative in", {code: f"{code.lower()}/{slugs[code][hub]}" for code in LANGS}
        code = "en"
    items = []
    for lang, path in targets.items():
        if lang == code and rel in group:
            items.append(f'<li><span aria-current="page">{names[lang]}</span></li>')
        else:
            items.append(f'<li><a href="{posixpath.relpath(path, here)}" hreflang="{lang}" lang="{lang}">{names[lang]}</a></li>')
    block = f'      <nav class="foot-langs" aria-label="{esc(title)}"><span class="foot-langs-title">{esc(title)}</span><ul>{"".join(items)}</ul></nav>\n'
    return re.sub(r'(      <p class="small disclaimer">)', lambda m: block + m.group(1), text, count=1)


def git_date(*paths: str) -> str | None:
    """The date (YYYY-MM-DD) of the last commit that touched one of these paths, or None outside a checkout with history."""
    try:
        done = subprocess.run(["git", "log", "-1", "--format=%cs", "--", *paths], cwd=ROOT, capture_output=True, text=True, check=True)
    except (OSError, subprocess.CalledProcessError):
        return None
    return done.stdout.strip() or None


def join_names(names: list, last: str) -> str:
    return names[0] if len(names) == 1 else ", ".join(names[:-1]) + f" {last} " + names[-1]


def translated_disclaimer(tr: dict, disclaimer: str) -> str:
    """The footer's legal line, in the language: the brands and apps come from the main page, the words around them from the file."""
    m = re.fullmatch(r"PeriHub is not affiliated with (.*?)\. (.*?) and the product names belong to their respective owners and are used only to describe compatibility\.", disclaimer)
    assert m, "the footer of index.html changed: update the translated disclaimers (translated_disclaimer in build.py)"
    brands = join_names(re.split(r", | or ", m.group(1)), tr["or"])
    apps = join_names(re.split(r", | and ", m.group(2)), tr["and"])
    return tr["disclaimer-template"].replace("{brands}", brands).replace("{apps}", apps)


# ---------------------------------------------------------------- checks


class Scan(HTMLParser):
    """Collects ids, links, assets and embedded JSON blocks, and finds unclosed/misordered tags."""

    VOID = {"meta", "link", "img", "input", "br", "hr", "source", "area", "base", "col", "wbr"}

    def __init__(self) -> None:
        super().__init__()
        self.ids, self.links, self.assets, self.downloads, self.scripts = set(), [], [], [], []
        self.errors, self.stack, self.json_blocks = [], [], []
        self._in_json, self._buf = False, []

    def _attrs(self, tag, attrs) -> None:
        amap = dict(attrs)
        if amap.get("id"):
            self.ids.add(amap["id"])
        for k, v in attrs:
            if k in ("href", "src") and v:
                self.links.append(v)
            if tag == "script" and k == "src" and v:
                self.scripts.append(v)
            if tag in ("img", "script") and k == "src" and v:
                self.assets.append(v)
            if tag == "link" and amap.get("rel") in ("stylesheet", "icon") and k == "href" and v:
                self.assets.append(v)
            if tag == "source" and k == "srcset" and v:
                for entry in v.split(","):
                    url = entry.strip().split()[0]
                    if url:
                        self.assets.append(url)
        if tag == "a" and "download" in amap and amap.get("href"):
            self.downloads.append(amap["href"])

    def handle_starttag(self, tag, attrs):
        self._attrs(tag, attrs)
        if tag == "script" and dict(attrs).get("type") in ("application/ld+json", "application/json"):
            self._in_json = True
            self._buf = []
        if tag not in self.VOID:
            self.stack.append(tag)

    def handle_startendtag(self, tag, attrs):
        self._attrs(tag, attrs)

    def handle_data(self, data):
        if self._in_json:
            self._buf.append(data)

    def handle_endtag(self, tag):
        if tag in self.VOID:
            return
        if tag == "script" and self._in_json:
            self.json_blocks.append("".join(self._buf))
            self._in_json = False
            self._buf = []
        if not self.stack or self.stack[-1] != tag:
            self.errors.append(f"</{tag}> closes <{self.stack[-1] if self.stack else 'nothing'}> (line {self.getpos()[0]})")
            if tag in self.stack:
                while self.stack.pop() != tag:
                    pass
            return
        self.stack.pop()


def check(
    out: Path,
    device_pages: list,
    wanted_pages: list,
    translated_pages: list,
    brand_of: dict,
    release: dict | None = None,
    active_tools: list[dict] | None = None,
    translated_tools: dict | None = None,
) -> None:
    problems = []
    scans = {}
    titles: dict[str, list[str]] = {}
    descriptions: dict[str, list[str]] = {}
    for page in sorted(out.rglob("*.html")):
        rel = page.relative_to(out).as_posix()
        text = page.read_text()
        if "%%" in text:
            left = re.search(r"%%\w*%%?", text).group(0)  # outside the f-string: Python 3.10 allows no backslash there
            problems.append(f"{rel}: a placeholder is left: {left}")
        scan = Scan()
        scan.feed(text)
        scan.close()
        problems += [f"{rel}: {e}" for e in scan.errors]
        if scan.stack:
            problems.append(f"{rel}: never closed: {scan.stack}")
        for idx, raw_json in enumerate(scan.json_blocks):
            try:
                json.loads(raw_json)
            except json.JSONDecodeError as exc:
                problems.append(f"{rel}: invalid embedded JSON block #{idx + 1}: {exc}")
        m_title = re.search(r"<title>(.*?)</title>", text, re.S)
        m_desc = re.search(r'<meta name="description" content="([^"]*)">', text)
        if m_title:
            titles.setdefault(squash(html.unescape(m_title.group(1))), []).append(rel)
        else:
            problems.append(f"{rel}: missing <title>")
        if m_desc:
            descriptions.setdefault(squash(html.unescape(m_desc.group(1))), []).append(rel)
        else:
            problems.append(f"{rel}: missing <meta name=\"description\">")
        scans[rel] = scan
    for title, pages_with in titles.items():
        if len(pages_with) > 1:
            problems.append(f"duplicate <title> {title!r} on {pages_with}")
    for desc, pages_with in descriptions.items():
        if len(pages_with) > 1:
            problems.append(f"duplicate <meta name=\"description\"> on {pages_with}")
    for rel, scan in scans.items():
        for link in scan.links:
            if re.match(r"[a-z][a-z0-9+.-]*:", link):
                continue  # https:, mailto:
            path, _, fragment = link.partition("#")
            path = path.partition("?")[0]
            target = posixpath.normpath(posixpath.join(posixpath.dirname(rel), path)) if path else rel
            if path.endswith("/") or target == ".":
                target = posixpath.join(target, "index.html") if target != "." else "index.html"
            if not (out / target).is_file():
                problems.append(f"{rel}: {link} does not exist")
            elif fragment and fragment not in scans.get(target, Scan()).ids:
                problems.append(f"{rel}: {link} has no such id")
        for asset in [*scan.assets, *scan.downloads]:
            if re.match(r"[a-z][a-z0-9+.-]*:", asset):
                continue
            path = asset.partition("#")[0].partition("?")[0]
            target = posixpath.normpath(posixpath.join(posixpath.dirname(rel), path))
            if not (out / target).is_file():
                problems.append(f"{rel}: local asset/download {asset} was not copied")
    main_page = (out / "index.html").read_text()
    if 'name="google-site-verification"' not in main_page:
        problems.append("index.html is missing google-site-verification meta tag")
    if release:
        asset_by_url = {a["url"]: a for a in release.get("assets", [])}
        for key, suffixes in ASSETS.items():
            suffixes = suffixes if isinstance(suffixes, tuple) else (suffixes,)
            found = next((f for f in ([a for a in release["assets"] if a["name"].endswith(s)] for s in suffixes) if f), [])
            if len(found) == 1:
                url = found[0]["url"]
                if key in ("EXE", "DEB", "RPM", "APPIMAGE") and url not in main_page:
                    problems.append(f"index.html does not link to release asset {found[0]['name']}")
                if key == "EXE" and size(found[0]["size"]) not in main_page:
                    problems.append(f"index.html does not show expected EXE size {size(found[0]['size'])}")
        for link in scans["index.html"].links:
            if link.startswith("https://github.com/hex-dump/perihub/releases/download/") and link not in asset_by_url:
                problems.append(f"index.html download link {link} is not in release.json")
    for name in PRESS_FILES:
        if not (out / name).is_file():
            problems.append(f"press kit file {name} was not copied")
    # Tool pages: index -> each tool -> catalog (#devices) -> download (#download), and strict per-page scripts.
    if active_tools is not None:
        tools_index = (out / "tools.html").read_text() if "tools.html" in scans else ""
        if "tools.html" not in scans:
            problems.append("tools.html was not written")
        for t in active_tools:
            page = t["page"]
            if page not in scans:
                problems.append(f"tool page {page} was not written")
                continue
            page_text = (out / page).read_text()
            if not t.get("is_index"):
                if f'href="./{page}"' not in tools_index and f'href="{page}"' not in tools_index:
                    problems.append(f"tools.html does not link to {page}")
                if 'href="./tools.html"' not in page_text and 'href="tools.html"' not in page_text:
                    problems.append(f"{page} does not link back to tools.html")
            if "#devices" not in page_text:
                problems.append(f"{page} does not link to the device catalog (#devices)")
            if "#download" not in page_text:
                problems.append(f"{page} does not link to download (#download)")
            loaded_scripts = {posixpath.basename(s.partition("?")[0]) for s in scans[page].scripts}
            expected_scripts = {"main.js", *t["scripts"]}
            if loaded_scripts != expected_scripts:
                problems.append(f"{page}: scripts {sorted(loaded_scripts)} != expected {sorted(expected_scripts)}")
        for page in ("index.html", "help-test.html"):
            if page in scans:
                loaded_scripts = {posixpath.basename(s.partition("?")[0]) for s in scans[page].scripts}
                if loaded_scripts != {"main.js", "usb-id.js"}:
                    problems.append(f"{page}: scripts {sorted(loaded_scripts)} != ['main.js', 'usb-id.js']")
        for rel, scan in scans.items():
            if rel in TOOL_PAGES or rel in ("index.html", "help-test.html"):
                continue
            loaded_scripts = {posixpath.basename(s.partition("?")[0]) for s in scan.scripts}
            of_tool = (translated_tools or {}).get(rel)
            if loaded_scripts != {"main.js", *(TOOL_PAGES[of_tool]["scripts"] if of_tool else ())}:
                problems.append(f"{rel}: unexpected extra scripts {sorted(loaded_scripts)}")
    for page in device_pages:
        if page not in scans:
            problems.append(f"{page} was not written")
        if f'href="{page}"' not in main_page:
            problems.append(f"index.html does not link to {page}")
    # Each brand page is reached from the main page and from the page of every model of the brand.
    for page, brand in brand_of.items():
        if brand not in scans:
            problems.append(f"{brand} was not written")
        elif page in scans and f'href="../{brand}"' not in (out / page).read_text():
            problems.append(f"{page} does not link to {brand}")
    for brand in set(brand_of.values()):
        if f'href="{brand}"' not in main_page:
            problems.append(f"index.html does not link to {brand}")
    help_test = (out / "help-test.html").read_text()
    for page in wanted_pages:
        if f'href="{page}"' not in help_test:
            problems.append(f"help-test.html does not link to {page}")
    sitemap = (out / "sitemap.xml").read_text()
    for rel in scans:
        loc = BASE_URL + ("" if rel == "index.html" else rel)
        if f"<loc>{loc}</loc>" not in sitemap:
            problems.append(f"sitemap.xml lacks {loc}")
    # Every page with alternates lists itself and the others, each of them exists, is in the sitemap and lists the page back.
    alternates_of = {}
    for rel in scans:
        found = re.findall(r'<link rel="alternate" hreflang="([^"]+)" href="([^"]+)">', (out / rel).read_text())
        if found:
            alternates_of[rel] = {code: url for code, url in found}
    for rel, alts in alternates_of.items():
        own = BASE_URL + rel
        if own not in alts.values():
            problems.append(f"{rel}: its hreflang alternates do not include the page itself")
        if "x-default" not in alts or "en" not in alts:
            problems.append(f"{rel}: its hreflang alternates lack en or x-default")
        for code, url in alts.items():
            target = url.removeprefix(BASE_URL)
            if not url.startswith(BASE_URL) or target not in scans:
                problems.append(f"{rel}: hreflang {code} points to {url}, which is not a page")
            elif f"<loc>{url}</loc>" not in sitemap:
                problems.append(f"{rel}: hreflang {code} points to {url}, which the sitemap does not list")
            elif code != "x-default" and own not in alternates_of.get(target, {}).values():
                problems.append(f"{target} does not list {rel} back")
    for rel in TOOL_PAGES:
        if rel in alternates_of and rel not in TRANSLATED_TOOLS:
            problems.append(f"{rel}: English-only tool page must not emit hreflang alternates")
    for rel in translated_pages:
        text = (out / rel).read_text()
        lang = re.search(r'<html lang="([^"]+)"', text).group(1)
        if lang == "en" or alternates_of.get(rel, {}).get(lang) != BASE_URL + rel:
            problems.append(f"{rel}: its <html lang> is {lang}, which is not the language it lists itself under")
    if len(re.findall("<loc>", sitemap)) != len(scans):
        problems.append("sitemap.xml lists a page that does not exist")
    if problems:
        sys.exit("The site has problems:\n  " + "\n  ".join(problems))


# ---------------------------------------------------------------- main


def main() -> None:
    release = json.loads(Path(sys.argv[1]).read_text())
    out = Path(sys.argv[2])

    values = {"VERSION": release["tagName"].removeprefix("v")}
    missing = set()
    for t in TOOLS:
        if t.get("flag") and t["page"] in DISABLED_TOOLS:
            missing.add(t["flag"])
    for key, suffixes in ASSETS.items():
        suffixes = suffixes if isinstance(suffixes, tuple) else (suffixes,)
        found = next(
            (f for f in ([a for a in release["assets"] if a["name"].endswith(s)] for s in suffixes) if f), []
        )
        suffix = suffixes[0]
        if not found and key in OPTIONAL:
            missing.add(key)
            continue
        if len(found) != 1:
            sys.exit(f"expected one asset ending with {suffix!r}, found {len(found)}")
        values[f"{key}_URL"] = found[0]["url"]
        values[f"{key}_SIZE"] = size(found[0]["size"])

    index_html = (SITE / "index.html").read_text()
    devices = json.loads((SITE / "devices.json").read_text())["devices"]
    all_models = models(devices)
    tested = tested_memories()
    check_lgs_guide(all_models)
    counts = article_counts(all_models)
    values["MEMORY_MATRIX"] = memory_matrix(tested)
    values["RAZER_MICE"] = counts["razer_mice"]
    values["RAZER_KEYBOARDS"] = counts["razer_keyboards"]
    # The Corsair page counts its models from devices.json, in English and in its translations.
    corsair = [m for m in all_models if m["brand"] == "Corsair"]
    for kind, key in (("mouse", "MICE"), ("keyboard", "KEYBOARDS"), ("receiver", "RECEIVERS")):
        values[f"CORSAIR_{key}"] = str(sum(m["kind"] == kind for m in corsair))
    snippets = check_snippet(
        "index.html",
        re.search(r"<title>(.*?)</title>", index_html).group(1),
        re.search(r'<meta name="description" content="([^"]*)">', index_html).group(1),
    )
    rows = rows_of(index_html)
    if problems := misplaced_supported(index_html, all_models):
        sys.exit("The catalogue of index.html is wrong:\n  " + "\n  ".join(problems))
    # The catalogue row of a supported model says who confirmed it.
    for m in all_models:
        if m["level"] != "supported" or not credit(m):
            continue
        pattern = re.compile(
            r'(<tr class="dev" data-models="' + re.escape(html.escape(m["name"], quote=False)) + r'"[^>]*>.*?<span class="dev-does">.*?</span>)',
            re.S,
        )
        index_html, _ = pattern.subn(lambda r: r.group(1) + f'<span class="dev-credit">{credit(m)}</span>', index_html, count=1)
        # A model confirmed lately may still sit in a shared row of the experimental list: its page has the credit.
    for level, (_, _, text) in LEVELS.items():
        if level not in ("supported", "recognized"):
            assert text in index_html, f"the level heading for {level} is not on the main page: update LEVELS in build.py"
    disclaimer = re.search(r'<p class="small disclaimer">(.*?)</p>', index_html, re.S).group(1)
    for brand in {d["brand"] for d in devices}:
        assert brand in disclaimer, f"the footer of index.html does not say it is not affiliated with {brand}"
    values.update(SITE_URL=BASE_URL, DISCLAIMER=disclaimer)
    device_pages = load_device_pages(all_models)
    software = software_application(index_html, values["VERSION"])
    index_html = link_brands(index_html, all_models)
    # Share the model pages with the local finder, including each revision's own level.
    search = json.loads((SITE / "catalog-index.json").read_text())["models"]
    assert {m["page"] for m in search} == {m["page"] for m in all_models}, "run cargo xtask gen"
    search_by_page = {m["page"]: m for m in search}
    catalogue = {}
    for model in search:
        levels = {}
        for variant in model["variants"]:
            for key in [*variant["usb_ids"], variant.get("wireless_id"), variant.get("bluetooth_id")]:
                if key:
                    levels[key] = variant["level"]
        catalogue[model["name"]] = [model["brand"], model["page"], levels, model["aliases"]]
    assert len(catalogue) == len(all_models), "ambiguous data-models name in the finder"
    index = json.dumps([catalogue, {key: value[0] for key, value in LEVELS.items()}], separators=(",", ":"))

    if out.exists():
        shutil.rmtree(out)
    (out / "screenshots").mkdir(parents=True)
    (out / "devices").mkdir()

    def page_values(page: str, root: str, **extra) -> dict:
        url = BASE_URL + ("" if page == "index.html" else page)
        return {**values, "ROOT": root, "PAGE_URL": url, "PAGE_URL_SHORT": url.removeprefix("https://").rstrip("/"), **extra}

    languages = {code: load_language(code) for code in LANGS}
    slugs = {code: {page: tr[f"slug {page}"] for page in translated_into(code)} for code, tr in languages.items()}
    wanted_models = [m for m in all_models if m["level"] not in ("supported", "recognized")]
    active_tools = enabled_tools()
    for page in SITE.glob("*.html"):
        if page.name in TOOL_PAGES and page.name in DISABLED_TOOLS:
            continue
        extra = {}
        root = "./"
        if page.name in TOOL_PAGES:
            spec_tool = TOOL_PAGES[page.name]
            snippets += check_snippet(page.name, spec_tool["title"], spec_tool["description"])
            trail_items = [("PeriHub", ""), ("Tools", "tools.html")]
            if not spec_tool.get("is_index"):
                trail_items.append((spec_tool["name"], page.name))
            trail, trail_ld = crumbs(trail_items)
            ld_nodes = [trail_ld]
            if not spec_tool.get("is_index"):
                ld_nodes.append(web_application(spec_tool["name"], spec_tool["description"], page.name, "en"))
            extra = {
                "TITLE": esc(spec_tool["title"]),
                "DESCRIPTION": esc(spec_tool["description"]),
            }
            source = page.read_text().replace("%%CRUMBS%%", trail).replace(
                "%%JSON_LD%%", json_ld({"@context": "https://schema.org", "@graph": ld_nodes})
            )
            if spec_tool.get("is_index"):
                source = source.replace("%%TOOL_CARDS%%", tool_cards())
            if page.name == "usb-id-lookup.html":
                source = source.replace("%%LOOKUP_STRINGS%%", "").replace("%%LOOKUP_DATA%%", lookup_data(search))
            else:
                source = source.replace("%%TOOL_STRINGS%%", "")
        elif page.name == "help-test.html":
            extra = {
                "TITLE": "Wanted: testers for gaming mice and keyboards | PeriHub",
                "DESCRIPTION": (
                    f"{len(wanted_models)} mice, keyboards and receivers are recognized by PeriHub but nobody has tried them yet. "
                    "If you own one, a test report of a couple of minutes confirms it for everyone."
                ),
                "COUNT": str(len(wanted_models)),
                "WANTED": wanted(all_models),
            }
        elif page.name in ARTICLES:
            title, text = (t.format_map(counts) for t in ARTICLES[page.name])
            snippets += check_snippet(page.name, title, text)
            extra = {"TITLE": esc(title), "DESCRIPTION": esc(text)}
            extra |= brand_board(page.name, search, root)
            if page.name == "logitech-onboard-memory.html":
                extra |= onboard_guide(all_models, tested)
        elif page.name == "press.html":
            extra = press(all_models, index_html)
        elif page.name in ("index.html", "privacy.html"):
            root = ""  # these two write their own links
        if page.name not in TOOL_PAGES:
            source = index_html if page.name == "index.html" else page.read_text()
        if page.name in ("index.html", "help-test.html"):
            source = source.replace('class="finder" hidden', f'class="finder" hidden data-index="{html.escape(index)}"')
        if page.name == "field-reports.html":
            extra["JSON_LD"] = "%%JSON_LD%%"
        text = render(source, page_values(page.name, root, **extra), missing, root)
        if page.name == "field-reports.html":
            raw_desc = ARTICLES[page.name][1].format_map(counts)
            text = text.replace("%%JSON_LD%%", field_reports_json_ld(text, raw_desc, page.name, "en"))
        if page.name in TRANSLATED or page.name in SELECTIVE_TRANSLATIONS:
            text = add_languages(text, "en", page.name, slugs, "Language")
        (out / page.name).write_text(text)

    template = (SITE / "templates" / "device.html").read_text()
    for m in all_models:
        full = full_name(m)
        label, led, _ = LEVELS[m["level"]]
        row = rows.get(m["name"])
        assert row, f"{full}: no row of the device list on the main page says what PeriHub does with it"
        body = template
        for key, chunk in {
            "%%ACCESS%%": (
                '<p class="access-note"><b>Linux access</b> · PeriHub ships no udev rule for these IDs. '
                'Your user account may lack permission to open this device.</p>'
                if m["usb_ids"] and all(item["kind"] == "closed" for item in m["linux"]) else ""
            ),
            "%%VARIANT%%": (
                '<p class="access-note">Support varies by revision. Check your USB ID under '
                '<a href="#connection">Connection details</a> before changing settings.</p>'
                if len(set(m["levels"].values())) > 1 else ""
            ),
            "%%HELP%%": help_box(m, full),
            "%%GUIDE%%": setup_guide(m, device_pages["models"].get(full, {})),
            "%%DOES%%": does(m, row),
            "%%TOOLS%%": device_tools(m),
            "%%EVIDENCE%%": evidence_section(m, search_by_page.get(m["page"]), device_pages["models"].get(full)),
            "%%SPEC%%": spec(m),
            "%%RELATED%%": related(m, all_models),
        }.items():
            body = body.replace(key, chunk)
        trail, trail_ld = crumbs([("PeriHub", ""), (m["brand"], brand_page(m["brand"])), (m["name"], m["page"])])
        for key, chunk in {
            "%%CRUMBS%%": trail,
            "%%MORE%%": more_about(m, device_pages["models"].get(full)),
            "%%JSON_LD%%": json_ld({"@context": "https://schema.org", "@graph": [trail_ld, software]}),
        }.items():
            body = body.replace(key, chunk)
        text = description(m, row)
        assert len(text) <= DESCRIPTION_MAX, f"{full}: its description has {len(text)} characters: {text}"
        extra = {
            "TITLE": esc(model_title(m)),
            "DESCRIPTION": esc(text),
            "KIND": KINDS[m["kind"]],
            "BRAND": esc(m["brand"]),
            "FULL_NAME": esc(full),
            "LED": led,
            "LEVEL": label,
            "LEAD": lead(m),
        }
        text = render(body, page_values(m["page"], "../", **extra), missing, "../")
        (out / m["page"]).write_text(text)

    brand_template = (SITE / "templates" / "brand.html").read_text()
    brands = sorted({m["brand"] for m in all_models}, key=str.lower)
    for brand in brands:
        of = [m for m in all_models if m["brand"] == brand]
        found = brand_values(brand, of, device_pages["brands"][brand], rows, [b for b in brands if b != brand])
        body = brand_template
        for key in ("CRUMBS", "JSON_LD", "LEAD", "TALLY", "LEVEL_SECTIONS", "MORE", "OTHER_BRANDS"):
            body = body.replace(f"%%{key}%%", found.pop(key))
        text = render(body, page_values(brand_page(brand), "../", **found), missing, "../")
        (out / brand_page(brand)).write_text(text)

    # The translated pages: the English page with its texts changed, and the links to the other translated pages followed.
    keep = {m["name"] for m in all_models} | {full_name(m) for m in all_models} | {"GitHub", "PeriHub"}
    translated_pages, problems = [], []
    for code, tr in languages.items():
        used = set()
        disclaimer_text = translated_disclaimer(tr, disclaimer)
        for brand in {d["brand"] for d in devices}:
            assert brand in disclaimer_text, f"{code}: the translated footer does not say it is not affiliated with {brand}"
        for page in translated_into(code):
            rel = f"{code.lower()}/{slugs[code][page]}"
            title_text, description_text = (tr[f"{what} {page}"].format_map(counts) for what in ("title", "description"))
            snippets += check_snippet(rel, title_text, description_text)
            found = []

            def transform(text: str) -> str:
                text, missing_here, used_here = translate_page(text, tr, keep, disclaimer_text)
                text = translate_json_ld(text, tr, missing_here, used_here)
                strings = tool_strings(tr, missing_here, used_here, page) if page in TRANSLATED_TOOLS else ""
                text = re.sub(
                    r"%%ROOT%%(" + "|".join(map(re.escape, translated_into(code))) + r")(?=[\"#])", lambda m: slugs[code][m.group(1)], text
                )
                left = english_left(text)
                if left:
                    missing_here.append(f"text outside the segments: {left[:80]}")
                if page in TRANSLATED_TOOLS:  # after the check for English left: the names and notes of the catalog are English
                    spec_tool = TOOL_PAGES[page]
                    if spec_tool.get("is_index"):
                        tools_name = visible(tr.get(key_of("Tools"), "Tools"))
                        _, trail_ld = crumbs([("PeriHub", ""), (tools_name, rel)])
                        data = [trail_ld]
                        text = text.replace("%%TOOL_CARDS%%", tool_cards(tr, code, slugs, missing_here, used_here))
                    else:
                        names = [visible(tr.get(key_of(name), name)) for name in ("Tools", spec_tool["name"])]
                        tools_path = f"{code.lower()}/{slugs[code]['tools.html']}" if "tools.html" in slugs[code] else "tools.html"
                        _, trail_ld = crumbs([("PeriHub", ""), (names[0], tools_path), (names[1], rel)])
                        data = [trail_ld, web_application(names[1], description_text, rel, code)]
                        if page == "usb-id-lookup.html":
                            text = text.replace("%%LOOKUP_STRINGS%%", strings).replace("%%LOOKUP_DATA%%", lookup_data(search))
                        else:
                            text = text.replace("%%TOOL_STRINGS%%", strings)
                    text = text.replace("%%JSON_LD%%", json_ld({"@context": "https://schema.org", "@graph": data}))
                found.extend(missing_here)
                used.update(used_here)
                return text

            source = (SITE / page).read_text()
            if page in TRANSLATED_TOOLS:
                spec_tool = TOOL_PAGES[page]
                trail_items = [("PeriHub", ""), ("Tools", "tools.html")]
                if not spec_tool.get("is_index"):
                    trail_items.append((spec_tool["name"], page))
                trail, _ = crumbs(trail_items)
                source = source.replace("%%CRUMBS%%", trail)
            extra = {"TITLE": esc(title_text), "DESCRIPTION": esc(description_text)}
            if page == "field-reports.html":
                extra["JSON_LD"] = "%%JSON_LD%%"
            extra |= brand_board(page, search, "../", tr)
            text = render(source, page_values(rel, "../", **extra), missing, "../", transform)
            if page == "field-reports.html":
                text = text.replace("%%JSON_LD%%", field_reports_json_ld(text, description_text, rel, code))
            problems += [f"{rel}: {f}" for f in dict.fromkeys(found)]
            text = add_languages(text, code, page, slugs, tr["switch"], tr)
            (out / code.lower()).mkdir(exist_ok=True)
            (out / rel).write_text(text)
            translated_pages.append(rel)
        unused = sorted(k for k in tr if re.fullmatch(r"[0-9a-f]{8}", k) and k not in used)
        problems += [f"{code}.txt: @{k} is not used by any page: remove it" for k in unused]
    if problems:
        sys.exit("The translations are out of step with the English pages:\n  " + "\n  ".join(problems))
    if snippets:
        sys.exit("Titles and descriptions too long for search results:\n  " + "\n  ".join(snippets))

    needed_scripts = {"main.js", "usb-id.js"} | {s for t in active_tools for s in t["scripts"]}
    for name in ("style.css", "devices.json", "catalog-index.json", "desk.webp", *sorted(needed_scripts)):
        shutil.copy(SITE / name, out / name)
    for shot in (ROOT / "docs" / "screenshots").glob("*.png"):
        shutil.copy(shot, out / "screenshots" / shot.name)
    shutil.copy(ROOT / "docs" / "social-preview.png", out / "social-preview.png")
    shutil.copy(ROOT / "app" / "src-tauri" / "icons" / "64x64.png", out / "icon.png")
    for name, source in PRESS_FILES.items():
        (out / name).parent.mkdir(exist_ok=True)
        shutil.copy(ROOT / source, out / name)
    # The site is at the root of its own domain, where crawlers read robots.txt. The sitemap is also submitted by hand
    # in Google Search Console and Bing Webmaster Tools.
    (out / "robots.txt").write_text(f"User-agent: *\nDisallow:\n\nSitemap: {BASE_URL}sitemap.xml\n")
    webp = make_webp(out / "screenshots")
    group = {f"{code.lower()}/{slugs[code][page]}": (code, page) for code in LANGS for page in translated_into(code)}
    group.update({page: ("en", page) for page in [*TRANSLATED, *SELECTIVE_TRANSLATIONS]})
    labels = {"en": "Language", **{code: tr["switch"] for code, tr in languages.items()}}
    for path in sorted(out.rglob("*.html")):
        rel = path.relative_to(out).as_posix()
        text = with_social_tags(path.read_text(), rel)
        text = with_pictures(text, webp)
        path.write_text(with_footer_languages(text, rel, group, slugs, labels))
    pages = sorted(p.relative_to(out).as_posix() for p in out.rglob("*.html"))
    # <lastmod>: the day of the last commit to the page's source (the shared header, footer and style are left out: they would
    # date every page alike). Pages that show the latest release or the device list also change with them.
    published = (release.get("publishedAt") or "")[:10] or None
    data_date = git_date("site/devices.json", "site/templates/device.html")
    dates = {}

    def shows_release(name: str) -> bool:
        return bool(re.search(r"<!--include get-->|%%(?:VERSION|\w+_URL|\w+_SIZE)%%", (SITE / name).read_text()))

    def lastmod(page: str) -> str:
        if page.startswith("devices/"):
            found = [published, data_date]
        else:
            code, english = group.get(page, (None, page))
            found = [git_date(f"site/{english}")]
            if code and code != "en":
                found.append(git_date(f"site/i18n/{code.lower()}.txt"))
            if english in ("index.html", "help-test.html", "press.html"):
                found.append(data_date)  # their lists and counts come from the device tables
            if english in TOOL_PAGES:
                for script in TOOL_PAGES[english]["scripts"]:
                    found.append(git_date(f"site/{script}"))
            if english == "usb-id-lookup.html":
                found.append(git_date("site/catalog-index.json"))
            if shows_release(english):
                found.append(published)
        date = max(filter(None, found), default=None)
        return f"<lastmod>{date}</lastmod>" if date else ""

    def alternate_links(page: str) -> str:
        if page not in group:
            return ""
        _, english = group[page]
        links = [*alternates(english, slugs).items(), ("x-default", english)]
        return "".join(f'<xhtml:link rel="alternate" hreflang="{code}" href="{BASE_URL}{path}"/>' for code, path in links)

    urls = ""
    for page in pages:
        urls += f"  <url><loc>{BASE_URL}{'' if page == 'index.html' else page}</loc>{lastmod(page)}{alternate_links(page)}</url>\n"
    (out / "sitemap.xml").write_text(
        '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" '
        f'xmlns:xhtml="http://www.w3.org/1999/xhtml">\n{urls}</urlset>\n'
    )
    check(
        out,
        [m["page"] for m in all_models],
        [m["page"] for m in wanted_models],
        translated_pages,
        {m["page"]: brand_page(m["brand"]) for m in all_models},
        release=release,
        active_tools=active_tools,
        translated_tools={rel: page for rel, (code, page) in group.items() if code != "en" and page in TRANSLATED_TOOLS},
    )
    # Redirect stubs are not indexable content; write them after validating the canonical pages and sitemap.
    write_device_redirects(out, pages)
    print(f"PeriHub {values['VERSION']} → {out}: {len(all_models)} model pages")


if __name__ == "__main__":
    main()
