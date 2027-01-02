"""Content renderer for the PeriHub essential site (EN and IT).

Pure Python standard library. Exposes ``render(src: Path, lang: str, page: str) -> str``
returning an HTML fragment ready to be placed inside the page shell rendered by ``ui.py``
(which already renders the page ``<h1>`` and short intro, plus ``<header>``, ``<main>``,
and ``<footer>``).
"""

from __future__ import annotations

import html
import json
import re
from pathlib import Path
from typing import Dict, List, Optional, Tuple

SUPPORTED_LANGS = ("en", "it")
SUPPORTED_PAGES = (
    "tools",
    "guides",
    "download",
    "changelog",
    "contribute",
    "support",
    "privacy",
    "press",
)

REPO_URL = "https://github.com/hex-dump/perihub"
DISCORD_URL = "https://discord.gg/ZPCj57N6VP"
BUYMEACOFFEE_URL = "https://buymeacoffee.com/hexdump1"
CONTACT_EMAIL = "perihub.app@outlook.com"

GUIDE_STEMS = (
    "g-hub-alternative",
    "logitech-gaming-software-alternative",
    "logitech-gaming-software-removed",
    "logitech-mouse-linux",
    "logitech-onboard-memory",
    "razer-synapse-alternative",
    "corsair-icue-alternative",
    "steelseries-gg-alternative",
    "field-reports",
)


def _esc(text: str) -> str:
    return html.escape(text, quote=True)


def _strip_tags(raw: str) -> str:
    text = re.sub(r"<[^>]+>", "", raw)
    text = html.unescape(text)
    return re.sub(r"\s+", " ", text).strip()


def _root_prefix(lang: str) -> str:
    return "../" if lang == "it" else ""


def _dir_link(href: str, title: str, detail: str, extra_attrs: str = "") -> str:
    attrs = f" {extra_attrs}" if extra_attrs else ""
    return (
        f'<a href="{_esc(href)}"{attrs}>'
        f"<strong>{_esc(title)}</strong>"
        f"<span>{_esc(detail)}</span>"
        f"</a>"
    )


def _dir_details(
    title: str,
    detail: str,
    prose_html: str,
    *,
    elem_id: Optional[str] = None,
    open_by_default: bool = False,
    prose_lang: Optional[str] = None,
) -> str:
    id_attr = f' id="{_esc(elem_id)}"' if elem_id else ""
    open_attr = " open" if open_by_default else ""
    lang_attr = f' lang="{_esc(prose_lang)}"' if prose_lang else ""
    detail_html = f"<span>{_esc(detail)}</span>" if detail else ""
    return (
        f"<details{id_attr}{open_attr}>"
        f"<summary><strong>{_esc(title)}</strong>{detail_html}</summary>"
        f'<div class="prose"{lang_attr}>{prose_html}</div>'
        f"</details>"
    )


def _format_bytes(size: int) -> str:
    if size >= 1024 * 1024:
        return f"{size / (1024 * 1024):.1f} MB"
    if size >= 1024:
        return f"{round(size / 1024)} KB"
    return f"{size} B"


def _render_tools(src: Path, lang: str) -> str:
    root = _root_prefix(lang)
    if lang == "it":
        tools_note = (
            '<div class="prose">'
            "<p>Gli strumenti girano localmente nel browser in inglese e non inviano dati.</p>"
            "</div>"
        )
        rows = [
            (
                f"{root}usb-id-lookup.html",
                "Ricerca ID USB",
                "Trova modello, connessione e controlli disponibili da un ID hardware (EN).",
            ),
            (
                f"{root}mouse-button-tester.html",
                "Test pulsanti del mouse",
                "Verifica quali clic arrivano al browser e se ogni pulsante si rilascia (EN).",
            ),
            (
                f"{root}keyboard-tester.html",
                "Test tastiera",
                "Prova combinazioni di tasti e controlla i codici ricevuti dal browser (EN).",
            ),
            (
                f"{root}mouse-polling-rate-tester.html",
                "Test polling rate del mouse",
                "Stima quanti eventi al secondo del mouse raggiungono il browser (EN).",
            ),
        ]
        next_h2 = "Passi successivi"
        next_rows = [
            ("devices.html", "Catalogo dispositivi", "Cerca mouse, tastiere e ricevitori riconosciuti."),
            ("contribute.html", "Contribuisci", "Invia un report guidato dal tuo dispositivo."),
            ("download.html", "Scarica PeriHub", "Configura i dispositivi offline con l'app desktop."),
        ]
    else:
        tools_note = ""
        rows = [
            (
                f"{root}usb-id-lookup.html",
                "USB ID lookup",
                "Find the model, connection and available controls from a USB or Windows hardware ID.",
            ),
            (
                f"{root}mouse-button-tester.html",
                "Mouse button tester",
                "Check which clicks reach the browser and whether each button releases cleanly.",
            ),
            (
                f"{root}keyboard-tester.html",
                "Keyboard tester",
                "Try key combinations and inspect which key codes and characters arrive.",
            ),
            (
                f"{root}mouse-polling-rate-tester.html",
                "Mouse polling rate tester",
                "Estimate how many mouse movement events per second reach your browser.",
            ),
        ]
        next_h2 = "Next steps"
        next_rows = [
            ("devices.html", "Device catalog", "Search all recognized mice, keyboards and receivers."),
            ("contribute.html", "Contribute", "Send a guided test report from real hardware."),
            ("download.html", "Download PeriHub", "Configure DPI, buttons, lighting and macros offline."),
        ]

    parts: List[str] = []
    if tools_note:
        parts.append(tools_note)
    parts.append('<div class="directory">')
    for href, title, desc in rows:
        parts.append(_dir_link(href, title, desc))
    parts.append("</div>")

    parts.append(f"<h2>{_esc(next_h2)}</h2>")
    parts.append('<div class="directory">')
    for href, title, desc in next_rows:
        parts.append(_dir_link(href, title, desc))
    parts.append("</div>")
    return "\n".join(parts)


