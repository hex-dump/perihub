"""Italian translation data and HTML templates for the 4 PeriHub browser tester pages."""

from __future__ import annotations

TOOL_GROUPS: tuple[dict[str, str], ...] = (
    {
        "stem": "keyboard-tester",
        "en": "keyboard-tester.html",
        "it": "it/keyboard-tester.html",
        "de": "de/tastatur-test.html",
        "pl": "pl/test-klawiatury.html",
        "script_id": "tool-strings",
        "it_name": "Test tastiera",
        "it_title": "Test tastiera: tasti, modificatori e ripetizione | PeriHub",
        "it_description": (
            "Verifica tasti premuti, modificatori sinistri e destri, ripetizione ed eventi "
            "keyup localmente nel browser. Distingue il codice fisico del tasto dal carattere."
        ),
    },
    {
        "stem": "mouse-button-tester",
        "en": "mouse-button-tester.html",
        "it": "it/mouse-button-tester.html",
        "de": "de/maustasten-test.html",
        "pl": "pl/test-przyciskow-myszy.html",
        "script_id": "tool-strings",
        "it_name": "Test pulsanti del mouse",
        "it_title": "Test pulsanti del mouse: sinistro, centrale, destro e laterali | PeriHub",
        "it_description": (
            "Verifica separatamente nel browser i pulsanti sinistro, centrale, destro, "
            "Indietro, Avanti e gli eventi della rotella. Nessun dato viene salvato o inviato."
        ),
    },
    {
        "stem": "mouse-polling-rate-tester",
        "en": "mouse-polling-rate-tester.html",
        "it": "it/mouse-polling-rate-tester.html",
        "de": "de/maus-polling-rate-test.html",
        "pl": "pl/test-polling-rate-myszy.html",
        "script_id": "tool-strings",
        "it_name": "Test polling rate del mouse",
        "it_title": "Test polling rate del mouse (stima nel browser) | PeriHub",
        "it_description": (
            "Misura la frequenza degli eventi del mouse nel browser con durata, variabilità "
            "e limiti. Stima solo gli eventi ricevuti dal browser, non il polling rate USB grezzo."
        ),
    },
    {
        "stem": "usb-id-lookup",
        "en": "usb-id-lookup.html",
        "it": "it/usb-id-lookup.html",
        "de": "de/usb-id-suche.html",
        "pl": "pl/wyszukiwarka-id-usb.html",
        "script_id": "usb-strings",
        "it_name": "Ricerca ID USB",
        "it_title": "Ricerca ID USB: verifica supporto mouse e tastiere | PeriHub",
        "it_description": (
            "Incolla un VID:PID, un ID esadecimale a 8 cifre o un ID hardware di Windows per "
            "verificare supporto PeriHub, tipo di connessione e note note. Tutto resta nel browser."
        ),
    },
)

