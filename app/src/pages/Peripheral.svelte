<script lang="ts">
  // A mouse or keyboard of another brand, supported from published documentation of its protocol and
  // never tried with PeriHub: what was read from it, and experimental changes. Apply sends a change
  // without saving it to the device's memory, always under a warning; Save to memory asks for the
  // No warranty box the first time. Every change is undone unless kept.
  import { onDestroy } from "svelte";
  import { api, errorText, needsReadback, type LedKey, type LedMap, type PeripheralInfo, type PeripheralSettings } from "../lib/api";
  import { acceptNoWarranty, noWarrantyAccepted } from "../lib/noWarranty";
  import { peripheralTest } from "../lib/testReport";
  import DeviceHead from "../components/DeviceHead.svelte";
  import DeviceStage from "../components/DeviceStage.svelte";
  import { brandLights } from "../lib/mouseLights";
  import ExperimentalNotice from "../components/ExperimentalNotice.svelte";
  import Section from "../components/Section.svelte";
  import NoteChip from "../components/NoteChip.svelte";
  import ActionBar from "../components/ActionBar.svelte";
  import DeviceTestReport from "../components/DeviceTestReport.svelte";
  import KeepChangesDialog from "../components/KeepChangesDialog.svelte";
  import PeripheralSaveDialog from "../components/PeripheralSaveDialog.svelte";
  import BlindSettings from "../components/BlindSettings.svelte";
  import KeyboardDeck from "../components/KeyboardDeck.svelte";
  import PerKeyColors from "../components/PerKeyColors.svelte";
  import LedMapPicker from "../components/LedMapPicker.svelte";
  import LedMapEditor from "../components/LedMapEditor.svelte";
  import { advance, assignKey, flatKeys, ledKeyAction, ledKeyUsage, onlyLed, withKeys } from "../lib/ledMap";
  import { isOff, ledByUsage, peripheralSize, usageOfAction, usagesOf } from "../lib/keyboardColors";
  import { FN_KEY, fnTakesWin } from "../lib/keyboardGeometry";
  import { keyActionLabel, type KeyCap } from "../lib/keys";
  import KeyRemap from "../components/KeyRemap.svelte";
  import { readOnly } from "../lib/readOnly.svelte";
  import { MAX_PROFILE_NAME_LENGTH, profileName, setProfileName } from "../lib/profileNames.svelte";
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    info: PeripheralInfo | null;
    error: string | null;
    /** PeriHub runs as a Flatpak and cannot see whether another Corsair program runs. */
    sandboxed?: boolean;
  }

  let { info: initial, error: connectError, sandboxed = false }: Props = $props();

  /** The device's buttons change its DPI level and profile. */
  const LIVE_MS = 5000;

  let live = $state<PeripheralInfo | null>(null);
  const info = $derived(live?.key === initial?.key ? live : initial);
  const name = $derived(info ? `${info.brand} ${info.model}` : "");
  let renamingProfile = $state<number | null>(null);
  let renameDraft = $state("");

  const focusInput = (node: HTMLInputElement) => {
    node.focus();
    node.select();
  };

  function startRename(profileNumber: number) {
    if (!info) return;
    renamingProfile = profileNumber;
    renameDraft = profileName(info.key, profileNumber);
  }

  function commitRename(profileNumber: number) {
    if (!info || renamingProfile !== profileNumber) return;
    setProfileName(info.key, profileNumber, renameDraft);
    renamingProfile = null;
  }

  function cancelRename() {
    renamingProfile = null;
  }

  /** The settings being edited; null until something is changed. */
  let draft = $state<PeripheralSettings | null>(null);
  /** The profile the draft was made on: the core refuses the change if the device switched since. */
  let draftProfile: number | null = null;
  const shown = $derived(draft ?? info?.settings ?? null);
  const changed = $derived(!!draft && !!info && JSON.stringify(draft) !== JSON.stringify(info.settings));

  // Another device, or the same one opened again: what was read and edited before is old.
  const opened = $derived(initial ? `${initial.key}-${initial.editable}` : "gone");
  $effect(() => {
    void opened;
    awaitingRead = false;
    readEpoch++;
    live = null;
    draft = null;
    confirmKeep = false;
    session = null;
    identifying = false;
  });

  let readEpoch = 0;
  let awaitingRead = $state(false);
  const timer = setInterval(() => {
    if (!initial || (draft && !awaitingRead) || busy || confirmKeep || info?.on_trial || document.hidden) return;
    const epoch = readEpoch;
    api.peripheralInfo(initial.key).then((i) => {
      if (epoch === readEpoch && !busy && i.key === initial?.key) {
        live = i;
        awaitingRead = false;
      }
    }).catch(() => {});
  }, LIVE_MS);
  onDestroy(() => clearInterval(timer));

  let confirmKeep = $state(false);
  let asking = $state(false);
  let busy = $state<string | null>(null);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);

  function edit(change: (s: PeripheralSettings) => void) {
    if (!info || awaitingRead) return;
    if (!draft) draftProfile = info.active_profile;
    const next: PeripheralSettings = structuredClone($state.snapshot(draft ?? info.settings));
    change(next);
    draft = next;
    message = null;
  }

  async function run(label: string, task: () => Promise<void>) {
    const epoch = ++readEpoch;
    busy = label;
    error = message = null;
    try {
      await task();
    } catch (e) {
      error = errorText(e);
      draft = null;
      if (needsReadback(e) && info) {
        awaitingRead = true;
        try {
          const fresh = await api.peripheralInfo(info.key);
          if (epoch !== readEpoch) return;
          live = fresh;
          awaitingRead = false;
        } catch (readError) {
          error += " " + errorText(readError);
        }
      }
    } finally {
      busy = null;
    }
  }

  function send(save: boolean) {
    if (!info || !shown || awaitingRead) return;
    const key = info.key;
    const settings = $state.snapshot(shown) as PeripheralSettings;
    return run(save ? t("devices.peripheral.saving") : t("devices.peripheral.sending"), async () => {
      live = await api.peripheralChange(key, settings, save, draft ? draftProfile : (info?.active_profile ?? null));
      draft = null;
      confirmKeep = true;
    });
  }

  /** On devices where every change stays, the change itself is the save. */
  const saveFlag = () => !info?.changes_stay;

  function saveToMemory() {
    if (!info) return;
    if (noWarrantyAccepted(`save:${info.key}`)) send(saveFlag());
    else asking = true;
  }

  async function keep() {
    confirmKeep = false;
    identifying = false;
    if (!info) return;
    const key = info.key;
    const snapshot = info;
    try {
      if (await api.peripheralKeepChanges(key)) {
        if (snapshot.on_trial) live = { ...snapshot, on_trial: false };
        message = t("devices.peripheral.kept");
        return;
      }
      await run(t("devices.peripheral.puttingBack"), async () => {
        live = await api.peripheralInfo(key);
        draft = null;
      });
      error = [t("dialogs.keep.late"), error].filter(Boolean).join(" ");
    } catch (e) {
      error = t("devices.peripheral.keepFailed", { error: errorText(e) });
    }
  }

  function undo() {
    confirmKeep = false;
    identifying = false;
    if (!info) return;
    const key = info.key;
    const takesOver = !!info.takes_over;
    return run(
      takesOver
        ? t("devices.corsair.giving", { noun: t("devices.corsair.nounKeyboard") })
        : t("devices.peripheral.puttingBack"),
      async () => {
        live = await api.peripheralUndo(key);
        message = t(takesOver ? "devices.peripheral.givenBack" : "devices.peripheral.undone");
      },
    );
  }

  function optionLabel(id: string, value: number | undefined): string {
    const choice = info?.limits.options.find((c) => c.id === id);
    return choice?.values.find(([v]) => v === value)?.[1] ?? (value === undefined ? t("devices.common.notRead") : `${value}`);
  }

  function modeName(led: number, mode: number): string {
    return info?.limits.leds[led]?.modes.find(([m]) => m === mode)?.[1] ?? t("devices.peripheral.otherMode", { mode });
  }

  /** What the device reports, in the heading: the same figures the pages of supported devices show there. */
  const metrics = $derived.by(() => {
    if (!info) return [];
    const m: { label: string; value: string; tone?: "accent" | "warn" }[] = [];
    if (info.firmware) m.push({ label: t("devices.common.firmware"), value: info.firmware });
    if (info.battery) {
      m.push({
        label: t("devices.common.battery"),
        value: t(info.battery.charging ? "devices.peripheral.batteryCharging" : "devices.peripheral.batteryLevel", { level: info.battery.level }),
        tone: info.battery.level <= 15 && !info.battery.charging ? "warn" : undefined,
      });
    }
    if (shown?.polling_hz) m.push({ label: t("devices.common.polling"), value: t("devices.common.hz", { hz: shown.polling_hz }) });
    return m;
  });
  /** The LED map editor: the map being edited and the LED picked in it; null when it is closed. */
  let session = $state<{ map: LedMap; led: number } | null>(null);
  /** The last change lit one LED alone, to find its key: the dialog says what to look at. */
  let identifying = $state(false);
  /** Keyboards: which LED lights each drawn key, where the keyboard's LED map names it (the map being edited, while
   * the editor is open). */
  const ledMap = $derived(
    ledByUsage(session ? flatKeys(session.map).map(ledKeyAction) : info?.limits.key_colors?.keys),
  );
  const mapInfo = $derived(info?.limits.key_colors?.map);
  /** One LED can be lit alone: the colours per key are changed from this page, and the mode that shows them is known. */
  const canLight = $derived(
    !!info?.editable && !!info.limits.key_colors && info.limits.key_colors.show_mode !== undefined && (shown?.key_colors?.length ?? 0) > 0 && !confirmKeep && !readOnly.on,
  );

  async function startEdit() {
    if (!mapInfo || !info) return;
    try {
      const map = await api.ledMapGet(mapInfo.id);
      session = { map: { ...map, controllers: [info.key], verified: false }, led: 0 };
    } catch (e) {
      error = errorText(e);
    }
  }

  /** The key clicked on the drawing goes under the LED picked in the editor. */
  function assignCap(cap: KeyCap) {
    if (!session) return;
    const key: LedKey = cap.usage === FN_KEY ? "fn" : cap.usage;
    const next = assignKey(flatKeys(session.map), session.led, key);
    session = { map: withKeys(session.map, next), led: advance(next, session.led, key) };
  }

  /** Lights one LED, the others off: the same colours-per-key change as any other, behind the same warning and undo. */
  function identifyLed(led: number) {
    const limits = info?.limits.key_colors;
    if (!limits || limits.show_mode === undefined) return;
    edit((s) => {
      s.key_colors = onlyLed(s.key_colors?.length ?? 0, led);
      s.leds[0].mode = limits.show_mode!;
    });
    identifying = true;
    saveToMemory();
  }

  async function reread() {
    if (!info) return;
    try {
      live = await api.peripheralInfo(info.key);
    } catch (e) {
      error = errorText(e);
    }
  }

  async function mapSaved() {
    session = null;
    await reread();
  }
  const keyColors = $derived(shown?.key_colors ?? []);
  /** One colour shown on every key while PeriHub drives a single-colour takeover keyboard (K70 RGB MK.2). */
  const takenColour = $derived.by(() => {
    if (!info?.taken_over || keyColors.length) return null;
    const colours = info.blind.filter((b) => b.kind.type === "color");
    if (colours.length !== 1 || colours[0].last?.type !== "color") return null;
    return colours[0].last.value;
  });
  /** Colours per key can be changed from the drawing. */
  const paintable = $derived(!!info?.editable && !!info.limits.key_colors && keyColors.length > 0);
  let drawnCaps = $state<KeyCap[]>([]);
  /** The map names an Fn key and no right Win key: Fn goes where the drawing has the right Win key. */
  const fnForWin = $derived(
    fnTakesWin(session ? flatKeys(session.map).flatMap((k) => ledKeyUsage(k) ?? []) : usagesOf(info?.limits.key_colors?.keys)),
  );
  let pickedKey = $state<number | null>(null);
  let fillColor = $state("#ffffff");
  const pickedLed = $derived(pickedKey === null ? undefined : ledMap.get(pickedKey));
  /** What the user chose for the all-LEDs grid; null until they do, then the computed default applies. */
  let allLedsOpen = $state<boolean | null>(null);
  /** LEDs the drawing does not show: no source names their key, or the key is not on this layout. */
  const offDrawing = $derived.by(() => {
    const drawn = new Set(drawnCaps.map((c) => c.usage));
    return keyColors.filter((_, i) => {
      const usage = usageOfAction(info?.limits.key_colors?.keys[i]);
      return usage === null || !drawn.has(usage);
    }).length;
  });
  const perKeyMode = $derived(info?.limits.leds.flatMap((l) => l.modes).find(([, name]) => name === "Colours per key")?.[1]);
  function keyLed(cap: KeyCap): string | null {
    const index = ledMap.get(cap.usage);
    return index === undefined ? null : (keyColors[index] ?? null);
  }
  function keyNote(cap: KeyCap): string {
    const color = keyLed(cap);
    if (!color) return t("devices.kb.noLed");
    return isOff(color) ? t("devices.kb.ledOff") : t("devices.kb.colour", { color });
  }

  const hasRight = $derived(!!info && (info.buttons.length > 0 || (!!shown?.keys?.length && !!info.limits.keys)));
