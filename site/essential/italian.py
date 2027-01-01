#!/usr/bin/env python3
"""Post-processing step for Italian localization of the essential PeriHub site.

Called after ``build.py`` and ``localized_tools.py``:
- Translates ``it/privacy.html`` fully as a courtesy translation while retaining
  the full authoritative English original on the same page.
- Translates the ``it/changelog.html`` summary entries (Unreleased + recent six
  releases) into Italian with dynamic graceful fallback and accurate English
  language labels for any untranslated future entries.
- Delegates Italian browser tools and device catalog localization to
  ``italian_tools.apply(src, dst)`` and ``italian_catalog.apply(src, dst)``.
- Leaves all English pages untouched.

Usage:
    python site/essential/italian.py /path/to/src /path/to/essential/output
"""

from __future__ import annotations

import argparse
import html as html_lib
import re
import sys
from pathlib import Path
from typing import Any

ESSENTIAL_DIR = Path(__file__).resolve().parent
if str(ESSENTIAL_DIR) not in sys.path:
    sys.path.insert(0, str(ESSENTIAL_DIR))

_EN_MONTHS_IT: dict[str, str] = {
    "january": "gennaio",
    "february": "febbraio",
    "march": "marzo",
    "april": "aprile",
    "may": "maggio",
    "june": "giugno",
    "july": "luglio",
    "august": "agosto",
    "september": "settembre",
    "october": "ottobre",
    "november": "novembre",
    "december": "dicembre",
}