RUNTIME_STRINGS: dict[str, dict[str, str]] = {
    "keyboard-tester": {
        "Left Ctrl": "Ctrl sinistro",
        "Right Ctrl": "Ctrl destro",
        "Left Shift": "Maiusc sinistro",
        "Right Shift": "Maiusc destro",
        "Left Alt": "Alt sinistro",
        "Right Alt": "Alt destro",
        "Left Meta": "Meta sinistro",
        "Right Meta": "Meta destro",
        "Unidentified key": "Tasto non identificato",
        "Unidentified ({0})": "Non identificato ({0})",
        "Keyboard test is stopped. Activate the test area to start.": (
            "Il test tastiera è fermo. Attiva l'area di test per iniziare."
        ),
        "Keyboard test is active. Press Escape or Tab out to stop.": (
            "Test tastiera attivo. Premi Esc o sposta il focus con Tab per fermarlo."
        ),
        "Keyboard test stopped.": "Test tastiera fermato.",
        "Held keys cleared after focus changed.": (
            "Tasti premuti azzerati dopo il cambio di focus."
        ),
        "Keyboard test stopped with Escape.": "Test tastiera fermato con Esc.",
        "(empty)": "(vuoto)",
        "Keyboard counters cleared.": "Contatori della tastiera azzerati.",
        "Standard (0)": "Standard (0)",
        "Left (1)": "Sinistra (1)",
        "Right (2)": "Destra (2)",
        "Numpad (3)": "Tastierino numerico (3)",
        "Stop keyboard test": "Ferma test tastiera",
        "Start keyboard test": "Avvia test tastiera",
        "No keys held right now.": "Nessun tasto premuto al momento.",
        "Inactive": "Inattivo",
        "None": "Nessuno",
        "Space": "Spazio",
        "Yes (repeat)": "Sì (ripetizione)",
        "No (fresh)": "No (nuovo)",
        "Pressed": "Premuto",
        "Released": "Rilasciato",
        "Keyboard test stopped when focus left the test area.": (
            "Test tastiera fermato perché il focus ha lasciato l'area di test."
        ),
        "Window lost focus. Held keys cleared.": (
            "La finestra ha perso il focus. Tasti premuti azzerati."
        ),
        "Tab switched. Held keys cleared.": (
            "Scheda cambiata. Tasti premuti azzerati."
        ),
    },
    "mouse-button-tester": {
        "Left button": "Pulsante sinistro",
        "Middle button": "Pulsante centrale",
        "Right button": "Pulsante destro",
        "Back button": "Pulsante Indietro",
        "Forward button": "Pulsante Avanti",
        "{0} released outside the test area.": (
            "{0} rilasciato fuori dall'area di test."
        ),
        "Held buttons were released after focus changed.": (
            "I pulsanti premuti sono stati rilasciati dopo il cambio di focus."
        ),
        "{0} press was cancelled.": "Pressione di {0} annullata.",
        "Pointer input was cancelled.": "Input del puntatore annullato.",
        "Counters and button states cleared.": (
            "Contatori e stati dei pulsanti azzerati."
        ),
        "Pressed": "Premuto",
        "Released": "Rilasciato",
        "Down: {0} / Up: {1}": "Premuto: {0} / Rilasciato: {1}",
        "X: {0} / Y: {1}": "X: {0} / Y: {1}",
        "Pointer input was cancelled. Held buttons were released.": (
            "Input del puntatore annullato. I pulsanti premuti sono stati rilasciati."
        ),
        "Window lost focus. Held buttons were released.": (
            "La finestra ha perso il focus. I pulsanti premuti sono stati rilasciati."
        ),
        "Tab switched. Held buttons were released.": (
            "Scheda cambiata. I pulsanti premuti sono stati rilasciati."
        ),
    },
    "mouse-polling-rate-tester": {
        "Test interrupted before completion.": (
            "Test interrotto prima del completamento."
        ),
        "Repeated identical timestamps were observed. Limited browser clock resolution can reduce accuracy.": (
            "Sono stati rilevati timestamp identici ripetuti. Una risoluzione limitata del timer del browser può ridurre la precisione."
        ),
        "Detected 1 pause longer than {0} ms; paused gaps were excluded from the active rate.": (
            "Rilevata 1 pausa più lunga di {0} ms; le pause sono state escluse dalla frequenza attiva."
        ),
        "Detected {0} pauses longer than {1} ms; paused gaps were excluded from the active rate.": (
            "Rilevate {0} pause più lunghe di {1} ms; le pause sono state escluse dalla frequenza attiva."
        ),
        "Percentile spread uses the most recent {0} intervals while total event count and active duration stay exact.": (
            "L'intervallo dei percentili usa gli ultimi {0} intervalli, mentre conteggio totale ed estensione attiva restano esatti."
        ),
        "Coalesced events were not provided for this run. Browser or display batching may report a lower rate than the device sends.": (
            "In questa prova non sono stati forniti eventi coalesced. Il raggruppamento del browser o del display può mostrare una frequenza inferiore a quella inviata dal dispositivo."
        ),
        "Skipped 1 invalid or non-monotonic timestamp.": (
            "Saltato 1 timestamp non valido o non monotono."
        ),
        "Skipped {0} invalid or non-monotonic timestamps.": (
            "Saltati {0} timestamp non validi o non monotoni."
        ),
        "Ready": "Pronto",
        "Measuring...": "Misurazione in corso...",
        "Complete": "Completato",
        "Stopped early": "Fermato in anticipo",
        "Interrupted": "Interrotto",
        "Not enough movement": "Movimento insufficiente",
        "N/A": "N/D",
        "{0} to {1} Hz": "da {0} a {1} Hz",
        "{0} (coalesced active)": "{0} (coalesced attivo)",
        "Not enough continuous mouse movement was recorded. Press Retry and move the mouse steadily inside the pad.": (
            "Non è stato registrato abbastanza movimento continuo del mouse. Premi Riprova e muovi il mouse in modo costante nell'area."
        ),
        "Pointer input was cancelled during the run.": (
            "L'input del puntatore è stato annullato durante la prova."
        ),
        "Pointer left the test pad before the run finished.": (
            "Il puntatore è uscito dall'area di test prima della fine della prova."
        ),
        "Window lost focus before the run finished.": (
            "La finestra ha perso il focus prima della fine della prova."
        ),
        "Tab became hidden before the run finished.": (
            "La scheda è stata nascosta prima della fine della prova."
        ),
    },
    "usb-id-lookup": {
        "Interface {0}, opened by default": "Interfaccia {0}, aperta di default",
        "Interface {0}, not opened by default": "Interfaccia {0}, non aperta di default",
        "Receiver HID++ interface, opened by default": (
            "Interfaccia HID++ del ricevitore, aperta di default"
        ),
        "Receiver HID++ interface, not opened by default": (
            "Interfaccia HID++ del ricevitore, non aperta di default"
        ),
        "Whole device node, opened by default": (
            "Intero nodo dispositivo, aperto di default"
        ),
        "Whole device node, not opened by default": (
            "Intero nodo dispositivo, non aperto di default"
        ),
        "Not opened by default on Linux": "Non aperto di default su Linux",
        "Enter a hardware ID or model name": "Inserisci un ID hardware o il nome di un modello",
        "Paste a VID:PID pair, a Windows hardware ID, a 4-character product ID, or a device name.": (
            "Incolla una coppia VID:PID, un ID hardware di Windows, un ID prodotto a 4 caratteri o il nome di un dispositivo."
        ),
        "Multiple different hardware IDs found": "Trovati più ID hardware diversi",
        "Found {0} different IDs ({1}). Search one device ID at a time.": (
            "Trovati {0} ID diversi ({1}). Cerca un solo ID dispositivo alla volta."
        ),
        "Hardware ID looks incomplete": "L'ID hardware sembra incompleto",
        "Enter a full 4-character VID and 4-character PID (for example 046d:c08b).": (
            "Inserisci un VID completo di 4 caratteri e un PID di 4 caratteri (ad esempio 046d:c08b)."
        ),
        "Hardware ID format not recognized": "Formato dell'ID hardware non riconosciuto",
        "VID and PID must each be 4 hexadecimal characters (0-9, a-f).": (
            "VID e PID devono essere ciascuno di 4 caratteri esadecimali (0-9, a-f)."
        ),
        "Not found in the current catalog": "Non trovato nel catalogo attuale",
        "Not found does not mean incompatible. The device may be unlisted, connected through a wireless receiver, or use a different hardware revision.": (
            "Non trovato non significa incompatibile. Il dispositivo potrebbe non essere ancora in elenco, essere collegato tramite un ricevitore wireless o usare una revisione hardware diversa."
        ),
        "1 match for {0}": "1 risultato per {0}",
        "{0} matches for {1}": "{0} risultati per {1}",
        "1 match for product ID {0}": "1 risultato per l'ID prodotto {0}",
        "{0} matches for product ID {1}": "{0} risultati per l'ID prodotto {1}",
        "1 match": "1 risultato",
        "{0} matches": "{0} risultati",
        "Search devices by name": "Cerca dispositivi per nome",
        "Request device support": "Richiedi supporto per un dispositivo",
        "Wireless receiver ID": "ID di un ricevitore wireless",
        "This USB ID identifies the wireless receiver dongle, not the paired mouse or keyboard model. Open the receiver page or search by your mouse or keyboard name too.": (
            "Questo ID USB identifica il dongle ricevitore wireless, non il modello di mouse o tastiera abbinato. Apri la scheda del ricevitore o cerca anche il nome del tuo mouse o della tua tastiera."
        ),
        "Shared or colliding ID": "ID condiviso o in conflitto",
        "Matched ID": "ID trovato",
        "Connection": "Connessione",
        "Linux access": "Accesso Linux",
        "Confirmed by": "Confermato da",
        "Maintainer hardware test": "Test hardware dello sviluppatore",
        "Notes": "Note (in inglese)",
        "Matching variants for this model:": "Varianti corrispondenti per questo modello:",
        "Parsed ID: {0}": "ID riconosciuto: {0}",
        "Interface: MI_{0}": "Interfaccia: MI_{0}",
        "Revision: REV_{0}": "Revisione: REV_{0}",
        "Issue #{0}": "Issue #{0}",
        "Catalog data is missing on this page.": (
            "I dati del catalogo mancano in questa pagina."
        ),
        "Catalog data format could not be read.": (
            "Impossibile leggere il formato dei dati del catalogo."
        ),
        "Catalog data could not be parsed.": (
            "Impossibile analizzare i dati del catalogo."
        ),
        "Lookup unavailable": "Ricerca non disponibile",
        "Multiple vendors share this 4-character ID": (
            "Più produttori condividono questo ID a 4 caratteri"
        ),
        "Shared hardware ID": "ID hardware condiviso",
        "LIGHTSPEED receiver": "Ricevitore LIGHTSPEED",
        "USB ID": "ID USB",
        "Bluetooth ID": "ID Bluetooth",
        "LIGHTSPEED wireless ID": "ID wireless LIGHTSPEED",
        "Name match": "Corrispondenza per nome",
        "Mouse": "Mouse",
        "Keyboard": "Tastiera",
        "Receiver": "Ricevitore",
        "Supported": "Supportato",
        "Depends on the memory format": "Dipende dal formato di memoria",
        "Experimental": "Sperimentale",
        "Read-only": "Solo lettura",
        "Recognized": "Riconosciuto",
        "VID must have 4 hex characters (for example VID_046D).": (
            "Il VID deve avere 4 caratteri esadecimali (ad esempio VID_046D)."
        ),
        "VID contains invalid hex characters or is longer than 4 characters.": (
            "Il VID contiene caratteri esadecimali non validi o supera i 4 caratteri."
        ),
        "PID must have 4 hex characters (for example PID_C08B).": (
            "Il PID deve avere 4 caratteri esadecimali (ad esempio PID_C08B)."
        ),
        "PID contains invalid hex characters or is longer than 4 characters.": (
            "Il PID contiene caratteri esadecimali non validi o supera i 4 caratteri."
        ),
        "Hardware ID is missing VID and PID (expected VID_xxxx&PID_yyyy).": (
            "Nell'ID hardware mancano VID e PID (atteso VID_xxxx&PID_yyyy)."
        ),
        "Missing PID. Include both VID and PID (for example 046d:c08b or VID_046D&PID_C08B).": (
            "PID mancante. Inserisci sia VID che PID (ad esempio 046d:c08b oppure VID_046D&PID_C08B)."
        ),
        "Missing VID. Include both VID and PID (for example 046d:c08b or VID_046D&PID_C08B).": (
            "VID mancante. Inserisci sia VID che PID (ad esempio 046d:c08b oppure VID_046D&PID_C08B)."
        ),
        "Unsupported hardware ID prefix. Enter a USB\\ or HID\\ ID, or a VID:PID pair.": (
            "Prefisso ID hardware non supportato. Inserisci un ID USB\\ o HID\\ oppure una coppia VID:PID."
        ),
        "Hardware ID is incomplete. Enter a full VID:PID pair (for example 046d:c08b).": (
            "L'ID hardware è incompleto. Inserisci una coppia VID:PID completa (ad esempio 046d:c08b)."
        ),
        "Expected a single VID:PID pair separated by one colon (for example 046d:c08b).": (
            "Attesa una singola coppia VID:PID separata da due punti (ad esempio 046d:c08b)."
        ),
        "Enter both a 4-character VID and a 4-character PID (for example 046d:c08b).": (
            "Inserisci sia un VID di 4 caratteri che un PID di 4 caratteri (ad esempio 046d:c08b)."
        ),
        "Enter both VID and PID (for example 046d:c08b).": (
            "Inserisci sia VID che PID (ad esempio 046d:c08b)."
        ),
        "Both VID and PID must have exactly 4 hex characters (for example 046d:c08b).": (
            "Sia VID che PID devono avere esattamente 4 caratteri esadecimali (ad esempio 046d:c08b)."
        ),
        "VID and PID must each be exactly 4 hexadecimal characters (0-9, a-f).": (
            "VID e PID devono essere ciascuno esattamente di 4 caratteri esadecimali (0-9, a-f)."
        ),
        "A wireless receiver USB ID identifies the dongle itself, not the mouse or keyboard model paired to it.": (
            "L'ID USB di un ricevitore wireless identifica il dongle stesso, non il modello di mouse o tastiera abbinato."
        ),
        "This 4-character product ID appears under multiple vendors. Enter the full VID:PID pair to tell them apart.": (
            "Questo ID prodotto a 4 caratteri compare sotto più produttori. Inserisci la coppia VID:PID completa per distinguerli."
        ),
        "This hardware ID matches more than one catalog entry.": (
            "Questo ID hardware corrisponde a più voci del catalogo."
        ),
        "This hardware ID is marked as shared in the device catalog.": (
            "Questo ID hardware è contrassegnato come condiviso nel catalogo dispositivi."
        ),
    },
}