def _guide_entries(lang: str) -> List[Tuple[str, str, str, str]]:
    """Return 9 concise native guide entries as ``(id, title, topic, prose_html)``."""
    root = _root_prefix(lang)
    usb_lookup = f"{root}usb-id-lookup.html"
    poll_tester = f"{root}mouse-polling-rate-tester.html"

    if lang == "it":
        return [
            (
                "g-hub-alternative",
                "Alternativa a Logitech G HUB",
                "Mouse e tastiere Logitech G offline senza account",
                (
                    "<p>PeriHub modifica DPI, pulsanti, illuminazione e macro sui mouse Logitech G "
                    "supportati e li salva nella memoria interna, così le impostazioni restano attive "
                    "anche a programma chiuso su Windows e Linux senza account né telemetria.</p>"
                    '<p>Il <a href="devices.html#model-logitech-g502-hero">G502 HERO</a> è verificato su '
                    "Windows e Linux. Su Windows gli utenti hanno confermato anche "
                    '<a href="devices.html#model-logitech-g502-x-wireless">G502 X Wireless</a> via cavo, '
                    '<a href="devices.html#model-logitech-g300">G300</a> e l\'illuminazione della tastiera '
                    '<a href="devices.html#model-logitech-g213-prodigy">G213 Prodigy</a>. Per gli altri '
                    "modelli G il supporto dipende dal formato di memoria riportato dal dispositivo.</p>"
                    "<p>Prima di iniziare chiudi G HUB, disattiva il suo avvio automatico e controlla il "
                    'tuo modello nel <a href="devices.html">catalogo dispositivi</a> o nella '
                    f'<a href="{usb_lookup}">ricerca ID USB</a>.</p>'
                ),
            ),
            (
                "logitech-gaming-software-alternative",
                "Alternativa a Logitech Gaming Software",
                "Vecchi mouse HID++ 1.0 e modelli G più recenti",
                (
                    "<p>PeriHub legge i vecchi mouse Logitech G collegati via cavo che usavano Logitech "
                    "Gaming Software. Su "
                    '<a href="devices.html#model-logitech-g500s">G500s</a> e '
                    '<a href="devices.html#model-logitech-g700s">G700s</a> legge il profilo attivo e '
                    "permette una modifica sperimentale dei DPI correnti con rilettura e annullamento "
                    "dopo 15 secondi, senza scrivere nella memoria permanente.</p>"
                    '<p>I modelli <a href="devices.html#model-logitech-g9">G9</a>, '
                    '<a href="devices.html#model-logitech-g9x">G9x</a>, '
                    '<a href="devices.html#model-logitech-g500">G500</a> e '
                    '<a href="devices.html#model-logitech-g700">G700</a> restano in sola lettura perché '
                    "le fonti pubbliche discordano sulla codifica dei DPI. PeriHub non sovrascrive i "
                    "loro profili esistenti.</p>"
                    '<p>I mouse G più recenti come <a href="devices.html#model-logitech-g300">G300</a>, '
                    '<a href="devices.html#model-logitech-g402">G402</a>, '
                    '<a href="devices.html#model-logitech-g403">G403</a> e '
                    '<a href="devices.html#model-logitech-g502-hero">G502 HERO</a> usano il formato di '
                    "memoria del modello. Chiudi LGS prima di avviare PeriHub e verifica lo stato nel "
                    '<a href="devices.html">catalogo dispositivi</a>.</p>'
                ),
            ),
            (
                "logitech-gaming-software-removed",
                "Logitech Gaming Software rimosso",
                "Cosa resta nel mouse dopo il 31 ottobre 2026",
                (
                    "<p>Il 31 ottobre 2026 Logitech ha rimosso dal proprio sito installer, link di download "
                    "e documentazione di Logitech Gaming Software. Tutto ciò che LGS aveva salvato nella "
                    "memoria del mouse continua a funzionare anche senza il programma.</p>"
                    '<p>Su <a href="devices.html#model-logitech-g9">G9</a>, '
                    '<a href="devices.html#model-logitech-g9x">G9x</a>, '
                    '<a href="devices.html#model-logitech-g500">G500</a>, '
                    '<a href="devices.html#model-logitech-g500s">G500s</a>, '
                    '<a href="devices.html#model-logitech-g700">G700</a> e '
                    '<a href="devices.html#model-logitech-g700s">G700s</a> PeriHub non scrive mai sulla '
                    "memoria interna, quindi non può cancellare profili o macro salvati da LGS.</p>"
                    '<p>Su <a href="devices.html#model-logitech-g300">G300</a> e sui modelli HID++ 2.0 come '
                    '<a href="devices.html#model-logitech-g502-proteus-core">G502 Proteus Core</a> e '
                    '<a href="devices.html#model-logitech-g502-proteus-spectrum">G502 Proteus Spectrum</a> '
                    'controlla la scheda nel <a href="devices.html">catalogo dispositivi</a> prima di '
                    "salvare. Se LGS è ancora installato sul PC, chiudilo prima di aprire PeriHub.</p>"
                ),
            ),
            (
                "logitech-mouse-linux",
                "Mouse Logitech su Linux",
                "Permessi USB, ricevitori e confronto con Solaar e Piper",
                (
                    "<p>Logitech G HUB non esiste per Linux. Installa il pacchetto <code>.deb</code> o "
                    "<code>.rpm</code> per ottenere le regole udev in automatico, oppure applica le "
                    f'<a href="{REPO_URL}#usb-permissions">regole USB su Linux</a> per AppImage e Flatpak '
                    "e ricollega il mouse.</p>"
                    "<p>I salvataggi verificati su Linux coprono "
                    '<a href="devices.html#model-logitech-g502-hero">G502 HERO</a> (formato 2), '
                    '<a href="devices.html#model-logitech-g502-x-plus">G502 X PLUS</a> via cavo '
                    '(formato 5, <a href="https://github.com/hex-dump/perihub/issues/149">#149</a>) e '
                    '<a href="devices.html#model-logitech-g102-g103-g203">G102/G103/G203</a> '
                    '(<code>046d:c092</code>, <a href="https://github.com/hex-dump/perihub/issues/326">#326</a>). '
                    "Con firmware più recente in formato 10 il salvataggio è sperimentale solo via cavo e "
                    "resta in sola lettura tramite ricevitore LIGHTSPEED.</p>"
                    "<p>Rispetto a Solaar e Piper/libratbag, PeriHub offre la stessa interfaccia desktop su "
                    "Windows e Linux senza demone in background. Evita di salvare con Piper o Solaar "
                    "mentre PeriHub è aperto sullo stesso mouse.</p>"
                ),
            ),
            (
                "logitech-onboard-memory",
                "Memoria interna Logitech",
                "Quali impostazioni restano chiudendo G HUB o PeriHub",
                (
                    "<p>Profili, livelli DPI, polling rate, assegnazioni dei pulsanti, G-Shift, luci "
                    "interne e macro semplici di tasti e clic restano nella memoria del mouse e funzionano "
                    "su qualsiasi computer dopo aver chiuso G HUB o PeriHub.</p>"
                    "<p>Le funzioni che dipendono dal computer, come macro testuali complesse, profili "
                    "automatici per app e integrazioni con giochi, smettono di girare quando chiudi "
                    "l'applicazione.</p>"
                    '<p>Prima di scrivere su modelli come <a href="devices.html#model-logitech-g502-hero">G502 HERO</a> '
                    'o <a href="devices.html#model-logitech-g305">G305</a>, PeriHub salva un backup del '
                    "profilo, rilegge i settori scritti e propone 15 secondi per annullare la modifica.</p>"
                ),
            ),
            (
                "razer-synapse-alternative",
                "Alternativa a Razer Synapse",
                "Modelli confermati e salvaguardie sperimentali",
                (
                    "<p>I modelli confermati da proprietari su hardware reale includono "
                    '<a href="devices.html#model-razer-naga-trinity">Naga Trinity</a>, '
                    '<a href="devices.html#model-razer-deathadder-chroma">DeathAdder Chroma</a>, '
                    '<a href="devices.html#model-razer-deathadder-essential-2021">DeathAdder Essential (2021)</a>, '
                    '<a href="devices.html#model-razer-deathadder-v3-pro-wired">DeathAdder V3 Pro (Wired)</a>, '
                    '<a href="devices.html#model-razer-deathadder-v3-pro-wireless">DeathAdder V3 Pro (Wireless)</a>, '
                    '<a href="devices.html#model-razer-basilisk-v3">Basilisk V3</a>, '
                    '<a href="devices.html#model-razer-tartarus-v2">Tartarus V2</a>, '
                    '<a href="devices.html#model-razer-huntsman-v2-tenkeyless">Huntsman V2 Tenkeyless</a> e '
                    '<a href="devices.html#model-razer-blackwidow-v4-x">BlackWidow V4 X</a>.</p>'
                    "<p>Gli altri mouse e tastiere Razer riconosciuti restano sperimentali finché un "
                    "proprietario non invia un report. Ogni modifica sperimentale richiede la spunta "
                    "senza garanzia e usa backup, rilettura e annullamento temporizzato.</p>"
                    "<p>Chiudi Razer Synapse prima di aprire PeriHub, controlla il tuo modello nel "
                    '<a href="devices.html">catalogo dispositivi</a> e usa '
                    '<a href="contribute.html">Contribuisci</a> per condividere un test.</p>'
                ),
            ),
            (
                "corsair-icue-alternative",
                "Alternativa a Corsair iCUE",
                "Modelli Corsair confermati e limiti attuali",
                (
                    "<p>Tra i dispositivi confermati su hardware reale ci sono "
                    '<a href="devices.html#model-corsair-scimitar-rgb">SCIMITAR RGB</a>, '
                    '<a href="devices.html#model-corsair-scimitar-rgb-elite">SCIMITAR RGB ELITE</a>, '
                    '<a href="devices.html#model-corsair-harpoon-rgb">HARPOON RGB</a>, '
                    '<a href="devices.html#model-corsair-k70-rgb-mk-2">K70 RGB MK.2</a> e '
                    '<a href="devices.html#model-corsair-scimitar-elite-wireless-se">SCIMITAR ELITE WIRELESS SE</a> '
                    '(verificato su Windows via ricevitore in <a href="https://github.com/hex-dump/perihub/issues/239">#239</a>).</p>'
                    "<p>Molti altri modelli Corsair restano sperimentali o in sola lettura. PeriHub "
                    "rifiuta la scrittura mentre sono aperti iCUE, OpenRGB, ckb-next o OpenLinkHub.</p>"
                    "<p>Chiudi iCUE prima di provare qualsiasi modifica, controlla lo stato nel "
                    '<a href="devices.html">catalogo dispositivi</a> e invia un report da '
                    '<a href="contribute.html">Contribuisci</a>.</p>'
                ),
            ),
            (
                "steelseries-gg-alternative",
                "Alternativa a SteelSeries GG",
                "Apex 3 TKL e stato degli altri modelli SteelSeries",
                (
                    '<p>La <a href="devices.html#model-steelseries-apex-3-tkl">SteelSeries Apex 3 TKL</a> '
                    "è verificata su Windows e Linux per illuminazione a zone, luminosità, rimappatura "
                    "tasti e macro. Su Windows gli utenti hanno confermato anche "
                    '<a href="devices.html#model-steelseries-apex-pro">Apex Pro</a> e '
                    '<a href="devices.html#model-steelseries-rival-700-rival-710">Rival 700 / Rival 710</a>.</p>'
                    "<p>Su tastiere sperimentali come Apex 7, Apex 7 TKL e Apex 5 è possibile regolare la "
                    "luminosità e inviare un colore o un'immagine di sessione senza salvataggio. Gli altri "
                    "mouse SteelSeries riconosciuti non rimandano le impostazioni, quindi le modifiche "
                    "vengono inviate una alla volta senza salvarle.</p>"
                    "<p>Chiudi SteelSeries GG prima di avviare PeriHub e verifica il tuo modello nel "
                    '<a href="devices.html">catalogo dispositivi</a>.</p>'
                ),
            ),
            (
                "field-reports",
                "Report dal campo",
                "Verifiche reali su G305, G604, SCIMITAR RGB e G502 X PLUS",
                (
                    '<section id="mixed-setup">'
                    '<h3>G502 HERO + Apex 3 TKL</h3>'
                    '<p>Sul <a href="devices.html#model-logitech-g502-hero">Logitech G502 HERO</a> salva i DPI nel profilo del mouse. Sulla <a href="devices.html#model-steelseries-apex-3-tkl">SteelSeries Apex 3 TKL</a> scegli un colore fisso. Poi chiudi PeriHub.</p>'
                    '<p>Il mouse conserva i DPI. La tastiera mantiene il colore finché riceve alimentazione. Per gli effetti animati lascia PeriHub aperto.</p>'
                    '<p><a href="https://apps.microsoft.com/detail/9PP9VPW4F327?cid=ph_mixed">Microsoft Store</a> · <a href="download.html">Tutti i download</a></p>'
                    '</section>'
                    '<section id="g305">'
                    "<h3>Il G305 conserva i DPI dopo la riconnessione?</h3>"
                    '<p>Sì, sul <a href="devices.html#model-logitech-g305">G305 con ricevitore LIGHTSPEED</a> '
                    'del <a href="https://github.com/hex-dump/perihub/issues/593">test #593</a>. '
                    "Su Windows, con PeriHub 0.19.0, il tester ha cambiato un livello da 1600 a 1650 DPI. "
                    "Dopo la riconnessione il mouse riportava ancora 1650 DPI. Il ripristino manuale e "
                    "l’annullamento automatico lo hanno riportato a 1600 DPI.</p>"
                    "<p>Per provarlo, verifica che PeriHub consenta il salvataggio sul formato di memoria del tuo mouse. "
                    "Usa il ricevitore con almeno il 15% di batteria. In Prova il mio dispositivo controlla "
                    "il valore di partenza e segui la prova di salvataggio e ripristino.</p>"
                    '<p>Un altro G305 ha mantenuto <a href="https://github.com/hex-dump/perihub/issues/363#issuecomment-7939844903">850 DPI</a> '
                    'dopo la <a href="https://github.com/hex-dump/perihub/pull/388">correzione #388</a>.</p>'
                    '<p><a href="https://apps.microsoft.com/detail/9PP9VPW4F327?cid=ph_g305">Microsoft Store</a> · '
                    '<a href="download.html">Tutti i download</a></p>'
                    "</section>"
                    '<section id="g604">'
                    "<h3>G604 via Bluetooth</h3>"
                    "<p>Collegato a Windows senza ricevitore LIGHTSPEED su PeriHub 0.13.0, il mouse ha "
                    "accettato 72 scritture su 72 e applicato le modifiche. Il Bluetooth ha comunque "
                    "limitato il polling intorno a 133 Hz anche con 1000 Hz nel profilo (stima verificabile "
                    f'con il <a href="{poll_tester}">test polling rate</a>). L\'attivazione dei profili non '
                    "è stata testata e i salvataggi Bluetooth mantengono le salvaguardie sperimentali. "
                    '<a href="https://github.com/hex-dump/perihub/issues/43#issuecomment-7659498595">Leggi il report Bluetooth</a> · '
                    '<a href="devices.html#model-logitech-g604">G604 nel catalogo</a>.</p>'
                    "</section>"
                    '<section id="scimitar">'
                    "<h3>SCIMITAR RGB e annullamento</h3>"
                    "<p>Sullo SCIMITAR RGB originale via cavo con Windows e PeriHub 0.14.0, l'app ha scritto "
                    "e riletto 900 DPI, poi sia il ripristino manuale sia l'annullamento temporizzato hanno "
                    "riportato il mouse a 800 DPI nella stessa sessione. La tenuta dopo lo scollegamento "
                    "non è ancora stata verificata. "
                    '<a href="https://github.com/hex-dump/perihub/issues/320">Leggi il report DPI</a> · '
                    '<a href="devices.html#model-corsair-scimitar-rgb">SCIMITAR RGB nel catalogo</a>.</p>'
                    "</section>"
                    '<section id="g502-x-plus">'
                    "<h3>G502 X PLUS e illuminazione</h3>"
                    "<p>Su Windows via cavo USB (firmware 27.01.0022, build di test 4386f16, "
                    '<a href="https://github.com/hex-dump/perihub/pull/526">PR #526</a>), un utente ha '
                    "salvato tutti e sette gli effetti luce sul formato profilo 10, li ha verificati a "
                    "riposo e ha confermato l'annullamento. Tramite ricevitore il formato 10 resta in sola "
                    "lettura. "
                    '<a href="https://github.com/hex-dump/perihub/issues/490#issuecomment-8095771969">Leggi il report luci</a> · '
                    '<a href="https://github.com/hex-dump/perihub/issues/149">Report DPI Linux formato 5 (#149)</a> · '
                    '<a href="devices.html#model-logitech-g502-x-plus">G502 X PLUS nel catalogo</a>.</p>'
                    "</section>"
                    '<section id="contribute">'
                    "<p>Puoi aggiungere una verifica dal tuo dispositivo aprendo "
                    "<strong>Testa il mio dispositivo</strong> in PeriHub e seguendo la guida su "
                    '<a href="contribute.html">Contribuisci</a>.</p>'
                    "</section>"
                ),
            ),
        ]

    return [
        (
            "g-hub-alternative",
            "G HUB alternative",
            "Logitech G mice and keyboards offline with no account",
            (
                "<p>PeriHub edits DPI, buttons, lighting and macros on supported Logitech G mice and "
                "saves them to onboard memory so they keep working after you close the app on Windows "
                "and Linux, with no account and no telemetry.</p>"
                '<p>The <a href="devices.html#model-logitech-g502-hero">G502 HERO</a> is tested on '
                "Windows and Linux. Owners also confirmed "
                '<a href="devices.html#model-logitech-g502-x-wireless">G502 X Wireless</a> over USB, '
                '<a href="devices.html#model-logitech-g300">G300</a> and lighting on the '
                '<a href="devices.html#model-logitech-g213-prodigy">G213 Prodigy</a> on Windows. Other '
                "Logitech G mice depend on the onboard memory format they report.</p>"
                "<p>Before switching, quit G HUB, disable its autostart and check your model in the "
                '<a href="devices.html">device catalog</a> or '
                f'<a href="{usb_lookup}">USB ID lookup</a>.</p>'
            ),
        ),
        (
            "logitech-gaming-software-alternative",
            "Logitech Gaming Software alternative",
            "Older wired HID++ 1.0 mice and newer G models",
            (
                "<p>PeriHub reads the older wired Logitech G mice that Logitech Gaming Software used to "
                'configure. On <a href="devices.html#model-logitech-g500s">G500s</a> and '
                '<a href="devices.html#model-logitech-g700s">G700s</a> it reads the active profile and '
                "offers experimental live DPI changes with read-back and a 15-second undo, without "
                "writing permanent memory.</p>"
                '<p>The <a href="devices.html#model-logitech-g9">G9</a>, '
                '<a href="devices.html#model-logitech-g9x">G9x</a>, '
                '<a href="devices.html#model-logitech-g500">G500</a> and '
                '<a href="devices.html#model-logitech-g700">G700</a> stay read-only because public '
                "sources disagree on DPI encoding, so PeriHub never overwrites their profiles.</p>"
                '<p>Newer G mice such as <a href="devices.html#model-logitech-g300">G300</a>, '
                '<a href="devices.html#model-logitech-g402">G402</a>, '
                '<a href="devices.html#model-logitech-g403">G403</a> and '
                '<a href="devices.html#model-logitech-g502-hero">G502 HERO</a> are handled by memory '
                "format. Quit LGS before opening PeriHub and check the "
                '<a href="devices.html">device catalog</a>.</p>'
            ),
        ),
        (
            "logitech-gaming-software-removed",
            "Logitech Gaming Software removed",
            "What still works after 31 October 2026",
            (
                "<p>Logitech removed LGS installers, download links and support pages from its website "
                "on 31 October 2026. Settings already stored inside your mouse stay there and keep "
                "working without LGS.</p>"
                '<p>On <a href="devices.html#model-logitech-g9">G9</a>, '
                '<a href="devices.html#model-logitech-g9x">G9x</a>, '
                '<a href="devices.html#model-logitech-g500">G500</a>, '
                '<a href="devices.html#model-logitech-g500s">G500s</a>, '
                '<a href="devices.html#model-logitech-g700">G700</a> and '
                '<a href="devices.html#model-logitech-g700s">G700s</a>, PeriHub never writes onboard '
                "memory, so it cannot overwrite profiles or macros left by LGS.</p>"
                '<p>On <a href="devices.html#model-logitech-g300">G300</a> and HID++ 2.0 mice such as '
                '<a href="devices.html#model-logitech-g502-proteus-core">G502 Proteus Core</a> and '
                '<a href="devices.html#model-logitech-g502-proteus-spectrum">G502 Proteus Spectrum</a>, '
                'check the <a href="devices.html">device catalog</a> before saving. If LGS is still '
                "installed, close it before starting PeriHub.</p>"
            ),
        ),
        (
            "logitech-mouse-linux",
            "Logitech mice on Linux",
            "USB permissions, receivers and Solaar or Piper",
            (
                "<p>Logitech G HUB has no Linux version. Install the <code>.deb</code> or "
                "<code>.rpm</code> package for automatic udev rules, or set up "
                f'<a href="{REPO_URL}#usb-permissions">Linux USB permissions</a> for AppImage and '
                "Flatpak, then reconnect the mouse.</p>"
                "<p>Confirmed Linux saves cover "
                '<a href="devices.html#model-logitech-g502-hero">G502 HERO</a> (format 2), '
                '<a href="devices.html#model-logitech-g502-x-plus">G502 X PLUS</a> over USB '
                '(format 5, <a href="https://github.com/hex-dump/perihub/issues/149">#149</a>) and '
                '<a href="devices.html#model-logitech-g102-g103-g203">G102/G103/G203</a> '
                '(<code>046d:c092</code>, <a href="https://github.com/hex-dump/perihub/issues/326">#326</a>). '
                "Mice on newer firmware using format 10 are experimental over the USB cable and stay "
                "read-only through a LIGHTSPEED receiver.</p>"
                "<p>Unlike Solaar or Piper/libratbag, PeriHub runs the same desktop app on Windows and "
                "Linux with no background daemon. Do not write changes from Piper or Solaar while "
                "PeriHub is open on the same mouse.</p>"
            ),
        ),
        (
            "logitech-onboard-memory",
            "Logitech onboard memory",
            "Settings that survive closing G HUB or PeriHub",
            (
                "<p>Profiles, DPI levels, polling rate, button assignments, G-Shift, onboard lighting "
                "and simple key or click macros stay inside the mouse and work on any computer after "
                "you quit G HUB or PeriHub.</p>"
                "<p>Computer-side features such as repeating text macros, app-switching rules and game "
                "integrations live on the PC and stop when the software closes.</p>"
                '<p>Before saving to mice like <a href="devices.html#model-logitech-g502-hero">G502 HERO</a> '
                'or <a href="devices.html#model-logitech-g305">G305</a>, PeriHub writes a backup, reads '
                "back the changed sectors and starts a 15-second timed undo.</p>"
            ),
        ),
        (
            "razer-synapse-alternative",
            "Razer Synapse alternative",
            "Confirmed models and experimental safeguards",
            (
                "<p>Models confirmed on real hardware by owners include "
                '<a href="devices.html#model-razer-naga-trinity">Naga Trinity</a>, '
                '<a href="devices.html#model-razer-deathadder-chroma">DeathAdder Chroma</a>, '
                '<a href="devices.html#model-razer-deathadder-essential-2021">DeathAdder Essential (2021)</a>, '
                '<a href="devices.html#model-razer-deathadder-v3-pro-wired">DeathAdder V3 Pro (Wired)</a>, '
                '<a href="devices.html#model-razer-deathadder-v3-pro-wireless">DeathAdder V3 Pro (Wireless)</a>, '
                '<a href="devices.html#model-razer-basilisk-v3">Basilisk V3</a>, '
                '<a href="devices.html#model-razer-tartarus-v2">Tartarus V2</a>, '
                '<a href="devices.html#model-razer-huntsman-v2-tenkeyless">Huntsman V2 Tenkeyless</a> and '
                '<a href="devices.html#model-razer-blackwidow-v4-x">BlackWidow V4 X</a>.</p>'
                "<p>Other recognized Razer mice and keyboards stay experimental until an owner submits "
                "a report. Experimental writes sit behind the No warranty box with backup, read-back "
                "and timed undo.</p>"
                "<p>Quit Razer Synapse before starting PeriHub, check your model in the "
                '<a href="devices.html">device catalog</a> and send a report through '
                '<a href="contribute.html">Contribute</a>.</p>'
            ),
        ),
        (
            "corsair-icue-alternative",
            "Corsair iCUE alternative",
            "Confirmed Corsair devices and current limits",
            (
                "<p>Confirmed Corsair hardware includes "
                '<a href="devices.html#model-corsair-scimitar-rgb">SCIMITAR RGB</a>, '
                '<a href="devices.html#model-corsair-scimitar-rgb-elite">SCIMITAR RGB ELITE</a>, '
                '<a href="devices.html#model-corsair-harpoon-rgb">HARPOON RGB</a>, '
                '<a href="devices.html#model-corsair-k70-rgb-mk-2">K70 RGB MK.2</a> and '
                '<a href="devices.html#model-corsair-scimitar-elite-wireless-se">SCIMITAR ELITE WIRELESS SE</a> '
                '(tested over its receiver on Windows in <a href="https://github.com/hex-dump/perihub/issues/239">#239</a>).</p>'
                "<p>Many other Corsair mice and keyboards stay experimental or read-only. PeriHub "
                "refuses writes while iCUE, OpenRGB, ckb-next or OpenLinkHub is running.</p>"
                "<p>Quit iCUE before testing, verify your device status in the "
                '<a href="devices.html">device catalog</a> and share a report on '
                '<a href="contribute.html">Contribute</a>.</p>'
            ),
        ),
        (
            "steelseries-gg-alternative",
            "SteelSeries GG alternative",
            "Apex 3 TKL and other SteelSeries hardware",
            (
                '<p>The <a href="devices.html#model-steelseries-apex-3-tkl">SteelSeries Apex 3 TKL</a> '
                "is tested on Windows and Linux for zone lighting, brightness, key remapping and "
                "macros. Owners also confirmed "
                '<a href="devices.html#model-steelseries-apex-pro">Apex Pro</a> and '
                '<a href="devices.html#model-steelseries-rival-700-rival-710">Rival 700 / Rival 710</a> '
                "on Windows.</p>"
                "<p>Experimental keyboards such as Apex 7, Apex 7 TKL and Apex 5 support brightness and "
                "session-only colour or screen updates. Other recognized SteelSeries mice cannot report "
                "their settings back, so changes are sent one at a time without saving.</p>"
                "<p>Close SteelSeries GG before opening PeriHub and check your model in the "
                '<a href="devices.html">device catalog</a>.</p>'
            ),
        ),
        (
            "field-reports",
            "Field reports",
            "Real-hardware checks for G305, G604, SCIMITAR RGB and G502 X PLUS",
            (
                '<section id="mixed-setup">'
                '<h3>G502 HERO + Apex 3 TKL</h3>'
                '<p>Save your DPI to the onboard profile on a <a href="devices.html#model-logitech-g502-hero">Logitech G502 HERO</a>. Pick a static colour on a <a href="devices.html#model-steelseries-apex-3-tkl">SteelSeries Apex 3 TKL</a>. Then close PeriHub.</p>'
                '<p>The mouse keeps its DPI. The keyboard keeps its colour until it loses power. For animated effects, leave PeriHub running.</p>'
                '<p><a href="https://apps.microsoft.com/detail/9PP9VPW4F327?cid=ph_mixed">Microsoft Store</a> · <a href="download.html">All downloads</a></p>'
                '</section>'
                '<section id="g305">'
                "<h3>Does the G305 keep its DPI after reconnecting?</h3>"
                '<p>Yes, on the <a href="devices.html#model-logitech-g305">G305 with a LIGHTSPEED receiver</a> '
                'in <a href="https://github.com/hex-dump/perihub/issues/593">test #593</a>. '
                "On Windows with PeriHub 0.19.0, the tester changed one stage from 1600 to 1650 DPI. "
                "The mouse still reported 1650 DPI after reconnecting. Both manual restore and timed "
                "undo brought it back to 1600 DPI.</p>"
                "<p>To try it, check that PeriHub allows saving to your mouse’s memory format. Use the "
                "receiver with at least 15% battery left. Open Test my device, check the original value "
                "and follow the steps to test saving and restoring it.</p>"
                '<p>Another G305 kept <a href="https://github.com/hex-dump/perihub/issues/363#issuecomment-7939844903">850 DPI</a> '
                'after <a href="https://github.com/hex-dump/perihub/pull/388">fix #388</a>.</p>'
                '<p><a href="https://apps.microsoft.com/detail/9PP9VPW4F327?cid=ph_g305">Microsoft Store</a> · '
                '<a href="download.html">All downloads</a></p>'
                "</section>"
                '<section id="g604">'
                "<h3>G604 over Bluetooth</h3>"
                "<p>Connected to Windows without its LIGHTSPEED receiver on PeriHub 0.13.0, the mouse "
                "accepted 72 of 72 writes and applied them. Bluetooth still capped polling around "
                "133 Hz even with 1000 Hz selected (check estimates with the "
                f'<a href="{poll_tester}">polling rate tester</a>). Enabling or disabling profiles was '
                "not tested and Bluetooth saves keep experimental safeguards. "
                '<a href="https://github.com/hex-dump/perihub/issues/43#issuecomment-7659498595">Read the Bluetooth findings</a> · '
                '<a href="devices.html#model-logitech-g604">G604 in catalog</a>.</p>'
                "</section>"
                '<section id="scimitar">'
                "<h3>SCIMITAR RGB undo check</h3>"
                "<p>On the original wired SCIMITAR RGB on Windows with PeriHub 0.14.0, PeriHub wrote "
                "and read back 900 DPI, and both manual restore and timed undo returned to 800 DPI in "
                "one session. Persistence after unplugging was not tested. "
                '<a href="https://github.com/hex-dump/perihub/issues/320">Read the DPI report</a> · '
                '<a href="devices.html#model-corsair-scimitar-rgb">SCIMITAR RGB in catalog</a>.</p>'
                "</section>"
                '<section id="g502-x-plus">'
                "<h3>G502 X PLUS lighting check</h3>"
                "<p>On Windows over the USB cable (firmware 27.01.0022, test build 4386f16, "
                '<a href="https://github.com/hex-dump/perihub/pull/526">PR #526</a>), an owner saved '
                "all seven lighting effects on profile format 10, checked them at idle and confirmed "
                "undo. Through the receiver, format 10 remains read-only. "
                '<a href="https://github.com/hex-dump/perihub/issues/490#issuecomment-8095771969">Read the lighting report</a> · '
                '<a href="https://github.com/hex-dump/perihub/issues/149">Linux DPI report, format 5 (#149)</a> · '
                '<a href="devices.html#model-logitech-g502-x-plus">G502 X PLUS in catalog</a>.</p>'
                "</section>"
                '<section id="contribute">'
                "<p>Share a check from your device using <strong>Test my device</strong> in PeriHub "
                'and the steps on <a href="contribute.html">Contribute</a>.</p>'
                "</section>"
            ),
        ),
    ]