_PRIVACY_IT_BODY = """\
        <h2 id="responsibility">1. Chi è responsabile</h2>
        <p>PeriHub è un progetto gratuito, non commerciale e open source mantenuto da un privato cittadino, <a href="https://github.com/hex-dump">hex-dump</a>, residente in Italia. Non è un'azienda e non vende nulla. Contatto: <a href="mailto:perihub.app@outlook.com">perihub.app@outlook.com</a> (maggiori dettagli in <a href="#contact">Contatti</a>).</p>

        <h2 id="website">2. Il sito web</h2>
        <h3>2.1. Cosa non fa il sito web</h3>
        <ul>
          <li>Non imposta <b>alcun cookie</b> e non memorizza nulla nel tuo browser (nemmeno nel local storage), quindi non c'è alcun banner per i cookie.</li>
          <li>Non utilizza <b>analitiche, tracker, pubblicità né plugin di social media</b>.</li>
          <li>Non carica <b>nulla da altri siti web</b>: nessun font esterno, script o rete CDN. Tutti i file provengono da GitHub Pages.</li>
          <li>Il catalogo e gli strumenti nel browser elaborano i tuoi dati localmente. Non inviano le tue ricerche, gli ID hardware o i dati dei test ad alcun server.</li>
        </ul>
        <p>Gli <a href="https://github.com/hex-dump/perihub/tree/main/site">script del sito web</a> selezionano il download per il tuo sistema, copiano un link quando richiesto ed eseguono la ricerca nel catalogo e i test dei dispositivi nel tuo browser. Il test della tastiera mostra l'ultimo tasto premuto anche dopo che hai smesso di digitare. Scegli <b>Azzera contatori</b> (Reset counters) per cancellarlo. Evita di inserire password o numeri di serie.</p>

        <h3>2.2. Hosting: GitHub Pages</h3>
        <p>Il sito web è ospitato da <b>GitHub Pages</b>, un servizio di GitHub, Inc. (Stati Uniti), parte di Microsoft. Come con qualsiasi server web, quando carica la pagina il tuo browser invia a GitHub dati tecnici come il tuo indirizzo IP e lo user agent. GitHub dichiara di poter registrare gli indirizzi IP dei visitatori per mantenere sicuro il servizio e rispettare la legge, e tratta questi dati come titolare autonomo, secondo la <a href="https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement">GitHub General Privacy Statement</a>, che spiega anche i trasferimenti di dati al di fuori dell'UE. Il manutentore non ha accesso a questi log del server. Google Search Console fornisce statistiche aggregate di ricerca, inclusi clic e impressioni per pagina.</p>

        <h3>2.3. Download</h3>
        <p>I pulsanti di download puntano ai file dell'ultima release su GitHub. Scaricare un file costituisce una richiesta a GitHub, come descritto sopra. Il manutentore può vedere soltanto il numero totale di download di ciascun file, così come GitHub lo mostra a ogni progetto, senza alcun dato che identifichi chi lo ha scaricato.</p>

        <h3>2.4. Collegamenti ad altri siti web</h3>
        <p>Il sito web contiene collegamenti a GitHub (repository, issue, discussioni), a Buy Me a Coffee e a un bucket Scoop gestito dalla community. Tali siti hanno le proprie informative sulla privacy, che si applicano nel momento in cui li apri.</p>

        <h2 id="app">3. L'app PeriHub</h2>
        <h3>3.1. Dati che restano sul tuo PC</h3>
        <p>PeriHub conserva solo sul tuo PC le tue impostazioni, le illuminazioni salvate, i profili per app, le macro, i backup che crea prima di scrivere su un dispositivo e un file di log (sotto 1 MB, che registra i dispositivi collegati, gli errori e gli aggiornamenti, mai i tasti premuti o le app che usi). Controlla sempre eventuali report o file diagnostici allegati prima di condividerli. Puoi eliminare tutto in qualsiasi momento rimuovendo queste cartelle:</p>
        <ul>
          <li>Linux: <code>~/.config/perihub/</code>, <code>~/.local/state/perihub/</code> e <code>~/.local/share/io.github.hexdump.perihub/</code></li>
          <li>Windows: <code>%APPDATA%\\perihub\\</code> e <code>%LOCALAPPDATA%\\io.github.hexdump.perihub\\</code></li>
          <li>Windows (Microsoft Store): sotto <code>%LOCALAPPDATA%\\Packages\\perihub.PeriHub_h0aecagh2z5dy\\LocalCache\\</code> (mostrata in <b>Impostazioni</b>)</li>
        </ul>

        <h3>3.2. Pressione dei tasti e app in primo piano</h3>
        <p>L'illuminazione reattiva e le macro software leggono la pressione dei tasti, e i profili per app leggono quale app è in primo piano (il nome del suo eseguibile o la classe della finestra, mai i titoli o i contenuti delle finestre). Ciò avviene esclusivamente sul tuo PC, solo mentre usi queste funzioni, e nulla di tutto ciò viene memorizzato, registrato nei log o inviato. La sezione <a href="https://github.com/hex-dump/perihub#safety">Safety</a> del README spiega esattamente cosa viene letto e quando.</p>

        <h3>3.3. Controllo aggiornamenti su Windows e Linux</h3>
        <p>Su Windows, all'avvio di PeriHub e poi una volta al giorno, l'app richiede a GitHub un piccolo file che descrive l'ultima release. La richiesta di <code>latest.json</code> comunica a GitHub il tuo indirizzo IP, la versione di PeriHub, il sistema operativo e l'architettura della CPU. Non viene inviato alcun identificativo, impostazione o informazione sui dispositivi, e il manutentore non riceve nulla. Puoi disattivare questa funzione in <b>Impostazioni → Aggiornamenti</b>. Quando trova una nuova versione la scarica subito da GitHub, così l'aggiornamento può avviarsi immediatamente, ma la installa solo quando clicchi su <b>Aggiorna e riavvia</b>. Su Linux i pacchetti <code>.deb</code>, <code>.rpm</code>, AppImage e Flatpak effettuano la stessa richiesta, che mostra solo un avviso con un link alla pagina della release: non installano nulla da soli. Il pacchetto Arch da AUR, e Windows quando PeriHub è installato dal Microsoft Store o con Scoop, saltano questi controlli perché vengono aggiornati dal rispettivo gestore pacchetti.</p>

        <h3>3.4. Azioni che avvengono solo su tua richiesta</h3>
        <ul>
          <li><b>Report e richieste.</b> Controlla i dettagli e le letture del dispositivo prima di inviarli. Puoi usare un modulo nel browser oppure accedere per inviare una issue da PeriHub. Le issue di GitHub sono pubbliche e includono il tuo nome utente GitHub.</li>
          <li><b>Accesso a GitHub.</b> PeriHub conserva il token di accesso nel portachiavi di sistema, oppure in memoria fino alla chiusura dell'app se il portachiavi non è disponibile. Usa <b>Impostazioni → Problemi e log → Esci da GitHub</b> per rimuoverlo localmente. Per revocare l'accesso, usa <a href="https://github.com/settings/applications">Authorized GitHub Apps</a>.</li>
          <li><b>Registrazioni USB.</b> Se avvii una registrazione per la richiesta di un dispositivo, controlla ciò che hai catturato prima di condividere il file. Evita di digitare informazioni private durante la registrazione.</li>
          <li><b>Le macro che aprono un sito web</b> avviano il tuo browser, che si connette autonomamente.</li>
        </ul>

        <h2 id="donations">4. Donazioni</h2>
        <p>Le donazioni passano attraverso <b>Buy Me a Coffee</b>, che gestisce i pagamenti con i propri partner secondo <a href="https://www.buymeacoffee.com/privacy-policy">la propria informativa sulla privacy</a>. Il manutentore riceve solo ciò che Buy Me a Coffee trasmette ai creatori, come il nome e il messaggio che scegli di lasciare, e lo usa esclusivamente per vedere e ringraziare chi sostiene il progetto. Non viene condiviso con nessuno. Le donazioni sono facoltative e non sbloccano alcuna funzione.</p>

        <h2 id="rights">5. I tuoi diritti</h2>
        <p>Ai sensi del GDPR hai il diritto di accedere ai tuoi dati personali, rettificarli e cancellarli, di limitarne o opporti al trattamento e il diritto alla portabilità dei dati. Poiché il manutentore non raccoglie dati personali tramite il sito web o l'app, normalmente non c'è nulla a cui accedere o da cancellare. Per i dati detenuti da GitHub o Buy Me a Coffee, sono tali soggetti a poter dare seguito alla tua richiesta, secondo quanto indicato nelle rispettive informative.</p>
        <p>Hai inoltre il diritto di proporre reclamo a un'autorità di controllo: in Italia il <a href="https://www.garanteprivacy.it/">Garante per la protezione dei dati personali</a>, oppure l'autorità del Paese UE in cui risiedi o lavori.</p>

        <h2 id="children">6. Minori</h2>
        <p>PeriHub non è rivolto ai minori e, non raccogliendo alcun dato personale, non ne raccoglie nemmeno da minori.</p>

        <h2 id="changes">7. Modifiche a questa informativa</h2>
        <p>Se PeriHub o il sito web cambiano il modo in cui trattano i dati, questa pagina verrà aggiornata per prima, con una nuova data in alto. Ogni modifica è visibile nella <a href="https://github.com/hex-dump/perihub/commits/main/site/privacy.html">cronologia di questo file</a>.</p>

        <h2 id="contact">8. Contatti</h2>
        <p>Per domande su questa informativa o sui tuoi dati, scrivi a <a href="mailto:perihub.app@outlook.com">perihub.app@outlook.com</a>. Puoi anche aprire una discussione su <a href="https://github.com/hex-dump/perihub/discussions">GitHub Discussions</a>, che è pubblica. Le segnalazioni di sicurezza vanno inviate tramite il modulo di <a href="https://github.com/hex-dump/perihub/security/advisories/new">segnalazione privata</a> di GitHub, come spiegato in <a href="https://github.com/hex-dump/perihub/blob/main/SECURITY.md">SECURITY.md</a>.</p>"""


