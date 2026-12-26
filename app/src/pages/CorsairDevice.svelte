<script lang="ts">
  // A Corsair mouse or keyboard: what PeriHub reads from it, and experimental lighting for this session.
  import { onDestroy } from "svelte";
  import { api, debounce, errorText, type CorsairInfo } from "../lib/api";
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

  const on = $derived(!!info?.lighting);
  const noun = $derived(info?.kind === "keyboard" ? t("devices.corsair.nounKeyboard") : t("devices.corsair.nounMouse"));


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

  const sendColor = debounce((value: string) => {
    // Unplugged, or given back to its own lighting, in the meantime.
    if (!info || !on) return;
    api.corsairSetLighting(info.product_id, value).catch((e) => (error = errorText(e)));
  }, 150);
  onDestroy(() => sendColor.flush());

  function pick(value: string) {
    color = value;
    if (on) sendColor(value);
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
    {:else if info.read_only}
      {t("devices.peripheral.untestedBody", { source: "OpenRGB, ckb-next" })}
    {:else}
      <b>{t("devices.corsair.expSupport")}</b> {t("devices.corsair.untestedBody", { noun, model: info.model })}
    {/if}
  </ExperimentalNotice>

  {#if info.mode === 2}
    <div class="notice info mode">
      {t("devices.corsair.otherProgram", { noun })}
    </div>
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
      <Section title={t("devices.peripheral.lighting")} note={t("devices.corsair.sessionNote")}>
        <div class="lighting">
          {#if info.read_only || (info.leds === 0 && info.receiver === info.product_id)}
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

  {#if confirmWorks && on}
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
</style>
