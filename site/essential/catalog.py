"""Server-rendered device directory for the PeriHub essential devices page.

Public API:
    render(src: pathlib.Path, lang: str) -> str
"""

from __future__ import annotations

import html
from html.parser import HTMLParser
import json
import pathlib
import re
from typing import Any


_GENERIC_H2S = frozenset({
    "Connection details",
    "Available features",
    "Documented test evidence",
    "Get PeriHub",
    "Own one? Help confirm it",
    "Not supported yet",
    "Test reports",
    "Confirmed test and remaining limits",
})

_ORPHAN_LINK_HREF_PARTS = (
    "field-reports.html",
    "#logitech",
    "logitech-onboard-memory.html",
    "#get",
    "#devices",
    "help-test.html",
)

_FAMILY_PREFIX_RE = re.compile(
    r"^(?:"
    r"\d+\s+(?:mice|keyboards|ROG and TUF mice)"
    r"(?:\s+and\s+\d+\s+(?:mice|keyboards))?"
    r"(?:\s+with a cable)?"
    r"|BlackWidow\s+V3[^:]*"
    r"|Apex\s+7,\s+Apex\s+7\s+TKL[^:]*"
    r"|MM530,\s+MM711[^:]*"
    r"|Model\s+O/O-[^:]*"
    r"|G9,\s+G9x[^:]*"
    r"|G500s,\s+G700s[^:]*"
    r"|Kone\s+Pure,\s+Kone\s+XTD[^:]*"
    r"|Devices\s+on\s+a\s+Logi\s+Bolt[^:]*"
    r"|RGB\s+keyboards\s+with\s+an\s+EVision[^:]*"
    r"|Mice\s+with\s+a\s+YJX[^:]*"
    r"):\s*",
    re.IGNORECASE,
)

_PARTICULAR_RE = re.compile(r"^Particular to this model:\s*", re.IGNORECASE)

_BOILERPLATE_RES = (
    re.compile(r"\s*Changes are at your own risk.*$", re.IGNORECASE),
    re.compile(r"\s*Saving to the device['’]s memory asks you to tick.*$", re.IGNORECASE),
    re.compile(r"\s*Logitech removed Logitech Gaming Software[^.]*\.", re.IGNORECASE),
    re.compile(r"\s*Which Logitech G mice are supported\?", re.IGNORECASE),
    re.compile(r"\s*What this mouse keeps in its memory[^.]*\.", re.IGNORECASE),
    re.compile(
        r"\s*Tested on a real (?:mouse|keyboard|keypad)(?:,\s*on\s+(?:Windows|Linux))?\.",
        re.IGNORECASE,
    ),
    re.compile(
        r"\s*Found and read without errors by a user(?:,\s*on\s+(?:Windows|Linux))?\.",
        re.IGNORECASE,
    ),
    re.compile(r";\s*on\s+\d+\s+of\s+them\s+one\s+colour,\s+not\s+saved", re.IGNORECASE),
)

_SOFTWARE_VERSION_RE = re.compile(r'"softwareVersion"\s*:\s*"([^"]+)"')
_META_VERSION_RE = re.compile(r"\bVersion\s+(\d+\.\d+\.\d+)\b")

# Release-specific caveats distinguishing development-branch changes from a
# specific stable release. Applied ONLY when the built source matches that
# release version.
_RELEASE_CAVEATS: dict[str, dict[str, dict[str, Any]]] = {
    "0.20.0": {
        "logitech-pro-x2-superstrike": {
            "level": "read_only",
            "no_stable_download": True,
            "note": {
                "en": (
                    "Development branch only (not in stable release 0.20.0). "
                    "Kept strictly read-only because profile format 8 is undocumented: "
                    "reads DPI, polling rate, battery, and profile 1 over the LIGHTSPEED "
                    "receiver; saving and onboard mode switching stay off. "
                    "USB cable and Linux are untested."
                ),
                "it": (
                    "Solo nel ramo di sviluppo (non nella versione stabile 0.20.0). "
                    "Mantenuto in sola lettura perché il formato profilo 8 non è documentato: "
                    "legge DPI, polling rate, batteria e profilo 1 tramite ricevitore LIGHTSPEED; "
                    "salvataggio e cambio modalità onboard restano disattivati. "
                    "Cavo USB e Linux non testati."
                ),
            },
        },
        "logitech-g915": {
            "level": "read_only",
            "note": {
                "en": (
                    "Read-only in stable release 0.20.0. Experimental control over "
                    "USB cable (interface 2) is in the development branch only and "
                    "untested on Windows hardware."
                ),
                "it": (
                    "Solo lettura nella versione stabile 0.20.0. Il controllo sperimentale "
                    "via cavo USB (interfaccia 2) è solo nel ramo di sviluppo e non è "
                    "stato provato su hardware Windows."
                ),
            },
        },
        "corsair-scimitar-rgb-elite": {
            "level": "supported",
            "note": {
                "en": (
                    "Hardware confirmation (issue #375 by Luminous-Lua) is in the "
                    "development branch and not yet in stable release 0.20.0. "
                    "Only reading is recorded in that report; write, read-back, "
                    "persistence, and restore are unrecorded."
                ),
                "it": (
                    "La conferma su hardware reale (issue #375 di Luminous-Lua) è nel "
                    "ramo di sviluppo e non ancora nella versione stabile 0.20.0. Nel report è "
                    "registrata solo la lettura; scrittura, rilettura, persistenza e "
                    "ripristino non sono documentati."
                ),
            },
        },
    },
}