def _norm_bullet_key(html_fragment: str) -> str:
    """Normalize an HTML bullet fragment for resilient dictionary lookup."""
    text = html_lib.unescape(html_fragment)
    text = text.replace("\u2019", "'").replace("\u2018", "'")
    text = text.replace("\u201c", '"').replace("\u201d", '"')
    return re.sub(r"\s+", " ", text).strip()


_RAW_CHANGELOG_BULLETS_IT: list[tuple[str, str]] = [
    # Unreleased
    (
        'Corsair SCIMITAR RGB ELITE confirmed on real hardware by a tester (<a href="https://github.com/hex-dump/perihub/issues/375">#375</a>): now supported.',
        'Corsair SCIMITAR RGB ELITE confermato su hardware reale da un tester (<a href="https://github.com/hex-dump/perihub/issues/375">#375</a>): ora supportato.',
    ),
    (
        '<strong>Sending a device report</strong> now checks recent GitHub changes and matching issues instead of downloading the entire issue history on every submission.',
        '<strong>Invio di un report dispositivo</strong>: ora controlla le modifiche recenti su GitHub e le issue corrispondenti invece di scaricare l\'intera cronologia delle issue a ogni invio.',
    ),
    (
        '<strong>G502 HERO lighting preview</strong> resumes automatically after a temporary read error.',
        '<strong>Anteprima illuminazione G502 HERO</strong>: riprende automaticamente dopo un errore temporaneo di lettura.',
    ),
    # 0.20.0
    (
        '<strong>Logitech Alto Keys K98M through a Logi Bolt receiver, experimental</strong> (<a href="https://github.com/hex-dump/perihub/issues/583">#583</a>): its backlight can be turned on and off and its level set, behind the No warranty box.',
        '<strong>Logitech Alto Keys K98M tramite ricevitore Logi Bolt, sperimentale</strong> (<a href="https://github.com/hex-dump/perihub/issues/583">#583</a>): la retroilluminazione può essere accesa, spenta e regolata di intensità, dietro la casella Senza garanzia.',
    ),
    (
        '<strong>Wired Logitech G502 HERO</strong> now follows the active mouse’s colour on the drawing when the logo and DPI lights cycle together.',
        '<strong>Logitech G502 HERO via cavo</strong>: ora segue sul disegno il colore attivo del mouse quando le luci del logo e dei DPI cambiano insieme.',
    ),
    (
        '<strong>Keyboard page</strong>: clicking a key on the SteelSeries Apex 3 TKL in German no longer fails with <code>each_key_duplicate</code> (<a href="https://github.com/hex-dump/perihub/issues/597">#597</a>).',
        '<strong>Pagina tastiera</strong>: cliccare un tasto sulla SteelSeries Apex 3 TKL in tedesco non genera più l\'errore <code>each_key_duplicate</code> (<a href="https://github.com/hex-dump/perihub/issues/597">#597</a>).',
    ),
    # 0.19.0
    (
        '<strong>Logitech G910 Orion Spectrum (<code>046d:c335</code>), experimental, on Windows</strong> (<a href="https://github.com/hex-dump/perihub/issues/374">#374</a>): moves from read-only to the PRO K/DA driver (<code>Board</code>).',
        '<strong>Logitech G910 Orion Spectrum (<code>046d:c335</code>), sperimentale, su Windows</strong> (<a href="https://github.com/hex-dump/perihub/issues/374">#374</a>): passa da sola lettura al driver PRO K/DA (<code>Board</code>).',
    ),
    (
        '<strong>Logitech mice with profile format 10, such as a G502 X PLUS or G502 X Wireless with newer firmware: saving as an experimental feature, with the USB cable only</strong> (<a href="https://github.com/hex-dump/perihub/issues/490">#490</a>, <a href="https://github.com/hex-dump/perihub/issues/125">#125</a>, <a href="https://github.com/hex-dump/perihub/issues/358">#358</a>): PeriHub could only read them.',
        '<strong>Mouse Logitech con formato profilo 10, come G502 X PLUS o G502 X Wireless con firmware recente: salvataggio sperimentale, solo via cavo USB</strong> (<a href="https://github.com/hex-dump/perihub/issues/490">#490</a>, <a href="https://github.com/hex-dump/perihub/issues/125">#125</a>, <a href="https://github.com/hex-dump/perihub/issues/358">#358</a>): in precedenza PeriHub poteva solo leggerli.',
    ),
    (
        'The buttons of a Logitech G502 X PLUS have their names on the mouse page (Sniper (DPI Shift), Profile switch, DPI +…), not "Button 1" to "Button 11", in the order of its own profile, which is not the G502 HERO\'s (<a href="https://github.com/hex-dump/perihub/issues/490">#490</a>).',
        'I pulsanti del Logitech G502 X PLUS mostrano i propri nomi nella pagina del mouse (Sniper (DPI Shift), Cambio profilo, DPI +…), non «Button 1»–«Button 11», nell\'ordine del proprio profilo, diverso da quello del G502 HERO (<a href="https://github.com/hex-dump/perihub/issues/490">#490</a>).',
    ),
    # 0.18.1
    (
        '<strong>Corsair K70 RGB MK.2 (<code>1b1c:1b49</code>), read-only</strong> (<a href="https://github.com/hex-dump/perihub/issues/491">#491</a>): PeriHub shows its firmware, polling rate and physical layout.',
        '<strong>Corsair K70 RGB MK.2 (<code>1b1c:1b49</code>), sola lettura</strong> (<a href="https://github.com/hex-dump/perihub/issues/491">#491</a>): PeriHub mostra firmware, polling rate e layout fisico.',
    ),
    (
        '<strong>Website: the page of a Logitech device read directly (G815, MX Keys Mini and the others of that family) described another model</strong> (the Signature M650 L): each page now takes the row of its own model.',
        '<strong>Sito web: la pagina di un dispositivo Logitech letto direttamente (G815, MX Keys Mini e altri della stessa famiglia) descriveva un altro modello</strong> (Signature M650 L): ora ogni pagina usa la riga del proprio modello.',
    ),
    (
        '<strong>Corsair K55 RGB</strong> (<a href="https://github.com/hex-dump/perihub/issues/255">#255</a>): PeriHub could take the wrong collection for its control interface, because the keyboard lists the same usage page on the interface it types on, and then not open it or get no answer.',
        '<strong>Corsair K55 RGB</strong> (<a href="https://github.com/hex-dump/perihub/issues/255">#255</a>): PeriHub poteva selezionare la collection errata per l\'interfaccia di controllo, perché la tastiera espone la stessa usage page sull\'interfaccia di digitazione, non riuscendo poi ad aprirla o senza ricevere risposta.',
    ),
    # 0.18.0
    (
        'Corsair HARPOON RGB confirmed on real hardware by a tester (<a href="https://github.com/hex-dump/perihub/issues/430">#430</a>): now supported.',
        'Corsair HARPOON RGB confermato su hardware reale da un tester (<a href="https://github.com/hex-dump/perihub/issues/430">#430</a>): ora supportato.',
    ),
    (
        'The Redragon K708 Pro (<code>320f:511b</code> and <code>320f:511c</code>) is drawn as a 75% keyboard.',
        'La Redragon K708 Pro (<code>320f:511b</code> e <code>320f:511c</code>) viene disegnata come tastiera 75%.',
    ),
    (
        '<strong>The website moved to <a href="https://perihub.eu/">perihub.eu</a></strong>: links to the old address, <code>hex-dump.github.io/perihub</code>, lead to the new one.',
        '<strong>Il sito web si è spostato su <a href="https://perihub.eu/">perihub.eu</a></strong>: i collegamenti al vecchio indirizzo, <code>hex-dump.github.io/perihub</code>, rimandano al nuovo.',
    ),
    # 0.17.0
    (
        '<strong>Razer Tartarus V2</strong> (<a href="https://github.com/hex-dump/perihub/issues/347">#347</a>) — experimental brightness, temporary colour, game mode and macro indicator based on OpenRazer.',
        '<strong>Razer Tartarus V2</strong> (<a href="https://github.com/hex-dump/perihub/issues/347">#347</a>) — luminosità, colore temporaneo, modalità gioco e indicatore macro sperimentali basati su OpenRazer.',
    ),
    (
        '<strong>Duplicate GitHub reports and device requests</strong>: once a report is sent in a session, PeriHub replaces the send and browser-form buttons with a primary <strong>Open issue #N</strong> button and remembers the sent issue across panel reopens until the draft changes.',
        '<strong>Report e richieste dispositivo duplicati su GitHub</strong>: una volta inviato un report nella sessione, PeriHub sostituisce i pulsanti di invio e modulo browser con un pulsante principale <strong>Apri issue #N</strong> e ricorda la issue inviata anche riaprendo il pannello, finché la bozza non cambia.',
    ),
    (
        '<strong>Corsair HARPOON RGB mouse (<code>1b1c:1b3c</code>), read-only</strong> (<a href="https://github.com/hex-dump/perihub/issues/412">#412</a>): added from the owner\'s Windows HID descriptor in #412 and facts in <a href="https://gitlab.com/CalcProgrammer1/OpenRGB">OpenRGB</a> (GPL-2.0-or-later) and <a href="https://github.com/ckb-next/ckb-next">ckb-next</a> (GPL-2.0-only), with no code copied, described in <code>docs/protocols/corsair-legacy-mouse.md</code>.',
        '<strong>Mouse Corsair HARPOON RGB (<code>1b1c:1b3c</code>), sola lettura</strong> (<a href="https://github.com/hex-dump/perihub/issues/412">#412</a>): aggiunto dal descrittore HID Windows del proprietario in #412 e da dati di <a href="https://gitlab.com/CalcProgrammer1/OpenRGB">OpenRGB</a> (GPL-2.0-or-later) e <a href="https://github.com/ckb-next/ckb-next">ckb-next</a> (GPL-2.0-only), senza codice copiato, descritto in <code>docs/protocols/corsair-legacy-mouse.md</code>.',
    ),
    # 0.16.0
    (
        '<strong>Logitech G915 X keyboard on USB (<code>046d:c359</code>), read-only</strong> (<a href="https://github.com/hex-dump/perihub/issues/377">#377</a>): added from the owner\'s Linux HID descriptor.',
        '<strong>Tastiera Logitech G915 X via USB (<code>046d:c359</code>), sola lettura</strong> (<a href="https://github.com/hex-dump/perihub/issues/377">#377</a>): aggiunta dal descrittore HID Linux del proprietario.',
    ),
    (
        '<strong>GitHub reports and device requests</strong> — PeriHub prevents overlapping submissions of the same report, even if you reopen the panel.',
        '<strong>Report e richieste dispositivo su GitHub</strong> — PeriHub impedisce invii sovrapposti dello stesso report, anche se riapri il pannello.',
    ),
    (
        '<strong>Logitech G910 keyboard on USB (<code>046d:c335</code>), read-only</strong> (<a href="https://github.com/hex-dump/perihub/issues/374">#374</a>): added from the owner\'s Windows HID descriptor (and libratbag\'s device list).',
        '<strong>Tastiera Logitech G910 via USB (<code>046d:c335</code>), sola lettura</strong> (<a href="https://github.com/hex-dump/perihub/issues/374">#374</a>): aggiunta dal descrittore HID Windows del proprietario (e dall\'elenco dispositivi di libratbag).',
    ),
]