</script>

<DeviceHead
  title={info ? name : t("devices.peripheral.device")}
  sub={info ? t("devices.peripheral.sub", { kind: info.kind === "keyboard" ? t("devices.common.keyboard") : t("devices.common.mouse"), source: info.source }) : undefined}
  status={info
    ? info.tested
      ? { kind: "ok", label: t("devices.peripheral.statusTested") }
      : { kind: info.editable ? "experimental" : "readonly", label: info.editable ? t("devices.peripheral.statusExperimental") : t("devices.peripheral.statusReadOnly") }
    : null}
  {metrics}
/>

{#if connectError && !info}<div class="notice error" role="alert">{connectError}</div>{/if}

{#if info}
  {#if info.problem}
    <div class="notice error" role="alert">
      <b>{t("devices.peripheral.problemLead", { name })}</b> {info.problem}. {t("devices.peripheral.problemTail")}
    </div>
  {/if}
  <ExperimentalNotice
    lead={info.tested ? t("devices.peripheral.leadTested") : info.editable ? t("devices.peripheral.leadExperimental") : t("devices.peripheral.leadReadOnly")}
    summary={info.tested
      ? t("devices.peripheral.summaryTested")
      : info.editable
        ? t("devices.peripheral.summaryEditable")
        : t("devices.peripheral.summaryReadOnly")}
  >
    {#snippet actions()}
      <DeviceTestReport compact fields={(version, system) => peripheralTest(info!, version, system)} />
    {/snippet}
    {#if info.tested}
      <b>{t("devices.peripheral.testedLead", { name })}</b> {t("devices.peripheral.testedBody", { source: info.source })}
    {:else}
      <b>{t("devices.peripheral.untestedLead", { name })}</b> {info.editable ? t("devices.peripheral.untestedBodyEditable", { source: info.source }) : t("devices.peripheral.untestedBody", { source: info.source })}
    {/if}
  </ExperimentalNotice>
  {#if info.pending_undo}
    <p class="small pending"><b>{t("devices.peripheral.pendingLead")}</b> {t("devices.peripheral.pendingTail")}</p>
  {/if}

  {#if confirmKeep || info.on_trial}
    <KeepChangesDialog model={info.model}
      undoText={info.takes_over
        ? t("devices.corsair.undoText", { noun: t("devices.corsair.nounKeyboard") })
        : t("devices.peripheral.undoText")}
      checkText={identifying
        ? t("ledMap.checkIdentify")
        : info.takes_over
          ? t("devices.peripheral.checkTakeover")
          : info.kind === "keyboard"
            ? info.limits.keys ? t("devices.peripheral.checkKeys") : t("devices.peripheral.checkLighting")
            : t("devices.peripheral.checkMouse")}
      onkeep={keep} onundo={undo} />
  {/if}
  {#if asking}
    <PeripheralSaveDialog device={name} source={info.source} onclose={() => (asking = false)}
      onconfirm={() => {
        asking = false;
        acceptNoWarranty(`save:${info!.key}`);
        send(saveFlag());
      }} />
  {/if}
  {#if busy}<div class="notice info">{busy}</div>{/if}
  {#if error}<div class="notice error" role="alert">{error}</div>{/if}
  {#if message}<div class="notice ok">{message}</div>{/if}

  {#if info.kind === "keyboard"}
    <KeyboardDeck
      name={name}
      deviceKey={info.key}
      device={info.layout}
      detected={peripheralSize(info)}
      {fnForWin}
      bind:caps={drawnCaps}
      led={keyColors.length ? keyLed : takenColour ? () => takenColour : undefined}
      note={session
        ? t("ledMap.editor.drawingNote")
        : paintable
          ? t("devices.kb.coloursEdit")
          : keyColors.length && ledMap.size
            ? t("devices.kb.coloursRead")
            : takenColour
              ? t("devices.kb.coloursSent")
              : t("devices.kb.coloursUnknown")}
      selected={session ? ledKeyUsage(flatKeys(session.map)[session.led]) : paintable ? pickedKey : null}
      selectable={(cap) => !!session || ledMap.has(cap.usage)}
      describe={keyNote}
      disabled={!!busy}
      onselect={session ? assignCap : paintable ? (cap) => (pickedKey = cap.usage) : undefined}
    >
      {#if mapInfo}
        <LedMapPicker deviceKey={info.key} current={mapInfo} disabled={!!busy} editing={!!session} onchange={reread} onedit={startEdit} />
        {#if session}
          <LedMapEditor deviceKey={info.key} deviceName={name} bind:map={session.map} bind:led={session.led} {canLight}
            disabled={!!busy} onlight={identifyLed} onsaved={mapSaved} oncancel={() => (session = null)} />
        {/if}
      {/if}
      {#if keyColors.length}
        <p class="small muted">{perKeyMode ? t("devices.perKey.introMode", { mode: perKeyMode }) : t("devices.perKey.intro")}{info.limits.key_colors ? ` ${info.limits.key_colors.note}` : ""}</p>
      {/if}
      {#if paintable}
        <div class="row wrap key-edit">
          {#if pickedKey !== null && pickedLed !== undefined}
            <label class="row">
              <span>{t("devices.kb.keyColour", { key: keyActionLabel(info.limits.key_colors!.keys[pickedLed]!) })}</span>
              <input type="color" value={keyColors[pickedLed]} disabled={!!busy}
                onchange={(e) => edit((s) => (s.key_colors![pickedLed!] = e.currentTarget.value))} />
            </label>
          {/if}
          <label class="row">
            <input type="color" aria-label={t("devices.perKey.fillLabel")} bind:value={fillColor} disabled={!!busy} />
            <button disabled={!!busy} onclick={() => edit((s) => (s.key_colors = s.key_colors!.map(() => fillColor)))}>{t("devices.perKey.fill")}</button>
          </label>
        </div>
      {/if}
      {#if keyColors.length}
        <!-- The page owns the open state: the click's own toggling is cancelled, or the browser toggles the details again
             after the page has (the first click then did nothing, #218). -->
        <details class="all-leds" open={allLedsOpen ?? offDrawing > keyColors.length / 2}>
          <summary class="small" onclick={(e) => { e.preventDefault(); allLedsOpen = !(allLedsOpen ?? offDrawing > keyColors.length / 2); }}>{t("devices.kb.allLeds")}{offDrawing ? ` ${t("devices.kb.offDrawing", { count: offDrawing })}` : ""}</summary>
          <PerKeyColors colors={keyColors} limits={info.limits.key_colors} editable={info.editable} disabled={!!busy} bare
            onchange={(i, color) => edit((s) => (s.key_colors![i] = color))}
            onfill={(color) => edit((s) => (s.key_colors = s.key_colors!.map(() => color)))} />
        </details>
      {/if}
    </KeyboardDeck>
  {/if}

  {#if shown}
    {#if info.profiles > 1}
      {@const activeNum = info.active_profile}
      {@const customName = activeNum ? profileName(info.key, activeNum) : ""}
      <div class="profile-bar">
        <span class="muted">{t("devices.peripheral.profile")}</span>
        <span class="profile-row">
          <span>
            {t("devices.peripheral.profileOf", { n: activeNum ?? "?", total: info.profiles })}
            {#if customName}<span class="custom-name">— {customName}</span>{/if}
            <span class="muted small">{info.editable && (info.can_save || info.changes_stay) ? t("devices.peripheral.scopeChange") : t("devices.peripheral.scopeRead")}</span>
          </span>
          {#if activeNum}
            {#if renamingProfile === activeNum}
              <form class="rename-inline" onsubmit={(e) => { e.preventDefault(); commitRename(activeNum); }}>
                <input
                  type="text"
                  class="rename-input"
                  aria-label={t("devices.peripheral.nameFor", { n: activeNum })}
                  placeholder={t("devices.peripheral.profileName")}
                  maxlength={MAX_PROFILE_NAME_LENGTH}
                  bind:value={renameDraft}
                  use:focusInput
                  onkeydown={(e) => { if (e.key === "Escape") { e.preventDefault(); cancelRename(); } }}
                  onblur={() => commitRename(activeNum)}
                />
              </form>
            {:else}
              <button
                class="tiny ghost"
                disabled={!!busy}
                onclick={() => startRename(activeNum)}
                aria-label={customName ? t("devices.peripheral.renameProfile", { n: activeNum }) : t("devices.peripheral.nameProfile", { n: activeNum })}
                title={t("devices.peripheral.nameTitle")}
              >
                {customName ? t("devices.peripheral.rename") : t("devices.peripheral.name")}
              </button>
            {/if}
          {/if}
        </span>
      </div>
    {/if}

    {#if !info.readable}
      <DeviceStage mouse={info.kind === "mouse"} model={info.model}>
      <div class="dev-grid">
        <div class="dev-col">
          {#if info.details?.length}
            <Section title={t("devices.peripheral.whatRead")}>
              <dl>
                {#each info.details ?? [] as [label, value] (label)}
                  <dt>{label}</dt><dd>{value}</dd>
                {/each}
              </dl>
            </Section>
          {/if}
          <Section title={t("devices.peripheral.settings")}>
            <BlindSettings {info} {sandboxed} onchange={(i) => (live = i)} />
          </Section>
        </div>
      </div>
      </DeviceStage>
    {:else}
      <DeviceStage mouse={info.kind === "mouse"} model={info.model} lights={brandLights(info.limits.leds, shown.leds)}>
      <div class="dev-grid">
        <div class="dev-col">
          {#if shown.dpi_levels.length > 0 || info.limits.dpi || shown.polling_hz !== null || info.limits.polling_hz.length > 0 || info.limits.options.length > 0}
            <Section title={t("devices.peripheral.performance")} meta={info.limits.dpi ? t("devices.peripheral.dpiRange", { min: info.limits.dpi.min, max: info.limits.dpi.max, step: info.limits.dpi.step }) : undefined}>
              <div class="settings">
                {#if shown.dpi_levels.length > 0 || info.limits.dpi}
                  <div class="setting">
                    <span class="label">{shown.dpi_levels.length === 1 ? t("devices.peripheral.dpi") : t("devices.peripheral.dpiLevels")}</span>
                    <div class="levels">
                      {#each shown.dpi_levels as dpi, i (i)}
                        {#if info.editable && info.limits.dpi}
                          <input type="number" aria-label={t("devices.peripheral.dpiLevel", { n: i + 1 })} min={info.limits.dpi.min} max={info.limits.dpi.max}
                            step={info.limits.dpi.step} value={dpi} disabled={!!busy}
                            onchange={(e) => edit((s) => (s.dpi_levels[i] = Number(e.currentTarget.value)))} />
                        {:else}
                          <span class="level" class:current={i + 1 === info.active_dpi}>{dpi}</span>
                        {/if}
                      {/each}
                      {#if info.active_dpi}<span class="muted small">{t("devices.peripheral.levelInUse", { n: info.active_dpi })}</span>{/if}
                      {#if info.editable && !info.limits.dpi}<span class="muted small">{t("devices.peripheral.dpiNotChanged")}</span>{/if}
                    </div>
                  </div>
                {/if}

                {#if shown.polling_hz !== null || info.limits.polling_hz.length > 0}
                  <div class="setting">
                    <span class="label" id="poll-label">{t("devices.peripheral.pollingRate")}</span>
                    {#if info.editable && info.limits.polling_hz.length > 0}
                      <div class="segmented mono" role="group" aria-labelledby="poll-label">
                        {#each info.limits.polling_hz as hz (hz)}
                          <button type="button" class:active={shown.polling_hz === hz} aria-pressed={shown.polling_hz === hz}
                            disabled={!!busy} onclick={() => edit((s) => (s.polling_hz = hz))}>{t("devices.common.hz", { hz })}</button>
                        {/each}
                      </div>
                    {:else}
                      <span>{shown.polling_hz ? t("devices.common.hz", { hz: shown.polling_hz }) : t("devices.common.notRead")}</span>
                    {/if}
                  </div>
                {/if}

                {#each info.limits.options as choice (choice.id)}
                  <div class="setting">
                    <span class="label">{choice.label}</span>
                    {#if info.editable}
                      <select aria-label={choice.label} value={shown.options[choice.id]} disabled={!!busy}
                        onchange={(e) => edit((s) => (s.options[choice.id] = Number(e.currentTarget.value)))}>
                        {#each choice.values as [value, label] (value)}<option value={value}>{label}</option>{/each}
                      </select>
                    {:else}
                      <span>{optionLabel(choice.id, shown.options[choice.id])}</span>
                    {/if}
                  </div>
                {/each}
              </div>
            </Section>
          {/if}

          {#if shown.leds.length > 0}
            <Section title={t("devices.peripheral.lighting")}>
              <table>
                <tbody>
                  {#each shown.leds as led, i (i)}
                    {@const limits = info.limits.leds[i]}
                    <tr>
                      <th>{limits?.name ?? t("devices.peripheral.led", { n: i + 1 })}</th>
                      <td class="led">
                        {#if info.editable && limits}
                          {#if limits.modes.length > 0}
                          <select aria-label={t("devices.peripheral.ledMode", { name: limits.name })} value={led.mode} disabled={!!busy}
                            onchange={(e) => edit((s) => (s.leds[i].mode = Number(e.currentTarget.value)))}>
                            {#if !limits.modes.some(([m]) => m === led.mode)}
                              <option value={led.mode} disabled>{modeName(i, led.mode)}</option>
                            {/if}
                            {#each limits.modes as [mode, label] (mode)}<option value={mode}>{label}</option>{/each}
                          </select>
                          {/if}
                          {#if limits.color}
                            <input type="color" aria-label={t("devices.peripheral.ledColour", { name: limits.name })} value={led.color} disabled={!!busy}
                              onchange={(e) => edit((s) => (s.leds[i].color = e.currentTarget.value))} />
                          {/if}
                          {#if limits.brightness_step && led.brightness !== null}
                            <input type="range" aria-label={t("devices.peripheral.ledBrightness", { name: limits.name })} min="0" max="100"
                              step={limits.brightness_step} value={led.brightness} disabled={!!busy}
                              onchange={(e) => edit((s) => (s.leds[i].brightness = Number(e.currentTarget.value)))} />
                            <span class="small mono">{led.brightness} %</span>
                          {/if}
                        {:else if limits && limits.modes.length === 0 && !limits.color}
                          {led.brightness !== null ? `${led.brightness} %` : t("devices.common.notRead")}
                        {:else}
                          <span class="swatch" style:background={led.color}></span>{modeName(i, led.mode)}{#if led.brightness !== null}, {led.brightness} %{/if}
                        {/if}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </Section>
          {/if}

          {#if info.blind.some((b) => !b.remembered)}
            <Section title={info.blind.every((b) => b.id.startsWith("game-mode")) ? t("devices.peripheral.gameMode") : info.blind.some((b) => !b.remembered && b.kind.type !== "color") ? t("devices.peripheral.notSaved") : t("devices.peripheral.colour")}>
              <BlindSettings {info} {sandboxed} onchange={(i) => (live = i)} />
            </Section>
          {/if}
          {#if info.blind.some((b) => b.remembered)}
            <Section title={t("devices.peripheral.lightingEffects")}>
              <BlindSettings {info} {sandboxed} stored onchange={(i) => (live = i)} />
            </Section>
          {/if}

          {#if info.details?.length}
            <Section title={t("devices.peripheral.whatRead")}>
              <dl>
                {#each info.details ?? [] as [label, value] (label)}
                  <dt>{label}</dt><dd>{value}</dd>
                {/each}
              </dl>
            </Section>
          {/if}
        </div>

        {#if hasRight}
          <div class="dev-col">
            {#if info.buttons.length > 0}
              <Section title={t("devices.peripheral.buttons")} meta={t("devices.peripheral.buttonsMeta")}>
                <table>
                  <tbody>
                    {#each info.buttons as button (button.name)}
                      <tr><th>{button.name}</th><td>{button.action}</td></tr>
                    {/each}
                  </tbody>
                </table>
              </Section>
            {/if}
          </div>
        {/if}
      </div>
      </DeviceStage>

      {#if shown.key_colors?.length && info.kind !== "keyboard"}
        <div class="wide">
          <Section title={t("devices.peripheral.colourPerKey")}>
            <PerKeyColors colors={shown.key_colors} limits={info.limits.key_colors} editable={info.editable} disabled={!!busy}
              mode={perKeyMode}
              onchange={(i, color) => edit((s) => (s.key_colors![i] = color))}
              onfill={(color) => edit((s) => (s.key_colors = s.key_colors!.map(() => color)))} />
          </Section>
        </div>
      {/if}

      {#if shown.keys?.length && info.limits.keys}
        <div class="wide">
          <Section title={t("devices.peripheral.keys")}>
            <KeyRemap keys={shown.keys} limits={info.limits.keys} editable={info.editable} disabled={!!busy}
              onchange={(i, action) => edit((s) => (s.keys![i] = action))} />
          </Section>
        </div>
      {/if}

      {#if info.editable}
        <ActionBar>
          {#if info.changes_stay}
            <NoteChip note={t("devices.peripheral.stayNote")}>
              <b>{t("devices.peripheral.experimental")}</b> {t("devices.peripheral.stayBody", { except: info.blind.length > 0 ? t("devices.peripheral.stayExcept") : "" })}
            </NoteChip>
          {:else}
            <NoteChip note={t("devices.peripheral.applyNote")}>
              <b>{t("devices.peripheral.experimental")}</b> <b>{t("devices.peripheral.apply")}</b> {t("devices.peripheral.applyBody")}
              {#if info.can_save}<b>{t("devices.peripheral.saveToMemory")}</b> {t("devices.peripheral.saveAlso")}{/if}
            </NoteChip>
          {/if}
          <span class="grow"></span>
          {#if changed}<span class="unsaved">{t("devices.peripheral.unsaved")}</span>{/if}
          <button disabled={!changed || awaitingRead || !!busy || confirmKeep} onclick={() => (draft = null)}>{t("devices.peripheral.discard")}</button>
          {#if info.changes_stay}
            <button class="primary" disabled={!changed || awaitingRead || !!busy || confirmKeep || readOnly.on} onclick={saveToMemory}>{t("devices.peripheral.saveToMemoryButton")}</button>
          {:else}
            <button class="primary" disabled={!changed || awaitingRead || !!busy || confirmKeep || readOnly.on} onclick={() => send(false)}>{t("devices.peripheral.apply")}</button>
            {#if info.can_save}
              <button disabled={awaitingRead || !!busy || confirmKeep || readOnly.on} onclick={saveToMemory}>{t("devices.peripheral.saveToMemoryButton")}</button>
            {/if}
          {/if}
        </ActionBar>
      {/if}
    {/if}
  {/if}
{:else if !connectError}
  <div class="notice info">{t("devices.peripheral.notConnected")}</div>
{/if}

<style>
  .key-edit {
    gap: var(--space-2) var(--space-4);
  }

  .all-leds summary {
    cursor: pointer;
    color: var(--muted);
    padding: var(--space-1) 0;
  }

  .all-leds[open] summary {
    margin-bottom: var(--space-2);
  }

  .pending {
    margin: -6px 0 14px;
  }

  .profile-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 14px;
    padding: 8px 12px;
    margin-bottom: 18px;
    border-radius: var(--radius-sm);
    background: var(--panel);
    border: 1px solid var(--line);
  }

  .wide {
    padding-bottom: 28px;
  }

  .settings {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .setting {
    display: grid;
    grid-template-columns: minmax(110px, 30%) 1fr;
    align-items: center;
    gap: 8px 16px;
    padding: 8px 12px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }

  .label,
  dt,
  th {
    color: var(--muted);
    font-weight: normal;
    text-align: left;
  }

  .mono {
    font-family: "Cascadia Mono", "JetBrains Mono", ui-monospace, Consolas, monospace;
    font-variant-numeric: tabular-nums;
  }

  .segmented {
    justify-self: start;
    flex-wrap: wrap;
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 8px 16px;
    margin: 0;
    align-items: center;
  }

  dd {
    margin: 0;
  }

  .levels {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .levels input {
    width: 90px;
    text-align: right;
  }

  /* The level in use is a value in use: the accent, as on the other mouse pages. */
  .level.current {
    color: var(--accent);
    font-weight: 700;
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  th,
  td {
    padding: 6px 0;
  }

  th {
    width: 35%;
  }

  tr + tr {
    border-top: 1px solid var(--line);
  }

  .led {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .swatch {
    display: inline-block;
    width: 12px;
    height: 12px;
    margin-right: 6px;
    border-radius: 3px;
    border: 1px solid var(--line-strong);
    vertical-align: -1px;
  }

  .profile-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .custom-name {
    font-weight: 500;
    color: var(--accent);
    margin-left: 4px;
  }

  .rename-inline {
    display: inline-flex;
  }

  .rename-input {
    width: 180px;
    padding: 3px 8px;
    font-size: 13px;
  }

  .tiny {
    padding: 3px 10px;
    font-size: 13px;
    white-space: nowrap;
  }
</style>