# Concise translated model facts for featured models (used directly in EN and IT
# so Italian never falls back to raw English prose on key models).
_FEATURED_MODEL_FACTS: dict[str, dict[str, str]] = {
    "logitech-g305": {
        "en": (
            "Wireless through its LIGHTSPEED receiver only (no wired data mode). "
            "Saves require a tested format, at least 15% battery, and use a 15-second undo."
        ),
        "it": (
            "Solo wireless tramite ricevitore LIGHTSPEED (nessuna modalità dati via cavo). "
            "Il salvataggio richiede un formato testato, almeno il 15% di batteria e usa "
            "un annullamento temporizzato di 15 secondi."
        ),
    },
    "logitech-g603": {
        "en": (
            "Wireless through its LIGHTSPEED receiver only (no wired data mode). "
            "Support depends on the onboard memory format reported by the mouse."
        ),
        "it": (
            "Solo wireless tramite ricevitore LIGHTSPEED (nessuna modalità dati via cavo). "
            "Il supporto dipende dal formato della memoria onboard riportato dal mouse."
        ),
    },
    "logitech-g502-hero": {
        "en": (
            "Profiles, DPI, polling rate, buttons, G-Shift, macros, and lighting, "
            "all saved in onboard memory."
        ),
        "it": (
            "Profili, DPI, polling rate, pulsanti, G-Shift, macro e illuminazione, "
            "tutti salvati nella memoria onboard del mouse."
        ),
    },
    "logitech-g502-x-plus": {
        "en": (
            "Onboard memory support depends on the reported format: format 5 "
            "(255-byte sectors) supports USB cable saves; receiver saves are experimental; "
            "format 10 is read-only over the receiver; lighting saves require a USB cable."
        ),
        "it": (
            "Il supporto alla memoria onboard dipende dal formato riportato: il formato 5 "
            "(settori da 255 byte) supporta il salvataggio via cavo USB; il salvataggio "
            "tramite ricevitore è sperimentale; il formato 10 è in sola lettura tramite "
            "ricevitore; il salvataggio dell'illuminazione richiede il cavo USB."
        ),
    },
    "logitech-g604": {
        "en": (
            "Onboard memory support depends on the reported format. Bluetooth limits "
            "polling rate to about 133 Hz even when 1000 Hz is saved; use the LIGHTSPEED "
            "receiver for 1000 Hz."
        ),
        "it": (
            "Il supporto alla memoria onboard dipende dal formato riportato. Il Bluetooth "
            "limita il polling rate a circa 133 Hz anche se nel profilo è salvato 1000 Hz; "
            "usa il ricevitore LIGHTSPEED per 1000 Hz."
        ),
    },
    "steelseries-apex-3-tkl": {
        "en": (
            "8-zone lighting, brightness, and key remapping on both layers, saved in "
            "the keyboard. Fixed colours stay after quitting PeriHub but reset on USB "
            "power loss; moving and reactive effects need PeriHub running."
        ),
        "it": (
            "Illuminazione a 8 zone, luminosità e rimappatura dei tasti su entrambi i "
            "livelli, salvati nella tastiera. I colori fissi restano dopo la chiusura di "
            "PeriHub ma si azzerano scollegando l'USB; gli effetti dinamici e reattivi "
            "richiedono PeriHub attivo."
        ),
    },
    "logitech-g213-prodigy": {
        "en": (
            "Lighting sent without saving to memory: one colour for the whole keyboard "
            "or for each of its five zones, breathing, colour cycle, and waves."
        ),
        "it": (
            "Illuminazione inviata senza salvataggio in memoria: un colore per l'intera "
            "tastiera o per ciascuna delle cinque zone, respiro, ciclo colori e onde."
        ),
    },
}

# Receiver-specific descriptions: never describe family mouse/keyboard functions
# on a receiver entry.
_RECEIVER_NOTES: dict[str, dict[str, str]] = {
    "logitech-lightspeed-receiver": {
        "en": (
            "USB wireless receiver for paired Logitech LIGHTSPEED devices. "
            "Available controls depend on the paired device."
        ),
        "it": (
            "Ricevitore wireless USB per dispositivi Logitech LIGHTSPEED abbinati. "
            "I controlli disponibili dipendono dal dispositivo abbinato."
        ),
    },
    "logitech-logi-bolt-receiver": {
        "en": (
            "USB wireless receiver for paired Logi Bolt devices. "
            "Available controls depend on the paired device."
        ),
        "it": (
            "Ricevitore wireless USB per dispositivi Logi Bolt abbinati. "
            "I controlli disponibili dipendono dal dispositivo abbinato."
        ),
    },
    "logitech-unifying-receiver": {
        "en": (
            "USB wireless receiver for paired Logitech Unifying devices. "
            "Available controls depend on the paired device."
        ),
        "it": (
            "Ricevitore wireless USB per dispositivi Logitech Unifying abbinati. "
            "I controlli disponibili dipendono dal dispositivo abbinato."
        ),
    },
    "logitech-nano-receiver": {
        "en": (
            "USB wireless receiver for paired Logitech Nano devices (read-only)."
        ),
        "it": (
            "Ricevitore wireless USB per dispositivi Logitech Nano abbinati (solo lettura)."
        ),
    },
}

_DEFAULT_RECEIVER_NOTE: dict[str, str] = {
    "en": (
        "USB wireless receiver for paired compatible devices. "
        "Controls apply to the paired device, not the receiver itself."
    ),
    "it": (
        "Ricevitore wireless USB per dispositivi compatibili abbinati. "
        "I controlli riguardano il dispositivo abbinato, non il ricevitore stesso."
    ),
}

_STATUS_ORDER = (
    "supported",
    "experimental",
    "read_only",
    "by_memory_format",
    "recognized",
)