def _render_guides(src: Path, lang: str) -> str:
    parts = ['<div class="directory">']
    for elem_id, title, topic, prose in _guide_entries(lang):
        parts.append(_dir_details(title, topic, prose, elem_id=elem_id))
    parts.append("</div>")
    return "\n".join(parts)


def _parse_downloads_from_index(src: Path) -> Dict[str, object]:
    """Dynamically parse version, checksum URL, and platform packages from ``src/index.html``."""
    index_html = (src / "index.html").read_text("utf-8")

    version = ""
    ver_m = re.search(r"Version\s+([0-9]+\.[0-9]+\.[0-9]+)", index_html)
    if ver_m:
        version = ver_m.group(1)

    sha_url = ""
    sha_m = re.search(
        r'href="(https://github\.com/hex-dump/perihub/releases/download/[^"]+SHA256SUMS\.txt)"',
        index_html,
    )
    if sha_m:
        sha_url = sha_m.group(1)

    def _extract_platform_files(platform_id: str) -> List[Tuple[str, str, str]]:
        m = re.search(
            rf'<div class="platform" id="{platform_id}".*?<ul class="files">(.*?)</ul>',
            index_html,
            re.S,
        )
        if not m:
            return []
        items: List[Tuple[str, str, str]] = []
        for li in re.findall(r"<li>(.*?)</li>", m.group(1), re.S):
            a_m = re.search(r'<a[^>]*href="([^"]+)"[^>]*>(.*?)</a>', li, re.S)
            sp_m = re.search(r"<span>(.*?)</span>", li, re.S)
            if a_m:
                url = html.unescape(a_m.group(1))
                label = _strip_tags(a_m.group(2))
                meta = _strip_tags(sp_m.group(1)) if sp_m else ""
                items.append((url, label, meta))
        return items

    return {
        "version": version,
        "sha_url": sha_url,
        "windows": _extract_platform_files("windows"),
        "linux": _extract_platform_files("linux"),
    }