CHANGELOG_BULLETS_IT: dict[str, str] = {
    _norm_bullet_key(en): it for en, it in _RAW_CHANGELOG_BULLETS_IT
}
_KNOWN_IT_BULLETS: frozenset[str] = frozenset(
    _norm_bullet_key(it) for _, it in _RAW_CHANGELOG_BULLETS_IT
)

_CONFIRMED_RE = re.compile(
    r"^(?P<model>.+?)\s+confirmed on real hardware by a tester\s*"
    r"\((?P<link><a\s+href=\"[^\"]+\">#\d+</a>)\):\s*now supported\.$",
    re.S,
)
_CONFIRMED_IT_RE = re.compile(
    r"^.+?\s+confermato su hardware reale da un tester\s*"
    r"\(<a\s+href=\"[^\"]+\">#\d+</a>\):\s*ora supportato\.$",
    re.S,
)

_DIV_TAG_RE = re.compile(r"<div\b[^>]*>|</div>", re.I)
_DETAILS_RE = re.compile(
    r"(<details(?:\s+open)?>\s*<summary><strong>)(.*?)(</strong><span>)(.*?)(</span></summary>)"
    r'(<div\s+class="prose"(?:\s+lang="[^"]+")?>)(.*?)(</div></details>)',
    re.S,
)
_LI_RE = re.compile(r"<li(?:\s+lang=\"[^\"]+\")?>(.*?)</li>", re.S)
_UL_RE = re.compile(r"<ul(?:\s+lang=\"[^\"]+\")?>(.*?)</ul>", re.S)
_INTRO_PROSE_RE = re.compile(
    r'<div class="prose"><p>Sintesi .*?</p></div>',
    re.S,
)