_STRINGS: dict[str, dict[str, Any]] = {
    "en": {
        "search_label": "Search devices by model, alias, or USB ID",
        "search_placeholder": "Search model, alias, or USB ID (e.g. G502, 046d:c08b)",
        "brand_label": "Filter by brand",
        "all_brands": "All brands",
        "status_label": "Filter by status",
        "all_statuses": "All statuses",
        "clear": "Clear",
        "count_tpl": "{shown} of {total} devices",
        "count_one_tpl": "1 of {total} devices",
        "empty_title": "No matching devices.",
        "empty_hint": "Try a shorter name, a USB ID, or clear the active filters.",
        "reset": "Reset filters",
        "kinds": {
            "mouse": "Mouse",
            "keyboard": "Keyboard",
            "receiver": "Receiver",
        },
        "statuses": {
            "supported": "Supported",
            "experimental": "Experimental",
            "read_only": "Read-only",
            "by_memory_format": "By memory format",
            "recognized": "Recognized",
        },
        "transports": {
            "usb": "USB",
            "lightspeed_receiver": "LIGHTSPEED receiver",
            "bluetooth": "Bluetooth",
        },
        "dt_ids": "IDs & connections",
        "dt_os": "OS limits",
        "dt_features": "Feature notes",
        "dt_features_en": "Feature notes",
        "dt_evidence": "Test evidence",
        "dt_report_en": "Report notes",
        "dt_guide": "Guide",
        "dt_guide_en": "Guide",
        "wireless_prefix": "wireless",
        "bluetooth_prefix": "Bluetooth",
        "linux_closed": "Linux: not opened by default (no udev rule shipped; user account may lack permission)",
        "linux_interface": "Linux: opens interface {iface} via udev rule",
        "linux_whole": "Linux: opens all interfaces via udev rule",
        "linux_bluetooth": "Linux: opens Bluetooth HID node",
        "linux_receiver": "Linux: opens receiver HID++ interface via udev rule",
        "linux_via_receiver": "Linux: opened through a receiver",
        "windows_ro": "Windows: read-only for now",
        "evidence_maintainer": "Maintainer hardware check",
        "evidence_issue": "Issue #{issue} ({login})",
        "evidence_issue_anon": "Issue #{issue}",
        "ev_labels": {
            "read": "Read",
            "write_observed": "Write",
            "readback": "Read-back",
            "persistence_after_replug": "Persistence",
            "restore": "Restore",
        },
        "ev_values": {
            "confirmed": "confirmed",
            "supported_by_driver": "driver-implemented, untested",
            "unknown": "unrecorded",
            "not_applicable": "n/a",
        },
        "level_notes": {
            "experimental": (
                "Experimental — implemented in the driver, not yet tested on real hardware."
            ),
            "recognized": "Recognized by ID only; PeriHub sends nothing to this device yet.",
            "by_memory_format": (
                "Support depends on the onboard memory format reported by the mouse "
                "(supported, experimental, or read-only)."
            ),
        },
        "action_download": "Download",
        "action_download_diagnostics": "Download for diagnostics",
        "action_report": "Report / help test",
        "action_request": "Request support",
        "action_guides": "Guides",
        "copy_link": "Copy link",
        "copied": "Copied",
        "foot_prefix": "Need setup steps, downloads, or want to submit a test report?",
        "foot_download": "Download",
        "foot_guides": "Guides",
        "foot_contribute": "Contribute & report",
        "dir_aria": "Device compatibility directory",
    },
    "it": {
        "search_label": "Cerca dispositivi per modello, alias o ID USB",
        "search_placeholder": "Cerca modello, alias o ID USB (es. G502, 046d:c08b)",
        "brand_label": "Filtra per marca",
        "all_brands": "Tutte le marche",
        "status_label": "Filtra per stato",
        "all_statuses": "Tutti gli stati",
        "clear": "Azzera",
        "count_tpl": "{shown} di {total} dispositivi",
        "count_one_tpl": "1 di {total} dispositivi",
        "empty_title": "Nessun dispositivo trovato.",
        "empty_hint": "Prova un nome più breve, un ID USB o azzera i filtri attivi.",
        "reset": "Azzera filtri",
        "kinds": {
            "mouse": "Mouse",
            "keyboard": "Tastiera",
            "receiver": "Ricevitore",
        },
        "statuses": {
            "supported": "Supportato",
            "experimental": "Sperimentale",
            "read_only": "Solo lettura",
            "by_memory_format": "In base alla memoria",
            "recognized": "Riconosciuto",
        },
        "transports": {
            "usb": "USB",
            "lightspeed_receiver": "Ricevitore LIGHTSPEED",
            "bluetooth": "Bluetooth",
        },
        "dt_ids": "ID e connessioni",
        "dt_os": "Limiti OS",
        "dt_features": "Note funzioni",
        "dt_features_en": "Note funzioni (in inglese)",
        "dt_evidence": "Prove di test",
        "dt_report_en": "Note report (in inglese)",
        "dt_guide": "Guida",
        "dt_guide_en": "Guida (in inglese)",
        "wireless_prefix": "wireless",
        "bluetooth_prefix": "Bluetooth",
        "linux_closed": "Linux: non aperto di default (nessuna regola udev inclusa; possibili permessi mancanti)",
        "linux_interface": "Linux: apre solo l'interfaccia {iface} tramite regola udev",
        "linux_whole": "Linux: apre tutte le interfacce tramite regola udev",
        "linux_bluetooth": "Linux: apre il nodo HID Bluetooth",
        "linux_receiver": "Linux: apre l'interfaccia HID++ del ricevitore tramite regola udev",
        "linux_via_receiver": "Linux: aperto tramite ricevitore",
        "windows_ro": "Windows: solo lettura per ora",
        "evidence_maintainer": "Verifica hardware del manutentore",
        "evidence_issue": "Issue #{issue} ({login})",
        "evidence_issue_anon": "Issue #{issue}",
        "ev_labels": {
            "read": "Lettura",
            "write_observed": "Scrittura",
            "readback": "Rilettura",
            "persistence_after_replug": "Persistenza",
            "restore": "Ripristino",
        },
        "ev_values": {
            "confirmed": "confermata",
            "supported_by_driver": "nel driver, non testata",
            "unknown": "non registrata",
            "not_applicable": "n/d",
        },
        "level_notes": {
            "experimental": (
                "Sperimentale — implementato nel driver, non ancora testato su hardware reale."
            ),
            "recognized": "Riconosciuto solo tramite ID; PeriHub non invia ancora comandi a questo dispositivo.",
            "by_memory_format": (
                "Il supporto dipende dal formato della memoria onboard riportato dal mouse "
                "(supportato, sperimentale o solo lettura)."
            ),
        },
        "action_download": "Scarica",
        "action_download_diagnostics": "Scarica per la diagnosi",
        "action_report": "Invia report / testa",
        "action_request": "Richiedi supporto",
        "action_guides": "Guide",
        "copy_link": "Copia link",
        "copied": "Copiato",
        "foot_prefix": "Cerchi istruzioni, download o vuoi inviare un report di test?",
        "foot_download": "Scarica",
        "foot_guides": "Guide",
        "foot_contribute": "Contribuisci e segnala",
        "dir_aria": "Elenco compatibilità dispositivi",
    },
}