def _render_download(src: Path, lang: str) -> str:
    info = _parse_downloads_from_index(src)
    version = str(info["version"])
    sha_url = str(info["sha_url"])
    win_files: List[Tuple[str, str, str]] = info["windows"]  # type: ignore[assignment]
    lin_files: List[Tuple[str, str, str]] = info["linux"]  # type: ignore[assignment]

    store_url = "https://apps.microsoft.com/detail/9PP9VPW4F327?cid=ph_download"
    # Keep the signed package first and preserve both standalone installers.
    win_files = [(store_url, "Microsoft Store", "signed, updated by the Store")] + [
        item for item in win_files if not item[0].startswith(store_url.split("?")[0])
    ]

    def _localize_pkg(url: str, label: str, meta: str) -> Tuple[str, str]:
        if lang != "it":
            if url.endswith(".exe") or url.endswith(".msi"):
                if "unsigned" not in meta.lower():
                    meta = f"{meta} · unsigned" if meta else "unsigned"
                return label, meta
            if "AppImage" in label:
                return "AppImage (portable, any distribution)", meta
            return label, meta
        if url.endswith(".exe"):
            return "Installer Windows (.exe)", f"{meta} · non firmato" if meta else "non firmato"
        if url.endswith(".msi"):
            return "Installer Windows (.msi)", f"{meta} · non firmato" if meta else "non firmato"
        if "apps.microsoft.com" in url:
            return "Microsoft Store", "firmato, aggiornato dallo Store"
        if url.endswith(".deb"):
            return "Debian, Ubuntu (.deb)", meta
        if url.endswith(".rpm"):
            return "Fedora, openSUSE (.rpm)", meta
        if url.endswith(".AppImage"):
            return "AppImage (portatile, qualsiasi distribuzione)", meta
        if url.endswith(".flatpak"):
            return "Flatpak (qualsiasi distribuzione con Flatpak)", meta
        return label, meta

    parts: List[str] = []

    if lang == "it":
        if version:
            parts.append(
                f'<div class="prose"><p>Ultima versione <strong>{_esc(version)}</strong> per '
                "Windows (x64) e Linux (x86-64). macOS non è supportato.</p></div>"
            )
        parts.append('<h2 id="windows">Windows 10 e 11</h2>')
    else:
        if version:
            parts.append(
                f'<div class="prose"><p>Latest version <strong>{_esc(version)}</strong> for '
                "Windows (x64) and Linux (x86-64). macOS is not supported.</p></div>"
            )
        parts.append('<h2 id="windows">Windows 10 and 11</h2>')

    parts.append('<div class="directory">')
    for url, label, meta in win_files:
        l_label, l_meta = _localize_pkg(url, label, meta)
        parts.append(_dir_link(url, l_label, l_meta))
    parts.append("</div>")

    parts.append('<h2 id="linux">Linux</h2>')
    parts.append('<div class="directory">')
    for url, label, meta in lin_files:
        l_label, l_meta = _localize_pkg(url, label, meta)
        parts.append(_dir_link(url, l_label, l_meta))
    parts.append("</div>")

    if lang == "it":
        parts.append("<h2>Pacchetti e verifica</h2>")
        parts.append('<div class="directory">')
        if sha_url:
            parts.append(_dir_link(sha_url, "Checksum SHA-256", "SHA256SUMS.txt"))
        parts.append(
            _dir_link(
                f"{REPO_URL}/releases/latest",
                "GitHub Releases",
                f"v{version}" if version else "Ultima release",
            )
        )
        parts.append(
            _dir_link(
                "https://github.com/Kissshot-2003/perihub-scoop",
                "Scoop (bucket community)",
                "Windows",
            )
        )
        parts.append(
            _dir_link(
                "https://appimage.github.io/PeriHub/",
                "AppImageHub",
                "Linux portatile",
            )
        )
        parts.append(
            _dir_link(
                f"{REPO_URL}#usb-permissions",
                "Permessi USB su Linux",
                "Regole udev per AppImage e Flatpak",
            )
        )
        parts.append(
            _dir_link(
                f"{REPO_URL}/blob/main/CODE_SIGNING.md",
                "Firma del codice",
                "CODE_SIGNING.md",
            )
        )
        install_notes = (
            "<p>Chiudi le app ufficiali dei produttori (G HUB, SteelSeries GG, iCUE, Synapse) e "
            "disattiva il loro avvio automatico prima di aprire PeriHub.</p>"
            "<p>Gli installer GitHub (.exe e .msi) non sono firmati. La build su "
            '<a href="https://apps.microsoft.com/detail/9PP9VPW4F327?cid=ph_download">Microsoft Store</a> è firmata '
            "da Microsoft ma può arrivare più tardi e non registra il traffico USB.</p>"
            "<p>Con WinGet usa <code>winget install --id hex-dump.PeriHub -e</code>. Su Linux "
            "<code>.deb</code> e <code>.rpm</code> configurano le regole USB in automatico.</p>"
        )
        parts.append(
            _dir_details(
                "Note di installazione",
                "WinGet, firma Windows e regole USB Linux",
                install_notes,
            )
        )
        parts.append("</div>")
    else:
        parts.append("<h2>Packages and verification</h2>")
        parts.append('<div class="directory">')
        if sha_url:
            parts.append(_dir_link(sha_url, "SHA-256 checksums", "SHA256SUMS.txt"))
        parts.append(
            _dir_link(
                f"{REPO_URL}/releases/latest",
                "GitHub Releases",
                f"v{version}" if version else "Latest release",
            )
        )
        parts.append(
            _dir_link(
                "https://github.com/Kissshot-2003/perihub-scoop",
                "Scoop community bucket",
                "Windows package manager",
            )
        )
        parts.append(
            _dir_link(
                "https://appimage.github.io/PeriHub/",
                "AppImageHub",
                "Linux portable build",
            )
        )
        parts.append(
            _dir_link(
                f"{REPO_URL}#usb-permissions",
                "Linux USB permissions",
                "udev setup for AppImage and Flatpak",
            )
        )
        parts.append(
            _dir_link(
                f"{REPO_URL}/blob/main/CODE_SIGNING.md",
                "Code signing policy",
                "CODE_SIGNING.md",
            )
        )
        install_notes = (
            "<p>Quit the maker's app (G HUB, SteelSeries GG, iCUE, Synapse) and disable its "
            "autostart before opening PeriHub.</p>"
            "<p>GitHub Windows installers (.exe and .msi) are unsigned. The "
            '<a href="https://apps.microsoft.com/detail/9PP9VPW4F327?cid=ph_download">Microsoft Store</a> build is '
            "signed by Microsoft but may arrive later and cannot record USB traffic.</p>"
            "<p>With WinGet run <code>winget install --id hex-dump.PeriHub -e</code>. On Linux "
            "<code>.deb</code> and <code>.rpm</code> set up USB access automatically.</p>"
        )
        parts.append(
            _dir_details(
                "Installation notes",
                "WinGet, unsigned Windows builds and Linux udev rules",
                install_notes,
            )
        )
        parts.append("</div>")

    return "\n".join(parts)