HTML_MAIN_TEMPLATES: dict[str, str] = {
    "keyboard-tester": """<main id="main" class="tool-page" tabindex="-1">
    <section class="device-top tool-head">
      <div class="wrap">
        <div class="page-bar">
        <nav class="crumbs" aria-label="Percorso"><ol><li><a href="./index.html">PeriHub</a></li><li><a href="./tools.html">Strumenti</a></li><li><span aria-current="page">Test tastiera</span></li></ol></nav>
        {lang_switch}
        </div>
        <h1>Test tastiera</h1>
        <p class="lead">Verifica quali tasti vengono rilevati insieme e confronta la posizione fisica di ogni tasto con il carattere digitato.</p>
        <p class="small tool-lang-note">L’ultimo tasto resta visibile finché non azzeri i contatori. Non digitare mai una password qui.</p>
      </div>
    </section>

    <section class="section tool-section" id="keyboard-tester" aria-labelledby="keyboard-tester-heading">
      <div class="wrap">
        <h2 id="keyboard-tester-heading" class="visually-hidden">Area interattiva di test tastiera</h2>
        <div class="tool-toolbar">
          <button type="button" class="btn primary" id="keyboard-test-start" aria-pressed="false">Avvia test tastiera</button>
          <button type="button" class="btn tool-reset" id="keyboard-test-reset">Azzera contatori</button>
          <span class="small tool-notice" id="keyboard-test-status" role="status" aria-live="polite">Inattivo. Premi Avvia test tastiera, poi premi i tasti. Premi Esc o sposta il focus per uscire.</span>
        </div>

        <div id="keyboard-test-zone" class="test-pad kb-pad" tabindex="0" data-active="false" aria-label="Area di test tastiera. Attiva con Avvia test tastiera, esci con Esc o Tab.">
          <p class="pad-title">Area di test tastiera</p>
          <p class="small">Usa Esc per terminare. Azzera contatori cancella l’ultimo tasto.</p>
          <div class="kb-held" id="keyboard-held-keys" aria-label="Tasti attualmente premuti">
            <span class="tester-empty">Inattivo</span>
          </div>
        </div>

        <noscript>
          <div class="note warn">
            <p><b>JavaScript è disattivato.</b> L’ispezione interattiva dei tasti richiede JavaScript. Puoi comunque consultare le tastiere supportate o scaricare PeriHub qui sotto.</p>
          </div>
        </noscript>

        <dl class="metric-row" id="kb-metrics">
          <div><dt>Combinazione attiva</dt><dd id="keyboard-combo">Nessuno</dd></div>
          <div><dt>Ultimo codice fisico</dt><dd id="keyboard-last-code">Nessuno</dd></div>
          <div><dt>Ultimo carattere / tasto</dt><dd id="keyboard-last-key">Nessuno</dd></div>
          <div><dt>Posizione tasto</dt><dd id="keyboard-last-location">Nessuno</dd></div>
          <div><dt>Evento di ripetizione</dt><dd id="keyboard-last-repeat">Nessuno</dd></div>
          <div><dt>Nuove pressioni</dt><dd id="keyboard-fresh-count">0</dd></div>
          <div><dt>Ripetizioni</dt><dd id="keyboard-repeat-count">0</dd></div>
          <div><dt>Rilasci (keyup)</dt><dd id="keyboard-release-count">0</dd></div>
          <div><dt>Tasti non mappati</dt><dd id="keyboard-unidentified-count">0</dd></div>
        </dl>

        <div class="mod-grid" id="keyboard-modifiers" aria-label="Stato dei tasti modificatori">
          <div class="mod-tile" data-code="ShiftLeft" data-pressed="false"><span>Maiusc sinistro</span><span class="state-badge" data-role="state">Rilasciato</span></div>
          <div class="mod-tile" data-code="ShiftRight" data-pressed="false"><span>Maiusc destro</span><span class="state-badge" data-role="state">Rilasciato</span></div>
          <div class="mod-tile" data-code="ControlLeft" data-pressed="false"><span>Ctrl sinistro</span><span class="state-badge" data-role="state">Rilasciato</span></div>
          <div class="mod-tile" data-code="ControlRight" data-pressed="false"><span>Ctrl destro</span><span class="state-badge" data-role="state">Rilasciato</span></div>
          <div class="mod-tile" data-code="AltLeft" data-pressed="false"><span>Alt sinistro</span><span class="state-badge" data-role="state">Rilasciato</span></div>
          <div class="mod-tile" data-code="AltRight" data-pressed="false"><span>Alt destro / AltGr</span><span class="state-badge" data-role="state">Rilasciato</span></div>
          <div class="mod-tile" data-code="MetaLeft" data-pressed="false"><span>Meta sinistro</span><span class="state-badge" data-role="state">Rilasciato</span></div>
          <div class="mod-tile" data-code="MetaRight" data-pressed="false"><span>Meta destro</span><span class="state-badge" data-role="state">Rilasciato</span></div>
        </div>
      </div>
    </section>

    <section class="section" id="limits">
      <div class="wrap tool-info-grid">
        <div>
          <h2>Layout fisico e limiti del browser</h2>
          <ul class="limit-list">
            <li>Questa pagina non rileva il layout fisico della tua tastiera (ANSI, ISO, JIS o ABNT2).</li>
            <li><b>Codice fisico</b> (come <code>KeyQ</code> o <code>BracketLeft</code>) riflette la posizione del tasto segnalata dal browser. <b>Carattere / tasto</b> riflette il layout attivo nel sistema operativo.</li>
            <li><b>Fn</b> e i tasti livello del produttore (come il tasto SteelSeries) sono gestiti nel firmware della tastiera e raramente inviano eventi al browser.</li>
            <li>Le scorciatoie di sistema e del browser (come Alt+Tab, Ctrl+W o Ctrl+L) continuano a funzionare e non vengono bloccate. Uscendo dalla scheda o dalla finestra i tasti premuti si azzerano automaticamente.</li>
            <li>Questo strumento intenzionalmente non salva né mostra una cronologia di digitazione.</li>
          </ul>
          <h3>Il tasto risponde ma scrive il carattere sbagliato</h3>
          <p>Premi il tasto una volta, rilascialo e prova un tasto adiacente. Se entrambi rispondono, controlla il layout selezionato in Windows. Lo stesso tasto fisico può scrivere Y con layout US e Z con layout tedesco.</p>
          <p>Se fallisce solo una combinazione, prova ogni tasto separatamente. Sulla <a href="devices.html#model-steelseries-apex-3-tkl">Apex 3 TKL</a>, controlla entrambi i livelli. La tastiera può mantenere una rimappatura anche dopo aver chiuso PeriHub.</p>
        </div>
        <div>
          <h2>Link correlati</h2>
          <ul class="tool-link-list">
            <li><a href="devices.html#model-steelseries-apex-3-tkl">Rimappatura tasti SteelSeries Apex 3 TKL</a></li>
            <li><a href="./usb-id-lookup.html">Ricerca ID USB</a></li>
            <li><a href="devices.html">Sfoglia le tastiere supportate</a></li>
          </ul>
          <div class="tool-back-links">
            <a href="./tools.html">Tutti gli strumenti nel browser</a> · <a href="download.html">Scarica PeriHub</a>
          </div>
        </div>
      </div>
    </section>
  </main>""",
    "mouse-button-tester": """<main id="main" class="tool-page" tabindex="-1">
    <section class="device-top tool-head">
      <div class="wrap">
        <div class="page-bar">
        <nav class="crumbs" aria-label="Percorso"><ol><li><a href="./index.html">PeriHub</a></li><li><a href="./tools.html">Strumenti</a></li><li><span aria-current="page">Test pulsanti del mouse</span></li></ol></nav>
        {lang_switch}
        </div>
        <h1>Test pulsanti del mouse</h1>
        <p class="lead">Fai clic nell’area di test per verificare ogni pulsante. Scorri per testare la rotella.</p>
        <p class="small tool-lang-note">I tuoi clic restano in questa scheda. Il browser può intercettare alcuni pulsanti laterali.</p>
      </div>
    </section>

    <section class="section tool-section" id="mouse-tester" aria-labelledby="mouse-tester-heading">
      <div class="wrap">
        <h2 id="mouse-tester-heading" class="visually-hidden">Area interattiva di test pulsanti del mouse</h2>
        <div class="tool-toolbar">
          <button type="button" class="btn tool-reset" id="mouse-test-reset">Azzera contatori</button>
          <span class="small tool-notice" id="mouse-test-status" role="status" aria-live="polite">Fai clic o scorri nell’area di test qui sotto.</span>
        </div>

        <div id="mouse-test-pad" class="test-pad mouse-pad" tabindex="0" aria-label="Area di test per pulsanti e rotella del mouse">
          <p class="pad-title">Fai clic o scorri in questa area</p>
          <p class="small">Fai clic con il tasto destro qui per testare il pulsante senza aprire il menu contestuale.</p>
        </div>

        <noscript>
          <div class="note warn">
            <p><b>JavaScript è disattivato.</b> Il rilevamento interattivo di pulsanti e rotella richiede JavaScript. Consulta i <a href="devices.html">mouse compatibili</a> o <a href="download.html">scarica PeriHub</a>.</p>
          </div>
        </noscript>

        <div class="button-grid" id="mouse-buttons">
          <div class="tester-button-card btn-tile" data-mouse-button="0" data-pressed="false">
            <div class="btn-tile-head"><strong class="tester-button-name">Sinistro</strong><span class="state-badge tester-button-state">Rilasciato</span></div>
            <div class="btn-tile-counts tester-button-counts">Premuto: 0 / Rilasciato: 0</div>
          </div>
          <div class="tester-button-card btn-tile" data-mouse-button="1" data-pressed="false">
            <div class="btn-tile-head"><strong class="tester-button-name">Centrale</strong><span class="state-badge tester-button-state">Rilasciato</span></div>
            <div class="btn-tile-counts tester-button-counts">Premuto: 0 / Rilasciato: 0</div>
          </div>
          <div class="tester-button-card btn-tile" data-mouse-button="2" data-pressed="false">
            <div class="btn-tile-head"><strong class="tester-button-name">Destro</strong><span class="state-badge tester-button-state">Rilasciato</span></div>
            <div class="btn-tile-counts tester-button-counts">Premuto: 0 / Rilasciato: 0</div>
          </div>
          <div class="tester-button-card btn-tile" data-mouse-button="3" data-pressed="false">
            <div class="btn-tile-head"><strong class="tester-button-name">Indietro (4)</strong><span class="state-badge tester-button-state">Rilasciato</span></div>
            <div class="btn-tile-counts tester-button-counts">Premuto: 0 / Rilasciato: 0</div>
          </div>
          <div class="tester-button-card btn-tile" data-mouse-button="4" data-pressed="false">
            <div class="btn-tile-head"><strong class="tester-button-name">Avanti (5)</strong><span class="state-badge tester-button-state">Rilasciato</span></div>
            <div class="btn-tile-counts tester-button-counts">Premuto: 0 / Rilasciato: 0</div>
          </div>
        </div>

        <dl class="metric-row" id="mouse-wheel-readout">
          <div><dt>Rotella su</dt><dd id="mouse-wheel-up">0</dd></div>
          <div><dt>Rotella giù</dt><dd id="mouse-wheel-down">0</dd></div>
          <div><dt>Rotella sinistra</dt><dd id="mouse-wheel-left">0</dd></div>
          <div><dt>Rotella destra</dt><dd id="mouse-wheel-right">0</dd></div>
          <div><dt>Eventi rotella</dt><dd id="mouse-wheel-events">0</dd></div>
          <div><dt>Ultimo delta rotella</dt><dd id="mouse-wheel-delta">X: 0 / Y: 0</dd></div>
          <div><dt>Annullati / azzerati</dt><dd id="mouse-cancelled-count">0</dd></div>
        </dl>
      </div>
    </section>

    <section class="section" id="limits">
      <div class="wrap tool-info-grid">
        <div>
          <h2>Limiti del browser e del sistema</h2>
          <ul class="limit-list">
            <li>Gli eventi di scorrimento della rotella sono contati separatamente dal clic del pulsante centrale.</li>
            <li>Alcuni browser o gestori di finestre intercettano i pulsanti Indietro e Avanti prima che arrivino alla pagina, quindi un clic mancante qui non dimostra uno switch guasto.</li>
            <li>I pulsanti extra oltre il pulsante 5 (come il selettore DPI o G-Shift) sono di solito mappati nell’hardware del mouse o nel software del produttore e potrebbero non raggiungere il browser se non assegnati a un pulsante o tasto standard.</li>
            <li>Rilasciare fuori dall’area, annullare il puntatore o cambiare scheda azzera gli stati premuti così i contatori non restano bloccati.</li>
          </ul>
          <h3>Perché un pulsante laterale funziona solo nei giochi?</h3>
          <p>Inizia con un clic sinistro dentro l’area di test. Premi e rilascia separatamente ogni pulsante laterale. Controlla se compaiono Indietro o Avanti. Alcuni profili inviano una scorciatoia da tastiera invece di un pulsante del mouse.</p>
          <p>Confronta il profilo desktop e quello di gioco prima di rimappare qualcosa. Se un pulsante invia una lettera innocua, provalo nel <a href="./keyboard-tester.html">test tastiera</a>. L’assenza di un evento nel browser da sola non basta a dire se lo switch è rotto.</p>
        </div>
        <div>
          <h2>Link correlati</h2>
          <ul class="tool-link-list">
            <li><a href="devices.html#model-logitech-g502-hero">Pulsanti e G-Shift di Logitech G502 HERO</a></li>
            <li><a href="guides.html#logitech-onboard-memory">Memoria interna Logitech senza G HUB</a></li>
            <li><a href="./usb-id-lookup.html">Ricerca ID USB</a></li>
            <li><a href="./mouse-polling-rate-tester.html">Test polling rate del mouse</a></li>
            <li><a href="devices.html">Sfoglia i mouse supportati</a></li>
          </ul>
          <div class="tool-back-links">
            <a href="./tools.html">Tutti gli strumenti nel browser</a> · <a href="download.html">Scarica PeriHub</a>
          </div>
        </div>
      </div>
    </section>
  </main>""",
    "mouse-polling-rate-tester": """<main id="main" class="tool-page" tabindex="-1">
    <section class="device-top tool-head">
      <div class="wrap">
        <div class="page-bar">
        <nav class="crumbs" aria-label="Percorso"><ol><li><a href="./index.html">PeriHub</a></li><li><a href="./tools.html">Strumenti</a></li><li><span aria-current="page">Test polling rate del mouse</span></li></ol></nav>
        {lang_switch}
        </div>
        <h1>Test polling rate del mouse</h1>
        <p class="lead">Muovi il mouse in cerchio per tre secondi e scopri quanti eventi al secondo raggiungono il browser.</p>
        <p class="small tool-lang-note">Funziona in questa scheda. Touch e penna sono esclusi.</p>
      </div>
    </section>

    <section class="section tool-section" id="polling-tester" aria-labelledby="polling-heading">
      <div class="wrap">
        <h2 id="polling-heading" class="visually-hidden">Prova della frequenza di eventi del mouse nel browser</h2>

        <div class="note warn">
          <p><b>Limite importante:</b> browser, compositor, arrotondamento dei timer, risparmio energetico e collegamenti wireless influenzano la consegna degli eventi. Considera il numero qui sotto come una stima degli <b>eventi al secondo nel browser</b>, non come il polling rate hardware USB verificato.</p>
        </div>

        <div class="tool-toolbar">
          <label class="tool-select-label" for="polling-duration">Durata prova
            <select id="polling-duration" class="tool-select">
              <option value="3000" selected>3 s</option>
              <option value="5000">5 s</option>
              <option value="10000">10 s</option>
            </select>
          </label>
          <button type="button" class="btn primary" id="polling-start">Avvia prova</button>
          <button type="button" class="btn tool-reset" id="polling-stop" disabled>Ferma</button>
          <button type="button" class="btn tool-reset" id="polling-retry" hidden>Riprova</button>
          <span class="small tool-notice" id="polling-status" role="status" aria-live="polite">Pronto. Scegli una durata e premi Avvia prova.</span>
        </div>

        <div id="polling-pad" class="test-pad polling-pad" tabindex="0" aria-label="Area di movimento continuo del mouse per la prova della frequenza eventi nel browser">
          <p class="pad-title">Premi Avvia prova, poi muovi il mouse in cerchio in modo continuo in questa area</p>
          <p class="small">Mantieni il cursore all’interno fino allo scadere del timer. Viene usato un solo flusso di eventi per prova.</p>
          <progress id="polling-progress" class="polling-progress" max="100" value="0" aria-label="Avanzamento prova"></progress>
        </div>

        <noscript>
          <div class="note warn">
            <p><b>JavaScript è disattivato.</b> La misurazione della frequenza degli eventi richiede JavaScript. Puoi comunque consultare i mouse supportati o scaricare PeriHub qui sotto.</p>
          </div>
        </noscript>

        <dl class="metric-row" id="polling-metrics">
          <div><dt>Frequenza tipica (mediana)</dt><dd id="polling-median">N/D</dd></div>
          <div><dt>Frequenza media</dt><dd id="polling-hz">N/D</dd></div>
          <div><dt>Dispersione (p10 a p90)</dt><dd id="polling-spread">N/D</dd></div>
          <div><dt>Variabilità (CV)</dt><dd id="polling-cv">N/D</dd></div>
          <div><dt>Durata attiva</dt><dd id="polling-active-ms">0 ms</dd></div>
          <div><dt>Campioni utili</dt><dd id="polling-samples">0</dd></div>
          <div><dt>Metodo flusso</dt><dd id="polling-method">Rilevamento</dd></div>
          <div><dt>Timestamp ripetuti (dt=0)</dt><dd id="polling-zero-dt">0</dd></div>
          <div><dt>Pause escluse</dt><dd id="polling-pauses">0</dd></div>
        </dl>

        <ul id="polling-warnings" class="tool-warnings" hidden></ul>

        <p class="polling-interpretation" id="polling-interpretation" hidden>La <b>mediana</b> mostra la frequenza tipica degli eventi. Brevi rallentamenti possono abbassare la <b>media</b>. <a href="#below-1000-hz">Perché il valore è sotto i 1000 Hz?</a></p>
      </div>
    </section>

    <section class="section" id="method">
      <div class="wrap tool-info-grid">
        <div>
          <h2>Metodo e avvertenze</h2>
          <ul class="limit-list">
            <li>Per ogni prova viene selezionato esattamente un flusso tramite rilevamento delle funzionalità: <code>pointerrawupdate</code> se disponibile, altrimenti <code>pointermove</code> con <code>getCoalescedEvents()</code> (contando solo le voci coalesced, mai anche l’evento contenitore), altrimenti <code>pointermove</code> o <code>mousemove</code> semplice.</li>
            <li>Le misure usano timestamp monotoni degli eventi (<code>event.timeStamp</code>), mai il conteggio dei frame di animazione.</li>
            <li>Gli intervalli superiori a 100 ms vengono esclusi come pause. I timestamp identici vengono uniti in raffiche per evitare divisioni per zero.</li>
            <li>I campioni in memoria hanno un limite per il calcolo dei percentili, mentre i contatori restano esatti.</li>
            <li>Questa pagina non classifica né valuta i mouse (ad esempio come "gaming 1000 Hz"). Confronta il risultato con le impostazioni del mouse in PeriHub o nell’app del produttore.</li>
          </ul>
          <h3 id="below-1000-hz">Perché il valore è sotto i 1000 Hz?</h3>
          <p>Controlla la connessione attiva separatamente dal profilo salvato: un <a href="devices.html#model-logitech-g604">Logitech G604</a> via Bluetooth lavorava a circa 133 Hz pur avendo 1000 Hz salvati.</p>
          <p>Abbiamo provato questa pagina con un G502 HERO cablato in Chromium su Linux per tre secondi: ha mostrato una mediana di 1000 Hz e una media di 921 Hz. Nella stessa prova il sistema riceveva 920 eventi al secondo dal mouse. Windows e altri browser non sono ancora stati confrontati in questo modo.</p>
          <p>Ripeti la prova due volte con la stessa connessione e un movimento costante. Confronta tutti e tre i risultati e il numero di campioni. Se variano molto, segnala l’intervallo invece del valore più alto.</p>
        </div>
        <div>
          <h2>Link correlati</h2>
          <ul class="tool-link-list">
            <li><a href="devices.html#model-logitech-g502-hero">Logitech G502 HERO (da 125 a 1000 Hz)</a></li>
            <li><a href="devices.html#model-logitech-g604">Logitech G604 (Bluetooth si ferma a circa 133 Hz)</a></li>
            <li><a href="guides.html#logitech-onboard-memory">Memoria interna Logitech senza G HUB</a></li>
            <li><a href="./usb-id-lookup.html">Ricerca ID USB</a></li>
            <li><a href="devices.html">Sfoglia i mouse supportati</a></li>
          </ul>
          <div class="tool-back-links">
            <a href="./tools.html">Tutti gli strumenti nel browser</a> · <a href="download.html">Scarica PeriHub</a>
          </div>
        </div>
      </div>
    </section>
  </main>""",
    "usb-id-lookup": """<main id="main" class="tool-page" tabindex="-1">
    <section class="device-top tool-head">
      <div class="wrap">
        <div class="page-bar">
        <nav class="crumbs" aria-label="Percorso"><ol><li><a href="./index.html">PeriHub</a></li><li><a href="./tools.html">Strumenti</a></li><li><span aria-current="page">Ricerca ID USB</span></li></ol></nav>
        {lang_switch}
        </div>
        <h1>Ricerca ID USB</h1>
        <p class="lead">Inserisci un ID come <code>046d:c08b</code> per trovare un dispositivo e vedere cosa puoi modificare.</p>
        <p class="small tool-lang-note">La ricerca gira nel tuo browser. Ometti i numeri di serie.</p>
      </div>
    </section>

    <section class="section tool-section" id="usb-id-lookup" data-root="./" aria-labelledby="lookup-heading">
      <div class="wrap">
        <h2 id="lookup-heading" class="visually-hidden">Verifica un ID USB o hardware</h2>
        <form class="tool-form" id="usb-id-form" novalidate>
          <label class="finder-label" for="usb-id-input">ID hardware o VID:PID</label>
          <div class="tool-input-row">
            <input type="search" id="usb-id-input" class="finder-input" placeholder="046d:c08b, VID_046D&amp;PID_C08B o USB\\VID_046D&amp;PID_C08B&amp;MI_01" autocomplete="off" spellcheck="false" aria-describedby="usb-id-hint">
            <button type="submit" class="btn primary tool-submit">Verifica ID</button>
            <button type="button" class="btn tool-reset" id="usb-id-clear">Pulisci</button>
          </div>
          <p class="small tool-hint" id="usb-id-hint">Formati accettati: <code>046d:c08b</code>, <code>046DC08B</code>, <code>VID_046D&amp;PID_C08B</code>, stringhe complete <code>USB\\</code> o <code>HID\\</code> con <code>MI</code>/<code>REV</code>, oppure un ID prodotto di 4 caratteri esadecimali. Viene usata solo la coppia produttore:prodotto.</p>
          <div class="tool-examples" id="usb-id-examples" role="group" aria-label="ID di esempio">
            <span class="small">Prova:</span>
            <button type="button" class="chip-btn" data-usb-example="046d:c08b">046d:c08b (G502 HERO)</button>
            <button type="button" class="chip-btn" data-usb-example="VID_1038&amp;PID_1622">VID_1038&amp;PID_1622 (Apex 3 TKL)</button>
            <button type="button" class="chip-btn" data-usb-example="046d:c539">046d:c539 (ricevitore condiviso)</button>
            <button type="button" class="chip-btn" data-usb-example="046d:b024">046d:b024 (G604 Bluetooth)</button>
          </div>
        </form>

        <noscript>
          <div class="note warn">
            <p><b>JavaScript è disattivato.</b> L’analisi interattiva degli ID richiede JavaScript. Puoi comunque consultare ogni modello e ID USB nel <a href="devices.html">catalogo completo dispositivi</a> o visitare <a href="contribute.html">Contribuisci</a>.</p>
          </div>
        </noscript>

        <div id="usb-id-status" class="tool-status usb-lookup-status" role="status" aria-live="polite"></div>
        <div id="usb-id-results" class="tool-results usb-lookup-results"></div>
      </div>
    </section>

    <section class="section" id="how-to-find">
      <div class="wrap tool-info-grid">
        <div>
          <h2>Dove trovare il tuo ID USB</h2>
          <ul class="steps">
            <li><b>Windows:</b> Apri Gestione dispositivi, seleziona il dispositivo, apri Proprietà, poi Dettagli e scegli <b>ID hardware</b>. Cerca <code>VID_xxxx&amp;PID_xxxx</code>.</li>
            <li><b>Linux:</b> Esegui <code>lsusb</code> in un terminale e copia la coppia di quattro caratteri prima e dopo i due punti, ad esempio <code>046d:c08b</code>.</li>
            <li><b>Ricevitori wireless:</b> L’ID di un ricevitore identifica solo il dongle, non quale mouse o tastiera vi è abbinato.</li>
          </ul>
          <h3>Windows mostra solo “Mouse compatibile HID”</h3>
          <p>Guarda sotto <b>Mouse e altri dispositivi di puntamento</b> o <b>Human Interface Devices</b>. In <code>HID\\VID_046D&amp;PID_C08B&amp;MI_00</code>, i quattro caratteri dopo VID identificano il produttore e i quattro dopo PID il prodotto. Inserisci <b>046d:c08b</b> per trovare il G502 HERO cablato.</p>
          <p>Ometti i numeri di serie e il resto del percorso del dispositivo. Se compaiono più modelli, confronta il nome sul fondo del dispositivo con i risultati. Il Bluetooth può usare un ID diverso.</p>
        </div>
        <div>
          <h2>Link correlati</h2>
          <ul class="tool-link-list">
            <li><a href="devices.html">Cerca nel catalogo completo dispositivi per nome</a></li>
            <li><a href="guides.html#logitech-onboard-memory">Memoria interna Logitech senza G HUB</a></li>
            <li><a href="contribute.html">Aiuta a testare un dispositivo o segnala un problema</a></li>
            <li><a href="https://github.com/hex-dump/perihub/issues/new?template=device_request.yml">Richiedi supporto per un ID non in elenco su GitHub</a></li>
          </ul>
          <p class="small">Un ID assente da questo catalogo non significa che il tuo hardware sia incompatibile. PeriHub elenca solo gli ID già riconosciuti nel codice sorgente attuale.</p>
          <div class="tool-back-links">
            <a href="./tools.html">Tutti gli strumenti nel browser</a> · <a href="download.html">Scarica PeriHub</a>
          </div>
        </div>
      </div>
    </section>
  </main>""",
}