def _strip_tags(fragment: str) -> str:
    text = re.sub(r"<[^>]+>", "", fragment)
    return re.sub(r"\s+", " ", html_lib.unescape(text)).strip()


def _localize_en_date(date_text: str) -> str:
    """Convert 'Last updated: 23 December 2026' into Italian."""
    cleaned = re.sub(r"^Last updated:\s*", "", date_text.strip(), flags=re.I)

    def _replace_month(match: re.Match[str]) -> str:
        month = match.group(0)
        return _EN_MONTHS_IT.get(month.lower(), month)

    month_pattern = re.compile(
        r"\b(" + "|".join(_EN_MONTHS_IT.keys()) + r")\b",
        re.I,
    )
    localized = month_pattern.sub(_replace_month, cleaned)
    return f"Ultimo aggiornamento: {localized}"


def _replace_eh_content(html_doc: str, new_inner: str) -> str:
    """Replace the inner HTML of <div class='eh-content'> using balanced <div> matching."""
    marker = re.search(r'<div\b[^>]*\bclass="[^"]*\beh-content\b[^"]*"[^>]*>', html_doc, re.I)
    if not marker:
        raise ValueError("Target HTML page missing <div class='eh-content'> container")

    start_inner = marker.end()
    depth = 1
    for m in _DIV_TAG_RE.finditer(html_doc, pos=start_inner):
        if m.group(0).lower().startswith("</div"):
            depth -= 1
            if depth == 0:
                return html_doc[:start_inner] + "\n" + new_inner.strip() + "\n    " + html_doc[m.start() :]
        else:
            depth += 1

    raise ValueError("Unclosed <div class='eh-content'> container")


