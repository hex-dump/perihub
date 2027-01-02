<script lang="ts">
  // A Corsair mouse or keyboard: what PeriHub reads from it, experimental lighting for this session,
  // and (on Bragi mice) experimental DPI and USB-cable polling rate settings behind No warranty + 15 s undo.
  import { onDestroy } from "svelte";
  import { api, debounce, errorText, type CorsairInfo } from "../lib/api";
  import { acceptNoWarranty, noWarrantyAccepted } from "../lib/noWarranty";
  import { trapFocus } from "../lib/focusTrap";
  import DeviceHead from "../components/DeviceHead.svelte";
  import ExperimentalNotice from "../components/ExperimentalNotice.svelte";
  import Section from "../components/Section.svelte";
  import DeviceStage from "../components/DeviceStage.svelte";
  import KeepChangesDialog from "../components/KeepChangesDialog.svelte";
  import NoWarranty from "../components/NoWarranty.svelte";
  import DeviceTestReport from "../components/DeviceTestReport.svelte";
  import { corsairTest } from "../lib/testReport";
  import KeyboardDeck from "../components/KeyboardDeck.svelte";
  import { corsairSize } from "../lib/keyboardColors";
  import { readOnly } from "../lib/readOnly.svelte";
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    info: CorsairInfo | null;
    error: string | null;
    /** PeriHub runs as a Flatpak and cannot see whether another Corsair program runs. */
    sandboxed?: boolean;
  }

  let { info, error: connectError, sandboxed = false }: Props = $props();

  let busy = $state<string | null>(null);
  let error = $state<string | null>(null);
  let asking = $state(false);
  let understood = $state(false);
  let confirmWorks = $state(false);
  // The colour shown, when PeriHub already drives the lighting.
  // svelte-ignore state_referenced_locally
  let color = $state(info?.lighting ?? "#ff6a00");

  // Experimental DPI and polling rate controls (mice only).
  let dpiDraft = $state<number | null>(null);
  let pollingDraft = $state<number | null>(null);
  let settingsBusy = $state<string | null>(null);
  let settingsError = $state<string | null>(null);
  let settingsMessage = $state<string | null>(null);
  let pendingAction = $state<{ kind: "dpi"; value: number } | { kind: "polling"; value: number } | null>(null);
  let settingsUnderstood = $state(false);
  let confirmSettings = $state(false);
  let reconnecting = $state(false);
  let otherPrograms = $state<string[]>([]);
  let sawBackendReconnect = false;
  let sawBackendTrial = false;
  let lastProductId: number | null = null;
  let reconnectTimer: ReturnType<typeof setTimeout> | null = null;

  const on = $derived(!!info?.lighting);
  const noun = $derived(info?.kind === "keyboard" ? t("devices.corsair.nounKeyboard") : t("devices.corsair.nounMouse"));

  const dpiLimits = $derived(info?.kind === "mouse" && !info.read_only ? (info.dpi_limits ?? null) : null);
  const pollingRates = $derived(info?.kind === "mouse" && !info.read_only ? (info.polling_rates_hz ?? []) : []);
  const showPerformance = $derived(info?.kind === "mouse" && !info.read_only && (!!dpiLimits || pollingRates.length > 0));
  const dpiValue = $derived(dpiDraft ?? info?.dpi ?? dpiLimits?.min ?? 800);
  const pollingValue = $derived(pollingDraft ?? info?.polling_hz ?? null);
  const dpiValid = $derived(
    !!dpiLimits &&
      Number.isInteger(dpiValue) &&
      dpiValue >= dpiLimits.min &&
      dpiValue <= dpiLimits.max &&
      (dpiValue - dpiLimits.min) % dpiLimits.step === 0,
  );
  const dpiChanged = $derived(dpiValid && dpiValue !== info?.dpi);
  const pollingChanged = $derived(pollingValue !== null && pollingRates.includes(pollingValue) && pollingValue !== info?.polling_hz);
  const settingsOnTrial = $derived(confirmSettings || !!info?.on_trial);
  const settingsDisabled = $derived(
    !!settingsBusy || readOnly.on || settingsOnTrial || reconnecting || !!info?.reconnecting || !!info?.pending_undo,
  );
  const blockedByOtherProgram = $derived(otherPrograms.length > 0);

  function clearReconnectTimer() {
    if (reconnectTimer !== null) {
      clearTimeout(reconnectTimer);
      reconnectTimer = null;
    }
  }

  function startReconnecting() {
    reconnecting = true;
    clearReconnectTimer();
    reconnectTimer = setTimeout(() => {
      reconnectTimer = null;
      if (!info?.reconnecting) reconnecting = false;
    }, 20_000);
  }

  function refreshOtherPrograms() {
    if (!info) {
      otherPrograms = [];
      return;
    }
    api.corsairOtherPrograms?.()
      .then((list) => {
        otherPrograms = list;
      })
      .catch(() => {
        /* ignore probe errors; the core always re-checks before writing */
      });
  }

  $effect(() => {
    const id = info?.product_id ?? null;
    if (id !== lastProductId) {
      lastProductId = id;
      sawBackendReconnect = false;
      sawBackendTrial = false;
      confirmSettings = false;
      reconnecting = false;
      clearReconnectTimer();
    }
    if (id != null) refreshOtherPrograms();
  });

  $effect(() => {
    if (info?.on_trial) {
      sawBackendTrial = true;
    } else if (sawBackendTrial || info?.pending_undo) {
      sawBackendTrial = false;
      confirmSettings = false;
    }
  });

  $effect(() => {
    if (info?.reconnecting) {
      sawBackendReconnect = true;
    } else if (sawBackendReconnect || info?.on_trial || info?.pending_undo) {
      sawBackendReconnect = false;
      reconnecting = false;
      clearReconnectTimer();
    }
  });

  async function run(label: string, task: () => Promise<unknown>) {
    busy = label;
    error = null;
    try {
      await task();
      return true;
    } catch (e) {
      error = errorText(e);
      return false;
    } finally {
      busy = null;
    }
  }

  async function runSettings<T>(label: string, task: () => Promise<T>): Promise<T | null> {
    settingsBusy = label;
    settingsError = null;
    settingsMessage = null;
    try {
      return await task();
    } catch (e) {
      settingsError = errorText(e);
      refreshOtherPrograms();
      return null;
    } finally {
      settingsBusy = null;
    }
  }

  async function turnOn() {
    asking = false;
    understood = false;
    if (await run(t("devices.corsair.taking"), () => api.corsairSetLighting(info!.product_id, color))) confirmWorks = true;
  }

  async function keep() {
    confirmWorks = false;
    try {
      // The status that comes with the answer shows the lighting off.
      if (!(await api.corsairKeepLighting(info!.product_id))) error = t("dialogs.keep.late");
    } catch (e) {
      error = t("devices.corsair.keepFailed", { error: errorText(e) });
    }
  }

  async function turnOff() {
    confirmWorks = false;
    sendColor.cancel();
    await run(t("devices.corsair.giving", { noun }), () => api.corsairLightingOff(info!.product_id));
  }

  const settingsKey = () => `corsair-settings:${info!.product_id}`;

  function requestDpi() {
    if (!info || !dpiChanged) return;
    if (noWarrantyAccepted(settingsKey())) void applyDpi(dpiValue);
    else {
      settingsUnderstood = false;
      pendingAction = { kind: "dpi", value: dpiValue };
    }
  }

  function requestPolling() {
    if (!info || !pollingChanged || pollingValue === null) return;
    if (noWarrantyAccepted(settingsKey())) void applyPolling(pollingValue);
    else {
      settingsUnderstood = false;
      pendingAction = { kind: "polling", value: pollingValue };
    }
  }

  function confirmPendingAction() {
    if (!info || !pendingAction) return;
    const action = pendingAction;
    pendingAction = null;
    settingsUnderstood = false;
    acceptNoWarranty(settingsKey());
    if (action.kind === "dpi") void applyDpi(action.value);
    else void applyPolling(action.value);
  }

  async function applyDpi(value: number) {
    if (!info) return;
    const res = await runSettings(t("devices.corsair.applyingDpi"), () => api.corsairSetDpi(info!.product_id, value));
    dpiDraft = null;
    if (res?.on_trial) confirmSettings = true;
  }

  async function applyPolling(hz: number) {
    if (!info) return;
    const res = await runSettings(t("devices.corsair.applyingPolling"), () => api.corsairSetPollingRate(info!.product_id, hz));
    pollingDraft = null;
    if (res) {
      if (res.reconnecting) {
        startReconnecting();
        confirmSettings = false;
      } else {
        reconnecting = false;
        clearReconnectTimer();
        confirmSettings = !!res.on_trial;
      }
    }
  }

  async function keepSettings() {
    confirmSettings = false;
    if (!info) return;
    try {
      if (await api.corsairKeepSettings(info.product_id)) {
        settingsMessage = t("devices.corsair.settingsKept");
      } else {
        settingsError = t("dialogs.keep.late");
      }
    } catch (e) {
      settingsError = t("devices.corsair.settingsKeepFailed", { error: errorText(e) });
    }
  }

  async function undoSettings() {
    confirmSettings = false;
    if (!info) return;
    const res = await runSettings(t("devices.peripheral.puttingBack"), () => api.corsairUndoSettings(info!.product_id));
    if (res) {
      if (res.reconnecting) startReconnecting();
      else settingsMessage = t("devices.corsair.settingsUndone");
    }
  }

  const sendColor = debounce((value: string) => {
    // Unplugged, or given back to its own lighting, in the meantime.
    if (!info || !on) return;
    api.corsairSetLighting(info.product_id, value).catch((e) => (error = errorText(e)));
  }, 150);
  onDestroy(() => {
    sendColor.flush();
    clearReconnectTimer();
  });

  function pick(value: string) {
    color = value;
    if (on) sendColor(value);
  }

  function dialogKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") pendingAction = null;
  }

  /** What the device reports, in the heading. */
  const metrics = $derived.by(() => {
    const m: { label: string; value: string; tone?: "warn" }[] = [];
    if (!info) return m;
    if (info.polling_hz) m.push({ label: t("devices.common.polling"), value: t("devices.common.hz", { hz: info.polling_hz }) });
    if (info.kind === "mouse" && info.dpi) m.push({ label: t("devices.corsair.dpi"), value: `${info.dpi}` });
    if (info.receiver && info.battery != null) {
      m.push({ label: t("devices.common.battery"), value: `${info.battery}%`, tone: info.battery <= 15 ? "warn" : undefined });
    }
    return m;
  });