def _find_changelog(src: Path) -> Optional[Path]:
    candidates = [
        Path(__file__).resolve().parents[2] / "CHANGELOG.md",
        src / "CHANGELOG.md",
        src.parent / "CHANGELOG.md",
        Path.cwd() / "CHANGELOG.md",
    ]
    for path in candidates:
        if path.is_file():
            return path
    return None


def _inline_md_to_html(text: str) -> str:
    """Convert a small safe subset of inline Markdown (links, bold, code) to HTML."""
    escaped = html.escape(text, quote=True)
    escaped = re.sub(
        r"\[([^\]]+)\]\((https?://[^)\s]+)\)",
        r'<a href="\2">\1</a>',
        escaped,
    )
    escaped = re.sub(r"`([^`]+)`", r"<code>\1</code>", escaped)
    escaped = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", escaped)
    return escaped


def _first_whole_sentence(line: str) -> str:
    """Extract the first complete sentence from a changelog bullet without chopping words."""
    text = line.strip()
    in_code = False
    paren_depth = 0
    bracket_depth = 0
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if ch == "`":
            in_code = not in_code
        elif not in_code:
            if ch == "(":
                paren_depth += 1
            elif ch == ")" and paren_depth > 0:
                paren_depth -= 1
            elif ch == "[":
                bracket_depth += 1
            elif ch == "]" and bracket_depth > 0:
                bracket_depth -= 1
            elif ch == "." and paren_depth == 0 and bracket_depth == 0:
                if i + 1 == n:
                    return text
                if text[i + 1] == " " and i >= 20:
                    prev_word = text[:i].rsplit(" ", 1)[-1]
                    # Avoid splitting on version numbers or abbreviations like MK.2
                    if not re.search(r"(?:^|\b)(?:MK|v?\d+)$", prev_word, re.I):
                        return text[: i + 1].strip()
        i += 1
    return text