def _prefix_en_ids(en_html: str) -> str:
    """Prefix section IDs and internal fragment links inside retained EN privacy text."""
    ids = set(re.findall(r'\bid="([^"]+)"', en_html))
    if not ids:
        return en_html

    def _repl_id(match: re.Match[str]) -> str:
        val = match.group(1)
        if val.startswith("en-"):
            return match.group(0)
        return f'id="en-{val}"'

    def _repl_href(match: re.Match[str]) -> str:
        val = match.group(1)
        if val in ids and not val.startswith("en-"):
            return f'href="#en-{val}"'
        return match.group(0)

    out = re.sub(r'\bid="([^"]+)"', _repl_id, en_html)
    out = re.sub(r'\bhref="#([^"]+)"', _repl_href, out)
    return out


def _extract_en_privacy(src: Path, existing_it_html: str) -> tuple[str, str]:
    """Extract (date_text, prose_inner_html) for the authoritative English privacy policy."""
    src_privacy = src / "privacy.html"
    if src_privacy.is_file():
        privacy_html = src_privacy.read_text(encoding="utf-8")
        date_m = re.search(r'<p class="meta"[^>]*>(.*?)</p>', privacy_html, re.S)
        date_text = _strip_tags(date_m.group(1)) if date_m else "Last updated: 23 December 2026"
        prose_m = re.search(r'<div class="prose">(.*?)</div>\s*</div>\s*</main>', privacy_html, re.S)
        if prose_m:
            return date_text, prose_m.group(1).strip()

    # Fallback: preserve existing lang="en" block from dst/it/privacy.html
    en_m = re.search(r'<div class="prose" lang="en">\s*(.*?)\s*</div>', existing_it_html, re.S)
    if not en_m:
        raise ValueError("Unable to locate English privacy policy source")
    en_block = en_m.group(1).strip()
    first_p = re.match(r"<p>(Last updated:.*?)</p>\s*(.*)", en_block, re.S | re.I)
    if first_p:
        return _strip_tags(first_p.group(1)), first_p.group(2).strip()
    return "Last updated: 23 December 2026", en_block