</script>

<DeviceHead
  title={info ? `Corsair ${info.model}` : t("devices.corsair.device")}
  sub={info ? t(info.firmware ? "devices.corsair.subFirmware" : "devices.corsair.sub", { kind: info.kind === "keyboard" ? t("devices.common.keyboard") : t("devices.common.mouse"), connection: info.receiver ? t("devices.corsair.receiver") : t("devices.corsair.cable"), firmware: info.firmware ?? "" }) : undefined}
  status={info?.tested
    ? { kind: "ok", label: t("devices.peripheral.statusTested") }
    : info?.read_only
      ? { kind: "readonly", label: t("devices.peripheral.statusReadOnly") }
      : { kind: "experimental", label: t("devices.peripheral.statusExperimental") }}
  {metrics}
/>

{#if connectError && !info}<div class="notice error" role="alert">{connectError}</div>{/if}

{#if info}
  <ExperimentalNotice
    lead={info.tested ? t("devices.peripheral.leadTested") : info.read_only ? t("devices.peripheral.leadReadOnly") : t("devices.peripheral.leadExperimental")}
    summary={info.tested ? t("devices.corsair.summaryTested") : info.read_only ? t("devices.peripheral.summaryReadOnly") : t("devices.peripheral.summaryEditable")}
  >
    {#snippet actions()}
      <DeviceTestReport compact fields={(version, system) => corsairTest(info!, version, system)} />
    {/snippet}
    {#if info.tested}
      <b>{t("devices.peripheral.testedLead", { name: info.model })}</b> {t("devices.corsair.testedBody", { noun })}
    {:else if info.read_only && info.mode !== 7}
      {t("devices.peripheral.untestedBody", { source: "OpenRGB, ckb-next" })}
    {:else}
      <b>{t("devices.corsair.expSupport")}</b> {t("devices.corsair.untestedBody", { noun, model: info.model })}
    {/if}
  </ExperimentalNotice>

  {#if blockedByOtherProgram}
    <div class="notice error mode" role="alert">
      <b>{t("devices.corsair.programRunning", { programs: otherPrograms.join(", ") })}</b>
      {t("devices.corsair.programRunningBody", { noun })}
    </div>
  {:else if info.mode === 7}
    <div class="notice info mode">
      {t("devices.corsair.tournamentMode", { noun })}
    </div>
  {:else if info.mode === 2}
    <div class="notice info mode">
      {t("devices.corsair.otherProgram", { noun })}
    </div>
  {/if}

  {#if info.pending_undo}
    <p class="small pending"><b>{t("devices.peripheral.pendingLead")}</b> {t("devices.peripheral.pendingTail")}</p>
  {/if}

  {#if info.kind === "keyboard"}
    <KeyboardDeck
      name={`Corsair ${info.model}`}
      deviceKey={`1b1c:${info.product_id.toString(16).padStart(4, "0")}`}
      device={info.layout}
      detected={corsairSize(info)}
      led={on ? () => color : undefined}
      note={on ? t("devices.kb.coloursSent") : t("devices.kb.coloursUnknown")}
    />
  {/if}

  <DeviceStage mouse={info.kind === "mouse"}>
  <div class="dev-grid">
    <div class="dev-col">
      {#if showPerformance}
        <Section
          title={t("devices.peripheral.performance")}
          meta={dpiLimits ? t("devices.peripheral.dpiRange", { min: dpiLimits.min, max: dpiLimits.max, step: dpiLimits.step }) : undefined}
          note={t("devices.corsair.perfNote")}
        >
          <div class="settings">
            {#if dpiLimits}
              <div class="setting">
                <label class="label" for="corsair-dpi-num">{t("devices.corsair.dpi")}</label>
                <div class="row dpi-row">
                  <input
                    type="range"
                    aria-label={t("devices.corsair.dpi")}
                    min={dpiLimits.min}
                    max={dpiLimits.max}
                    step={dpiLimits.step}
                    value={dpiValue}
                    disabled={settingsDisabled}
                    oninput={(e) => (dpiDraft = Number(e.currentTarget.value))}
                  />
                  <input
                    id="corsair-dpi-num"
                    type="number"
                    min={dpiLimits.min}
                    max={dpiLimits.max}
                    step={dpiLimits.step}
                    value={dpiValue}
                    disabled={settingsDisabled}
                    oninput={(e) => (dpiDraft = Number(e.currentTarget.value))}
                  />
                  <button
                    type="button"
                    class="primary"
                    disabled={!dpiChanged || settingsDisabled || blockedByOtherProgram}
                    onclick={requestDpi}
                  >
                    {t("devices.corsair.applyDpi")}
                  </button>
                </div>
              </div>
            {/if}

            {#if pollingRates.length > 0}
              <div class="setting">
                <span class="label" id="corsair-poll-label">{t("devices.peripheral.pollingRate")}</span>
                <div class="row wrap poll-row">
                  <div class="segmented mono" role="group" aria-labelledby="corsair-poll-label">
                    {#each pollingRates as hz (hz)}
                      <button
                        type="button"
                        class={{ active: pollingValue === hz }}
                        aria-pressed={pollingValue === hz}
                        disabled={settingsDisabled}
                        onclick={() => (pollingDraft = hz)}
                      >
                        {t("devices.common.hz", { hz })}
                      </button>
                    {/each}
                  </div>
                  <button
                    type="button"
                    class="primary"
                    disabled={!pollingChanged || settingsDisabled || blockedByOtherProgram}
                    onclick={requestPolling}
                  >
                    {t("devices.corsair.applyPolling")}
                  </button>
                </div>
                <p class="small muted">{t("devices.corsair.pollingReconnectHint")}</p>
              </div>
            {:else if info.receiver && dpiLimits}
              <p class="small muted">{t("devices.corsair.pollingCableOnly")}</p>
            {/if}

            {#if reconnecting || info.reconnecting}
              <div class="notice info" role="status">{t("devices.corsair.reconnecting")}</div>
            {/if}
            {#if settingsBusy}<p class="small muted" role="status">{settingsBusy}</p>{/if}
            {#if settingsError}<div class="notice error" role="alert">{settingsError}</div>{/if}
            {#if settingsMessage}<div class="notice ok">{settingsMessage}</div>{/if}
          </div>
        </Section>
      {/if}

      <Section title={t("devices.peripheral.lighting")} note={t("devices.corsair.sessionNote")}>
        <div class="lighting">
          {#if info.mode === 7}
            <p class="muted">{t("devices.corsair.tournamentLighting", { noun })}</p>
          {:else if info.read_only || (info.leds === 0 && info.receiver === info.product_id)}
            <!-- Read only until someone tests it, as a mouse known by its own receiver (KATAR PRO WIRELESS). -->
            <p class="muted">{t("devices.corsair.readsOnly", { model: info.model })}</p>
          {:else if info.leds === 0}
            <p class="muted">{t("devices.corsair.noLighting", { model: info.model })}</p>
          {:else if on}
            <p>{t("devices.corsair.drives", { noun })}</p>
            <div class="row">
              <label class="row color">{t("devices.corsair.colour")} <input type="color" value={color} oninput={(e) => pick((e.target as HTMLInputElement).value)} /></label>
              <div class="grow"></div>
              <button disabled={!!busy} onclick={turnOff}>{t("devices.corsair.turnOff")}</button>
            </div>
          {:else if asking}
            <div class="col ask">
              <p>
                {t(info.kind === "keyboard" ? "devices.corsair.softwareKeyboard" : "devices.corsair.softwareMouse", { noun })}
              </p>
              <p>
                {t(info.kind === "keyboard" ? "devices.corsair.otherProgramsType" : "devices.corsair.otherProgramsClick", { noun })}
              </p>
              {#if sandboxed}
                <p>
                  <b>{t("devices.corsair.flatpakLead")}</b> {t("devices.corsair.flatpakBody")}
                </p>
              {/if}
              <p>
                <b>{t("devices.corsair.getOut")}</b> <b>{t("devices.corsair.turnOff")}</b> {t("devices.corsair.getOutHere")} <b>{t("devices.corsair.turnOffTray")}</b> {t("devices.corsair.getOutBody", { noun })}
              </p>
              <NoWarranty device={`Corsair ${info.model}`} bind:accepted={understood} />
              <div class="row end">
                <button onclick={() => (asking = false)}>{t("devices.qmk.cancel")}</button>
                <button class="primary" disabled={!understood || !!busy || readOnly.on} onclick={turnOn}>{t("devices.corsair.turnOn")}</button>
              </div>
            </div>
          {:else}
            <p class="muted">{t("devices.corsair.ownLighting", { noun })}</p>
            <div class="row">
              <label class="row color">{t("devices.corsair.colour")} <input type="color" value={color} oninput={(e) => pick((e.target as HTMLInputElement).value)} /></label>
              <div class="grow"></div>
              <button disabled={!!busy || readOnly.on} onclick={() => (asking = true)}>{t("devices.corsair.try")}</button>
            </div>
          {/if}
          {#if busy}<p class="small muted" role="status">{busy}</p>{/if}
          {#if error}<div class="notice error" role="alert">{error}</div>{/if}
        </div>
      </Section>
    </div>

    <div class="dev-col">
      <Section title={t("devices.peripheral.whatRead")}>
        <dl>
          <dt>{t("devices.corsair.connection")}</dt><dd>{info.receiver ? t("devices.corsair.receiver") : t("devices.corsair.cable")}</dd>
          <dt>{t("devices.common.firmware")}</dt><dd>{info.firmware ?? t("devices.common.notRead")}</dd>
          <!-- What was read is in the heading; only what could not be read is said here. -->
          {#if !info.polling_hz}<dt>{t("devices.peripheral.pollingRate")}</dt><dd>{t("devices.common.notRead")}</dd>{/if}
          {#if info.kind === "mouse" && !info.dpi}<dt>{t("devices.corsair.dpi")}</dt><dd>{t("devices.common.notRead")}</dd>{/if}
          {#if info.receiver && info.battery == null}<dt>{t("devices.common.battery")}</dt><dd>{t("devices.common.notRead")}</dd>{/if}
          <dt>{t("devices.corsair.leds")}</dt><dd>{info.leds}</dd>
        </dl>
        {#if info.read_errors.length}
          <p class="small muted">{t("devices.corsair.couldNotRead", { errors: info.read_errors.join("; ") })}</p>
        {/if}
      </Section>
    </div>
  </div>
  </DeviceStage>

  {#if pendingAction}
    <div class="backdrop">
      <div
        class="dialog col"
        role="dialog"
        aria-modal="true"
        aria-labelledby="corsair-settings-ask-title"
        tabindex="-1"
        onkeydown={dialogKeydown}
        use:trapFocus
      >
        <h2 id="corsair-settings-ask-title">{t("devices.corsair.settingsAskTitle", { device: `Corsair ${info.model}` })}</h2>
        <p>{t("devices.corsair.settingsAskBody")}</p>
        <p>{t("devices.corsair.settingsOtherPrograms")}</p>
        {#if sandboxed}
          <p><b>{t("devices.corsair.flatpakLead")}</b> {t("devices.corsair.flatpakBody")}</p>
        {/if}
        <NoWarranty device={`Corsair ${info.model}`} bind:accepted={settingsUnderstood} />
        <div class="row end">
          <button data-autofocus onclick={() => (pendingAction = null)}>{t("dialogs.cancel")}</button>
          <button class="primary" disabled={!settingsUnderstood || settingsDisabled || blockedByOtherProgram} onclick={confirmPendingAction}>
            {t("devices.corsair.settingsConfirm")}
          </button>
        </div>
      </div>
    </div>
  {/if}

  {#if settingsOnTrial}
    <KeepChangesDialog
      model={info.model}
      undoText={t("devices.peripheral.undoText")}
      checkText={t("devices.corsair.checkMouse")}
      onkeep={keepSettings}
      onundo={undoSettings}
    />
  {:else if confirmWorks && on}
    <KeepChangesDialog
      model={info.model}
      undoText={t("devices.corsair.undoText", { noun })}
      checkText={info.kind === "keyboard"
        ? t("devices.corsair.checkKeyboard")
        : t("devices.corsair.checkMouse")}
      onkeep={keep}
      onundo={turnOff}
    />
  {/if}
{:else if !connectError}
  <div class="notice info">{t("devices.corsair.none")}</div>
{/if}

<style>
  .mode {
    margin-bottom: 18px;
  }

  .pending {
    margin-bottom: 14px;
    color: var(--warn);
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 24px;
    margin: 0;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
  }

  p {
    margin: 0 0 10px;
  }

  .settings {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .setting {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .label {
    color: var(--muted);
    font-size: 0.9rem;
  }

  .dpi-row {
    gap: 10px;
    align-items: center;
    flex-wrap: wrap;
  }

  .dpi-row input[type="range"] {
    flex: 1 1 140px;
  }

  .dpi-row input[type="number"] {
    width: 96px;
  }

  .poll-row {
    gap: 10px;
    align-items: center;
  }

  .lighting {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .color {
    gap: 10px;
    align-items: center;
  }

  .ask {
    gap: 4px;
  }

  .end {
    justify-content: flex-end;
    gap: 8px;
  }

  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    padding: 24px;
    background: var(--scrim);
    backdrop-filter: blur(3px);
  }

  .dialog {
    width: min(600px, 100%);
    max-height: 100%;
    overflow-y: auto;
    gap: 12px;
    padding: 24px;
    border-radius: 14px;
    background: var(--panel);
    border: 1px solid var(--line-strong);
    box-shadow: var(--shadow-modal);
  }

  .dialog h2 {
    margin: 0;
    font-size: 1.15rem;
  }

  .dialog p {
    margin: 0;
  }
</style>