def _slugify(value: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", value.lower()).strip("-")


def _collapse_ws(text: str) -> str:
    text = re.sub(r"\s+", " ", text).strip()
    text = re.sub(r"\s+([.,;:])", r"\1", text)
    text = re.sub(r"(?:\s*·\s*)+$", "", text)
    return text.strip()


def _truncate_sentence(text: str, limit: int = 240) -> str:
    text = _collapse_ws(text)
    if len(text) <= limit:
        return text
    cut = text[:limit]
    last_dot = max(cut.rfind(". "), cut.rfind("; "))
    if last_dot >= limit // 2:
        return cut[: last_dot + 1].strip()
    last_space = cut.rfind(" ")
    if last_space > 0:
        return cut[:last_space].rstrip(" ,;:-·") + "…"
    return text


def _detect_release_version(root: pathlib.Path, models: list[dict[str, Any]]) -> str | None:
    """Read the stable release version declared by the built site source."""
    candidates: list[pathlib.Path] = [root / "index.html"]
    for m in models[:5]:
        page = m.get("page")
        if page:
            candidates.append(root / page)
    for path in candidates:
        if not path.is_file():
            continue
        raw = path.read_text(encoding="utf-8", errors="replace")
        mo = _SOFTWARE_VERSION_RE.search(raw) or _META_VERSION_RE.search(raw)
        if mo:
            return mo.group(1).strip()
    return None


_ISSUE_HREF_RE = re.compile(
    r"^https://github\.com/hex-dump/perihub/issues/(\d+)(?:[#?].*)?$",
    re.IGNORECASE,
)

_G305_EVIDENCE_HTML: dict[str, str] = {
    "en": (
        '<a href="https://github.com/hex-dump/perihub/issues/363">Issue #363</a> (Migumifan393) — '
        "Windows, PeriHub 0.17.0, LIGHTSPEED receiver: DPI 800 to 850 retained after reconnect; "
        'manual restore and timed undo returned to 800. <a href="guides.html#g305">Field report</a>'
    ),
    "it": (
        '<a href="https://github.com/hex-dump/perihub/issues/363">Issue #363</a> (Migumifan393) — '
        "Windows, PeriHub 0.17.0, ricevitore LIGHTSPEED: DPI da 800 a 850 mantenuti dopo la "
        "riconnessione; ripristino manuale e annullamento temporizzato tornati a 800. "
        '<a href="guides.html#g305">Report dal campo</a>'
    ),
}

# Curated signed-off Windows session-only test results keyed by exact
# (model_id, source_issue). Replaces generic unrecorded write/read-back/restore
# labels on public EN/IT catalog cards without changing driver levels or raw
# Rust evidence. Never promote #505.
_CURATED_SESSION_EVIDENCE: dict[tuple[str, int], dict[str, str]] = {
    ("artery-w669-keyboard-2e3c-c365", 301): {
        "version": "0.13.0",
        "kind": "brightness",
        "original": "100%",
        "changed": "75%",
    },
    ("corsair-scimitar-rgb", 320): {
        "version": "0.14.0",
        "kind": "dpi",
        "original": "800",
        "changed": "900",
    },
    ("evision-rgb-keyboard-320f-5000", 520): {
        "version": "0.18.1",
        "kind": "brightness",
        "original": "100%",
        "changed": "75%",
    },
    ("razer-blackwidow-v4-x", 528): {
        "version": "0.18.1",
        "kind": "brightness",
        "original": "100%",
        "changed": "99%",
    },
    ("razer-deathadder-chroma", 285): {
        "version": "0.13.0",
        "kind": "dpi",
        "original": "1800",
        "changed": "1850",
    },
    ("razer-deathadder-essential-2021", 323): {
        "version": "0.14.0",
        "kind": "dpi",
        "original": "500",
        "changed": "550",
    },
    ("razer-deathadder-v3-pro-wired", 299): {
        "version": "0.13.0",
        "kind": "dpi",
        "original": "1600",
        "changed": "1650",
    },
    ("razer-deathadder-v3-pro-wireless", 327): {
        "version": "0.14.0",
        "kind": "dpi",
        "original": "1600",
        "changed": "1650",
    },
    ("razer-huntsman-v2-tenkeyless", 479): {
        "version": "0.17.0",
        "kind": "brightness",
        "original": "100%",
        "changed": "99%",
    },
    ("razer-tartarus-v2", 436): {
        "version": "0.17.0",
        "kind": "brightness",
        "original": "100%",
        "changed": "99%",
    },
}


def _format_curated_session_evidence(entry: dict[str, str], lang_code: str) -> str:
    version = html.escape(entry["version"])
    original = html.escape(entry["original"])
    changed = html.escape(entry["changed"])
    kind = entry["kind"]
    if lang_code == "it":
        if kind == "brightness":
            return (
                f"Windows (solo sessione), PeriHub {version}: "
                f"luminosità cambiata da {original} a {changed}, "
                f"riletta come {changed}, ripristinata a {original}. "
                "Nessuna prova dopo la riconnessione."
            )
        return (
            f"Windows (solo sessione), PeriHub {version}: "
            f"DPI cambiati da {original} a {changed}, "
            f"riletti come {changed}, ripristinati a {original}. "
            "Nessuna prova dopo la riconnessione."
        )
    if kind == "brightness":
        return (
            f"Windows (session-only), PeriHub {version}: "
            f"brightness changed from {original} to {changed}, "
            f"read back as {changed}, restored to {original}. "
            "Persistence after reconnecting was not tested."
        )
    return (
        f"Windows (session-only), PeriHub {version}: "
        f"DPI changed from {original} to {changed}, "
        f"read back as {changed}, restored to {original}. "
        "Persistence after reconnecting was not tested."
    )


class _ModelPageParser(HTMLParser):
    """Extract Available features, spec details, issue links, and guides from built model HTML."""

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self._in_main = False
        self._section_depth = 0
        self._skip_section = False
        self._skip_div_depth = 0
        self._skip_a_depth = 0

        self._in_h2 = False
        self._current_h2: list[str] = []
        self._block_heading = ""
        self._block_paragraphs: list[str] = []

        self._in_p = False
        self._skip_p = False
        self._current_p: list[str] = []

        self._in_spec_dl = False
        self._in_spec_dt = False
        self._in_spec_dd = False
        self._current_dt: list[str] = []
        self._current_dd: list[str] = []
        self._last_dt = ""

        self.spec_details: dict[str, str] = {}
        self.available_features_paragraphs: list[str] = []
        self.particular_text = ""
        self.capabilities_text = ""
        self.issue_numbers: list[int] = []
        self.guides: list[tuple[str, str]] = []

    def _flush_block(self) -> None:
        heading = self._block_heading
        paras = [p for p in self._block_paragraphs if p]
        self._block_heading = ""
        self._block_paragraphs = []
        if not heading or not paras:
            return

        if heading == "Available features":
            self.available_features_paragraphs.extend(paras)
            for p in paras:
                if _PARTICULAR_RE.match(p):
                    self.particular_text = _collapse_ws(_PARTICULAR_RE.sub("", p))
            self.capabilities_text = _collapse_ws(" ".join(self.available_features_paragraphs))
        elif heading in ("Test reports", "Confirmed test and remaining limits"):
            return
        elif heading not in _GENERIC_H2S and not heading.startswith("Other "):
            self.guides.append((heading, _truncate_sentence(paras[0], 220)))

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        attr_map = dict(attrs)
        cls = (attr_map.get("class") or "").split()

        if tag == "main":
            self._in_main = True
            return
        if not self._in_main:
            return

        if tag == "section":
            self._section_depth += 1
            if self._section_depth == 1:
                self._flush_block()
                self._skip_section = (attr_map.get("id") or "") == "setup"
            return

        if self._skip_section:
            return

        if tag == "div":
            if self._skip_div_depth > 0:
                self._skip_div_depth += 1
                return
            if "setup-proof" in cls or "get" in cls:
                self._skip_div_depth = 1
                return

        if self._skip_div_depth > 0:
            return

        if tag == "dl" and "spec" in cls:
            self._in_spec_dl = True
            return
        if self._in_spec_dl:
            if tag == "dt":
                self._in_spec_dt = True
                self._current_dt = []
            elif tag == "dd":
                self._in_spec_dd = True
                self._current_dd = []
            return

        if tag == "h2" and self._section_depth == 1:
            self._flush_block()
            self._in_h2 = True
            self._current_h2 = []
            return

        if tag == "p":
            self._in_p = True
            self._skip_p = (
                "device-tools" in cls
                or "small" in cls
                or "setup-proof-meta" in cls
                or "setup-proof-title" in cls
            )
            self._current_p = []
            return

        if tag == "a":
            raw_href = (attr_map.get("href") or "").strip()
            issue_mo = _ISSUE_HREF_RE.match(raw_href)
            if issue_mo:
                issue_num = int(issue_mo.group(1))
                if issue_num not in self.issue_numbers:
                    self.issue_numbers.append(issue_num)
            if self._in_p and not self._skip_p:
                href = raw_href.lower()
                if any(part in href for part in _ORPHAN_LINK_HREF_PARTS):
                    self._skip_a_depth += 1

    def handle_endtag(self, tag: str) -> None:
        if tag == "main":
            self._flush_block()
            self._in_main = False
            return
        if not self._in_main:
            return

        if tag == "section" and self._section_depth > 0:
            if self._section_depth == 1:
                if not self._skip_section:
                    self._flush_block()
                self._skip_section = False
            self._section_depth -= 1
            return

        if self._skip_section:
            return

        if tag == "div" and self._skip_div_depth > 0:
            self._skip_div_depth -= 1
            return
        if self._skip_div_depth > 0:
            return

        if self._in_spec_dl:
            if tag == "dt" and self._in_spec_dt:
                self._in_spec_dt = False
                self._last_dt = _collapse_ws("".join(self._current_dt))
            elif tag == "dd" and self._in_spec_dd:
                self._in_spec_dd = False
                if self._last_dt:
                    self.spec_details[self._last_dt] = _collapse_ws("".join(self._current_dd))
            elif tag == "dl":
                self._in_spec_dl = False
            return

        if tag == "a" and self._skip_a_depth > 0:
            self._skip_a_depth -= 1
            return

        if tag == "h2" and self._in_h2:
            self._in_h2 = False
            self._block_heading = _collapse_ws("".join(self._current_h2))
            self._block_paragraphs = []
            return

        if tag == "p" and self._in_p:
            self._in_p = False
            self._skip_a_depth = 0
            text = _collapse_ws("".join(self._current_p))
            if text and not self._skip_p:
                self._block_paragraphs.append(text)
            self._skip_p = False

    def handle_data(self, data: str) -> None:
        if not self._in_main or self._skip_section or self._skip_div_depth > 0:
            return
        if self._in_spec_dt:
            self._current_dt.append(data)
            return
        if self._in_spec_dd:
            self._current_dd.append(data)
            return
        if self._in_h2:
            self._current_h2.append(data)
            return
        if self._in_p and not self._skip_p and self._skip_a_depth == 0:
            self._current_p.append(data)


def _parse_model_html(path: pathlib.Path) -> _ModelPageParser | None:
    if not path.is_file():
        return None
    parser = _ModelPageParser()
    parser.feed(path.read_text(encoding="utf-8", errors="replace"))
    parser.close()
    return parser


def _clean_capability_text(raw: str, model_id: str = "") -> str:
    text = _collapse_ws(raw)
    if not text:
        return ""
    text = _FAMILY_PREFIX_RE.sub("", text)
    for pattern in _BOILERPLATE_RES:
        text = pattern.sub("", text)
    # Remove sibling-model-only clauses on models they do not describe.
    if "crazylight" not in model_id.lower():
        text = re.sub(r"\s*Lift-off too on the CrazyLight\.?", "", text, flags=re.IGNORECASE)
    text = _collapse_ws(text).strip(" ;,")
    low = text.lower()
    if low.startswith("for a logitech g mouse with onboard memory"):
        return ""
    if low.startswith("recognized, but perihub sends nothing"):
        return ""
    if not text or text == ".":
        return ""
    return text


def _extract_feature_note(
    model: dict[str, Any],
    parsed: _ModelPageParser | None,
    effective_level: str,
    lang_code: str,
) -> tuple[str, bool]:
    """Return (feature_text, is_localized) for a model.

    is_localized is True when the returned text is already in lang_code
    (or lang_code == 'en'). When False on a non-English page, the caller
    marks the field explicitly as English with lang="en".
    """
    model_id = str(model["id"])
    kind = str(model.get("kind") or "")

    # Receivers: never describe family mouse/keyboard functions on a receiver.
    if kind == "receiver":
        rec_note = _RECEIVER_NOTES.get(model_id, _DEFAULT_RECEIVER_NOTE)
        return rec_note.get(lang_code, rec_note["en"]), True

    # Featured models with concise translated facts.
    if model_id in _FEATURED_MODEL_FACTS:
        fact = _FEATURED_MODEL_FACTS[model_id]
        return fact.get(lang_code, fact["en"]), True

    if effective_level == "recognized":
        return "", True

    variants: list[dict[str, Any]] = list(model.get("variants") or [])
    variant_notes: list[str] = []
    for v in variants:
        vn = _collapse_ws(str(v.get("note") or ""))
        if vn and vn not in variant_notes:
            variant_notes.append(vn)

    # Prefer model-specific "Particular to this model:" or variant notes over
    # generic multi-model family prose so we never attribute unsupported family
    # features to a specific model (especially experimental units).
    particular = _clean_capability_text(parsed.particular_text, model_id) if parsed else ""
    if particular:
        return _truncate_sentence(particular, 240), (lang_code == "en")

    if variant_notes:
        return _truncate_sentence(" · ".join(variant_notes), 240), (lang_code == "en")

    # Fallback: non-"Particular" Available features paragraphs.
    if parsed and parsed.available_features_paragraphs:
        non_particular = [
            p for p in parsed.available_features_paragraphs if not _PARTICULAR_RE.match(p)
        ]
        cleaned = _clean_capability_text(" ".join(non_particular), model_id)
        if cleaned:
            return _truncate_sentence(cleaned, 240), (lang_code == "en")

    return "", True


def _format_connections(variants: list[dict[str, Any]], strings: dict[str, Any]) -> str:
    parts: list[str] = []
    t_labels = strings["transports"]
    seen: set[str] = set()
    for v in variants:
        id_chunks: list[str] = []
        for uid in v.get("usb_ids") or []:
            id_chunks.append(f"<code>{html.escape(uid)}</code>")
        if v.get("wireless_id"):
            id_chunks.append(
                f"{html.escape(strings['wireless_prefix'])} "
                f"<code>{html.escape(str(v['wireless_id']))}</code>"
            )
        if v.get("bluetooth_id"):
            id_chunks.append(
                f"{html.escape(strings['bluetooth_prefix'])} "
                f"<code>{html.escape(str(v['bluetooth_id']))}</code>"
            )
        transports = [
            html.escape(t_labels.get(t, t)) for t in (v.get("transports") or [])
        ]
        chunk = ", ".join(id_chunks)
        if transports:
            chunk = f"{chunk} ({', '.join(transports)})" if chunk else ", ".join(transports)
        if chunk and chunk not in seen:
            seen.add(chunk)
            parts.append(chunk)
    return " · ".join(parts)


def _format_os_limits(
    variants: list[dict[str, Any]],
    raw_cap: str,
    parsed: _ModelPageParser | None,
    strings: dict[str, Any],
) -> str:
    linux_notes: list[str] = []
    spec_linux = (parsed.spec_details.get("Opened on Linux") or "").lower() if parsed else ""

    for v in variants:
        lk = v.get("linux") or {}
        kind = lk.get("kind")
        transports = v.get("transports") or []
        if kind == "closed" or lk.get("open_by_default") is False:
            if "usb" not in transports and "lightspeed_receiver" in transports:
                note = strings["linux_via_receiver"]
            elif "usb" not in transports and "bluetooth" in transports:
                note = strings["linux_bluetooth"]
            elif "through a receiver" in spec_linux:
                note = strings["linux_via_receiver"]
            else:
                note = strings["linux_closed"]
        elif kind == "interface":
            iface = lk.get("interface", 0)
            note = strings["linux_interface"].format(iface=iface)
        elif kind == "receiver_hidpp":
            note = strings["linux_receiver"]
        elif kind == "whole":
            if transports == ["bluetooth"]:
                note = strings["linux_bluetooth"]
            else:
                note = strings["linux_whole"]
        else:
            note = strings["linux_closed"]
        if note not in linux_notes:
            linux_notes.append(note)

    # Preserve Windows read-only when capability text states it; do not claim
    # unverified Windows HID/driver facts on variants without evidence.
    notes = list(linux_notes)
    if "on windows read-only" in raw_cap.lower():
        notes.append(strings["windows_ro"])
    return " · ".join(notes)


def _format_evidence(
    model_id: str,
    variants: list[dict[str, Any]],
    parsed: _ModelPageParser | None,
    strings: dict[str, Any],
    lang_code: str,
) -> str:
    if model_id == "logitech-g305":
        return _G305_EVIDENCE_HTML.get(lang_code, _G305_EVIDENCE_HTML["en"])

    items: list[str] = []
    seen_issues: set[int] = set()
    ev_labels = strings["ev_labels"]
    ev_values = strings["ev_values"]

    for v in variants:
        cb = v.get("confirmed_by")
        if not cb:
            continue
        issue_num: int | None = None
        if cb.get("maintainer"):
            ref = html.escape(strings["evidence_maintainer"])
        elif cb.get("issue"):
            issue_num = int(cb["issue"])
            seen_issues.add(issue_num)
            issue_url = f"https://github.com/hex-dump/perihub/issues/{issue_num}"
            issue_link = f'<a href="{issue_url}">Issue #{issue_num}</a>'
            if cb.get("login"):
                ref = f'{issue_link} ({html.escape(str(cb["login"]))})'
            else:
                ref = issue_link
        else:
            ref = ""

        curated = (
            _CURATED_SESSION_EVIDENCE.get((model_id, issue_num))
            if issue_num is not None
            else None
        )
        if curated is not None:
            summary = _format_curated_session_evidence(curated, lang_code)
            line = f"{ref} — {summary}" if ref else summary
            if line and line not in items:
                items.append(line)
            continue

        fe = v.get("feature_evidence") or {}
        checks: list[str] = []
        for key in ("read", "write_observed", "readback", "persistence_after_replug", "restore"):
            val = fe.get(key)
            if val and val != "not_applicable":
                checks.append(
                    f"{html.escape(ev_labels[key])}: {html.escape(ev_values.get(val, val))}"
                )
        line = ref
        if checks:
            line = f"{ref} — {', '.join(checks)}" if ref else ", ".join(checks)
        if line and line not in items:
            items.append(line)

    if parsed:
        for issue_num in parsed.issue_numbers:
            if issue_num in seen_issues:
                continue
            seen_issues.add(issue_num)
            issue_url = f"https://github.com/hex-dump/perihub/issues/{issue_num}"
            items.append(f'<a href="{issue_url}">Issue #{issue_num}</a>')

    return " · ".join(items)


def _build_search_tokens(model: dict[str, Any], effective_level: str) -> str:
    tokens: list[str] = [
        model.get("full_name", ""),
        model.get("name", ""),
        model.get("brand", ""),
        model.get("id", ""),
        model.get("kind", ""),
        effective_level,
        effective_level.replace("_", " "),
        effective_level.replace("_", "-"),
    ]
    kind = model.get("kind", "")
    for lang_dict in _STRINGS.values():
        k_label = lang_dict["kinds"].get(kind)
        if k_label:
            tokens.append(k_label)
        s_label = lang_dict["statuses"].get(effective_level)
        if s_label:
            tokens.append(s_label)

    for alias in model.get("aliases") or []:
        tokens.append(alias)
        compact = re.sub(r"[^a-z0-9]+", "", alias.lower())
        if compact:
            tokens.append(compact)

    for raw_id in model.get("ids") or []:
        tokens.append(raw_id)
        if ":" in raw_id:
            vid, pid = raw_id.split(":", 1)
            tokens.append(vid + pid)
            tokens.append(pid)

    for v in model.get("variants") or []:
        for uid in v.get("usb_ids") or []:
            tokens.append(uid)
            if ":" in uid:
                vid, pid = uid.split(":", 1)
                tokens.append(vid + pid)
                tokens.append(pid)
        if v.get("wireless_id"):
            tokens.append(str(v["wireless_id"]))
        if v.get("bluetooth_id"):
            tokens.append(str(v["bluetooth_id"]))
        for tr in v.get("transports") or []:
            tokens.append(tr.replace("_", " "))

    compact_name = re.sub(r"[^a-z0-9]+", "", model.get("full_name", "").lower())
    if compact_name:
        tokens.append(compact_name)

    seen: set[str] = set()
    out: list[str] = []
    for tok in tokens:
        t = _collapse_ws(tok).lower()
        if t and t not in seen:
            seen.add(t)
            out.append(t)
    return " ".join(out)


def render(src: pathlib.Path, lang: str) -> str:
    """Render the inner HTML for the PeriHub devices directory (without <main> or <h1>)."""
    root = pathlib.Path(src)
    lang_code = (lang or "en").strip().lower()[:2]
    if lang_code not in _STRINGS:
        lang_code = "en"
    s = _STRINGS[lang_code]

    index_path = root / "catalog-index.json"
    catalog = json.loads(index_path.read_text(encoding="utf-8"))
    models: list[dict[str, Any]] = list(catalog.get("models") or [])
    models.sort(key=lambda m: (m.get("full_name", "").lower(), m.get("id", "").lower()))

    release_version = _detect_release_version(root, models)
    release_caveats = _RELEASE_CAVEATS.get(release_version or "", {})

    brands_map: dict[str, str] = {}
    for m in models:
        brand = m.get("brand", "")
        if brand:
            brands_map[_slugify(brand)] = brand
    sorted_brands = sorted(brands_map.items(), key=lambda kv: kv[1].lower())

    total = len(models)
    initial_count = (
        s["count_one_tpl"].format(total=total)
        if total == 1
        else s["count_tpl"].format(shown=total, total=total)
    )

    brand_options = [
        f'<option value="">{html.escape(s["all_brands"])}</option>'
    ] + [
        f'<option value="{html.escape(slug)}">{html.escape(label)}</option>'
        for slug, label in sorted_brands
    ]

    status_options = [
        f'<option value="">{html.escape(s["all_statuses"])}</option>'
    ] + [
        f'<option value="{html.escape(st)}">{html.escape(s["statuses"][st])}</option>'
        for st in _STATUS_ORDER
    ]

    rows_html: list[str] = []
    for m in models:
        model_id = str(m["id"])
        full_name = str(m.get("full_name") or m.get("name") or model_id)
        brand = str(m.get("brand") or "")
        brand_slug = _slugify(brand)
        kind = str(m.get("kind") or "")
        kind_label = s["kinds"].get(kind, kind.capitalize())

        caveat = release_caveats.get(model_id)
        effective_level = (
            str(caveat["level"])
            if caveat and "level" in caveat
            else str(m.get("level") or "experimental")
        )
        status_label = s["statuses"].get(effective_level, effective_level)

        variants: list[dict[str, Any]] = list(m.get("variants") or [])
        page_rel = m.get("page")
        parsed = _parse_model_html(root / page_rel) if page_rel else None

        raw_cap = parsed.capabilities_text if parsed else ""
        feature_text, feature_is_localized = _extract_feature_note(
            m, parsed, effective_level, lang_code
        )

        status_note = ""
        if caveat and "note" in caveat:
            status_note = caveat["note"].get(lang_code, caveat["note"]["en"])
        elif effective_level in s["level_notes"]:
            status_note = s["level_notes"][effective_level]

        conn_html = _format_connections(variants, s)
        os_text = _format_os_limits(variants, raw_cap, parsed, s)
        evidence_html = _format_evidence(model_id, variants, parsed, s, lang_code)

        # Skip guides on receivers; on Italian featured models with curated facts,
        # avoid dumping duplicate English guide prose.
        if kind == "receiver" or (lang_code == "it" and model_id in _FEATURED_MODEL_FACTS):
            guide_items: list[tuple[str, str]] = []
        else:
            guide_items = parsed.guides[:2] if parsed else []

        specs: list[str] = []
        if conn_html:
            specs.append(
                f'<div class="cat-spec-row"><dt>{html.escape(s["dt_ids"])}</dt>'
                f'<dd>{conn_html}</dd></div>'
            )
        if os_text:
            specs.append(
                f'<div class="cat-spec-row"><dt>{html.escape(s["dt_os"])}</dt>'
                f'<dd>{html.escape(os_text)}</dd></div>'
            )
        if feature_text:
            feat_dt = s["dt_features"] if feature_is_localized else s["dt_features_en"]
            feat_lang_attr = "" if feature_is_localized else ' lang="en"'
            specs.append(
                f'<div class="cat-spec-row"><dt>{html.escape(feat_dt)}</dt>'
                f'<dd{feat_lang_attr}>{html.escape(feature_text)}</dd></div>'
            )
        if evidence_html:
            specs.append(
                f'<div class="cat-spec-row"><dt>{html.escape(s["dt_evidence"])}</dt>'
                f'<dd>{evidence_html}</dd></div>'
            )

        if guide_items:
            g_chunks = [
                f'<div class="cat-guide">'
                f'<strong class="cat-guide-title">{html.escape(g_title)}</strong> '
                f'<span>{html.escape(g_body)}</span>'
                f'</div>'
                for g_title, g_body in guide_items
            ]
            guide_dt = s["dt_guide"] if lang_code == "en" else s["dt_guide_en"]
            guide_lang_attr = "" if lang_code == "en" else ' lang="en"'
            specs.append(
                f'<div class="cat-spec-row"><dt>{html.escape(guide_dt)}</dt>'
                f'<dd{guide_lang_attr}>{"".join(g_chunks)}</dd></div>'
            )

        actions: list[str] = []
        hide_download = effective_level == "recognized" or bool(
            caveat and caveat.get("no_stable_download")
        )
        if not hide_download:
            download_label = (
                s["action_download_diagnostics"]
                if effective_level == "read_only"
                else s["action_download"]
            )
            actions.append(
                f'<a class="cat-action cat-action--download" href="download.html">'
                f'{html.escape(download_label)}</a>'
            )
        report_label = (
            s["action_request"] if effective_level == "recognized" else s["action_report"]
        )
        actions.append(
            f'<a class="cat-action cat-action--report" href="contribute.html">'
            f'{html.escape(report_label)}</a>'
        )
        if guide_items:
            actions.append(
                f'<a class="cat-action cat-action--guides" href="guides.html">'
                f'{html.escape(s["action_guides"])}</a>'
            )
        actions.append(
            f'<button type="button" class="cat-action cat-share" '
            f'data-share="model-{html.escape(model_id)}" '
            f'data-copy-label="{html.escape(s["copy_link"])}" '
            f'data-copied-label="{html.escape(s["copied"])}">'
            f'{html.escape(s["copy_link"])}</button>'
        )

        note_html = (
            f'<p class="cat-note">{html.escape(status_note)}</p>'
            if status_note
            else ""
        )
        search_attr = _build_search_tokens(m, effective_level)

        rows_html.append(
            f'<details class="cat-item" id="model-{html.escape(model_id)}" '
            f'data-brand="{html.escape(brand_slug)}" '
            f'data-status="{html.escape(effective_level)}" '
            f'data-kind="{html.escape(kind)}" '
            f'data-search="{html.escape(search_attr)}">'
            f'<summary class="cat-summary">'
            f'<span class="cat-name">{html.escape(full_name)}</span>'
            f'<span class="cat-meta">'
            f'<span class="cat-kind">{html.escape(kind_label)}</span>'
            f'<span class="cat-status cat-status--{html.escape(effective_level)}">'
            f'<span class="cat-led cat-led--{html.escape(effective_level)}" aria-hidden="true"></span>'
            f'<span class="cat-status-text">{html.escape(status_label)}</span>'
            f'</span>'
            f'</span>'
            f'</summary>'
            f'<div class="cat-details">'
            f'{note_html}'
            f'<dl class="cat-specs">{"".join(specs)}</dl>'
            f'<div class="cat-actions">{"".join(actions)}</div>'
            f'</div>'
            f'</details>'
        )

    parts = [
        f'<section class="cat-directory" aria-label="{html.escape(s["dir_aria"])}" '
        f'data-lang="{html.escape(lang_code)}" '
        f'data-total="{total}" '
        f'data-count-tpl="{html.escape(s["count_tpl"])}" '
        f'data-count-one-tpl="{html.escape(s["count_one_tpl"])}">',
        '<div class="cat-controls" role="search">',
        f'<label class="sr-only" for="cat-search">{html.escape(s["search_label"])}</label>',
        f'<input type="search" id="cat-search" class="cat-search" '
        f'placeholder="{html.escape(s["search_placeholder"])}" '
        f'autocomplete="off" spellcheck="false">',
        f'<label class="sr-only" for="cat-brand">{html.escape(s["brand_label"])}</label>',
        f'<select id="cat-brand" class="cat-select">{"".join(brand_options)}</select>',
        f'<label class="sr-only" for="cat-status">{html.escape(s["status_label"])}</label>',
        f'<select id="cat-status" class="cat-select">{"".join(status_options)}</select>',
        f'<button type="button" id="cat-clear" class="cat-clear">{html.escape(s["clear"])}</button>',
        f'<p id="cat-count" class="cat-count" role="status" aria-live="polite">{html.escape(initial_count)}</p>',
        '</div>',
        f'<div class="cat-list" id="cat-list">{"".join(rows_html)}</div>',
        '<div class="cat-empty" id="cat-empty" hidden>',
        f'<p class="cat-empty-title">{html.escape(s["empty_title"])}</p>',
        f'<p class="cat-empty-hint">{html.escape(s["empty_hint"])}</p>',
        f'<button type="button" id="cat-empty-reset" class="cat-reset">{html.escape(s["reset"])}</button>',
        '</div>',
        '<p class="cat-foot">'
        f'{html.escape(s["foot_prefix"])} '
        f'<a href="download.html">{html.escape(s["foot_download"])}</a> · '
        f'<a href="guides.html">{html.escape(s["foot_guides"])}</a> · '
        f'<a href="contribute.html">{html.escape(s["foot_contribute"])}</a>'
        '</p>',
        '</section>',
    ]
    return "\n".join(parts)