def translate_privacy_it(src: Path, dst: Path) -> bool:
    """Translate dst/it/privacy.html into full Italian courtesy copy while retaining EN original."""
    target = dst / "it" / "privacy.html"
    if not target.is_file():
        return False

    orig_doc = target.read_text(encoding="utf-8")
    date_text, en_prose_raw = _extract_en_privacy(src, orig_doc)
    date_it = _localize_en_date(date_text)
    en_prose_safe = _prefix_en_ids(en_prose_raw)

    new_content = (
        '<div class="prose">\n'
        f"<p>{html_lib.escape(date_it)}</p>\n"
        "<p>Nessun cookie, nessuna analitica e nessuna telemetria. Puoi configurare i "
        "dispositivi offline senza account. I report che scegli di pubblicare su GitHub sono "
        "pubblici.</p>\n"
        "<p>Traduzione di cortesia in italiano. In caso di dubbi interpretativi fa fede il "
        '<a href="#privacy-en">testo originale in inglese</a> riportato di seguito '
        f"({html_lib.escape(date_text)}).</p>\n"
        "<p>Questa informativa riguarda il sito web <code>perihub.eu</code> e l'app PeriHub. "
        "È redatta per rispettare il Regolamento generale sulla protezione dei dati dell'UE "
        "(GDPR, Regolamento (UE) 2016/679) e il Codice italiano in materia di protezione dei "
        "dati personali (D.Lgs. 196/2003, come modificato dal D.Lgs. 101/2018).</p>\n"
        f"{_PRIVACY_IT_BODY}\n"
        "</div>\n"
        '<div class="directory">\n'
        '<details id="privacy-en">\n'
        "<summary><strong>Testo originale in inglese</strong>"
        f"<span>Versione legale di riferimento · {html_lib.escape(date_text)}</span></summary>\n"
        '<div class="prose" lang="en">\n'
        f"<p>{html_lib.escape(date_text)}</p>\n"
        f"{en_prose_safe}\n"
        "</div>\n"
        "</details>\n"
        "</div>"
    )

    updated = _replace_eh_content(orig_doc, new_content)
    target.write_text(updated, encoding="utf-8")
    return True


def _translate_changelog_bullet(bullet_html: str) -> tuple[str, bool]:
    """Return (translated_or_original_html, is_italian)."""
    key = _norm_bullet_key(bullet_html)
    if key in CHANGELOG_BULLETS_IT:
        return CHANGELOG_BULLETS_IT[key], True
    if key in _KNOWN_IT_BULLETS or _CONFIRMED_IT_RE.match(key):
        return bullet_html.strip(), True

    m = _CONFIRMED_RE.match(key)
    if m:
        model = m.group("model").strip()
        link = m.group("link")
        return f"{model} confermato su hardware reale da un tester ({link}): ora supportato.", True

    return bullet_html.strip(), False


def _strip_en_suffix(detail: str) -> str:
    return re.sub(r"\s*·\s*(?:parzialmente\s+)?in inglese$", "", detail.strip())