def _pick_release_bullets(
    sections: List[Tuple[str, List[str]]], max_bullets: int = 3
) -> List[str]:
    """Select up to ``max_bullets`` concise whole-sentence bullets across a release's sections."""
    candidates: List[Tuple[int, int, str]] = []
    for sec_idx, (_sec_name, items) in enumerate(sections):
        for item_idx, item in enumerate(items):
            sent = _first_whole_sentence(item)
            plain_len = len(re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", sent))
            candidates.append((sec_idx, item_idx, sent, plain_len))  # type: ignore[arg-type]

    if not candidates:
        return []

    picked: List[str] = []
    used_sections: set[int] = set()
    used_indices: set[Tuple[int, int]] = set()

    # First pass: pick one concise bullet (<= 220 plain chars) per distinct section
    for sec_idx in sorted({c[0] for c in candidates}):
        sec_cands = [c for c in candidates if c[0] == sec_idx]
        short = [c for c in sec_cands if c[3] <= 220]  # type: ignore[index]
        if not short:
            continue
        chosen = short[0]
        picked.append(chosen[2])
        used_sections.add(sec_idx)
        used_indices.add((chosen[0], chosen[1]))
        if len(picked) >= max_bullets:
            return picked

    # Second pass: fill remaining slots with concise bullets, then shortest remaining
    remaining = [c for c in candidates if (c[0], c[1]) not in used_indices]
    short_rem = [c for c in remaining if c[3] <= 220]  # type: ignore[index]
    pool = short_rem if short_rem else sorted(remaining, key=lambda c: c[3])  # type: ignore[index]
    for c in pool:
        picked.append(c[2])
        if len(picked) >= max_bullets:
            break

    return picked


def _parse_changelog(
    changelog_path: Path, max_numbered_releases: int = 6
) -> List[Dict[str, object]]:
    """Parse Unreleased plus up to ``max_numbered_releases`` releases from ``CHANGELOG.md``."""
    raw = changelog_path.read_text("utf-8")
    blocks = re.split(r"(?m)^##\s+", raw)
    releases: List[Dict[str, object]] = []
    numbered_count = 0

    for block in blocks[1:]:
        lines = block.splitlines()
        if not lines:
            continue
        heading = lines[0].strip()
        if heading.lower() == "unreleased":
            version = "Unreleased"
            date = ""
        else:
            if numbered_count >= max_numbered_releases:
                break
            m = re.match(r"^([^\s—–-]+)\s*[—–-]\s*(.+)$", heading)
            if m:
                version = m.group(1).strip()
                date = m.group(2).strip()
            else:
                version = heading
                date = ""
            numbered_count += 1

        sections: List[Tuple[str, List[str]]] = []
        current_sec: Optional[str] = None
        current_items: List[str] = []

        for line in lines[1:]:
            stripped = line.strip()
            if not stripped or stripped.startswith("<!--"):
                continue
            if stripped.startswith("### "):
                if current_sec is not None and current_items:
                    sections.append((current_sec, current_items))
                current_sec = stripped[4:].strip()
                current_items = []
            elif stripped.startswith("- "):
                if current_sec is None:
                    current_sec = "Changes"
                    current_items = []
                current_items.append(stripped[2:].strip())

        if current_sec is not None and current_items:
            sections.append((current_sec, current_items))

        releases.append(
            {
                "version": version,
                "date": date,
                "bullets": _pick_release_bullets(sections, max_bullets=3),
            }
        )

    return releases


def _render_changelog(src: Path, lang: str) -> str:
    cl_path = _find_changelog(src)
    releases = _parse_changelog(cl_path, max_numbered_releases=6) if cl_path else []

    parts: List[str] = []
    if lang == "it":
        parts.append(
            '<div class="prose">'
            "<p>Sintesi delle ultime sei versioni e dei lavori in sviluppo estratti da "
            "<code>CHANGELOG.md</code> (in inglese).</p>"
            "</div>"
        )

    parts.append('<div class="directory">')
    opened_first_release = False
    for rel in releases:
        version = str(rel["version"])
        date = str(rel["date"])
        bullets: List[str] = rel["bullets"]  # type: ignore[assignment]

        prose_bits: List[str] = []
        if bullets:
            prose_bits.append("<ul>")
            for item in bullets:
                prose_bits.append(f"<li>{_inline_md_to_html(item)}</li>")
            prose_bits.append("</ul>")

        if version == "Unreleased":
            link_url = f"{REPO_URL}/blob/main/CHANGELOG.md"
            link_text = (
                "Leggi le modifiche in sviluppo su GitHub"
                if lang == "it"
                else "Read full development notes on GitHub"
            )
        else:
            link_url = f"{REPO_URL}/releases/tag/v{version}"
            link_text = (
                f"Release completa v{version} su GitHub"
                if lang == "it"
                else f"Full v{version} release on GitHub"
            )
        prose_bits.append(f'<p><a href="{_esc(link_url)}">{_esc(link_text)}</a></p>')

        is_open = False
        if version != "Unreleased" and not opened_first_release:
            is_open = True
            opened_first_release = True

        title = (
            "In sviluppo"
            if (lang == "it" and version == "Unreleased")
            else ("Development" if version == "Unreleased" else version)
        )
        detail = date if date else ("Prossima versione" if lang == "it" else "Next release")
        parts.append(
            _dir_details(
                title,
                detail,
                "\n".join(prose_bits),
                open_by_default=is_open,
                prose_lang="en" if lang == "it" else None,
            )
        )
    parts.append("</div>")

    links_h2 = "Archivio" if lang == "it" else "Archive"
    parts.append(f"<h2>{_esc(links_h2)}</h2>")
    parts.append('<div class="directory">')
    if lang == "it":
        parts.append(
            _dir_link(
                f"{REPO_URL}/blob/main/CHANGELOG.md",
                "CHANGELOG.md completo",
                "Cronologia integrale su GitHub",
            )
        )
        parts.append(
            _dir_link(
                f"{REPO_URL}/releases",
                "Tutte le release su GitHub",
                "Note e pacchetti precedenti",
            )
        )
        parts.append(_dir_link("download.html", "Scarica l'ultima versione", "Windows e Linux"))
    else:
        parts.append(
            _dir_link(
                f"{REPO_URL}/blob/main/CHANGELOG.md",
                "Full CHANGELOG.md",
                "Complete history on GitHub",
            )
        )
        parts.append(
            _dir_link(
                f"{REPO_URL}/releases",
                "All GitHub releases",
                "Release notes and older packages",
            )
        )
        parts.append(_dir_link("download.html", "Download latest version", "Windows and Linux"))
    parts.append("</div>")

    return "\n".join(parts)


def _render_contribute(src: Path, lang: str) -> str:
    root = _root_prefix(lang)
    if lang == "it":
        steps_h2 = "Invia un report guidato"
        steps_html = (
            '<div class="prose">'
            "<ol>"
            "<li>Installa PeriHub e chiudi l'app ufficiale del produttore (G HUB, SteelSeries GG, "
            "iCUE, Synapse o simili).</li>"
            "<li>Collega il dispositivo, apri <strong>Testa il mio dispositivo</strong> nella barra "
            "laterale e segui i passaggi guidati.</li>"
            "<li>Controlla i dati e rimuovi eventuali informazioni personali o numeri di serie prima "
            "di inviare il report pubblico su GitHub. Il test di salvataggio è facoltativo.</li>"
            "</ol>"
            f'<p>Prima di aprire una nuova richiesta o un nuovo report, cerca il tuo modello tra le '
            f'<a href="{REPO_URL}/issues">issue esistenti su GitHub</a> e rispondi nel thread del '
            "modello per evitare duplicati.</p>"
            "</div>"
        )
        forms_h2 = "Moduli su GitHub"
        forms = [
            (
                f"{REPO_URL}/issues/new?template=01_test_report.yml",
                "Report di test",
                "Condividi come PeriHub legge o salva su un modello in catalogo.",
            ),
            (
                f"{REPO_URL}/issues/new?template=bug_report.yml",
                "Segnalazione bug",
                "Segnala un crash o un comportamento errato con sistema, versione e log.",
            ),
            (
                f"{REPO_URL}/issues/new?template=device_request.yml",
                "Richiesta nuovo dispositivo",
                "Proponi un dispositivo non in catalogo (includendo il suo ID USB) se non esiste già un thread per il tuo modello.",
            ),
        ]
        comm_h2 = "Community e codice"
        comm = [
            (REPO_URL, "Repository GitHub", "Codice MIT, pull request e note di protocollo."),
            (f"{REPO_URL}/discussions", "GitHub Discussions", "Domande e discussioni pubbliche."),
            (DISCORD_URL, "Discord", "Chat con utenti e tester."),
            (
                f"{REPO_URL}/issues?q=is%3Aissue+label%3A%22test+report%22",
                "Report esistenti",
                "Controlla se il tuo modello ha già un report aperto.",
            ),
            ("devices.html", "Catalogo dispositivi", "Verifica lo stato attuale del tuo modello."),
            (f"{root}usb-id-lookup.html", "Ricerca ID USB", "Controlla l'ID hardware prima di aprire una richiesta (EN)."),
        ]
    else:
        steps_h2 = "Send a guided report"
        steps_html = (
            '<div class="prose">'
            "<ol>"
            "<li>Install PeriHub and quit the maker's app (G HUB, SteelSeries GG, iCUE, Synapse or "
            "similar).</li>"
            "<li>Connect your device, open <strong>Test my device</strong> in the sidebar and "
            "follow the guided steps.</li>"
            "<li>Review the output and remove personal details or serial numbers before posting it "
            "publicly on GitHub. The save test is optional.</li>"
            "</ol>"
            f'<p>Before opening a new request or report, search <a href="{REPO_URL}/issues">'
            "existing GitHub issues</a> for your model and reply in its existing thread to avoid "
            "duplicates.</p>"
            "</div>"
        )
        forms_h2 = "GitHub forms"
        forms = [
            (
                f"{REPO_URL}/issues/new?template=01_test_report.yml",
                "Test report",
                "Share how PeriHub reads or writes a model already in the catalog.",
            ),
            (
                f"{REPO_URL}/issues/new?template=bug_report.yml",
                "Bug report",
                "Report a crash or wrong reading with your OS, app version and log.",
            ),
            (
                f"{REPO_URL}/issues/new?template=device_request.yml",
                "Device request",
                "Request a device not yet listed (include its USB ID) if no thread for your model exists yet.",
            ),
        ]
        comm_h2 = "Community and code"
        comm = [
            (REPO_URL, "GitHub repository", "MIT source code, pull requests and protocol docs."),
            (f"{REPO_URL}/discussions", "GitHub Discussions", "Questions and public threads."),
            (DISCORD_URL, "Discord", "Chat with users and testers."),
            (
                f"{REPO_URL}/issues?q=is%3Aissue+label%3A%22test+report%22",
                "Existing test reports",
                "Check whether your model already has an open report.",
            ),
            ("devices.html", "Device catalog", "Check the current support level of your model."),
            (f"{root}usb-id-lookup.html", "USB ID lookup", "Look up your hardware ID before opening a request."),
        ]

    parts = [f"<h2>{_esc(steps_h2)}</h2>", steps_html, f"<h2>{_esc(forms_h2)}</h2>", '<div class="directory">']
    for href, title, desc in forms:
        parts.append(_dir_link(href, title, desc))
    parts.append("</div>")

    parts.append(f"<h2>{_esc(comm_h2)}</h2>")
    parts.append('<div class="directory">')
    for href, title, desc in comm:
        parts.append(_dir_link(href, title, desc))
    parts.append("</div>")
    return "\n".join(parts)


def _render_support(src: Path, lang: str) -> str:
    if lang == "it":
        return (
            '<div class="prose">'
            "<p>Se usi PeriHub, puoi sostenere il mio lavoro. Tutte le funzioni restano gratuite.</p>"
            f'<p><a class="action" href="{_esc(BUYMEACOFFEE_URL)}">Sostieni PeriHub su Buy Me a Coffee</a></p>'
            "</div>"
        )
    return (
        '<div class="prose">'
        "<p>If you use PeriHub, you can support my work. Every feature stays free.</p>"
        f'<p><a class="action" href="{_esc(BUYMEACOFFEE_URL)}">Support PeriHub on Buy Me a Coffee</a></p>'
        "</div>"
    )


def _render_privacy(src: Path, lang: str) -> str:
    privacy_html = (src / "privacy.html").read_text("utf-8")

    date_m = re.search(r'<p class="meta"[^>]*>(.*?)</p>', privacy_html, re.S)
    date_text = _strip_tags(date_m.group(1)) if date_m else "Last updated: 23 December 2026"

    summary_m = re.search(r'<p class="summary"[^>]*>(.*?)</p>', privacy_html, re.S)
    summary_inner = summary_m.group(1).strip() if summary_m else ""

    prose_m = re.search(r'<div class="prose">(.*?)</div>\s*</div>\s*</main>', privacy_html, re.S)
    prose_inner = prose_m.group(1).strip() if prose_m else ""

    parts: List[str] = []
    if lang == "it":
        parts.append(
            '<div class="prose">'
            "<p>Nessun cookie, nessuna analitica e nessuna telemetria. Puoi configurare i "
            "dispositivi offline senza account. I report che scegli di pubblicare su GitHub sono "
            "pubblici.</p>"
            f"<p>Il testo legale completo che segue è l'originale in inglese ({_esc(date_text)}).</p>"
            "</div>"
        )
        parts.append(f'<div class="prose" lang="en">\n<p>{_esc(date_text)}</p>\n{prose_inner}\n</div>')
    else:
        meta_block = f"<p>{_esc(date_text)}</p>"
        if summary_inner:
            meta_block += f"\n<p>{summary_inner}</p>"
        parts.append(f'<div class="prose">\n{meta_block}\n{prose_inner}\n</div>')

    return "\n".join(parts)


def _render_press(src: Path, lang: str) -> str:
    root = _root_prefix(lang)
    info = _parse_downloads_from_index(src)
    version = str(info["version"])

    model_count = 0
    brand_count = 0
    ci_path = src / "catalog-index.json"
    if ci_path.is_file():
        ci = json.loads(ci_path.read_text("utf-8"))
        counts = ci.get("counts", {})
        model_count = int(counts.get("models", 0))
        brand_count = int(counts.get("brands", 0))

    asset_specs_en = [
        ("press/perihub-logo.svg", "PeriHub logo (SVG)", "Vector logo"),
        ("press/perihub-logo.png", "PeriHub logo (PNG)", "512 x 512"),
        ("social-preview.png", "Social banner (PNG)", "1280 x 640"),
        ("screenshots/hero.png", "Keyboard and mouse overview (PNG)", "1500 x 990 · simulated"),
        ("screenshots/keyboard-lighting.png", "Keyboard lighting (PNG)", "1160 x 780 · simulated"),
        ("screenshots/keyboard-keys.png", "Key remapping (PNG)", "1160 x 780 · simulated"),
        ("screenshots/mouse-dpi.png", "Mouse DPI and polling rate (PNG)", "1160 x 780 · simulated"),
        ("screenshots/mouse-buttons.png", "Mouse buttons (PNG)", "1160 x 780 · simulated"),
        ("screenshots/mouse-lighting.png", "Mouse lighting (PNG)", "1160 x 780 · simulated"),
        ("screenshots/corsair-mouse.png", "Corsair mouse view (PNG)", "Simulated"),
        ("screenshots/razer-mouse.png", "Razer mouse view (PNG)", "Simulated"),
    ]
    asset_specs_it = [
        ("press/perihub-logo.svg", "Logo PeriHub (SVG)", "Logo vettoriale"),
        ("press/perihub-logo.png", "Logo PeriHub (PNG)", "512 x 512"),
        ("social-preview.png", "Banner social (PNG)", "1280 x 640"),
        ("screenshots/hero.png", "Panoramica tastiera e mouse (PNG)", "1500 x 990 · simulato"),
        ("screenshots/keyboard-lighting.png", "Illuminazione tastiera (PNG)", "1160 x 780 · simulato"),
        ("screenshots/keyboard-keys.png", "Rimappatura tasti (PNG)", "1160 x 780 · simulato"),
        ("screenshots/mouse-dpi.png", "DPI e polling rate del mouse (PNG)", "1160 x 780 · simulato"),
        ("screenshots/mouse-buttons.png", "Pulsanti del mouse (PNG)", "1160 x 780 · simulato"),
        ("screenshots/mouse-lighting.png", "Illuminazione mouse (PNG)", "1160 x 780 · simulato"),
        ("screenshots/corsair-mouse.png", "Vista mouse Corsair (PNG)", "Simulato"),
        ("screenshots/razer-mouse.png", "Vista mouse Razer (PNG)", "Simulato"),
    ]

    asset_specs = asset_specs_it if lang == "it" else asset_specs_en
    parts: List[str] = []

    if lang == "it":
        parts.append("<h2>Dati essenziali</h2>")
        facts_html = (
            "<p>PeriHub è un'app gratuita e open source (MIT) per Windows e Linux che configura "
            "illuminazione, DPI, polling rate, pulsanti, rimappatura tasti e macro su mouse e "
            "tastiere di più marchi, offline e senza account né telemetria.</p>"
            "<ul>"
            f"<li><strong>Versione attuale</strong> {_esc(version or 'vedi GitHub Releases')}</li>"
            f"<li><strong>Catalogo</strong> {model_count} modelli riconosciuti di {brand_count} "
            "marchi. Controlla sempre il livello di supporto di ogni modello nel catalogo.</li>"
            "<li><strong>Sistemi</strong> Windows (x64) e Linux (x86-64). Nessuna versione macOS.</li>"
            "<li><strong>Tecnologia</strong> Rust, Tauri e Svelte.</li>"
            "</ul>"
        )
        parts.append(f'<div class="prose">{facts_html}</div>')
        parts.append("<h2>Logo e screenshot</h2>")
        parts.append(
            '<div class="prose">'
            "<p>Gli screenshot usano dispositivi simulati. Logo e immagini sono liberamente "
            "utilizzabili in articoli e video su PeriHub.</p>"
            "</div>"
        )
    else:
        parts.append("<h2>Key facts</h2>")
        facts_html = (
            "<p>PeriHub is a free, open-source (MIT) desktop app for Windows and Linux that "
            "configures lighting, DPI, polling rate, buttons, key remapping and macros across "
            "brands, offline with no account and no telemetry.</p>"
            "<ul>"
            f"<li><strong>Latest version</strong> {_esc(version or 'see GitHub Releases')}</li>"
            f"<li><strong>Catalog</strong> {model_count} recognized models across {brand_count} "
            "brands. Check each model's status in the catalog before calling it supported.</li>"
            "<li><strong>Systems</strong> Windows (x64) and Linux (x86-64). No macOS build.</li>"
            "<li><strong>Built with</strong> Rust, Tauri and Svelte.</li>"
            "</ul>"
        )
        parts.append(f'<div class="prose">{facts_html}</div>')
        parts.append("<h2>Logo and screenshots</h2>")
        parts.append(
            '<div class="prose">'
            "<p>Screenshots use simulated devices. You may use the logo and screenshots in "
            "articles and videos about PeriHub.</p>"
            "</div>"
        )

    parts.append('<div class="directory">')
    for rel_path, label, note in asset_specs:
        full_path = src / rel_path
        if not full_path.is_file():
            continue
        size_str = _format_bytes(full_path.stat().st_size)
        detail = f"{note} · {size_str}" if note else size_str
        parts.append(_dir_link(f"{root}{rel_path}", label, detail))
    parts.append("</div>")

    contact_h2 = "Contatti e collegamenti" if lang == "it" else "Contact and links"
    parts.append(f"<h2>{_esc(contact_h2)}</h2>")
    parts.append('<div class="directory">')
    if lang == "it":
        parts.append(_dir_link(f"mailto:{CONTACT_EMAIL}", CONTACT_EMAIL, "Contatto stampa"))
        parts.append(_dir_link(f"{REPO_URL}/issues", "GitHub Issues", "Bug e richieste dispositivi"))
        parts.append(_dir_link(DISCORD_URL, "Discord", "Community utenti e tester"))
        parts.append(_dir_link("devices.html", "Catalogo dispositivi", "Stato di ogni modello"))
        parts.append(_dir_link("guides.html#field-reports", "Report dal campo", "Verifiche su hardware reale"))
        parts.append(_dir_link("privacy.html", "Privacy", "Dati trattati da sito e app"))
    else:
        parts.append(_dir_link(f"mailto:{CONTACT_EMAIL}", CONTACT_EMAIL, "Press inquiries"))
        parts.append(_dir_link(f"{REPO_URL}/issues", "GitHub Issues", "Bug reports and device requests"))
        parts.append(_dir_link(DISCORD_URL, "Discord", "User and tester community"))
        parts.append(_dir_link("devices.html", "Device catalog", "Exact support level of each model"))
        parts.append(_dir_link("guides.html#field-reports", "Field reports", "Real-hardware test results"))
        parts.append(_dir_link("privacy.html", "Privacy", "What the website and app handle"))
    parts.append("</div>")

    return "\n".join(parts)


_RENDERERS = {
    "tools": _render_tools,
    "guides": _render_guides,
    "download": _render_download,
    "changelog": _render_changelog,
    "contribute": _render_contribute,
    "support": _render_support,
    "privacy": _render_privacy,
    "press": _render_press,
}


def render(src: Path, lang: str, page: str) -> str:
    """Render the HTML body fragment for an essential site page.

    Args:
        src: Path to the existing built site directory (English root, e.g. ``/tmp/ph10after``).
        lang: Language code, ``"en"`` or ``"it"``.
        page: Page filename stem: ``tools``, ``guides``, ``download``, ``changelog``,
            ``contribute``, ``support``, ``privacy``, or ``press``.

    Returns:
        An HTML fragment without ``<h1>``, ``<main>``, ``<header>``, or ``<footer>``.
    """
    src_path = Path(src)
    norm_lang = lang.strip().lower()
    norm_page = page.strip().lower()
    if norm_lang not in SUPPORTED_LANGS:
        raise ValueError(f"Unsupported lang: {lang!r} (expected one of {SUPPORTED_LANGS})")
    if norm_page not in _RENDERERS:
        raise ValueError(f"Unsupported page: {page!r} (expected one of {SUPPORTED_PAGES})")
    return _RENDERERS[norm_page](src_path, norm_lang)