def translate_changelog_it(dst: Path) -> dict[str, int]:
    """Translate dst/it/changelog.html summary entries with graceful English fallback."""
    target = dst / "it" / "changelog.html"
    if not target.is_file():
        return {"translated_bullets": 0, "english_bullets": 0}

    doc = target.read_text(encoding="utf-8")

    # Restrict processing to the releases directory before <h2>Archivio</h2>
    archive_idx = doc.find("<h2>Archivio</h2>")
    head_part = doc[:archive_idx] if archive_idx != -1 else doc
    tail_part = doc[archive_idx:] if archive_idx != -1 else ""

    total_translated = 0
    total_english = 0

    def _replace_details(match: re.Match[str]) -> str:
        nonlocal total_translated, total_english

        open_summary_prefix = match.group(1)
        title = match.group(2)
        mid_summary = match.group(3)
        detail = _strip_en_suffix(match.group(4))
        close_summary = match.group(5)
        body = match.group(7)
        close_details = match.group(8)

        entry_translated = 0
        entry_english = 0

        def _replace_ul(ul_match: re.Match[str]) -> str:
            nonlocal entry_translated, entry_english
            ul_inner = ul_match.group(1)
            new_items: list[str] = []
            for li_m in _LI_RE.finditer(ul_inner):
                li_text, is_it = _translate_changelog_bullet(li_m.group(1))
                if is_it:
                    entry_translated += 1
                    new_items.append(f"<li>{li_text}</li>")
                else:
                    entry_english += 1
                    new_items.append(f'<li lang="en">{li_text}</li>')

            if entry_translated == 0 and entry_english > 0:
                # Whole list is English: mark lang="en" on <ul> instead of each <li>
                plain_items = [
                    re.sub(r'^<li lang="en">', "<li>", item) for item in new_items
                ]
                return '<ul lang="en">\n' + "\n".join(plain_items) + "\n</ul>"
            return "<ul>\n" + "\n".join(new_items) + "\n</ul>"

        new_body = _UL_RE.sub(_replace_ul, body, count=1)
        total_translated += entry_translated
        total_english += entry_english

        if entry_english == 0:
            new_detail = detail
        elif entry_translated == 0:
            new_detail = f"{detail} · in inglese"
        else:
            new_detail = f"{detail} · parzialmente in inglese"

        return (
            f"{open_summary_prefix}{title}{mid_summary}{new_detail}{close_summary}"
            f'<div class="prose">{new_body}{close_details}'
        )

    head_part = _DETAILS_RE.sub(_replace_details, head_part)

    if total_english == 0 and total_translated > 0:
        intro_html = (
            '<div class="prose"><p>Sintesi in italiano delle ultime sei versioni e dei '
            "lavori in sviluppo estratti da <code>CHANGELOG.md</code>. "
            "Le note integrali su GitHub sono in inglese.</p></div>"
        )
    elif total_english > 0 and total_translated > 0:
        intro_html = (
            '<div class="prose"><p>Sintesi delle ultime sei versioni e dei lavori in '
            "sviluppo estratti da <code>CHANGELOG.md</code>. Le voci non ancora tradotte "
            "restano in inglese e sono indicate come tali.</p></div>"
        )
    else:
        intro_html = (
            '<div class="prose"><p>Sintesi delle ultime sei versioni e dei lavori in '
            "sviluppo estratti da <code>CHANGELOG.md</code> (in inglese).</p></div>"
        )

    head_part = _INTRO_PROSE_RE.sub(lambda _: intro_html, head_part, count=1)

    target.write_text(head_part + tail_part, encoding="utf-8")
    return {
        "translated_bullets": total_translated,
        "english_bullets": total_english,
    }


def apply(src: Path, dst: Path) -> dict[str, Any]:
    """Apply Italian post-processing to an essential site output directory."""
    src_r = Path(src).resolve()
    dst_r = Path(dst).resolve()

    if not src_r.is_dir():
        raise ValueError(f"Source directory does not exist: {src_r}")
    if not dst_r.is_dir():
        raise ValueError(f"Output directory does not exist: {dst_r}")

    privacy_updated = translate_privacy_it(src_r, dst_r)
    changelog_stats = translate_changelog_it(dst_r)

    import italian_tools, italian_catalog  # noqa: E401, E402

    italian_tools.apply(src_r, dst_r)
    italian_catalog.apply(src_r, dst_r)

    return {
        "privacy_updated": privacy_updated,
        "changelog": changelog_stats,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Apply Italian localization post-processing to an essential PeriHub site."
    )
    parser.add_argument("src", type=Path, help="Original built site directory (read-only)")
    parser.add_argument("dst", type=Path, help="Essential site output directory (modified in place)")
    args = parser.parse_args(argv)
    apply(args.src, args.dst)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
